//! Outbound SMTP relay client and outgoing MIME message builder.
use crate::config::RelayOptions;
use anyhow::{anyhow, bail, Result};
use base64::Engine as _;
use chrono::Utc;
use rustls::pki_types::ServerName;
use rustls::RootCertStore;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;
use tokio_rustls::TlsConnector;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayedRecipient {
    pub email: String,
    pub relay_date: chrono::DateTime<Utc>,
}

enum RelayStream {
    Plain(TcpStream),
    Tls(Box<TlsStream<TcpStream>>),
}

impl RelayStream {
    async fn read_line(&mut self) -> Result<String> {
        let mut buf = Vec::new();
        loop {
            let mut b = [0u8; 1];
            let n = match self {
                RelayStream::Plain(s) => s.read(&mut b).await?,
                RelayStream::Tls(s) => s.read(&mut b).await?,
            };
            if n == 0 {
                if buf.is_empty() { bail!("Connection closed by relay server"); }
                break;
            }
            buf.push(b[0]);
            if b[0] == b'\n' { break; }
        }
        Ok(String::from_utf8_lossy(&buf).trim_end_matches(['\r', '\n']).to_string())
    }

    async fn write_all(&mut self, data: &[u8]) -> Result<()> {
        match self {
            RelayStream::Plain(s) => s.write_all(data).await?,
            RelayStream::Tls(s) => s.write_all(data).await?,
        }
        Ok(())
    }
}

async fn read_response(stream: &mut RelayStream) -> Result<(u16, String)> {
    let line = stream.read_line().await?;
    if line.len() < 3 { bail!("Invalid SMTP response from relay: {line}"); }
    let code: u16 = line[..3].parse().map_err(|_| anyhow!("Invalid SMTP response code from relay: {line}"))?;
    let mut text = line;
    while text.as_bytes().get(3) == Some(&b'-') {
        text = stream.read_line().await?;
    }
    Ok((code, text))
}

async fn command(stream: &mut RelayStream, cmd: &str, expected: &[u16]) -> Result<String> {
    stream.write_all(format!("{cmd}\r\n").as_bytes()).await?;
    let (code, line) = read_response(stream).await?;
    if !expected.contains(&code) {
        bail!("Relay SMTP error for command '{cmd}': {line}");
    }
    Ok(line)
}

async fn upgrade_tls(stream: RelayStream, hostname: &str) -> Result<RelayStream> {
    let RelayStream::Plain(tcp) = stream else { bail!("Connection is already TLS"); };
    let mut roots = RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let config = rustls::ClientConfig::builder().with_root_certificates(roots).with_no_client_auth();
    let connector = TlsConnector::from(Arc::new(config));
    let server_name = ServerName::try_from(hostname.to_string()).map_err(|_| anyhow!("Invalid relay server name '{hostname}'"))?;
    let tls = connector.connect(server_name, tcp).await?;
    Ok(RelayStream::Tls(Box::new(tls)))
}

fn ehlo_caps(hello_response: &str) -> String {
    // read_response already consumed continuation lines; do EHLO manually to capture all lines.
    hello_response.to_ascii_uppercase()
}

async fn do_ehlo(stream: &mut RelayStream) -> Result<String> {
    stream.write_all(format!("EHLO {}\r\n", crate::config::default_hostname()).as_bytes()).await?;
    let line = stream.read_line().await?;
    if line.len() < 3 { bail!("Invalid EHLO response from relay: {line}"); }
    let code: u16 = line[..3].parse().map_err(|_| anyhow!("Invalid SMTP response code from relay: {line}"))?;
    if code != 250 { bail!("Relay EHLO failed: {line}"); }
    let mut caps = String::new();
    let mut cur = line;
    while cur.as_bytes().get(3) == Some(&b'-') {
        if cur.len() > 4 { caps.push_str(&cur[4..].to_ascii_uppercase()); caps.push('\n'); }
        cur = stream.read_line().await?;
    }
    if cur.len() > 4 { caps.push_str(&cur[4..].to_ascii_uppercase()); caps.push('\n'); }
    Ok(caps)
}

/// Sends one raw RFC822 message through the configured relay SMTP server.
pub async fn relay_send_raw(options: &RelayOptions, sender: &str, recipient: &str, data: &[u8]) -> Result<RelayedRecipient> {
    if !options.is_enabled() { bail!("Relay SMTP server must be configued to send messages."); }
    let host = &options.smtp_server;
    let addr = format!("{host}:{}", options.smtp_port);
    let tcp = tokio::time::timeout(Duration::from_secs(30), TcpStream::connect(&addr)).await??;
    let mut stream = RelayStream::Plain(tcp);
    if options.tls_mode.eq_ignore_ascii_case("SslOnConnect") {
        stream = upgrade_tls(stream, host).await?;
    }
    let (code, line) = read_response(&mut stream).await?;
    if code != 220 { bail!("Relay server rejected connection: {line}"); }
    let mut caps = do_ehlo(&mut stream).await?;
    let mode = options.tls_mode.to_ascii_lowercase();
    let wants_starttls = matches!(mode.as_str(), "auto" | "starttls" | "starttlswhenavailable");
    if wants_starttls {
        if caps.contains("STARTTLS") {
            let _ = command(&mut stream, "STARTTLS", &[220]).await?;
            stream = upgrade_tls(stream, host).await?;
            caps = do_ehlo(&mut stream).await?;
        } else if mode == "starttls" {
            bail!("Relay server does not support STARTTLS");
        }
    }
    authenticate(&mut stream, options, &caps).await?;
    send_envelope(&mut stream, sender, recipient, data).await?;
    Ok(RelayedRecipient { email: recipient.to_string(), relay_date: Utc::now() })
}

async fn authenticate(stream: &mut RelayStream, options: &RelayOptions, caps: &str) -> Result<()> {
    if options.login.is_empty() { return Ok(()); }
    if caps.contains("PLAIN") {
        let payload = base64::engine::general_purpose::STANDARD.encode(format!("\0{}\0{}", options.login, options.password));
        command(stream, &format!("AUTH PLAIN {payload}"), &[235]).await?;
    } else if caps.contains("LOGIN") {
        command(stream, "AUTH LOGIN", &[334]).await?;
        let user = base64::engine::general_purpose::STANDARD.encode(&options.login);
        command(stream, &user, &[334]).await?;
        let pass = base64::engine::general_purpose::STANDARD.encode(&options.password);
        command(stream, &pass, &[235]).await?;
    } else {
        bail!("Relay server does not advertise a supported AUTH mechanism");
    }
    Ok(())
}

async fn send_envelope(stream: &mut RelayStream, sender: &str, recipient: &str, data: &[u8]) -> Result<()> {
    command(stream, &format!("MAIL FROM:<{sender}>"), &[250]).await?;
    command(stream, &format!("RCPT TO:<{recipient}>"), &[250, 251]).await?;
    command(stream, "DATA", &[354]).await?;
    let normalized = normalize_crlf(data);
    let mut stuffed = Vec::with_capacity(normalized.len() + 16);
    let mut at_line_start = true;
    for &b in &normalized {
        if at_line_start && b == b'.' { stuffed.push(b'.'); }
        stuffed.push(b);
        at_line_start = b == b'\n';
    }
    stream.write_all(&stuffed).await?;
    if !normalized.is_empty() && !normalized.ends_with(b"\r\n") {
        stream.write_all(b"\r\n").await?;
    }
    stream.write_all(b".\r\n").await?;
    let (code, line) = read_response(stream).await?;
    if code != 250 { bail!("Relay DATA rejected: {line}"); }
    let _ = command(stream, "QUIT", &[221]).await;
    Ok(())
}

fn normalize_crlf(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 16);
    let mut i = 0;
    while i < data.len() {
        match data[i] {
            b'\r' => {
                if i + 1 < data.len() && data[i + 1] == b'\n' { out.extend_from_slice(b"\r\n"); i += 2; }
                else { out.extend_from_slice(b"\r\n"); i += 1; }
            }
            b'\n' => { out.extend_from_slice(b"\r\n"); i += 1; }
            b => { out.push(b); i += 1; }
        }
    }
    out
}

#[derive(Debug, Clone, Default)]
pub struct OutgoingAttachment {
    pub file_name: String,
    pub content_type: String,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct OutgoingMessage {
    pub from: String,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub subject: String,
    pub body_html: String,
    pub attachments: Vec<OutgoingAttachment>,
    pub headers: Vec<(String, String)>,
}

pub fn build_outgoing_eml(msg: &OutgoingMessage, hostname: &str) -> Vec<u8> {
    let domain = msg.from.rsplit_once('@').map(|(_, d)| d.to_string()).unwrap_or_else(|| hostname.to_string());
    let message_id = format!("<{}@{}>", Uuid::new_v4(), domain);
    let mut out = String::new();
    out.push_str(&format!("From: {}\r\n", msg.from));
    if !msg.to.is_empty() { out.push_str(&format!("To: {}\r\n", msg.to.join(", "))); }
    if !msg.cc.is_empty() { out.push_str(&format!("Cc: {}\r\n", msg.cc.join(", "))); }
    out.push_str(&format!("Subject: {}\r\n", msg.subject));
    out.push_str(&format!("Date: {}\r\n", Utc::now().to_rfc2822()));
    out.push_str(&format!("Message-ID: {}\r\n", message_id));
    out.push_str("MIME-Version: 1.0\r\n");
    for (k, v) in &msg.headers {
        out.push_str(&format!("{k}: {v}\r\n"));
    }
    let mut body = String::new();
    let mixed_boundary = format!("----=_Part_{}", Uuid::new_v4().simple());
    let alt_boundary = format!("----=_Alt_{}", Uuid::new_v4().simple());
    if msg.attachments.is_empty() {
        if msg.body_html.contains("text/plain") {
            out.push_str(&format!("Content-Type: multipart/alternative; boundary=\"{alt_boundary}\"\r\n\r\n"));
            body.push_str(&format!("--{alt_boundary}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\n"));
            body.push_str(&base64_wrapped(msg.subject.as_bytes()));
            body.push_str(&format!("\r\n--{alt_boundary}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\n"));
            body.push_str(&base64_wrapped(msg.body_html.as_bytes()));
            body.push_str(&format!("\r\n--{alt_boundary}--\r\n"));
        } else {
            out.push_str("Content-Type: text/html; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\n");
            body.push_str(&base64_wrapped(msg.body_html.as_bytes()));
        }
    } else {
        out.push_str(&format!("Content-Type: multipart/mixed; boundary=\"{mixed_boundary}\"\r\n\r\n"));
        body.push_str(&format!("--{mixed_boundary}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\n"));
        body.push_str(&base64_wrapped(msg.body_html.as_bytes()));
        for att in &msg.attachments {
            body.push_str(&format!("\r\n--{mixed_boundary}\r\nContent-Type: {}; name=\"{}\"\r\nContent-Disposition: attachment; filename=\"{}\"\r\nContent-Transfer-Encoding: base64\r\n\r\n", if att.content_type.is_empty() { "application/octet-stream" } else { &att.content_type }, att.file_name, att.file_name));
            body.push_str(&base64_wrapped(&att.data));
        }
        body.push_str(&format!("\r\n--{mixed_boundary}--\r\n"));
    }
    format!("{out}{body}").into_bytes()
}

fn base64_wrapped(data: &[u8]) -> String {
    let encoded = base64::engine::general_purpose::STANDARD.encode(data);
    let mut out = String::new();
    for chunk in encoded.as_bytes().chunks(76) {
        out.push_str(&String::from_utf8_lossy(chunk));
        out.push_str("\r\n");
    }
    out
}

/// Send an already-parsed raw message through relay using the configured sender (or From header).
pub async fn relay_captured_message(options: &RelayOptions, raw_data: &[u8], sender_override: &str, recipients: &[String]) -> (Vec<RelayedRecipient>, Vec<(String, String)>) {
    let mut results = Vec::new();
    let mut errors = Vec::new();
    let sender = if sender_override.trim().is_empty() {
        extract_from_header(raw_data).unwrap_or_default()
    } else {
        sender_override.to_string()
    };
    let mut data = raw_data.to_vec();
    if !sender_override.trim().is_empty() {
        data = replace_from_header(raw_data, sender_override);
    }
    for rcpt in recipients {
        match relay_send_raw(options, &sender, rcpt, &data).await {
            Ok(r) => results.push(r),
            Err(e) => errors.push((rcpt.clone(), e.to_string())),
        }
    }
    (results, errors)
}

fn extract_from_header(raw: &[u8]) -> Option<String> {
    let parsed = mailparse::parse_mail(raw).ok()?;
    let h = parsed.headers.iter().find(|h| h.get_key().eq_ignore_ascii_case("From"))?;
    let list = mailparse::addrparse_header(h).ok()?;
    for a in list.iter() {
        match a {
            mailparse::MailAddr::Single(s) => return Some(s.addr.clone()),
            mailparse::MailAddr::Group(g) => if let Some(s) = g.addrs.first() { return Some(s.addr.clone()); },
        }
    }
    None
}

fn replace_from_header(raw: &[u8], sender: &str) -> Vec<u8> {
    let text = String::from_utf8_lossy(raw);
    let (head, body) = match text.find("\r\n\r\n") {
        Some(i) => (&text[..i], &text[i + 4..]),
        None => return raw.to_vec(),
    };
    let mut lines: Vec<String> = Vec::new();
    let mut replaced = false;
    let headers: Vec<&str> = head.split("\r\n").collect();
    let mut i = 0;
    while i < headers.len() {
        let line = headers[i];
        if !replaced && line.len() >= 5 && line[..5].eq_ignore_ascii_case("From:") {
            lines.push(format!("From: {sender}"));
            replaced = true;
            i += 1;
            while i < headers.len() && (headers[i].starts_with(' ') || headers[i].starts_with('\t')) { i += 1; }
            continue;
        }
        lines.push(line.to_string());
        i += 1;
    }
    let new_head = lines.join("\r\n");
    format!("{new_head}\r\n\r\n{body}").into_bytes()
}
