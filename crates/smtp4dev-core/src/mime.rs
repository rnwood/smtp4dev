//! MIME/EML parsing, decoding, metadata extraction and API conversion.
use crate::db::{MessageDb, NewMessage};
use crate::model::*;
use anyhow::{anyhow, Result};
use chrono::{DateTime, Utc};
use encoding_rs::Encoding;
use mailparse::{addrparse_header, MailAddr, MailHeader, MailHeaderMap, ParsedMail};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MimeMetadata {
    #[serde(default)]
    pub cc: Vec<String>,
    #[serde(default)]
    pub attachment_filenames: Vec<String>,
    #[serde(default)]
    pub has_html_body: bool,
    #[serde(default)]
    pub has_text_body: bool,
    #[serde(default)]
    pub content_type: String,
    #[serde(default)]
    pub part_count: i32,
    #[serde(default)]
    pub has_duplicated_content_ids: Option<bool>,
}

impl Default for MimeMetadata {
    fn default() -> Self {
        Self {
            cc: Vec::new(),
            attachment_filenames: Vec::new(),
            has_html_body: false,
            has_text_body: false,
            content_type: String::new(),
            part_count: 0,
            has_duplicated_content_ids: None,
        }
    }
}

pub fn decode_punycode(input: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"(?i)xn--[a-z0-9-]+").unwrap());
    re.replace_all(input, |caps: &regex::Captures| {
        let token = &caps[0];
        let (decoded, err) = idna::domain_to_unicode(token);
        if err.is_err() || decoded.is_empty() { token.to_string() } else { decoded.to_string() }
    })
    .into_owned()
}

pub fn charset_decode(bytes: &[u8], charset: Option<&str>) -> String {
    let label = charset.unwrap_or("utf-8");
    if let Some(enc) = Encoding::for_label(label.trim().as_bytes()) {
        let (s, _, _) = enc.decode(bytes);
        s.into_owned()
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

pub fn body_text_from_raw(data: &[u8], session_encoding: Option<&str>) -> String {
    if let Some(enc_name) = session_encoding.filter(|s| !s.is_empty()) {
        if let Some(enc) = Encoding::for_label(enc_name.as_bytes()) {
            let (s, _, _) = enc.decode(data);
            return s.into_owned();
        }
    }
    // .NET Encoding.Latin1
    encoding_rs::WINDOWS_1252.decode(data).0.into_owned()
}

pub fn raw_message_text(data: &[u8], root_charset: Option<&str>, session_encoding: Option<&str>) -> String {
    if let Some(cs) = root_charset.filter(|s| !s.trim().is_empty()) {
        if let Some(enc) = Encoding::for_label(cs.trim().as_bytes()) {
            let (s, _, _) = enc.decode(data);
            return s.into_owned();
        }
    }
    body_text_from_raw(data, session_encoding)
}

fn header_value(headers: &[MailHeader<'_>], name: &str) -> Option<String> {
    headers.iter().find(|h| h.get_key().eq_ignore_ascii_case(name)).map(|h| decode_punycode(&h.get_value()))
}

fn addr_to_string(a: &MailAddr) -> String {
    match a {
        MailAddr::Single(s) => {
            let addr = decode_punycode(&s.addr);
            match &s.display_name {
                Some(n) if !n.is_empty() => format!("{} <{}>", decode_punycode(n), addr),
                _ => addr,
            }
        }
        MailAddr::Group(g) => {
            let inner: Vec<String> = g.addrs.iter().map(|s| {
                let addr = decode_punycode(&s.addr);
                match &s.display_name {
                    Some(n) if !n.is_empty() => format!("{} <{}>", decode_punycode(n), addr),
                    _ => addr,
                }
            }).collect();
            format!("{}: {};", g.group_name, inner.join(", "))
        }
    }
}

fn addresses(parsed: &ParsedMail<'_>, key: &str) -> Vec<String> {
    let Some(h) = parsed.headers.iter().find(|h| h.get_key().eq_ignore_ascii_case(key)) else { return Vec::new() };
    match addrparse_header(h) {
        Ok(list) => list.iter().map(addr_to_string).collect(),
        Err(_) => Vec::new(),
    }
}

fn address_emails(parsed: &ParsedMail<'_>, key: &str) -> Vec<String> {
    let Some(h) = parsed.headers.iter().find(|h| h.get_key().eq_ignore_ascii_case(key)) else { return Vec::new() };
    let mut out = Vec::new();
    if let Ok(list) = addrparse_header(h) {
        for a in list.iter() {
            match a {
                MailAddr::Single(s) => out.push(decode_punycode(&s.addr)),
                MailAddr::Group(g) => for s in &g.addrs { out.push(decode_punycode(&s.addr)); },
            }
        }
    }
    out
}

fn content_type(parsed: &ParsedMail<'_>) -> String {
    parsed.ctype.mimetype.to_ascii_lowercase()
}

fn ctype_param(parsed: &ParsedMail<'_>, key: &str) -> Option<String> {
    parsed.ctype.params.get(key).cloned().filter(|s| !s.is_empty())
}

fn disposition(parsed: &ParsedMail<'_>) -> String {
    let raw = parsed.headers.get_first_value("Content-Disposition").unwrap_or_default();
    let lower = raw.trim().to_ascii_lowercase();
    if lower.starts_with("attachment") { "attachment".into() }
    else if lower.starts_with("inline") { "inline".into() }
    else if lower.is_empty() { "inline".into() }
    else { lower.split(';').next().unwrap_or("inline").trim().to_string() }
}

fn file_name(parsed: &ParsedMail<'_>) -> Option<String> {
    let from_disp = parsed.get_content_disposition().params.get("filename").cloned().filter(|s| !s.is_empty());
    let name = from_disp.or_else(|| ctype_param(parsed, "name"));
    name.map(|s| decode_punycode(&s))
}

fn content_id(parsed: &ParsedMail<'_>) -> Option<String> {
    parsed
        .headers
        .get_first_value("Content-ID")
        .map(|v| v.trim().trim_start_matches('<').trim_end_matches('>').to_string())
        .filter(|s| !s.is_empty())
}

fn is_attachment(parsed: &ParsedMail<'_>, fname: &Option<String>) -> bool {
    let disp = disposition(parsed);
    (disp != "inline" && fname.as_ref().map(|s| !s.is_empty()).unwrap_or(false)) || disp == "attachment"
}

/// Returns first non-attachment text/plain body and first HTML body.
pub fn extract_text_and_html(parsed: &ParsedMail<'_>) -> (Option<String>, Option<String>) {
    fn walk(p: &ParsedMail<'_>, plain: &mut Option<String>, html: &mut Option<String>) {
        let ct = content_type(p);
        let fname = file_name(p);
        let attach = is_attachment(p, &fname);
        if ct == "text/plain" && !attach {
            if plain.is_none() {
                if let Ok(s) = p.get_body() { *plain = Some(s); }
            }
        } else if ct == "text/html" && !attach {
            if html.is_none() {
                if let Ok(s) = p.get_body() { *html = Some(s); }
            }
        } else if ct == "message/rfc822" {
            // Embedded message: parse payload as its own message.
            if let Ok(raw) = p.get_body_raw() {
                if let Ok(nested) = mailparse::parse_mail(&raw) {
                    walk(&nested, plain, html);
                }
            }
        }
        for sub in &p.subparts { walk(sub, plain, html); }
        // Some parsers don't expose subparts for message/rfc822; handled above.
    }
    let mut plain = None;
    let mut html = None;
    walk(parsed, &mut plain, &mut html);
    (plain, html)
}

pub fn strip_html(html: &str) -> String {
    static SCRIPT_STYLE: OnceLock<Regex> = OnceLock::new();
    static TAG: OnceLock<Regex> = OnceLock::new();
    let ss = SCRIPT_STYLE.get_or_init(|| Regex::new(r"(?is)<(script|style|noscript)[^>]*>.*?</(script|style|noscript)>").unwrap());
    let tag = TAG.get_or_init(|| Regex::new(r"(?s)<[^>]*>").unwrap());
    let no_ss = ss.replace_all(html, " ");
    let no_tags = tag.replace_all(&no_ss, " ");
    html_escape::decode_html_entities(&no_tags).into_owned()
}

/// HtmlAgilityPack `DocumentNode.InnerText`-style extraction used by upstream
/// `MimeProcessingService.ExtractBodyText`: tag markup is removed without
/// inserting whitespace and entities are decoded. This intentionally
/// concatenates adjacent block text (e.g. `</h1><p>` becomes `updateHi`).
fn html_inner_text(html: &str) -> String {
    static COMMENT: OnceLock<Regex> = OnceLock::new();
    static TAG: OnceLock<Regex> = OnceLock::new();
    let comment = COMMENT.get_or_init(|| Regex::new(r"(?s)<!--.*?-->").unwrap());
    let tag = TAG.get_or_init(|| Regex::new(r"(?s)<[^>]*>").unwrap());
    let no_comments = comment.replace_all(html, "");
    let no_tags = tag.replace_all(&no_comments, "");
    html_escape::decode_html_entities(&no_tags).into_owned()
}

fn to_crlf(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n").replace('\n', "\r\n")
}

/// Matches MailKit + `MimeProcessingService.ExtractBodyText`: the plain text
/// body (or HTML inner text) with CRLF line endings, a leading newline, and a
/// trailing CRLF for each appended part.
pub fn extract_body_text(parsed: &ParsedMail<'_>) -> String {
    let (plain, html) = extract_text_and_html(parsed);
    let plain = plain.filter(|s| !s.is_empty());
    let html = html.filter(|s| !s.is_empty());
    if plain.is_none() && html.is_none() {
        return String::new();
    }
    let mut out = String::from("\n");
    if let Some(p) = plain {
        out.push_str(&to_crlf(&p));
        out.push_str("\r\n");
    }
    if let Some(h) = html {
        out.push_str(&to_crlf(&html_inner_text(&h)));
        out.push_str("\r\n");
    }
    out
}

fn extract_metadata(parsed: &ParsedMail<'_>) -> MimeMetadata {
    let mut meta = MimeMetadata::default();
    meta.cc = addresses(parsed, "Cc");
    let mut seen = std::collections::HashSet::new();
    fn walk(p: &ParsedMail<'_>, meta: &mut MimeMetadata, seen: &mut std::collections::HashSet<String>) {
        meta.part_count += 1;
        if let Some(cid) = content_id(p) {
            if !seen.insert(cid) {
                meta.has_duplicated_content_ids = Some(true);
            }
        }
        let fname = file_name(p);
        if is_attachment(p, &fname) {
            if let Some(f) = fname { if !f.is_empty() { meta.attachment_filenames.push(f); } }
        }
        let ct = content_type(p);
        if ct == "text/plain" && !is_attachment(p, &file_name(p)) { meta.has_text_body = true; }
        if ct == "text/html" && !is_attachment(p, &file_name(p)) { meta.has_html_body = true; }
        for sub in &p.subparts { walk(sub, meta, seen); }
    }
    walk(parsed, &mut meta, &mut seen);
    meta.content_type = content_type(parsed);
    meta
}

/// Parses a raw RFC822 message for insertion. Mirrors MessageConverter: a missing header/body
/// separator is a MIME parse error with the full raw text used as bodyText.
pub struct ConvertedMessage {
    pub from: Option<String>,
    pub to: String,
    pub delivered_to: String,
    pub subject: Option<String>,
    pub data: Vec<u8>,
    pub mime_parse_error: Option<String>,
    pub session_encoding: Option<String>,
    pub has_bare_line_feed: bool,
    pub secure_connection: bool,
    pub eight_bit_transport: Option<bool>,
    pub mime_metadata: Option<String>,
    pub body_text: Option<String>,
    pub attachment_count: i32,
}

pub fn convert_message(raw: &[u8], envelope_from: Option<&str>, recipients: &[String], delivered_to: &[String], secure: bool, eight_bit: bool, bare_lf: bool, received_date: DateTime<Utc>) -> Result<NewMessage> {
    let converted = convert_message_inner(raw, envelope_from, recipients, delivered_to, secure, eight_bit, bare_lf);
    let mut msg = NewMessage {
        id: Uuid::new_v4(),
        from: converted.from,
        to: converted.to,
        delivered_to: converted.delivered_to,
        received_date,
        subject: converted.subject,
        data: converted.data,
        mime_parse_error: converted.mime_parse_error,
        session_encoding: converted.session_encoding,
        attachment_count: converted.attachment_count,
        is_unread: true,
        secure_connection: converted.secure_connection,
        eight_bit_transport: converted.eight_bit_transport,
        has_bare_line_feed: converted.has_bare_line_feed,
        mime_metadata: converted.mime_metadata,
        body_text: converted.body_text,
        analysis_status: Some("pending".into()),
        ..Default::default()
    };
    msg.analysis_status = Some("pending".into());
    Ok(msg)
}

pub fn convert_message_inner(raw: &[u8], envelope_from: Option<&str>, recipients: &[String], delivered_to: &[String], secure: bool, eight_bit: bool, bare_lf: bool) -> ConvertedMessage {
    let mut subject = String::new();
    let mut mime_parse_error: Option<String> = None;
    let mut meta = MimeMetadata::default();
    let mut body_text;
    let (found_headers, found_separator) = inspect_header_block(raw);
    if !found_headers || !found_separator {
        mime_parse_error = Some("Malformed MIME message. No headers found".into());
        body_text = String::from_utf8_lossy(raw).into_owned();
    } else {
        match mailparse::parse_mail(raw) {
            Ok(parsed) => {
                subject = header_value(&parsed.headers, "Subject").unwrap_or_default();
                meta = extract_metadata(&parsed);
                body_text = extract_body_text(&parsed);
            }
            Err(e) => {
                mime_parse_error = Some(e.to_string());
                body_text = String::from_utf8_lossy(raw).into_owned();
            }
        }
    }
    let to_joined = recipients.join(", ");
    let delivered_joined = delivered_to.join(", ");
    let attachments = match mime_parse_error.clone() {
        Some(_) => 0,
        None => match mailparse::parse_mail(raw) {
            Ok(parsed) => {
                let id = Uuid::nil();
                let dummy = ParsedEntity::build(&parsed, id, &mut 0);
                count_attachments(&dummy)
            }
            Err(_) => 0,
        },
    };
    let encoding = if eight_bit { "utf-8" } else { "iso-8859-1" };
    ConvertedMessage {
        from: envelope_from.map(decode_punycode),
        to: decode_punycode(&to_joined),
        delivered_to: decode_punycode(&delivered_joined),
        subject: decimal_punycode_opt(Some(&subject)),
        data: raw.to_vec(),
        mime_parse_error,
        session_encoding: Some(encoding.into()),
        has_bare_line_feed: bare_lf,
        secure_connection: secure,
        eight_bit_transport: None,
        mime_metadata: Some(serde_json::to_string(&meta).unwrap_or_else(|_| "{}".into())),
        body_text: Some(body_text),
        attachment_count: attachments,
    }
}

fn decimal_punycode_opt(s: Option<&str>) -> Option<String> {
    s.map(decode_punycode)
}

fn inspect_header_block(raw: &[u8]) -> (bool, bool) {
    // Equivalent to .NET's StreamReader.ReadLine loop: non-empty line => headers; empty line => separator.
    let text = String::from_utf8_lossy(raw);
    let mut found_headers = false;
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.is_empty() {
            return (found_headers, true);
        }
        found_headers = true;
    }
    (found_headers, false)
}

fn count_attachments(p: &MessageEntitySummary) -> i32 {
    p.attachments.len() as i32 + p.child_parts.iter().map(count_attachments).sum::<i32>()
}

struct ParsedEntity;

impl ParsedEntity {
    // Helper to reuse the entity builder without an existing message row.
    fn build(p: &ParsedMail<'_>, message_id: Uuid, index: &mut usize) -> MessageEntitySummary {
        build_entity(p, message_id, index)
    }
}

fn build_entity(p: &ParsedMail<'_>, message_id: Uuid, index: &mut usize) -> MessageEntitySummary {
    let id = index.to_string();
    *index += 1;
    let fname = file_name(p);
    let ctype = content_type(p);
    let cid = content_id(p);
    let name = format!("{} - {}", fname.clone().or_else(|| cid.clone()).unwrap_or_else(|| id.clone()), ctype);
    let mut headers = Vec::new();
    for h in &p.headers {
        headers.push(Header { name: h.get_key(), value: decode_punycode(&h.get_value()) });
    }
    let is_att = is_attachment(p, &fname);
    let mut child_parts = Vec::new();
    let mut attachments = Vec::new();
    let mut warnings = Vec::new();
    // pre-order: build children after the parent id assignment
    for sub in &p.subparts {
        let child = build_entity(sub, message_id, index);
        let sub_fname = file_name(sub);
        let sub_cid = content_id(sub);
        if child.is_attachment {
            if disposition(sub) != "attachment" {
                warnings.push(MessageWarning { details: format!("Attachment '{}' should have \"Content-Disposition: attachment\" header.", sub_fname.as_deref().unwrap_or("")) });
            }
            if sub_fname.as_deref().unwrap_or("").is_empty() {
                warnings.push(MessageWarning { details: format!("Attachment with content ID '{}' should have filename specified in either 'Content-Type' or 'Content-Disposition' header.", sub_cid.as_deref().unwrap_or("")) });
            }
            attachments.push(AttachmentSummary {
                file_name: sub_fname,
                content_id: sub_cid,
                id: child.id.clone(),
                url: format!("api/messages/{}/part/{}/content?download=true", message_id, child.id),
            });
        }
        child_parts.push(child);
    }
    MessageEntitySummary {
        id,
        headers,
        child_parts,
        name,
        message_id,
        content_id: cid,
        attachments,
        warnings,
        size: p.raw_bytes.len() as i64,
        is_attachment: is_att,
    }
}

/// MailKit `InternetAddressList.ToString()` formatting: non-empty display names
/// are always quoted (`"Name" <addr>`), matching the detail DTO.
fn mailkit_address_list(parsed: &ParsedMail<'_>, header: &str) -> Option<String> {
    let h = parsed.headers.iter().find(|h| h.get_key().eq_ignore_ascii_case(header))?;
    let list = mailparse::addrparse_header(h).ok()?;
    let mut out: Vec<String> = Vec::new();
    let fmt_one = |info: &mailparse::SingleInfo| -> String {
        let name = info.display_name.as_deref().unwrap_or("").trim();
        let addr = decode_punycode(info.addr.trim());
        if name.is_empty() {
            addr
        } else {
            let escaped = name.replace('\\', "\\\\").replace('"', "\\\"");
            format!("\"{escaped}\" <{addr}>")
        }
    };
    for a in list.iter() {
        match a {
            mailparse::MailAddr::Single(info) => out.push(fmt_one(info)),
            mailparse::MailAddr::Group(g) => {
                let members: Vec<String> = g.addrs.iter().map(fmt_one).collect();
                if members.is_empty() { out.push(decode_punycode(&g.group_name)); }
                else if g.group_name.trim().is_empty() { out.extend(members); }
                else { out.push(format!("{}: {};", g.group_name, members.join(", "))); }
            }
        }
    }
    if out.is_empty() { None } else { Some(out.join(", ")) }
}

/// MailKit serializes the root `MimeMessage.Body` entity with only its Content-*
/// headers: the message-level headers (From/To/Subject/MIME-Version/...) are
/// omitted. This returns the equivalent serialized size for the raw bytes.
fn root_entity_size(data: &[u8]) -> usize {
    let sep = match data.windows(4).position(|w| w == b"\r\n\r\n") {
        Some(pos) => (pos, 4usize),
        None => match data.windows(2).position(|w| w == b"\n\n") {
            Some(pos) => (pos, 2usize),
            None => return data.len(),
        },
    };
    let header_end = sep.0 + sep.1;
    let mut removed = 0usize;
    let mut extra_folding = 0usize;
    let mut removing = false;
    let mut pos = 0usize;
    while pos < sep.0 {
        // Find end of this header line (CRLF or LF).
        let mut end = pos;
        while end < sep.0 && data[end] != b'\r' && data[end] != b'\n' { end += 1; }
        let mut next = end;
        if next < header_end {
            if data[next] == b'\r' { next += 1; }
            if next < header_end && data[next] == b'\n' { next += 1; }
        }
        let line = &data[pos..end];
        if line.first().is_some_and(|c| *c == b' ' || *c == b'\t') {
            if removing { removed += next - pos; }
        } else {
            let name = match line.iter().position(|c| *c == b':') {
                Some(i) => std::str::from_utf8(&line[..i]).unwrap_or("").trim().to_ascii_lowercase(),
                None => String::new(),
            };
            removing = !name.starts_with("content-");
            if removing {
                removed += next - pos;
            } else if line.len() > 78 {
                // MailKit FormatOptions.Default folds header lines at 78 characters with CRLF+TAB,
                // replacing a fold space: +2 bytes per fold.
                extra_folding += 2 * ((line.len() - 1) / 77);
            }
        }
        pos = next;
    }
    data.len().saturating_sub(removed) + extra_folding
}

fn is_mime_content_header(name: &str) -> bool {
    matches!(name.to_ascii_lowercase().as_str(),
        "content-type" | "content-transfer-encoding" | "content-disposition" | "content-id" |
        "content-description" | "content-language" | "content-location" | "content-md5" | "content-base")
}

/// Expands MessageDb into the exact API detail DTO, including part tree and warnings.
pub fn build_message_dto(db: &MessageDb) -> Message {
    let mut to: Vec<String> = split_trimmed(db.to.as_deref().unwrap_or(""));
    let mut cc: Vec<String> = Vec::new();
    let mut bcc: Vec<String> = Vec::new();
    let delivered_to = if db.delivered_to.as_deref().unwrap_or("").is_empty() { Vec::new() } else { split_trimmed(db.delivered_to.as_deref().unwrap_or("")) };
    // ApiModel.Message detail only populates `from` from the MIME From header
    // (empty string when absent); only malformed MIME keeps the DB envelope value.
    let mut from = if db.mime_parse_error.is_some() { db.from.clone() } else { Some(String::new()) };
    let mut headers: Vec<Header> = Vec::new();
    let mut parts: Vec<MessageEntitySummary> = Vec::new();
    let mut warnings: Vec<MessageWarning> = Vec::new();
    let mut has_html = false;
    let mut has_plain = false;
    let mut mime_parse_error = db.mime_parse_error.clone();

    if db.has_bare_line_feed {
        warnings.push(MessageWarning { details: "Message contains bare line feeds (LF without CR). RFC 5321 requires CRLF line endings.".into() });
    }

    if mime_parse_error.is_some() {
        has_plain = true;
    } else {
        match mailparse::parse_mail(&db.data) {
            Ok(parsed) => {
                let mime_from = addresses(&parsed, "From");
                if !mime_from.is_empty() {
                    from = Some(mailkit_address_list(&parsed, "From").unwrap_or_else(|| mime_from.join(", ")));
                }
                let db_to = split_trimmed(db.to.as_deref().unwrap_or(""));
                to = mailkit_address_list(&parsed, "To").map(|s| s.split(", ").map(|x| x.to_string()).collect()).unwrap_or_else(|| addresses(&parsed, "To"));
                cc = mailkit_address_list(&parsed, "Cc").map(|s| s.split(", ").map(|x| x.to_string()).collect()).unwrap_or_else(|| addresses(&parsed, "Cc"));
                // Remaining raw recipients not listed in To/Cc become Bcc.
                let mut remaining = db_to;
                for email in address_emails(&parsed, "To").into_iter().chain(address_emails(&parsed, "Cc")) {
                    let e = email.trim_end_matches('.').to_string();
                    remaining.retain(|r| r != &e && r != &format!("{e}."));
                }
                bcc = remaining;
                for h in &parsed.headers {
                    if is_mime_content_header(&h.get_key()) { continue; }
                    headers.push(Header { name: h.get_key(), value: decode_punycode(&h.get_value()) });
                }
                let mut idx = 0;
                let mut root = build_entity(&parsed, db.id, &mut idx);
                // MailKit's MimeMessage.Body is the root entity: its headers are only the
                // Content-* headers and its size is the serialized body, not the message.
                root.headers.retain(|h| h.name.to_ascii_lowercase().starts_with("content-"));
                root.size = root_entity_size(&parsed.raw_bytes) as i64;
                parts.push(root);
                let (plain, html) = extract_text_and_html(&parsed);
                has_html = html.is_some();
                has_plain = plain.is_some();
                // duplicate non-empty content IDs across flattened parts
                let mut cids: Vec<String> = Vec::new();
                fn collect_cids(p: &MessageEntitySummary, out: &mut Vec<String>) {
                    if let Some(c) = &p.content_id { if !c.is_empty() { out.push(c.clone()); } }
                    for ch in &p.child_parts { collect_cids(ch, out); }
                }
                for p in &parts { collect_cids(p, &mut cids); }
                let mut counts = std::collections::BTreeMap::<String, usize>::new();
                for c in &cids { *counts.entry(c.clone()).or_default() += 1; }
                let dups: Vec<String> = counts.into_iter().filter(|(_, n)| *n > 1).map(|(c, _)| format!("'{c}'")).collect();
                if !dups.is_empty() {
                    warnings.push(MessageWarning { details: format!("Non unique MIME Content-Id headers found: {}", dups.join(", ")) });
                }
            }
            Err(e) => {
                mime_parse_error = Some(e.to_string());
                has_plain = true;
                headers.clear();
                parts.clear();
            }
        }
    }
    let _ = &mut to;

    let (analysis_status, summary, warning_count) = analysis_fields(
        db.analysis_status.as_deref(),
        db.analysis_summary_json.as_deref(),
        db.analysis_warning_count,
        if warnings.is_empty() && !db.has_bare_line_feed { 0 } else { 1 },
    );

    Message {
        id: db.id,
        from,
        to,
        cc,
        bcc,
        delivered_to,
        received_date: db.received_date,
        subject: db.subject.clone(),
        secure_connection: db.secure_connection,
        session_encoding: db.session_encoding.clone(),
        eight_bit_transport: db.eight_bit_transport,
        parts,
        headers,
        mime_parse_error,
        relay_error: Some(db.relay_error.clone().unwrap_or_default()),
        warnings,
        has_html_body: has_html,
        has_plain_text_body: has_plain,
        warning_count,
        analysis_status,
        analysis: summary,
        spam_score: db.spam_score,
        spam_threshold: db.spam_threshold,
        is_spam: db.spam_is_spam,
        spam_action: db.spam_action.clone(),
        spam_rules: parse_spam_rules(db.spam_rules.as_deref()),
        spam_symbols: parse_spam_symbols(db.spam_symbols.as_deref(), &parse_spam_rules(db.spam_rules.as_deref())),
        spam_thresholds: parse_spam_thresholds(db.spam_thresholds.as_deref()),
    }
}

pub fn split_trimmed(s: &str) -> Vec<String> {
    s.split(',').map(|x| x.trim()).filter(|x| !x.is_empty()).map(|x| x.to_string()).collect()
}

pub fn parse_spam_rules(s: Option<&str>) -> Vec<String> {
    let Some(s) = s.filter(|x| !x.trim().is_empty()) else { return Vec::new() };
    match serde_json::from_str::<Vec<String>>(s) {
        Ok(v) => v,
        Err(_) => s.split(',').map(|x| x.trim()).filter(|x| !x.is_empty()).map(String::from).collect(),
    }
}

pub fn parse_spam_symbols(s: Option<&str>, rules: &[String]) -> Vec<SpamSymbol> {
    if let Some(json) = s.filter(|x| !x.trim().is_empty()) {
        if let Ok(v) = serde_json::from_str::<Vec<SpamSymbol>>(json) {
            return v;
        }
        // case-insensitive fallback: canonical structs already camelCase
    }
    rules.iter().map(|n| SpamSymbol { name: n.clone(), score: 0.0, description: String::new() }).collect()
}

pub fn parse_spam_thresholds(s: Option<&str>) -> std::collections::BTreeMap<String, f64> {
    let Some(s) = s.filter(|x| !x.trim().is_empty()) else { return Default::default() };
    serde_json::from_str(s).unwrap_or_default()
}

pub fn analysis_fields(db_status: Option<&str>, db_summary: Option<&str>, db_warning_count: i32, fallback_count: i32) -> (String, AnalysisSummary, i32) {
    let status = match db_status {
        Some(s) if !s.trim().is_empty() => s.to_string(),
        _ => "notAnalyzed".into(),
    };
    // .NET MessageAnalysisJson.ParseSummary: invalid JSON -> fallback
    if let Some(raw) = db_summary.filter(|s| !s.trim().is_empty()) {
        if let Ok(summary) = serde_json::from_str::<AnalysisSummary>(raw) {
            let wc = summary.warning_count;
            return (status, summary, wc);
        }
    }
    (status.clone(), AnalysisSummary { status, warning_count: fallback_count, categories: Default::default() }, fallback_count)
}

/// Summary for message list (projection) - hasWarnings also considers duplicate content IDs.
pub fn build_summary_dto(db: &MessageDb) -> MessageSummary {
    let has_dup = db.mime_metadata.as_deref().and_then(|s| serde_json::from_str::<MimeMetadata>(s).ok()).and_then(|m| m.has_duplicated_content_ids).unwrap_or(false);
    let has_warnings = db.has_bare_line_feed || has_dup;
    let (analysis_status, summary, warning_count) = analysis_fields(db.analysis_status.as_deref(), db.analysis_summary_json.as_deref(), db.analysis_warning_count, if has_warnings { 1 } else { 0 });
    let rules = parse_spam_rules(db.spam_rules.as_deref());
    MessageSummary {
        id: db.id,
        from: db.from.clone(),
        to: db.to.as_deref().map(split_trimmed).unwrap_or_default(),
        received_date: db.received_date,
        subject: db.subject.clone(),
        attachment_count: db.attachment_count,
        is_unread: db.is_unread,
        is_relayed: db.is_relayed,
        delivered_to: db.delivered_to.clone().unwrap_or_default(),
        has_warnings,
        warning_count,
        analysis_status,
        analysis: summary,
        spam_score: db.spam_score,
        spam_threshold: db.spam_threshold,
        is_spam: db.spam_is_spam,
        spam_action: db.spam_action.clone(),
        spam_rules: rules.clone(),
        spam_symbols: parse_spam_symbols(db.spam_symbols.as_deref(), &rules),
        spam_thresholds: parse_spam_thresholds(db.spam_thresholds.as_deref()),
    }
}

// ---------- Content extraction helpers ----------

pub fn get_html_body(data: &[u8]) -> Option<String> {
    let parsed = mailparse::parse_mail(data).ok()?;
    extract_text_and_html(&parsed).1
}

pub fn get_plain_text_body(data: &[u8]) -> Option<String> {
    let parsed = mailparse::parse_mail(data).ok()?;
    extract_text_and_html(&parsed).0
}

pub fn get_source_body(data: &[u8]) -> String {
    match mailparse::parse_mail(data) {
        Ok(parsed) => {
            let (plain, html) = extract_text_and_html(&parsed);
            html.or(plain).unwrap_or_default()
        }
        Err(_) => String::new(),
    }
}

pub fn rewrite_cid_urls(html: &str, message_id: Uuid, data: &[u8]) -> String {
    let Ok(parsed) = mailparse::parse_mail(data) else { return html.to_string() };
    let mut idx = 0usize;
    let root = build_entity(&parsed, message_id, &mut idx);
    fn find_cid(p: &MessageEntitySummary, cid: &str) -> Option<String> {
        if p.content_id.as_deref() == Some(cid) { return Some(p.id.clone()); }
        for c in &p.child_parts {
            if let Some(id) = find_cid(c, cid) { return Some(id); }
        }
        None
    }
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r#"(?i)(src\s*=\s*["'])cid:([^"']+)(["'])"#).unwrap());
    re.replace_all(html, |caps: &regex::Captures| {
        let cid = &caps[2];
        let part_id = find_cid(&root, cid).unwrap_or_else(|| "notfound".into());
        format!("{}api/Messages/{}/part/{}/content{}", &caps[1], message_id, part_id, &caps[3])
    }).into_owned()
}

pub struct PartData {
    pub mime_type: String,
    pub bytes: Vec<u8>,
    pub decoded_text: String,
    pub raw_text: String,
    pub file_name: Option<String>,
    pub content_id: Option<String>,
    pub charset: Option<String>,
}

pub fn find_part<'a>(parsed: &'a ParsedMail<'a>, target_id: &str) -> Option<&'a ParsedMail<'a>> {
    fn walk<'a>(p: &'a ParsedMail<'a>, index: &mut usize, target: &str) -> Option<&'a ParsedMail<'a>> {
        let id = index.to_string();
        *index += 1;
        if id == target { return Some(p); }
        for sub in &p.subparts {
            if let Some(found) = walk(sub, index, target) { return Some(found); }
        }
        None
    }
    let mut index = 0;
    walk(parsed, &mut index, target_id)
}

pub fn get_part(data: &[u8], part_id: &str, session_encoding: Option<&str>) -> Result<PartData> {
    let parsed = mailparse::parse_mail(data).map_err(|e| anyhow!("Unable to parse MIME message: {e}"))?;
    let part = find_part(&parsed, part_id).ok_or_else(|| anyhow!("Part with id '{part_id}' is not found"))?;
    let charset = part.ctype.params.get("charset").cloned();
    let mime_type = part.ctype.mimetype.to_ascii_lowercase();
    let decoded = part.get_body_raw().unwrap_or_default();
    let decoded_text = charset_decode(&decoded, charset.as_deref().or(session_encoding));
    let raw_text = charset_decode(part.raw_bytes, charset.as_deref().or(session_encoding));
    Ok(PartData {
        mime_type,
        bytes: decoded,
        decoded_text,
        raw_text,
        file_name: file_name(part),
        content_id: content_id(part),
        charset,
    })
}

pub fn mime_extension(mime: &str) -> &'static str {
    match mime.to_ascii_lowercase().as_str() {
        "image/png" => ".png",
        "image/jpeg" => ".jpg",
        "image/gif" => ".gif",
        "image/webp" => ".webp",
        "image/svg+xml" => ".svg",
        "text/plain" => ".txt",
        "text/html" => ".html",
        "application/pdf" => ".pdf",
        "application/json" => ".json",
        "application/zip" => ".zip",
        "message/rfc822" => ".eml",
        _ => "",
    }
}

pub fn is_inline_safe_mime(mime: &str) -> bool {
    matches!(mime.to_ascii_lowercase().as_str(), "image/png" | "image/jpeg" | "image/gif" | "image/webp")
}

pub fn root_charset(data: &[u8]) -> Option<String> {
    let parsed = mailparse::parse_mail(data).ok()?;
    parsed.ctype.params.get("charset").cloned()
}

pub fn html_validate_config_default() -> String {
    r#"{ "$schema": "https://html-validate.org/schemas/config.json", "extends": [ "html-validate:recommended" ]}"#.into()
}
