//! JSON DTOs with the exact public shapes of the .NET API (camelCase via `rename_all`).
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PagedResult<T> {
    pub results: Vec<T>,
    pub current_page: i32,
    pub page_count: i32,
    pub page_size: i32,
    pub row_count: i32,
    pub first_row_on_page: i32,
    pub last_row_on_page: i32,
}

impl<T> PagedResult<T> {
    pub fn new(results: Vec<T>, current_page: i32, page_size: i32, row_count: i32) -> Self {
        let page_size = page_size.max(1);
        let page_count = if row_count == 0 { 0 } else { (row_count + page_size - 1) / page_size };
        Self {
            results,
            current_page,
            page_count,
            page_size,
            row_count,
            first_row_on_page: (current_page - 1) * page_size + 1,
            last_row_on_page: (current_page * page_size).min(row_count),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct Header {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct MessageWarning {
    #[serde(default)]
    pub details: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SessionWarning {
    #[serde(default)]
    pub details: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentSummary {
    pub file_name: Option<String>,
    pub content_id: Option<String>,
    pub id: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct MessageEntitySummary {
    pub id: String,
    pub headers: Vec<Header>,
    pub child_parts: Vec<MessageEntitySummary>,
    pub name: String,
    pub message_id: Uuid,
    pub content_id: Option<String>,
    pub attachments: Vec<AttachmentSummary>,
    pub warnings: Vec<MessageWarning>,
    pub size: i64,
    pub is_attachment: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SpamSymbol {
    pub name: String,
    pub score: f64,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisCategorySummary {
    pub status: String,
    pub count: i32,
    pub summary: Option<String>,
    pub details: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisSummary {
    pub status: String,
    pub warning_count: i32,
    pub categories: std::collections::BTreeMap<String, AnalysisCategorySummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct AnalysisFinding {
    pub category: String,
    pub severity: String,
    pub title: String,
    pub detail: String,
    pub data: Option<Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SpamAnalysisCheck {
    pub status: String,
    pub score: Option<f64>,
    pub threshold: Option<f64>,
    pub thresholds: std::collections::BTreeMap<String, f64>,
    pub is_spam: Option<bool>,
    pub action: Option<String>,
    pub rules: Vec<String>,
    pub symbols: Vec<SpamSymbol>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct HarperLint {
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub problem_text: String,
    #[serde(default)]
    pub suggestions: Vec<String>,
    #[serde(default)]
    pub start: i32,
    #[serde(default)]
    pub end: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct GrammarAnalysisCheck {
    pub status: String,
    pub lints: Vec<HarperLint>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct HtmlCompatibilityWarning {
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub feature: String,
    #[serde(rename = "type", default)]
    pub warning_type: String,
    #[serde(default)]
    pub browsers: Vec<String>,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub is_error: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HtmlCompatibilityAnalysisCheck {
    pub status: String,
    pub warnings: Vec<HtmlCompatibilityWarning>,
}

impl Default for HtmlCompatibilityAnalysisCheck {
    fn default() -> Self {
        Self { status: "pending".into(), warnings: Vec::new() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HtmlValidationAnalysisCheck {
    pub status: String,
    pub messages: Option<Value>,
}

impl Default for HtmlValidationAnalysisCheck {
    fn default() -> Self {
        Self { status: "pending".into(), messages: None }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct MimeAnalysisCheck {
    pub status: String,
    pub warnings: Vec<MessageWarning>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MessageAnalysisChecks {
    pub mime: MimeAnalysisCheck,
    pub spam: SpamAnalysisCheck,
    pub grammar: GrammarAnalysisCheck,
    pub html_compatibility: HtmlCompatibilityAnalysisCheck,
    pub html_validation: HtmlValidationAnalysisCheck,
}

impl Default for MessageAnalysisChecks {
    fn default() -> Self {
        Self {
            mime: MimeAnalysisCheck { status: "complete".into(), warnings: Vec::new() },
            spam: SpamAnalysisCheck { status: "pending".into(), ..Default::default() },
            grammar: GrammarAnalysisCheck { status: "pending".into(), lints: Vec::new() },
            html_compatibility: HtmlCompatibilityAnalysisCheck::default(),
            html_validation: HtmlValidationAnalysisCheck::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct MessageAnalysisResults {
    pub checks: MessageAnalysisChecks,
    pub findings: Vec<AnalysisFinding>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct MessageAnalysisDetails {
    pub message_id: Uuid,
    pub status: String,
    pub warning_count: i32,
    pub summary: AnalysisSummary,
    pub warnings: Vec<AnalysisFinding>,
    pub checks: MessageAnalysisChecks,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MessageSummary {
    pub id: Uuid,
    pub from: Option<String>,
    pub to: Vec<String>,
    pub received_date: DateTime<Utc>,
    pub subject: Option<String>,
    pub attachment_count: i32,
    pub is_unread: bool,
    pub is_relayed: bool,
    pub delivered_to: String,
    pub has_warnings: bool,
    pub warning_count: i32,
    pub analysis_status: String,
    pub analysis: AnalysisSummary,
    pub spam_score: Option<f64>,
    pub spam_threshold: Option<f64>,
    pub is_spam: Option<bool>,
    pub spam_action: Option<String>,
    pub spam_rules: Vec<String>,
    pub spam_symbols: Vec<SpamSymbol>,
    pub spam_thresholds: std::collections::BTreeMap<String, f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub id: Uuid,
    pub from: Option<String>,
    pub to: Vec<String>,
    pub cc: Vec<String>,
    pub bcc: Vec<String>,
    pub delivered_to: Vec<String>,
    pub received_date: DateTime<Utc>,
    pub subject: Option<String>,
    pub secure_connection: bool,
    pub session_encoding: Option<String>,
    pub eight_bit_transport: Option<bool>,
    pub parts: Vec<MessageEntitySummary>,
    pub headers: Vec<Header>,
    pub mime_parse_error: Option<String>,
    pub relay_error: Option<String>,
    pub warnings: Vec<MessageWarning>,
    pub has_html_body: bool,
    pub has_plain_text_body: bool,
    pub warning_count: i32,
    pub analysis_status: String,
    pub analysis: AnalysisSummary,
    pub spam_score: Option<f64>,
    pub spam_threshold: Option<f64>,
    pub is_spam: Option<bool>,
    pub spam_action: Option<String>,
    pub spam_rules: Vec<String>,
    pub spam_symbols: Vec<SpamSymbol>,
    pub spam_thresholds: std::collections::BTreeMap<String, f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub id: Uuid,
    pub client_address: Option<String>,
    pub client_name: Option<String>,
    pub error_type: Option<String>,
    pub start_date: DateTime<Utc>,
    pub error: Option<String>,
    pub warnings: Vec<SessionWarning>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SessionSummary {
    pub client_address: Option<String>,
    pub client_name: Option<String>,
    pub number_of_messages: i32,
    pub id: Uuid,
    pub end_date: Option<DateTime<Utc>>,
    pub start_date: DateTime<Utc>,
    pub terminated_with_error: bool,
    pub size: i32,
    pub has_warnings: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct MailboxFolderDto {
    pub id: Uuid,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct MailboxDto {
    pub id: Uuid,
    pub name: Option<String>,
    pub mailbox_folders: Vec<MailboxFolderDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct UserOptions {
    pub username: String,
    pub password: String,
    #[serde(default = "default_mailbox")]
    pub default_mailbox: String,
}

pub fn default_mailbox() -> String {
    "Default".into()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct HeaderFilterOptions {
    pub header: String,
    pub pattern: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct SourceFilterOptions {
    pub pattern: String,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct MailboxOptions {
    pub name: String,
    pub recipients: String,
    #[serde(default)]
    pub header_filters: Vec<HeaderFilterOptions>,
    #[serde(default)]
    pub source_filters: Vec<SourceFilterOptions>,
    #[serde(default)]
    pub authenticated_users: Vec<String>,
}

impl Serialize for MailboxOptions {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        // The reference mailbox options leave filter arrays null when not configured
        // (e.g. appsettings/environment/TUI-created mailboxes).
        let mut st = serializer.serialize_struct("MailboxOptions", 5)?;
        st.serialize_field("name", &self.name)?;
        st.serialize_field("recipients", &self.recipients)?;
        if self.header_filters.is_empty() {
            st.serialize_field("headerFilters", &Option::<Vec<HeaderFilterOptions>>::None)?;
        } else {
            st.serialize_field("headerFilters", &self.header_filters)?;
        }
        if self.source_filters.is_empty() {
            st.serialize_field("sourceFilters", &Option::<Vec<SourceFilterOptions>>::None)?;
        } else {
            st.serialize_field("sourceFilters", &self.source_filters)?;
        }
        if self.authenticated_users.is_empty() {
            st.serialize_field("authenticatedUsers", &Option::<Vec<String>>::None)?;
        } else {
            st.serialize_field("authenticatedUsers", &self.authenticated_users)?;
        }
        st.end()
    }
}

/// ApiModel.Server returned by GET/POST /api/Server.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ServerDto {
    pub settings_are_editable: bool,
    pub locked_settings: std::collections::BTreeMap<String, String>,
    pub is_running: bool,
    pub exception: Option<String>,
    pub port: i32,
    pub host_name: String,
    pub allow_remote_connections: bool,
    pub bind_address: Option<String>,
    pub number_of_messages_to_keep: i32,
    pub number_of_sessions_to_keep: i32,
    pub imap_port: Option<i32>,
    pub pop3_port: Option<i32>,
    pub pop3_tls_mode: String,
    pub pop3_secure_connection_required: bool,
    pub disable_message_sanitisation: bool,
    pub tls_mode: String,
    pub authentication_required: bool,
    pub credentials_validation_expression: Option<String>,
    pub secure_connection_required: bool,
    pub recipient_validation_expression: Option<String>,
    pub message_validation_expression: Option<String>,
    #[serde(rename = "disableIPv6")]
    pub disable_ipv6: bool,
    pub users: Vec<UserOptions>,
    pub mailboxes: Vec<MailboxOptions>,
    pub relay_smtp_server: String,
    pub relay_smtp_port: i32,
    pub relay_automatic_emails: Vec<String>,
    pub relay_sender_address: String,
    pub relay_login: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relay_password: Option<String>,
    pub relay_tls_mode: String,
    pub relay_automatic_relay_expression: Option<String>,
    pub web_authentication_required: bool,
    pub deliver_messages_to_users_default_mailbox: bool,
    pub desktop_minimise_to_tray_icon: bool,
    pub is_desktop_app: bool,
    pub smtp_allow_any_credentials: bool,
    pub smtp_enabled_auth_types_when_secure_connection: Vec<String>,
    pub smtp_enabled_auth_types_when_not_secure_connection: Vec<String>,
    pub current_user_name: Option<String>,
    pub current_user_default_mailbox_name: String,
    pub html_validate_config: Option<String>,
    pub disable_html_validation: bool,
    pub disable_html_compatibility_check: bool,
    pub spam_scoring_enabled: bool,
    pub spam_scoring_config_path: Option<String>,
    pub command_validation_expression: Option<String>,
    #[serde(rename = "oAuth2Authority")]
    pub oauth2_authority: Option<String>,
    #[serde(rename = "oAuth2Audience")]
    pub oauth2_audience: Option<String>,
    #[serde(rename = "oAuth2Issuer")]
    pub oauth2_issuer: Option<String>,
}

fn serialize_reference_timestamp<S>(dt: &DateTime<Utc>, serializer: S) -> Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    let local = dt.with_timezone(&chrono::Local).naive_local();
    // System.Text.Json writes DateTime as round-trip ISO with up to seven
    // fractional digits and trailing zeros trimmed.
    let ticks = dt.timestamp_subsec_nanos() / 100;
    let frac = format!("{ticks:07}");
    let frac = frac.trim_end_matches('0');
    let base = local.format("%Y-%m-%dT%H:%M:%S").to_string();
    let text = if frac.is_empty() { base } else { format!("{base}.{frac}") };
    serializer.serialize_str(&text)
}

fn deserialize_reference_timestamp<'de, D>(deserializer: D) -> Result<DateTime<Utc>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let text = String::deserialize(deserializer)?;
    if let Ok(parsed) = DateTime::parse_from_rfc3339(&text) {
        return Ok(parsed.with_timezone(&Utc));
    }
    if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(&text, "%Y-%m-%dT%H:%M:%S%.f") {
        use chrono::TimeZone as _;
        if let Some(local) = chrono::Local.from_local_datetime(&naive).single() {
            return Ok(local.with_timezone(&Utc));
        }
        return Ok(Utc.from_utc_datetime(&naive));
    }
    Err(serde::de::Error::custom("invalid reference log timestamp"))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct ServerLogEntryDto {
    #[serde(serialize_with = "serialize_reference_timestamp", deserialize_with = "deserialize_reference_timestamp")]
    pub timestamp: DateTime<Utc>,
    pub level: String,
    pub message: String,
    pub exception: String,
    pub source: String,
    pub formatted_message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct ClientSettingsDto {
    pub page_size: i32,
    pub auto_view_new_messages: bool,
    pub dark_mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct VersionInfoDto {
    pub version: String,
    pub info_version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct MessageRelayOptions {
    pub override_recipient_addresses: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub struct HarperScanResult {
    pub status: String,
    pub error: Option<String>,
    pub lints: Vec<HarperLint>,
    pub count: i32,
}
