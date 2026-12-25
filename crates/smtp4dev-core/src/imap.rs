//! IMAP4rev1 server reproducing smtp4dev/LumiSoft behaviour, including folders, SEARCH subset,
//! FETCH, STORE, COPY, APPEND, IDLE and history.
use crate::config::ServerOptions;
use crate::db::{MessageDb, NewMessage};
use crate::mime;
use crate::runtime::AppState;
use anyhow::{anyhow, bail, Result};
use base64::Engine as _;
use chrono::{DateTime, Datelike, NaiveDate, TimeZone, Utc};
use regex::Regex;
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::watch;
use uuid::Uuid;

pub struct ImapServer {
    listeners: Vec<TcpListener>,
    pub port: u16,
    opts: ServerOptions,
}

fn bind_listener(ip: std::net::IpAddr, port: u16, dual_stack: bool) -> Result<TcpListener> {
    let domain = match ip { std::net::IpAddr::V4(_) => socket2::Domain::IPV4, std::net::IpAddr::V6(_) => socket2::Domain::IPV6 };
    let socket = socket2::Socket::new(domain, socket2::Type::STREAM, Some(socket2::Protocol::TCP))?;
    if ip.is_ipv6() { socket.set_only_v6(!dual_stack)?; }
    socket.set_reuse_address(true)?;
    socket.bind(&std::net::SocketAddr::new(ip, port).into())?;
    socket.listen(128)?;
    socket.set_nonblocking(true)?;
    let std_listener: std::net::TcpListener = socket.into();
    Ok(TcpListener::from_std(std_listener)?)
}

async fn bind_imap_listeners(opts: &ServerOptions, port: i32) -> Result<(Vec<TcpListener>, u16)> {
    let bind_addr = if let Some(b) = opts.bind_address.as_deref().filter(|s| !s.trim().is_empty()) {
        b.parse::<std::net::IpAddr>().map_err(|_| anyhow!("Invalid bind address: {b}"))?
    } else if opts.allow_remote_connections {
        if !opts.disable_ipv6 { std::net::IpAddr::V6(std::net::Ipv6Addr::UNSPECIFIED) } else { std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED) }
    } else { std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST) };
    let mut listeners = Vec::new();
    if opts.bind_address.is_none() && !opts.allow_remote_connections && !opts.disable_ipv6 {
        let l4 = bind_listener(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST), port as u16, false)?;
        let p = l4.local_addr()?.port();
        listeners.push(l4);
        if let Ok(l6) = bind_listener(std::net::IpAddr::V6(std::net::Ipv6Addr::LOCALHOST), p, true) { listeners.push(l6); }
    } else {
        let dual = bind_addr.is_ipv6() && opts.bind_address.is_none() && opts.allow_remote_connections;
        listeners.push(bind_listener(bind_addr, port as u16, dual)?);
    }
    let p = listeners[0].local_addr()?.port();
    Ok((listeners, p))
}

impl ImapServer {
    pub async fn bind(opts: &ServerOptions, port: i32) -> Result<Self> {
        let (listeners, actual) = bind_imap_listeners(opts, port).await?;
        Ok(Self { listeners, port: actual, opts: opts.clone() })
    }

    pub async fn run(self, state: Arc<AppState>, mut shutdown: watch::Receiver<bool>) {
        let mut joins = Vec::new();
        let opts = Arc::new(self.opts);
        for listener in self.listeners {
            let state = state.clone();
            let opts = opts.clone();
            joins.push(tokio::spawn(async move {
                loop {
                    match listener.accept().await {
                        Ok((stream, peer)) => {
                            let state = state.clone();
                            let opts = opts.clone();
                            tokio::spawn(async move { let _ = handle_connection(stream, peer, opts, state).await; });
                        }
                        Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
                    }
                }
            }));
        }
        let _ = shutdown.changed().await;
        for j in joins { j.abort(); }
    }
}

struct ImapIo {
    stream: TcpStream,
    buf: Vec<u8>,
}

impl ImapIo {
    async fn read_line(&mut self) -> Result<String> {
        loop {
            if let Some(pos) = self.buf.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = self.buf.drain(..=pos).collect();
                let text = String::from_utf8_lossy(&line[..line.len() - 1]).trim_end_matches('\r').to_string();
                return Ok(text);
            }
            let mut chunk = [0u8; 4096];
            let n = tokio::time::timeout(Duration::from_secs(30 * 60), self.stream.read(&mut chunk)).await.map_err(|_| anyhow!("timeout"))??;
            if n == 0 { bail!("connection closed"); }
            self.buf.extend_from_slice(&chunk[..n]);
        }
    }
    async fn read_exact(&mut self, n: usize) -> Result<Vec<u8>> {
        while self.buf.len() < n {
            let mut chunk = [0u8; 8192];
            let got = tokio::time::timeout(Duration::from_secs(60), self.stream.read(&mut chunk)).await.map_err(|_| anyhow!("timeout"))??;
            if got == 0 { bail!("connection closed"); }
            self.buf.extend_from_slice(&chunk[..got]);
        }
        Ok(self.buf.drain(..n).collect())
    }
    async fn write(&mut self, data: &[u8]) -> Result<()> {
        self.stream.write_all(data).await?;
        Ok(())
    }
    async fn write_str(&mut self, s: &str) -> Result<()> { self.write(s.as_bytes()).await }
}

struct ImapSession {
    io: ImapIo,
    opts: Arc<ServerOptions>,
    state: Arc<AppState>,
    rejected: bool,
    authenticated: bool,
    username: Option<String>,
    utf8_enabled: bool,
    read_only: bool,
    selected_folder: Option<String>,
    selected_mailbox: String,
    messages: Vec<MessageDb>,
    flags: HashMap<Uuid, HashSet<String>>,
    bad_commands: i32,
    finished: bool,
    stalled: bool,
}

impl ImapSession {
    async fn write(&mut self, s: &str) -> Result<()> { self.io.write_str(s).await }

    fn mailbox_name(&self) -> String {
        if let Some(u) = &self.username {
            if let Some(user) = self.opts.users.iter().find(|x| x.username.eq_ignore_ascii_case(u)) {
                if !user.default_mailbox.is_empty() { return user.default_mailbox.clone(); }
            }
        }
        "Default".into()
    }

    async fn load_messages(&self, folder: &str) -> Result<Vec<MessageDb>> {
        let mailbox = self.mailbox_name();
        self.state.db.messages_in_mailbox_with_status(&mailbox, folder)
    }

    fn flags_for(&self, m: &MessageDb) -> Vec<String> {
        let mut set: HashSet<String> = HashSet::new();
        if !m.is_unread { set.insert("\\Seen".into()); }
        if let Some(extra) = self.flags.get(&m.id) { for f in extra { set.insert(f.clone()); } }
        let mut v: Vec<String> = set.into_iter().collect();
        v.sort();
        v
    }

    async fn sync_selected(&mut self) -> Result<()> {
        let Some(folder) = self.selected_folder.clone() else { return Ok(()) };
        let new_msgs = self.load_messages(&folder).await?;
        let new_uids: HashSet<i64> = new_msgs.iter().map(|m| m.imap_uid).collect();
        let old_len = self.messages.len();
        let mut removed = 0usize;
        for i in (0..self.messages.len()).rev() {
            if !new_uids.contains(&self.messages[i].imap_uid) {
                let seq = i + 1;
                self.write(&format!("* {seq} EXPUNGE\r\n")).await?;
                self.messages.remove(i);
                removed += 1;
            }
        }
        let _ = removed;
        let added = new_msgs.len().saturating_sub(self.messages.len());
        self.messages = new_msgs;
        if added > 0 || (old_len == 0 && !self.messages.is_empty()) || old_len != self.messages.len() {
            self.write(&format!("* {} EXISTS\r\n", self.messages.len())).await?;
        }
        Ok(())
    }

    async fn run(&mut self) -> Result<()> {
        self.write("* OK smtp4dev\r\n").await?;
        loop {
            if self.finished { break; }
            let line = match self.io.read_line().await {
                Ok(l) => l,
                Err(_) => break,
            };
            if line.is_empty() { continue; }
            if self.stalled { continue; }
            // Parse tag, command, args.
            let mut parts = line.splitn(3, ' ');
            let tag = parts.next().unwrap_or("").to_string();
            let Some(cmd_raw) = parts.next() else {
                self.write(&format!("* BAD Error: Command '{}' not recognized.\r\n", line)).await?;
                continue;
            };
            let cmd = cmd_raw.to_ascii_uppercase();
            let args = parts.next().unwrap_or("").to_string();
            if tag.is_empty() || cmd_raw.is_empty() {
                self.write(&format!("* BAD Error: Command '{}' not recognized.\r\n", line)).await?;
                continue;
            }
            // APPEND handling (authentication is checked before literal
            // negotiation, matching LumiSoft's command loop).
            if cmd == "APPEND" {
                if !self.require_auth(&tag).await? {
                    // LumiSoft's APPEND handler returns without restarting the
                    // command reader when authentication is required, leaving
                    // the connection stalled.
                    self.stalled = true;
                    continue;
                }
                match parse_append_command(&args) {
                    AppendCommand::Literal { folder_token, flags, date, size } => {
                        let folder = normalize_folder(&folder_token);
                        let mailbox = self.mailbox_name();
                        if self.state.db.get_folder(&mailbox, &folder)?.is_none() {
                            self.write(&format!("{tag} NO [TRYCREATE] Folder '{folder}' does not exist\r\n")).await?;
                            // APPEND does not restart the command reader on this
                            // early error response (LumiSoft behaviour).
                            self.stalled = true;
                            continue;
                        }
                        self.write("+ Ready for literal data.\r\n").await?;
                        let literal = match self.io.read_exact(size).await { Ok(v) => v, Err(_) => break };
                        let _ = self.io.read_line().await;
                        self.sync_selected().await.ok();
                        self.cmd_append(&tag, &folder_token, &flags, date, &literal).await?;
                    }
                    AppendCommand::UntaggedBad(msg) => {
                        self.write(&format!("* BAD Internal server error: {msg}\r\n")).await?;
                    }
                    AppendCommand::TaggedBad => {
                        self.write(&format!("{tag} BAD Error in arguments.\r\n")).await?;
                        self.stalled = true;
                    }
                }
                continue;
            }
            let handled = self.dispatch(&tag, &cmd, &args).await?;
            if !handled {
                if self.rejected {
                    self.write(&format!("{tag} NO Bad sequence of commands: Session rejected.\r\n")).await?;
                } else {
                    self.bad_commands += 1;
                    if self.bad_commands > 30 {
                        self.write("* BYE Too many bad commands, closing transmission channel.\r\n").await?;
                        break;
                    }
                    self.write(&format!("{tag} BAD Error: Command '{cmd}' not recognized.\r\n")).await?;
                }
            }
        }
        Ok(())
    }

    async fn dispatch(&mut self, tag: &str, cmd: &str, args: &str) -> Result<bool> {
        match cmd {
            "CAPABILITY" => {
                self.write(&format!("* CAPABILITY IMAP4rev1 ACL IDLE ENABLE SASL-IR\r\n{tag} OK CAPABILITY completed.\r\n")).await?;
            }
            "NOOP" => {
                if !self.rejected && self.authenticated {
                    self.sync_selected().await?;
                    self.write(&format!("{tag} OK NOOP Completed in 0.00 seconds.\r\n")).await?;
                } else if self.rejected {
                    self.write(&format!("{tag} NO Bad sequence of commands: Session rejected.\r\n")).await?;
                } else {
                    self.write(&format!("{tag} OK NOOP Completed in 0.00 seconds.\r\n")).await?;
                }
            }
            "LOGOUT" => {
                self.write("* BYE IMAP4rev1 Server logging out.\r\n").await?;
                self.write(&format!("{tag} OK LOGOUT completed.\r\n")).await?;
                self.finished = true;
            }
            "STARTTLS" => {
                // LumiSoft's STARTTLS handler sets readNextCommand=false
                // before validating; error paths never restart the reader, so
                // the session stalls after any STARTTLS error response.
                if self.rejected { self.write(&format!("{tag} NO Bad sequence of commands: Session rejected.\r\n")).await?; }
                else if self.authenticated { self.write(&format!("{tag} NO This ommand is only valid in not-authenticated state.\r\n")).await?; }
                else { self.write(&format!("{tag} NO TLS not available: Server has no SSL certificate.\r\n")).await?; }
                self.stalled = true;
            }
            "LOGIN" => self.cmd_login(tag, args).await?,
            "AUTHENTICATE" => {
                if self.authenticated { self.write(&format!("{tag} NO Re-authentication error.\r\n")).await?; }
                else {
                    let a = split_quoted(args);
                    if args.trim().is_empty() {
                        self.write(&format!("{tag} NO Not supported authentication mechanism.\r\n")).await?;
                    } else if a.len() < 1 { self.write(&format!("{tag} BAD Error in arguments.\r\n")).await?; }
                    else if args.split(' ').count() > 2 || (args.contains(' ') && a.is_empty()) { self.write(&format!("{tag} BAD Error in arguments.\r\n")).await?; }
                    else { self.write(&format!("{tag} NO Not supported authentication mechanism.\r\n")).await?; }
                }
            }
            "ENABLE" => {
                if !self.require_auth(tag).await? { return Ok(true); }
                if args.trim().is_empty() { self.write(&format!("{tag} BAD No arguments, or syntax error in an argument.\r\n")).await?; }
                else {
                    for a in args.split_whitespace() {
                        if a.eq_ignore_ascii_case("UTF8=ACCEPT") {
                            self.utf8_enabled = true;
                            self.write("* ENABLED UTF8=ACCEPT\r\n").await?;
                        }
                    }
                    self.write(&format!("{tag} OK ENABLE command completed.\r\n")).await?;
                }
            }
            "LIST" => self.cmd_list(tag, args, false).await?,
            "LSUB" => self.cmd_list(tag, args, true).await?,
            "CREATE" => {
                if !self.require_auth(tag).await? { return Ok(true); }
                let name = normalize_folder(&unquote(&args));
                if name.is_empty() { self.write(&format!("{tag} NO Invalid folder name\r\n")).await?; }
                else {
                    let mut to_create = Vec::new();
                    for anc in ancestors(&name) { to_create.push(anc); }
                    to_create.push(name.clone());
                    let mailbox = self.mailbox_name();
                    let mut err = None;
                    for f in to_create {
                        let existing = self.state.db.folders(&mailbox)?.iter().any(|x| x.name.as_deref() == Some(f.as_str()));
                        if existing { continue; }
                        if let Err(e) = self.state.db.create_folder(&mailbox, &f) { err = Some(e); break; }
                    }
                    if let Some(e) = err { self.write(&format!("{tag} NO {e}\r\n")).await?; }
                    else {
                        self.state.notify("messageschanged", vec![json!(mailbox)]);
                        self.state.notify("folderschanged", vec![json!(mailbox)]);
                        self.write(&format!("{tag} OK CREATE completed.\r\n")).await?;
                    }
                }
            }
            "DELETE" => {
                if !self.require_auth(tag).await? { return Ok(true); }
                let name = normalize_folder(&args);
                let mailbox = self.mailbox_name();
                let resp = if matches!(name.as_str(), "INBOX" | "Sent") { Err(format!("Folder '{name}' cannot be deleted")) }
                    else if self.state.db.get_folder(&mailbox, &name)?.is_none() { Err(format!("Folder '{name}' does not exist")) }
                    else if self.selected_folder.as_deref() == Some(name.as_str()) { Err(format!("Folder '{name}' is currently selected")) }
                    else if self.state.db.folders(&mailbox)?.iter().any(|f| f.name.as_deref().map(|n| n.starts_with(&format!("{name}/"))).unwrap_or(false)) { Err(format!("Folder '{name}' has inferior hierarchical names")) }
                    else { self.state.db.delete_folder(&mailbox, &name) };
                match resp {
                    Ok(()) => {
                        self.state.notify("messageschanged", vec![json!(mailbox)]);
                        self.state.notify("folderschanged", vec![json!(mailbox)]);
                        self.write(&format!("{tag} OK DELETE completed.\r\n")).await?;
                    }
                    Err(e) => { self.write(&format!("{tag} NO {e}\r\n")).await?; }
                }
            }
            "RENAME" => {
                if !self.require_auth(tag).await? { return Ok(true); }
                let a = split_quoted(args);
                if a.len() != 2 { self.write(&format!("{tag} BAD Error in arguments.\r\n")).await?; }
                else {
                    let old = normalize_folder(&a[0]);
                    let new = normalize_folder(&a[1]);
                    let mailbox = self.mailbox_name();
                    let resp = if matches!(old.as_str(), "INBOX" | "Sent") { Err(format!("Folder '{old}' cannot be renamed")) }
                        else if self.state.db.get_folder(&mailbox, &old)?.is_none() { Err(format!("Folder '{old}' does not exist")) }
                        else if new.is_empty() || new == old || new.starts_with(&format!("{old}/")) { Err("Invalid new folder name".into()) }
                        else if self.selected_folder.as_deref().map(|s| s == old || s.starts_with(&format!("{old}/"))).unwrap_or(false) { Err(format!("Folder '{old}' or one of its descendants is currently selected")) }
                        else if self.state.db.get_folder(&mailbox, &new)?.is_some() { Err(format!("Renaming '{old}' would overwrite an existing folder")) }
                        else {
                            let descendants: Vec<String> = self.state.db.folders(&mailbox)?.into_iter().filter_map(|f| f.name).filter(|n| n.starts_with(&format!("{old}/"))).collect();
                            let mut result = self.state.db.rename_folder(&mailbox, &old, &new);
                            if result.is_ok() {
                                for d in descendants {
                                    let suffix = d.strip_prefix(&old).unwrap_or("");
                                    let _ = self.state.db.rename_folder(&mailbox, &d, &format!("{new}{suffix}"));
                                }
                            }
                            result.map_err(|e| if e.contains("already exists") { format!("Folder '{new}' already exists") } else { e })
                        };
                    match resp {
                        Ok(()) => {
                            self.state.notify("messageschanged", vec![json!(mailbox)]);
                            self.state.notify("folderschanged", vec![json!(mailbox)]);
                            self.write(&format!("{tag} OK RENAME completed\r\n")).await?;
                        }
                        Err(e) => { self.write(&format!("{tag} NO {e}\r\n")).await?; }
                    }
                }
            }
            "SUBSCRIBE" => { if self.require_auth(tag).await? { self.write(&format!("{tag} OK SUBSCRIBE command completed.\r\n")).await?; } }
            "UNSUBSCRIBE" => { if self.require_auth(tag).await? { self.write(&format!("{tag} OK UNSUBSCRIBE command completed.\r\n")).await?; } }
            "STATUS" => self.cmd_status(tag, args).await?,
            "SELECT" => self.cmd_select(tag, args, false).await?,
            "EXAMINE" => self.cmd_select(tag, args, true).await?,
            "APPEND" => {
                // Already handled in the command loop before dispatch.
                self.write("* BAD Internal server error: Value cannot be null. (Parameter 'date')\r\n").await?;
            }
            "CHECK" => {
                if !self.require_auth_selected(tag).await? { return Ok(true); }
                self.sync_selected().await?;
                self.write(&format!("{tag} OK CHECK Completed in 0.00 seconds.\r\n")).await?;
            }
            "CLOSE" => {
                if !self.require_auth_selected(tag).await? { return Ok(true); }
                if !self.read_only { self.sync_selected().await?; }
                self.selected_folder = None;
                self.messages.clear();
                self.write(&format!("{tag} OK CLOSE completed.\r\n")).await?;
            }
            "EXPUNGE" => {
                if !self.require_auth_selected(tag).await? { return Ok(true); }
                self.sync_selected().await?;
                self.write(&format!("{tag} OK EXPUNGE completed in 0.00 seconds.\r\n")).await?;
            }
            "IDLE" => {
                if !self.require_auth(tag).await? { return Ok(true); }
                self.write("+ idling\r\n").await?;
                loop {
                    let line = match self.io.read_line().await { Ok(l) => l, Err(_) => { self.finished = true; return Ok(true); } };
                    if line.eq_ignore_ascii_case("DONE") { break; }
                }
                self.write(&format!("{tag} OK IDLE terminated.\r\n")).await?;
            }
            "FETCH" => self.cmd_fetch(tag, args, false).await?,
            "STORE" => self.cmd_store(tag, args, false).await?,
            "SEARCH" => self.cmd_search(tag, args, false).await?,
            "COPY" => self.cmd_copy(tag, args, false).await?,
            "UID" => {
                if !self.require_auth_selected(tag).await? { return Ok(true); }
                let mut it = args.splitn(2, ' ');
                let sub = it.next().unwrap_or("").to_ascii_uppercase();
                let rest = it.next().unwrap_or("");
                match sub.as_str() {
                    "FETCH" => self.cmd_fetch(tag, rest, true).await?,
                    "STORE" => self.cmd_store(tag, rest, true).await?,
                    "SEARCH" => self.cmd_search(tag, rest, true).await?,
                    "COPY" => self.cmd_copy(tag, rest, true).await?,
                    _ => self.write(&format!("{tag} BAD Error in arguments.\r\n")).await?,
                }
            }
            "NAMESPACE" | "GETQUOTAROOT" => {
                if !self.require_auth(tag).await? { return Ok(true); }
                self.write(&format!("{tag} NO Command not supported.\r\n")).await?;
            }
            "GETQUOTA" => {
                if !self.require_auth(tag).await? { return Ok(true); }
                self.write(&format!("{tag} OK QUOTA command completed.\r\n")).await?;
            }
            "GETACL" => {
                if !self.require_auth(tag).await? { return Ok(true); }
                self.write(&format!("{tag} OK GETACL command completed.\r\n")).await?;
            }
            "SETACL" => {
                if !self.require_auth(tag).await? { return Ok(true); }
                if split_quoted(args).len() != 3 {
                    self.write(&format!("{tag} BAD Error in arguments.\r\n")).await?;
                } else {
                    self.write(&format!("{tag} OK SETACL command completed.\r\n")).await?;
                }
            }
            "DELETEACL" => {
                if !self.require_auth(tag).await? { return Ok(true); }
                if split_quoted(args).len() != 2 {
                    self.write(&format!("{tag} BAD Error in arguments.\r\n")).await?;
                } else {
                    self.write(&format!("{tag} OK DELETEACL command completed.\r\n")).await?;
                }
            }
            "MYRIGHTS" => {
                if !self.require_auth(tag).await? { return Ok(true); }
                self.write(&format!("{tag} OK MYRIGHTS command completed.\r\n")).await?;
            }
            "LISTRIGHTS" => {
                if !self.require_auth(tag).await? { return Ok(true); }
                if split_quoted(args).len() != 2 {
                    self.write(&format!("{tag} BAD Error in arguments.\r\n")).await?;
                } else {
                    self.write(&format!("{tag} OK LISTRIGHTS command completed.\r\n")).await?;
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    async fn require_auth(&mut self, tag: &str) -> Result<bool> {
        if !self.authenticated {
            self.write(&format!("{tag} NO Authentication required.\r\n")).await?;
            Ok(false)
        } else { Ok(true) }
    }

    async fn require_auth_selected(&mut self, tag: &str) -> Result<bool> {
        if !self.authenticated {
            self.write(&format!("{tag} NO Authentication required.\r\n")).await?;
            return Ok(false);
        }
        if self.selected_folder.is_none() {
            self.write(&format!("{tag} NO Error: This command is valid only in selected state.\r\n")).await?;
            return Ok(false);
        }
        Ok(true)
    }

    async fn cmd_login(&mut self, tag: &str, args: &str) -> Result<()> {
        if self.authenticated {
            self.write(&format!("{tag} NO Re-authentication error.\r\n")).await?;
            return Ok(());
        }
        let parts = split_quoted(args);
        if parts.len() != 2 {
            self.write(&format!("{tag} BAD Error in arguments.\r\n")).await?;
            return Ok(());
        }
        let username = parts[0].clone();
        let password = parts[1].clone();
        let ok = if !self.opts.authentication_required { true } else {
            self.opts.users.iter().any(|u| u.username.eq_ignore_ascii_case(&username) && u.password == password)
        };
        if ok {
            self.authenticated = true;
            self.username = Some(username);
            self.write(&format!("{tag} OK LOGIN completed.\r\n")).await?;
        } else {
            self.write(&format!("{tag} NO LOGIN failed.\r\n")).await?;
        }
        Ok(())
    }

    async fn cmd_list(&mut self, tag: &str, args: &str, lsub: bool) -> Result<()> {
        if !self.require_auth(tag).await? { return Ok(()); }
        let parts = split_quoted(args);
        if parts.len() != 2 {
            self.write(&format!("{tag} BAD Error in arguments.\r\n")).await?;
            return Ok(());
        }
        let reference = parts[0].clone();
        let pattern = parts[1].clone();
        let command_name = if lsub { "LSUB" } else { "LIST" };
        if pattern.is_empty() && !lsub {
            self.write("* LIST (\\Noselect) \"/\" \"\"\r\n").await?;
            self.write(&format!("{tag} OK {command_name} Completed in 0.00 seconds.\r\n")).await?;
            return Ok(());
        }
        let mailbox = self.mailbox_name();
        let mut folders: Vec<String> = self.state.db.folders(&mailbox)?.into_iter().filter_map(|f| f.name).filter(|n| !n.is_empty()).collect();
        folders.sort_by_key(|f| if f == "INBOX" { 0 } else if f == "Sent" { 1 } else { 2 });
        let ancestors_set: HashSet<String> = folders.iter().flat_map(|f| ancestors(f)).collect();
        let combined = format!("{reference}{pattern}");
        let regex = folder_pattern_regex(&combined);
        for folder in folders {
            let matched = if folder == "INBOX" {
                Regex::new(&format!("(?i){regex}")).map(|r| r.is_match(&folder)).unwrap_or(false)
            } else {
                Regex::new(&regex).map(|r| r.is_match(&folder)).unwrap_or(false)
            };
            if matched {
                let attr = if ancestors_set.contains(&folder) { "\\HasChildren" } else { "\\HasNoChildren" };
                self.write(&format!("* {command_name} ({attr}) \"/\" \"{folder}\"\r\n")).await?;
            }
        }
        self.write(&format!("{tag} OK {command_name} Completed in 0.00 seconds.\r\n")).await?;
        Ok(())
    }

    async fn cmd_status(&mut self, tag: &str, args: &str) -> Result<()> {
        if !self.require_auth(tag).await? { return Ok(()); }
        let mut parts = args.splitn(2, ' ');
        let folder = normalize_folder(&unquote(parts.next().unwrap_or("")));
        let items_raw = parts.next().unwrap_or("").trim().to_string();
        if folder.is_empty() || !items_raw.starts_with('(') || !items_raw.ends_with(')') {
            self.write(&format!("{tag} BAD Error in arguments.\r\n")).await?;
            return Ok(());
        }
        let mailbox = self.mailbox_name();
        if self.state.db.get_folder(&mailbox, &folder)?.is_none() {
            self.write(&format!("{tag} NO Folder '{folder}' does not exist\r\n")).await?;
            return Ok(());
        }
        let msgs = self.load_messages(&folder).await?;
        let uidnext = self.state.db.next_imap_uid_preview()?;
        let unseen = msgs.iter().filter(|m| m.is_unread).count();
        let mut out = Vec::new();
        for item in items_raw[1..items_raw.len() - 1].split_whitespace() {
            match item.to_ascii_uppercase().as_str() {
                "MESSAGES" => out.push(format!("MESSAGES {}", msgs.len())),
                "RECENT" => out.push("RECENT 0".into()),
                "UIDNEXT" => out.push(format!("UIDNEXT {uidnext}")),
                "UIDVALIDITY" => out.push(format!("UIDVALIDITY {}", if folder == "INBOX" { 1234 } else { 5678 })),
                "UNSEEN" => out.push(format!("UNSEEN {unseen}")),
                _ => { self.write(&format!("{tag} BAD Error in arguments.\r\n")).await?; return Ok(()); }
            }
        }
        self.write(&format!("* STATUS \"{folder}\" ({})\r\n", out.join(" "))).await?;
        self.write(&format!("{tag} OK STATUS completed in 0.00 seconds.\r\n")).await?;
        Ok(())
    }

    async fn cmd_select(&mut self, tag: &str, args: &str, examine: bool) -> Result<()> {
        if !self.require_auth(tag).await? { return Ok(()); }
        let parts = split_quoted(args);
        if parts.is_empty() { self.write(&format!("{tag} BAD Error in arguments.\r\n")).await?; return Ok(()); }
        if parts.len() > 1 {
            if parts[1].eq_ignore_ascii_case("(UTF8)") { self.write(&format!("{tag} NO [NOT-UTF-8] Mailbox does not support UTF-8 access.\r\n")).await?; }
            else { self.write(&format!("{tag} BAD Error in arguments.\r\n")).await?; }
            return Ok(());
        }
        let folder = normalize_folder(&parts[0]);
        let mailbox = self.mailbox_name();
        if self.state.db.get_folder(&mailbox, &folder)?.is_none() {
            self.write(&format!("{tag} NO Folder '{folder}' does not exist\r\n")).await?;
            return Ok(());
        }
        self.selected_folder = Some(folder.clone());
        self.selected_mailbox = mailbox;
        self.read_only = examine;
        self.messages = self.load_messages(&folder).await?;
        self.flags.clear();
        let n = self.messages.len();
        let uidnext = self.state.db.next_imap_uid_preview()?;
        self.write(&format!("* {n} EXISTS\r\n* 0 RECENT\r\n")).await?;
        if let Some(pos) = self.messages.iter().position(|m| m.is_unread) {
            self.write(&format!("* OK [UNSEEN {}] Message {} is the first unseen.\r\n", pos + 1, pos + 1)).await?;
        }
        self.write(&format!("* OK [UIDNEXT {uidnext}] Predicted next message UID.\r\n")).await?;
        self.write(&format!("* OK [UIDVALIDITY {}] Folder UID value.\r\n", if folder == "INBOX" { 1234 } else { 5678 })).await?;
        self.write("* FLAGS (\\Deleted \\Seen)\r\n* OK [PERMANENTFLAGS (\\Deleted \\Seen)] Avaliable permanent flags.\r\n").await?;
        let mode = if examine { "READ-ONLY" } else { "READ-WRITE" };
        let name = if examine { "EXAMINE" } else { "SELECT" };
        self.write(&format!("{tag} OK [{mode}] {name} completed in 0.00 seconds.\r\n")).await?;
        Ok(())
    }

    async fn cmd_fetch(&mut self, tag: &str, args: &str, uid_mode: bool) -> Result<()> {
        if !self.require_auth_selected(tag).await? { return Ok(()); }
        self.sync_selected().await?;
        let mut parts = args.splitn(2, ' ');
        let seq_raw = parts.next().unwrap_or("");
        let items_raw = parts.next().unwrap_or("").trim().to_string();
        let max = if uid_mode { self.messages.iter().map(|m| m.imap_uid).max().unwrap_or(0) } else { self.messages.len() as i64 };
        let Ok(set) = SeqSet::parse(seq_raw, max) else { self.write(&format!("{tag} BAD Error in arguments: Invalid 'sequence-set' value.\r\n")).await?; return Ok(()); };
        let items_body = {
            let t = items_raw.trim();
            if t.starts_with('(') && t.ends_with(')') { &t[1..t.len() - 1] } else { t }
        };
        let mut expanded = Vec::new();
        for item in split_fetch_items(items_body) {
            match item.to_ascii_uppercase().as_str() {
                "ALL" => expanded.extend(["FLAGS", "INTERNALDATE", "RFC822.SIZE", "ENVELOPE"].iter().map(|s| s.to_string())),
                "FAST" => expanded.extend(["FLAGS", "INTERNALDATE", "RFC822.SIZE"].iter().map(|s| s.to_string())),
                "FULL" => expanded.extend(["FLAGS", "INTERNALDATE", "RFC822.SIZE", "ENVELOPE", "BODY"].iter().map(|s| s.to_string())),
                _ => expanded.push(item.to_string()),
            }
        }
        if expanded.is_empty() { self.write(&format!("{tag} BAD Error in arguments.\r\n")).await?; return Ok(()); }
        let has_uid = expanded.iter().any(|i| i.eq_ignore_ascii_case("UID"));
        if uid_mode && !has_uid { expanded.push("UID".into()); }
        for item in &expanded {
            let up = item.to_ascii_uppercase();
            let valid = matches!(up.as_str(), "FLAGS" | "UID" | "INTERNALDATE" | "RFC822.SIZE" | "ENVELOPE" | "BODY" | "BODYSTRUCTURE" | "RFC822" | "RFC822.HEADER" | "RFC822.TEXT")
                || up.starts_with("BODY[") || up.starts_with("BODY.PEEK[");
            if !valid { self.write(&format!("{tag} BAD Error in arguments: Unknown FETCH data-item.\r\n")).await?; return Ok(()); }
        }
        let msgs = self.messages.clone();
        let mut mark_seen: Vec<Uuid> = Vec::new();
        for (idx, m) in msgs.iter().enumerate() {
            let seq = idx as i64 + 1;
            let key = if uid_mode { m.imap_uid } else { seq };
            if !set.contains(key) { continue; }
            let mut chunks: Vec<FetchPiece> = Vec::new();
            for item in &expanded {
                let up = item.to_ascii_uppercase();
                match up.as_str() {
                    "FLAGS" => {
                        let mut flags = self.flags_for(m);
                        if mark_seen.contains(&m.id) && !flags.iter().any(|f| f.eq_ignore_ascii_case("\\Seen")) { flags.push("\\Seen".into()); }
                        chunks.push(FetchPiece::Text(format!("FLAGS ({})", flags.join(" "))));
                    }
                    "UID" => chunks.push(FetchPiece::Text(format!("UID {}", m.imap_uid))),
                    "INTERNALDATE" => chunks.push(FetchPiece::Text(format!("INTERNALDATE \"{}\"", m.received_date.format("%d-%b-%Y %H:%M:%S +0000")))),
                    "RFC822.SIZE" => chunks.push(FetchPiece::Text(format!("RFC822.SIZE {}", m.data.len()))),
                    "ENVELOPE" => chunks.push(FetchPiece::Text(format!("ENVELOPE {}", build_envelope(&m)))),
                    "RFC822" => chunks.push(FetchPiece::FetchLiteral { label: "RFC822".into(), data: m.data.clone() }),
                    "RFC822.HEADER" => {
                        let hb = header_bytes(&m.data);
                        let h = if hb.ends_with(b"\r\n\r\n") { &hb[..hb.len() - 2] } else { hb };
                        chunks.push(FetchPiece::FetchLiteral { label: "RFC822.HEADER".into(), data: h.to_vec() });
                    }
                    "RFC822.TEXT" => chunks.push(FetchPiece::FetchLiteral { label: "RFC822.TEXT".into(), data: body_bytes(&m.data).to_vec() }),
                    "BODY" | "BODYSTRUCTURE" => {
                        let bs = build_bodystructure(&m.data);
                        chunks.push(FetchPiece::Text(format!("{up} {bs}")));
                    }
                    other => {
                        // BODY[...] / BODY.PEEK[...]
                        let (peek, inside) = match parse_body_item(other) {
                            Some(v) => v,
                            None => { self.write(&format!("{tag} BAD Error in arguments.\r\n")).await?; return Ok(()); }
                        };
                        let (section, partial) = match split_partial(&inside) {
                            Ok(v) => v,
                            Err(_) => { self.write(&format!("{tag} BAD Error in arguments.\r\n")).await?; return Ok(()); }
                        };
                        let section_upper = section.to_ascii_uppercase();
                        let multipart = mailparse::parse_mail(&m.data).map(|p| p.ctype.mimetype.to_ascii_lowercase().starts_with("multipart/")).unwrap_or(false);
                        let content: Vec<u8> = if section.is_empty() {
                            m.data.clone()
                        } else if section_upper == "HEADER" {
                            header_bytes(&m.data).to_vec()
                        } else if section_upper == "TEXT" {
                            body_bytes(&m.data).to_vec()
                        } else if section_upper.starts_with("HEADER.FIELDS") {
                            let not = section_upper.starts_with("HEADER.FIELDS.NOT");
                            let names: Vec<String> = section.split_once('(').and_then(|(_, r)| r.strip_suffix(')')).map(|s| s.split_whitespace().map(|x| x.to_ascii_lowercase()).collect()).unwrap_or_default();
                            filter_headers(&m.data, &names, not)
                        } else if section_upper == "MIME" {
                            header_bytes(&m.data).to_vec()
                        } else if !multipart && section_upper == "1" {
                            body_bytes(&m.data).to_vec()
                        } else if !multipart && section_upper == "1.MIME" {
                            header_bytes(&m.data).to_vec()
                        } else {
                            match mime::get_part(&m.data, section, m.session_encoding.as_deref()) {
                                Ok(p) => p.bytes,
                                Err(_) => Vec::new(),
                            }
                        };
                        let (data, label_suffix) = match partial {
                            Some((offset, count)) => {
                                let start = offset.min(content.len());
                                let end = (start + count).min(content.len());
                                (content[start..end].to_vec(), format!("<{offset}>"))
                            }
                            None => (content, String::new()),
                        };
                        let base_label = if other.starts_with("BODY.PEEK[") {
                            format!("BODY[{}", &other["BODY.PEEK[".len()..])
                        } else { other.to_string() };
                        let label = format!("{base_label}{label_suffix}");
                        if !peek && !self.read_only && !mark_seen.contains(&m.id) {
                            mark_seen.push(m.id);
                        }
                        chunks.push(FetchPiece::FetchLiteral { label, data });
                    }
                }
            }
            let mut line = format!("* {seq} FETCH (");
            for (i, ch) in chunks.iter().enumerate() {
                if i > 0 { line.push(' '); }
                match ch {
                    FetchPiece::Text(t) => line.push_str(t),
                    FetchPiece::FetchLiteral { label, data } => {
                        line.push_str(&format!("{label} {{{}}}\r\n", data.len()));
                        self.write(&line).await?;
                        self.io.write(data).await?;
                        line = String::new();
                    }
                }
            }
            line.push_str(")\r\n");
            self.write(&line).await?;
        }
        for id in mark_seen {
            if let Ok(Some(mb)) = self.state.db.mark_read(id) { let _ = mb; }
        }
        // Reload message list state to reflect Seen changes for subsequent FETCH in same command? Next sync does.
        self.write(&format!("{tag} OK FETCH command completed in 0.00 seconds.\r\n")).await?;
        Ok(())
    }

    async fn cmd_store(&mut self, tag: &str, args: &str, uid_mode: bool) -> Result<()> {
        if !self.require_auth_selected(tag).await? { return Ok(()); }
        self.sync_selected().await?;
        let mut it = args.splitn(3, ' ');
        let seq_raw = it.next().unwrap_or("");
        let item_raw = it.next().unwrap_or("");
        let flags_raw = it.next().unwrap_or("").trim();
        let max = if uid_mode { self.messages.iter().map(|m| m.imap_uid).max().unwrap_or(0) } else { self.messages.len() as i64 };
        let Ok(set) = SeqSet::parse(seq_raw, max) else { self.write(&format!("{tag} BAD Error in arguments.\r\n")).await?; return Ok(()); };
        let item = item_raw.to_ascii_uppercase();
        let (mode, silent) = match item.as_str() {
            "FLAGS" => ("replace", false), "FLAGS.SILENT" => ("replace", true),
            "+FLAGS" => ("add", false), "+FLAGS.SILENT" => ("add", true),
            "-FLAGS" => ("remove", false), "-FLAGS.SILENT" => ("remove", true),
            _ => { self.write(&format!("{tag} BAD Error in arguments.\r\n")).await?; return Ok(()); }
        };
        if !flags_raw.starts_with('(') || !flags_raw.ends_with(')') { self.write(&format!("{tag} BAD Error in arguments.\r\n")).await?; return Ok(()); }
        let flags_list: Vec<String> = flags_raw[1..flags_raw.len() - 1].split_whitespace().map(|f| f.trim_start_matches(['\\', '+', '-']).to_string()).filter(|f| !f.is_empty()).collect();
        let msgs = self.messages.clone();
        for (idx, m) in msgs.iter().enumerate() {
            let seq = idx as i64 + 1;
            let key = if uid_mode { m.imap_uid } else { seq };
            if !set.contains(key) { continue; }
            let mut current: HashSet<String> = self.flags_for(m).into_iter().map(|f| f.trim_start_matches('\\').to_string()).collect();
            match mode {
                "replace" => { current = flags_list.iter().cloned().collect(); }
                "add" => { for f in &flags_list { current.insert(f.clone()); } }
                _ => { for f in &flags_list { current.remove(f); } }
            }
            if mode == "add" || mode == "replace" {
                if current.iter().any(|f| f.eq_ignore_ascii_case("Seen")) { let _ = self.state.db.mark_read(m.id); }
                if current.iter().any(|f| f.eq_ignore_ascii_case("Deleted")) { let _ = self.state.db.delete_message(m.id); }
            }
            // Store non-Seen/Deleted flags for session visibility; keep Seen/Deleted represented in session map.
            self.flags.insert(m.id, current.iter().filter(|f| !f.eq_ignore_ascii_case("Seen") && !f.eq_ignore_ascii_case("Deleted")).map(|f| format!("\\{f}")).collect());
            if !silent {
                let mut display: Vec<String> = current.into_iter().collect();
                display.sort();
                let mut resp = format!("* {seq} FETCH (FLAGS ({})", display.join(" "));
                if uid_mode { resp.push_str(&format!(" UID {}", m.imap_uid)); }
                resp.push_str(")\r\n");
                self.write(&resp).await?;
            }
        }
        self.write(&format!("{tag} OK STORE command completed in 0.00 seconds.\r\n")).await?;
        Ok(())
    }

    async fn cmd_search(&mut self, tag: &str, args: &str, uid_mode: bool) -> Result<()> {
        if !self.require_auth_selected(tag).await? { return Ok(()); }
        self.sync_selected().await?;
        let tokens = tokenize_search(args);
        let mut idx = 0usize;
        // Optional CHARSET.
        if !tokens.is_empty() && tokens[0].text.eq_ignore_ascii_case("CHARSET") {
            if tokens.len() < 2 || !(tokens[1].text.eq_ignore_ascii_case("US-ASCII") || tokens[1].text.eq_ignore_ascii_case("UTF-8")) {
                self.write(&format!("{tag} NO [BADCHARSET US-ASCII UTF-8] Not supported charset.\r\n")).await?;
                return Ok(());
            }
            idx = 2;
        }
        let criteria = if idx >= tokens.len() {
            SearchExpr::All
        } else {
            match parse_search_group(&tokens, &mut idx, &self.messages) {
                Ok(c) => c,
                Err(SearchError::BadArgs) => { self.write(&format!("{tag} BAD Error in arguments.\r\n")).await?; return Ok(()); }
                Err(SearchError::Unsupported(msg)) => { self.write(&format!("{tag} NO {msg}\r\n")).await?; return Ok(()); }
            }
        };
        let mut ids: Vec<i64> = Vec::new();
        for (i, m) in self.messages.iter().enumerate() {
            if criteria.matches(m) {
                if uid_mode { ids.push(m.imap_uid); } else { ids.push(i as i64 + 1); }
            }
        }
        let list = ids.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(" ");
        self.write(&format!("* SEARCH{}\r\n", if list.is_empty() { String::new() } else { format!(" {list}") })).await?;
        self.write(&format!("{tag} OK SEARCH completed in 0.00 seconds.\r\n")).await?;
        Ok(())
    }

    async fn cmd_copy(&mut self, tag: &str, args: &str, uid_mode: bool) -> Result<()> {
        if !self.require_auth_selected(tag).await? { return Ok(()); }
        self.sync_selected().await?;
        let mut parts = args.splitn(2, ' ');
        let seq_raw = parts.next().unwrap_or("");
        let target_raw = parts.next().unwrap_or("");
        let target = normalize_folder(&unquote(target_raw));
        let max = if uid_mode { self.messages.iter().map(|m| m.imap_uid).max().unwrap_or(0) } else { self.messages.len() as i64 };
        let Ok(set) = SeqSet::parse(seq_raw, max) else { self.write(&format!("{tag} BAD Error in arguments.\r\n")).await?; return Ok(()); };
        let mailbox = self.mailbox_name();
        let Some(target_folder) = self.state.db.get_folder(&mailbox, &target)? else {
            self.write(&format!("{tag} NO [TRYCREATE] Folder '{target}' does not exist\r\n")).await?;
            return Ok(());
        };
        let mb = self.state.db.ensure_mailbox_and_folders(&mailbox)?;
        let msgs = self.messages.clone();
        for (i, m) in msgs.iter().enumerate() {
            let key = if uid_mode { m.imap_uid } else { i as i64 + 1 };
            if set.contains(key) {
                let _ = self.state.db.copy_message_to_folder(m.id, mb.id, target_folder.id)?;
            }
        }
        self.state.notify("messageschanged", vec![json!(mailbox)]);
        self.write(&format!("{tag} OK COPY completed.\r\n")).await?;
        Ok(())
    }

    async fn cmd_append(&mut self, tag: &str, folder_token: &str, flags: &[String], internal_date: Option<DateTime<Utc>>, literal: &[u8]) -> Result<()> {
        if !self.require_auth(tag).await? { return Ok(()); }
        if literal.is_empty() {
            self.write(&format!("{tag} NO No message data received\r\n")).await?;
            return Ok(());
        }
        let folder = normalize_folder(folder_token);
        let mailbox = self.mailbox_name();
        let Some(target_folder) = self.state.db.get_folder(&mailbox, &folder)? else {
            self.write(&format!("{tag} NO [TRYCREATE] Folder '{folder}' does not exist\r\n")).await?;
            return Ok(());
        };
        let mb = self.state.db.ensure_mailbox_and_folders(&mailbox)?;
        let parsed = mailparse::parse_mail(literal).ok();
        let (from, to, subject) = if let Some(p) = &parsed {
            let from = p.headers.iter().find(|h| h.get_key().eq_ignore_ascii_case("From")).map(|h| h.get_value()).unwrap_or_default();
            let to = p.headers.iter().find(|h| h.get_key().eq_ignore_ascii_case("To")).map(|h| h.get_value()).unwrap_or_default();
            let subject = p.headers.iter().find(|h| h.get_key().eq_ignore_ascii_case("Subject")).map(|h| h.get_value()).unwrap_or_default();
            (from, to, subject)
        } else { (String::new(), String::new(), String::new()) };
        let converted = mime::convert_message(literal, Some(&from), &if to.is_empty() { Vec::new() } else { vec![to.clone()] }, &[], false, false, false, internal_date.unwrap_or_else(Utc::now))?;
        let mut msg = converted;
        msg.mailbox_id = mb.id;
        msg.mailbox_folder_id = Some(target_folder.id);
        msg.from = Some(from);
        msg.to = to;
        msg.subject = Some(subject);
        msg.is_unread = !flags.iter().any(|f| f.eq_ignore_ascii_case("Seen"));
        msg.analysis_status = Some("pending".into());
        let inserted = self.state.db.insert_message(msg, self.opts.number_of_messages_to_keep)?;
        self.state.notify("messageschanged", vec![json!(mailbox)]);
        self.state.analysis_queue.enqueue(inserted.id, false);
        self.write(&format!("{tag} OK APPEND completed\r\n")).await?;
        Ok(())
    }
}

async fn handle_connection(stream: TcpStream, _peer: std::net::SocketAddr, opts: Arc<ServerOptions>, state: Arc<AppState>) -> Result<()> {
    let mut session = ImapSession {
        io: ImapIo { stream, buf: Vec::new() },
        opts,
        state,
        rejected: false,
        authenticated: false,
        username: None,
        utf8_enabled: false,
        read_only: false,
        selected_folder: None,
        selected_mailbox: "Default".into(),
        messages: Vec::new(),
        flags: HashMap::new(),
        bad_commands: 0,
        finished: false,
        stalled: false,
    };
    session.run().await
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

enum FetchPiece { Text(String), FetchLiteral { label: String, data: Vec<u8> } }


fn split_fetch_items(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut bracket = 0i32;
    let mut paren = 0i32;
    for c in s.chars() {
        match c {
            '[' => { bracket += 1; cur.push(c); }
            ']' => { bracket -= 1; cur.push(c); }
            '(' => { paren += 1; cur.push(c); }
            ')' => { paren -= 1; cur.push(c); }
            c if c.is_whitespace() && bracket == 0 && paren == 0 => {
                if !cur.is_empty() { out.push(cur.clone()); cur.clear(); }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() { out.push(cur); }
    out
}

fn parse_body_item(up: &str) -> Option<(bool, String)> {
    if let Some(rest) = up.strip_prefix("BODY.PEEK[") {
        let end = rest.rfind(']')?;
        Some((true, rest[..end].to_string()))
    } else if let Some(rest) = up.strip_prefix("BODY[") {
        let end = rest.rfind(']')?;
        Some((false, rest[..end].to_string()))
    } else { None }
}

fn split_partial(section: &str) -> Result<(&str, Option<(usize, usize)>)> {
    if let Some(pos) = section.rfind('<') {
        if section.ends_with('>') {
            let inside = &section[pos + 1..section.len() - 1];
            let (off, cnt) = inside.split_once('.').ok_or_else(|| anyhow!("bad partial"))?;
            return Ok((&section[..pos], Some((off.parse()?, cnt.parse()?))));
        }
    }
    Ok((section, None))
}

fn split_quoted(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = s.trim().chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() { chars.next(); continue; }
        if c == '"' {
            chars.next();
            let mut cur = String::new();
            while let Some(ch) = chars.next() {
                if ch == '\\' { if let Some(n) = chars.next() { cur.push(n); } }
                else if ch == '"' { break; }
                else { cur.push(ch); }
            }
            out.push(cur);
        } else {
            let mut cur = String::new();
            while let Some(&ch) = chars.peek() {
                if ch.is_whitespace() { break; }
                cur.push(ch); chars.next();
            }
            out.push(cur);
        }
    }
    out
}

fn take_quoted(s: &str) -> (String, String) {
    let s = s.trim_start();
    if !s.starts_with('"') { return (String::new(), s.to_string()); }
    let mut cur = String::new();
    let mut chars = s[1..].chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' { if let Some(n) = chars.next() { cur.push(n); } }
        else if ch == '"' {
            let rest: String = chars.collect();
            return (cur, rest);
        } else { cur.push(ch); }
    }
    (cur, String::new())
}

fn unquote(s: &str) -> String {
    let trimmed = s.trim();
    if trimmed.starts_with('"') { take_quoted(trimmed).0 } else { trimmed.to_string() }
}

fn normalize_folder(name: &str) -> String {
    let t = name.trim().trim_end_matches('/');
    if t.eq_ignore_ascii_case("INBOX") && !t.contains('/') { "INBOX".into() } else { t.to_string() }
}

fn ancestors(name: &str) -> Vec<String> {
    let mut out = Vec::new();
    let parts: Vec<&str> = name.split('/').collect();
    for i in 1..parts.len() {
        out.push(parts[..i].join("/"));
    }
    out
}

fn folder_pattern_regex(combined: &str) -> String {
    let mut out = String::from("^");
    for ch in combined.chars() {
        match ch {
            '*' => out.push_str(".*"),
            '%' => out.push_str("[^/]*"),
            c => { out.push_str(&regex::escape(&c.to_string())); }
        }
    }
    out.push('$');
    out
}

enum AppendCommand {
    Literal { folder_token: String, flags: Vec<String>, date: Option<DateTime<Utc>>, size: usize },
    UntaggedBad(String),
    TaggedBad,
}

fn parse_literal_marker(text: &str) -> std::result::Result<usize, AppendCommand> {
    let t = text.trim_start();
    if !t.starts_with('{') {
        return Err(AppendCommand::UntaggedBad(format!("No parenthesized value '{}' !", t.trim())));
    }
    let Some(close) = t.find('}') else {
        return Err(AppendCommand::UntaggedBad(format!("No parenthesized value '{}' !", t.trim())));
    };
    let inner = &t[1..close];
    if t[close + 1..].trim().is_empty() {
        match inner.parse::<usize>() {
            Ok(size) => Ok(size),
            Err(_) => Err(AppendCommand::UntaggedBad(format!("The input string '{}' was not in a correct format.", inner))),
        }
    } else if inner.chars().all(|c| c.is_ascii_digit()) || inner.is_empty() {
        Err(AppendCommand::TaggedBad)
    } else {
        Err(AppendCommand::UntaggedBad(format!("The input string '{}' was not in a correct format.", inner)))
    }
}

fn parse_append_command(args: &str) -> AppendCommand {
    let mut rest = args.trim_start().to_string();
    if rest.is_empty() {
        return AppendCommand::UntaggedBad("Value cannot be null. (Parameter 'date')".into());
    }
    // Folder token: quoted or up to the first space.
    let (folder_token, after_folder) = if rest.starts_with('"') {
        let (tok, after) = take_quoted(&rest);
        (tok, after.to_string())
    } else {
        let mut sp = rest.splitn(2, ' ');
        let tok = sp.next().unwrap_or("").to_string();
        (tok, sp.next().unwrap_or("").to_string())
    };
    let _ = &mut rest;
    rest = after_folder.trim_start().to_string();
    // Optional flags parenthesized list.
    let mut flags: Vec<String> = Vec::new();
    if rest.starts_with('(') {
        if let Some(end) = rest.find(')') {
            for f in rest[1..end].split_whitespace() {
                // LumiSoft drops the first character of every flag token
                // (e.g. "\\Seen" becomes "Seen").
                if f.len() > 1 {
                    flags.push(f[1..].to_string());
                } else if f.len() == 1 {
                    flags.push(String::new());
                }
            }
            rest = rest[end + 1..].trim_start().to_string();
        }
    }
    if rest.is_empty() {
        return AppendCommand::UntaggedBad("Value cannot be null. (Parameter 'date')".into());
    }
    // Literal directly (no date specified).
    if rest.starts_with('{') {
        return match parse_literal_marker(&rest) {
            Ok(size) => AppendCommand::Literal { folder_token, flags, date: None, size },
            Err(e) => e,
        };
    }
    // Date token.
    let (date_token, quoted, after_date) = if rest.starts_with('"') {
        let (tok, after) = take_quoted(&rest);
        (tok, true, after.trim_start().to_string())
    } else {
        let mut sp = rest.splitn(2, ' ');
        let tok = sp.next().unwrap_or("").to_string();
        (tok, false, sp.next().unwrap_or("").trim_start().to_string())
    };
    let parsed_date = parse_imap_date(&date_token).ok();
    if parsed_date.is_none() {
        if quoted {
            return AppendCommand::UntaggedBad(format!("Argument 'date' value '{}' is not valid IMAP date.", date_token));
        } else {
            // Try RFC 2822 date-time parsing as LumiSoft's ParseDate accepts it.
            let rfc = DateTime::parse_from_rfc2822(&date_token).ok().map(|d| d.with_timezone(&Utc));
            if rfc.is_none() {
                return AppendCommand::UntaggedBad(format!("Argumnet 'value' value '{}' is not valid RFC 822/2822 date-time string.", date_token));
            }
            let after_ltrim = after_date.trim_start();
            if after_ltrim.is_empty() {
                return AppendCommand::UntaggedBad("No parenthesized value '' !".into());
            }
            return match parse_literal_marker(after_ltrim) {
                Ok(size) => AppendCommand::Literal { folder_token, flags, date: rfc, size },
                Err(e) => e,
            };
        }
    }
    let date = parsed_date;
    let after_ltrim = after_date.trim_start();
    if after_ltrim.is_empty() {
        return AppendCommand::UntaggedBad("No parenthesized value '' !".into());
    }
    match parse_literal_marker(after_ltrim) {
        Ok(size) => AppendCommand::Literal { folder_token, flags, date, size },
        Err(e) => e,
    }
}

fn parse_imap_date(s: &str) -> Result<DateTime<Utc>> {
    let t = s.trim().trim_matches('"');
    // format like 24-Dec-2026 22:00:00 +0000
    let parts: Vec<&str> = t.split_whitespace().collect();
    if parts.len() >= 3 {
        let date = NaiveDate::parse_from_str(parts[0], "%d-%b-%Y")?;
        let time = chrono::NaiveTime::parse_from_str(parts[1], "%H:%M:%S")?;
        return Ok(Utc.from_utc_datetime(&chrono::NaiveDateTime::new(date, time)));
    }
    bail!("invalid date")
}

#[derive(Debug, Clone)]
struct SeqSet { ranges: Vec<(i64, i64)> }
impl SeqSet {
    fn parse(s: &str, max: i64) -> Result<Self> {
        if s.trim().is_empty() { bail!("empty"); }
        let mut ranges = Vec::new();
        for tok in s.trim().split(',') {
            let (a, b) = match tok.split_once(':') { Some((a, b)) => (a, b), None => (tok, tok) };
            let parse_num = |x: &str| -> Result<i64> {
                if x == "*" { Ok(max) } else { let v: i64 = x.parse()?; if v < 1 { bail!("bad"); } Ok(v) }
            };
            let start = parse_num(a)?;
            let end = parse_num(b)?;
            ranges.push((start.min(end), start.max(end)));
        }
        Ok(Self { ranges })
    }
    fn contains(&self, n: i64) -> bool { self.ranges.iter().any(|(a, b)| n >= *a && n <= *b) }
}

fn header_bytes(data: &[u8]) -> &[u8] {
    if let Some(pos) = find_header_end(data) { &data[..pos + 4] } else { data }
}
fn body_bytes(data: &[u8]) -> &[u8] {
    if let Some(pos) = find_header_end(data) { &data[pos + 4..] } else { &[] }
}
fn find_header_end(data: &[u8]) -> Option<usize> {
    data.windows(4).position(|w| w == b"\r\n\r\n").or_else(|| data.windows(2).position(|w| w == b"\n\n").map(|p| p))
}

fn filter_headers(data: &[u8], names: &[String], not: bool) -> Vec<u8> {
    let head = header_bytes(data);
    let text = String::from_utf8_lossy(head);
    let mut out = Vec::new();
    let mut keep = true;
    for line in text.split("\r\n") {
        if line.is_empty() { continue; }
        if !line.starts_with(' ') && !line.starts_with('\t') {
            let key = line.split(':').next().unwrap_or("").to_ascii_lowercase();
            let matched = names.iter().any(|n| n == &key);
            keep = if not { !matched } else { matched };
        }
        if keep { out.extend_from_slice(line.as_bytes()); out.extend_from_slice(b"\r\n"); }
    }
    out.extend_from_slice(b"\r\n");
    out
}

fn build_envelope(m: &MessageDb) -> String {
    let parsed = mailparse::parse_mail(&m.data).ok();
    let date = parsed.as_ref().and_then(|p| p.headers.iter().find(|h| h.get_key().eq_ignore_ascii_case("Date")).map(|h| h.get_value())).unwrap_or_default();
    let subject = parsed.as_ref().and_then(|p| p.headers.iter().find(|h| h.get_key().eq_ignore_ascii_case("Subject")).map(|h| h.get_value())).or_else(|| m.subject.clone()).unwrap_or_default();
    let from = parsed.as_ref().map(|p| envelope_addrs(p, "From", false)).unwrap_or_else(|| "NIL".into());
    let to = parsed.as_ref().map(|p| envelope_addrs(p, "To", true)).unwrap_or_else(|| "NIL".into());
    let cc = parsed.as_ref().map(|p| envelope_addrs(p, "Cc", true)).unwrap_or_else(|| "NIL".into());
    let bcc = "NIL".to_string();
    let msgid = parsed.as_ref().and_then(|p| p.headers.iter().find(|h| h.get_key().eq_ignore_ascii_case("Message-ID")).map(|h| h.get_value())).unwrap_or_default();
    let irt = parsed.as_ref().and_then(|p| p.headers.iter().find(|h| h.get_key().eq_ignore_ascii_case("In-Reply-To")).map(|h| h.get_value())).unwrap_or_default();
    let q = |s: &str| if s.is_empty() { "NIL".to_string() } else { format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")) };
    format!("({} {} {} {} {} {} {})", q(&date), q(&subject), from, to, cc, bcc, format!("{} {}", q(&irt), q(&msgid)))
}

fn envelope_addrs(p: &mailparse::ParsedMail<'_>, key: &str, is_list: bool) -> String {
    let Some(h) = p.headers.iter().find(|h| h.get_key().eq_ignore_ascii_case(key)) else { return "NIL".into(); };
    let Ok(list) = mailparse::addrparse_header(h) else { return "NIL".into(); };
    let mut items = Vec::new();
    for a in list.iter() {
        match a {
            mailparse::MailAddr::Single(s) => {
                let (mailbox, host) = s.addr.rsplit_once('@').unwrap_or((&s.addr, ""));
                let name = s.display_name.clone().unwrap_or_default();
                items.push(format!("({} NIL {} {})", if name.is_empty() { "NIL".into() } else { format!("\"{}\"", name.replace('"', "\\\"")) }, mailbox, host));
            }
            mailparse::MailAddr::Group(g) => {
                for s in &g.addrs {
                    let (mailbox, host) = s.addr.rsplit_once('@').unwrap_or((&s.addr, ""));
                    items.push(format!("(NIL NIL {} {})", mailbox, host));
                }
            }
        }
    }
    if items.is_empty() { return "NIL".into(); }
    if is_list { format!("({})", items.join("")) } else { items.join("") }
}

fn build_bodystructure(data: &[u8]) -> String {
    let Ok(p) = mailparse::parse_mail(data) else { return "(\"TEXT\" \"PLAIN\" (\"CHARSET\" \"UTF-8\") NIL NIL \"7BIT\" 0 0)".into(); };
    fn walk(p: &mailparse::ParsedMail<'_>) -> String {
        let ct = p.ctype.mimetype.to_ascii_uppercase();
        if ct.starts_with("MULTIPART/") && !p.subparts.is_empty() {
            let subs: Vec<String> = p.subparts.iter().map(walk).collect();
            return format!("({} \"{}\")", subs.join(""), ct.strip_prefix("MULTIPART/").unwrap_or(""));
        }
        let main = ct.split('/').next().unwrap_or("TEXT").to_string();
        let sub = ct.split('/').nth(1).unwrap_or("PLAIN").to_string();
        let len = p.get_body_raw().map(|b| b.len()).unwrap_or(0);
        format!("(\"{main}\" \"{sub}\" (\"CHARSET\" \"UTF-8\") NIL NIL \"7BIT\" {len})")
    }
    walk(&p)
}

// ---------- SEARCH parser ----------

#[derive(Debug, Clone)]
struct SearchToken { text: String, quoted: bool, lparen: bool, rparen: bool }

fn tokenize_search(args: &str) -> Vec<SearchToken> {
    let mut out = Vec::new();
    let mut chars = args.trim().chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() { chars.next(); continue; }
        if c == '(' { chars.next(); out.push(SearchToken { text: "(".into(), quoted: false, lparen: true, rparen: false }); continue; }
        if c == ')' { chars.next(); out.push(SearchToken { text: ")".into(), quoted: false, lparen: false, rparen: true }); continue; }
        if c == '"' {
            chars.next();
            let mut s = String::new();
            while let Some(ch) = chars.next() {
                if ch == '\\' { if let Some(n) = chars.next() { s.push(n); } }
                else if ch == '"' { break; }
                else { s.push(ch); }
            }
            out.push(SearchToken { text: s, quoted: true, lparen: false, rparen: false });
        } else {
            let mut s = String::new();
            while let Some(&ch) = chars.peek() {
                if ch.is_whitespace() || ch == '(' || ch == ')' { break; }
                s.push(ch); chars.next();
            }
            out.push(SearchToken { text: s, quoted: false, lparen: false, rparen: false });
        }
    }
    out
}

#[derive(Debug)]
enum SearchError { BadArgs, Unsupported(String) }

#[derive(Debug, Clone)]
enum SearchExpr {
    All,
    And(Vec<SearchExpr>),
    Or(Box<SearchExpr>, Box<SearchExpr>),
    Not(Box<SearchExpr>),
    Unseen, Seen,
    ContainsFrom(String), ContainsTo(String), ContainsSubject(String), ContainsBody(String),
    Since(DateTime<Utc>), Younger(i64), Older(i64), Uid(SeqSet),
}

impl SearchExpr {
    fn matches(&self, m: &MessageDb) -> bool {
        match self {
            SearchExpr::All => true,
            SearchExpr::And(list) => list.iter().all(|e| e.matches(m)),
            SearchExpr::Or(a, b) => a.matches(m) || b.matches(m),
            SearchExpr::Not(a) => !a.matches(m),
            SearchExpr::Unseen => m.is_unread,
            SearchExpr::Seen => !m.is_unread,
            SearchExpr::ContainsFrom(s) => m.from.as_deref().unwrap_or("").to_lowercase().contains(&s.to_lowercase()),
            SearchExpr::ContainsTo(s) => m.to.as_deref().unwrap_or("").to_lowercase().contains(&s.to_lowercase()),
            SearchExpr::ContainsSubject(s) => m.subject.as_deref().unwrap_or("").to_lowercase().contains(&s.to_lowercase()),
            SearchExpr::ContainsBody(s) => m.body_text.as_deref().unwrap_or("").to_lowercase().contains(&s.to_lowercase()),
            SearchExpr::Since(d) => m.received_date.date_naive() >= d.date_naive(),
            SearchExpr::Younger(sec) => m.received_date >= Utc::now() - chrono::Duration::seconds(*sec),
            SearchExpr::Older(sec) => m.received_date < Utc::now() - chrono::Duration::seconds(*sec),
            SearchExpr::Uid(set) => set.contains(m.imap_uid),
        }
    }
}

fn parse_search_group(tokens: &[SearchToken], idx: &mut usize, all_msgs: &[MessageDb]) -> std::result::Result<SearchExpr, SearchError> {
    let mut list = Vec::new();
    while *idx < tokens.len() {
        if tokens[*idx].rparen { *idx += 1; break; }
        if tokens[*idx].lparen {
            *idx += 1;
            list.push(parse_search_group(tokens, idx, all_msgs)?);
            continue;
        }
        list.push(parse_search_key(tokens, idx, all_msgs)?);
    }
    if list.len() == 1 { Ok(list.remove(0)) } else { Ok(SearchExpr::And(list)) }
}

fn next_string(tokens: &[SearchToken], idx: &mut usize) -> std::result::Result<String, SearchError> {
    if *idx >= tokens.len() || tokens[*idx].lparen || tokens[*idx].rparen { return Err(SearchError::BadArgs); }
    let s = tokens[*idx].text.clone();
    *idx += 1;
    Ok(s)
}

fn parse_search_key(tokens: &[SearchToken], idx: &mut usize, all_msgs: &[MessageDb]) -> std::result::Result<SearchExpr, SearchError> {
    if *idx >= tokens.len() { return Err(SearchError::BadArgs); }
    let tok = &tokens[*idx];
    if tok.lparen { *idx += 1; return parse_search_group(tokens, idx, all_msgs); }
    let key = tok.text.to_ascii_uppercase();
    *idx += 1;
    if tok.quoted { return Err(SearchError::BadArgs); }
    match key.as_str() {
        "ALL" => Ok(SearchExpr::All),
        "SEEN" => Ok(SearchExpr::Seen),
        "UNSEEN" => Ok(SearchExpr::Unseen),
        "FROM" => Ok(SearchExpr::ContainsFrom(next_string(tokens, idx)?)),
        "TO" => Ok(SearchExpr::ContainsTo(next_string(tokens, idx)?)),
        "SUBJECT" => Ok(SearchExpr::ContainsSubject(next_string(tokens, idx)?)),
        "HEADER" => {
            let field = next_string(tokens, idx)?;
            let value = next_string(tokens, idx)?;
            if value.trim().is_empty() { Ok(SearchExpr::All) } else { let _ = field; Ok(SearchExpr::ContainsBody(value)) }
        }
        "NOT" => {
            if *idx < tokens.len() && tokens[*idx].lparen {
                *idx += 1;
                let inner = parse_search_group(tokens, idx, all_msgs)?;
                Ok(SearchExpr::Not(Box::new(inner)))
            } else {
                Ok(SearchExpr::Not(Box::new(parse_search_key(tokens, idx, all_msgs)?)))
            }
        }
        "OR" => {
            let left = parse_one(tokens, idx, all_msgs)?;
            let right = parse_one(tokens, idx, all_msgs)?;
            Ok(SearchExpr::Or(Box::new(left), Box::new(right)))
        }
        "SINCE" | "BEFORE" | "ON" | "SENTBEFORE" | "SENTON" | "SENTSINCE" => {
            let s = next_string(tokens, idx)?;
            let d = parse_imap_date(&s).map_err(|_| SearchError::BadArgs)?;
            if key == "SINCE" { Ok(SearchExpr::Since(d)) } else { Err(SearchError::Unsupported(format!("The criteria '{key} is not supported"))) }
        }
        "YOUNGER" => { let s = next_string(tokens, idx)?; let n: i64 = s.parse().map_err(|_| SearchError::BadArgs)?; Ok(SearchExpr::Younger(n)) }
        "OLDER" => { let s = next_string(tokens, idx)?; let n: i64 = s.parse().map_err(|_| SearchError::BadArgs)?; Ok(SearchExpr::Older(n)) }
        "UID" => {
            let s = next_string(tokens, idx)?;
            let max = all_msgs.iter().map(|m| m.imap_uid).max().unwrap_or(0);
            let set = SeqSet::parse(&s, max).map_err(|_| SearchError::BadArgs)?;
            Ok(SearchExpr::Uid(set))
        }
        "DRAFT" | "FLAGGED" | "DELETED" => Ok(SearchExpr::And(Vec::new())),
        "ANSWERED" | "UNANSWERED" | "UNDELETED" | "UNDRAFT" | "UNFLAGGED" | "UNKEYWORD" | "KEYWORD" | "BCC" | "BEFORE" | "BODY" | "CC" | "LARGER" | "SMALLER" | "NEW" | "OLD" | "RECENT" | "TEXT" | "SEQSET" => {
            Err(SearchError::Unsupported(format!("The criteria '{key} is not supported")))
        }
        _ => Err(SearchError::BadArgs),
    }
}

fn parse_one(tokens: &[SearchToken], idx: &mut usize, all_msgs: &[MessageDb]) -> std::result::Result<SearchExpr, SearchError> {
    if *idx >= tokens.len() { return Err(SearchError::BadArgs); }
    if tokens[*idx].lparen {
        *idx += 1;
        return parse_search_group(tokens, idx, all_msgs);
    }
    parse_search_key(tokens, idx, all_msgs)
}
