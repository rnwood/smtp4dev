//! Server settings screen and field metadata.
use super::*;
use gpui_fluent_ui::{
    AnyElement, ClickEvent, Context, Entity, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use gpui_fluent_ui::component::{DropdownState, InputState};

pub(crate) struct UserRow {
    pub username: Entity<InputState>,
    pub password: Entity<InputState>,
    pub default_mailbox: Entity<DropdownState>,
    pub default_mailbox_value: SharedString,
}

pub(crate) struct HeaderFilterRow {
    pub header: Entity<InputState>,
    pub pattern: Entity<InputState>,
}

pub(crate) struct SourceFilterRow {
    pub pattern: Entity<InputState>,
}

pub(crate) struct MailboxRow {
    pub name: Entity<InputState>,
    pub recipients: Entity<InputState>,
    pub header_filters: Vec<HeaderFilterRow>,
    pub source_filters: Vec<SourceFilterRow>,
}

#[derive(Clone, Copy)]
pub(crate) enum FieldKind {
    Text,
    NullableText,
    Number,
    NullableNumber,
    Bool,
    Select(&'static [&'static str]),
    StringList,
}

pub(crate) struct SettingsField {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: FieldKind,
    pub category: &'static str,
}

impl SettingsField {
    pub fn is_text_like(&self) -> bool {
        matches!(self.kind, FieldKind::Text | FieldKind::NullableText | FieldKind::Number | FieldKind::NullableNumber | FieldKind::StringList)
    }
}

const TLS_MODES: &[&str] = &["None", "StartTls", "ImplicitTls"];
const RELAY_TLS_MODES: &[&str] = &["Auto", "None", "SslOnConnect", "StartTls", "StartTlsWhenAvailable"];

pub(crate) const FIELDS: &[SettingsField] = &[
    // General (matches the reference SettingsDialog order/labels)
    SettingsField { key: "hostName", label: "Hostname (SMTP, IMAP, POP3)", kind: FieldKind::Text, category: "general" },
    SettingsField { key: "allowRemoteConnections", label: "Allow Remote Connections (SMTP, IMAP, POP3)", kind: FieldKind::Bool, category: "general" },
    SettingsField { key: "bindAddress", label: "Bind Address (SMTP, IMAP, POP3)", kind: FieldKind::NullableText, category: "general" },
    SettingsField { key: "disableIPv6", label: "Disable IPv6 (SMTP, IMAP, POP3)", kind: FieldKind::Bool, category: "general" },
    SettingsField { key: "authenticationRequired", label: "Require Authentication (SMTP, IMAP, POP3)", kind: FieldKind::Bool, category: "general" },
    SettingsField { key: "numberOfMessagesToKeep", label: "# of Messages to Keep", kind: FieldKind::Number, category: "general" },
    SettingsField { key: "numberOfSessionsToKeep", label: "# of Sessions to Keep", kind: FieldKind::Number, category: "general" },
    SettingsField { key: "webAuthenticationRequired", label: "Require Authentication (web, API)", kind: FieldKind::Bool, category: "general" },
    SettingsField { key: "disableMessageSanitisation", label: "Disable HTML message sanitisation on display (DANGER!)", kind: FieldKind::Bool, category: "general" },
    SettingsField { key: "disableHtmlValidation", label: "Disable HTML validation in Analysis tab", kind: FieldKind::Bool, category: "general" },
    SettingsField { key: "disableHtmlCompatibilityCheck", label: "Disable HTML compatibility checks in Analysis tab", kind: FieldKind::Bool, category: "general" },
    SettingsField { key: "spamScoringEnabled", label: "Enable spam scoring", kind: FieldKind::Bool, category: "general" },
    SettingsField { key: "spamScoringConfigPath", label: "Spam scoring config path", kind: FieldKind::NullableText, category: "general" },
    // SMTP
    SettingsField { key: "port", label: "Port Number (0=auto assign)", kind: FieldKind::Number, category: "smtp" },
    SettingsField { key: "tlsMode", label: "TLS mode", kind: FieldKind::Select(TLS_MODES), category: "smtp" },
    SettingsField { key: "secureConnectionRequired", label: "Require Secure Connection", kind: FieldKind::Bool, category: "smtp" },
    SettingsField { key: "smtpEnabledAuthTypesWhenNotSecureConnection", label: "Auth Types when not secure connection", kind: FieldKind::StringList, category: "smtp" },
    SettingsField { key: "smtpEnabledAuthTypesWhenSecureConnection", label: "Auth Types when secure connection", kind: FieldKind::StringList, category: "smtp" },
    SettingsField { key: "smtpAllowAnyCredentials", label: "Allow Any Credentials (off = see 'Users')", kind: FieldKind::Bool, category: "smtp" },
    SettingsField { key: "oAuth2Authority", label: "OAuth2/XOAUTH2 Authority URL", kind: FieldKind::NullableText, category: "smtp" },
    SettingsField { key: "oAuth2Audience", label: "OAuth2/XOAUTH2 Audience", kind: FieldKind::NullableText, category: "smtp" },
    SettingsField { key: "oAuth2Issuer", label: "OAuth2/XOAUTH2 Issuer", kind: FieldKind::NullableText, category: "smtp" },
    SettingsField { key: "credentialsValidationExpression", label: "Credentials validation expression", kind: FieldKind::NullableText, category: "smtp" },
    SettingsField { key: "recipientValidationExpression", label: "Recipient validation expression", kind: FieldKind::NullableText, category: "smtp" },
    SettingsField { key: "messageValidationExpression", label: "Message validation expression", kind: FieldKind::NullableText, category: "smtp" },
    SettingsField { key: "commandValidationExpression", label: "Command validation expression", kind: FieldKind::NullableText, category: "smtp" },
    // IMAP
    SettingsField { key: "imapPort", label: "Port Number (0=auto assign)", kind: FieldKind::NullableNumber, category: "imap" },
    // POP3
    SettingsField { key: "pop3Port", label: "Port Number (0=auto assign)", kind: FieldKind::NullableNumber, category: "pop3" },
    SettingsField { key: "pop3TlsMode", label: "TLS mode", kind: FieldKind::Select(TLS_MODES), category: "pop3" },
    SettingsField { key: "pop3SecureConnectionRequired", label: "Require Secure Connection", kind: FieldKind::Bool, category: "pop3" },
    // Message Relay (relaySmtpServer drives the Message Relay Enabled switch)
    SettingsField { key: "relaySmtpServer", label: "SMTP server", kind: FieldKind::Text, category: "relay" },
    SettingsField { key: "relaySmtpPort", label: "SMTP port", kind: FieldKind::Number, category: "relay" },
    SettingsField { key: "relayTlsMode", label: "TLS mode", kind: FieldKind::Select(RELAY_TLS_MODES), category: "relay" },
    SettingsField { key: "relayLogin", label: "Login", kind: FieldKind::Text, category: "relay" },
    SettingsField { key: "relayPassword", label: "Password", kind: FieldKind::NullableText, category: "relay" },
    SettingsField { key: "relaySenderAddress", label: "Sender Address - leave blank to use original sender", kind: FieldKind::Text, category: "relay" },
    SettingsField { key: "relayAutomaticRelayExpression", label: "Auto relay expression", kind: FieldKind::NullableText, category: "relay" },
    // Mailboxes
    SettingsField { key: "deliverMessagesToUsersDefaultMailbox", label: "Deliver messages to sending user's default mailbox", kind: FieldKind::Bool, category: "mailboxes" },
    // Desktop
    SettingsField { key: "desktopMinimiseToTrayIcon", label: "Minimise to system notification tray icon", kind: FieldKind::Bool, category: "desktop" },
];

const CATEGORIES: &[(&str, &str, bool)] = &[
    ("general", "General", false),
    ("user", "User Settings", false),
    ("smtp", "SMTP Server", false),
    ("imap", "IMAP Server", false),
    ("pop3", "POP3 Server", false),
    ("relay", "Message Relay", false),
    ("users", "Users", false),
    ("mailboxes", "Mailboxes", false),
    ("desktop", "Desktop", true),
];

fn make_input(
    value: &str,
    placeholder: &str,
    masked: bool,
    disabled: bool,
    window: &mut Window,
    cx: &mut Context<DesktopApp>,
) -> Entity<InputState> {
    let entity = cx.new(|cx| {
        let mut s = InputState::new(window, cx).placeholder(placeholder);
        if masked { s = s.masked(true); }
        s
    });
    entity.update(cx, |state, cx| {
        state.set_value(value.to_string(), window, cx);
        state.set_disabled(disabled, cx);
    });
    entity
}

fn make_dropdown(window: &mut Window, cx: &mut Context<DesktopApp>) -> Entity<DropdownState> {
    cx.new(|cx| DropdownState::new(window, cx))
}

pub(crate) fn new_user_row(window: &mut Window, cx: &mut Context<DesktopApp>) -> UserRow {
    UserRow {
        username: make_input("", "Username", false, false, window, cx),
        password: make_input("", "Password", true, false, window, cx),
        default_mailbox: make_dropdown(window, cx),
        default_mailbox_value: "Default".into(),
    }
}

pub(crate) fn new_mailbox_row(window: &mut Window, cx: &mut Context<DesktopApp>) -> MailboxRow {
    MailboxRow {
        name: make_input("", "e.g., Sales, Support", false, false, window, cx),
        recipients: make_input("", "e.g., *@example.com", false, false, window, cx),
        header_filters: Vec::new(),
        source_filters: Vec::new(),
    }
}

pub(crate) fn add_header_filter(row: &mut MailboxRow, window: &mut Window, cx: &mut Context<DesktopApp>) {
    row.header_filters.push(HeaderFilterRow {
        header: make_input("", "e.g., X-Application", false, false, window, cx),
        pattern: make_input("", "e.g., value, /regex/", false, false, window, cx),
    });
}

pub(crate) fn add_source_filter(row: &mut MailboxRow, window: &mut Window, cx: &mut Context<DesktopApp>) {
    row.source_filters.push(SourceFilterRow {
        pattern: make_input("", "e.g., *.example.org, 192.168.*", false, false, window, cx),
    });
}

pub(crate) fn add_automatic_email(app: &mut DesktopApp, window: &mut Window, cx: &mut Context<DesktopApp>) {
    app.settings_auto_emails.push(make_input("", "Auto-relay recipient", false, false, window, cx));
}

pub(crate) fn fill_settings_inputs(app: &mut DesktopApp, v: &Value, window: &mut Window, cx: &mut Context<DesktopApp>) {
    let editable = app.settings_editable;
    let locked = app.settings_locked.clone();
    for def in FIELDS.iter().filter(|d| d.is_text_like()) {
        let Some(entity) = app.settings_inputs.get(def.key).cloned() else { continue };
        let raw = sfield(v, def.key);
        let text = match &raw {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            Value::Null => String::new(),
            Value::Array(a) => a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(","),
            other => other.to_string(),
        };
        let disabled = !editable || locked.contains_key(def.key);
        entity.update(cx, |state, cx| {
            state.set_value(text, window, cx);
            state.set_disabled(disabled, cx);
        });
    }

    // User Settings tab inputs (local client preferences).
    app.client_page_size_input.update(cx, |state, cx| {
        state.set_value(app.client_page_size_value.to_string(), window, cx);
        state.set_disabled(false, cx);
    });
    app.client_dark_mode_select.update(cx, |_, cx| cx.notify());

    // Relay enabled switch is driven by relaySmtpServer.
    app.relay_enabled = !sstr(v, "relaySmtpServer").trim().is_empty();
    app.settings_auto_emails.clear();
    let relay_locked = !editable || locked.contains_key("relaySmtpServer");
    if let Some(list) = sfield(v, "relayAutomaticEmails").as_array() {
        for item in list {
            let text = item.as_str().unwrap_or("");
            app.settings_auto_emails.push(make_input(text, "Auto-relay recipient", false, !editable || locked.contains_key("relayAutomaticEmails"), window, cx));
        }
    }
    let _ = relay_locked;

    // Users tab.
    let users_locked = !editable || locked.contains_key("users");
    let default_locked = !editable || locked.contains_key("defaultMailbox");
    app.settings_users.clear();
    if let Some(list) = sfield(v, "users").as_array() {
        for item in list {
            let username = sstr(item, "username");
            let password = sstr(item, "password");
            let default_mailbox = sstr(item, "defaultMailbox");
            app.settings_users.push(UserRow {
                username: make_input(&username, "Username", false, users_locked, window, cx),
                password: make_input(&password, "Password", true, users_locked, window, cx),
                default_mailbox: make_dropdown(window, cx),
                default_mailbox_value: if default_mailbox.is_empty() { "Default".into() } else { default_mailbox.into() },
            });
            let _ = default_locked;
        }
    }

    // Mailboxes tab.
    let mailboxes_locked = !editable || locked.contains_key("mailboxes");
    app.settings_mailboxes.clear();
    if let Some(list) = sfield(v, "mailboxes").as_array() {
        for item in list {
            let name = make_input(&sstr(item, "name"), "e.g., Sales, Support", false, mailboxes_locked, window, cx);
            let recipients = make_input(&sstr(item, "recipients"), "e.g., *@example.com", false, mailboxes_locked, window, cx);
            let mut header_filters = Vec::new();
            if let Some(filters) = sfield(item, "headerFilters").as_array() {
                for f in filters {
                    header_filters.push(HeaderFilterRow {
                        header: make_input(&sstr(f, "header"), "e.g., X-Application", false, mailboxes_locked, window, cx),
                        pattern: make_input(&sstr(f, "pattern"), "e.g., value, /regex/", false, mailboxes_locked, window, cx),
                    });
                }
            }
            let mut source_filters = Vec::new();
            if let Some(filters) = sfield(item, "sourceFilters").as_array() {
                for f in filters {
                    source_filters.push(SourceFilterRow {
                        pattern: make_input(&sstr(f, "pattern"), "e.g., *.example.org, 192.168.*", false, mailboxes_locked, window, cx),
                    });
                }
            }
            app.settings_mailboxes.push(MailboxRow { name, recipients, header_filters, source_filters });
        }
    }
}

fn set_bool(app: &mut DesktopApp, key: &str, value: bool) {
    if let Some(obj) = app.settings.as_object_mut() {
        if let Some((_, v)) = obj.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
            *v = json!(value);
        } else {
            obj.insert(key.to_string(), json!(value));
        }
    }
    app.settings_dirty = true;
}

fn set_select(app: &mut DesktopApp, key: &str, value: String) {
    if let Some(obj) = app.settings.as_object_mut() {
        if let Some((_, v)) = obj.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(key)) {
            *v = json!(value);
        } else {
            obj.insert(key.to_string(), json!(value));
        }
    }
    app.settings_dirty = true;
}

fn parse_whole_number(raw: &str, label: &str) -> Result<i64, String> {
    raw.trim().parse().map_err(|_| format!("'{}' must be a whole number.", label))
}

pub(crate) fn build_payload(app: &DesktopApp, cx: &App) -> Result<Value, String> {
    let mut payload = app.settings.clone();
    let web_auth_enabled = sbool(&payload, "webAuthenticationRequired");
    let obj = payload.as_object_mut().ok_or_else(|| "Server settings are not loaded.".to_string())?;

    // Validate the same required fields/ranges the reference form enforces.
    let host_name = app.settings_inputs.get("hostName").map(|e| e.read(cx).value().to_string()).unwrap_or_default();
    if host_name.trim().is_empty() {
        return Err("Hostname is required".into());
    }
    for (key, label) in [
        ("port", "Port number is required"),
        ("numberOfMessagesToKeep", "# of Messages to Keep is required"),
        ("numberOfSessionsToKeep", "# of Sessions to Keep is required"),
    ] {
        let raw = app.settings_inputs.get(key).map(|e| e.read(cx).value().to_string()).unwrap_or_default();
        if raw.trim().is_empty() {
            return Err(label.into());
        }
    }

    for def in FIELDS.iter().filter(|d| d.is_text_like()) {
        let Some(entity) = app.settings_inputs.get(def.key) else { continue };
        let raw_text = entity.read(cx).value().to_string();
        let trimmed = raw_text.trim().to_string();
        if !app.relay_enabled && def.category == "relay" {
            continue;
        }
        let value = match def.kind {
            FieldKind::Text => json!(raw_text),
            FieldKind::NullableText => {
                if def.key == "relayPassword" && sfield(&app.settings, def.key).is_null() && trimmed.is_empty() {
                    Value::Null
                } else if trimmed.is_empty() {
                    Value::Null
                } else {
                    json!(raw_text)
                }
            }
            FieldKind::Number => {
                let n = parse_whole_number(&trimmed, def.label)?;
                match def.key {
                    "port" | "imapPort" | "pop3Port" if !(0..=65535).contains(&n) => {
                        return Err(format!("'{}' must be between 0 and 65535.", def.label));
                    }
                    "relaySmtpPort" if !(1..=65535).contains(&n) => {
                        return Err("SMTP port is required if relaying enabled".into());
                    }
                    "numberOfMessagesToKeep" | "numberOfSessionsToKeep" if n < 1 => {
                        return Err(format!("'{}' must be at least 1.", def.label));
                    }
                    _ => {}
                }
                json!(n)
            }
            FieldKind::NullableNumber => {
                if trimmed.is_empty() {
                    Value::Null
                } else {
                    let n = parse_whole_number(&trimmed, def.label)?;
                    if !(0..=65535).contains(&n) {
                        return Err(format!("'{}' must be between 0 and 65535.", def.label));
                    }
                    json!(n)
                }
            }
            FieldKind::StringList => {
                let list: Vec<String> = trimmed.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
                json!(list)
            }
            _ => continue,
        };
        if let Some((_, slot)) = obj.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(def.key)) {
            *slot = value;
        } else {
            obj.insert(def.key.to_string(), value);
        }
    }

    // Message Relay Enabled: disabling clears the server and automatic recipients.
    if !app.relay_enabled {
        obj.insert("relaySmtpServer".into(), json!(""));
        obj.insert("relayAutomaticEmails".into(), json!([]));
    } else {
        let server = app.settings_inputs.get("relaySmtpServer").map(|e| e.read(cx).value().to_string()).unwrap_or_default();
        if server.trim().is_empty() {
            return Err("SMTP server is required if relaying enabled".into());
        }
        let port_raw = app.settings_inputs.get("relaySmtpPort").map(|e| e.read(cx).value().to_string()).unwrap_or_default();
        if port_raw.trim().is_empty() {
            return Err("SMTP port is required if relaying enabled".into());
        }
        let mut emails: Vec<String> = Vec::new();
        for input in &app.settings_auto_emails {
            let email = input.read(cx).value().to_string();
            if email.trim().is_empty() {
                return Err("Required".into());
            }
            emails.push(email);
        }
        obj.insert("relayAutomaticEmails".into(), json!(emails));
    }

    // Users tab.
    let mut users = Vec::new();
    let mut seen_users: Vec<String> = Vec::new();
    for row in &app.settings_users {
        let username = row.username.read(cx).value().to_string();
        let password = row.password.read(cx).value().to_string();
        let default_mailbox = row.default_mailbox_value.to_string();
        if username.is_empty() {
            return Err("Required".into());
        }
        if seen_users.iter().any(|u| u == &username) {
            return Err("Username must be unique".into());
        }
        if password.is_empty() {
            return Err("Required".into());
        }
        if default_mailbox.is_empty() {
            return Err("Required".into());
        }
        seen_users.push(username.clone());
        users.push(json!({
            "username": username,
            "password": password,
            "defaultMailbox": default_mailbox,
        }));
    }
    if web_auth_enabled && users.is_empty() {
        return Err("You must add at least one user under 'Users' to enable this setting.".into());
    }
    obj.insert("users".into(), Value::Array(users));

    // Mailboxes tab.
    let mut mailboxes = Vec::new();
    let mut seen_mailboxes: Vec<String> = Vec::new();
    for row in &app.settings_mailboxes {
        let name = row.name.read(cx).value().to_string();
        let recipients = row.recipients.read(cx).value().to_string();
        if name.is_empty() {
            return Err("Required".into());
        }
        if name == "Default" {
            return Err("Name cannot be 'Default'".into());
        }
        if seen_mailboxes.iter().any(|m| m == &name) {
            return Err("Name must be unique".into());
        }
        if recipients.trim().is_empty() {
            return Err("Required".into());
        }
        let mut header_filters = Vec::new();
        for filter in &row.header_filters {
            let header = filter.header.read(cx).value().to_string();
            let pattern = filter.pattern.read(cx).value().to_string();
            if header.trim().is_empty() || pattern.trim().is_empty() {
                return Err("Required".into());
            }
            header_filters.push(json!({ "header": header, "pattern": pattern }));
        }
        let mut source_filters = Vec::new();
        for filter in &row.source_filters {
            let pattern = filter.pattern.read(cx).value().to_string();
            if pattern.trim().is_empty() {
                return Err("Required".into());
            }
            source_filters.push(json!({ "pattern": pattern }));
        }
        seen_mailboxes.push(name.clone());
        mailboxes.push(json!({
            "name": name,
            "recipients": recipients,
            "headerFilters": header_filters,
            "sourceFilters": source_filters,
        }));
    }
    obj.insert("mailboxes".into(), Value::Array(mailboxes));
    Ok(payload)
}

fn apply_client_settings_from_inputs(app: &mut DesktopApp, cx: &mut Context<DesktopApp>) -> Result<(), String> {
    let raw = app.client_page_size_input.read(cx).value().trim().to_string();
    let page_size: i32 = raw.parse().map_err(|_| "Page size must be a whole number between 1 and 100.".to_string())?;
    if !(1..=100).contains(&page_size) {
        return Err("Page size must be between 1 and 100.".into());
    }
    let dark_mode = app.client_dark_mode.to_string();
    let dark_mode = match dark_mode.as_str() {
        "follow" | "dark" | "light" => dark_mode,
        _ => "follow".into(),
    };
    app.client_page_size_value = page_size;
    app.page_size = page_size;
    app.page = 1;
    app.client_dark_mode = dark_mode.clone().into();
    save_client_preferences(page_size, app.auto_view_new, &dark_mode);
    app.apply_client_dark_mode(cx);
    app.refresh_messages(cx);
    Ok(())
}

fn save_settings(app: &mut DesktopApp, cx: &mut Context<DesktopApp>) {
    if app.settings_saving { return; }
    app.settings_error = None;
    if let Err(e) = apply_client_settings_from_inputs(app, cx) {
        app.settings_error = Some(e);
        cx.notify();
        return;
    }
    // User Settings are stored locally like the reference ClientSettingsManager.
    if app.settings_tab.as_ref() == "user" {
        app.pending_toast = Some((true, "Settings saved".into(), "User settings were updated.".into()));
        cx.notify();
        return;
    }
    let payload = match build_payload(app, cx) {
        Ok(p) => p,
        Err(e) => {
            app.settings_error = Some(e);
            cx.notify();
            return;
        }
    };
    app.settings_saving = true;
    app.settings_error = None;
    app.settings_dirty = false;
    let api = app.api.clone();
    let tx = app.tx.clone();
    spawn(tx, async move {
        let result = match api.post_json("/api/Server", &payload).await {
            Ok(_) => api.get_value("/api/Server").await,
            Err(e) => Err(e),
        };
        Msg::SettingsSaved(result)
    });
    cx.notify();
}

fn reload_settings(app: &mut DesktopApp, cx: &mut Context<DesktopApp>) {
    app.settings_error = None;
    app.settings_dirty = false;
    let api = app.api.clone();
    let tx = app.tx.clone();
    spawn(tx, async move { Msg::Server(api.get_value("/api/Server").await.unwrap_or(Value::Null)) });
    cx.notify();
}

pub(crate) fn render_settings(app: &mut DesktopApp, cx: &mut Context<DesktopApp>) -> AnyElement {
    let colors = cx.fluent().colors;
    if !app.settings.is_object() {
        return v_flex().size_full().items_center().justify_center().child(Spinner::new("settings-loading").label("Loading settings…")).into_any_element();
    }
    let editable = app.settings_editable;
    let is_desktop = sbool(&app.settings, "isDesktopApp");
    let current = app.settings_tab.clone();
    let tabs = TabList::new("settings-tabs")
        .small()
        .selected_value(current.clone())
        .on_select(cx.listener(|this, value: &SharedString, _, cx| {
            this.settings_tab = value.clone();
            this.settings_error = None;
            cx.notify();
        }))
        .tabs(CATEGORIES.iter().filter(|(_, _, desktop_only)| !*desktop_only || is_desktop)
            .map(|(value, label, _)| Tab::new(*value).label(*label)));

    let category = current.to_string();
    let mut sections: Vec<AnyElement> = Vec::new();
    let rows_for = |app: &mut DesktopApp, cx: &mut Context<DesktopApp>, category: &str, relay_enabled: bool| -> Vec<AnyElement> {
        FIELDS.iter()
            .filter(|d| d.category == category)
            .filter(|d| category != "relay" || (d.key != "relaySmtpServer" && relay_enabled))
            .map(|def| render_field(app, def, cx))
            .collect()
    };

    match category.as_str() {
        "user" => {
            sections.push(render_user_settings(app, cx));
        }
        "relay" => {
            let relay_locked = !editable || app.settings_locked.contains_key("relaySmtpServer");
            let enabled = app.relay_enabled;
            sections.push(
                h_flex().items_center().justify_between().gap_6().px_3().py_2().rounded_md().border_b_1().border_color(colors.neutral_stroke_1)
                    .child(v_flex().gap_0()
                        .child(h_flex().gap_2().items_center()
                            .child(div().text_sm().child("Message Relay Enabled"))
                            .when(relay_locked, |el| el.child(Badge::new("lock-relaySmtpServer").label("Locked").with_color(BadgeColor::Subtle).small())))
                        .child(div().text_xs().text_color(colors.neutral_foreground_3).child("relaySmtpServer")))
                    .child(Switch::new("switch-relay-enabled").checked(enabled).disabled(relay_locked)
                        .accessibility_label("Message Relay Enabled")
                        .on_change(cx.listener(|this, on: &bool, window, cx| {
                            this.relay_enabled = *on;
                            if !*on {
                                set_text_value(this, "relaySmtpServer", String::new(), window, cx);
                                this.settings_auto_emails.clear();
                            }
                            cx.notify();
                        })))
                    .into_any_element(),
            );
            if enabled {
                sections.extend(rows_for(app, cx, "relay", true));
                let emails_locked = !editable || app.settings_locked.contains_key("relayAutomaticEmails");
                let mut email_rows: Vec<AnyElement> = Vec::new();
                for (i, input) in app.settings_auto_emails.iter().enumerate() {
                    email_rows.push(
                        h_flex().gap_2().items_center().px_3()
                            .child(Input::new(input).w(px(390.)))
                            .child(Button::new(format!("relay-auto-email-remove-{i}")).small().label("Remove").disabled(emails_locked)
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    if i < this.settings_auto_emails.len() {
                                        this.settings_auto_emails.remove(i);
                                        this.settings_dirty = true;
                                        cx.notify();
                                    }
                                })))
                            .into_any_element(),
                    );
                }
                sections.push(
                    v_flex().gap_1().mt_2()
                        .child(h_flex().gap_2().items_center()
                            .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child("Auto-Relay Recipients"))
                            .when(emails_locked, |el| el.child(Badge::new("lock-relayAutomaticEmails").label("Locked").with_color(BadgeColor::Warning).small())))
                        .children(email_rows)
                        .child(Button::new("relay-auto-email-add").small().label("New Auto-Relay Recipient").disabled(emails_locked)
                            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                                add_automatic_email(this, window, cx);
                                this.settings_dirty = true;
                                cx.notify();
                            })))
                        .into_any_element(),
                );
            }
        }
        "users" => {
            let users_locked = !editable || app.settings_locked.contains_key("users");
            let default_locked = !editable || app.settings_locked.contains_key("defaultMailbox");
            sections.push(
                h_flex().gap_2().items_center().px_3().py_2()
                    .child(div().text_sm().child("Web/API, SMTP, IMAP Users:"))
                    .when(users_locked, |el| el.child(Badge::new("lock-users").label("Locked").with_color(BadgeColor::Warning).small()))
                    .into_any_element(),
            );
            let mailbox_names: Vec<SharedString> = std::iter::once("Default".to_string())
                .chain(app.settings_mailboxes.iter().map(|m| m.name.read(cx).value().to_string()))
                .filter(|n| !n.is_empty())
                .map(SharedString::from)
                .collect();
            for i in 0..app.settings_users.len() {
                let username = app.settings_users[i].username.clone();
                let password = app.settings_users[i].password.clone();
                let state = app.settings_users[i].default_mailbox.clone();
                let selected = app.settings_users[i].default_mailbox_value.clone();
                let options: Vec<ListboxOption> = mailbox_names.iter()
                    .map(|n| ListboxOption::new(n.clone(), n.clone()))
                    .collect();
                let default_select = Select::new(format!("user-default-mailbox-{i}"), &state)
                    .small().w(px(150.)).accessibility_label("Default Mailbox")
                    .options(options).selected_value(selected).disabled(default_locked)
                    .on_change(cx.listener(move |this, value: &SharedString, _, cx| {
                        if let Some(row) = this.settings_users.get_mut(i) {
                            row.default_mailbox_value = value.clone();
                            this.settings_dirty = true;
                        }
                        cx.notify();
                    }));
                sections.push(
                    v_flex().gap_2().p_3().rounded_md().border_1().border_color(colors.neutral_stroke_1)
                        .child(h_flex().gap_3().items_end()
                            .child(v_flex().gap_1().flex_1().child(div().text_xs().font_weight(FontWeight::SEMIBOLD).child("Username")).child(Input::new(&username).w_full()))
                            .child(v_flex().gap_1().flex_1().child(div().text_xs().font_weight(FontWeight::SEMIBOLD).child("Password")).child(Input::new(&password).w_full())))
                        .child(h_flex().gap_2().items_end()
                            .child(v_flex().gap_1().child(div().text_xs().font_weight(FontWeight::SEMIBOLD).child("Default Mailbox")).child(div().w(px(150.)).child(default_select)))
                            .child(div().flex_1())
                            .child(Button::new(format!("user-remove-{i}")).small().subtle().icon(IconName::Dismiss).label("Remove").disabled(users_locked)
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    if i < this.settings_users.len() {
                                        this.settings_users.remove(i);
                                        this.settings_dirty = true;
                                        cx.notify();
                                    }
                                }))))
                        .into_any_element(),
                );
            }
            sections.push(
                h_flex().child(Button::new("user-add").small().icon(IconName::Add).label("New User").disabled(users_locked)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.settings_users.push(new_user_row(window, cx));
                        this.settings_dirty = true;
                        cx.notify();
                    })))
                    .into_any_element(),
            );
        }
        "mailboxes" => {
            if let Some(def) = FIELDS.iter().find(|d| d.key == "deliverMessagesToUsersDefaultMailbox") {
                sections.push(render_field(app, def, cx));
            }
            let mailboxes_locked = !editable || app.settings_locked.contains_key("mailboxes");
            sections.push(
                h_flex().gap_2().items_center().px_3().py_2()
                    .child(div().text_sm().child("Mailboxes:"))
                    .when(mailboxes_locked, |el| el.child(Badge::new("lock-mailboxes").label("Locked").with_color(BadgeColor::Warning).small()))
                    .into_any_element(),
            );
            let mailbox_len = app.settings_mailboxes.len();
            for i in 0..mailbox_len {
                let name = app.settings_mailboxes[i].name.clone();
                let recipients = app.settings_mailboxes[i].recipients.clone();
                let header_count = app.settings_mailboxes[i].header_filters.len();
                let source_count = app.settings_mailboxes[i].source_filters.len();
                let mut header_rows: Vec<AnyElement> = Vec::new();
                for fi in 0..header_count {
                    let header = app.settings_mailboxes[i].header_filters[fi].header.clone();
                    let pattern = app.settings_mailboxes[i].header_filters[fi].pattern.clone();
                    header_rows.push(
                        h_flex().gap_2().items_end().p_2().rounded_md().border_1().border_color(colors.neutral_stroke_1)
                            .child(v_flex().gap_1().flex_1().child(div().text_xs().font_weight(FontWeight::SEMIBOLD).child("Header")).child(Input::new(&header).w_full()))
                            .child(v_flex().gap_1().flex_1().child(div().text_xs().font_weight(FontWeight::SEMIBOLD).child("Pattern")).child(Input::new(&pattern).w_full()))
                            .child(Button::new(format!("mailbox-{i}-header-remove-{fi}")).small().subtle().icon(IconName::Dismiss).label("Remove").disabled(mailboxes_locked)
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    if let Some(mb) = this.settings_mailboxes.get_mut(i) {
                                        if fi < mb.header_filters.len() { mb.header_filters.remove(fi); }
                                    }
                                    this.settings_dirty = true;
                                    cx.notify();
                                })))
                            .into_any_element(),
                    );
                }
                let mut source_rows: Vec<AnyElement> = Vec::new();
                for si in 0..source_count {
                    let pattern = app.settings_mailboxes[i].source_filters[si].pattern.clone();
                    source_rows.push(
                        h_flex().gap_2().items_end().p_2().rounded_md().border_1().border_color(colors.neutral_stroke_1)
                            .child(v_flex().gap_1().flex_1().child(div().text_xs().font_weight(FontWeight::SEMIBOLD).child("Pattern")).child(Input::new(&pattern).w_full()))
                            .child(Button::new(format!("mailbox-{i}-source-remove-{si}")).small().subtle().icon(IconName::Dismiss).label("Remove").disabled(mailboxes_locked)
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    if let Some(mb) = this.settings_mailboxes.get_mut(i) {
                                        if si < mb.source_filters.len() { mb.source_filters.remove(si); }
                                    }
                                    this.settings_dirty = true;
                                    cx.notify();
                                })))
                            .into_any_element(),
                    );
                }
                sections.push(
                    v_flex().gap_2().p_3().rounded_md().border_1().border_color(colors.neutral_stroke_1)
                        .child(h_flex().gap_2().items_center()
                            .child(Button::new(format!("mailbox-{i}-up")).small().subtle().icon(IconName::ArrowUp).disabled(mailboxes_locked || i == 0)
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    if i > 0 && i < this.settings_mailboxes.len() { this.settings_mailboxes.swap(i, i - 1); this.settings_dirty = true; }
                                    cx.notify();
                                })))
                            .child(Button::new(format!("mailbox-{i}-down")).small().subtle().icon(IconName::ArrowDown).disabled(mailboxes_locked || i + 1 >= mailbox_len)
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    if i + 1 < this.settings_mailboxes.len() { this.settings_mailboxes.swap(i, i + 1); this.settings_dirty = true; }
                                    cx.notify();
                                })))
                            .child(div().text_base().font_weight(FontWeight::SEMIBOLD).child(format!("Mailbox #{}", i + 1))))
                        .child(h_flex().gap_3().items_end()
                            .child(v_flex().gap_1().flex_1().child(div().text_xs().font_weight(FontWeight::SEMIBOLD).child("Name")).child(Input::new(&name).w_full()))
                            .child(Button::new(format!("mailbox-{i}-delete")).small().icon(IconName::Delete).label("Delete").disabled(mailboxes_locked)
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    if i < this.settings_mailboxes.len() { this.settings_mailboxes.remove(i); this.settings_dirty = true; }
                                    cx.notify();
                                }))))
                        .child(v_flex().gap_1()
                            .child(h_flex().gap_2().items_center().child(div().text_xs().font_weight(FontWeight::SEMIBOLD).child("Recipients")))
                            .child(Input::new(&recipients).w_full())
                            .child(div().text_xs().text_color(colors.neutral_foreground_3).child("Exact: user@example.com | Wildcard: *@example.com | Regex: /pattern/")))
                        .child(v_flex().gap_1()
                            .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).child(if header_count == 0 { "Headers (optional) - No header filters" } else { "Headers (optional)" }))
                            .children(header_rows))
                        .child(
                            Button::new(format!("mailbox-{i}-header-add")).small().icon(IconName::Add).label("Add Header").disabled(mailboxes_locked)
                                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                    if let Some(mb) = this.settings_mailboxes.get_mut(i) { add_header_filter(mb, window, cx); }
                                    this.settings_dirty = true;
                                    cx.notify();
                                })))
                        .child(div().text_xs().text_color(colors.neutral_foreground_3).child("value | *value* | /regex/"))
                        .child(v_flex().gap_1()
                            .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).child(if source_count == 0 { "Source (optional) - No source filters" } else { "Source (optional)" }))
                            .children(source_rows))
                        .child(
                            Button::new(format!("mailbox-{i}-source-add")).small().icon(IconName::Add).label("Add Source").disabled(mailboxes_locked)
                                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                    if let Some(mb) = this.settings_mailboxes.get_mut(i) { add_source_filter(mb, window, cx); }
                                    this.settings_dirty = true;
                                    cx.notify();
                                })))
                        .into_any_element(),
                );
            }
            sections.push(
                h_flex().child(Button::new("mailbox-add").small().icon(IconName::Add).label("New Mailbox").disabled(mailboxes_locked)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.settings_mailboxes.insert(0, new_mailbox_row(window, cx));
                        this.settings_dirty = true;
                        cx.notify();
                    })))
                    .into_any_element(),
            );
        }
        _ => {
            sections.extend(rows_for(app, cx, &category, false));
        }
    }

    let scroll = app.settings_scroll.clone();
    let save_disabled = app.settings_saving || (!editable && category != "user");
    v_flex().size_full().min_h(px(0.)).bg(colors.neutral_background_1)
        .child(
            h_flex().p_4().gap_3().items_center().border_b_1().border_color(colors.neutral_stroke_2)
                .child(v_flex().gap_0()
                    .child(div().text_xl().font_weight(FontWeight::SEMIBOLD).child("Settings"))
                    .child(div().text_xs().text_color(colors.neutral_foreground_3).child("Changes are saved to the user settings file and applied to the running server.")))
                .child(div().flex_1())
                .when(!editable && category != "user", |el| el.child(Badge::new("settings-locked").label("Settings are read-only").with_color(BadgeColor::Warning)))
                .child(Button::new("settings-reload").small().label("Reload").on_click(cx.listener(|this, _: &ClickEvent, _, cx| reload_settings(this, cx))))
                .child(Button::new("settings-save").small().primary().icon(IconName::Save).label(if app.settings_saving { "Saving…" } else { "Save" }).disabled(save_disabled).on_click(cx.listener(|this, _: &ClickEvent, _, cx| save_settings(this, cx)))),
        )
        .when_some(app.settings_error.clone(), |el, e| el.child(div().px_4().pt_3().child(MessageBar::new("settings-error", e).with_intent(MessageBarIntent::Error).title("Error"))))
        .child(div().px_4().pt_2().border_b_1().border_color(colors.neutral_stroke_2).child(tabs))
        .child(
            v_flex().id("settings-scroll").flex_1().min_h(px(0.)).overflow_y_scroll().track_scroll(&scroll)
                .child(
                    v_flex().p_4().gap_2().max_w(px(980.))
                        .children(sections)
                        .child(div().h(px(24.))),
                ),
        )
        .into_any_element()
}

fn set_text_value(app: &mut DesktopApp, key: &str, value: String, window: &mut Window, cx: &mut Context<DesktopApp>) {
    if let Some(input) = app.settings_inputs.get(key).cloned() {
        input.update(cx, |state, cx| state.set_value(value, window, cx));
    }
}

fn render_user_settings(app: &mut DesktopApp, cx: &mut Context<DesktopApp>) -> AnyElement {
    let colors = cx.fluent().colors;
    let auto_view = app.auto_view_new;
    let dark_selected = app.client_dark_mode.clone();
    let dark_select = Select::new("client-dark-mode-select", &app.client_dark_mode_select)
        .small().w(px(220.)).accessibility_label("Dark mode")
        .options([
            ListboxOption::new("follow", "Follow system"),
            ListboxOption::new("dark", "Dark"),
            ListboxOption::new("light", "Light"),
        ])
        .selected_value(dark_selected)
        .on_change(cx.listener(|this, value: &SharedString, _, cx| {
            this.client_dark_mode = value.clone();
            cx.notify();
        }));
    v_flex().gap_1()
        .child(h_flex().items_center().justify_between().gap_6().px_3().py_2().rounded_md().border_b_1().border_color(colors.neutral_stroke_1)
            .child(div().text_sm().child("Page size"))
            .child(h_flex().w(px(220.)).child(Input::new(&app.client_page_size_input).w(px(150.)))))
        .child(h_flex().items_center().justify_between().gap_6().px_3().py_2().rounded_md().border_b_1().border_color(colors.neutral_stroke_1)
            .child(div().text_sm().child("Auto view new messages as they arrive"))
            .child(h_flex().w(px(220.)).justify_end()
                .child(Switch::new("client-auto-view-new").checked(auto_view).accessibility_label("Auto view new messages as they arrive")
                    .on_change(cx.listener(|this, on: &bool, _, cx| { this.auto_view_new = *on; cx.notify(); })))))
        .child(h_flex().items_center().justify_between().gap_6().px_3().py_2().rounded_md().border_b_1().border_color(colors.neutral_stroke_1)
            .child(div().text_sm().child("Dark mode"))
            .child(h_flex().w(px(220.)).child(dark_select)))
        .into_any_element()
}

pub(crate) fn is_expression_field(key: &str) -> bool {
    matches!(key, "credentialsValidationExpression" | "recipientValidationExpression" | "messageValidationExpression" | "commandValidationExpression" | "relayAutomaticRelayExpression")
}

fn render_field(app: &mut DesktopApp, def: &SettingsField, cx: &mut Context<DesktopApp>) -> AnyElement {
    let colors = cx.fluent().colors;
    let locked = !app.settings_editable || app.settings_locked.contains_key(def.key);
    let key = def.key;
    let control: AnyElement = match def.kind {
        FieldKind::Bool => {
            let checked = sbool(&app.settings, key);
            Switch::new(format!("switch-{key}"))
                .checked(checked)
                .disabled(locked)
                .accessibility_label(def.label)
                .on_change(cx.listener(move |this, on: &bool, _, cx| {
                    set_bool(this, key, *on);
                    cx.notify();
                }))
                .into_any_element()
        }
        FieldKind::Select(options) => {
            let selected = sstr(&app.settings, key);
            let state = app.settings_selects.get(key).cloned();
            match state {
                Some(state) => Select::new(format!("select-{key}"), &state)
                    .small()
                    .w(px(240.))
                    .accessibility_label(def.label)
                    .disabled(locked)
                    .options(options.iter().map(|o| ListboxOption::new(*o, *o)))
                    .selected_value(selected)
                    .on_change(cx.listener(move |this, value: &SharedString, _, cx| {
                        set_select(this, key, value.to_string());
                        cx.notify();
                    }))
                    .into_any_element(),
                None => div().into_any_element(),
            }
        }
        _ => match app.settings_inputs.get(key).cloned() {
            Some(state) => {
                let expr_key = if is_expression_field(key) { Some(key) } else { None };
                match expr_key {
                    Some(expr_key) => h_flex().gap_2().items_center()
                        .child(Input::new(&state).w(px(330.)))
                        .child(Button::new(format!("edit-expr-{key}")).small().label("Edit").on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.open_expression_editor(expr_key, window, cx))))
                        .into_any_element(),
                    None => Input::new(&state).w(px(390.)).into_any_element(),
                }
            }
            None => div().into_any_element(),
        },
    };
    let is_bool = matches!(def.kind, FieldKind::Bool);
    let row = h_flex().items_center().justify_between().gap_6().px_3().py_2().rounded_md().border_b_1().border_color(colors.neutral_stroke_1)
        .child(
            v_flex().gap_0().min_w(px(0.))
                .child(h_flex().gap_2().items_center()
                    .child(div().text_sm().child(def.label))
                    .when(locked, |el| el.child(Badge::new(format!("lock-{key}")).label("Locked").with_color(BadgeColor::Subtle).small())))
                .child(div().text_xs().text_color(colors.neutral_foreground_3).child(key)),
        )
        .child(if is_bool {
            h_flex().w(px(160.)).justify_end().child(control).into_any_element()
        } else {
            h_flex().w(px(390.)).child(control).into_any_element()
        });
    row.into_any_element()
}
