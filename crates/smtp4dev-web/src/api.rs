//! Axum REST API handlers matching smtp4dev's routes, DTOs, statuses and ETag behaviour.
use crate::server::{build_server_dto, apply_server_update};
use anyhow::{anyhow, Context, Result};
use axum::body::{Body, Bytes};
use axum::extract::{Extension, Path, Query, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use base64::Engine as _;
use md5::{Digest, Md5};
use serde_json::{json, Map, Value};
use smtp4dev_core::analysis::{self, analysis_delay};
use smtp4dev_core::config;
use smtp4dev_core::db::{MessageQuery, NewMessage};
use smtp4dev_core::mime;
use smtp4dev_core::model::*;
use smtp4dev_core::relay::{self, OutgoingAttachment, OutgoingMessage};
use smtp4dev_core::runtime::AppState;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use uuid::Uuid;

#[derive(Clone, Debug)]
pub struct AuthUser(pub Option<String>);

// ---------------------------------------------------------------------------
// Response helpers
// ---------------------------------------------------------------------------

pub fn json_resp<T: serde::Serialize>(value: &T) -> Response {
    let body = serde_json::to_vec(value).unwrap_or_else(|_| b"null".to_vec());
    let mut resp = Response::new(Body::from(body));
    resp.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json; charset=utf-8"));
    resp
}

pub fn json_value_resp(value: Value) -> Response { json_resp(&value) }

pub fn plain_resp(status: StatusCode, text: impl Into<String>) -> Response {
    let mut resp = Response::new(Body::from(text.into()));
    *resp.status_mut() = status;
    resp.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain; charset=utf-8"));
    resp
}

pub fn empty(status: StatusCode) -> Response {
    let mut resp = Response::new(Body::empty());
    *resp.status_mut() = status;
    resp
}

pub fn text_ok(text: impl Into<String>) -> Response { plain_resp(StatusCode::OK, text) }

pub fn not_found_msg(msg: impl Into<String>) -> Response {
    // ASP.NET's NotFound(string) in these controllers has no Content-Type header.
    let mut resp = Response::new(Body::from(msg.into()));
    *resp.status_mut() = StatusCode::NOT_FOUND;
    resp
}

fn plain_not_found_msg(msg: impl Into<String>) -> Response { plain_resp(StatusCode::NOT_FOUND, msg) }

fn uuid_validation_problem(value: &str) -> Response {
    let trace = format!("00-{}-{}-00", Uuid::new_v4().simple(), &Uuid::new_v4().simple().to_string()[..16]);
    let body = json!({
        "type": "https://tools.ietf.org/html/rfc9110#section-15.5.1",
        "title": "One or more validation errors occurred.",
        "status": 400,
        "errors": { "id": [format!("The value '{value}' is not valid.")] },
        "traceId": trace,
    });
    let mut resp = Response::new(Body::from(serde_json::to_vec(&body).unwrap_or_default()));
    resp.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/problem+json; charset=utf-8"));
    *resp.status_mut() = StatusCode::BAD_REQUEST;
    resp
}

pub fn status_text(status: StatusCode, msg: impl Into<String>) -> Response { plain_resp(status, msg) }

fn etag_for(key: &str) -> String {
    let mut hasher = Md5::new();
    hasher.update(key.as_bytes());
    let digest = hasher.finalize();
    base64::engine::general_purpose::STANDARD.encode(digest)
}

fn maybe_not_modified(headers: &HeaderMap, etag: &str, resp: Response) -> Response {
    let mut resp = resp;
    if let Ok(v) = HeaderValue::from_str(etag) { resp.headers_mut().insert(header::ETAG, v); }
    if let Some(inm) = headers.get(header::IF_NONE_MATCH).and_then(|v| v.to_str().ok()) {
        if inm == etag {
            let mut out = empty(StatusCode::NOT_MODIFIED);
            if let Ok(v) = HeaderValue::from_str(etag) { out.headers_mut().insert(header::ETAG, v); }
            return out;
        }
    }
    resp
}

fn qget<'a>(q: &'a HashMap<String, String>, key: &str, default: &'a str) -> &'a str {
    q.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.as_str()).unwrap_or(default)
}
fn qopt<'a>(q: &'a HashMap<String, String>, key: &str) -> Option<&'a str> {
    q.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v.as_str())
}
fn qbool(q: &HashMap<String, String>, key: &str, default: bool) -> bool {
    match qopt(q, key) {
        Some(v) => matches!(v.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes"),
        None => default,
    }
}
fn qi32(q: &HashMap<String, String>, key: &str, default: i32) -> i32 {
    qopt(q, key).and_then(|v| v.trim().parse().ok()).unwrap_or(default)
}

fn parse_uuid(s: &str) -> std::result::Result<Uuid, Response> {
    Uuid::parse_str(s.trim()).map_err(|_| uuid_validation_problem(s))
}

// ---------------------------------------------------------------------------
// Messages
// ---------------------------------------------------------------------------

pub async fn messages_list(State(state): State<Arc<AppState>>, Query(q): Query<HashMap<String, String>>) -> Response {
    let sort_col = qget(&q, "sortColumn", "receivedDate").to_string();
    let known = ["receivedDate", "subject", "from", "to", "attachmentCount", "isUnread", "deliveredTo"];
    if !known.iter().any(|k| k.eq_ignore_ascii_case(&sort_col)) {
        return status_text(StatusCode::INTERNAL_SERVER_ERROR, format!("No property or field '{sort_col}' exists in type 'MessageSummaryProjection'"));
    }
    let query = MessageQuery {
        mailbox_name: qget(&q, "mailboxName", "Default").to_string(),
        folder_name: qget(&q, "folderName", "INBOX").to_string(),
        search_terms: qopt(&q, "searchTerms").map(String::from),
        sort_column: sort_col,
        sort_descending: qbool(&q, "sortIsDescending", true),
        page: qi32(&q, "page", 1),
        page_size: qi32(&q, "pageSize", 5),
    };
    match state.db.query_messages(&query) {
        Ok((rows, count)) => {
            let results: Vec<MessageSummary> = rows.iter().map(mime::build_summary_dto).collect();
            json_resp(&PagedResult::new(results, query.page.max(1), query.page_size.max(1), count))
        }
        Err(e) => status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

fn summary_cache_key(s: &MessageSummary, raw_summary: Option<&str>, parsed: bool, status: &str, warning_count: i32, has_warnings: bool) -> String {
    let b = |v: bool| if v { "True" } else { "False" };
    let num = |v: Option<f64>| v.map(|x| x.to_string()).unwrap_or_default();
    let analysis_key = if parsed { raw_summary.unwrap_or("").to_string() } else { format!("{status}:{warning_count}") };
    let rules = s.spam_rules.join(",");
    let symbols = s.spam_symbols.iter().map(|x| format!("{}:{}", x.name, x.score)).collect::<Vec<_>>().join(",");
    let thresholds = s.spam_thresholds.iter().map(|(k, v)| format!("{k}:{v}")).collect::<Vec<_>>().join(",");
    format!(
        "{}{}{}{}{}{}{}{}{}{}{}{}{}{}v9",
        s.id,
        b(s.is_unread),
        b(s.is_relayed),
        b(has_warnings),
        warning_count,
        num(s.spam_score),
        num(s.spam_threshold),
        s.is_spam.map(|x| if x { "True" } else { "False" }).unwrap_or(""),
        s.spam_action.clone().unwrap_or_default(),
        rules,
        symbols,
        thresholds,
        analysis_key,
        ""
    )
}

pub async fn messages_new(State(state): State<Arc<AppState>>, Query(q): Query<HashMap<String, String>>, headers: HeaderMap) -> Response {
    let last_seen = match qopt(&q, "lastSeenMessageId") {
        Some(s) if !s.trim().is_empty() => match parse_uuid(s) { Ok(id) => Some(id), Err(r) => return r },
        _ => None,
    };
    let mailbox = qget(&q, "mailboxName", "Default").to_string();
    let page_size = qi32(&q, "pageSize", 50);
    let taken = match state.db.new_messages(&mailbox, last_seen, page_size) {
        Ok(r) => r,
        Err(e) => return status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };
    let mut keys = Vec::new();
    let mut summaries = Vec::new();
    for dbm in &taken {
        let s = mime::build_summary_dto(dbm);
        let raw_summary = dbm.analysis_summary_json.as_deref();
        let parsed = analysis::parse_summary_json(raw_summary).is_some();
        let has_dup = dbm.mime_metadata.as_deref().and_then(|x| serde_json::from_str::<mime::MimeMetadata>(x).ok()).and_then(|m| m.has_duplicated_content_ids).unwrap_or(false);
        let has_warnings = dbm.has_bare_line_feed || has_dup;
        keys.push(summary_cache_key(&s, raw_summary, parsed, &s.analysis_status, s.warning_count, has_warnings));
        summaries.push(s);
    }
    let key = if keys.is_empty() { "empty".to_string() } else { keys.join(",") };
    maybe_not_modified(&headers, &etag_for(&key), json_resp(&summaries))
}

pub async fn message_detail(State(state): State<Arc<AppState>>, Path(id): Path<String>, headers: HeaderMap) -> Response {
    let id = match parse_uuid(&id) { Ok(v) => v, Err(r) => return r };
    let Some(dbm) = (match state.db.message_by_id(id) { Ok(v) => v, Err(e) => return status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()) }) else { return not_found_msg(format!("Message with id {id} was not found.")); };
    let dto = mime::build_message_dto(&dbm);
    let key = format!("{}{}{}v7", id, dto.analysis_status, dto.warning_count);
    maybe_not_modified(&headers, &etag_for(&key), json_resp(&dto))
}

pub async fn message_raw(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    let id = match parse_uuid(&id) { Ok(v) => v, Err(r) => return r };
    let Some(dbm) = (match state.db.message_by_id(id) { Ok(v) => v, Err(e) => return status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()) }) else { return not_found_msg(format!("Message with id {id} was not found.")); };
    let charset = mime::root_charset(&dbm.data);
    cache_no_store(text_ok(mime::raw_message_text(&dbm.data, charset.as_deref(), dbm.session_encoding.as_deref())))
}

pub async fn message_source(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    let id = match parse_uuid(&id) { Ok(v) => v, Err(r) => return r };
    let Some(dbm) = (match state.db.message_by_id(id) { Ok(v) => v, Err(e) => return status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()) }) else { return not_found_msg(format!("Message with id {id} was not found.")); };
    if dbm.mime_parse_error.is_some() { return cache_no_store(text_ok("")); }
    cache_no_store(text_ok(mime::get_source_body(&dbm.data)))
}

pub async fn message_plaintext(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    let id = match parse_uuid(&id) { Ok(v) => v, Err(r) => return r };
    let Some(dbm) = (match state.db.message_by_id(id) { Ok(v) => v, Err(e) => return status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()) }) else { return not_found_msg(format!("Message with id {id} was not found.")); };
    if dbm.mime_parse_error.is_some() {
        return text_ok(mime::body_text_from_raw(&dbm.data, dbm.session_encoding.as_deref()));
    }
    match mime::get_plain_text_body(&dbm.data) {
        Some(t) => cache_no_store(text_ok(t)),
        None => plain_not_found_msg("MIME message does not have a plain text body"),
    }
}

pub async fn message_html(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    let id = match parse_uuid(&id) { Ok(v) => v, Err(r) => return r };
    let Some(dbm) = (match state.db.message_by_id(id) { Ok(v) => v, Err(e) => return status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()) }) else { return not_found_msg(format!("Message with id {id} was not found.")); };
    if dbm.mime_parse_error.is_some() { return plain_not_found_msg("Message does not have a HTML body"); }
    match mime::get_html_body(&dbm.data) {
        Some(html) => cache_no_store(text_ok(mime::rewrite_cid_urls(&html, id, &dbm.data))),
        None => plain_not_found_msg("Message does not have a HTML body"),
    }
}

pub async fn message_download(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    let id = match parse_uuid(&id) { Ok(v) => v, Err(r) => return r };
    let Some(dbm) = (match state.db.message_by_id(id) { Ok(v) => v, Err(e) => return status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()) }) else { return not_found_msg(format!("Message with id {id} was not found.")); };
    let mut resp = Response::new(Body::from(dbm.data));
    resp.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("message/rfc822"));
    if let Ok(v) = HeaderValue::from_str(&content_disposition_attachment(&format!("{id}.eml"))) { resp.headers_mut().insert(header::CONTENT_DISPOSITION, v); }
    cache_no_store(resp)
}

fn cache_no_store(mut resp: Response) -> Response {
    resp.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store,no-cache"));
    resp.headers_mut().insert(header::PRAGMA, HeaderValue::from_static("no-cache"));
    resp
}

fn is_http_token_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'!' | b'#' | b'$' | b'%' | b'&' | b'\'' | b'*' | b'+' | b'-' | b'.' | b'^' | b'_' | b'`' | b'|' | b'~')
}

fn content_disposition_attachment(filename: &str) -> String {
    let mut encoded = String::new();
    for b in filename.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'.' | b'_' | b'~') {
            encoded.push(*b as char);
        } else {
            encoded.push_str(&format!("%{b:02X}"));
        }
    }
    let ascii_valid = filename.is_ascii() && !filename.bytes().any(|b| b < 0x20 || b == 0x7f);
    if !ascii_valid {
        return format!("attachment; filename*=UTF-8''{encoded}");
    }
    let value = if !filename.is_empty() && filename.bytes().all(is_http_token_char) {
        filename.to_string()
    } else {
        format!("\"{}\"", filename.replace('\\', "\\\\").replace('"', "\\\""))
    };
    format!("attachment; filename={value}; filename*=UTF-8''{encoded}")
}

pub async fn message_part_content(State(state): State<Arc<AppState>>, Path((id, part_id)): Path<(String, String)>, Query(q): Query<HashMap<String, String>>) -> Response {
    let id = match parse_uuid(&id) { Ok(v) => v, Err(r) => return r };
    let Some(dbm) = (match state.db.message_by_id(id) { Ok(v) => v, Err(e) => return status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()) }) else { return not_found_msg(format!("Message with id {id} was not found.")); };
    let part = match mime::get_part(&dbm.data, &part_id, dbm.session_encoding.as_deref()) {
        Ok(p) => p,
        Err(_) => return not_found_msg(format!("Part with id '{part_id}' in message {id} is not found")),
    };
    let download = qbool(&q, "download", false);
    let mime_type = if part.mime_type.is_empty() { "application/text".to_string() } else { part.mime_type.clone() };
    let mut resp = Response::new(Body::from(part.bytes));
    if let Ok(v) = HeaderValue::from_str(&mime_type) { resp.headers_mut().insert(header::CONTENT_TYPE, v); }
    let attachment = download || !mime::is_inline_safe_mime(&mime_type);
    if attachment {
        let extension = mime::mime_extension(&mime_type);
        let filename = if !part.is_leaf {
            format!("part{extension}")
        } else {
            part.file_name.clone().filter(|s| !s.trim().is_empty())
                .or_else(|| part.content_id.clone().filter(|s| !s.trim().is_empty()).map(|cid| format!("{cid}{extension}")))
                .unwrap_or_else(|| format!("part{extension}"))
        };
        if let Ok(v) = HeaderValue::from_str(&content_disposition_attachment(&filename)) { resp.headers_mut().insert(header::CONTENT_DISPOSITION, v); }
    }
    cache_no_store(resp)
}

pub async fn message_part_source(State(state): State<Arc<AppState>>, Path((id, part_id)): Path<(String, String)>) -> Response {
    let id = match parse_uuid(&id) { Ok(v) => v, Err(r) => return r };
    let Some(dbm) = (match state.db.message_by_id(id) { Ok(v) => v, Err(e) => return status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()) }) else { return not_found_msg(format!("Message with id {id} was not found.")); };
    match mime::get_part(&dbm.data, &part_id, dbm.session_encoding.as_deref()) {
        Ok(p) => cache_no_store(text_ok(p.decoded_text)),
        Err(_) => not_found_msg(format!("Part with id '{part_id}' in message {id} is not found")),
    }
}

pub async fn message_part_raw(State(state): State<Arc<AppState>>, Path((id, part_id)): Path<(String, String)>) -> Response {
    let id = match parse_uuid(&id) { Ok(v) => v, Err(r) => return r };
    let Some(dbm) = (match state.db.message_by_id(id) { Ok(v) => v, Err(e) => return status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()) }) else { return not_found_msg(format!("Message with id {id} was not found.")); };
    match mime::get_part(&dbm.data, &part_id, dbm.session_encoding.as_deref()) {
        Ok(p) => cache_no_store(text_ok(p.raw_text)),
        Err(_) => not_found_msg(format!("Part with id '{part_id}' in message {id} is not found")),
    }
}

pub async fn message_grammar(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    let id = match parse_uuid(&id) { Ok(v) => v, Err(r) => return r };
    let Some(dbm) = (match state.db.message_by_id(id) { Ok(v) => v, Err(e) => return status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()) }) else { return not_found_msg(format!("Message with id {id} was not found.")); };
    let Some(harper) = state.harper.as_ref().filter(|h| h.is_available) else {
        return cache_no_store(json_resp(&HarperScanResult { status: "unavailable".into(), error: Some("The bundled Harper WASI grammar runtime is not available.".into()), lints: Vec::new(), count: 0 }));
    };
    // Extract text: reuse message body text extraction (plain + HTML inner text).
    let text = grammar_text(&dbm);
    let result = match harper.check(&text, "american").await {
        Ok(r) => r,
        Err(e) => HarperScanResult { status: "failed".into(), error: Some(e.to_string()), lints: Vec::new(), count: 0 },
    };
    cache_no_store(json_resp(&result))
}

fn grammar_text(dbm: &smtp4dev_core::db::MessageDb) -> String {
    if let Ok(parsed) = mailparse::parse_mail(&dbm.data) {
        return mime::extract_body_text(&parsed);
    }
    dbm.body_text.clone().unwrap_or_default()
}

pub async fn message_html_compat(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    let id = match parse_uuid(&id) { Ok(v) => v, Err(r) => return r };
    let Some(dbm) = (match state.db.message_by_id(id) { Ok(v) => v, Err(e) => return status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()) }) else { return not_found_msg(format!("Message with id {id} was not found.")); };
    let opts = state.server_options().await;
    let html = if dbm.mime_parse_error.is_none() { mime::get_html_body(&dbm.data) } else { None };
    if html.as_deref().unwrap_or("").is_empty() || opts.disable_html_compatibility_check {
        return cache_no_store(json_resp(&Vec::<HtmlCompatibilityWarning>::new()));
    }
    match state.html_checks.check_compatibility(html.as_deref().unwrap_or("")).await {
        Ok(w) => cache_no_store(json_resp(&w)),
        Err(e) => cache_no_store(status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())),
    }
}

pub async fn message_html_validation(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    let id = match parse_uuid(&id) { Ok(v) => v, Err(r) => return r };
    let Some(dbm) = (match state.db.message_by_id(id) { Ok(v) => v, Err(e) => return status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()) }) else { return not_found_msg(format!("Message with id {id} was not found.")); };
    let opts = state.server_options().await;
    let html = if dbm.mime_parse_error.is_none() { mime::get_html_body(&dbm.data) } else { None };
    if html.as_deref().unwrap_or("").is_empty() || opts.disable_html_validation {
        return cache_no_store(json_value_resp(Value::Array(Vec::new())));
    }
    let config = opts.html_validate_config.clone().unwrap_or_else(|| "{}".into());
    match state.html_checks.validate_html(html.as_deref().unwrap_or(""), &config).await {
        Ok(v) => cache_no_store(json_value_resp(v)),
        Err(e) => cache_no_store(status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())),
    }
}

pub async fn message_analysis_get(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    let id = match parse_uuid(&id) { Ok(v) => v, Err(r) => return r };
    let Some(mut dbm) = (match state.db.message_by_id(id) { Ok(v) => v, Err(e) => return status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()) }) else { return not_found_msg(format!("Message with id {id} was not found.")); };
    let mut status = dbm.analysis_status.clone().unwrap_or_else(|| "notAnalyzed".into());
    if status.trim().is_empty() || status == "notAnalyzed" || status == "pending" {
        state.analysis_queue.enqueue(id, false);
        status = "pending".into();
        dbm.analysis_status = Some("pending".into());
    }
    cache_no_store(json_resp(&analysis::build_analysis_details(&dbm, Some(&status))))
}

pub async fn message_analysis_post(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    let id = match parse_uuid(&id) { Ok(v) => v, Err(r) => return r };
    let Some(mut dbm) = (match state.db.message_by_id(id) { Ok(v) => v, Err(e) => return status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()) }) else { return not_found_msg(format!("Message with id {id} was not found.")); };
    let previous = (dbm.analysis_status.clone(), dbm.analysis_summary_json.clone(), dbm.analysis_results_json.clone(), dbm.analysis_warning_count);
    let _ = state.db.set_analysis(id, "pending", 0, "", "");
    let queued = state.analysis_queue.enqueue(id, true);
    if !queued {
        let _ = state.db.set_analysis(id, previous.0.as_deref().unwrap_or("notAnalyzed"), previous.3, previous.1.as_deref().unwrap_or(""), previous.2.as_deref().unwrap_or(""));
        return cache_no_store(status_text(StatusCode::SERVICE_UNAVAILABLE, "The background analysis queue is unavailable."));
    }
    dbm.analysis_status = Some("pending".into());
    dbm.analysis_summary_json = None;
    dbm.analysis_results_json = None;
    dbm.analysis_warning_count = 0;
    let mut resp = cache_no_store(json_resp(&analysis::build_analysis_details(&dbm, Some("pending"))));
    *resp.status_mut() = StatusCode::ACCEPTED;
    resp
}

pub async fn message_relay(State(state): State<Arc<AppState>>, Path(id): Path<String>, body: Result<Json<MessageRelayOptions>, axum::extract::rejection::JsonRejection>) -> Response {
    let id = match parse_uuid(&id) { Ok(v) => v, Err(r) => return r };
    let Json(options) = match body {
        Ok(v) => v,
        Err(e) => return status_text(StatusCode::BAD_REQUEST, format!("Invalid JSON body: {}", e.body_text())),
    };
    let Some(dbm) = (match state.db.message_by_id(id) { Ok(v) => v, Err(e) => return status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()) }) else { return not_found_msg(format!("Message with id {id} was not found.")); };
    let relay_opts = state.relay_options().await;
    if !relay_opts.is_enabled() { return empty(StatusCode::OK); }
    let mut targets: Vec<String> = Vec::new();
    if !options.override_recipient_addresses.is_empty() {
        for a in &options.override_recipient_addresses {
            match relay::parse_outgoing_address(a) {
                Ok(addr) => targets.push(addr.address),
                Err(e) => return status_text(StatusCode::BAD_REQUEST, format!("Invalid override recipient address: {e}")),
            }
        }
    } else {
        let api_message = mime::build_message_dto(&dbm);
        let session_json = json!({"id": dbm.session_id, "clientAddress": null, "clientName": null, "errorType": null, "startDate": dbm.received_date, "error": null, "warnings": []});
        let sh = state.scripting_host().await;
        for r in dbm.to.as_deref().unwrap_or("").split(',') {
            let normalized = r.trim();
            if relay_opts.automatic_emails.iter().any(|a| a.eq_ignore_ascii_case(normalized)) {
                match relay::parse_outgoing_address(normalized) {
                    Ok(addr) => targets.push(addr.address),
                    Err(e) => return status_text(StatusCode::BAD_REQUEST, format!("Invalid automatic relay recipient: {e}")),
                }
            }
            let api_val = serde_json::to_value(&api_message).unwrap_or(Value::Null);
            for extra in sh.get_auto_relay_recipients(api_val, r, session_json.clone()) {
                match relay::parse_outgoing_address(&extra) {
                    Ok(addr) => targets.push(addr.address),
                    Err(e) => return status_text(StatusCode::BAD_REQUEST, format!("Invalid automatic relay recipient: {e}")),
                }
            }
        }
    }
    targets.retain(|t| !t.is_empty());
    let mut distinct_targets: Vec<String> = Vec::new();
    for t in targets {
        if !distinct_targets.contains(&t) { distinct_targets.push(t); }
    }
    targets = distinct_targets;
    if targets.is_empty() { return empty(StatusCode::OK); }
    let (relayed, errors) = relay::relay_captured_message(&relay_opts, &dbm.data, &relay_opts.sender_address, &targets).await;
    if !errors.is_empty() {
        let detail = errors.iter().map(|(a, e)| format!("{a}: {e}")).collect::<Vec<_>>().join(". ");
        let mut resp = json_value_resp(json!({"type": "https://tools.ietf.org/html/rfc7231#section-6.6.1", "title": "Failed to relay to recipients", "status": 500, "detail": format!("Failed to relay to recipients: {detail}")}));
        *resp.status_mut() = StatusCode::INTERNAL_SERVER_ERROR;
        resp.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/problem+json; charset=utf-8"));
        return resp;
    }
    let mut mailbox = None;
    for r in &relayed {
        let _ = state.db.add_relay(id, &r.email);
        if mailbox.is_none() { mailbox = dbm.mailbox_name.clone(); }
    }
    if let Some(m) = mailbox { state.notify("messageschanged", vec![json!(m)]); }
    empty(StatusCode::OK)
}

pub async fn message_mark_read(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    let id = match parse_uuid(&id) { Ok(v) => v, Err(r) => return r };
    match state.db.mark_read(id) {
        Ok(Some(mb)) => { state.notify("messageschanged", vec![json!(mb)]); empty(StatusCode::OK) }
        Ok(None) => empty(StatusCode::OK),
        Err(e) => status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

pub async fn messages_mark_all_read(State(state): State<Arc<AppState>>, Query(q): Query<HashMap<String, String>>) -> Response {
    let mailbox = qget(&q, "mailboxName", "Default").to_string();
    match state.db.mark_all_read(&mailbox) {
        Ok(()) => { state.notify("messageschanged", vec![json!(mailbox)]); empty(StatusCode::OK) }
        Err(e) => status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

pub async fn message_delete(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    let id = match parse_uuid(&id) { Ok(v) => v, Err(r) => return r };
    match state.db.delete_message(id) {
        Ok(Some(mb)) => { state.notify("messageschanged", vec![json!(mb)]); empty(StatusCode::OK) }
        Ok(None) => empty(StatusCode::OK),
        Err(e) => status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

pub async fn messages_delete_all(State(state): State<Arc<AppState>>, Query(q): Query<HashMap<String, String>>) -> Response {
    let mailbox = qget(&q, "mailboxName", "Default").to_string();
    match state.db.delete_all_messages(&mailbox) {
        Ok(()) => { state.notify("messageschanged", vec![json!(mailbox)]); empty(StatusCode::OK) }
        Err(e) => status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

pub async fn messages_folders(State(state): State<Arc<AppState>>, Query(q): Query<HashMap<String, String>>) -> Response {
    let mailbox = qget(&q, "mailboxName", "Default");
    let mut folders: Vec<String> = match state.db.mailboxes() {
        Ok(list) => list.into_iter().find(|m| m.name.eq_ignore_ascii_case(mailbox)).map(|m| m.folders.into_iter().filter_map(|f| f.name).collect()).unwrap_or_default(),
        Err(e) => return status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };
    folders.sort_by_key(|f| if f == "INBOX" { 0 } else if f == "Sent" { 1 } else { 2 });
    json_resp(&folders)
}

pub async fn messages_import(State(state): State<Arc<AppState>>, Query(q): Query<HashMap<String, String>>, headers: HeaderMap, body: Bytes) -> Response {
    let ct = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("");
    let media = ct.split(';').next().unwrap_or("").trim();
    if !media.eq_ignore_ascii_case("message/rfc822") {
        return empty(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }
    if body.is_empty() { return status_text(StatusCode::BAD_REQUEST, "EML content is empty"); }
    let mailbox_name = qget(&q, "mailboxName", "Default").to_string();
    match import_eml(&state, &body, &mailbox_name).await {
        Ok(id) => json_resp(&id),
        Err(e) => status_text(StatusCode::BAD_REQUEST, format!("Failed to import EML: {e}")),
    }
}

async fn import_eml(state: &Arc<AppState>, raw: &[u8], mailbox_name: &str) -> Result<Uuid> {
    let parsed = mailparse::parse_mail(raw).map_err(|e| anyhow!("{e}"))?;
    let mut recipients: Vec<String> = Vec::new();
    for key in ["To", "Cc", "Bcc"] {
        if let Some(h) = parsed.headers.iter().find(|h| h.get_key().eq_ignore_ascii_case(key)) {
            if let Ok(list) = mailparse::addrparse_header(h) {
                for a in list.iter() {
                    match a {
                        mailparse::MailAddr::Single(s) => recipients.push(s.addr.clone()),
                        mailparse::MailAddr::Group(g) => for s in &g.addrs { recipients.push(s.addr.clone()); },
                    }
                }
            }
        }
    }
    if recipients.is_empty() { recipients.push("imported@localhost".into()); }
    let from = parsed.headers.iter().find(|h| h.get_key().eq_ignore_ascii_case("From")).and_then(|h| mailparse::addrparse_header(h).ok()).map(|list| {
        for a in list.iter() {
            match a { mailparse::MailAddr::Single(s) => return s.addr.clone(), mailparse::MailAddr::Group(g) => if let Some(s) = g.addrs.first() { return s.addr.clone(); } }
        }
        "imported@localhost".to_string()
    }).unwrap_or_else(|| "imported@localhost".into());
    let mb = state.db.ensure_mailbox_and_folders(mailbox_name)?;
    let inbox = state.db.ensure_folder(mailbox_name, "INBOX")?;
    let mut msg = mime::convert_message(raw, Some(&from), &recipients, &recipients, false, true, false, chrono::Utc::now())?;
    msg.mailbox_id = mb.id;
    msg.mailbox_folder_id = Some(inbox.id);
    msg.is_unread = true;
    msg.analysis_status = Some("pending".into());
    let inserted = state.db.insert_message(msg, state.server_options().await.number_of_messages_to_keep)?;
    state.notify("messageschanged", vec![json!(mailbox_name)]);
    state.notify("folderschanged", vec![json!(mailbox_name)]);
    state.analysis_queue.enqueue(inserted.id, false);
    Ok(inserted.id)
}

struct SendInput {
    to: Vec<relay::OutgoingAddress>,
    cc: Vec<relay::OutgoingAddress>,
    bcc: Vec<relay::OutgoingAddress>,
    from: Option<relay::OutgoingAddress>,
    subject: String,
    deliver_to_all: bool,
    body_html: String,
    attachments: Vec<OutgoingAttachment>,
}

async fn parse_send_request(request: Request, is_reply: bool) -> std::result::Result<SendInput, (StatusCode, String)> {
    let (parts, body) = request.into_parts();
    let content_type = parts.headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    let media = content_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    if media != "text/html" && media != "multipart/form-data" {
        return Err((StatusCode::UNSUPPORTED_MEDIA_TYPE, String::new()));
    }
    let uri_query = parts.uri.query().unwrap_or("");
    let mut fields: HashMap<String, String> = HashMap::new();
    for pair in uri_query.split('&').filter(|s| !s.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let dec = |s: &str| -> String {
            let b = s.replace('+', " ");
            let mut out = Vec::new();
            let bytes = b.as_bytes();
            let mut i = 0;
            while i < bytes.len() {
                if bytes[i] == b'%' && i + 2 < bytes.len() {
                    if let Ok(v) = u8::from_str_radix(&b[i + 1..i + 3], 16) { out.push(v); i += 3; continue; }
                }
                out.push(bytes[i]); i += 1;
            }
            String::from_utf8_lossy(&out).into_owned()
        };
        fields.insert(dec(k).to_ascii_lowercase(), dec(v));
    }
    let bytes = axum::body::to_bytes(body, 64 * 1024 * 1024).await.map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    let mut body_html = String::new();
    let mut attachments = Vec::new();
    if media == "text/html" {
        body_html = String::from_utf8_lossy(&bytes).into_owned();
    } else {
        let boundary = content_type.split(';').skip(1).find_map(|p| p.trim().strip_prefix("boundary=").map(|s| s.trim_matches('"').to_string()))
            .ok_or_else(|| (StatusCode::BAD_REQUEST, "Missing multipart boundary".to_string()))?;
        let stream = futures_util::stream::once(async move { Ok::<_, std::io::Error>(bytes) });
        let mut mp = multer::Multipart::new(stream, boundary);
        loop {
            match mp.next_field().await {
                Ok(Some(field)) => {
                    let name = field.name().unwrap_or("").to_string();
                    let file_name = field.file_name().map(String::from);
                    let ctype = field.content_type().map(|m| m.to_string()).unwrap_or_else(|| "application/octet-stream".into());
                    let data = field.bytes().await.map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
                    if name.eq_ignore_ascii_case("bodyHtml") {
                        body_html = String::from_utf8_lossy(&data).into_owned();
                    } else if name.eq_ignore_ascii_case("attachments") || file_name.is_some() {
                        if data.len() > 10 * 1024 * 1024 { return Err((StatusCode::INTERNAL_SERVER_ERROR, "Attachment exceeds maximum allowed size of 10 MB".into())); }
                        let attachment_name = file_name.unwrap_or_else(|| name.clone());
                        relay::validate_single_line(&attachment_name, "attachment filename").map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
                        relay::validate_single_line(&ctype, "attachment content type").map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
                        attachments.push(OutgoingAttachment { file_name: attachment_name, content_type: ctype, data: data.to_vec() });
                    } else {
                        fields.insert(name.to_ascii_lowercase(), String::from_utf8_lossy(&data).into_owned());
                    }
                }
                Ok(None) => break,
                Err(e) => return Err((StatusCode::BAD_REQUEST, e.to_string())),
            }
        }
    }
    let _ = is_reply;
    let getf = |k: &str| fields.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| v.clone()).unwrap_or_default();
    let deliver_to_all = matches!(getf("deliverToAll").to_ascii_lowercase().as_str(), "true" | "on" | "1");
    let parse_list = |raw: &str, what: &str| -> std::result::Result<Vec<relay::OutgoingAddress>, (StatusCode, String)> {
        relay::parse_outgoing_addresses(raw).map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid {what}: {e}")))
    };
    let to = parse_list(&getf("to"), "to addresses")?;
    let cc = parse_list(&getf("cc"), "cc addresses")?;
    let bcc = parse_list(&getf("bcc"), "bcc addresses")?;
    let from_raw = getf("from");
    let from = if from_raw.trim().is_empty() {
        None
    } else {
        Some(relay::parse_outgoing_address(&from_raw).map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid from address: {e}")))?)
    };
    let subject = getf("subject");
    relay::validate_single_line(&subject, "subject").map_err(|e| (StatusCode::BAD_REQUEST, e.to_string()))?;
    Ok(SendInput {
        to,
        cc,
        bcc,
        from,
        subject,
        deliver_to_all,
        body_html,
        attachments,
    })
}

async fn relay_outgoing(state: &Arc<AppState>, input: SendInput, extra_headers: Vec<(String, String)>, to_envelope_all: bool) -> std::result::Result<(), (StatusCode, String)> {
    let relay_opts = state.relay_options().await;
    if !relay_opts.is_enabled() { return Err((StatusCode::INTERNAL_SERVER_ERROR, "Relay SMTP server must be configued to send messages.".into())); }
    let from = match input.from.clone().or_else(|| input.to.first().cloned()) {
        Some(addr) => addr,
        None => return Err((StatusCode::INTERNAL_SERVER_ERROR, "No recipients specified".into())),
    };
    let out = OutgoingMessage {
        from: from.formatted.clone(),
        to: input.to.iter().map(|a| a.formatted.clone()).collect(),
        cc: input.cc.iter().map(|a| a.formatted.clone()).collect(),
        subject: input.subject.clone(),
        body_html: input.body_html.clone(),
        attachments: input.attachments.clone(),
        headers: extra_headers,
    };
    let eml = relay::build_outgoing_eml(&out, &state.server_options().await.host_name);
    let mut envelope: Vec<relay::OutgoingAddress> = input.to.clone();
    if to_envelope_all || input.deliver_to_all {
        envelope.extend(input.cc.clone());
        envelope.extend(input.bcc.clone());
    }
    // .NET `envelopeRecipients.Distinct()` preserves first-seen order.
    let mut distinct: Vec<relay::OutgoingAddress> = Vec::new();
    for rcpt in envelope {
        if !distinct.iter().any(|r| r.address == rcpt.address) { distinct.push(rcpt); }
    }
    if distinct.is_empty() { return Err((StatusCode::INTERNAL_SERVER_ERROR, "No recipients specified".into())); }
    let envelope_addresses: Vec<String> = distinct.into_iter().map(|r| r.address).collect();
    if let Err(e) = relay::relay_send_raw_multi(&relay_opts, &from.address, &envelope_addresses, &eml).await {
        return Err((StatusCode::INTERNAL_SERVER_ERROR, e.to_string()));
    }
    Ok(())
}

fn send_request_error(status: StatusCode, msg: String) -> Response {
    if status == StatusCode::UNSUPPORTED_MEDIA_TYPE { empty(status) } else { status_text(status, msg) }
}

pub async fn message_send(State(state): State<Arc<AppState>>, request: Request) -> Response {
    let input = match parse_send_request(request, false).await { Ok(v) => v, Err((s, m)) => return send_request_error(s, m) };
    match relay_outgoing(&state, input, Vec::new(), false).await {
        Ok(()) => empty(StatusCode::OK),
        Err((s, m)) => status_text(s, m),
    }
}

pub async fn message_reply(State(state): State<Arc<AppState>>, Path(id): Path<String>, request: Request) -> Response {
    let id = match parse_uuid(&id) { Ok(v) => v, Err(r) => return r };
    let Some(original) = (match state.db.message_by_id(id) { Ok(v) => v, Err(e) => return status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()) }) else { return not_found_msg(format!("Message with id {id} was not found.")); };
    let input = match parse_send_request(request, true).await { Ok(v) => v, Err((s, m)) => return send_request_error(s, m) };
    let mut extra = Vec::new();
    if let Ok(parsed) = mailparse::parse_mail(&original.data) {
        let msg_id = relay::sanitize_header_value(
            &parsed.headers.iter().find(|h| h.get_key().eq_ignore_ascii_case("Message-ID")).map(|h| h.get_value()).unwrap_or_default(),
        );
        let refs = relay::sanitize_header_value(
            &parsed.headers.iter().find(|h| h.get_key().eq_ignore_ascii_case("References")).map(|h| h.get_value()).unwrap_or_default(),
        );
        let combined = format!("{msg_id} {refs}").trim().to_string();
        if !combined.is_empty() { extra.push(("References".into(), combined)); }
        if !msg_id.trim().is_empty() { extra.push(("In-Reply-To".into(), msg_id.trim().to_string())); }
    }
    match relay_outgoing(&state, input, extra, false).await {
        Ok(()) => empty(StatusCode::OK),
        Err((s, m)) => status_text(s, m),
    }
}

// ---------------------------------------------------------------------------
// Sessions
// ---------------------------------------------------------------------------

pub async fn sessions_list(State(state): State<Arc<AppState>>, Query(q): Query<HashMap<String, String>>) -> Response {
    let page = qi32(&q, "page", 1);
    let page_size = qi32(&q, "pageSize", 5);
    match state.db.sessions(page, page_size) {
        Ok((rows, count)) => {
            let results: Vec<SessionSummary> = rows.into_iter().map(|s| SessionSummary {
                client_address: s.client_address,
                client_name: s.client_name,
                number_of_messages: s.number_of_messages,
                id: s.id,
                end_date: s.end_date,
                start_date: s.start_date,
                terminated_with_error: s.session_error.is_some(),
                size: s.log.as_deref().map(|l| l.chars().count() as i32).unwrap_or(0),
                has_warnings: s.has_bare_line_feed,
            }).collect();
            json_resp(&PagedResult::new(results, page.max(1), page_size.max(1), count))
        }
        Err(e) => status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

pub async fn session_detail(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    let id = match parse_uuid(&id) { Ok(v) => v, Err(r) => return r };
    let Some(s) = (match state.db.session(id) { Ok(v) => v, Err(e) => return status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()) }) else { return empty(StatusCode::NOT_FOUND); };
    let mut warnings = Vec::new();
    if s.has_bare_line_feed { warnings.push(SessionWarning { details: "Session contains bare line feeds (LF without CR). RFC 5321 requires CRLF line endings.".into() }); }
    json_resp(&Session {
        id: s.id,
        client_address: s.client_address,
        client_name: s.client_name,
        error_type: s.session_error_type.map(|v| smtp_error_type_name(v).to_string()),
        start_date: s.start_date,
        error: s.session_error,
        warnings,
    })
}

fn smtp_error_type_name(v: i32) -> &'static str {
    match v { 1 => "NetworkError", 2 => "UnexpectedException", 3 => "ServerShutdown", _ => "None" }
}

pub async fn session_log(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    let id = match parse_uuid(&id) { Ok(v) => v, Err(r) => return r };
    let Some(s) = (match state.db.session(id) { Ok(v) => v, Err(e) => return status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()) }) else { return empty(StatusCode::NOT_FOUND); };
    text_ok(s.log.unwrap_or_default())
}

pub async fn session_delete(State(state): State<Arc<AppState>>, Path(id): Path<String>) -> Response {
    let id = match parse_uuid(&id) { Ok(v) => v, Err(r) => return r };
    match state.db.delete_session(id) {
        Ok(()) => { state.notify("sessionschanged", vec![]); empty(StatusCode::OK) }
        Err(e) => status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

pub async fn sessions_delete_all(State(state): State<Arc<AppState>>) -> Response {
    match state.db.delete_all_ended_sessions() {
        Ok(()) => { state.notify("sessionschanged", vec![]); empty(StatusCode::OK) }
        Err(e) => status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

// ---------------------------------------------------------------------------
// Mailboxes, server, log, version, client settings
// ---------------------------------------------------------------------------

pub async fn mailboxes_list(State(state): State<Arc<AppState>>) -> Response {
    match state.db.mailboxes() {
        Ok(list) => {
            let dtos: Vec<MailboxDto> = list.into_iter().map(|m| MailboxDto { id: m.id, name: Some(m.name), mailbox_folders: Vec::new() }).collect();
            json_resp(&dtos)
        }
        Err(e) => status_text(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

pub async fn server_get(State(state): State<Arc<AppState>>, Extension(user): Extension<AuthUser>) -> Response {
    json_resp(&build_server_dto(&state, user.0.as_deref()).await)
}

pub async fn server_post(State(state): State<Arc<AppState>>, body: Result<Json<ServerDto>, axum::extract::rejection::JsonRejection>) -> Response {
    let Json(update) = match body {
        Ok(v) => v,
        Err(e) => return status_text(StatusCode::BAD_REQUEST, format!("Invalid server settings: {}", e.body_text())),
    };
    match apply_server_update(&state, update).await {
        Ok(()) => empty(StatusCode::OK),
        Err((code, msg)) => status_text(StatusCode::from_u16(code).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR), msg),
    }
}

pub async fn serverlog_text(State(state): State<Arc<AppState>>) -> Response { text_ok(state.log.text()) }

pub async fn serverlog_entries(State(state): State<Arc<AppState>>, Query(q): Query<HashMap<String, String>>) -> Response {
    let entries = state.log.filtered(qopt(&q, "level"), qopt(&q, "source"), qopt(&q, "search"));
    json_resp(&entries)
}

pub async fn serverlog_sources(State(state): State<Arc<AppState>>) -> Response { json_resp(&state.log.sources()) }

pub async fn serverlog_levels(State(state): State<Arc<AppState>>) -> Response { json_resp(&state.log.levels()) }

pub async fn serverlog_clear(State(state): State<Arc<AppState>>) -> Response { state.log.clear(); empty(StatusCode::OK) }

pub async fn version_get() -> Response {
    json_resp(&VersionInfoDto { version: config::ASSEMBLY_VERSION.into(), info_version: config::INFO_VERSION.into() })
}

pub async fn client_settings_get(State(state): State<Arc<AppState>>) -> Response {
    let c = state.client_options().await;
    json_resp(&ClientSettingsDto { page_size: c.page_size, auto_view_new_messages: c.auto_view_new_messages, dark_mode: c.dark_mode })
}

pub async fn swagger_json() -> Response {
    let doc = json!({
        "openapi": "3.0.0",
        "info": {"title": "smtp4dev", "version": "1.0.0"},
        "paths": {
            "/api/Messages": {"get": {"tags": ["Messages"], "responses": {"200": {"description": "Success"}}}, "put": {"tags": ["Messages"], "responses": {"200": {"description": "Success"}}}, "delete": {"tags": ["Messages"], "responses": {"405": {"description": "Method Not Allowed"}}}},
            "/api/Messages/new": {"get": {"tags": ["Messages"], "responses": {"200": {"description": "Success"}}}},
            "/api/Messages/{id}": {"get": {"tags": ["Messages"], "responses": {"200": {"description": "Success"}}}, "delete": {"tags": ["Messages"], "responses": {"200": {"description": "Success"}}}},
            "/api/Messages/{id}/analysis": {"get": {"tags": ["Messages"], "responses": {"200": {"description": "Success"}}}, "post": {"tags": ["Messages"], "responses": {"202": {"description": "Accepted"}}}},
            "/api/Messages/{id}/grammar": {"get": {"tags": ["Messages"], "responses": {"200": {"description": "Success"}}}},
            "/api/Messages/{id}/html-compatibility": {"get": {"tags": ["Messages"], "responses": {"200": {"description": "Success"}}}},
            "/api/Messages/{id}/html-validation": {"get": {"tags": ["Messages"], "responses": {"200": {"description": "Success"}}}},
            "/api/Messages/send": {"post": {"tags": ["Messages"], "requestBody": {"content": {"text/html": {}, "multipart/form-data": {}}}, "responses": {"200": {"description": "Success"}}}},
            "/api/Messages/{id}/reply": {"post": {"tags": ["Messages"], "requestBody": {"content": {"text/html": {}, "multipart/form-data": {}}}, "responses": {"200": {"description": "Success"}}}},
            "/api/Messages/{id}/relay": {"post": {"tags": ["Messages"], "responses": {"200": {"description": "Success"}}}},
            "/api/Messages/{id}/markRead": {"post": {"tags": ["Messages"], "responses": {"200": {"description": "Success"}}}},
            "/api/Messages/markAllRead": {"post": {"tags": ["Messages"], "responses": {"200": {"description": "Success"}}}},
            "/api/Messages/{id}/download": {"get": {"tags": ["Messages"], "responses": {"200": {"description": "Success"}}}},
            "/api/Messages/{id}/part/{partid}/content": {"get": {"tags": ["Messages"], "responses": {"200": {"description": "Success"}}}},
            "/api/Messages/{id}/part/{partid}/source": {"get": {"tags": ["Messages"], "responses": {"200": {"description": "Success"}}}},
            "/api/Messages/{id}/part/{partid}/raw": {"get": {"tags": ["Messages"], "responses": {"200": {"description": "Success"}}}},
            "/api/Messages/{id}/raw": {"get": {"tags": ["Messages"], "responses": {"200": {"description": "Success"}}}},
            "/api/Messages/{id}/source": {"get": {"tags": ["Messages"], "responses": {"200": {"description": "Success"}}}},
            "/api/Messages/{id}/plaintext": {"get": {"tags": ["Messages"], "responses": {"200": {"description": "Success"}}}},
            "/api/Messages/{id}/html": {"get": {"tags": ["Messages"], "responses": {"200": {"description": "Success"}}}},
            "/api/Messages/folders": {"get": {"tags": ["Messages"], "responses": {"200": {"description": "Success"}}}},
            "/api/Sessions": {"get": {"tags": ["Sessions"], "responses": {"200": {"description": "Success"}}}},
            "/api/Sessions/{id}": {"get": {"tags": ["Sessions"], "responses": {"200": {"description": "Success"}}}, "delete": {"tags": ["Sessions"], "responses": {"200": {"description": "Success"}}}},
            "/api/Sessions/{id}/log": {"get": {"tags": ["Sessions"], "responses": {"200": {"description": "Success"}}}},
            "/api/Mailboxes": {"get": {"tags": ["Mailboxes"], "responses": {"200": {"description": "Success"}}}},
            "/api/Server": {"get": {"tags": ["Server"], "responses": {"200": {"description": "Success"}}}, "post": {"tags": ["Server"], "responses": {"200": {"description": "Success"}}}},
            "/api/ServerLog": {"get": {"tags": ["ServerLog"], "responses": {"200": {"description": "Success"}}}, "delete": {"tags": ["ServerLog"], "responses": {"200": {"description": "Success"}}}},
            "/api/ServerLog/entries": {"get": {"tags": ["ServerLog"], "responses": {"200": {"description": "Success"}}}},
            "/api/ServerLog/sources": {"get": {"tags": ["ServerLog"], "responses": {"200": {"description": "Success"}}}},
            "/api/ServerLog/levels": {"get": {"tags": ["ServerLog"], "responses": {"200": {"description": "Success"}}}},
            "/api/Version": {"get": {"tags": ["Version"], "responses": {"200": {"description": "Success"}}}},
            "/api/ClientSettings": {"get": {"tags": ["ClientSettings"], "responses": {"200": {"description": "Success"}}}}
        }
    });
    json_value_resp(doc)
}
