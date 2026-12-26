//! Data transfer models deserialized from the local smtp4dev REST API.
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MessageSummary {
    pub id: String,
    pub from: Option<String>,
    pub to: Vec<String>,
    pub received_date: String,
    pub subject: Option<String>,
    pub attachment_count: i32,
    pub is_unread: bool,
    pub is_relayed: bool,
    pub delivered_to: String,
    pub has_warnings: bool,
    pub warning_count: i32,
    pub analysis_status: String,
    pub analysis: Value,
    pub spam_score: Option<f64>,
    pub spam_threshold: Option<f64>,
    pub is_spam: Option<bool>,
    pub spam_action: Option<String>,
    pub spam_rules: Vec<String>,
    pub spam_symbols: Vec<SpamSymbol>,
    pub spam_thresholds: Value,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SpamSymbol {
    pub name: String,
    pub score: f64,
    pub description: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Header {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Attachment {
    pub file_name: Option<String>,
    pub content_id: Option<String>,
    pub id: String,
    pub url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Warning {
    pub details: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Part {
    pub id: String,
    pub headers: Vec<Header>,
    pub child_parts: Vec<Part>,
    pub name: String,
    pub content_id: Option<String>,
    pub attachments: Vec<Attachment>,
    pub warnings: Vec<Warning>,
    pub size: i64,
    pub is_attachment: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct MessageDetail {
    pub id: String,
    pub from: Option<String>,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub delivered_to: Vec<String>,
    pub received_date: String,
    pub subject: Option<String>,
    pub secure_connection: bool,
    pub parts: Vec<Part>,
    pub headers: Vec<Header>,
    pub mime_parse_error: Option<String>,
    pub relay_error: Option<String>,
    pub warnings: Vec<Warning>,
    pub has_html_body: bool,
    pub has_plain_text_body: bool,
    pub warning_count: i32,
    pub analysis_status: String,
    pub analysis: Value,
    pub spam_score: Option<f64>,
    pub spam_threshold: Option<f64>,
    pub is_spam: Option<bool>,
    pub spam_action: Option<String>,
    pub spam_rules: Vec<String>,
    pub spam_symbols: Vec<SpamSymbol>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Paged<T> {
    pub results: Vec<T>,
    pub current_page: i32,
    pub page_count: i32,
    pub page_size: i32,
    pub row_count: i32,
    pub first_row_on_page: i32,
    pub last_row_on_page: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SessionSummary {
    pub id: String,
    pub client_address: Option<String>,
    pub client_name: Option<String>,
    pub number_of_messages: i32,
    pub end_date: Option<String>,
    pub start_date: String,
    pub terminated_with_error: bool,
    pub size: i32,
    pub has_warnings: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SessionDetail {
    pub id: String,
    pub client_address: Option<String>,
    pub client_name: Option<String>,
    pub error_type: Option<String>,
    pub start_date: String,
    pub error: Option<String>,
    pub warnings: Vec<Warning>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Mailbox {
    pub id: String,
    pub name: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LogEntry {
    pub timestamp: String,
    pub level: String,
    pub message: String,
    pub exception: String,
    pub source: String,
    pub formatted_message: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct VersionInfo {
    pub version: String,
    pub info_version: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ClientSettings {
    pub page_size: i32,
    pub auto_view_new_messages: bool,
    pub dark_mode: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AnalysisDetails {
    pub message_id: String,
    pub status: String,
    pub warning_count: i32,
    pub summary: Value,
    pub warnings: Vec<AnalysisFinding>,
    pub checks: Value,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AnalysisFinding {
    pub category: String,
    pub severity: String,
    pub title: String,
    pub detail: String,
    pub data: Value,
}

pub fn sfield(v: &Value, key: &str) -> Value {
    v.as_object()
        .and_then(|o| o.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, val)| val.clone()))
        .unwrap_or(Value::Null)
}
pub fn sstr(v: &Value, key: &str) -> String { sfield(v, key).as_str().unwrap_or("").to_string() }
pub fn sbool(v: &Value, key: &str) -> bool { sfield(v, key).as_bool().unwrap_or(false) }
pub fn snum(v: &Value, key: &str) -> i64 { sfield(v, key).as_i64().unwrap_or(0) }

/// First 19 chars of an ISO timestamp, with `T` replaced by a space.
pub fn short_date(s: &str) -> String {
    s.replace('T', " ").chars().take(19).collect()
}

pub fn human_size(bytes: i32) -> String {
    let b = bytes.max(0) as f64;
    if b >= 1024.0 * 1024.0 {
        format!("{:.1} MB", b / (1024.0 * 1024.0))
    } else if b >= 1024.0 {
        format!("{:.1} KB", b / 1024.0)
    } else {
        format!("{} B", bytes)
    }
}
