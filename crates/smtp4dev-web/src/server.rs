//! Server DTO + settings update and auth helpers shared by API handlers.
use anyhow::{anyhow, bail, Result};
use smtp4dev_core::config::{self, Settings, TlsMode};
use smtp4dev_core::model::*;
use smtp4dev_core::runtime::AppState;
use std::sync::atomic::Ordering;
use std::sync::Arc;

pub fn first_lower(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_ascii_lowercase().to_string() + chars.as_str(),
        None => String::new(),
    }
}

pub fn locked_key_from_cli_path(path: &str) -> Option<String> {
    let (section, prop) = path.split_once('.')?;
    let json_prop = first_lower(prop);
    let out = match section {
        "ServerOptions" => json_prop,
        "RelayOptions" => first_lower(&format!("Relay{prop}")),
        "DesktopOptions" => first_lower(&format!("Desktop{prop}")),
        "ClientOptions" => json_prop,
        _ => return None,
    };
    Some(out)
}

const SERVER_ENV_PROPS: &[&str] = &[
    "Urls", "Port", "AllowRemoteConnections", "BindAddress", "Database", "NumberOfMessagesToKeep",
    "NumberOfSessionsToKeep", "BasePath", "TlsMode", "Pop3TlsMode", "SslProtocols", "TlsCipherSuites",
    "TlsCertificateStoreThumbprint", "TlsCertificate", "TlsCertificatePrivateKey", "TlsCertificatePassword",
    "HostName", "ImapPort", "Pop3Port", "Pop3SecureConnectionRequired", "RecreateDb", "LockSettings", "DisableMessageSanitisation",
    "CredentialsValidationExpression", "AuthenticationRequired", "SecureConnectionRequired",
    "SmtpAllowAnyCredentials", "RecipientValidationExpression", "MessageValidationExpression",
    "CommandValidationExpression", "DisableIPv6", "Users", "WebAuthenticationRequired",
    "DeliverMessagesToUsersDefaultMailbox", "SmtpEnabledAuthTypesWhenNotSecureConnection",
    "SmtpEnabledAuthTypesWhenSecureConnection", "Mailboxes", "HtmlValidateConfig", "DisableHtmlValidation",
    "DisableHtmlCompatibilityCheck", "SpamScoringEnabled", "SpamScoringConfigPath", "MaxMessageSize",
    "DeliverToStdout", "ExitAfterMessages", "OAuth2Authority", "OAuth2Audience", "OAuth2Issuer",
];

const RELAY_ENV_PROPS: &[&str] = &[
    "SmtpServer", "SmtpPort", "TlsMode", "AutomaticEmails", "AutomaticRelayExpression", "SenderAddress",
    "Login", "Password", "SslCipherSuitesPolicy", "CheckCertificateRevocation",
];

/// RelayOptionsSource properties that are always non-null when its configuration
/// section exists (its initialized defaults and computed helper properties).
const RELAY_BASE_LOCKED: &[&str] = &[
    "relayIsEnabled", "relaySslCipherSuitesPolicy", "relayCheckCertificateRevocation",
    "relayAutomaticEmails", "relaySenderAddress", "relayLogin", "relayPassword",
    "relayAutomaticEmailsString",
];

pub fn relay_base_locked_keys() -> &'static [&'static str] {
    RELAY_BASE_LOCKED
}

fn find_canonical<'a>(list: &[&'a str], name: &str) -> Option<&'a str> {
    list.iter().copied().find(|p| p.eq_ignore_ascii_case(name))
}

pub fn compute_env_locked() -> std::collections::BTreeMap<String, String> {
    let mut out = std::collections::BTreeMap::new();
    let mut relay_section_present = false;
    for (k, _) in std::env::vars() {
        let norm = k.replace("__", ":");
        let mut parts = norm.split(':');
        let section = parts.next().unwrap_or("");
        let prop = parts.next().unwrap_or("");
        if prop.is_empty() { continue; }
        if section.eq_ignore_ascii_case("ServerOptions") {
            if let Some(canon) = find_canonical(SERVER_ENV_PROPS, prop) {
                out.insert(first_lower(canon), "Specified using command line option or environment variable".into());
            }
        } else if section.eq_ignore_ascii_case("RelayOptions") {
            relay_section_present = true;
            if let Some(canon) = find_canonical(RELAY_ENV_PROPS, prop) {
                out.insert(first_lower(&format!("Relay{canon}")), "Specified using command line option or environment variable".into());
            }
        }
        // DesktopOptionsSource.MinimiseToTrayIcon is a public field, so the reference
        // reflection-based lock discovery does not include it.
    }
    if relay_section_present {
        for key in RELAY_BASE_LOCKED {
            out.insert((*key).to_string(), "Specified using command line option or environment variable".into());
        }
    }
    if std::env::var("DOTNET_RUNNING_IN_CONTAINER").map(|v| v.eq_ignore_ascii_case("true")).unwrap_or(false) {
        for k in ["port", "imapPort", "allowRemoteConnections"] {
            out.insert(k.into(), "Running in a container. Change this port mapping in the container host.".into());
        }
    }
    out
}

pub async fn build_server_dto(state: &AppState, current_user: Option<&str>) -> ServerDto {
    let s = state.settings.read().await;
    let opts = &s.server;
    let editable = !state.all_locked.load(Ordering::SeqCst) && state.is_editable_file.load(Ordering::SeqCst);
    let mut locked = state.locked_settings.read().await.clone();
    if !editable {
        for key in ["settingsAreEditable", "lockedSettings", "isRunning", "exception", "port", "hostName", "allowRemoteConnections", "bindAddress", "numberOfMessagesToKeep", "numberOfSessionsToKeep", "imapPort", "pop3Port", "pop3TlsMode", "pop3SecureConnectionRequired", "disableMessageSanitisation", "tlsMode", "authenticationRequired", "credentialsValidationExpression", "secureConnectionRequired", "recipientValidationExpression", "messageValidationExpression", "disableIPv6", "users", "mailboxes", "relaySmtpServer", "relaySmtpPort", "relayAutomaticEmails", "relaySenderAddress", "relayLogin", "relayPassword", "relayTlsMode", "relayAutomaticRelayExpression", "webAuthenticationRequired", "deliverMessagesToUsersDefaultMailbox", "desktopMinimiseToTrayIcon", "isDesktopApp", "smtpAllowAnyCredentials", "smtpEnabledAuthTypesWhenSecureConnection", "smtpEnabledAuthTypesWhenNotSecureConnection", "currentUserName", "currentUserDefaultMailboxName", "htmlValidateConfig", "disableHtmlValidation", "disableHtmlCompatibilityCheck", "spamScoringEnabled", "spamScoringConfigPath", "commandValidationExpression", "oAuth2Authority", "oAuth2Audience", "oAuth2Issuer"] {
            locked.insert(key.into(), "All settings are locked.".into());
        }
    }
    let current_user_name = if opts.web_authentication_required { current_user.map(String::from) } else { None };
    let current_user_default = current_user_name.as_ref().and_then(|u| opts.users.iter().find(|x| x.username.eq_ignore_ascii_case(u)).map(|x| x.default_mailbox.clone())).unwrap_or_else(|| "Default".into());
    let split_auth = |raw: &str| raw.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect::<Vec<_>>();
    ServerDto {
        settings_are_editable: editable,
        locked_settings: locked.clone(),
        is_running: state.is_running.load(Ordering::SeqCst),
        exception: state.exception.read().await.clone(),
        port: state.smtp_port.load(Ordering::SeqCst) as i32,
        host_name: opts.host_name.clone(),
        allow_remote_connections: opts.allow_remote_connections,
        bind_address: opts.bind_address.clone(),
        number_of_messages_to_keep: opts.number_of_messages_to_keep,
        number_of_sessions_to_keep: opts.number_of_sessions_to_keep,
        imap_port: state.imap_port.read().await.map(|p| p as i32).or(opts.imap_port),
        pop3_port: state.pop3_port.read().await.map(|p| p as i32).or(opts.pop3_port),
        pop3_tls_mode: opts.pop3_tls_mode.as_str().into(),
        pop3_secure_connection_required: opts.pop3_secure_connection_required,
        disable_message_sanitisation: opts.disable_message_sanitisation,
        tls_mode: opts.tls_mode.as_str().into(),
        authentication_required: opts.authentication_required,
        credentials_validation_expression: opts.credentials_validation_expression.clone(),
        secure_connection_required: opts.secure_connection_required,
        recipient_validation_expression: opts.recipient_validation_expression.clone(),
        message_validation_expression: opts.message_validation_expression.clone(),
        disable_ipv6: opts.disable_ipv6,
        users: opts.users.clone(),
        mailboxes: opts.mailboxes.clone(),
        relay_smtp_server: s.relay.smtp_server.clone(),
        relay_smtp_port: s.relay.smtp_port,
        relay_automatic_emails: s.relay.automatic_emails.iter().filter(|e| !e.trim().is_empty()).cloned().collect(),
        relay_sender_address: s.relay.sender_address.clone(),
        relay_login: s.relay.login.clone(),
        relay_password: if editable && !locked.contains_key("relayPassword") { Some(s.relay.password.clone()) } else { None },
        relay_tls_mode: s.relay.tls_mode.clone(),
        relay_automatic_relay_expression: s.relay.automatic_relay_expression.clone(),
        web_authentication_required: opts.web_authentication_required,
        deliver_messages_to_users_default_mailbox: opts.deliver_messages_to_users_default_mailbox,
        desktop_minimise_to_tray_icon: s.desktop.minimise_to_tray_icon,
        is_desktop_app: state.desktop_app,
        smtp_allow_any_credentials: opts.smtp_allow_any_credentials,
        smtp_enabled_auth_types_when_secure_connection: split_auth(&opts.smtp_enabled_auth_types_when_secure_connection),
        smtp_enabled_auth_types_when_not_secure_connection: split_auth(&opts.smtp_enabled_auth_types_when_not_secure_connection),
        current_user_name,
        current_user_default_mailbox_name: current_user_default,
        html_validate_config: opts.html_validate_config.clone(),
        disable_html_validation: opts.disable_html_validation,
        disable_html_compatibility_check: opts.disable_html_compatibility_check,
        spam_scoring_enabled: opts.spam_scoring_enabled,
        spam_scoring_config_path: Some(opts.spam_scoring_config_path.clone()),
        command_validation_expression: opts.command_validation_expression.clone(),
        oauth2_authority: opts.oauth2_authority.clone(),
        oauth2_audience: opts.oauth2_audience.clone(),
        oauth2_issuer: opts.oauth2_issuer.clone(),
    }
}

fn equals_old(s: &ServerDto, new: &ServerDto, key: &str) -> bool {
    let old_v = serde_json::to_value(s).unwrap_or_default();
    let new_v = serde_json::to_value(new).unwrap_or_default();
    let get = |v: &serde_json::Value, k: &str| -> Option<serde_json::Value> {
        v.as_object()?.iter().find(|(name, _)| name.eq_ignore_ascii_case(k)).map(|(_, val)| val.clone())
    };
    get(&old_v, key) == get(&new_v, key)
}

pub async fn apply_server_update(state: &Arc<AppState>, update: ServerDto) -> std::result::Result<(), (u16, String)> {
    let editable = !state.all_locked.load(Ordering::SeqCst) && state.is_editable_file.load(Ordering::SeqCst);
    if !editable { return Err((401, "Settings are locked".into())); }
    let current = build_server_dto(state, None).await;
    let locked = state.locked_settings.read().await.clone();
    for (key, reason) in &locked {
        if !equals_old(&current, &update, key) {
            return Err((401, format!("The property '{key}' is locked because '{reason}'")));
        }
    }
    let old_settings = state.settings.read().await.clone();
    let mut server = old_settings.server.clone();
    // Full-object update: fields omitted in JSON deserialize to Rust defaults; value reconciliation.
    server.port = update.port;
    server.allow_remote_connections = update.allow_remote_connections;
    server.bind_address = update.bind_address.clone();
    server.number_of_messages_to_keep = update.number_of_messages_to_keep;
    server.number_of_sessions_to_keep = update.number_of_sessions_to_keep;
    server.imap_port = update.imap_port;
    server.pop3_port = update.pop3_port;
    server.pop3_tls_mode = TlsMode::parse(&update.pop3_tls_mode).map_err(|e| (400, e.to_string()))?;
    server.pop3_secure_connection_required = update.pop3_secure_connection_required;
    server.disable_message_sanitisation = update.disable_message_sanitisation;
    server.tls_mode = TlsMode::parse(&update.tls_mode).map_err(|e| (400, e.to_string()))?;
    server.authentication_required = update.authentication_required;
    server.credentials_validation_expression = update.credentials_validation_expression.clone();
    server.secure_connection_required = update.secure_connection_required;
    server.recipient_validation_expression = update.recipient_validation_expression.clone();
    server.message_validation_expression = update.message_validation_expression.clone();
    server.command_validation_expression = update.command_validation_expression.clone();
    server.disable_ipv6 = update.disable_ipv6;
    server.users = update.users.clone();
    server.mailboxes = update.mailboxes.clone();
    server.web_authentication_required = update.web_authentication_required;
    server.deliver_messages_to_users_default_mailbox = update.deliver_messages_to_users_default_mailbox;
    server.smtp_allow_any_credentials = update.smtp_allow_any_credentials;
    server.smtp_enabled_auth_types_when_secure_connection = update.smtp_enabled_auth_types_when_secure_connection.join(",");
    server.smtp_enabled_auth_types_when_not_secure_connection = update.smtp_enabled_auth_types_when_not_secure_connection.join(",");
    server.html_validate_config = update.html_validate_config.clone();
    server.disable_html_validation = update.disable_html_validation;
    server.disable_html_compatibility_check = update.disable_html_compatibility_check;
    server.spam_scoring_enabled = update.spam_scoring_enabled;
    server.spam_scoring_config_path = update.spam_scoring_config_path.clone().unwrap_or_default();
    server.oauth2_authority = update.oauth2_authority.clone();
    server.oauth2_audience = update.oauth2_audience.clone();
    server.oauth2_issuer = update.oauth2_issuer.clone();
    server.host_name = update.host_name.clone();

    let relay = smtp4dev_core::config::RelayOptions {
        smtp_server: update.relay_smtp_server.clone(),
        smtp_port: update.relay_smtp_port,
        tls_mode: update.relay_tls_mode.clone(),
        automatic_emails: update.relay_automatic_emails.clone(),
        automatic_relay_expression: update.relay_automatic_relay_expression.clone(),
        sender_address: update.relay_sender_address.clone(),
        login: update.relay_login.clone(),
        password: update.relay_password.clone().unwrap_or_else(|| old_settings.relay.password.clone()),
        ..old_settings.relay.clone()
    };
    if !(1..=65535).contains(&relay.smtp_port) { return Err((400, "Relay SmtpPort must be between 1 and 65535.".into())); }
    if !(0..=65535).contains(&server.port) { return Err((400, "Port must be between 0 and 65535.".into())); }
    let desktop = smtp4dev_core::config::DesktopOptions { minimise_to_tray_icon: update.desktop_minimise_to_tray_icon };

    let mut new_settings = old_settings.clone();
    new_settings.server = server;
    new_settings.relay = relay;
    new_settings.desktop = desktop;
    // Persist to the user's appsettings.json and reload raw view.
    if let Err(e) = config::persist_settings(&old_settings, &update) {
        return Err((500, format!("Failed saving settings: {e}")));
    }
    if let Some(settings_path) = config::get_editable_settings_path(new_settings.no_user_settings) {
        if let Ok(text) = std::fs::read_to_string(settings_path) {
            if let Ok(raw) = config::parse_jsonc(&text) { new_settings.raw = raw; }
        }
    }
    // Rebuild runtime options from the persisted raw settings while retaining data paths.
    if let Ok(rebuilt) = config::reload_settings_from_raw(&new_settings) {
        new_settings.server = rebuilt.server;
        new_settings.relay = rebuilt.relay;
        new_settings.desktop = rebuilt.desktop;
        new_settings.client = rebuilt.client;
    }
    let should_run = update.is_running;
    {
        let mut guard = state.settings.write().await;
        *guard = new_settings;
    }
    state.on_settings_changed().await;
    if should_run {
        if !state.is_running.load(Ordering::SeqCst) {
            state.restart_servers().await;
        } else {
            state.restart_servers().await;
        }
    } else {
        state.stop_servers().await;
    }
    // Rspamd config path requires restart in .NET; runtime stays as initialized.
    Ok(())
}
