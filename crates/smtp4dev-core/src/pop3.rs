//! POP3 server with smtp4dev quirks: no password validation, immediate DELE, RSET no-op,
//! TOP advertised but unimplemented, UIDL = guid N + '-' + byte length, dot-stuffed RETR.
use crate::config::{ServerOptions, TlsMode};
use crate::db::MessageDb;
use crate::runtime::AppState;
use anyhow::{anyhow, bail, Result};
use base64::Engine as _;
use rustls::ServerConfig;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio_rustls::{server::TlsStream, TlsAcceptor};

pub struct Pop3Server {
    listeners: Vec<TcpListener>,
    pub port: u16,
    opts: ServerOptions,
    tls: Option<Arc<ServerConfig>>,
}

fn bind_listener(ip: IpAddr, port: u16, dual_stack: bool) -> Result<TcpListener> {
    let domain = match ip { IpAddr::V4(_) => socket2::Domain::IPV4, IpAddr::V6(_) => socket2::Domain::IPV6 };
    let socket = socket2::Socket::new(domain, socket2::Type::STREAM, Some(socket2::Protocol::TCP))?;
    if ip.is_ipv6() { socket.set_only_v6(!dual_stack)?; }
    socket.set_reuse_address(true)?;
    socket.bind(&std::net::SocketAddr::new(ip, port).into())?;
    socket.listen(128)?;
    socket.set_nonblocking(true)?;
    Ok(TcpListener::from_std(socket.into())?)
}

async fn bind_pop3_listeners(opts: &ServerOptions, port: i32) -> Result<(Vec<TcpListener>, u16)> {
    let bind_addr = if let Some(b) = opts.bind_address.as_deref().filter(|s| !s.trim().is_empty()) {
        b.parse::<IpAddr>().map_err(|_| anyhow!("Invalid bind address: {b}"))?
    } else if opts.allow_remote_connections {
        if !opts.disable_ipv6 { IpAddr::V6(Ipv6Addr::UNSPECIFIED) } else { IpAddr::V4(Ipv4Addr::UNSPECIFIED) }
    } else {
        if !opts.disable_ipv6 { IpAddr::V6(Ipv6Addr::LOCALHOST) } else { IpAddr::V4(Ipv4Addr::LOCALHOST) }
    };
    let mut listeners = Vec::new();
    if opts.bind_address.is_none() && !opts.allow_remote_connections && !opts.disable_ipv6 {
        let l6 = bind_listener(IpAddr::V6(Ipv6Addr::LOCALHOST), port as u16, true)?;
        let p = l6.local_addr()?.port();
        listeners.push(l6);
        if let Ok(l4) = bind_listener(IpAddr::V4(Ipv4Addr::LOCALHOST), p, false) { listeners.push(l4); }
    } else {
        let dual = bind_addr.is_ipv6() && opts.bind_address.is_none() && opts.allow_remote_connections;
        listeners.push(bind_listener(bind_addr, port as u16, dual)?);
    }
    let p = listeners[0].local_addr()?.port();
    Ok((listeners, p))
}

impl Pop3Server {
    pub async fn bind(opts: &ServerOptions, port: i32) -> Result<Self> {
        let (listeners, actual) = bind_pop3_listeners(opts, port).await?;
        let tls = if opts.pop3_tls_mode != TlsMode::None { Some(Arc::new(crate::smtp::build_tls_config(opts)?)) } else { None };
        Ok(Self { listeners, port: actual, opts: opts.clone(), tls })
    }

    pub async fn run(self, state: Arc<AppState>, mut shutdown: watch::Receiver<bool>) {
        let mut joins = Vec::new();
        let opts = Arc::new(self.opts);
        let tls = self.tls.clone();
        for listener in self.listeners {
            let state = state.clone();
            let opts = opts.clone();
            let tls = tls.clone();
            joins.push(tokio::spawn(async move {
                loop {
                    match listener.accept().await {
                        Ok((stream, _peer)) => {
                            let _ = stream.set_nodelay(true);
                            let state = state.clone();
                            let opts = opts.clone();
                            let tls = tls.clone();
                            tokio::spawn(async move { let _ = handle(stream, opts, tls, state).await; });
                        }
                        Err(_) => tokio::time::sleep(std::time::Duration::from_millis(50)).await,
                    }
                }
            }));
        }
        let _ = shutdown.changed().await;
        for j in joins { j.abort(); }
    }
}

enum Stream { Plain(TcpStream), Tls(Box<TlsStream<TcpStream>>) }

struct Pop3Io {
    stream: Option<Stream>,
    buf: Vec<u8>,
}

impl Pop3Io {
    fn stream_mut(&mut self) -> &mut Stream { self.stream.as_mut().expect("stream") }
    fn take(&mut self) -> Stream { self.stream.take().expect("stream") }
    fn set(&mut self, s: Stream) { self.stream = Some(s); }

    async fn read_line(&mut self) -> Result<Option<String>> {
        loop {
            if let Some(pos) = self.buf.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = self.buf.drain(..=pos).collect();
                let text = String::from_utf8_lossy(&line).trim_end_matches(['\r', '\n']).to_string();
                return Ok(Some(text));
            }
            let mut b = [0u8; 4096];
            let n = match self.stream_mut() {
                Stream::Plain(s) => tokio::time::timeout(std::time::Duration::from_secs(60 * 5), s.read(&mut b)).await.map_err(|_| anyhow!("timeout"))??,
                Stream::Tls(s) => tokio::time::timeout(std::time::Duration::from_secs(60 * 5), s.read(&mut b)).await.map_err(|_| anyhow!("timeout"))??,
            };
            if n == 0 { return Ok(None); }
            self.buf.extend_from_slice(&b[..n]);
        }
    }
    async fn write(&mut self, data: &[u8]) -> Result<()> {
        match self.stream_mut() {
            Stream::Plain(s) => s.write_all(data).await?,
            Stream::Tls(s) => s.write_all(data).await?,
        }
        Ok(())
    }
}

struct Pop3Session {
    io: Pop3Io,
    opts: Arc<ServerOptions>,
    state: Arc<AppState>,
    username: String,
    authenticated: bool,
    is_secure: bool,
}

async fn handle(stream: TcpStream, opts: Arc<ServerOptions>, tls: Option<Arc<ServerConfig>>, state: Arc<AppState>) -> Result<()> {
    let mut io = Pop3Io { stream: Some(Stream::Plain(stream)), buf: Vec::new() };
    let mut is_secure = false;
    if opts.pop3_tls_mode == TlsMode::ImplicitTls {
        let Some(cfg) = tls else { return Ok(()) };
        let plain = match io.take() { Stream::Plain(s) => s, _ => unreachable!() };
        match TlsAcceptor::from(cfg).accept(plain).await {
            Ok(s) => { io.set(Stream::Tls(Box::new(s))); is_secure = true; }
            Err(_) => return Ok(()),
        }
    }
    let mut session = Pop3Session { io, opts, state, username: String::new(), authenticated: false, is_secure };
    session.io.write(b"+OK smtp4dev POP3 server ready\r\n").await?;
    loop {
        let Some(line) = session.io.read_line().await? else { break };
        if line.is_empty() { continue; }
        let mut parts = line.splitn(2, ' ');
        let verb = parts.next().unwrap_or("").to_ascii_uppercase();
        let arg = parts.next().map(str::trim).filter(|s| !s.is_empty());
        let result = match verb.as_str() {
            "USER" => session.cmd_user(arg).await,
            "PASS" => session.cmd_pass(arg).await,
            "STAT" => session.cmd_stat().await,
            "LIST" => session.cmd_list(arg).await,
            "UIDL" => session.cmd_uidl(arg).await,
            "RETR" => session.cmd_retr(arg).await,
            "DELE" => session.cmd_dele(arg).await,
            "RSET" => { session.io.write(b"+OK Reset state\r\n").await }
            "NOOP" => if session.authenticated { session.io.write(b"+OK\r\n").await } else { session.io.write(b"-ERR Not authenticated\r\n").await },
            "CAPA" => session.cmd_capa().await,
            "STLS" if session.opts.pop3_tls_mode == TlsMode::StartTls => session.cmd_stls().await,
            "QUIT" => { session.io.write(b"+OK Goodbye\r\n").await?; break; }
            _ => session.io.write(b"-ERR Unknown command\r\n").await,
        };
        if let Err(e) = result {
            let _ = session.io.write(format!("-ERR {e}\r\n").as_bytes()).await;
        }
    }
    Ok(())
}

impl Pop3Session {
    fn mailbox_name(&self) -> String {
        if !self.opts.authentication_required { return "Default".into(); }
        self.opts.users.iter().find(|u| u.username.eq_ignore_ascii_case(&self.username)).map(|u| u.default_mailbox.clone()).unwrap_or_else(|| "Default".into())
    }
    fn messages(&self) -> Result<Vec<MessageDb>> {
        self.state.db.messages_in_mailbox_with_status(&self.mailbox_name(), "INBOX")
    }
    async fn cmd_capa(&mut self) -> Result<()> {
        let mut caps = String::from("USER\r\nTOP\r\nUIDL\r\n");
        if self.opts.pop3_tls_mode == TlsMode::StartTls { caps.push_str("STLS\r\n"); }
        self.io.write(format!("+OK Capability list follows\r\n{caps}.\r\n").as_bytes()).await
    }
    async fn cmd_user(&mut self, arg: Option<&str>) -> Result<()> {
        let Some(name) = arg.filter(|s| !s.is_empty()) else { return self.io.write(b"-ERR Missing username\r\n").await; };
        self.username = name.to_string();
        self.io.write(format!("+OK user {} accepted\r\n", name).as_bytes()).await
    }
    async fn cmd_pass(&mut self, arg: Option<&str>) -> Result<()> {
        if self.username.is_empty() || arg.map(str::is_empty).unwrap_or(true) { return self.io.write(b"-ERR Authentication failed\r\n").await; }
        self.authenticated = true;
        self.io.write(b"+OK Authentication successful\r\n").await
    }
    async fn cmd_stat(&mut self) -> Result<()> {
        if !self.authenticated { return self.io.write(b"-ERR Not authenticated\r\n").await; }
        let msgs = self.messages()?;
        let total: usize = msgs.iter().map(|m| m.data.len()).sum();
        self.io.write(format!("+OK {} {}\r\n", msgs.len(), total).as_bytes()).await
    }
    async fn cmd_list(&mut self, arg: Option<&str>) -> Result<()> {
        if !self.authenticated { return self.io.write(b"-ERR Not authenticated\r\n").await; }
        let msgs = self.messages()?;
        match arg {
            None => {
                let mut out = format!("+OK {} messages:\r\n", msgs.len());
                for (i, m) in msgs.iter().enumerate() { out.push_str(&format!("{} {}\r\n", i + 1, m.data.len())); }
                out.push_str(".\r\n");
                self.io.write(out.as_bytes()).await
            }
            Some(a) => {
                let id: usize = a.parse().unwrap_or(0);
                if id >= 1 && id <= msgs.len() { self.io.write(format!("+OK {} {}\r\n", id, msgs[id - 1].data.len()).as_bytes()).await }
                else { self.io.write(b"-ERR no such message\r\n").await }
            }
        }
    }
    async fn cmd_uidl(&mut self, arg: Option<&str>) -> Result<()> {
        if !self.authenticated { return self.io.write(b"-ERR Not authenticated\r\n").await; }
        let msgs = self.messages()?;
        let uid = |m: &MessageDb| format!("{}-{}", m.id.simple(), m.data.len());
        match arg {
            None => {
                let mut out = format!("+OK {} messages\r\n", msgs.len());
                for (i, m) in msgs.iter().enumerate() { out.push_str(&format!("{} {}\r\n", i + 1, uid(m))); }
                out.push_str(".\r\n");
                self.io.write(out.as_bytes()).await
            }
            Some(a) => {
                let id: usize = a.parse().unwrap_or(0);
                if id >= 1 && id <= msgs.len() { self.io.write(format!("+OK {} {}\r\n", id, uid(&msgs[id - 1])).as_bytes()).await }
                else { self.io.write(b"-ERR no such message\r\n").await }
            }
        }
    }
    async fn cmd_retr(&mut self, arg: Option<&str>) -> Result<()> {
        if !self.authenticated { return self.io.write(b"-ERR Not authenticated\r\n").await; }
        let Some(a) = arg else { return self.io.write(b"-ERR Invalid message id\r\n").await; };
        let Ok(id) = a.parse::<usize>() else { return self.io.write(b"-ERR Invalid message id\r\n").await; };
        let msgs = self.messages()?;
        if id < 1 || id > msgs.len() { return self.io.write(b"-ERR No such message\r\n").await; }
        let data = &msgs[id - 1].data;
        self.io.write(format!("+OK {} octets\r\n", data.len()).as_bytes()).await?;
        let mut out = Vec::with_capacity(data.len() + 16);
        let mut at_line_start = true;
        for &b in data {
            if at_line_start && b == b'.' { out.push(b'.'); }
            out.push(b);
            at_line_start = b == b'\n';
        }
        if !data.is_empty() && !data.ends_with(b"\r\n") { out.extend_from_slice(b"\r\n"); }
        out.extend_from_slice(b".\r\n");
        self.io.write(&out).await
    }
    async fn cmd_dele(&mut self, arg: Option<&str>) -> Result<()> {
        if !self.authenticated { return self.io.write(b"-ERR Not authenticated\r\n").await; }
        let Some(a) = arg else { return self.io.write(b"-ERR Invalid message id\r\n").await; };
        let Ok(id) = a.parse::<usize>() else { return self.io.write(b"-ERR Invalid message id\r\n").await; };
        let msgs = self.messages()?;
        if id < 1 || id > msgs.len() { return self.io.write(b"-ERR No such message\r\n").await; }
        let target = &msgs[id - 1];
        let mailbox = self.mailbox_name();
        self.state.db.delete_message(target.id)?;
        self.state.notify("messageschanged", vec![serde_json::json!(mailbox)]);
        self.io.write(format!("+OK message {} deleted\r\n", id).as_bytes()).await
    }
    async fn cmd_stls(&mut self) -> Result<()> {
        if self.is_secure { return self.io.write(b"-ERR TLS handshake failed\r\n").await; }
        let Some(tls) = (match self.opts.pop3_tls_mode {
            TlsMode::StartTls => crate::smtp::build_tls_config(&self.opts).ok().map(Arc::new),
            _ => None,
        }) else { return self.io.write(b"-ERR TLS certificate unavailable\r\n").await; };
        self.io.write(b"+OK Begin TLS negotiation\r\n").await?;
        let plain = match self.io.take() { Stream::Plain(s) => s, _ => unreachable!() };
        match TlsAcceptor::from(tls).accept(plain).await {
            Ok(s) => { self.io.set(Stream::Tls(Box::new(s))); self.is_secure = true; Ok(()) }
            Err(_) => { self.io.write(b"-ERR TLS handshake failed\r\n").await }
        }
    }
}
