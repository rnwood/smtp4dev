//! Terminal User Interface (TUI) mode, ported from the Terminal.Gui implementation.
use crate::tui_console::{self, Canvas, Console, KeyEvent, ATTR_BORDER, ATTR_DIALOG, ATTR_DIM, ATTR_FOCUS, ATTR_HOT, ATTR_NORMAL, ATTR_SELECTED, ATTR_STATUS, ATTR_TABLE_HEADER, ATTR_TAB_SELECTED};
use crate::RunningApp;
use anyhow::{anyhow, Result};
use chrono::{DateTime, Utc};
use smtp4dev_core::config::{RelayOptions, ServerOptions, TlsMode, INFO_VERSION};
use smtp4dev_core::db::{MessageDb, SessionDb};
use smtp4dev_core::model::{MailboxOptions, UserOptions};
use smtp4dev_core::relay;
use smtp4dev_core::runtime::AppState;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use uuid::Uuid;

const MSG_LIMIT: i64 = 100;
const SESSION_LIMIT: i64 = 100;

// ---------------------------------------------------------------------------
// Input widgets
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
struct TextInput {
    value: String,
    cursor: usize, // char index
}

impl TextInput {
    fn new(value: impl Into<String>) -> Self {
        let value = value.into();
        let cursor = value.chars().count();
        Self { value, cursor }
    }
    fn set(&mut self, value: impl Into<String>) {
        self.value = value.into();
        self.cursor = self.value.chars().count();
    }
    fn chars(&self) -> Vec<char> {
        self.value.chars().collect()
    }
    fn handle_key(&mut self, key: &KeyEvent) -> bool {
        let mut chars = self.chars();
        self.cursor = self.cursor.min(chars.len());
        match key {
            KeyEvent::Char(c) if *c >= ' ' => {
                chars.insert(self.cursor, *c);
                self.cursor += 1;
                self.value = chars.into_iter().collect();
                true
            }
            KeyEvent::Backspace => {
                if self.cursor > 0 {
                    chars.remove(self.cursor - 1);
                    self.cursor -= 1;
                    self.value = chars.into_iter().collect();
                }
                true
            }
            KeyEvent::Delete => {
                if self.cursor < chars.len() {
                    chars.remove(self.cursor);
                    self.value = chars.into_iter().collect();
                }
                true
            }
            KeyEvent::Left => {
                self.cursor = self.cursor.saturating_sub(1);
                true
            }
            KeyEvent::Right => {
                if self.cursor < chars.len() {
                    self.cursor += 1;
                }
                true
            }
            KeyEvent::Home => {
                self.cursor = 0;
                true
            }
            KeyEvent::End => {
                self.cursor = chars.len();
                true
            }
            _ => false,
        }
    }
}

#[derive(Clone, Debug)]
struct TextArea {
    lines: Vec<String>,
    row: usize,
    col: usize,
}

impl Default for TextArea {
    fn default() -> Self {
        Self { lines: vec![String::new()], row: 0, col: 0 }
    }
}

impl TextArea {
    fn text(&self) -> String {
        self.lines.join("\n")
    }
    fn line_chars(&self, row: usize) -> Vec<char> {
        self.lines.get(row).map(|l| l.chars().collect()).unwrap_or_default()
    }
    fn handle_key(&mut self, key: &KeyEvent) -> bool {
        if self.lines.is_empty() {
            self.lines.push(String::new());
        }
        self.row = self.row.min(self.lines.len() - 1);
        let mut chars = self.line_chars(self.row);
        self.col = self.col.min(chars.len());
        match key {
            KeyEvent::Char(c) if *c >= ' ' => {
                chars.insert(self.col, *c);
                self.col += 1;
                self.lines[self.row] = chars.into_iter().collect();
                true
            }
            KeyEvent::Enter => {
                let rest: String = chars.split_off(self.col).into_iter().collect();
                self.lines[self.row] = chars.into_iter().collect();
                self.lines.insert(self.row + 1, rest);
                self.row += 1;
                self.col = 0;
                true
            }
            KeyEvent::Backspace => {
                if self.col > 0 {
                    chars.remove(self.col - 1);
                    self.col -= 1;
                    self.lines[self.row] = chars.into_iter().collect();
                } else if self.row > 0 {
                    let prev_len = self.line_chars(self.row - 1).len();
                    let cur: String = chars.into_iter().collect();
                    self.lines.remove(self.row);
                    self.row -= 1;
                    self.lines[self.row].push_str(&cur);
                    self.col = prev_len;
                }
                true
            }
            KeyEvent::Delete => {
                if self.col < chars.len() {
                    chars.remove(self.col);
                    self.lines[self.row] = chars.into_iter().collect();
                } else if self.row + 1 < self.lines.len() {
                    let next = self.lines.remove(self.row + 1);
                    self.lines[self.row].push_str(&next);
                }
                true
            }
            KeyEvent::Left => {
                if self.col > 0 {
                    self.col -= 1;
                } else if self.row > 0 {
                    self.row -= 1;
                    self.col = self.line_chars(self.row).len();
                }
                true
            }
            KeyEvent::Right => {
                if self.col < chars.len() {
                    self.col += 1;
                } else if self.row + 1 < self.lines.len() {
                    self.row += 1;
                    self.col = 0;
                }
                true
            }
            KeyEvent::Up => {
                if self.row > 0 {
                    self.row -= 1;
                    self.col = self.col.min(self.line_chars(self.row).len());
                }
                true
            }
            KeyEvent::Down => {
                if self.row + 1 < self.lines.len() {
                    self.row += 1;
                    self.col = self.col.min(self.line_chars(self.row).len());
                }
                true
            }
            KeyEvent::Home => {
                self.col = 0;
                true
            }
            KeyEvent::End => {
                self.col = chars.len();
                true
            }
            _ => false,
        }
    }
}

// ---------------------------------------------------------------------------
// Actions / hit testing
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
enum HitAction {
    Tab(usize),
    MsgRow(usize),
    MsgSearch,
    MsgDelete,
    MsgDeleteAll,
    MsgCompose,
    DetailTab(usize),
    AttachmentSave,
    SessRow(usize),
    SessSearch,
    SessErrors,
    SessDelete,
    SessDeleteAll,
    ComposeField(usize),
    ComposeButton(usize),
    SettingsControl(usize),
    ComboOption(usize),
    MessageBoxButton(usize),
    UsersRow(usize),
    UsersButton(usize),
    AddUserField(usize),
    AddUserButton(usize),
    MailboxesRow(usize),
    MailboxesButton(usize),
    AddMailboxField(usize),
    AddMailboxButton(usize),
}

#[derive(Clone, Debug)]
struct HitRegion {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    layer: u32,
    action: HitAction,
}

impl HitRegion {
    fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}

// ---------------------------------------------------------------------------
// Modal states
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
enum MessageAction {
    None,
    DeleteMessage(Uuid),
    DeleteAllMessages,
    DeleteSession(Uuid),
    DeleteAllSessions,
    ComposeSuccess,
    SaveAttachment,
    SettingsSaved,
    RemoveUser(String),
    RemoveMailbox(String),
}

#[derive(Clone, Debug)]
struct MessageBoxState {
    title: String,
    lines: Vec<String>,
    buttons: Vec<String>,
    focus: usize,
    confirm: bool,
    action: MessageAction,
}

impl MessageBoxState {
    fn info(title: &str, lines: Vec<String>, action: MessageAction) -> Self {
        Self { title: title.into(), lines, buttons: vec!["OK".into()], focus: 0, confirm: false, action }
    }
    fn confirm(title: &str, message: String, action: MessageAction) -> Self {
        Self {
            title: title.into(),
            lines: split_lines(&message),
            buttons: vec!["Yes".into(), "No".into()],
            focus: 0,
            confirm: true,
            action,
        }
    }
}

#[derive(Clone, Debug)]
struct ComposeState {
    from: TextInput,
    to: TextInput,
    subject: TextInput,
    body: TextArea,
    focus: usize,
    body_scroll: usize,
    body_area: (i32, i32, i32, i32),
}

impl ComposeState {
    fn new() -> Self {
        Self {
            from: TextInput::new("test@example.com"),
            to: TextInput::default(),
            subject: TextInput::default(),
            body: TextArea::default(),
            focus: 0,
            body_scroll: 0,
            body_area: (0, 0, 1, 1),
        }
    }
    fn ensure_body_cursor_visible(&mut self) {
        let h = self.body_area.3.max(1) as usize;
        if self.body.row < self.body_scroll {
            self.body_scroll = self.body.row;
        } else if self.body.row >= self.body_scroll + h {
            self.body_scroll = self.body.row + 1 - h;
        }
    }
}

#[derive(Clone, Debug)]
struct ComboPopupState {
    control: usize,
    options: Vec<String>,
    selected: usize,
}

const SETTINGS_TLS_MODES: [&str; 3] = ["None", "StartTls", "ImplicitTls"];
const SETTINGS_RELAY_TLS_MODES: [&str; 5] = ["None", "Auto", "SslOnConnect", "StartTls", "StartTlsWhenAvailable"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SetCtrl {
    SmtpPort,
    Hostname,
    BasePath,
    BindAddress,
    AllowRemote,
    DisableIpv6,
    ImapPort,
    Pop3Port,
    TlsMode,
    TlsCert,
    TlsPassword,
    RequireSecure,
    AuthRequired,
    AllowAnyCred,
    WebAuth,
    Database,
    MsgsKeep,
    SessKeep,
    MaxMsgSize,
    DisableSanit,
    DisableHtmlVal,
    DisableHtmlCompat,
    RelayServer,
    RelayPort,
    RelayTls,
    RelayUser,
    RelayPass,
    RelaySender,
    BtnUsers,
    BtnMailboxes,
    BtnSave,
    BtnCancel,
}

const SETTINGS_ORDER: [SetCtrl; 32] = [
    SetCtrl::SmtpPort,
    SetCtrl::Hostname,
    SetCtrl::BasePath,
    SetCtrl::BindAddress,
    SetCtrl::AllowRemote,
    SetCtrl::DisableIpv6,
    SetCtrl::ImapPort,
    SetCtrl::Pop3Port,
    SetCtrl::TlsMode,
    SetCtrl::TlsCert,
    SetCtrl::TlsPassword,
    SetCtrl::RequireSecure,
    SetCtrl::AuthRequired,
    SetCtrl::AllowAnyCred,
    SetCtrl::WebAuth,
    SetCtrl::Database,
    SetCtrl::MsgsKeep,
    SetCtrl::SessKeep,
    SetCtrl::MaxMsgSize,
    SetCtrl::DisableSanit,
    SetCtrl::DisableHtmlVal,
    SetCtrl::DisableHtmlCompat,
    SetCtrl::RelayServer,
    SetCtrl::RelayPort,
    SetCtrl::RelayTls,
    SetCtrl::RelayUser,
    SetCtrl::RelayPass,
    SetCtrl::RelaySender,
    SetCtrl::BtnUsers,
    SetCtrl::BtnMailboxes,
    SetCtrl::BtnSave,
    SetCtrl::BtnCancel,
];

fn settings_row(ctrl: SetCtrl) -> i32 {
    match ctrl {
        SetCtrl::SmtpPort => 1,
        SetCtrl::Hostname => 2,
        SetCtrl::BasePath => 3,
        SetCtrl::BindAddress => 4,
        SetCtrl::AllowRemote => 5,
        SetCtrl::DisableIpv6 => 6,
        SetCtrl::ImapPort => 9,
        SetCtrl::Pop3Port => 10,
        SetCtrl::TlsMode => 13,
        SetCtrl::TlsCert => 14,
        SetCtrl::TlsPassword => 15,
        SetCtrl::RequireSecure => 16,
        SetCtrl::AuthRequired => 19,
        SetCtrl::AllowAnyCred => 20,
        SetCtrl::WebAuth => 21,
        SetCtrl::Database => 24,
        SetCtrl::MsgsKeep => 25,
        SetCtrl::SessKeep => 26,
        SetCtrl::MaxMsgSize => 29,
        SetCtrl::DisableSanit => 30,
        SetCtrl::DisableHtmlVal => 31,
        SetCtrl::DisableHtmlCompat => 32,
        SetCtrl::RelayServer => 35,
        SetCtrl::RelayPort => 36,
        SetCtrl::RelayTls => 37,
        SetCtrl::RelayUser => 38,
        SetCtrl::RelayPass => 39,
        SetCtrl::RelaySender => 40,
        SetCtrl::BtnUsers | SetCtrl::BtnMailboxes | SetCtrl::BtnSave | SetCtrl::BtnCancel => 0,
    }
}

fn settings_label(ctrl: SetCtrl) -> &'static str {
    match ctrl {
        SetCtrl::SmtpPort => "Port:",
        SetCtrl::Hostname => "Hostname:",
        SetCtrl::BasePath => "Base Path:",
        SetCtrl::BindAddress => "Bind Address:",
        SetCtrl::AllowRemote => "Allow Remote Connections",
        SetCtrl::DisableIpv6 => "Disable IPv6",
        SetCtrl::ImapPort => "IMAP Port:",
        SetCtrl::Pop3Port => "POP3 Port:",
        SetCtrl::TlsMode => "TLS Mode:",
        SetCtrl::TlsCert => "TLS Certificate:",
        SetCtrl::TlsPassword => "TLS Certificate Password:",
        SetCtrl::RequireSecure => "Require Secure Connection",
        SetCtrl::AuthRequired => "Authentication Required (SMTP/IMAP)",
        SetCtrl::AllowAnyCred => "SMTP Allow Any Credentials",
        SetCtrl::WebAuth => "Web Authentication Required",
        SetCtrl::Database => "Database File:",
        SetCtrl::MsgsKeep => "Messages to Keep:",
        SetCtrl::SessKeep => "Sessions to Keep:",
        SetCtrl::MaxMsgSize => "Max Message Size (bytes):",
        SetCtrl::DisableSanit => "Disable Message Sanitisation",
        SetCtrl::DisableHtmlVal => "Disable HTML Validation",
        SetCtrl::DisableHtmlCompat => "Disable HTML Compatibility Check",
        SetCtrl::RelayServer => "Server:",
        SetCtrl::RelayPort => "Port:",
        SetCtrl::RelayTls => "TLS Mode:",
        SetCtrl::RelayUser => "Username:",
        SetCtrl::RelayPass => "Password:",
        SetCtrl::RelaySender => "Sender Address:",
        SetCtrl::BtnUsers => "Manage Users",
        SetCtrl::BtnMailboxes => "Manage Mailboxes",
        SetCtrl::BtnSave => "Save",
        SetCtrl::BtnCancel => "Cancel",
    }
}

#[derive(Clone, Debug)]
struct SettingsState {
    smtp_port: TextInput,
    hostname: TextInput,
    base_path: TextInput,
    bind_address: TextInput,
    allow_remote: bool,
    disable_ipv6: bool,
    imap_port: TextInput,
    pop3_port: TextInput,
    tls_mode: usize,
    tls_cert: TextInput,
    tls_password: TextInput,
    require_secure: bool,
    auth_required: bool,
    allow_any_cred: bool,
    web_auth: bool,
    database: TextInput,
    msgs_keep: TextInput,
    sess_keep: TextInput,
    max_msg_size: TextInput,
    disable_sanit: bool,
    disable_html_val: bool,
    disable_html_compat: bool,
    relay_server: TextInput,
    relay_port: TextInput,
    relay_tls: usize,
    relay_user: TextInput,
    relay_pass: TextInput,
    relay_sender: TextInput,
    focus: usize,
    scroll: i32,
    combo_popup: Option<ComboPopupState>,
}

impl SettingsState {
    fn from_options(server: &ServerOptions, relay: &RelayOptions) -> Self {
        let tls_mode = match server.tls_mode {
            TlsMode::None => 0,
            TlsMode::StartTls => 1,
            TlsMode::ImplicitTls => 2,
        };
        let relay_tls = relay_tls_index(&relay.tls_mode);
        Self {
            smtp_port: TextInput::new(server.port.to_string()),
            hostname: TextInput::new(server.host_name.clone()),
            base_path: TextInput::new(server.base_path.clone()),
            bind_address: TextInput::new(server.bind_address.clone().unwrap_or_default()),
            allow_remote: server.allow_remote_connections,
            disable_ipv6: server.disable_ipv6,
            imap_port: TextInput::new(server.imap_port.map(|p| p.to_string()).unwrap_or_else(|| "143".into())),
            pop3_port: TextInput::new(server.pop3_port.map(|p| p.to_string()).unwrap_or_else(|| "110".into())),
            tls_mode,
            tls_cert: TextInput::new(server.tls_certificate.clone().unwrap_or_default()),
            tls_password: TextInput::new(server.tls_certificate_password.clone()),
            require_secure: server.secure_connection_required,
            auth_required: server.authentication_required,
            allow_any_cred: server.smtp_allow_any_credentials,
            web_auth: server.web_authentication_required,
            database: TextInput::new(server.database.clone()),
            msgs_keep: TextInput::new(server.number_of_messages_to_keep.to_string()),
            sess_keep: TextInput::new(server.number_of_sessions_to_keep.to_string()),
            max_msg_size: TextInput::new(server.max_message_size.map(|v| v.to_string()).unwrap_or_default()),
            disable_sanit: server.disable_message_sanitisation,
            disable_html_val: server.disable_html_validation,
            disable_html_compat: server.disable_html_compatibility_check,
            relay_server: TextInput::new(relay.smtp_server.clone()),
            relay_port: TextInput::new(relay.smtp_port.to_string()),
            relay_tls,
            relay_user: TextInput::new(relay.login.clone()),
            relay_pass: TextInput::new(relay.password.clone()),
            relay_sender: TextInput::new(relay.sender_address.clone()),
            focus: 0,
            scroll: 0,
            combo_popup: None,
        }
    }

    fn ctrl(&self, idx: usize) -> SetCtrl {
        SETTINGS_ORDER[idx.min(SETTINGS_ORDER.len() - 1)]
    }

    fn text_input(&self, ctrl: SetCtrl) -> Option<&TextInput> {
        Some(match ctrl {
            SetCtrl::SmtpPort => &self.smtp_port,
            SetCtrl::Hostname => &self.hostname,
            SetCtrl::BasePath => &self.base_path,
            SetCtrl::BindAddress => &self.bind_address,
            SetCtrl::ImapPort => &self.imap_port,
            SetCtrl::Pop3Port => &self.pop3_port,
            SetCtrl::TlsCert => &self.tls_cert,
            SetCtrl::TlsPassword => &self.tls_password,
            SetCtrl::Database => &self.database,
            SetCtrl::MsgsKeep => &self.msgs_keep,
            SetCtrl::SessKeep => &self.sess_keep,
            SetCtrl::MaxMsgSize => &self.max_msg_size,
            SetCtrl::RelayServer => &self.relay_server,
            SetCtrl::RelayPort => &self.relay_port,
            SetCtrl::RelayUser => &self.relay_user,
            SetCtrl::RelayPass => &self.relay_pass,
            SetCtrl::RelaySender => &self.relay_sender,
            _ => return None,
        })
    }

    fn text_input_mut(&mut self, ctrl: SetCtrl) -> Option<&mut TextInput> {
        Some(match ctrl {
            SetCtrl::SmtpPort => &mut self.smtp_port,
            SetCtrl::Hostname => &mut self.hostname,
            SetCtrl::BasePath => &mut self.base_path,
            SetCtrl::BindAddress => &mut self.bind_address,
            SetCtrl::ImapPort => &mut self.imap_port,
            SetCtrl::Pop3Port => &mut self.pop3_port,
            SetCtrl::TlsCert => &mut self.tls_cert,
            SetCtrl::TlsPassword => &mut self.tls_password,
            SetCtrl::Database => &mut self.database,
            SetCtrl::MsgsKeep => &mut self.msgs_keep,
            SetCtrl::SessKeep => &mut self.sess_keep,
            SetCtrl::MaxMsgSize => &mut self.max_msg_size,
            SetCtrl::RelayServer => &mut self.relay_server,
            SetCtrl::RelayPort => &mut self.relay_port,
            SetCtrl::RelayUser => &mut self.relay_user,
            SetCtrl::RelayPass => &mut self.relay_pass,
            SetCtrl::RelaySender => &mut self.relay_sender,
            _ => return None,
        })
    }

    fn checkbox(&self, ctrl: SetCtrl) -> Option<bool> {
        Some(match ctrl {
            SetCtrl::AllowRemote => self.allow_remote,
            SetCtrl::DisableIpv6 => self.disable_ipv6,
            SetCtrl::RequireSecure => self.require_secure,
            SetCtrl::AuthRequired => self.auth_required,
            SetCtrl::AllowAnyCred => self.allow_any_cred,
            SetCtrl::WebAuth => self.web_auth,
            SetCtrl::DisableSanit => self.disable_sanit,
            SetCtrl::DisableHtmlVal => self.disable_html_val,
            SetCtrl::DisableHtmlCompat => self.disable_html_compat,
            _ => return None,
        })
    }

    fn toggle_checkbox(&mut self, ctrl: SetCtrl) {
        match ctrl {
            SetCtrl::AllowRemote => self.allow_remote = !self.allow_remote,
            SetCtrl::DisableIpv6 => self.disable_ipv6 = !self.disable_ipv6,
            SetCtrl::RequireSecure => self.require_secure = !self.require_secure,
            SetCtrl::AuthRequired => self.auth_required = !self.auth_required,
            SetCtrl::AllowAnyCred => self.allow_any_cred = !self.allow_any_cred,
            SetCtrl::WebAuth => self.web_auth = !self.web_auth,
            SetCtrl::DisableSanit => self.disable_sanit = !self.disable_sanit,
            SetCtrl::DisableHtmlVal => self.disable_html_val = !self.disable_html_val,
            SetCtrl::DisableHtmlCompat => self.disable_html_compat = !self.disable_html_compat,
            _ => {}
        }
    }

    fn combo_value(&self, ctrl: SetCtrl) -> String {
        match ctrl {
            SetCtrl::TlsMode => SETTINGS_TLS_MODES[self.tls_mode.min(2)].to_string(),
            SetCtrl::RelayTls => SETTINGS_RELAY_TLS_MODES[self.relay_tls.min(4)].to_string(),
            _ => String::new(),
        }
    }

    fn combo_options(ctrl: SetCtrl) -> Vec<String> {
        match ctrl {
            SetCtrl::TlsMode => SETTINGS_TLS_MODES.iter().map(|s| s.to_string()).collect(),
            SetCtrl::RelayTls => SETTINGS_RELAY_TLS_MODES.iter().map(|s| s.to_string()).collect(),
            _ => Vec::new(),
        }
    }

    fn ensure_focus_visible(&mut self, viewport_h: i32) {
        let ctrl = self.ctrl(self.focus);
        let row = settings_row(ctrl);
        if row > 0 || matches!(ctrl, SetCtrl::SmtpPort | SetCtrl::Hostname | SetCtrl::BasePath | SetCtrl::BindAddress | SetCtrl::AllowRemote | SetCtrl::DisableIpv6) {
            let max_scroll = (60 - viewport_h).max(0);
            if row < self.scroll {
                self.scroll = row;
            } else if row >= self.scroll + viewport_h {
                self.scroll = row - viewport_h + 1;
            }
            self.scroll = self.scroll.clamp(0, max_scroll);
        }
    }
}

fn relay_tls_index(mode: &str) -> usize {
    match mode.trim().to_ascii_lowercase().as_str() {
        "none" => 0,
        "auto" => 1,
        "sslontls" | "sslonconnect" | "ssl-on-connect" => 2,
        "starttls" => 3,
        "starttlswhenavailable" => 4,
        _ => 1,
    }
}

fn relay_tls_string(index: usize) -> String {
    match index.clamp(0, 4) {
        0 => "None",
        1 => "Auto",
        2 => "SslOnConnect",
        3 => "StartTls",
        _ => "StartTlsWhenAvailable",
    }
    .to_string()
}

fn relay_tls_number(mode: &str) -> i64 {
    relay_tls_index(mode) as i64
}

fn smtp_tls_number(mode: TlsMode) -> i64 {
    match mode {
        TlsMode::StartTls => 0,
        TlsMode::None => 1,
        TlsMode::ImplicitTls => 2,
    }
}

fn smtp_tls_from_index(index: usize) -> TlsMode {
    match index.min(2) {
        0 => TlsMode::None,
        1 => TlsMode::StartTls,
        _ => TlsMode::ImplicitTls,
    }
}

#[derive(Clone, Debug)]
struct UsersState {
    items: Vec<String>,
    index: usize,
    focus: usize, // 0 list, 1 Add User, 2 Remove, 3 Close
    scroll: usize,
}

impl UsersState {
    fn new(server: &ServerOptions) -> Self {
        Self { items: server.users.iter().map(|u| u.username.clone()).collect(), index: 0, focus: 0, scroll: 0 }
    }
    fn refresh(&mut self, server: &ServerOptions) {
        self.items = server.users.iter().map(|u| u.username.clone()).collect();
        if self.items.is_empty() {
            self.index = 0;
        } else if self.index >= self.items.len() {
            self.index = self.items.len() - 1;
        }
    }
}

#[derive(Clone, Debug)]
struct MailboxesState {
    items: Vec<String>,
    names: Vec<String>,
    index: usize,
    focus: usize,
    scroll: usize,
}

impl MailboxesState {
    fn new(server: &ServerOptions) -> Self {
        let mut s = Self { items: Vec::new(), names: Vec::new(), index: 0, focus: 0, scroll: 0 };
        s.refresh(server);
        s
    }
    fn refresh(&mut self, server: &ServerOptions) {
        self.items = server.mailboxes.iter().map(|m| format!("{} ({})", m.name, m.recipients)).collect();
        self.names = server.mailboxes.iter().map(|m| m.name.clone()).collect();
        if self.items.is_empty() {
            self.index = 0;
        } else if self.index >= self.items.len() {
            self.index = self.items.len() - 1;
        }
    }
}

#[derive(Clone, Debug)]
struct AddUserState {
    username: TextInput,
    password: TextInput,
    focus: usize, // 0 username, 1 password, 2 OK, 3 Cancel
}

#[derive(Clone, Debug)]
struct AddMailboxState {
    name: TextInput,
    pattern: TextInput,
    focus: usize,
}

#[derive(Clone, Debug)]
enum Modal {
    Help,
    MessageBox(MessageBoxState),
    Compose(ComposeState),
    Settings(SettingsState),
    Users(UsersState),
    AddUser(AddUserState),
    Mailboxes(MailboxesState),
    AddMailbox(AddMailboxState),
}

struct ModalOutcome {
    keep: bool,
    push: Vec<Modal>,
}

impl ModalOutcome {
    fn keep() -> Self {
        Self { keep: true, push: Vec::new() }
    }
    fn keep_with(modal: Modal) -> Self {
        Self { keep: true, push: vec![modal] }
    }
    fn close() -> Self {
        Self { keep: false, push: Vec::new() }
    }
    fn replace(modal: Modal) -> Self {
        Self { keep: false, push: vec![modal] }
    }
}

// ---------------------------------------------------------------------------
// Main TUI state
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum MsgFocus {
    Table,
    Search,
    Delete,
    DeleteAll,
    Compose,
    Details,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SessFocus {
    Table,
    Search,
    ErrorsOnly,
    Delete,
    DeleteAll,
    Log,
}

struct TuiApp {
    state: Arc<AppState>,
    data_dir: std::path::PathBuf,
    tab: usize,
    quit: bool,
    modals: Vec<Modal>,
    hit_regions: Vec<HitRegion>,

    messages: Vec<MessageDb>,
    filtered_messages: Vec<MessageDb>,
    selected_msg_idx: usize,
    selected_message: Option<MessageDb>,
    msg_search: TextInput,
    msg_focus: MsgFocus,
    msg_scroll: usize,
    detail_tab: usize,
    detail_scroll: usize,

    sessions: Vec<SessionDb>,
    session_counts: std::collections::HashMap<Uuid, i64>,
    filtered_sessions: Vec<SessionDb>,
    selected_session_idx: usize,
    selected_session: Option<SessionDb>,
    session_search: TextInput,
    show_errors_only: bool,
    sess_focus: SessFocus,
    sess_scroll: usize,
    log_scroll: usize,
}

impl TuiApp {
    async fn new(state: Arc<AppState>) -> Self {
        let data_dir = { state.settings.read().await.data_dir.clone() };
        let mut app = Self {
            state,
            data_dir,
            tab: 0,
            quit: false,
            modals: Vec::new(),
            hit_regions: Vec::new(),
            messages: Vec::new(),
            filtered_messages: Vec::new(),
            selected_msg_idx: 0,
            selected_message: None,
            msg_search: TextInput::default(),
            msg_focus: MsgFocus::Table,
            msg_scroll: 0,
            detail_tab: 0,
            detail_scroll: 0,
            sessions: Vec::new(),
            session_counts: std::collections::HashMap::new(),
            filtered_sessions: Vec::new(),
            selected_session_idx: 0,
            selected_session: None,
            session_search: TextInput::default(),
            show_errors_only: false,
            sess_focus: SessFocus::Table,
            sess_scroll: 0,
            log_scroll: 0,
        };
        app.refresh_messages();
        app.refresh_sessions();
        app
    }

    fn record_hit(&mut self, layer: u32, x: i32, y: i32, w: i32, h: i32, action: HitAction) {
        if w > 0 && h > 0 {
            self.hit_regions.push(HitRegion { x, y, w, h, layer, action });
        }
    }

    // ---------- Data refresh ----------

    fn refresh_messages(&mut self) {
        self.messages = self.state.db.tui_messages(MSG_LIMIT).unwrap_or_default();
        self.apply_message_filter();
    }

    fn apply_message_filter(&mut self) {
        let needle = self.msg_search.value.to_lowercase();
        self.filtered_messages = if self.msg_search.value.trim().is_empty() {
            self.messages.clone()
        } else {
            self.messages
                .iter()
                .filter(|m| {
                    m.from.as_deref().map(|s| s.to_lowercase().contains(&needle)).unwrap_or(false)
                        || m.to.as_deref().map(|s| s.to_lowercase().contains(&needle)).unwrap_or(false)
                        || m.subject.as_deref().map(|s| s.to_lowercase().contains(&needle)).unwrap_or(false)
                })
                .cloned()
                .collect()
        };
        if self.filtered_messages.is_empty() {
            self.selected_msg_idx = 0;
            self.selected_message = None;
            self.detail_scroll = 0;
        } else {
            if self.selected_msg_idx >= self.filtered_messages.len() {
                self.selected_msg_idx = self.filtered_messages.len() - 1;
            }
            self.selected_message = Some(self.filtered_messages[self.selected_msg_idx].clone());
        }
    }

    fn refresh_sessions(&mut self) {
        self.sessions = self.state.db.tui_sessions(SESSION_LIMIT).unwrap_or_default();
        self.session_counts.clear();
        for s in &self.sessions {
            let count = self.state.db.message_count_for_session(s.id).unwrap_or(0);
            self.session_counts.insert(s.id, count);
        }
        self.apply_session_filter();
    }

    fn apply_session_filter(&mut self) {
        let needle = self.session_search.value.to_lowercase();
        self.filtered_sessions = self
            .sessions
            .iter()
            .filter(|s| {
                if self.show_errors_only && !s.session_error.as_deref().map(|e| !e.is_empty()).unwrap_or(false) {
                    return false;
                }
                if self.session_search.value.trim().is_empty() {
                    return true;
                }
                s.client_address.as_deref().map(|v| v.to_lowercase().contains(&needle)).unwrap_or(false)
                    || s.client_name.as_deref().map(|v| v.to_lowercase().contains(&needle)).unwrap_or(false)
            })
            .cloned()
            .collect();
        if self.filtered_sessions.is_empty() {
            self.selected_session_idx = 0;
            self.selected_session = None;
            self.log_scroll = 0;
        } else {
            if self.selected_session_idx >= self.filtered_sessions.len() {
                self.selected_session_idx = self.filtered_sessions.len() - 1;
            }
            self.selected_session = Some(self.filtered_sessions[self.selected_session_idx].clone());
        }
    }

    fn refresh_current_tab(&mut self) {
        if self.tab == 0 {
            self.refresh_messages();
        } else {
            self.refresh_sessions();
        }
    }

    // ---------- Rendering ----------

    fn render(&mut self, width: i32, height: i32) -> Canvas {
        self.hit_regions.clear();
        let mut c = Canvas::new(width.max(20), height.max(8));
        c.clear(ATTR_NORMAL);
        let w = c.width;
        let h = c.height;
        self.draw_tab_frame(&mut c);
        let content_x = 1;
        let content_y = 1;
        let content_w = (w - 2).max(10);
        let content_h = (h - 3).max(4);
        if self.tab == 0 {
            self.draw_messages_tab(&mut c, content_x, content_y, content_w, content_h);
        } else {
            self.draw_sessions_tab(&mut c, content_x, content_y, content_w, content_h);
        }
        self.draw_status_bar(&mut c);
        // Render modals in stack order so later dialogs appear on top.
        let mut modals = std::mem::take(&mut self.modals);
        for (i, modal) in modals.iter_mut().enumerate() {
            let layer = (i + 1) as u32;
            let mut tmp = modal.clone();
            self.draw_modal(&mut c, &mut tmp, layer);
            *modal = tmp;
        }
        self.modals = modals;
        c
    }

    fn draw_tab_frame(&mut self, c: &mut Canvas) {
        let w = c.width;
        let h = c.height;
        let title_bg = ATTR_BORDER;
        c.fill_rect(0, 0, w, 1, '─', title_bg);
        c.set(0, 0, '┌', ATTR_BORDER);
        c.set(w - 1, 0, '┐', ATTR_BORDER);
        // Tab labels.
        let tabs = [("Messages", 0usize), ("Sessions", 1usize)];
        let mut x = 1i32;
        for (label, idx) in tabs {
            let starts = format!("─ {label} ─");
            let attr = if self.tab == idx { ATTR_TAB_SELECTED } else { ATTR_NORMAL };
            c.put_max(x, 0, &starts, attr, w - 1 - x);
            let ww = starts.chars().count() as i32;
            self.record_hit(0, x, 0, ww, 1, HitAction::Tab(idx));
            x += ww;
            if idx == 0 {
                c.put_max(x, 0, "┬", ATTR_BORDER, 1);
                x += 1;
            }
        }
        // Side and bottom borders.
        for y in 1..(h - 1).max(2) {
            c.set(0, y, '│', ATTR_BORDER);
            c.set(w - 1, y, '│', ATTR_BORDER);
        }
        if h >= 3 {
            c.hline(1, h - 2, w - 2, '─', ATTR_BORDER);
            c.set(0, h - 2, '└', ATTR_BORDER);
            c.set(w - 1, h - 2, '┘', ATTR_BORDER);
        }
    }

    fn draw_status_bar(&mut self, c: &mut Canvas) {
        let w = c.width;
        let y = c.height - 1;
        c.fill_rect(0, y, w, 1, ' ', ATTR_STATUS);
        let status = format!(" F1 Help │ F5 Refresh │ F9 Settings │ F10 Quit │ smtp4dev {INFO_VERSION}");
        c.put_max(0, y, &status, ATTR_STATUS, w);
    }

    fn draw_table_header_and_rows(&mut self, c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, headers: &str, rows: Vec<(String, HitAction)>, selected: usize, scroll: usize, focus: bool, layer: u32) {
        if h <= 0 {
            return;
        }
        c.fill_rect(x, y, w, 1, ' ', ATTR_TABLE_HEADER);
        c.put_max(x, y, headers, ATTR_TABLE_HEADER, w);
        let visible = (h - 1).max(0) as usize;
        // Keep selected row visible.
        let mut top = scroll;
        if selected < top {
            top = selected;
        }
        if visible > 0 && selected >= top + visible {
            top = selected + 1 - visible;
        }
        for i in 0..visible {
            let idx = top + i;
            let sy = y + 1 + i as i32;
            let (text, action) = if let Some(r) = rows.get(idx) {
                (r.0.clone(), Some(r.1.clone()))
            } else {
                (String::new(), None)
            };
            let attr = if idx == selected && !text.is_empty() {
                if focus { ATTR_FOCUS } else { ATTR_SELECTED }
            } else {
                ATTR_NORMAL
            };
            c.fill_rect(x, sy, w, 1, ' ', attr);
            c.put_max(x, sy, &text, attr, w);
            if let Some(a) = action {
                self.record_hit(layer, x, sy, w, 1, a);
            }
        }
    }

    fn draw_messages_tab(&mut self, c: &mut Canvas, cx: i32, cy: i32, cw: i32, ch: i32) {
        c.put_max(cx, cy, &format!("Messages: {}/{}", self.filtered_messages.len(), self.messages.len()), ATTR_NORMAL, cw);
        let left_w = ((cw * 40) / 100).max(24).min(cw.saturating_sub(1));
        let table_h = (ch - 4).max(2);
        let table_top = cy + 1;
        // Header row + rows.
        let headers = format!("{:<2}{:<16} {:<20} {}", " ", "Date", "From", "Subject");
        let rows: Vec<(String, HitAction)> = self
            .filtered_messages
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let line = format!(
                    "{:<2}{:<16} {:<20} {}",
                    if m.is_unread { "*" } else { " " },
                    format_date(m.received_date),
                    truncate_chars(m.from.as_deref().unwrap_or(""), 20),
                    truncate_chars(m.subject.as_deref().unwrap_or(""), 35)
                );
                (line, HitAction::MsgRow(i))
            })
            .collect();
        let vis_rows = (table_h - 1).max(0) as usize;
        if !self.filtered_messages.is_empty() {
            if self.selected_msg_idx < self.msg_scroll { self.msg_scroll = self.selected_msg_idx; }
            if vis_rows > 0 && self.selected_msg_idx >= self.msg_scroll + vis_rows { self.msg_scroll = self.selected_msg_idx + 1 - vis_rows; }
        } else { self.msg_scroll = 0; }
        self.draw_table_header_and_rows(c, cx, table_top, left_w, table_h, &headers, rows, self.selected_msg_idx, self.msg_scroll, self.msg_focus == MsgFocus::Table, 0);
        // Search row.
        let search_y = cy + 1 + table_h;
        c.put_max(cx, search_y, "Search:", ATTR_NORMAL, 7);
        let search_w = (left_w - 8).max(4);
        let msg_search = self.msg_search.clone();
        draw_input(self, c, cx + 8, search_y, search_w, &msg_search, self.msg_focus == MsgFocus::Search, false, 0, HitAction::MsgSearch);
        // Buttons row.
        let btn_y = search_y + 1;
        draw_button(self, c, cx, btn_y, 10, "Delete", self.msg_focus == MsgFocus::Delete, 0, HitAction::MsgDelete);
        draw_button(self, c, cx + 11, btn_y, 14, "Delete All", self.msg_focus == MsgFocus::DeleteAll, 0, HitAction::MsgDeleteAll);
        draw_button(self, c, cx + 26, btn_y, 11, "Compose", self.msg_focus == MsgFocus::Compose, 0, HitAction::MsgCompose);

        // Details panel.
        let dx = cx + left_w + 1;
        let dw = (cx + cw - dx).max(10);
        let dy = cy + 1;
        let dh = (ch - 1).max(3);
        let tabs = ["Message", "Headers", "Parts", "Attachments", "Raw Source"];
        let mut tx = dx;
        for (i, label) in tabs.iter().enumerate() {
            let text = format!(" {label} ");
            let attr = if i == self.detail_tab { ATTR_TAB_SELECTED } else { ATTR_NORMAL };
            c.put_max(tx, dy, &text, attr, dx + dw - tx);
            let tw = text.chars().count() as i32;
            self.record_hit(0, tx, dy, tw, 1, HitAction::DetailTab(i));
            tx += tw;
            if i + 1 < tabs.len() && tx < dx + dw {
                c.put_max(tx, dy, "│", ATTR_BORDER, 1);
                tx += 1;
            }
        }
        let body_y = dy + 1;
        let body_h = (dh - 1).max(1);
        let body_area = (dx, body_y, dw, body_h);
        if let Some(msg) = &self.selected_message {
            let is_attachments = self.detail_tab == 3;
            let list_h = if is_attachments { (body_h - 1).max(0) } else { body_h };
            let lines = message_detail_lines(msg, self.detail_tab, dw.max(10) as usize);
            let max_scroll = (lines.len() as i32 - list_h).max(0);
            let scroll = (self.detail_scroll as i32).clamp(0, max_scroll) as usize;
            for i in 0..list_h.max(0) as usize {
                if let Some(line) = lines.get(scroll + i) {
                    c.put_max(dx, body_y + i as i32, line, ATTR_NORMAL, dw);
                }
            }
            if is_attachments && body_h >= 1 {
                draw_button(self, c, dx, body_y + body_h - 1, 16, "Save Selected", self.msg_focus == MsgFocus::Details, 0, HitAction::AttachmentSave);
            }
        } else if self.detail_tab == 1 && body_h > 0 {
            c.put_max(dx, body_y, &format!("{:<30} {}", "Header", "Value"), ATTR_TABLE_HEADER, dw);
        }
        let _ = body_area;
    }

    fn draw_sessions_tab(&mut self, c: &mut Canvas, cx: i32, cy: i32, cw: i32, ch: i32) {
        c.put_max(cx, cy, &format!("Sessions: {}/{}", self.filtered_sessions.len(), self.sessions.len()), ATTR_NORMAL, cw);
        let left_w = ((cw * 40) / 100).max(28).min(cw.saturating_sub(1));
        let table_h = (ch - 5).max(2);
        let table_top = cy + 1;
        let headers = format!("{:<5}{:<16} {:<20} {}", "", "Date", "Client", "Msgs");
        let rows: Vec<(String, HitAction)> = self
            .filtered_sessions
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let err = if s.session_error.as_deref().map(|e| !e.is_empty()).unwrap_or(false) { "[ERR]" } else { "" };
                let count = self.session_counts.get(&s.id).copied().unwrap_or(0);
                let line = format!(
                    "{:<5}{:<16} {:<20} {}",
                    err,
                    format_date(s.start_date),
                    truncate_chars(s.client_address.as_deref().unwrap_or(""), 20),
                    count
                );
                (line, HitAction::SessRow(i))
            })
            .collect();
        let vis_rows = (table_h - 1).max(0) as usize;
        if !self.filtered_sessions.is_empty() {
            if self.selected_session_idx < self.sess_scroll { self.sess_scroll = self.selected_session_idx; }
            if vis_rows > 0 && self.selected_session_idx >= self.sess_scroll + vis_rows { self.sess_scroll = self.selected_session_idx + 1 - vis_rows; }
        } else { self.sess_scroll = 0; }
        self.draw_table_header_and_rows(c, cx, table_top, left_w, table_h, &headers, rows, self.selected_session_idx, self.sess_scroll, self.sess_focus == SessFocus::Table, 0);
        let search_y = cy + 1 + table_h;
        c.put_max(cx, search_y, "Search:", ATTR_NORMAL, 7);
        let search_w = (left_w - 8 - 2 - 15).max(6);
        let session_search = self.session_search.clone();
        draw_input(self, c, cx + 8, search_y, search_w, &session_search, self.sess_focus == SessFocus::Search, false, 0, HitAction::SessSearch);
        let err_x = cx + 8 + search_w + 2;
        let err_label = format!("[{}] Errors Only", if self.show_errors_only { "X" } else { " " });
        let err_attr = if self.sess_focus == SessFocus::ErrorsOnly { ATTR_FOCUS } else { ATTR_NORMAL };
        c.fill_rect(err_x, search_y, 15, 1, ' ', err_attr);
        c.put_max(err_x, search_y, &err_label, err_attr, 15);
        self.record_hit(0, err_x, search_y, 15, 1, HitAction::SessErrors);
        let btn_y = search_y + 1;
        draw_button(self, c, cx, btn_y, 10, "Delete", self.sess_focus == SessFocus::Delete, 0, HitAction::SessDelete);
        draw_button(self, c, cx + 11, btn_y, 14, "Delete All", self.sess_focus == SessFocus::DeleteAll, 0, HitAction::SessDeleteAll);

        // Log panel on right.
        let dx = cx + left_w + 1;
        let dw = (cx + cw - dx).max(10);
        let dy = cy + 1;
        let dh = (ch - 1).max(3);
        if let Some(sess) = &self.selected_session {
            let lines = session_log_lines(sess, self.session_counts.get(&sess.id).copied().unwrap_or(0));
            let max_scroll = (lines.len() as i32 - dh).max(0);
            let scroll = (self.log_scroll as i32).clamp(0, max_scroll) as usize;
            for i in 0..dh.max(0) as usize {
                if let Some(line) = lines.get(scroll + i) {
                    c.put_max(dx, dy + i as i32, line, ATTR_NORMAL, dw);
                }
            }
        }
    }

    // ---------- Modal rendering ----------

    fn draw_modal(&mut self, c: &mut Canvas, modal: &mut Modal, layer: u32) {
        match modal {
            Modal::Help => {
                let lines = vec![
                    "Keyboard Shortcuts:".to_string(),
                    String::new(),
                    "F1  - Show this help".into(),
                    "F5  - Refresh current tab".into(),
                    "F9  - Open settings".into(),
                    "F10 - Quit application".into(),
                    String::new(),
                    "Tab - Switch between tabs".into(),
                    "Arrow keys - Navigate lists".into(),
                    "Enter - View details".into(),
                ];
                let mb = MessageBoxState::info("Help", lines, MessageAction::None);
                self.draw_message_box(c, &mb, layer);
            }
            Modal::MessageBox(mb) => self.draw_message_box(c, mb, layer),
            Modal::Compose(st) => self.draw_compose(c, st, layer),
            Modal::Settings(st) => self.draw_settings(c, st, layer),
            Modal::Users(st) => self.draw_users(c, st, layer),
            Modal::AddUser(st) => self.draw_add_user(c, st, layer),
            Modal::Mailboxes(st) => self.draw_mailboxes(c, st, layer),
            Modal::AddMailbox(st) => self.draw_add_mailbox(c, st, layer),
        }
    }

    fn draw_message_box(&mut self, c: &mut Canvas, mb: &MessageBoxState, layer: u32) {
        let sw = c.width;
        let sh = c.height;
        let max_text_w = (sw - 8).max(20);
        let mut wrapped = Vec::new();
        for line in &mb.lines {
            if line.is_empty() {
                wrapped.push(String::new());
            } else {
                for wl in wrap_text(line, max_text_w as usize, false) {
                    wrapped.push(wl);
                }
            }
        }
        let content_w = wrapped.iter().map(|l| l.chars().count()).max().unwrap_or(0).max(mb.title.chars().count() + 2);
        let bw = ((content_w + 8).max(50) as i32).min(sw as i32).max(20);
        let bh = (wrapped.len() as i32 + 5).min(sh as i32).max(5);
        let bx = (sw as i32 - bw) / 2;
        let by = (sh as i32 - bh) / 2;
        c.fill_rect(bx, by, bw, bh, ' ', ATTR_DIALOG);
        c.draw_box(bx, by, bw, bh, Some(&mb.title), ATTR_DIALOG);
        let inner_x = bx + 1;
        let max_inner_w = (bw - 2).max(1);
        for (i, line) in wrapped.iter().enumerate() {
            let y = by + 1 + i as i32;
            if y < by + bh - 2 {
                let lw = line.chars().count() as i32;
                let lx = inner_x + ((max_inner_w - lw) / 2).max(1);
                c.put_max(lx, y, line, ATTR_DIALOG, max_inner_w);
            }
        }
        self.draw_modal_buttons(c, bx, by + bh - 2, bw, bx + 1, by + bh - 2, &mb.buttons, mb.focus, layer, |i| HitAction::MessageBoxButton(i), |_| true);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_modal_buttons<F, V>(&mut self, c: &mut Canvas, box_x: i32, y: i32, box_w: i32, _text_x: i32, _text_y: i32, buttons: &[String], focus: usize, layer: u32, action: F, visible: V)
    where
        F: Fn(usize) -> HitAction,
        V: Fn(usize) -> bool,
    {
        let widths: Vec<i32> = buttons.iter().map(|b| b.chars().count() as i32 + 6).collect();
        let gap = 2;
        let total: i32 = widths.iter().sum::<i32>() + gap * (buttons.len().saturating_sub(1)) as i32;
        let mut x = box_x + ((box_w - total) / 2).max(1);
        for (i, label) in buttons.iter().enumerate() {
            if !visible(i) {
                continue;
            }
            let bw = widths[i];
            draw_button(self, c, x, y, bw, label, focus == i, layer, action(i));
            x += bw + gap;
        }
    }

    fn draw_compose(&mut self, c: &mut Canvas, st: &mut ComposeState, layer: u32) {
        let sw = c.width;
        let sh = c.height;
        let bw = sw.min(80);
        let bh = sh.min(25);
        let bx = (sw - bw) / 2;
        let by = (sh - bh) / 2;
        c.fill_rect(bx, by, bw, bh, ' ', ATTR_DIALOG);
        c.draw_box(bx, by, bw, bh, Some("Compose Message"), ATTR_DIALOG);
        let field_x = bx + 8;
        let field_w = (bw - 10).max(5);
        let labels = ["From:", "To:", "Subject:"];
        let rows = [by + 1, by + 3, by + 5];
        for i in 0..3 {
            c.put_max(bx + 1, rows[i], labels[i], ATTR_DIALOG, 7);
            let input = match i {
                0 => &st.from,
                1 => &st.to,
                _ => &st.subject,
            };
            draw_input(self, c, field_x, rows[i], field_w, input, st.focus == i, false, layer, HitAction::ComposeField(i));
        }
        let body_y = by + 7;
        let body_h = (bh - 10).max(2);
        c.put_max(bx + 1, body_y, "Body:", ATTR_DIALOG, 7);
        // Body text area
        c.fill_rect(field_x, body_y, field_w, body_h, ' ', ATTR_NORMAL);
        let h_visible = body_h as usize;
        if st.body.row < st.body_scroll {
            st.body_scroll = st.body.row;
        } else if st.body.row >= st.body_scroll + h_visible {
            st.body_scroll = st.body.row + 1 - h_visible;
        }
        for i in 0..h_visible {
            if let Some(line) = st.body.lines.get(st.body_scroll + i) {
                c.put_max(field_x, body_y + i as i32, line, ATTR_NORMAL, field_w);
            }
        }
        if st.focus == 3 {
            let cy = st.body.row.saturating_sub(st.body_scroll) as i32;
            if cy < body_h {
                let line = st.body.lines.get(st.body.row).cloned().unwrap_or_default();
                let col = st.body.col.min(line.chars().count()) as i32;
                let ch = line.chars().nth(col as usize).unwrap_or(' ');
                if col < field_w {
                    c.set(field_x + col, body_y + cy, ch, ATTR_FOCUS);
                }
            }
        }
        st.body_area = (field_x, body_y, field_w, body_h);
        st.ensure_body_cursor_visible();
        self.record_hit(layer, field_x, body_y, field_w, body_h, HitAction::ComposeField(3));
        // Buttons
        let btn_y = by + bh - 2;
        let buttons = ["Send", "Cancel"];
        let widths = [8i32, 10i32];
        let total = widths[0] + 2 + widths[1];
        let mut x = bx + (bw - total) / 2;
        for i in 0..2 {
            draw_button(self, c, x, btn_y, widths[i], buttons[i], st.focus == 4 + i, layer, HitAction::ComposeButton(i));
            x += widths[i] + 2;
        }
    }

    fn draw_settings(&mut self, c: &mut Canvas, st: &mut SettingsState, layer: u32) {
        let sw = c.width;
        let sh = c.height;
        let bw = sw.min(100);
        let bh = sh.min(40);
        let bx = (sw - bw) / 2;
        let by = (sh - bh) / 2;
        c.fill_rect(bx, by, bw, bh, ' ', ATTR_DIALOG);
        c.draw_box(bx, by, bw, bh, Some("Settings"), ATTR_DIALOG);
        let sx = bx + 1;
        let sy = by + 1;
        let vw = (bw - 2).max(1);
        let vh = (bh - 4).max(1);
        let btn_row = by + bh - 2;
        c.fill_rect(sx, sy, vw, vh, ' ', ATTR_NORMAL);
        let scroll = st.scroll;
        let row_to_y = |row: i32| -> Option<i32> { if row >= scroll && row < scroll + vh { Some(sy + (row - scroll)) } else { None } };
        // Section headings.
        let sections = [
            (0, "═══ SMTP Server Settings ═══"),
            (8, "═══ IMAP/POP3 Settings ═══"),
            (12, "═══ TLS/Security Settings ═══"),
            (18, "═══ Authentication Settings ═══"),
            (23, "═══ Storage Settings ═══"),
            (28, "═══ Message Processing Settings ═══"),
            (34, "═══ Relay Settings ═══"),
        ];
        for (row, text) in sections {
            if let Some(y) = row_to_y(row) {
                c.put_max(sx + 1, y, text, ATTR_DIALOG, vw.saturating_sub(2));
            }
        }
        for (idx, ctrl) in SETTINGS_ORDER.iter().copied().enumerate() {
            if matches!(ctrl, SetCtrl::BtnUsers | SetCtrl::BtnMailboxes | SetCtrl::BtnSave | SetCtrl::BtnCancel) {
                continue;
            }
            let row = settings_row(ctrl);
            let Some(y) = row_to_y(row) else { continue; };
            let focused = st.focus == idx;
            if let Some(text_input) = st.text_input(ctrl) {
                c.put_max(sx + 3, y, settings_label(ctrl), ATTR_DIALOG, 26);
                let fw = settings_field_width(ctrl).min(vw - 30);
                if fw > 0 {
                    let secret = matches!(ctrl, SetCtrl::TlsPassword | SetCtrl::RelayPass);
                    draw_input(self, c, sx + 30, y, fw, text_input, focused, secret, layer, HitAction::SettingsControl(idx));
                }
            } else if let Some(checked) = st.checkbox(ctrl) {
                let label = format!("[{}] {}", if checked { "X" } else { " " }, settings_label(ctrl));
                let attr = if focused { ATTR_FOCUS } else { ATTR_DIALOG };
                c.fill_rect(sx + 3, y, (vw - 4).max(1), 1, ' ', ATTR_NORMAL);
                c.put_max(sx + 3, y, &label, attr, vw.saturating_sub(4));
                self.record_hit(layer, sx + 3, y, label.chars().count() as i32, 1, HitAction::SettingsControl(idx));
            } else if matches!(ctrl, SetCtrl::TlsMode | SetCtrl::RelayTls) {
                c.put_max(sx + 3, y, settings_label(ctrl), ATTR_DIALOG, 26);
                let value = format!("[ {} ]", st.combo_value(ctrl));
                let attr = if focused { ATTR_FOCUS } else { ATTR_NORMAL };
                let fw = 22.min(vw - 30);
                if fw > 0 {
                    c.fill_rect(sx + 30, y, fw, 1, ' ', attr);
                    c.put_max(sx + 30, y, &value, attr, fw);
                    self.record_hit(layer, sx + 30, y, fw, 1, HitAction::SettingsControl(idx));
                }
            }
            let _ = row;
        }
        // Bottom buttons.
        let btn_specs: [(usize, SetCtrl, &str, i32, i32); 4] = [
            (28, SetCtrl::BtnUsers, "Manage Users", 2, 16),
            (29, SetCtrl::BtnMailboxes, "Manage Mailboxes", 20, 20),
            (30, SetCtrl::BtnSave, "Save", 45, 8),
            (31, SetCtrl::BtnCancel, "Cancel", 55, 10),
        ];
        for (idx, _ctrl, label, rel_x, width) in btn_specs {
            let x = bx + rel_x;
            if x + width > bx + bw - 1 {
                continue;
            }
            let focused = st.focus == idx;
            draw_button(self, c, x, btn_row, width, label, focused, layer, HitAction::SettingsControl(idx));
        }
        // Combo popup on top.
        if let Some(popup) = &st.combo_popup {
            let ctrl = SETTINGS_ORDER[popup.control.min(31)];
            let row = settings_row(ctrl);
            if let Some(py) = row_to_y(row) {
                let px = sx + 30;
                let pw = 26.min((sx + vw - px).max(10));
                let ph = (popup.options.len() as i32 + 2).min(bh - 1);
                let mut py2 = py + 1;
                if py2 + ph > by + bh - 2 {
                    py2 = (py - ph).max(by + 1);
                }
                c.fill_rect(px, py2, pw, ph, ' ', ATTR_DIALOG);
                c.draw_box(px, py2, pw, ph, None, ATTR_DIALOG);
                for (i, opt) in popup.options.iter().enumerate() {
                    let oy = py2 + 1 + i as i32;
                    if oy >= py2 + ph - 1 {
                        break;
                    }
                    let attr = if i == popup.selected { ATTR_FOCUS } else { ATTR_DIALOG };
                    c.fill_rect(px + 1, oy, pw - 2, 1, ' ', attr);
                    c.put_max(px + 2, oy, opt, attr, pw - 3);
                    self.record_hit(layer, px + 1, oy, pw - 2, 1, HitAction::ComboOption(i));
                }
            }
        }
    }

    fn draw_users(&mut self, c: &mut Canvas, st: &mut UsersState, layer: u32) {
        let sw = c.width;
        let sh = c.height;
        let bw = sw.min(60);
        let bh = sh.min(20);
        let bx = (sw - bw) / 2;
        let by = (sh - bh) / 2;
        c.fill_rect(bx, by, bw, bh, ' ', ATTR_DIALOG);
        c.draw_box(bx, by, bw, bh, Some("Manage Users"), ATTR_DIALOG);
        let list_x = bx + 2;
        let list_y = by + 2;
        let list_w = (bw - 4).max(1);
        let list_h = (bh - 7).max(1);
        c.fill_rect(list_x, list_y, list_w, list_h, ' ', ATTR_NORMAL);
        let visible = list_h as usize;
        if st.index < st.scroll {
            st.scroll = st.index;
        } else if st.index >= st.scroll + visible {
            st.scroll = st.index + 1 - visible;
        }
        for i in 0..visible {
            let idx = st.scroll + i;
            if let Some(item) = st.items.get(idx) {
                let y = list_y + i as i32;
                let attr = if idx == st.index {
                    if st.focus == 0 { ATTR_FOCUS } else { ATTR_SELECTED }
                } else {
                    ATTR_NORMAL
                };
                c.fill_rect(list_x, y, list_w, 1, ' ', attr);
                c.put_max(list_x, y, item, attr, list_w);
                self.record_hit(layer, list_x, y, list_w, 1, HitAction::UsersRow(idx));
            }
        }
        self.draw_button_row(c, bx + 2, by + bh - 5, &[("Add User", 12), ("Remove", 10)], st.focus, 1, layer, |i| HitAction::UsersButton(i));
        draw_button(self, c, bx + (bw - 9) / 2, by + bh - 3, 9, "Close", st.focus == 3, layer, HitAction::UsersButton(2));
    }

    fn draw_mailboxes(&mut self, c: &mut Canvas, st: &mut MailboxesState, layer: u32) {
        let sw = c.width;
        let sh = c.height;
        let bw = sw.min(60);
        let bh = sh.min(20);
        let bx = (sw - bw) / 2;
        let by = (sh - bh) / 2;
        c.fill_rect(bx, by, bw, bh, ' ', ATTR_DIALOG);
        c.draw_box(bx, by, bw, bh, Some("Manage Mailboxes"), ATTR_DIALOG);
        let list_x = bx + 2;
        let list_y = by + 2;
        let list_w = (bw - 4).max(1);
        let list_h = (bh - 7).max(1);
        c.fill_rect(list_x, list_y, list_w, list_h, ' ', ATTR_NORMAL);
        let visible = list_h as usize;
        if st.index < st.scroll {
            st.scroll = st.index;
        } else if st.index >= st.scroll + visible {
            st.scroll = st.index + 1 - visible;
        }
        for i in 0..visible {
            let idx = st.scroll + i;
            if let Some(item) = st.items.get(idx) {
                let y = list_y + i as i32;
                let attr = if idx == st.index {
                    if st.focus == 0 { ATTR_FOCUS } else { ATTR_SELECTED }
                } else {
                    ATTR_NORMAL
                };
                c.fill_rect(list_x, y, list_w, 1, ' ', attr);
                c.put_max(list_x, y, item, attr, list_w);
                self.record_hit(layer, list_x, y, list_w, 1, HitAction::MailboxesRow(idx));
            }
        }
        self.draw_button_row(c, bx + 2, by + bh - 5, &[("Add Mailbox", 15), ("Remove", 10)], st.focus, 1, layer, |i| HitAction::MailboxesButton(i));
        draw_button(self, c, bx + (bw - 9) / 2, by + bh - 3, 9, "Close", st.focus == 3, layer, HitAction::MailboxesButton(2));
    }

    fn draw_button_row<F>(&mut self, c: &mut Canvas, x: i32, y: i32, buttons: &[(&str, i32)], focus: usize, first_index: usize, layer: u32, action: F)
    where
        F: Fn(usize) -> HitAction,
    {
        let mut bx = x;
        for (i, (label, width)) in buttons.iter().enumerate() {
            draw_button(self, c, bx, y, *width, label, focus == first_index + i, layer, action(i));
            bx += *width + 2;
        }
    }

    fn draw_add_user(&mut self, c: &mut Canvas, st: &mut AddUserState, layer: u32) {
        let sw = c.width;
        let sh = c.height;
        let bw = sw.min(50);
        let bh = sh.min(10);
        let bx = (sw - bw) / 2;
        let by = (sh - bh) / 2;
        c.fill_rect(bx, by, bw, bh, ' ', ATTR_DIALOG);
        c.draw_box(bx, by, bw, bh, Some("Add User"), ATTR_DIALOG);
        c.put_max(bx + 1, by + 1, "Username:", ATTR_DIALOG, 13);
        c.put_max(bx + 1, by + 3, "Password:", ATTR_DIALOG, 13);
        let fw = (bw - 17).max(5);
        draw_input(self, c, bx + 15, by + 1, fw, &st.username, st.focus == 0, false, layer, HitAction::AddUserField(0));
        draw_input(self, c, bx + 15, by + 3, fw, &st.password, st.focus == 1, true, layer, HitAction::AddUserField(1));
        let btn_y = by + bh - 2;
        let total = 8 + 2 + 10;
        let mut x = bx + (bw - total) / 2;
        draw_button(self, c, x, btn_y, 8, "OK", st.focus == 2, layer, HitAction::AddUserButton(0));
        x += 10;
        draw_button(self, c, x, btn_y, 10, "Cancel", st.focus == 3, layer, HitAction::AddUserButton(1));
    }

    fn draw_add_mailbox(&mut self, c: &mut Canvas, st: &mut AddMailboxState, layer: u32) {
        let sw = c.width;
        let sh = c.height;
        let bw = sw.min(55);
        let bh = sh.min(10);
        let bx = (sw - bw) / 2;
        let by = (sh - bh) / 2;
        c.fill_rect(bx, by, bw, bh, ' ', ATTR_DIALOG);
        c.draw_box(bx, by, bw, bh, Some("Add Mailbox"), ATTR_DIALOG);
        c.put_max(bx + 1, by + 1, "Mailbox Name:", ATTR_DIALOG, 18);
        c.put_max(bx + 1, by + 3, "Recipient Pattern:", ATTR_DIALOG, 18);
        let fw = (bw - 22).max(5);
        draw_input(self, c, bx + 20, by + 1, fw, &st.name, st.focus == 0, false, layer, HitAction::AddMailboxField(0));
        draw_input(self, c, bx + 20, by + 3, fw, &st.pattern, st.focus == 1, false, layer, HitAction::AddMailboxField(1));
        let btn_y = by + bh - 2;
        let total = 8 + 2 + 10;
        let mut x = bx + (bw - total) / 2;
        draw_button(self, c, x, btn_y, 8, "OK", st.focus == 2, layer, HitAction::AddMailboxButton(0));
        x += 10;
        draw_button(self, c, x, btn_y, 10, "Cancel", st.focus == 3, layer, HitAction::AddMailboxButton(1));
    }

    // ---------- Input handling ----------

    async fn handle_input(&mut self, input: UiInput) {
        if let UiInput::Key(KeyEvent::Resize) = input {
            return;
        }
        if self.modals.is_empty() {
            self.handle_main_input(input).await;
            return;
        }
        let mut modal = self.modals.pop().unwrap();
        let outcome = self.process_modal(&mut modal, input).await;
        if outcome.keep {
            self.modals.push(modal);
        }
        for m in outcome.push {
            self.modals.push(m);
        }
    }

    async fn handle_main_input(&mut self, input: UiInput) {
        match input {
            UiInput::Key(key) => self.handle_main_key(key).await,
            UiInput::Click(action) => self.handle_main_action(action).await,
            UiInput::Scroll(delta) => {
                if self.tab == 0 {
                    if self.msg_focus == MsgFocus::Details {
                        self.detail_scroll = (self.detail_scroll as i32 + delta * 3).max(0) as usize;
                    } else {
                        self.move_message_selection(-(delta * 3));
                    }
                } else if self.sess_focus == SessFocus::Log {
                    self.log_scroll = (self.log_scroll as i32 + delta * 3).max(0) as usize;
                } else {
                    self.move_session_selection(-(delta * 3));
                }
            }
        }
    }

    async fn handle_main_key(&mut self, key: KeyEvent) {
        match &key {
            KeyEvent::F(1) => {
                self.modals.push(Modal::Help);
                return;
            }
            KeyEvent::F(5) => {
                self.refresh_current_tab();
                return;
            }
            KeyEvent::F(9) => {
                let (server, relay) = {
                    let s = self.state.settings.read().await;
                    (s.server.clone(), s.relay.clone())
                };
                self.modals.push(Modal::Settings(SettingsState::from_options(&server, &relay)));
                return;
            }
            KeyEvent::F(10) => {
                self.quit = true;
                return;
            }
            KeyEvent::CtrlTab { shift } => {
                self.tab = if *shift { (self.tab + 1) % 2 } else { (self.tab + 1) % 2 };
                return;
            }
            _ => {}
        }
        if self.tab == 0 {
            self.handle_messages_key(key).await;
        } else {
            self.handle_sessions_key(key).await;
        }
    }

    async fn handle_messages_key(&mut self, key: KeyEvent) {
        match key {
            KeyEvent::Tab => {
                self.msg_focus = match self.msg_focus {
                    MsgFocus::Table => MsgFocus::Search,
                    MsgFocus::Search => MsgFocus::Delete,
                    MsgFocus::Delete => MsgFocus::DeleteAll,
                    MsgFocus::DeleteAll => MsgFocus::Compose,
                    MsgFocus::Compose => MsgFocus::Details,
                    MsgFocus::Details => MsgFocus::Table,
                };
            }
            KeyEvent::BackTab => {
                self.msg_focus = match self.msg_focus {
                    MsgFocus::Table => MsgFocus::Details,
                    MsgFocus::Search => MsgFocus::Table,
                    MsgFocus::Delete => MsgFocus::Search,
                    MsgFocus::DeleteAll => MsgFocus::Delete,
                    MsgFocus::Compose => MsgFocus::DeleteAll,
                    MsgFocus::Details => MsgFocus::Compose,
                };
            }
            _ => match self.msg_focus {
                MsgFocus::Table => match key {
                    KeyEvent::Up => self.move_message_selection(-1),
                    KeyEvent::Down => self.move_message_selection(1),
                    KeyEvent::PageUp => self.move_message_selection(-10),
                    KeyEvent::PageDown => self.move_message_selection(10),
                    KeyEvent::Home => self.select_message_index(0),
                    KeyEvent::End => {
                        if !self.filtered_messages.is_empty() {
                            self.select_message_index(self.filtered_messages.len() - 1);
                        }
                    }
                    KeyEvent::Delete | KeyEvent::Backspace => self.confirm_delete_message(),
                    KeyEvent::Enter => self.msg_focus = MsgFocus::Details,
                    _ => {}
                },
                MsgFocus::Search => match key {
                    KeyEvent::Enter => self.msg_focus = MsgFocus::Table,
                    KeyEvent::Up | KeyEvent::Down => {}
                    other => {
                        if self.msg_search.handle_key(&other) {
                            self.apply_message_filter();
                        }
                    }
                },
                MsgFocus::Delete => match key {
                    KeyEvent::Enter | KeyEvent::Char(' ') => self.confirm_delete_message(),
                    _ => {}
                },
                MsgFocus::DeleteAll => match key {
                    KeyEvent::Enter | KeyEvent::Char(' ') => self.confirm_delete_all_messages(),
                    _ => {}
                },
                MsgFocus::Compose => match key {
                    KeyEvent::Enter | KeyEvent::Char(' ') => self.modals.push(Modal::Compose(ComposeState::new())),
                    _ => {}
                },
                MsgFocus::Details => match key {
                    KeyEvent::Left => {
                        self.detail_tab = (self.detail_tab + 4) % 5;
                        self.detail_scroll = 0;
                    }
                    KeyEvent::Right => {
                        self.detail_tab = (self.detail_tab + 1) % 5;
                        self.detail_scroll = 0;
                    }
                    KeyEvent::Up => self.detail_scroll = self.detail_scroll.saturating_sub(1),
                    KeyEvent::Down => self.detail_scroll = self.detail_scroll.saturating_add(1),
                    KeyEvent::PageUp => self.detail_scroll = self.detail_scroll.saturating_sub(10),
                    KeyEvent::PageDown => self.detail_scroll = self.detail_scroll.saturating_add(10),
                    KeyEvent::Home => self.detail_scroll = 0,
                    KeyEvent::Char('s') | KeyEvent::Char('S') if self.detail_tab == 3 => self.show_save_attachment(),
                    _ => {}
                },
            },
        }
    }

    async fn handle_sessions_key(&mut self, key: KeyEvent) {
        match key {
            KeyEvent::Tab => {
                self.sess_focus = match self.sess_focus {
                    SessFocus::Table => SessFocus::Search,
                    SessFocus::Search => SessFocus::ErrorsOnly,
                    SessFocus::ErrorsOnly => SessFocus::Delete,
                    SessFocus::Delete => SessFocus::DeleteAll,
                    SessFocus::DeleteAll => SessFocus::Log,
                    SessFocus::Log => SessFocus::Table,
                };
            }
            KeyEvent::BackTab => {
                self.sess_focus = match self.sess_focus {
                    SessFocus::Table => SessFocus::Log,
                    SessFocus::Search => SessFocus::Table,
                    SessFocus::ErrorsOnly => SessFocus::Search,
                    SessFocus::Delete => SessFocus::ErrorsOnly,
                    SessFocus::DeleteAll => SessFocus::Delete,
                    SessFocus::Log => SessFocus::DeleteAll,
                };
            }
            _ => match self.sess_focus {
                SessFocus::Table => match key {
                    KeyEvent::Up => self.move_session_selection(-1),
                    KeyEvent::Down => self.move_session_selection(1),
                    KeyEvent::PageUp => self.move_session_selection(-10),
                    KeyEvent::PageDown => self.move_session_selection(10),
                    KeyEvent::Home => self.select_session_index(0),
                    KeyEvent::End => {
                        if !self.filtered_sessions.is_empty() {
                            self.select_session_index(self.filtered_sessions.len() - 1);
                        }
                    }
                    KeyEvent::Delete | KeyEvent::Backspace => self.confirm_delete_session(),
                    KeyEvent::Enter => self.sess_focus = SessFocus::Log,
                    _ => {}
                },
                SessFocus::Search => match key {
                    KeyEvent::Enter => self.sess_focus = SessFocus::Table,
                    other => {
                        if self.session_search.handle_key(&other) {
                            self.apply_session_filter();
                        }
                    }
                },
                SessFocus::ErrorsOnly => match key {
                    KeyEvent::Enter | KeyEvent::Char(' ') => {
                        self.show_errors_only = !self.show_errors_only;
                        self.apply_session_filter();
                    }
                    _ => {}
                },
                SessFocus::Delete => match key {
                    KeyEvent::Enter | KeyEvent::Char(' ') => self.confirm_delete_session(),
                    _ => {}
                },
                SessFocus::DeleteAll => match key {
                    KeyEvent::Enter | KeyEvent::Char(' ') => self.confirm_delete_all_sessions(),
                    _ => {}
                },
                SessFocus::Log => match key {
                    KeyEvent::Up => self.log_scroll = self.log_scroll.saturating_sub(1),
                    KeyEvent::Down => self.log_scroll = self.log_scroll.saturating_add(1),
                    KeyEvent::PageUp => self.log_scroll = self.log_scroll.saturating_sub(10),
                    KeyEvent::PageDown => self.log_scroll = self.log_scroll.saturating_add(10),
                    KeyEvent::Home => self.log_scroll = 0,
                    _ => {}
                },
            },
        }
    }

    async fn handle_main_action(&mut self, action: HitAction) {
        match action {
            HitAction::Tab(i) => {
                self.tab = i.min(1);
            }
            HitAction::MsgRow(i) => {
                self.msg_focus = MsgFocus::Table;
                self.select_message_index(i);
            }
            HitAction::MsgSearch => {
                self.msg_focus = MsgFocus::Search;
            }
            HitAction::MsgDelete => {
                self.msg_focus = MsgFocus::Delete;
                self.confirm_delete_message();
            }
            HitAction::MsgDeleteAll => {
                self.msg_focus = MsgFocus::DeleteAll;
                self.confirm_delete_all_messages();
            }
            HitAction::MsgCompose => {
                self.msg_focus = MsgFocus::Compose;
                self.modals.push(Modal::Compose(ComposeState::new()));
            }
            HitAction::DetailTab(i) => {
                self.msg_focus = MsgFocus::Details;
                self.detail_tab = i.min(4);
                self.detail_scroll = 0;
            }
            HitAction::AttachmentSave => {
                self.msg_focus = MsgFocus::Details;
                self.show_save_attachment();
            }
            HitAction::SessRow(i) => {
                self.sess_focus = SessFocus::Table;
                self.select_session_index(i);
            }
            HitAction::SessSearch => {
                self.sess_focus = SessFocus::Search;
            }
            HitAction::SessErrors => {
                self.sess_focus = SessFocus::ErrorsOnly;
                self.show_errors_only = !self.show_errors_only;
                self.apply_session_filter();
            }
            HitAction::SessDelete => {
                self.sess_focus = SessFocus::Delete;
                self.confirm_delete_session();
            }
            HitAction::SessDeleteAll => {
                self.sess_focus = SessFocus::DeleteAll;
                self.confirm_delete_all_sessions();
            }
            _ => {}
        }
    }

    fn move_message_selection(&mut self, delta: i32) {
        if self.filtered_messages.is_empty() {
            return;
        }
        let new_idx = (self.selected_msg_idx as i32 + delta).clamp(0, self.filtered_messages.len() as i32 - 1) as usize;
        self.select_message_index(new_idx);
    }

    fn select_message_index(&mut self, idx: usize) {
        if idx < self.filtered_messages.len() {
            self.selected_msg_idx = idx;
            self.selected_message = Some(self.filtered_messages[idx].clone());
            self.detail_scroll = 0;
        }
    }

    fn move_session_selection(&mut self, delta: i32) {
        if self.filtered_sessions.is_empty() {
            return;
        }
        let new_idx = (self.selected_session_idx as i32 + delta).clamp(0, self.filtered_sessions.len() as i32 - 1) as usize;
        self.select_session_index(new_idx);
    }

    fn select_session_index(&mut self, idx: usize) {
        if idx < self.filtered_sessions.len() {
            self.selected_session_idx = idx;
            self.selected_session = Some(self.filtered_sessions[idx].clone());
            self.log_scroll = 0;
        }
    }

    fn confirm_delete_message(&mut self) {
        if let Some(msg) = &self.selected_message {
            let subject = msg.subject.clone().unwrap_or_default();
            let id = msg.id;
            self.modals.push(Modal::MessageBox(MessageBoxState::confirm(
                "Delete Message",
                format!("Delete message '{subject}'?"),
                MessageAction::DeleteMessage(id),
            )));
        }
    }

    fn confirm_delete_all_messages(&mut self) {
        self.modals.push(Modal::MessageBox(MessageBoxState::confirm(
            "Delete All Messages",
            "Delete ALL messages? This cannot be undone.".into(),
            MessageAction::DeleteAllMessages,
        )));
    }

    fn confirm_delete_session(&mut self) {
        if let Some(sess) = &self.selected_session {
            let client = sess.client_address.clone().unwrap_or_default();
            let id = sess.id;
            self.modals.push(Modal::MessageBox(MessageBoxState::confirm(
                "Delete Session",
                format!("Delete session from {client}?"),
                MessageAction::DeleteSession(id),
            )));
        }
    }

    fn confirm_delete_all_sessions(&mut self) {
        self.modals.push(Modal::MessageBox(MessageBoxState::confirm(
            "Delete All Sessions",
            "Delete ALL sessions? This cannot be undone.".into(),
            MessageAction::DeleteAllSessions,
        )));
    }

    fn show_save_attachment(&mut self) {
        self.modals.push(Modal::MessageBox(MessageBoxState::info(
            "Save Attachment",
            vec![
                "Attachment saving functionality requires access to the message repository.".into(),
                String::new(),
                "Currently only viewing is supported in TUI mode.".into(),
                "Please use the web UI to save attachments.".into(),
            ],
            MessageAction::SaveAttachment,
        )));
    }

    // ---------- Modal input ----------

    async fn process_modal(&mut self, modal: &mut Modal, input: UiInput) -> ModalOutcome {
        match modal {
            Modal::Help => match input {
                UiInput::Key(KeyEvent::Enter) | UiInput::Key(KeyEvent::Esc) => ModalOutcome::close(),
                UiInput::Click(HitAction::MessageBoxButton(_)) => ModalOutcome::close(),
                _ => ModalOutcome::keep(),
            },
            Modal::MessageBox(mb) => self.process_message_box(mb, input).await,
            Modal::Compose(st) => self.process_compose(st, input).await,
            Modal::Settings(st) => self.process_settings(st, input).await,
            Modal::Users(st) => self.process_users(st, input).await,
            Modal::AddUser(st) => self.process_add_user(st, input).await,
            Modal::Mailboxes(st) => self.process_mailboxes(st, input).await,
            Modal::AddMailbox(st) => self.process_add_mailbox(st, input).await,
        }
    }

    async fn finish_message_box(&mut self, mb: &MessageBoxState, choice: Option<usize>) -> ModalOutcome {
        let invoke = if mb.confirm { choice == Some(0) } else { true };
        if invoke {
            self.apply_message_action(mb.action.clone()).await;
        }
        ModalOutcome::close()
    }

    async fn apply_message_action(&mut self, action: MessageAction) {
        match action {
            MessageAction::None | MessageAction::SaveAttachment => {}
            MessageAction::DeleteMessage(id) => {
                if let Ok(Some(mb)) = self.state.db.delete_message(id) {
                    self.state.notify("messageschanged", vec![serde_json::json!(mb)]);
                }
                self.refresh_messages();
            }
            MessageAction::DeleteAllMessages => {
                let mailbox = self.state.db.first_mailbox_name().unwrap_or_else(|_| "Default".into());
                let _ = self.state.db.delete_all_messages(&mailbox);
                self.state.notify("messageschanged", vec![serde_json::json!(mailbox)]);
                self.refresh_messages();
            }
            MessageAction::DeleteSession(id) => {
                let _ = self.state.db.delete_session(id);
                self.state.notify("sessionschanged", vec![]);
                self.refresh_sessions();
            }
            MessageAction::DeleteAllSessions => {
                let _ = self.state.db.delete_all_ended_sessions();
                self.state.notify("sessionschanged", vec![]);
                self.refresh_sessions();
            }
            MessageAction::ComposeSuccess => {
                self.refresh_messages();
            }
            MessageAction::SettingsSaved => {
                if let Some(idx) = self.modals.iter().rposition(|m| matches!(m, Modal::Settings(_))) {
                    self.modals.remove(idx);
                }
            }
            MessageAction::RemoveUser(username) => {
                let mut server = self.state.settings.read().await.server.clone();
                if let Some(pos) = server.users.iter().position(|u| u.username == username) {
                    server.users.remove(pos);
                }
                let relay = self.state.settings.read().await.relay.clone();
                if persist_tui_options(&self.state, server, relay).await.is_ok() {
                    let server = self.state.settings.read().await.server.clone();
                    if let Some(Modal::Users(users)) = self.modals.iter_mut().rev().find(|m| matches!(m, Modal::Users(_))) {
                        users.refresh(&server);
                    }
                }
            }
            MessageAction::RemoveMailbox(name) => {
                let mut server = self.state.settings.read().await.server.clone();
                if let Some(pos) = server.mailboxes.iter().position(|m| m.name == name) {
                    server.mailboxes.remove(pos);
                }
                let relay = self.state.settings.read().await.relay.clone();
                if persist_tui_options(&self.state, server, relay).await.is_ok() {
                    let server = self.state.settings.read().await.server.clone();
                    if let Some(Modal::Mailboxes(mbs)) = self.modals.iter_mut().rev().find(|m| matches!(m, Modal::Mailboxes(_))) {
                        mbs.refresh(&server);
                    }
                }
            }
        }
    }

    async fn process_message_box(&mut self, mb: &mut MessageBoxState, input: UiInput) -> ModalOutcome {
        match input {
            UiInput::Key(KeyEvent::Enter) => {
                let choice = Some(mb.focus.min(mb.buttons.len().saturating_sub(1)));
                let mb2 = mb.clone();
                return self.finish_message_box(&mb2, choice).await;
            }
            UiInput::Key(KeyEvent::Esc) => {
                let mb2 = mb.clone();
                return self.finish_message_box(&mb2, None).await;
            }
            UiInput::Key(KeyEvent::Tab) | UiInput::Key(KeyEvent::Right) => {
                if !mb.buttons.is_empty() {
                    mb.focus = (mb.focus + 1) % mb.buttons.len();
                }
            }
            UiInput::Key(KeyEvent::BackTab) | UiInput::Key(KeyEvent::Left) => {
                if !mb.buttons.is_empty() {
                    mb.focus = (mb.focus + mb.buttons.len() - 1) % mb.buttons.len();
                }
            }
            UiInput::Key(KeyEvent::Char(c)) if mb.confirm => {
                let lc = c.to_ascii_lowercase();
                let choice = if lc == 'y' {
                    mb.buttons.iter().position(|b| b.eq_ignore_ascii_case("Yes"))
                } else if lc == 'n' {
                    mb.buttons.iter().position(|b| b.eq_ignore_ascii_case("No"))
                } else {
                    None
                };
                if let Some(idx) = choice {
                    let mb2 = mb.clone();
                    return self.finish_message_box(&mb2, Some(idx)).await;
                }
            }
            UiInput::Click(HitAction::MessageBoxButton(i)) => {
                let mb2 = mb.clone();
                return self.finish_message_box(&mb2, Some(i)).await;
            }
            _ => {}
        }
        ModalOutcome::keep()
    }

    async fn process_compose(&mut self, st: &mut ComposeState, input: UiInput) -> ModalOutcome {
        match input {
            UiInput::Key(KeyEvent::Esc) => ModalOutcome::close(),
            UiInput::Key(KeyEvent::Tab) => {
                st.focus = (st.focus + 1) % 6;
                ModalOutcome::keep()
            }
            UiInput::Key(KeyEvent::BackTab) => {
                st.focus = (st.focus + 5) % 6;
                ModalOutcome::keep()
            }
            UiInput::Key(key) => match st.focus {
                0 | 1 | 2 => match key {
                    KeyEvent::Enter => self.compose_send(st).await,
                    KeyEvent::Up | KeyEvent::Down => {
                        st.focus = (st.focus + 1) % 3;
                        ModalOutcome::keep()
                    }
                    other => {
                        let input_ref = match st.focus {
                            0 => &mut st.from,
                            1 => &mut st.to,
                            _ => &mut st.subject,
                        };
                        input_ref.handle_key(&other);
                        ModalOutcome::keep()
                    }
                },
                3 => {
                    st.body.handle_key(&key);
                    st.ensure_body_cursor_visible();
                    ModalOutcome::keep()
                }
                4 => match key {
                    KeyEvent::Enter | KeyEvent::Char(' ') => self.compose_send(st).await,
                    _ => ModalOutcome::keep(),
                },
                _ => match key {
                    KeyEvent::Enter | KeyEvent::Char(' ') => ModalOutcome::close(),
                    _ => ModalOutcome::keep(),
                },
            },
            UiInput::Click(HitAction::ComposeField(i)) => {
                st.focus = i;
                ModalOutcome::keep()
            }
            UiInput::Click(HitAction::ComposeButton(i)) => {
                st.focus = 4 + i;
                if i == 0 {
                    self.compose_send(st).await
                } else {
                    ModalOutcome::close()
                }
            }
            UiInput::Scroll(delta) if st.focus == 3 => {
                st.body_scroll = (st.body_scroll as i32 - delta * 3).max(0) as usize;
                ModalOutcome::keep()
            }
            _ => ModalOutcome::keep(),
        }
    }

    async fn compose_send(&mut self, st: &ComposeState) -> ModalOutcome {
        let from = st.from.value.clone();
        let to = st.to.value.clone();
        let subject = st.subject.value.clone();
        let body = st.body.text();
        match send_compose(&self.state, &from, &to, &subject, &body).await {
            Ok(()) => ModalOutcome::replace(Modal::MessageBox(MessageBoxState::info(
                "Success",
                vec!["Message sent successfully!".into()],
                MessageAction::ComposeSuccess,
            ))),
            Err(e) => ModalOutcome::keep_with(Modal::MessageBox(MessageBoxState::info(
                "Error",
                vec![format!("Failed to send message: {e}")],
                MessageAction::None,
            ))),
        }
    }

    async fn process_settings(&mut self, st: &mut SettingsState, input: UiInput) -> ModalOutcome {
        if let Some(mut popup) = st.combo_popup.take() {
            let mut keep_popup = true;
            match input {
                UiInput::Key(KeyEvent::Up) => {
                    if !popup.options.is_empty() {
                        popup.selected = (popup.selected + popup.options.len() - 1) % popup.options.len();
                    }
                }
                UiInput::Key(KeyEvent::Down) => {
                    if !popup.options.is_empty() {
                        popup.selected = (popup.selected + 1) % popup.options.len();
                    }
                }
                UiInput::Key(KeyEvent::Enter) => {
                    let ctrl = st.ctrl(popup.control);
                    match ctrl {
                        SetCtrl::TlsMode => st.tls_mode = popup.selected.min(2),
                        SetCtrl::RelayTls => st.relay_tls = popup.selected.min(4),
                        _ => {}
                    }
                    keep_popup = false;
                }
                UiInput::Key(KeyEvent::Esc) => {
                    keep_popup = false;
                }
                UiInput::Click(HitAction::ComboOption(i)) => {
                    let ctrl = st.ctrl(popup.control);
                    match ctrl {
                        SetCtrl::TlsMode => st.tls_mode = i.min(2),
                        SetCtrl::RelayTls => st.relay_tls = i.min(4),
                        _ => {}
                    }
                    keep_popup = false;
                }
                _ => {}
            }
            if keep_popup {
                st.combo_popup = Some(popup);
            }
            return ModalOutcome::keep();
        }
        match input {
            UiInput::Key(KeyEvent::Esc) => ModalOutcome::close(),
            UiInput::Key(KeyEvent::Tab) => {
                st.focus = (st.focus + 1) % SETTINGS_ORDER.len();
                st.ensure_focus_visible(24);
                ModalOutcome::keep()
            }
            UiInput::Key(KeyEvent::BackTab) => {
                st.focus = (st.focus + SETTINGS_ORDER.len() - 1) % SETTINGS_ORDER.len();
                st.ensure_focus_visible(24);
                ModalOutcome::keep()
            }
            UiInput::Key(KeyEvent::PageUp) => {
                st.scroll = (st.scroll - 10).max(0);
                ModalOutcome::keep()
            }
            UiInput::Key(KeyEvent::PageDown) => {
                st.scroll = (st.scroll + 10).min(60 - 24).max(0);
                ModalOutcome::keep()
            }
            UiInput::Key(KeyEvent::Up) => {
                let ctrl = st.ctrl(st.focus);
                if st.checkbox(ctrl).is_some() || matches!(ctrl, SetCtrl::TlsMode | SetCtrl::RelayTls) {
                    st.focus = if st.focus == 0 { SETTINGS_ORDER.len() - 1 } else { st.focus - 1 };
                }
                ModalOutcome::keep()
            }
            UiInput::Key(KeyEvent::Down) => {
                let ctrl = st.ctrl(st.focus);
                if st.checkbox(ctrl).is_some() || matches!(ctrl, SetCtrl::TlsMode | SetCtrl::RelayTls) {
                    st.focus = (st.focus + 1) % SETTINGS_ORDER.len();
                }
                ModalOutcome::keep()
            }
            UiInput::Key(key) => {
                let idx = st.focus;
                let ctrl = st.ctrl(idx);
                match ctrl {
                    SetCtrl::BtnUsers => {
                        if matches!(key, KeyEvent::Enter | KeyEvent::Char(' ')) {
                            let server = self.state.settings.read().await.server.clone();
                            return ModalOutcome::keep_with(Modal::Users(UsersState::new(&server)));
                        }
                    }
                    SetCtrl::BtnMailboxes => {
                        if matches!(key, KeyEvent::Enter | KeyEvent::Char(' ')) {
                            let server = self.state.settings.read().await.server.clone();
                            return ModalOutcome::keep_with(Modal::Mailboxes(MailboxesState::new(&server)));
                        }
                    }
                    SetCtrl::BtnSave => {
                        if matches!(key, KeyEvent::Enter | KeyEvent::Char(' ')) {
                            return self.settings_save(st).await;
                        }
                    }
                    SetCtrl::BtnCancel => {
                        if matches!(key, KeyEvent::Enter | KeyEvent::Char(' ')) {
                            return ModalOutcome::close();
                        }
                    }
                    SetCtrl::TlsMode | SetCtrl::RelayTls => {
                        if matches!(key, KeyEvent::Enter | KeyEvent::Char(' ')) {
                            let options = SettingsState::combo_options(ctrl);
                            let selected = match ctrl {
                                SetCtrl::TlsMode => st.tls_mode.min(2),
                                SetCtrl::RelayTls => st.relay_tls.min(4),
                                _ => 0,
                            };
                            st.combo_popup = Some(ComboPopupState { control: idx, options, selected });
                        }
                    }
                    _ if st.checkbox(ctrl).is_some() => {
                        if matches!(key, KeyEvent::Char(' ') | KeyEvent::Enter) {
                            st.toggle_checkbox(ctrl);
                        }
                    }
                    _ if st.text_input(ctrl).is_some() => {
                        if matches!(key, KeyEvent::Enter) {
                            return self.settings_save(st).await;
                        }
                        if let Some(ti) = st.text_input_mut(ctrl) {
                            ti.handle_key(&key);
                        }
                    }
                    _ => {}
                }
                ModalOutcome::keep()
            }
            UiInput::Click(HitAction::SettingsControl(idx)) => {
                st.focus = idx.min(SETTINGS_ORDER.len() - 1);
                st.ensure_focus_visible(24);
                let ctrl = st.ctrl(st.focus);
                match ctrl {
                    SetCtrl::BtnUsers => {
                        let server = self.state.settings.read().await.server.clone();
                        return ModalOutcome::keep_with(Modal::Users(UsersState::new(&server)));
                    }
                    SetCtrl::BtnMailboxes => {
                        let server = self.state.settings.read().await.server.clone();
                        return ModalOutcome::keep_with(Modal::Mailboxes(MailboxesState::new(&server)));
                    }
                    SetCtrl::BtnSave => return self.settings_save(st).await,
                    SetCtrl::BtnCancel => return ModalOutcome::close(),
                    SetCtrl::TlsMode | SetCtrl::RelayTls => {
                        let options = SettingsState::combo_options(ctrl);
                        let selected = match ctrl {
                            SetCtrl::TlsMode => st.tls_mode.min(2),
                            SetCtrl::RelayTls => st.relay_tls.min(4),
                            _ => 0,
                        };
                        st.combo_popup = Some(ComboPopupState { control: st.focus, options, selected });
                    }
                    _ if st.checkbox(ctrl).is_some() => st.toggle_checkbox(ctrl),
                    _ => {}
                }
                ModalOutcome::keep()
            }
            UiInput::Scroll(delta) => {
                st.scroll = (st.scroll - delta * 3).clamp(0, 60 - 10);
                ModalOutcome::keep()
            }
            _ => ModalOutcome::keep(),
        }
    }

    async fn settings_save(&mut self, st: &SettingsState) -> ModalOutcome {
        let (mut server, relay) = {
            let s = self.state.settings.read().await;
            (s.server.clone(), s.relay.clone())
        };
        if let Ok(v) = st.smtp_port.value.trim().parse::<i32>() {
            server.port = v;
        }
        server.host_name = st.hostname.value.clone();
        server.base_path = st.base_path.value.clone();
        server.bind_address = if st.bind_address.value.trim().is_empty() { None } else { Some(st.bind_address.value.clone()) };
        server.allow_remote_connections = st.allow_remote;
        server.disable_ipv6 = st.disable_ipv6;
        if let Ok(v) = st.imap_port.value.trim().parse::<i32>() {
            server.imap_port = Some(v);
        }
        if let Ok(v) = st.pop3_port.value.trim().parse::<i32>() {
            server.pop3_port = Some(v);
        }
        server.tls_mode = smtp_tls_from_index(st.tls_mode);
        server.tls_certificate = Some(st.tls_cert.value.clone());
        server.tls_certificate_password = st.tls_password.value.clone();
        server.secure_connection_required = st.require_secure;
        server.authentication_required = st.auth_required;
        server.smtp_allow_any_credentials = st.allow_any_cred;
        server.web_authentication_required = st.web_auth;
        server.database = st.database.value.clone();
        if let Ok(v) = st.msgs_keep.value.trim().parse::<i32>() {
            server.number_of_messages_to_keep = v;
        }
        if let Ok(v) = st.sess_keep.value.trim().parse::<i32>() {
            server.number_of_sessions_to_keep = v;
        }
        if let Ok(v) = st.max_msg_size.value.trim().parse::<i64>() {
            server.max_message_size = Some(v);
        } else if st.max_msg_size.value.trim().is_empty() {
            server.max_message_size = None;
        }
        server.disable_message_sanitisation = st.disable_sanit;
        server.disable_html_validation = st.disable_html_val;
        server.disable_html_compatibility_check = st.disable_html_compat;

        let mut relay = relay;
        relay.smtp_server = st.relay_server.value.clone();
        if let Ok(v) = st.relay_port.value.trim().parse::<i32>() {
            relay.smtp_port = v;
        }
        relay.tls_mode = relay_tls_string(st.relay_tls);
        relay.login = st.relay_user.value.clone();
        relay.password = st.relay_pass.value.clone();
        relay.sender_address = st.relay_sender.value.clone();

        match persist_tui_options(&self.state, server, relay).await {
            Ok(()) => ModalOutcome::keep_with(Modal::MessageBox(MessageBoxState::info(
                "Settings Saved",
                vec![
                    "Settings have been saved successfully.".into(),
                    String::new(),
                    "Note: Server restart required for changes to take effect.".into(),
                ],
                MessageAction::SettingsSaved,
            ))),
            Err(e) => ModalOutcome::keep_with(Modal::MessageBox(MessageBoxState::info(
                "Error",
                vec![format!("Failed to save settings: {e}")],
                MessageAction::None,
            ))),
        }
    }

    async fn process_users(&mut self, st: &mut UsersState, input: UiInput) -> ModalOutcome {
        match input {
            UiInput::Key(KeyEvent::Esc) => ModalOutcome::close(),
            UiInput::Key(KeyEvent::Tab) => {
                st.focus = (st.focus + 1) % 4;
                ModalOutcome::keep()
            }
            UiInput::Key(KeyEvent::BackTab) => {
                st.focus = (st.focus + 3) % 4;
                ModalOutcome::keep()
            }
            UiInput::Key(key) if st.focus == 0 => match key {
                KeyEvent::Up => {
                    st.index = st.index.saturating_sub(1);
                    ModalOutcome::keep()
                }
                KeyEvent::Down => {
                    if !st.items.is_empty() {
                        st.index = (st.index + 1).min(st.items.len() - 1);
                    }
                    ModalOutcome::keep()
                }
                _ => ModalOutcome::keep(),
            },
            UiInput::Key(key) if st.focus == 1 => match key {
                KeyEvent::Enter | KeyEvent::Char(' ') => {
                    ModalOutcome::keep_with(Modal::AddUser(AddUserState { username: TextInput::default(), password: TextInput::default(), focus: 0 }))
                }
                _ => ModalOutcome::keep(),
            },
            UiInput::Key(key) if st.focus == 2 => match key {
                KeyEvent::Enter | KeyEvent::Char(' ') => self.confirm_remove_user(st),
                _ => ModalOutcome::keep(),
            },
            UiInput::Key(key) if st.focus == 3 => match key {
                KeyEvent::Enter | KeyEvent::Char(' ') => ModalOutcome::close(),
                _ => ModalOutcome::keep(),
            },
            UiInput::Click(HitAction::UsersRow(i)) => {
                st.focus = 0;
                st.index = i;
                ModalOutcome::keep()
            }
            UiInput::Click(HitAction::UsersButton(i)) => match i {
                0 => ModalOutcome::keep_with(Modal::AddUser(AddUserState { username: TextInput::default(), password: TextInput::default(), focus: 0 })),
                1 => self.confirm_remove_user(st),
                _ => ModalOutcome::close(),
            },
            _ => ModalOutcome::keep(),
        }
    }

    fn confirm_remove_user(&mut self, st: &mut UsersState) -> ModalOutcome {
        if let Some(username) = st.items.get(st.index).cloned() {
            ModalOutcome::keep_with(Modal::MessageBox(MessageBoxState::confirm(
                "Remove User",
                format!("Remove user '{username}'?"),
                MessageAction::RemoveUser(username),
            )))
        } else {
            ModalOutcome::keep()
        }
    }

    async fn process_add_user(&mut self, st: &mut AddUserState, input: UiInput) -> ModalOutcome {
        match input {
            UiInput::Key(KeyEvent::Esc) => ModalOutcome::close(),
            UiInput::Key(KeyEvent::Tab) => {
                st.focus = (st.focus + 1) % 4;
                ModalOutcome::keep()
            }
            UiInput::Key(KeyEvent::BackTab) => {
                st.focus = (st.focus + 3) % 4;
                ModalOutcome::keep()
            }
            UiInput::Key(key) => match st.focus {
                0 | 1 => match key {
                    KeyEvent::Enter => self.add_user_ok(st).await,
                    other => {
                        if st.focus == 0 {
                            st.username.handle_key(&other);
                        } else {
                            st.password.handle_key(&other);
                        }
                        ModalOutcome::keep()
                    }
                },
                2 => match key {
                    KeyEvent::Enter | KeyEvent::Char(' ') => self.add_user_ok(st).await,
                    _ => ModalOutcome::keep(),
                },
                _ => match key {
                    KeyEvent::Enter | KeyEvent::Char(' ') => ModalOutcome::close(),
                    _ => ModalOutcome::keep(),
                },
            },
            UiInput::Click(HitAction::AddUserField(i)) => {
                st.focus = i;
                ModalOutcome::keep()
            }
            UiInput::Click(HitAction::AddUserButton(i)) => {
                if i == 0 {
                    self.add_user_ok(st).await
                } else {
                    ModalOutcome::close()
                }
            }
            _ => ModalOutcome::keep(),
        }
    }

    async fn add_user_ok(&mut self, st: &mut AddUserState) -> ModalOutcome {
        if st.username.value.trim().is_empty() || st.password.value.trim().is_empty() {
            return ModalOutcome::keep_with(Modal::MessageBox(MessageBoxState::info(
                "Error",
                vec!["Username and password are required".into()],
                MessageAction::None,
            )));
        }
        let mut server = self.state.settings.read().await.server.clone();
        let relay = self.state.settings.read().await.relay.clone();
        server.users.push(UserOptions { username: st.username.value.clone(), password: st.password.value.clone(), default_mailbox: "Default".into() });
        match persist_tui_options(&self.state, server, relay).await {
            Ok(()) => {
                let server = self.state.settings.read().await.server.clone();
                if let Some(Modal::Users(users)) = self.modals.iter_mut().rev().find(|m| matches!(m, Modal::Users(_))) {
                    users.refresh(&server);
                }
                ModalOutcome::close()
            }
            Err(e) => ModalOutcome::keep_with(Modal::MessageBox(MessageBoxState::info(
                "Error",
                vec![format!("Failed to save settings: {e}")],
                MessageAction::None,
            ))),
        }
    }

    async fn process_mailboxes(&mut self, st: &mut MailboxesState, input: UiInput) -> ModalOutcome {
        match input {
            UiInput::Key(KeyEvent::Esc) => ModalOutcome::close(),
            UiInput::Key(KeyEvent::Tab) => {
                st.focus = (st.focus + 1) % 4;
                ModalOutcome::keep()
            }
            UiInput::Key(KeyEvent::BackTab) => {
                st.focus = (st.focus + 3) % 4;
                ModalOutcome::keep()
            }
            UiInput::Key(key) if st.focus == 0 => match key {
                KeyEvent::Up => {
                    st.index = st.index.saturating_sub(1);
                    ModalOutcome::keep()
                }
                KeyEvent::Down => {
                    if !st.items.is_empty() {
                        st.index = (st.index + 1).min(st.items.len() - 1);
                    }
                    ModalOutcome::keep()
                }
                _ => ModalOutcome::keep(),
            },
            UiInput::Key(key) if st.focus == 1 => match key {
                KeyEvent::Enter | KeyEvent::Char(' ') => {
                    ModalOutcome::keep_with(Modal::AddMailbox(AddMailboxState { name: TextInput::default(), pattern: TextInput::default(), focus: 0 }))
                }
                _ => ModalOutcome::keep(),
            },
            UiInput::Key(key) if st.focus == 2 => match key {
                KeyEvent::Enter | KeyEvent::Char(' ') => self.confirm_remove_mailbox(st),
                _ => ModalOutcome::keep(),
            },
            UiInput::Key(key) if st.focus == 3 => match key {
                KeyEvent::Enter | KeyEvent::Char(' ') => ModalOutcome::close(),
                _ => ModalOutcome::keep(),
            },
            UiInput::Click(HitAction::MailboxesRow(i)) => {
                st.focus = 0;
                st.index = i;
                ModalOutcome::keep()
            }
            UiInput::Click(HitAction::MailboxesButton(i)) => match i {
                0 => ModalOutcome::keep_with(Modal::AddMailbox(AddMailboxState { name: TextInput::default(), pattern: TextInput::default(), focus: 0 })),
                1 => self.confirm_remove_mailbox(st),
                _ => ModalOutcome::close(),
            },
            _ => ModalOutcome::keep(),
        }
    }

    fn confirm_remove_mailbox(&mut self, st: &mut MailboxesState) -> ModalOutcome {
        if let Some(name) = st.names.get(st.index).cloned() {
            ModalOutcome::keep_with(Modal::MessageBox(MessageBoxState::confirm(
                "Remove Mailbox",
                format!("Remove mailbox '{name}'?"),
                MessageAction::RemoveMailbox(name),
            )))
        } else {
            ModalOutcome::keep()
        }
    }

    async fn process_add_mailbox(&mut self, st: &mut AddMailboxState, input: UiInput) -> ModalOutcome {
        match input {
            UiInput::Key(KeyEvent::Esc) => ModalOutcome::close(),
            UiInput::Key(KeyEvent::Tab) => {
                st.focus = (st.focus + 1) % 4;
                ModalOutcome::keep()
            }
            UiInput::Key(KeyEvent::BackTab) => {
                st.focus = (st.focus + 3) % 4;
                ModalOutcome::keep()
            }
            UiInput::Key(key) => match st.focus {
                0 | 1 => match key {
                    KeyEvent::Enter => self.add_mailbox_ok(st).await,
                    other => {
                        if st.focus == 0 {
                            st.name.handle_key(&other);
                        } else {
                            st.pattern.handle_key(&other);
                        }
                        ModalOutcome::keep()
                    }
                },
                2 => match key {
                    KeyEvent::Enter | KeyEvent::Char(' ') => self.add_mailbox_ok(st).await,
                    _ => ModalOutcome::keep(),
                },
                _ => match key {
                    KeyEvent::Enter | KeyEvent::Char(' ') => ModalOutcome::close(),
                    _ => ModalOutcome::keep(),
                },
            },
            UiInput::Click(HitAction::AddMailboxField(i)) => {
                st.focus = i;
                ModalOutcome::keep()
            }
            UiInput::Click(HitAction::AddMailboxButton(i)) => {
                if i == 0 {
                    self.add_mailbox_ok(st).await
                } else {
                    ModalOutcome::close()
                }
            }
            _ => ModalOutcome::keep(),
        }
    }

    async fn add_mailbox_ok(&mut self, st: &mut AddMailboxState) -> ModalOutcome {
        if st.name.value.trim().is_empty() || st.pattern.value.trim().is_empty() {
            return ModalOutcome::keep_with(Modal::MessageBox(MessageBoxState::info(
                "Error",
                vec!["Name and pattern are required".into()],
                MessageAction::None,
            )));
        }
        let mut server = self.state.settings.read().await.server.clone();
        let relay = self.state.settings.read().await.relay.clone();
        server.mailboxes.push(MailboxOptions {
            name: st.name.value.clone(),
            recipients: st.pattern.value.clone(),
            header_filters: Vec::new(),
            source_filters: Vec::new(),
            authenticated_users: Vec::new(),
        });
        match persist_tui_options(&self.state, server, relay).await {
            Ok(()) => {
                let server = self.state.settings.read().await.server.clone();
                if let Some(Modal::Mailboxes(mbs)) = self.modals.iter_mut().rev().find(|m| matches!(m, Modal::Mailboxes(_))) {
                    mbs.refresh(&server);
                }
                ModalOutcome::close()
            }
            Err(e) => ModalOutcome::keep_with(Modal::MessageBox(MessageBoxState::info(
                "Error",
                vec![format!("Failed to save settings: {e}")],
                MessageAction::None,
            ))),
        }
    }
}

enum UiInput {
    Key(KeyEvent),
    Click(HitAction),
    Scroll(i32),
}

// ---------------------------------------------------------------------------
// Rendering helpers
// ---------------------------------------------------------------------------

fn settings_field_width(ctrl: SetCtrl) -> i32 {
    match ctrl {
        SetCtrl::SmtpPort | SetCtrl::ImapPort | SetCtrl::Pop3Port | SetCtrl::MsgsKeep | SetCtrl::SessKeep | SetCtrl::RelayPort => 10,
        SetCtrl::MaxMsgSize => 15,
        SetCtrl::BindAddress | SetCtrl::TlsPassword | SetCtrl::RelayUser | SetCtrl::RelayPass => 30,
        SetCtrl::Hostname | SetCtrl::BasePath | SetCtrl::TlsCert | SetCtrl::Database | SetCtrl::RelayServer | SetCtrl::RelaySender => 40,
        _ => 20,
    }
}

fn draw_input(app: &mut TuiApp, c: &mut Canvas, x: i32, y: i32, w: i32, input: &TextInput, focused: bool, secret: bool, layer: u32, action: HitAction) {
    if w <= 0 {
        return;
    }
    let attr = if focused { ATTR_FOCUS } else { ATTR_NORMAL };
    c.fill_rect(x, y, w, 1, ' ', attr);
    let chars: Vec<char> = if secret {
        vec!['*'; input.value.chars().count()]
    } else {
        input.value.chars().collect()
    };
    let start = if input.cursor >= w as usize { input.cursor + 1 - w as usize } else { 0 };
    for i in 0..w as usize {
        if let Some(ch) = chars.get(start + i) {
            c.set(x + i as i32, y, *ch, attr);
        }
    }
    if focused {
        let cx = input.cursor.saturating_sub(start).min(w as usize - 1) as i32;
        let cur_ch = chars.get(start + cx as usize).copied().unwrap_or(' ');
        c.set(x + cx, y, cur_ch, ATTR_NORMAL);
    }
    app.record_hit(layer, x, y, w, 1, action);
}

fn draw_button(app: &mut TuiApp, c: &mut Canvas, x: i32, y: i32, w: i32, label: &str, focused: bool, layer: u32, action: HitAction) {
    if w <= 0 {
        return;
    }
    let attr = if focused { ATTR_FOCUS } else { ATTR_NORMAL };
    c.fill_rect(x, y, w, 1, ' ', attr);
    let full = format!("[ {} ]", label);
    let len = full.chars().count() as i32;
    let text = if len <= w {
        full
    } else if len <= c.width - x {
        full
    } else if label.chars().count() as i32 + 2 <= w {
        format!("[{}]", label)
    } else {
        label.chars().take(w.max(0) as usize).collect()
    };
    let tw = text.chars().count() as i32;
    let tx = x + ((w - tw) / 2).max(0);
    c.put_max(tx, y, &text, attr, w.max(1));
    app.record_hit(layer, x, y, w, 1, action);
}

fn truncate_chars(s: &str, max_len: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_len {
        s.to_string()
    } else if max_len >= 3 {
        let mut out: String = chars[..max_len - 3].iter().collect();
        out.push_str("...");
        out
    } else {
        chars[..max_len].iter().collect()
    }
}

fn format_date(dt: DateTime<Utc>) -> String {
    dt.format("%Y-%m-%d %H:%M").to_string()
}

fn format_dotnet_datetime(dt: DateTime<Utc>) -> String {
    // Matches the en-GB default DateTime.ToString() of the reference test environment.
    dt.format("%d/%m/%Y %H:%M:%S").to_string()
}

fn split_lines(text: &str) -> Vec<String> {
    text.split('\n').map(|l| l.trim_end_matches('\r').to_string()).collect()
}

fn wrap_text(text: &str, width: usize, words: bool) -> Vec<String> {
    let width = width.max(1);
    let mut out = Vec::new();
    for raw in text.split('\n') {
        let line = raw.trim_end_matches('\r');
        if line.is_empty() {
            out.push(String::new());
            continue;
        }
        if line.chars().count() <= width {
            out.push(line.to_string());
            continue;
        }
        if words {
            let mut cur = String::new();
            let mut cur_len = 0usize;
            for word in line.split(' ') {
                let wl = word.chars().count();
                if cur_len > 0 && cur_len + 1 + wl > width {
                    out.push(cur.clone());
                    cur.clear();
                    cur_len = 0;
                }
                if cur_len > 0 {
                    cur.push(' ');
                    cur_len += 1;
                }
                if wl > width {
                    // Break very long words by characters.
                    for ch in word.chars() {
                        if cur_len >= width {
                            out.push(cur.clone());
                            cur.clear();
                            cur_len = 0;
                        }
                        cur.push(ch);
                        cur_len += 1;
                    }
                } else {
                    cur.push_str(word);
                    cur_len += wl;
                }
            }
            if !cur.is_empty() {
                out.push(cur);
            }
        } else {
            let chars: Vec<char> = line.chars().collect();
            for chunk in chars.chunks(width) {
                out.push(chunk.iter().collect());
            }
        }
    }
    out
}

fn message_detail_lines(msg: &MessageDb, tab: usize, width: usize) -> Vec<String> {
    match tab {
        0 => {
            let date = format_date(msg.received_date);
            let mut text = format!(
                "From: {}  |  To: {}  |  Date: {}\nSubject: {}\nSize: {}b | Attachments: {} | Unread: {}\n{}\n\n",
                msg.from.as_deref().unwrap_or(""),
                msg.to.as_deref().unwrap_or(""),
                date,
                msg.subject.as_deref().unwrap_or(""),
                msg.data.len(),
                msg.attachment_count,
                if msg.is_unread { "Yes" } else { "No" },
                "-".repeat(80)
            );
            if let Some(bt) = msg.body_text.as_deref().filter(|s| !s.is_empty()) {
                text.push_str(bt);
            } else if !msg.data.is_empty() {
                let message_text = String::from_utf8_lossy(&msg.data);
                if let Some(pos) = message_text.find("\r\n\r\n") {
                    if pos > 0 {
                        text.push_str(&message_text[pos + 4..]);
                    } else {
                        text.push_str(&message_text);
                    }
                } else {
                    text.push_str(&message_text);
                }
            } else {
                text.push_str("[No body content]");
            }
            wrap_text(&text, width, true)
        }
        1 => {
            let message_text = String::from_utf8_lossy(&msg.data);
            let mut rows: Vec<(String, String)> = Vec::new();
            if let Some(header_end) = message_text.find("\r\n\r\n") {
                if header_end > 0 {
                    let headers_text = &message_text[..header_end];
                    for line in headers_text.split("\r\n").filter(|l| !l.is_empty()) {
                        if let Some(colon) = line.find(':') {
                            if colon > 0 {
                                rows.push((line[..colon].trim().to_string(), line[colon + 1..].trim().to_string()));
                            }
                        }
                    }
                }
            }
            let name_w = rows.iter().map(|r| r.0.chars().count()).max().unwrap_or(0).max("Header".len()).min(30);
            let val_w = width.saturating_sub(name_w + 2);
            let mut out = vec![format!("{:<name_w$}  {}", "Header", "Value")];
            for (name, value) in rows {
                let truncated = truncate_chars(&value, val_w.max(1));
                out.push(format!("{:<name_w$}  {}", name, truncated));
            }
            out
        }
        2 => {
            let mut parts = Vec::new();
            if let Some(err) = &msg.mime_parse_error {
                parts.push(format!("MIME Parse Error: {err}"));
            }
            if !msg.data.is_empty() {
                let message_text = String::from_utf8_lossy(&msg.data);
                if message_text.contains("Content-Type:") {
                    parts.push("Message structure (from headers):".into());
                    for line in message_text.split('\n').take(50) {
                        if line.contains("Content-Type:") || line.contains("Content-Transfer-Encoding:") {
                            parts.push(format!("  {}", line.trim()));
                        }
                    }
                }
            }
            if parts.is_empty() {
                parts.push("No MIME parts information available".into());
            }
            parts
        }
        3 => {
            let mut attachments = Vec::new();
            if msg.attachment_count > 0 {
                if !msg.data.is_empty() {
                    let message_text = String::from_utf8_lossy(&msg.data);
                    for line in message_text.split('\n') {
                        if line.contains("Content-Disposition:") && line.contains("attachment") {
                            if let Some(idx) = line.find("filename=") {
                                let filename = line[idx + 9..].trim().trim_matches(|ch| ch == '"' || ch == ';');
                                attachments.push(filename.to_string());
                            } else {
                                attachments.push(format!("Attachment {}", attachments.len() + 1));
                            }
                        }
                    }
                }
                if attachments.is_empty() {
                    for i in 0..msg.attachment_count {
                        attachments.push(format!("Attachment {}", i + 1));
                    }
                }
            } else {
                attachments.push("No attachments".into());
            }
            attachments
        }
        _ => {
            if msg.data.is_empty() {
                vec!["[No raw data available]".into()]
            } else {
                split_lines(&String::from_utf8_lossy(&msg.data))
            }
        }
    }
}

fn session_log_lines(sess: &SessionDb, message_count: i64) -> Vec<String> {
    let mut log_text = format!(
        "Session Details:\nClient: {}\nClient Name: {}\nStart: {}\nEnd: {}\nDuration: {:.2}s\n",
        sess.client_address.as_deref().unwrap_or(""),
        sess.client_name.as_deref().unwrap_or(""),
        format_dotnet_datetime(sess.start_date),
        sess.end_date.map(format_dotnet_datetime).unwrap_or_default(),
        sess.end_date.map(|e| (e - sess.start_date).num_milliseconds() as f64 / 1000.0).unwrap_or(0.0)
    );
    if let Some(err) = sess.session_error.as_deref().filter(|e| !e.is_empty()) {
        log_text.push_str(&format!("\nERROR: {err}\n"));
    }
    log_text.push_str(&format!("Messages: {message_count}\n"));
    log_text.push('\n');
    log_text.push_str(&"-".repeat(60));
    log_text.push_str("\nSession Log:\n");
    log_text.push_str(&"-".repeat(60));
    log_text.push_str("\n\n");
    log_text.push_str(sess.log.as_deref().unwrap_or("No log data available."));
    split_lines(&log_text)
}

// ---------------------------------------------------------------------------
// Settings persistence (TUI semantics: only ServerOptions + RelayOptions)
// ---------------------------------------------------------------------------

fn tui_users_json(users: &[UserOptions]) -> serde_json::Value {
    serde_json::Value::Array(
        users
            .iter()
            .map(|u| {
                serde_json::json!({
                    "Username": u.username,
                    "Password": u.password,
                    "DefaultMailbox": u.default_mailbox,
                })
            })
            .collect(),
    )
}

fn tui_mailboxes_json(mailboxes: &[MailboxOptions]) -> serde_json::Value {
    serde_json::Value::Array(
        mailboxes
            .iter()
            .map(|m| {
                let hf = if m.header_filters.is_empty() {
                    serde_json::Value::Null
                } else {
                    serde_json::Value::Array(m.header_filters.iter().map(|f| serde_json::json!({"Header": f.header, "Pattern": f.pattern})).collect())
                };
                let sf = if m.source_filters.is_empty() {
                    serde_json::Value::Null
                } else {
                    serde_json::Value::Array(m.source_filters.iter().map(|f| serde_json::json!({"Pattern": f.pattern})).collect())
                };
                let au = if m.authenticated_users.is_empty() {
                    serde_json::Value::Null
                } else {
                    serde_json::json!(m.authenticated_users)
                };
                serde_json::json!({
                    "Name": m.name,
                    "Recipients": m.recipients,
                    "HeaderFilters": hf,
                    "SourceFilters": sf,
                    "AuthenticatedUsers": au,
                })
            })
            .collect(),
    )
}

fn tui_settings_value(server: &ServerOptions, relay: &RelayOptions) -> serde_json::Value {
    let s = serde_json::json!({
        "Urls": server.urls,
        "Port": server.port,
        "AllowRemoteConnections": server.allow_remote_connections,
        "BindAddress": server.bind_address,
        "Database": server.database,
        "NumberOfMessagesToKeep": server.number_of_messages_to_keep,
        "NumberOfSessionsToKeep": server.number_of_sessions_to_keep,
        "BasePath": server.base_path,
        "TlsMode": smtp_tls_number(server.tls_mode),
        "Pop3TlsMode": smtp_tls_number(server.pop3_tls_mode),
        "SslProtocols": server.ssl_protocols,
        "TlsCipherSuites": server.tls_cipher_suites,
        "TlsCertificateStoreThumbprint": server.tls_certificate_store_thumbprint,
        "TlsCertificate": server.tls_certificate,
        "TlsCertificatePrivateKey": server.tls_certificate_private_key,
        "TlsCertificatePassword": server.tls_certificate_password,
        "HostName": server.host_name,
        "ImapPort": server.imap_port,
        "Pop3Port": server.pop3_port,
        "RecreateDb": server.recreate_db,
        "LockSettings": server.lock_settings,
        "DisableMessageSanitisation": server.disable_message_sanitisation,
        "CredentialsValidationExpression": server.credentials_validation_expression,
        "AuthenticationRequired": server.authentication_required,
        "SecureConnectionRequired": server.secure_connection_required,
        "SmtpAllowAnyCredentials": server.smtp_allow_any_credentials,
        "RecipientValidationExpression": server.recipient_validation_expression,
        "MessageValidationExpression": server.message_validation_expression,
        "CommandValidationExpression": server.command_validation_expression,
        "DisableIPv6": server.disable_ipv6,
        "Users": tui_users_json(&server.users),
        "WebAuthenticationRequired": server.web_authentication_required,
        "DeliverMessagesToUsersDefaultMailbox": server.deliver_messages_to_users_default_mailbox,
        "SmtpEnabledAuthTypesWhenNotSecureConnection": server.smtp_enabled_auth_types_when_not_secure_connection,
        "SmtpEnabledAuthTypesWhenSecureConnection": server.smtp_enabled_auth_types_when_secure_connection,
        "Mailboxes": tui_mailboxes_json(&server.mailboxes),
        "HtmlValidateConfig": server.html_validate_config,
        "DisableHtmlValidation": server.disable_html_validation,
        "DisableHtmlCompatibilityCheck": server.disable_html_compatibility_check,
        "SpamScoringEnabled": server.spam_scoring_enabled,
        "SpamScoringConfigPath": server.spam_scoring_config_path,
        "MaxMessageSize": server.max_message_size,
        "ValidateBareLineFeed": server.validate_bare_line_feed,
        "Pop3SecureConnectionRequired": server.pop3_secure_connection_required,
        "DeliverToStdout": server.deliver_to_stdout,
        "ExitAfterMessages": server.exit_after_messages,
        "OAuth2Authority": server.oauth2_authority,
        "OAuth2Audience": server.oauth2_audience,
        "OAuth2Issuer": server.oauth2_issuer,
    });
    let r = serde_json::json!({
        "SmtpServer": relay.smtp_server,
        "SmtpPort": relay.smtp_port,
        "TlsMode": relay_tls_number(&relay.tls_mode),
        "SslCipherSuitesPolicy": relay.ssl_cipher_suites_policy,
        "CheckCertificateRevocation": relay.check_certificate_revocation,
        "AutomaticEmails": if relay.automatic_emails.is_empty() { serde_json::json!([""]) } else { serde_json::json!(relay.automatic_emails) },
        "AutomaticRelayExpression": relay.automatic_relay_expression,
        "SenderAddress": relay.sender_address,
        "Login": relay.login,
        "Password": relay.password,
    });
    serde_json::json!({
        "ServerOptions": s,
        "RelayOptions": r,
    })
}

async fn persist_tui_options(state: &Arc<AppState>, server: ServerOptions, relay: RelayOptions) -> Result<()> {
    let data_dir = { state.settings.read().await.data_dir.clone() };
    let value = tui_settings_value(&server, &relay);
    let text = serde_json::to_string_pretty(&value)?;
    let file = data_dir.join("appsettings.json");
    std::fs::write(&file, text).map_err(|e| anyhow!("Writing {}: {e}", file.display()))?;
    let mut s = state.settings.write().await;
    s.server = server;
    s.relay = relay;
    s.raw = value;
    Ok(())
}

// ---------------------------------------------------------------------------
// Compose send
// ---------------------------------------------------------------------------

async fn send_compose(state: &Arc<AppState>, from: &str, to: &str, subject: &str, body: &str) -> std::result::Result<(), String> {
    let relay_opts = state.relay_options().await;
    if !relay_opts.is_enabled() {
        return Err("Relay SMTP server must be configued to send messages.".into());
    }
    if to.trim().is_empty() {
        return Err("No recipients specified".into());
    }
    let out = relay::OutgoingMessage {
        from: from.to_string(),
        to: vec![to.to_string()],
        cc: Vec::new(),
        subject: subject.to_string(),
        body_html: body.to_string(),
        attachments: Vec::new(),
        headers: Vec::new(),
    };
    let hostname = state.server_options().await.host_name;
    let eml = relay::build_outgoing_eml(&out, &hostname);
    relay::relay_send_raw(&relay_opts, from, to, &eml).await.map_err(|e| e.to_string())?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------

pub async fn run_tui(app: &RunningApp) -> Result<()> {
    let console = Console::open()?;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<KeyEvent>();
    let stop = Arc::new(AtomicBool::new(false));
    tui_console::spawn_input(&console, tx, stop.clone());
    let mut tui = TuiApp::new(app.state.clone()).await;
    let mut interval = tokio::time::interval(Duration::from_secs(3));
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    interval.tick().await;
    let result: Result<()> = async {
        loop {
            let (w, h) = console.size();
            let canvas = tui.render(w, h);
            console.draw(&canvas);
            if tui.quit {
                break;
            }
            tokio::select! {
                ev = rx.recv() => {
                    let Some(ev) = ev else { break; };
                    match ev {
                        KeyEvent::MouseClick { x, y } => {
                            tui.handle_mouse_click(x, y).await;
                        }
                        KeyEvent::MouseScroll { x, y, delta } => {
                            tui.handle_mouse_scroll(x, y, delta).await;
                        }
                        KeyEvent::Resize => {}
                        other => {
                            tui.handle_input(UiInput::Key(other)).await;
                        }
                    }
                }
                _ = interval.tick() => {
                    if tui.modals.is_empty() {
                        tui.refresh_current_tab();
                    }
                }
            }
        }
        Ok(())
    }.await;
    stop.store(true, Ordering::SeqCst);
    drop(console);
    result
}

impl TuiApp {
    async fn handle_mouse_click(&mut self, x: i32, y: i32) {
        let top_layer = self.modals.len() as u32;
        let action = self
            .hit_regions
            .iter()
            .rev()
            .find(|r| r.layer == top_layer && r.contains(x, y))
            .map(|r| r.action.clone());
        if let Some(action) = action {
            if self.modals.is_empty() {
                self.handle_main_input(UiInput::Click(action)).await;
            } else {
                self.handle_input(UiInput::Click(action)).await;
            }
        }
    }

    async fn handle_mouse_scroll(&mut self, x: i32, y: i32, delta: i32) {
        if !self.modals.is_empty() {
            self.handle_input(UiInput::Scroll(delta)).await;
            return;
        }
        // Decide main-tab target based on the latest hit regions.
        let hovered: Option<HitAction> = self
            .hit_regions
            .iter()
            .rev()
            .find(|r| r.layer == 0 && r.contains(x, y))
            .map(|r| r.action.clone());
        if self.tab == 0 {
            match hovered {
                Some(HitAction::MsgSearch) => {
                    // Scroll over the search/list area scrolls message selection.
                    self.move_message_selection(-(delta * 3));
                }
                Some(HitAction::DetailTab(_)) | Some(HitAction::AttachmentSave) => {
                    self.msg_focus = MsgFocus::Details;
                    self.detail_scroll = (self.detail_scroll as i32 + delta * 3).max(0) as usize;
                }
                Some(HitAction::MsgRow(_)) | Some(HitAction::MsgDelete) | Some(HitAction::MsgDeleteAll) | Some(HitAction::MsgCompose) => {
                    self.move_message_selection(-(delta * 3));
                }
                None => {
                    // Determine whether the mouse is in the right-hand detail area.
                    if self.msg_focus == MsgFocus::Details {
                        self.detail_scroll = (self.detail_scroll as i32 + delta * 3).max(0) as usize;
                    }
                }
                _ => {}
            }
        } else {
            match hovered {
                Some(HitAction::SessSearch) | Some(HitAction::SessErrors) | Some(HitAction::SessDelete) | Some(HitAction::SessDeleteAll) | Some(HitAction::SessRow(_)) => {
                    self.move_session_selection(-(delta * 3));
                }
                None => {
                    if self.sess_focus == SessFocus::Log {
                        self.log_scroll = (self.log_scroll as i32 + delta * 3).max(0) as usize;
                    } else {
                        self.move_session_selection(-(delta * 3));
                    }
                }
                _ => {}
            }
        }
    }
}
