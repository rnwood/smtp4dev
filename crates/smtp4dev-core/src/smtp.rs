//! SMTP server implementing the Rnwood.SmtpServer wire behaviour and smtp4dev host hooks.
use crate::config::{ServerOptions, TlsMode};
use crate::db::{NewMessage, SessionDb, SpamUpdate};
use crate::mime;
use crate::model::*;
use crate::relay;
use crate::runtime::AppState;
use crate::scripting::{AuthResult, CredentialAction, HookAction, ScriptSmtpResponse};
use anyhow::{anyhow, bail, Context, Result};
use base64::Engine as _;
use chrono::Utc;
use hmac::{Hmac, Mac};
use md5::{Digest, Md5};
use regex::Regex;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::ServerConfig;
use serde_json::{json, Value};
use socket2::{Domain, Protocol, Socket, Type};
use std::io::Cursor;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use tokio_rustls::{server::TlsStream, TlsAcceptor};
use uuid::Uuid;

pub struct SmtpServer {
    listeners: Vec<TcpListener>,
    pub port: u16,
    pub bound_desc: String,
    inner: Arc<SmtpInner>,
}

struct SmtpInner {
    opts: ServerOptions,
    tls: Option<Arc<ServerConfig>>,
}

fn bind_listener(ip: IpAddr, port: u16, dual_stack: bool) -> Result<TcpListener> {
    let domain = match ip {
        IpAddr::V4(_) => Domain::IPV4,
        IpAddr::V6(_) => Domain::IPV6,
    };
    let socket = Socket::new(domain, Type::STREAM, Some(Protocol::TCP))?;
    if ip.is_ipv6() {
        socket.set_only_v6(!dual_stack)?;
    }
    socket.set_reuse_address(true)?;
    let addr = SocketAddr::new(ip, port);
    socket.bind(&addr.into())?;
    socket.listen(128)?;
    socket.set_nonblocking(true)?;
    let std_listener: std::net::TcpListener = socket.into();
    Ok(TcpListener::from_std(std_listener)?)
}

async fn bind_smtp_listeners(opts: &ServerOptions) -> Result<(Vec<TcpListener>, u16, String)> {
    let bind_addr = if let Some(b) = opts.bind_address.as_deref().filter(|s| !s.trim().is_empty()) {
        b.parse::<IpAddr>().map_err(|_| anyhow!("Invalid bind address: {b}"))?
    } else if opts.allow_remote_connections {
        if !opts.disable_ipv6 { IpAddr::V6(Ipv6Addr::UNSPECIFIED) } else { IpAddr::V4(Ipv4Addr::UNSPECIFIED) }
    } else {
        IpAddr::V4(Ipv4Addr::LOCALHOST)
    };
    let mut listeners = Vec::new();
    if opts.bind_address.is_none() && !opts.allow_remote_connections && !opts.disable_ipv6 {
        let l6 = bind_listener(IpAddr::V6(Ipv6Addr::LOCALHOST), opts.port as u16, true)?;
        let port = l6.local_addr()?.port();
        listeners.push(l6);
        if let Ok(l4) = bind_listener(IpAddr::V4(Ipv4Addr::LOCALHOST), port, false) { listeners.push(l4); }
    } else {
        let dual = bind_addr.is_ipv6() && opts.bind_address.is_none() && opts.allow_remote_connections;
        let l = bind_listener(bind_addr, opts.port as u16, dual)?;
        let port = l.local_addr()?.port();
        listeners.push(l);
        return Ok((listeners, port, format!("{bind_addr}")));
    }
    let port = listeners[0].local_addr()?.port();
    Ok((listeners, port, "loopback".into()))
}

impl SmtpServer {
    pub async fn bind(opts: &ServerOptions) -> Result<Self> {
        let (listeners, port, desc) = bind_smtp_listeners(opts).await?;
        let tls = if opts.tls_mode != TlsMode::None { Some(Arc::new(build_tls_config(opts)?)) } else { None };
        let inner = Arc::new(SmtpInner { opts: opts.clone(), tls });
        Ok(Self { listeners, port, bound_desc: desc, inner })
    }

    pub async fn run(self, state: Arc<AppState>, mut shutdown: watch::Receiver<bool>) {
        let mut joins = Vec::new();
        for listener in self.listeners {
            let inner = self.inner.clone();
            let state = state.clone();
            joins.push(tokio::spawn(async move { accept_loop(listener, inner, state).await; }));
        }
        let _ = shutdown.changed().await;
        for j in joins { j.abort(); }
    }
}

async fn accept_loop(listener: TcpListener, inner: Arc<SmtpInner>, state: Arc<AppState>) {
    loop {
        match listener.accept().await {
            Ok((stream, peer)) => {
                let _ = stream.set_nodelay(true);
                let inner = inner.clone();
                let state = state.clone();
                tokio::spawn(async move {
                    let _ = connection_task(stream, peer, inner, state).await;
                });
            }
            Err(e) => { tokio::time::sleep(Duration::from_millis(50)).await; let _ = e; }
        }
    }
}

pub fn build_tls_config(opts: &ServerOptions) -> Result<ServerConfig> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let loaded = load_or_generate_certificate(opts)?;
    let config = ServerConfig::builder().with_no_client_auth().with_single_cert(loaded.certs, loaded.key).context("Building TLS server config")?;
    Ok(config)
}

fn load_or_generate_certificate(opts: &ServerOptions) -> Result<crate::certstore::LoadedCertificate> {
    let thumbprint = opts.tls_certificate_store_thumbprint.as_deref().unwrap_or("").trim();
    if !thumbprint.is_empty() {
        return crate::certstore::load_store(Some(thumbprint), None, "My", "LocalMachine")
            .map_err(|_| anyhow!("No certificate found on local machine for thumbprint {thumbprint}"));
    }
    let cert_path = opts.tls_certificate.as_deref().unwrap_or("").trim();
    if !cert_path.is_empty() {
        let cert_bytes = std::fs::read(cert_path).with_context(|| format!("Reading TLS certificate {cert_path}"))?;
        let key_path = opts.tls_certificate_private_key.as_deref().unwrap_or("").trim();
        if !key_path.is_empty() {
            let key_bytes = std::fs::read(key_path).with_context(|| format!("Reading TLS private key {key_path}"))?;
            if cert_bytes.starts_with(b"-----BEGIN") {
                return crate::certstore::load_pem(&cert_bytes, Some(&key_bytes));
            }
            let key = rustls_pemfile::private_key(&mut Cursor::new(&key_bytes))?
                .ok_or_else(|| anyhow!("Certificate at '{cert_path}' has no private key."))?;
            return Ok(crate::certstore::LoadedCertificate { certs: vec![CertificateDer::from(cert_bytes)], key });
        }
        if cert_bytes.starts_with(b"-----BEGIN") {
            return crate::certstore::load_pem(&cert_bytes, None)
                .map_err(|_| anyhow!("Certificate at '{cert_path}' has no private key."));
        }
        // PKCS#12/PFX files are not X.509 certificates; try the certificate parser first.
        if x509_parser::parse_x509_certificate(&cert_bytes).is_ok() {
            bail!("Certificate at '{cert_path}' has no private key.");
        }
        return crate::certstore::load_pfx(&cert_bytes, &opts.tls_certificate_password);
    }
    // Self-signed certificate generated and reused per hostname, mirroring CertificateHelper.
    let data_dir = std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."));
    let hostname = opts.host_name.clone();
    let pfx = data_dir.join("selfsigned-certificate.pfx");
    if pfx.is_file() {
        if let Ok(bytes) = std::fs::read(&pfx) {
            if let Ok(loaded) = crate::certstore::load_pfx(&bytes, "") {
                if let Some(first) = loaded.certs.first() {
                    if self_signed_matches(first.as_ref(), &hostname) {
                        return Ok(loaded);
                    }
                }
            }
        }
    }
    // Also accept DER/PEM self-signed certificate pairs written by earlier Rust builds.
    let cer = data_dir.join("selfsigned-certificate.cer");
    let keyfile = data_dir.join("selfsigned-certificate.key");
    if cer.is_file() && keyfile.is_file() {
        if let (Ok(cert_bytes), Ok(key_bytes)) = (std::fs::read(&cer), std::fs::read(&keyfile)) {
            let loaded = if cert_bytes.starts_with(b"-----BEGIN") {
                crate::certstore::load_pem(&cert_bytes, Some(&key_bytes))
            } else {
                rustls_pemfile::private_key(&mut Cursor::new(&key_bytes))
                    .ok()
                    .flatten()
                    .map(|key| crate::certstore::LoadedCertificate { certs: vec![CertificateDer::from(cert_bytes.clone())], key })
                    .ok_or_else(|| anyhow!("Self-signed private key file contains no private key"))
            };
            if let Ok(loaded) = loaded {
                if let Some(first) = loaded.certs.first() {
                    if self_signed_matches(first.as_ref(), &hostname) {
                        if !pfx.exists() {
                            let key_der = loaded.key.secret_der().to_vec();
                            if let Ok(pfx_bytes) = crate::certstore::write_pfx(first.as_ref(), &key_der) {
                                let _ = std::fs::write(&pfx, pfx_bytes);
                            }
                        }
                        return Ok(loaded);
                    }
                }
            }
        }
    }
    let certified = rcgen::generate_simple_self_signed(vec![hostname.clone()]).map_err(|e| anyhow!("Generating self-signed certificate failed: {e}"))?;
    let cert_der: CertificateDer<'static> = certified.cert.der().clone();
    let key_der = certified.signing_key.serialize_der();
    let key_pem = certified.signing_key.serialize_pem();
    let _ = std::fs::write(&cer, certified.cert.der().as_ref());
    let _ = std::fs::write(&keyfile, key_pem);
    if let Ok(pfx_bytes) = crate::certstore::write_pfx(cert_der.as_ref(), &key_der) {
        let _ = std::fs::write(&pfx, pfx_bytes);
    }
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_der));
    Ok(crate::certstore::LoadedCertificate { certs: vec![cert_der], key })
}

fn self_signed_matches(cert_der: &[u8], hostname: &str) -> bool {
    let Ok((_, cert)) = x509_parser::parse_x509_certificate(cert_der) else { return false; };
    if cert.subject().to_string() != format!("CN={hostname}") {
        return false;
    }
    let now = chrono::Utc::now().timestamp();
    if cert.validity().not_after.timestamp() < now + 30 * 86400 {
        return false;
    }
    let mut san_match = false;
    for ext in cert.extensions() {
        if let x509_parser::extensions::ParsedExtension::SubjectAlternativeName(san) = ext.parsed_extension() {
            for name in &san.general_names {
                if let x509_parser::extensions::GeneralName::DNSName(dns) = name {
                    if dns.eq_ignore_ascii_case(hostname) {
                        san_match = true;
                    }
                }
            }
        }
    }
    san_match
}

// ---------------------------------------------------------------------------
// Connection stream helper
// ---------------------------------------------------------------------------

enum SmtpStream {
    Plain(TcpStream),
    Tls(Box<TlsStream<TcpStream>>),
}

impl SmtpStream {
    async fn read_chunk(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            SmtpStream::Plain(s) => s.read(buf).await,
            SmtpStream::Tls(s) => s.read(buf).await,
        }
    }
    async fn write_all(&mut self, data: &[u8]) -> std::io::Result<()> {
        match self {
            SmtpStream::Plain(s) => s.write_all(data).await,
            SmtpStream::Tls(s) => s.write_all(data).await,
        }
    }
    async fn shutdown(&mut self) {
        match self {
            SmtpStream::Plain(s) => { let _ = s.shutdown().await; }
            SmtpStream::Tls(s) => { let _ = s.shutdown().await; }
        }
    }
}

struct Wire {
    stream: Option<SmtpStream>,
    buf: Vec<u8>,
    last_line_had_bare_lf: bool,
}

impl Wire {
    fn new(stream: SmtpStream) -> Self { Self { stream: Some(stream), buf: Vec::new(), last_line_had_bare_lf: false } }
    fn stream_mut(&mut self) -> &mut SmtpStream { self.stream.as_mut().expect("wire stream") }
    fn take_stream(&mut self) -> SmtpStream { self.stream.take().expect("wire stream") }
    fn set_stream(&mut self, stream: SmtpStream) { self.stream = Some(stream); }

    async fn read_line_bytes(&mut self) -> Result<Vec<u8>> {
        loop {
            if let Some(pos) = self.buf.iter().position(|b| *b == b'\n') {
                let line_with_ending: Vec<u8> = self.buf.drain(..=pos).collect();
                let before_lf = if line_with_ending.len() >= 2 { line_with_ending[line_with_ending.len() - 2] } else { 0 };
                self.last_line_had_bare_lf = before_lf != b'\r';
                let mut data: Vec<u8> = line_with_ending[..line_with_ending.len() - 1].iter().copied().filter(|b| *b != b'\r').collect();
                if data.len() > 64 * 1024 { bail!("Line too long"); }
                data.shrink_to_fit();
                return Ok(data);
            }
            if self.buf.len() > 64 * 1024 { bail!("Line too long"); }
            let mut chunk = [0u8; 4096];
            let n = tokio::time::timeout(Duration::from_secs(30), self.stream_mut().read_chunk(&mut chunk)).await.map_err(|_| anyhow!("Connection read timeout"))??;
            if n == 0 { bail!("Connection closed unexpectedly"); }
            self.buf.extend_from_slice(&chunk[..n]);
        }
    }

    async fn read_line(&mut self) -> Result<String> {
        let data = self.read_line_bytes().await?;
        match String::from_utf8(data.clone()) {
            Ok(s) => Ok(s),
            Err(_) => {
                // Fallback encoding iso-8859-1
                let (s, _, _) = encoding_rs::WINDOWS_1252.decode(&data);
                Ok(s.into_owned())
            }
        }
    }

    async fn write_line(&mut self, text: &str) -> Result<()> {
        self.stream_mut().write_all(format!("{text}\r\n").as_bytes()).await?;
        Ok(())
    }
}

#[derive(Clone)]
struct SessionState {
    id: Uuid,
    db: SessionDb,
    authenticated: bool,
    credential_username: Option<String>,
    credential_kind: Option<String>,
    client_name: Option<String>,
    secure: bool,
    log: String,
    completed_normally: bool,
    auth_failed_once: bool,
}

impl SessionState {
    fn append_log(&mut self, line: &str) {
        self.log.push_str(line.trim_end());
        self.log.push_str("\r\n");
    }
    fn client_address(&self) -> String { self.db.client_address.clone().unwrap_or_default() }
    fn as_api_session(&self) -> Value {
        json!({
            "id": self.id,
            "clientAddress": self.db.client_address,
            "clientName": self.client_name,
            "errorType": self.db.session_error_type.map(session_error_type_name),
            "startDate": self.db.start_date,
            "error": self.db.session_error,
            "warnings": []
        })
    }
}

fn session_error_type_name(v: i32) -> &'static str {
    match v { 1 => "NetworkError", 2 => "UnexpectedException", 3 => "ServerShutdown", _ => "None" }
}

struct InFlight {
    from: String,
    recipients: Vec<String>,
    received_date: chrono::DateTime<Utc>,
    data: Vec<u8>,
    declared_size: Option<i64>,
    eight_bit: Option<bool>,
    secure: bool,
    has_bare_lf: bool,
}

struct Conn {
    wire: Wire,
    inner: Arc<SmtpInner>,
    state: Arc<AppState>,
    session: SessionState,
    message: Option<InFlight>,
    bad_commands: i32,
    closed: bool,
}

enum VerbError {
    /// SmtpServerException with response (caught and written)
    Response(u16, String),
    /// Drop connection immediately (disconnect script)
    Disconnect,
    /// Fatal protocol/network error
    Fatal(anyhow::Error),
}

impl From<anyhow::Error> for VerbError {
    fn from(e: anyhow::Error) -> Self { VerbError::Fatal(e) }
}

async fn connection_task(stream: TcpStream, peer: SocketAddr, inner: Arc<SmtpInner>, state: Arc<AppState>) -> Result<()> {
    let start = Utc::now();
    let db_session = SessionDb {
        id: Uuid::new_v4(),
        start_date: start,
        client_address: Some(peer.ip().to_string()),
        client_name: None,
        log: Some(String::new()),
        number_of_messages: 0,
        session_error_type: Some(0),
        ..Default::default()
    };
    let session_id = db_session.id;
    let keep_sessions = inner.opts.number_of_sessions_to_keep;
    let _ = state.db.insert_session(&db_session, keep_sessions);

    let mut session = SessionState {
        id: session_id,
        db: db_session,
        authenticated: false,
        credential_username: None,
        credential_kind: None,
        client_name: None,
        secure: false,
        log: String::new(),
        completed_normally: false,
        auth_failed_once: false,
    };
    state.log.info_detailed(
        "Rnwood.Smtp4dev.Server.Smtp4devServer",
        format!("SMTP session started. ClientAddress: \"{}\"", peer.ip()),
        format!("SMTP session started. ClientAddress: {}", peer.ip()),
    );
    state.notify("sessionupdated", vec![json!(session_id)]);

    let mut wire = Wire::new(SmtpStream::Plain(stream));
    if inner.opts.tls_mode == TlsMode::ImplicitTls {
        let Some(tls) = inner.tls.clone() else { return Ok(()) };
        let acceptor = TlsAcceptor::from(tls);
        let tcp = match wire.take_stream() { SmtpStream::Plain(s) => s, SmtpStream::Tls(_) => unreachable!() };
        match acceptor.accept(tcp).await {
            Ok(tls_stream) => {
                wire.set_stream(SmtpStream::Tls(Box::new(tls_stream)));
                session.secure = true;
                session.db.client_address = Some(peer.ip().to_string());
            }
            Err(e) => {
                state.log.warn("Rnwood.Smtp4dev.Server.Smtp4devServer", format!("SMTP implicit TLS handshake failed: {e}"));
                finalize_session(&state, &mut session, Some(e.to_string()), Some(1), keep_sessions).await;
                return Ok(());
            }
        }
    }

    let mut conn = Conn { wire, inner, state: state.clone(), session, message: None, bad_commands: 0, closed: false };
    let greeting = format!("{} smtp4dev ready", conn.inner.opts.host_name);
    if let Err(e) = conn.write_response(220, &greeting).await {
        finalize_session(&conn.state, &mut conn.session, Some(e.to_string()), Some(1), keep_sessions).await;
        return Ok(());
    }
    if conn.inner.opts.tls_mode == TlsMode::ImplicitTls { conn.session.secure = true; }

    let mut failure: Option<(String, i32)> = None;
    while !conn.closed {
        let line = match conn.wire.read_line().await {
            Ok(l) => l,
            Err(e) => {
                if !conn.session.completed_normally { failure = Some((e.to_string(), 1)); }
                break;
            }
        };
        conn.session.append_log(&line);
        let cmd = SmtpCommand::parse(&line);
        // CommandValidationExpression runs for every command line.
        let sh = conn.state.scripting_host().await;
        if sh.has_validate_command() {
            let session_json = conn.session.as_api_session();
            let command_json = json!({
                "verb": cmd.verb,
                "argumentsText": cmd.arguments,
                "isValid": cmd.is_valid,
                "isEmpty": true,
                "text": line
            });
            match sh.validate_command(command_json, session_json) {
                HookAction::Accept => {}
                HookAction::Response(resp) => {
                    if let Err(e) = conn.write_response(resp.code, &resp.message).await {
                        failure = Some((e.to_string(), 1));
                        break;
                    }
                    continue;
                }
                HookAction::Disconnect => {
                    failure = Some(("Closed by scripting expression".into(), 1));
                    break;
                }
            }
        }
        let mut bad = false;
        if cmd.is_valid {
            match conn.process_command(&cmd).await {
                Ok(recognized) => { bad = !recognized; }
                Err(VerbError::Response(code, msg)) => {
                    if let Err(e) = conn.write_response(code, &msg).await { failure = Some((e.to_string(), 1)); break; }
                }
                Err(VerbError::Disconnect) => {
                    failure = Some(("Closed by scripting expression".into(), 1));
                    break;
                }
                Err(VerbError::Fatal(e)) => { failure = Some((e.to_string(), 2)); break; }
            }
        } else if !cmd.is_empty {
            bad = true;
        }
        if bad {
            conn.bad_commands += 1;
            if conn.bad_commands >= 10 {
                let _ = conn.write_response(221, "Too many bad commands. Bye!").await;
                conn.closed = true;
            } else if let Err(e) = conn.write_response(500, "Command unrecognised").await {
                failure = Some((e.to_string(), 1));
                break;
            }
        } else {
            conn.bad_commands = 0;
        }
    }
    let _ = conn.wire.stream_mut().shutdown().await;
    let (err, err_type) = match failure {
        Some((m, t)) => (Some(m), Some(t)),
        None => (conn.session.db.session_error.clone(), conn.session.db.session_error_type),
    };
    finalize_session(&state, &mut conn.session, err, err_type, keep_sessions).await;
    Ok(())
}

async fn finalize_session(state: &AppState, session: &mut SessionState, error: Option<String>, error_type: Option<i32>, keep_sessions: i32) {
    session.db.client_name = session.client_name.clone();
    session.db.log = Some(session.log.clone());
    session.db.end_date = Some(Utc::now());
    session.db.session_error = error;
    // The reference SMTP library stores the non-nullable SessionErrorType enum
    // (0 == None) for every session, so the API serializes "None" normally.
    session.db.session_error_type = Some(error_type.unwrap_or(0));
    session.db.has_bare_line_feed = false;
    let _ = state.db.update_session(&session.db);
    let _ = state.db.trim_sessions(keep_sessions);
    let client = session.db.client_address.clone().unwrap_or_default();
    let now = Utc::now();
    let duration_ms = (now - session.db.start_date).num_microseconds().unwrap_or(0) as f64 / 1000.0;
    state.log.info_detailed(
        "Rnwood.Smtp4dev.Server.Smtp4devServer",
        format!("SMTP session completed. ClientAddress: \"{client}\", MessageCount: {}, Duration: {duration_ms:.4}ms", session.db.number_of_messages),
        format!("SMTP session completed. ClientAddress: {client}, MessageCount: {}, Duration: {duration_ms:.4}ms", session.db.number_of_messages),
    );
    state.notify("sessionupdated", vec![json!(session.id)]);
    state.notify("sessionschanged", vec![]);
}

impl Conn {
    async fn write_response(&mut self, code: u16, message: &str) -> Result<()> {
        let lines: Vec<&str> = message.split("\r\n").collect();
        let mut out = String::new();
        for (idx, line) in lines.iter().enumerate() {
            if idx + 1 == lines.len() {
                if line.is_empty() { out.push_str(&format!("{code}")); }
                else { out.push_str(&format!("{code} {line}")); }
            } else {
                out.push_str(&format!("{code}-{line}"));
            }
            out.push_str("\r\n");
        }
        let trimmed = out.trim_end();
        self.session.append_log(trimmed);
        self.wire.stream_mut().write_all(out.as_bytes()).await?;
        Ok(())
    }

    async fn reject(&mut self, code: u16, message: &str) -> Result<()> {
        self.write_response(code, message).await
    }

    fn ehlo_keywords(&self) -> Vec<String> {
        let o = &self.inner.opts;
        let mut kw = Vec::new();
        kw.push("8BITMIME".into());
        match o.max_message_size {
            Some(m) if m >= 0 => kw.push(format!("SIZE={m}")),
            _ => kw.push("SIZE".into()),
        }
        kw.push("SMTPUTF8".into());
        if !self.session.secure && o.tls_mode == TlsMode::StartTls {
            kw.push("STARTTLS".into());
        }
        let auth = self.enabled_auth_mechanisms();
        if !auth.is_empty() {
            kw.push(format!("AUTH={}", auth.join(" ")));
            kw.push(format!("AUTH {}", auth.join(" ")));
        }
        kw
    }

    fn enabled_auth_mechanisms(&self) -> Vec<String> {
        let raw = if self.session.secure { &self.inner.opts.smtp_enabled_auth_types_when_secure_connection } else { &self.inner.opts.smtp_enabled_auth_types_when_not_secure_connection };
        let enabled: Vec<String> = raw.split(',').map(|s| s.trim().to_ascii_uppercase()).filter(|s| !s.is_empty()).collect();
        // Enumeration order in AuthMechanisms.All(): CRAM-MD5, PLAIN, LOGIN, XOAUTH2.
        ["CRAM-MD5", "PLAIN", "LOGIN", "XOAUTH2"].iter().filter(|m| enabled.iter().any(|e| e.eq_ignore_ascii_case(m))).map(|s| s.to_string()).collect()
    }

    async fn read_auth_line(&mut self) -> Result<Option<String>> {
        let line = self.wire.read_line().await?;
        self.session.append_log(&line);
        if line == "*" { return Ok(Some("*".into())); }
        Ok(Some(line))
    }

    async fn process_command(&mut self, cmd: &SmtpCommand) -> std::result::Result<bool, VerbError> {
        let verb_upper = cmd.verb.to_ascii_uppercase();
        match verb_upper.as_str() {
            "HELO" => {
                if self.session.client_name.as_deref().map(|s| !s.is_empty()).unwrap_or(false) {
                    self.write_response(503, "You already said HELO").await?;
                } else {
                    self.session.client_name = Some(cmd.arguments.clone());
                    self.write_response(250, "Nice to meet you").await?;
                }
            }
            "EHLO" => {
                self.session.client_name = Some(cmd.arguments.clone());
                let mut msg = String::from("Nice to meet you.");
                for k in self.ehlo_keywords() { msg.push_str("\r\n"); msg.push_str(&k); }
                self.write_response(250, &msg).await?;
            }
            "QUIT" => {
                self.write_response(221, "Goodbye").await?;
                self.session.completed_normally = true;
                self.closed = true;
                let _ = self.wire.stream_mut().shutdown().await;
            }
            "NOOP" => self.write_response(250, "Successfully did nothing").await?,
            "RSET" => { self.message = None; self.write_response(250, "Rset completed").await?; }
            "MAIL" => self.mail_verb(cmd).await?,
            "RCPT" => self.rcpt_verb(cmd).await?,
            "DATA" => self.data_verb().await?,
            "STARTTLS" => {
                if self.inner.opts.tls_mode != TlsMode::StartTls {
                    return Ok(false);
                }
                self.starttls_verb().await?
            }
            "AUTH" => self.auth_verb(cmd).await?,
            _ => return Ok(false),
        }
        Ok(true)
    }

    async fn mail_verb(&mut self, cmd: &SmtpCommand) -> std::result::Result<(), VerbError> {
        let sub = SmtpCommand::parse(&cmd.arguments);
        if !sub.verb.eq_ignore_ascii_case("FROM") {
            self.write_response(504, &format!("Subcommand {} not implemented", sub.verb)).await?;
            return Ok(());
        }
        if self.message.is_some() {
            self.write_response(503, "You already told me who the message was from").await?;
            return Ok(());
        }
        if sub.arguments.is_empty() {
            self.write_response(501, "Must specify from address or <>").await?;
            return Ok(());
        }
        let args = split_arguments(&sub.arguments);
        let Some(first) = args.first() else { self.write_response(501, "Must specify from address or <>").await?; return Ok(()); };
        if !first.starts_with('<') || !first.ends_with('>') || first.len() < 2 {
            self.write_response(501, "Must specify from address <address> or <>").await?;
            return Ok(());
        }
        let from = first[1..first.len() - 1].to_string();
        // Host hook OnMessageStart.
        if self.inner.opts.secure_connection_required && !self.session.secure {
            return Err(VerbError::Response(451, "Secure connection required".into()));
        }
        if self.inner.opts.authentication_required && !self.session.authenticated {
            return Err(VerbError::Response(530, "Authentication is required".into()));
        }
        let mut inflight = InFlight {
            from,
            recipients: Vec::new(),
            received_date: Utc::now(),
            data: Vec::new(),
            declared_size: None,
            eight_bit: None,
            secure: self.session.secure,
            has_bare_lf: false,
        };
        let mut param_error: Option<(u16, String)> = None;
        for token in args.iter().skip(1) {
            if token.is_empty() { continue; }
            let (key, value) = match token.split_once('=') { Some((k, v)) => (k, if v.is_empty() { None } else { Some(v) }), None => (token.as_str(), None) };
            match key.to_ascii_uppercase().as_str() {
                "SIZE" => {
                    // The reference server advertises SIZE but ignores the
                    // declared value (including malformed/non-positive values).
                    if let Some(size) = value.and_then(|v| v.parse::<i64>().ok()).filter(|s| *s > 0) {
                        inflight.declared_size = Some(size);
                    }
                }
                "BODY" => match value.map(|v| v.to_ascii_uppercase()) {
                    Some(v) if v == "8BITMIME" => inflight.eight_bit = Some(true),
                    Some(v) if v == "7BIT" => inflight.eight_bit = Some(false),
                    _ => { param_error = Some((501, "BODY parameter value invalid - must be either 7BIT or 8BITMIME".into())); }
                },
                "SMTPUTF8" => inflight.eight_bit = Some(true),
                "AUTH" => {
                    if value.is_none() {
                        param_error = Some((501, "AUTH parameter must have a value or <>".into()));
                    }
                }
                other => {
                    if param_error.is_none() { param_error = Some((501, format!("Parameter {other} is not recognised"))); }
                }
            }
            if param_error.is_some() { break; }
        }
        if let Some((c, m)) = param_error {
            self.message = None;
            return Err(VerbError::Response(c, m));
        }
        self.message = Some(inflight);
        self.write_response(250, "New message started").await?;
        Ok(())
    }

    async fn rcpt_verb(&mut self, cmd: &SmtpCommand) -> std::result::Result<(), VerbError> {
        let sub = SmtpCommand::parse(&cmd.arguments);
        if !sub.verb.eq_ignore_ascii_case("TO") {
            self.write_response(504, &format!("Subcommand {} not implemented", sub.verb)).await?;
            return Ok(());
        }
        if self.message.is_none() {
            self.write_response(503, "No current message").await?;
            return Ok(());
        }
        let arg = &sub.arguments;
        if arg == "<>" || !arg.starts_with('<') || !arg.ends_with('>') || arg.len() < 2 {
            self.write_response(501, "Must specify to address <address>").await?;
            return Ok(());
        }
        let address = arg[1..arg.len() - 1].to_string();
        // RecipientValidationExpression hook.
        let sh = self.state.scripting_host().await;
        if !sh.recipient_validation_expression.trim().is_empty() {
            let session_json = self.session.as_api_session();
            match sh.validate_recipient(&address, session_json) {
                HookAction::Accept => {}
                HookAction::Response(resp) => return Err(VerbError::Response(resp.code, resp.message)),
                HookAction::Disconnect => return Err(VerbError::Disconnect),
            }
        }
        if let Some(m) = &mut self.message { m.recipients.push(address); }
        self.write_response(250, "Recipient accepted").await?;
        Ok(())
    }

    async fn data_verb(&mut self) -> std::result::Result<(), VerbError> {
        let Some(mut inflight) = self.message.take() else {
            self.write_response(503, "Bad sequence of commands").await?;
            return Ok(());
        };
        inflight.secure = self.session.secure;
        inflight.has_bare_lf = false;
        let max_size = self.inner.opts.max_message_size;
        self.write_response(354, "End message with period").await?;
        self.session.append_log("[message data omitted]");
        let mut first_line = true;
        let mut message_size: i64 = 0;
        let mut exceeded = false;
        let mut lines: Vec<Vec<u8>> = Vec::new();
        loop {
            let mut data = match self.wire.read_line_bytes().await {
                Ok(d) => d,
                Err(e) => { return Err(VerbError::Fatal(e)); }
            };
            if data == b"." { break; }
            if data.first() == Some(&b'.') { data.remove(0); }
            if self.wire.last_line_had_bare_lf { inflight.has_bare_lf = true; }
            let additional = data.len() as i64 + if first_line { 0 } else { 2 };
            if let Some(max) = max_size.filter(|m| *m > 0) {
                if additional > max - message_size { exceeded = true; break; }
            }
            if !first_line { message_size += 2; }
            message_size += data.len() as i64;
            lines.push(data);
            first_line = false;
        }
        if exceeded {
            self.write_response(552, "Message exceeds fixed size limit").await?;
            self.closed = true;
            return Ok(());
        }
        let mut raw = Vec::new();
        for (idx, line) in lines.iter().enumerate() {
            if idx > 0 { raw.extend_from_slice(b"\r\n"); }
            raw.extend_from_slice(line);
        }
        inflight.data = raw;
        // Optional MessageValidationExpression before acceptance.
        let converted = mime::convert_message(&inflight.data, Some(&inflight.from), &inflight.recipients, &inflight.recipients, inflight.secure, inflight.eight_bit.unwrap_or(false), inflight.has_bare_lf, inflight.received_date)
            .map_err(|e| VerbError::Fatal(e.into()))?;
        let sh = self.state.scripting_host().await;
        if sh.has_validate_message() {
            let id = converted.id;
            let temp_db = db_message_from_new(&converted, id);
            let api_message = mime::build_message_dto(&temp_db);
            let session_json = self.session.as_api_session();
            match sh.validate_message(serde_json::to_value(&api_message).unwrap_or(Value::Null), session_json) {
                HookAction::Accept => {}
                HookAction::Response(resp) => {
                    self.message = None;
                    return Err(VerbError::Response(resp.code, resp.message));
                }
                HookAction::Disconnect => {
                    self.message = None;
                    return Err(VerbError::Disconnect);
                }
            }
        }
        self.write_response(250, "Mail accepted").await?;
        self.message = None;
        let client = self.session.db.client_address.clone().unwrap_or_default();
        let recipients_joined = inflight.recipients.join(", ");
        let secure_display = if inflight.secure { "True" } else { "False" };
        let secure_formatted = if inflight.secure { "true" } else { "false" };
        // Reference session data count includes the final CRLF line terminator.
        let declared_size = inflight.data.len() + 2;
        self.state.log.info_detailed(
            "Rnwood.Smtp4dev.Server.Smtp4devServer",
            format!("SMTP message received. ClientAddress: \"{client}\", From: \"{}\", To: \"{recipients_joined}\", SecureConnection: {secure_display}, DeclaredSize: {declared_size}", inflight.from),
            format!("SMTP message received. ClientAddress: {client}, From: {}, To: {recipients_joined}, SecureConnection: {secure_formatted}, DeclaredSize: {declared_size}", inflight.from),
        );
        self.commit_message(inflight, converted).await.map_err(VerbError::Fatal)?;
        Ok(())
    }

    async fn commit_message(&mut self, inflight: InFlight, converted: NewMessage) -> Result<()> {
        self.session.db.number_of_messages += 1;
        if inflight.has_bare_lf { self.session.db.has_bare_line_feed = true; }
        let groups = self.target_mailboxes(&inflight, &converted).await;
        if groups.is_empty() {
            self.state.log.warn("Rnwood.Smtp4dev.Server.Smtp4devServer", "Message delivery failed - no matching mailboxes");
            return Ok(());
        }
        for (mailbox_name, recipients) in groups {
            let recipient_json = serde_json::to_string(&recipients).unwrap_or_else(|_| "[]".into());
            self.state.log.info_detailed(
                "Rnwood.Smtp4dev.Server.Smtp4devServer",
                format!("Processing received message for mailbox '\"{mailbox_name}\"' for recipients '{recipient_json}'"),
                format!("Processing received message for mailbox '{mailbox_name}' for recipients '{recipient_json}'"),
            );
            let mailbox = self.state.db.ensure_mailbox_and_folders(&mailbox_name)?;
            let inbox = self.state.db.ensure_folder(&mailbox_name, "INBOX")?;
            let mut msg = mime::convert_message(&inflight.data, Some(&inflight.from), &inflight.recipients, &recipients, inflight.secure, inflight.eight_bit.unwrap_or(false), inflight.has_bare_lf, inflight.received_date)?;
            msg.mailbox_id = mailbox.id;
            msg.mailbox_folder_id = Some(inbox.id);
            msg.session_id = Some(self.session.id);
            msg.is_unread = true;
            msg.analysis_status = Some("pending".into());
            // automatic relay before insertion (like ProcessMessage)
            let relay_opts = self.state.relay_options().await;
            let mut relay_error: Option<String> = None;
            let mut relayed: Vec<relay::RelayedRecipient> = Vec::new();
            if relay_opts.is_enabled() {
                let temp_db = db_message_from_new(&msg, msg.id);
                let api_message = mime::build_message_dto(&temp_db);
                let session_json = self.session.as_api_session();
                let sh = self.state.scripting_host().await;
                let mut targets: Vec<String> = Vec::new();
                for r in inflight.recipients.iter() {
                    let normalized = r.trim().trim_start_matches('<').trim_end_matches('>').to_string();
                    if relay_opts.automatic_emails.iter().any(|a| a.eq_ignore_ascii_case(&normalized)) {
                        targets.push(normalized);
                    }
                    let api_val = serde_json::to_value(&api_message).unwrap_or(Value::Null);
                    for extra in sh.get_auto_relay_recipients(api_val, r, session_json.clone()) {
                        targets.push(extra.trim().trim_start_matches('<').trim_end_matches('>').to_string());
                    }
                }
                targets.sort_by_key(|s| s.to_ascii_lowercase());
                targets.dedup_by_key(|s| s.to_ascii_lowercase());
                let (relayed_res, errors) = relay::relay_captured_message(&relay_opts, &msg.data, &relay_opts.sender_address, &targets).await;
                relayed = relayed_res;
                if !errors.is_empty() {
                    relay_error = Some(errors.into_iter().map(|(a, e)| format!("{a}: {e}")).collect::<Vec<_>>().join("\n"));
                }
            }
            msg.relay_error = relay_error;
            let inserted = self.state.db.insert_message(msg, self.inner.opts.number_of_messages_to_keep)?;
            for r in &relayed {
                let _ = self.state.db.add_relay(inserted.id, &r.email);
            }
            self.state.notify("messageschanged", vec![json!(mailbox_name)]);
            self.state.log.info_detailed(
                "Rnwood.Smtp4dev.Server.Smtp4devServer",
                format!("Message processing completed. MessageId: {}, Mailbox: \"{mailbox_name}\", ImapUid: {}", inserted.id, inserted.imap_uid),
                format!("Message processing completed. MessageId: \"{}\", Mailbox: {mailbox_name}, ImapUid: {}", inserted.id, inserted.imap_uid),
            );
            self.state.analysis_queue.enqueue(inserted.id, false);
            self.state.deliver_to_stdout_if_needed(&mailbox_name, &inserted.data).await;
        }
        Ok(())
    }

    async fn target_mailboxes(&self, inflight: &InFlight, converted: &NewMessage) -> Vec<(String, Vec<String>)> {
        let opts = &self.inner.opts;
        let authenticated_username = if self.session.authenticated && matches!(self.session.credential_kind.as_deref(), Some("USERNAME_PASSWORD") | Some("CRAMMD5") | Some("USERNAME_ACESSTOKEN")) {
            self.session.credential_username.clone()
        } else { None };
        let user_default_mailbox = authenticated_username.as_ref().and_then(|u| opts.users.iter().find(|x| x.username.eq_ignore_ascii_case(u)).map(|x| x.default_mailbox.clone()));
        let mut groups: std::collections::BTreeMap<String, Vec<String>> = std::collections::BTreeMap::new();
        if opts.deliver_messages_to_users_default_mailbox {
            if let Some(uname) = authenticated_username.as_ref().filter(|u| !u.trim().is_empty()) {
                let user_mb = opts.users.iter().find(|x| x.username.eq_ignore_ascii_case(uname)).map(|x| x.default_mailbox.clone()).unwrap_or_else(|| "Default".into());
                if !user_mb.eq_ignore_ascii_case("Default") && opts.mailboxes.iter().any(|m| m.name.eq_ignore_ascii_case(&user_mb)) {
                    groups.insert(user_mb, inflight.recipients.clone());
                    return groups.into_iter().collect();
                }
                groups.insert("Default".into(), inflight.recipients.clone());
                return groups.into_iter().collect();
            }
        }
        let need_headers = opts.mailboxes.iter().any(|m| !m.header_filters.is_empty());
        let mut headers = std::collections::HashMap::<String, String>::new();
        if need_headers {
            if let Ok(parsed) = mailparse::parse_mail(&inflight.data) {
                for h in &parsed.headers {
                    let key = h.get_key().to_ascii_lowercase();
                    if !headers.contains_key(&key) { headers.insert(key, h.get_value()); }
                }
            }
        }
        let mut candidates = opts.mailboxes.clone();
        candidates.push(MailboxOptions { name: "Default".into(), recipients: "*".into(), ..Default::default() });
        for recipient in &inflight.recipients {
            if let Some(mb) = find_mailbox_for_recipient(recipient, &candidates, self.session.client_name.as_deref().unwrap_or(""), &self.session.client_address(), &headers, authenticated_username.as_deref(), user_default_mailbox.as_deref()) {
                groups.entry(mb.name.clone()).or_default().push(recipient.clone());
            } else {
                self.state.log.warn("Rnwood.Smtp4dev.Server.Smtp4devServer", format!("Message delivery failed - recipient '{}' does not match any mailbox", recipient));
            }
        }
        if groups.iter().any(|(_, r)| r.len() != inflight.recipients.len()) && false {
            // no-op: reference logs warnings per unmatched recipient
        }
        let _ = converted;
        groups.into_iter().collect()
    }

    async fn starttls_verb(&mut self) -> std::result::Result<(), VerbError> {
        if self.inner.opts.tls_mode != TlsMode::StartTls {
            self.write_response(502, "TLS configuration error - no certificate").await?;
            return Ok(());
        }
        let Some(tls) = self.inner.tls.clone() else { self.write_response(502, "TLS configuration error - no certificate").await?; return Ok(()); };
        self.write_response(220, "Ready to start TLS").await?;
        let tcp = match self.wire.take_stream() {
            SmtpStream::Plain(s) => s,
            SmtpStream::Tls(_) => return Err(VerbError::Fatal(anyhow!("Connection is already secure"))),
        };
        let acceptor = TlsAcceptor::from(tls);
        match acceptor.accept(tcp).await {
            Ok(s) => {
                self.wire.set_stream(SmtpStream::Tls(Box::new(s)));
                self.wire.buf.clear();
                self.session.secure = true;
                Ok(())
            }
            Err(e) => Err(VerbError::Fatal(anyhow!("TLS handshake failed: {e}"))),
        }
    }

    async fn auth_verb(&mut self, cmd: &SmtpCommand) -> std::result::Result<(), VerbError> {
        if cmd.arguments.trim().is_empty() {
            self.write_response(501, "Must specify AUTH mechanism as a parameter").await?;
            return Ok(());
        }
        if self.session.authenticated {
            self.write_response(503, "Already authenticated").await?;
            return Ok(());
        }
        let mut parts = cmd.arguments.splitn(2, ' ');
        let mech = parts.next().unwrap_or("").trim().to_ascii_uppercase();
        let initial = parts.next().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        if !matches!(mech.as_str(), "PLAIN" | "LOGIN" | "CRAM-MD5" | "XOAUTH2") {
            self.write_response(504, "Specified AUTH mechanism not supported").await?;
            return Ok(());
        }
        if !self.enabled_auth_mechanisms().iter().any(|m| m == &mech) {
            self.write_response(535, "Specified AUTH mechanism not allowed right now (might require secure connection etc)").await?;
            return Ok(());
        }
        let creds: Result<(String, String, String, Value), (u16, String)> = match mech.as_str() {
            "PLAIN" => self.auth_plain(initial).await,
            "LOGIN" => self.auth_login(initial).await,
            "CRAM-MD5" => self.auth_cram(initial).await,
            "XOAUTH2" => self.auth_xoauth2(initial).await,
            _ => Err((504, "Specified AUTH mechanism not supported".into())),
        };
        match creds {
            Ok((kind, username, password, cred_json)) => {
                match self.validate_credentials(username.clone(), password.clone(), kind.clone(), cred_json).await {
                    Ok(AuthResult::Success) => {
                        self.session.authenticated = true;
                        self.session.credential_username = Some(username);
                        self.session.credential_kind = Some(kind);
                        self.write_response(235, "Authenticated OK").await?;
                    }
                    Ok(AuthResult::Failure | AuthResult::TemporaryFailure) => {
                        self.write_response(535, "Authentication failure").await?;
                    }
                    Err(e) => return Err(e),
                }
                Ok(())
            }
            Err((code, msg)) => {
                if code == 501 && msg == "__ABORT__" { self.write_response(501, "Authentication aborted").await?; }
                else { self.write_response(code, &msg).await?; }
                Ok(())
            }
        }
    }

    async fn auth_plain(&mut self, initial: Option<String>) -> std::result::Result<(String, String, String, Value), (u16, String)> {
        let data = match initial.filter(|d| !d.is_empty()) {
            Some(d) => d,
            None => {
                if let Err(e) = self.write_response(334, "").await { return Err((421, e.to_string())); }
                match self.read_auth_line().await {
                    Ok(Some(l)) if l == "*" => return Err((501, "__ABORT__".into())),
                    Ok(Some(l)) if l.is_empty() => return Err((535, "Missing auth data".into())),
                    Ok(Some(l)) => l,
                    _ => return Err((421, "Connection closed".into())),
                }
            }
        };
        let decoded = decode_b64(&data).map_err(|_| (535, "Bad Base64 data".into()))?;
        let parts: Vec<&str> = decoded.split('\0').collect();
        if parts.len() != 3 { return Err((535, "Auth data in incorrect format".into())); }
        let username = parts[1].to_string();
        let password = parts[2].to_string();
        let json = json!({"type": "USERNAME_PASSWORD", "username": username, "password": password});
        Ok(("USERNAME_PASSWORD".into(), username, password, json))
    }

    async fn auth_login(&mut self, initial: Option<String>) -> std::result::Result<(String, String, String, Value), (u16, String)> {
        let username = match initial {
            Some(d) if !d.is_empty() => decode_b64(&d).map_err(|_| (535, "Bad Base64 data".into()))?,
            _ => {
                if let Err(e) = self.write_response(334, &b64(b"Username:")).await { return Err((421, e.to_string())); }
                let line = match self.read_auth_line().await { Ok(Some(l)) => l, _ => return Err((421, "Connection closed".into())) };
                if line == "*" { return Err((501, "__ABORT__".into())); }
                decode_b64(&line).map_err(|_| (535, "Bad Base64 data".into()))?
            }
        };
        if let Err(e) = self.write_response(334, &b64(b"Password:")).await { return Err((421, e.to_string())); }
        let line = match self.read_auth_line().await { Ok(Some(l)) => l, _ => return Err((421, "Connection closed".into())) };
        if line == "*" { return Err((501, "__ABORT__".into())); }
        let password = decode_b64(&line).map_err(|_| (535, "Bad Base64 data".into()))?;
        let json = json!({"type": "USERNAME_PASSWORD", "username": username, "password": password});
        Ok(("USERNAME_PASSWORD".into(), username, password, json))
    }

    async fn auth_cram(&mut self, _initial: Option<String>) -> std::result::Result<(String, String, String, Value), (u16, String)> {
        let challenge = format!("{}.{}@{}", rand::random::<u16>() % 32768, Utc::now().timestamp_micros(), self.inner.opts.host_name);
        if let Err(e) = self.write_response(334, &b64(challenge.as_bytes())).await { return Err((421, e.to_string())); }
        let line = match self.read_auth_line().await { Ok(Some(l)) => l, _ => return Err((421, "Connection closed".into())) };
        if line == "*" { return Err((501, "__ABORT__".into())); }
        let decoded = decode_b64(&line).map_err(|_| (535, "Bad Base64 data".into()))?;
        let parts: Vec<&str> = decoded.split(' ').collect();
        if parts.len() != 2 { return Err((535, "Response in incorrect format - should be USERNAME RESPONSE".into())); }
        let username = parts[0].to_string();
        let response = parts[1].to_string();
        let json = json!({"type": "CRAMMD5", "username": username, "challenge": challenge, "challengeResponse": response});
        Ok(("CRAMMD5".into(), username, response, json))
    }

    async fn auth_xoauth2(&mut self, initial: Option<String>) -> std::result::Result<(String, String, String, Value), (u16, String)> {
        let data = match initial.filter(|d| !d.is_empty()) {
            Some(d) => d,
            None => {
                if let Err(e) = self.write_response(334, "").await { return Err((421, e.to_string())); }
                match self.read_auth_line().await {
                    Ok(Some(l)) if l == "*" => return Err((501, "__ABORT__".into())),
                    Ok(Some(l)) if l.is_empty() => return Err((535, "Missing auth data".into())),
                    Ok(Some(l)) => l,
                    _ => return Err((421, "Connection closed".into())),
                }
            }
        };
        let decoded = decode_b64(&data).map_err(|_| (535, "Bad Base64 data".into()))?;
        let parts: Vec<&str> = decoded.split('\u{1}').collect();
        if parts.len() != 4 { return Err((535, "Auth data in incorrect format".into())); }
        let Some(username) = parts[0].strip_prefix("user=").filter(|s| !s.is_empty()) else { return Err((535, "Auth data in incorrect format".into())); };
        let Some(token) = parts[1].strip_prefix("auth=Bearer ").filter(|s| !s.is_empty()) else { return Err((535, "Auth data in incorrect format".into())); };
        let json = json!({"type": "USERNAME_ACESSTOKEN", "username": username, "accessToken": token});
        Ok(("USERNAME_ACESSTOKEN".into(), username.to_string(), token.to_string(), json))
    }

    async fn validate_credentials(&self, username: String, password: String, kind: String, cred_json: Value) -> std::result::Result<AuthResult, VerbError> {
        let session_json = self.session.as_api_session();
        let sh = self.state.scripting_host().await;
        match sh.validate_credentials(cred_json.clone(), session_json) {
            CredentialAction::NoScript => {}
            CredentialAction::Result(r) => return Ok(r),
            CredentialAction::Response(resp) => return Err(VerbError::Response(resp.code, resp.message)),
            CredentialAction::Disconnect => return Err(VerbError::Disconnect),
        }
        if self.inner.opts.smtp_allow_any_credentials { return Ok(AuthResult::Success); }
        match kind.as_str() {
            "USERNAME_PASSWORD" | "CRAMMD5" => {
                let Some(user) = self.inner.opts.users.iter().find(|u| u.username.eq_ignore_ascii_case(&username)) else { return Ok(AuthResult::Failure); };
                if kind == "CRAMMD5" {
                    let challenge = cred_json.get("challenge").and_then(Value::as_str).unwrap_or("");
                    type HmacMd5 = Hmac<Md5>;
                    let Ok(mut mac) = HmacMd5::new_from_slice(user.password.as_bytes()) else { return Ok(AuthResult::Failure); };
                    mac.update(challenge.as_bytes());
                    let digest = mac.finalize().into_bytes();
                    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
                    if hex.eq_ignore_ascii_case(&password) { Ok(AuthResult::Success) } else { Ok(AuthResult::Failure) }
                } else if user.password == password { Ok(AuthResult::Success) } else { Ok(AuthResult::Failure) }
            }
            "USERNAME_ACESSTOKEN" => {
                let Some(authority) = self.inner.opts.oauth2_authority.as_deref().filter(|a| !a.trim().is_empty()) else {
                    self.state.log.warn("Smtp4devServer", format!("SMTP OAuth2 authentication failed - OAuth2Authority not configured. Username: {username}, ClientAddress: {}", self.session.db.client_address.clone().unwrap_or_default()));
                    return Ok(AuthResult::Failure);
                };
                let audience = self.inner.opts.oauth2_audience.as_deref().unwrap_or("");
                let issuer = self.inner.opts.oauth2_issuer.as_deref().unwrap_or("");
                let validation = crate::oauth2::validate_token(&password, authority, audience, issuer);
                if validation.is_valid {
                    let subject = validation.subject.unwrap_or_default();
                    if subject.eq_ignore_ascii_case(&username) {
                        if self.inner.opts.users.iter().any(|u| u.username.eq_ignore_ascii_case(&username)) {
                            self.state.log.info("Smtp4devServer", format!("SMTP OAuth2 authentication successful. Username: {username}, Subject: {subject}, ClientAddress: {}", self.session.db.client_address.clone().unwrap_or_default()));
                            Ok(AuthResult::Success)
                        } else {
                            self.state.log.warn("Smtp4devServer", format!("SMTP OAuth2 authentication failed - username not in configured users list. Username: {username}, Subject: {subject}, ClientAddress: {}", self.session.db.client_address.clone().unwrap_or_default()));
                            Ok(AuthResult::Failure)
                        }
                    } else {
                        self.state.log.warn("Smtp4devServer", format!("SMTP OAuth2 authentication failed - subject mismatch. Username: {username}, Subject: {subject}, ClientAddress: {}", self.session.db.client_address.clone().unwrap_or_default()));
                        Ok(AuthResult::Failure)
                    }
                } else {
                    self.state.log.warn("Smtp4devServer", format!("SMTP OAuth2 authentication failed - token validation failed. Username: {username}, Error: {}, ClientAddress: {}", validation.error.unwrap_or_default(), self.session.db.client_address.clone().unwrap_or_default()));
                    Ok(AuthResult::Failure)
                }
            }
            _ => Ok(AuthResult::Failure),
        }
    }
}

fn b64(data: &[u8]) -> String { base64::engine::general_purpose::STANDARD.encode(data) }
fn decode_b64(s: &str) -> Result<String, ()> {
    let cleaned: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = base64::engine::general_purpose::STANDARD.decode(cleaned).map_err(|_| ())?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn db_message_from_new(n: &NewMessage, id: Uuid) -> crate::db::MessageDb {
    crate::db::MessageDb {
        id,
        from: n.from.clone(),
        to: Some(n.to.clone()),
        delivered_to: Some(n.delivered_to.clone()),
        received_date: n.received_date,
        subject: n.subject.clone(),
        data: n.data.clone(),
        mime_parse_error: n.mime_parse_error.clone(),
        session_encoding: n.session_encoding.clone(),
        mailbox_id: Some(n.mailbox_id),
        mailbox_folder_id: n.mailbox_folder_id,
        attachment_count: n.attachment_count,
        is_unread: n.is_unread,
        secure_connection: n.secure_connection,
        eight_bit_transport: n.eight_bit_transport,
        has_bare_line_feed: n.has_bare_line_feed,
        mime_metadata: n.mime_metadata.clone(),
        body_text: n.body_text.clone(),
        analysis_status: n.analysis_status.clone(),
        ..Default::default()
    }
}

pub struct SmtpCommand { pub verb: String, pub arguments: String, pub is_valid: bool, pub is_empty: bool }

impl SmtpCommand {
    pub fn parse(line: &str) -> Self {
        if line.is_empty() { return Self { verb: String::new(), arguments: String::new(), is_valid: false, is_empty: true }; }
        // Regex `(?<verb>[^ :]+)[ :]*(?<arguments>.*)` with Singleline behaviour.
        let trimmed = line.trim_start_matches([' ', ':']);
        if trimmed.is_empty() { return Self { verb: String::new(), arguments: String::new(), is_valid: false, is_empty: false }; }
        let verb_end = trimmed.find([' ', ':']).unwrap_or(trimmed.len());
        let verb = trimmed[..verb_end].to_string();
        let rest = trimmed[verb_end..].trim_start_matches([' ', ':']).to_string();
        Self { verb, arguments: rest, is_valid: true, is_empty: false }
    }
}

pub fn split_arguments(text: &str) -> Vec<String> {
    let mut lt: i32 = 0;
    let mut args = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        match ch {
            '<' => { lt += 1; cur.push(ch); }
            '>' => { lt -= 1; cur.push(ch); }
            ' ' => {
                if lt == 0 { args.push(std::mem::take(&mut cur)); }
                else { cur.push(ch); }
            }
            _ => cur.push(ch),
        }
    }
    if !cur.is_empty() { args.push(cur); }
    args
}

fn glob_match(value: &str, pattern: &str) -> bool {
    match globset::GlobBuilder::new(pattern).case_insensitive(true).literal_separator(false).build() {
        Ok(g) => g.compile_matcher().is_match(value),
        Err(_) => false,
    }
}

fn regex_match(value: &str, pattern: &str) -> bool {
    match Regex::new(&format!("(?i){pattern}")) {
        Ok(re) => re.is_match(value),
        Err(_) => false,
    }
}

fn match_pattern(value: &str, pattern: &str) -> bool {
    if pattern.starts_with('/') && pattern.ends_with('/') && pattern.len() >= 2 {
        regex_match(value, &pattern[1..pattern.len() - 1])
    } else {
        glob_match(value, pattern)
    }
}

pub fn find_mailbox_for_recipient(
    recipient: &str,
    mailboxes: &[MailboxOptions],
    client_hostname: &str,
    client_address: &str,
    headers: &std::collections::HashMap<String, String>,
    authenticated_username: Option<&str>,
    user_default_mailbox: Option<&str>,
) -> Option<MailboxOptions> {
    if recipient.trim().is_empty() { return None; }
    for mailbox in mailboxes {
        if !mailbox.authenticated_users.is_empty() {
            let ok = authenticated_username.map(|u| !u.trim().is_empty()).unwrap_or(false)
                && user_default_mailbox.map(|m| !m.trim().is_empty()).unwrap_or(false)
                && mailbox.name.eq_ignore_ascii_case(user_default_mailbox.unwrap_or(""))
                && mailbox.authenticated_users.iter().any(|u| u.eq_ignore_ascii_case(authenticated_username.unwrap_or("")));
            if !ok { continue; }
        }
        if !mailbox.source_filters.is_empty() {
            let mut all = true;
            for f in &mailbox.source_filters {
                if f.pattern.trim().is_empty() { all = false; break; }
                if !(match_pattern(client_hostname, &f.pattern) || match_pattern(client_address, &f.pattern)) { all = false; break; }
            }
            if !all { continue; }
        }
        if !mailbox.header_filters.is_empty() {
            let mut all = true;
            for f in &mailbox.header_filters {
                if f.header.trim().is_empty() { all = false; break; }
                let Some(val) = headers.get(&f.header.to_ascii_lowercase()) else { all = false; break; };
                if !f.pattern.trim().is_empty() && !match_pattern(val, &f.pattern) { all = false; break; }
            }
            if !all { continue; }
        }
        let matched = !mailbox.recipients.trim().is_empty() && mailbox.recipients.split(',').map(str::trim).filter(|s| !s.is_empty()).any(|rule| match_pattern(recipient, rule));
        if matched { return Some(mailbox.clone()); }
    }
    None
}
