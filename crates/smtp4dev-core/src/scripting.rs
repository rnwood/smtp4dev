//! JavaScript expression host compatible with smtp4dev's Jint scripting features, implemented
//! with Boa (pure Rust). Expressions are evaluated as scripts; the final expression value is used.
use crate::config::{RelayOptions, ServerOptions};
use boa_engine::{js_string, Context, JsValue, NativeFunction, Script, Source};
use serde_json::{json, Value};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthResult { Success, Failure, TemporaryFailure }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptSmtpResponse { pub code: u16, pub message: String }

impl ScriptSmtpResponse {
    pub fn new(code: u16, message: impl Into<String>) -> Self { Self { code, message: message.into() } }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptEffect {
    Value(Value),
    Error(u16, String),
    Disconnect,
}

#[derive(Debug, Clone)]
pub struct ScriptingHost {
    pub automatic_relay_expression: String,
    pub credentials_validation_expression: String,
    pub recipient_validation_expression: String,
    pub message_validation_expression: String,
    pub command_validation_expression: String,
}

impl ScriptingHost {
    /// Mirrors `ScriptingHost.ParseScripts`/`ParseScript`: scripts are parsed when
    /// options change and a syntax error disables the hook (source reset to "").
    fn parse_at_load(expression: Option<String>) -> String {
        let expression = expression.unwrap_or_default();
        if expression.trim().is_empty() {
            return String::new();
        }
        let mut context = Context::default();
        match Script::parse(Source::from_bytes(expression.as_str()), None, &mut context) {
            Ok(_) => expression,
            Err(_) => String::new(),
        }
    }

    pub fn new(server: &ServerOptions, relay: &RelayOptions) -> Self {
        Self {
            automatic_relay_expression: Self::parse_at_load(relay.automatic_relay_expression.clone()),
            credentials_validation_expression: Self::parse_at_load(server.credentials_validation_expression.clone()),
            recipient_validation_expression: Self::parse_at_load(server.recipient_validation_expression.clone()),
            message_validation_expression: Self::parse_at_load(server.message_validation_expression.clone()),
            command_validation_expression: Self::parse_at_load(server.command_validation_expression.clone()),
        }
    }

    pub fn has_validate_message(&self) -> bool { !self.message_validation_expression.trim().is_empty() }
    pub fn has_validate_command(&self) -> bool { !self.command_validation_expression.trim().is_empty() }

    fn eval(&self, expression: &str, vars: Value) -> Result<ScriptEffect, String> {
        if expression.trim().is_empty() {
            return Err("empty".into());
        }
        let mut ctx = Context::default();
        let _ = ctx.register_global_builtin_callable(
            js_string!("__smtp4dev_random"),
            2,
            NativeFunction::from_copy_closure(|_, args, _| {
                let min = args.first().and_then(JsValue::as_number).unwrap_or(0.0) as i32;
                let max = args.get(1).and_then(JsValue::as_number).unwrap_or(0.0) as i32;
                let v = if max > min { min + (rand::random::<u32>() % (max - min) as u32) as i32 } else { min };
                Ok(JsValue::from(v))
            }),
        );
        let _ = ctx.register_global_builtin_callable(
            js_string!("__smtp4dev_delay"),
            1,
            NativeFunction::from_copy_closure(|_, args, _| {
                let seconds = args.first().and_then(JsValue::as_number).unwrap_or(0.0);
                if seconds < 0.0 {
                    std::thread::sleep(Duration::from_secs(365 * 24 * 3600));
                } else {
                    std::thread::sleep(Duration::from_secs_f64(seconds));
                }
                Ok(JsValue::from(true))
            }),
        );
        // Standard API wrappers mirroring ScriptingHost.AddStandardApi.
        let prelude = r#"
function random(minValue, maxValue) { return __smtp4dev_random(minValue, maxValue); }
function delay(seconds) { __smtp4dev_delay(seconds); return true; }
function error(code, message) {
  var c = (code === undefined || code === null) ? 554 : Number(code);
  var m = (message === undefined || message === null) ? '' : String(message);
  var enc = encodeURIComponent(m).replace(/[!'()*]/g, function (ch) {
    return '%' + ch.charCodeAt(0).toString(16).toUpperCase();
  });
  throw '__SMTP4DEV_ERROR__' + c + '__' + enc;
}
function disconnect() { throw '__SMTP4DEV_DISCONNECT__'; }
function throttle(bps) { globalThis.__smtp4dev_throttle = Number(bps); return true; }
"#;
        if let Err(e) = ctx.eval(Source::from_bytes(prelude)) {
            return Err(format!("standard API failed: {e}"));
        }
        // Jint exposes .NET object properties case-insensitively (e.g. both
        // `credentials.Username` and `credentials.username` work). Mirror that by
        // adding PascalCase aliases alongside the camelCase JSON keys.
        let mut vars = vars;
        add_pascal_aliases(&mut vars);
        if let Value::Object(map) = vars {
            let global = ctx.global_object();
            for (k, v) in map {
                let jsv = JsValue::from_json(&v, &mut ctx).unwrap_or_else(|_| JsValue::undefined());
                let _ = global.set(js_string!(k.as_str()), jsv, false, &mut ctx);
            }
        }
        match ctx.eval(Source::from_bytes(expression)) {
            Ok(v) => {
                let json_value = v.to_json(&mut ctx).ok().flatten().unwrap_or(Value::Null);
                Ok(ScriptEffect::Value(json_value))
            }
            Err(e) => {
                let text = e.to_string();
                if let Some(idx) = text.find("__SMTP4DEV_ERROR__") {
                    let rest = &text[idx + "__SMTP4DEV_ERROR__".len()..];
                    // Boa appends a stack trace and may quote the thrown value; the
                    // percent-encoded message never contains quotes or newlines.
                    let first_line = rest.split(['\n', '\r']).next().unwrap_or(rest);
                    if let Some((code, msg)) = first_line.split_once("__") {
                        let msg = msg.trim_end_matches(['\'', '"', '\\']);
                        return Ok(ScriptEffect::Error(code.parse().unwrap_or(554), percent_decode(msg)));
                    }
                }
                if text.contains("__SMTP4DEV_DISCONNECT__") {
                    return Ok(ScriptEffect::Disconnect);
                }
                Err(text)
            }
        }
    }

    pub fn validate_credentials(&self, credentials: Value, session: Value) -> CredentialAction {
        if self.credentials_validation_expression.trim().is_empty() { return CredentialAction::NoScript; }
        match self.eval(&self.credentials_validation_expression, json!({"credentials": credentials, "session": session})) {
            Ok(ScriptEffect::Value(v)) => CredentialAction::Result(if js_truthy(&v) { AuthResult::Success } else { AuthResult::Failure }),
            Ok(ScriptEffect::Error(code, msg)) => CredentialAction::Response(ScriptSmtpResponse::new(code, msg)),
            Ok(ScriptEffect::Disconnect) => CredentialAction::Disconnect,
            Err(_) => CredentialAction::Result(AuthResult::TemporaryFailure),
        }
    }

    pub fn validate_recipient(&self, recipient: &str, session: Value) -> HookAction {
        if self.recipient_validation_expression.trim().is_empty() { return HookAction::Accept; }
        match self.eval(&self.recipient_validation_expression, json!({"recipient": recipient, "session": session})) {
            Ok(ScriptEffect::Value(v)) if js_truthy(&v) => HookAction::Accept,
            Ok(ScriptEffect::Value(_)) => HookAction::Response(ScriptSmtpResponse::new(550, "Recipient rejected")),
            Ok(ScriptEffect::Error(code, msg)) => HookAction::Response(ScriptSmtpResponse::new(code, msg)),
            Ok(ScriptEffect::Disconnect) => HookAction::Disconnect,
            Err(_) => HookAction::Response(ScriptSmtpResponse::new(550, "Recipient rejected")),
        }
    }

    fn validate_object(&self, expression: &str, vars: Value, number_text: &str, false_text: &str, runtime_text: &str) -> HookAction {
        if expression.trim().is_empty() { return HookAction::Accept; }
        match self.eval(expression, vars) {
            Ok(ScriptEffect::Value(Value::Null)) => HookAction::Accept,
            Ok(ScriptEffect::Value(v)) => {
                if let Some(n) = v.as_f64() {
                    // C# casts the Jint number to int.
                    return HookAction::Response(ScriptSmtpResponse::new((n as i64) as u16, number_text));
                }
                if let Some(s) = v.as_str() {
                    return HookAction::Response(ScriptSmtpResponse::new(554, s));
                }
                if let Some(b) = v.as_bool() {
                    if b { HookAction::Accept } else { HookAction::Response(ScriptSmtpResponse::new(554, false_text)) }
                } else {
                    // Arrays/objects/functions are truthy in Jint's AsBoolean().
                    HookAction::Accept
                }
            }
            Ok(ScriptEffect::Error(code, msg)) => HookAction::Response(ScriptSmtpResponse::new(code, msg)),
            Ok(ScriptEffect::Disconnect) => HookAction::Disconnect,
            Err(_) => HookAction::Response(ScriptSmtpResponse::new(554, runtime_text)),
        }
    }

    pub fn validate_command(&self, command: Value, session: Value) -> HookAction {
        self.validate_object(
            &self.command_validation_expression,
            json!({"command": command, "session": session}),
            "Command rejected by CommandValidationExpression",
            // Reference typo: the command hook's false response says "Message rejected".
            "Message rejected by CommandValidationExpression",
            "CommandValidationExpression failed",
        )
    }

    pub fn validate_message(&self, message: Value, session: Value) -> HookAction {
        self.validate_object(
            &self.message_validation_expression,
            json!({"message": message, "session": session}),
            "Message rejected by MessageValidationExpression",
            "Message rejected by MessageValidationExpression",
            "MessageValidationExpression failed",
        )
    }

    pub fn get_auto_relay_recipients(&self, message: Value, recipient: &str, session: Value) -> Vec<String> {
        if self.automatic_relay_expression.trim().is_empty() { return Vec::new(); }
        match self.eval(&self.automatic_relay_expression, json!({"message": message, "recipient": recipient, "session": session})) {
            Ok(ScriptEffect::Value(Value::Null)) => Vec::new(),
            Ok(ScriptEffect::Value(Value::String(s))) => if s.is_empty() { Vec::new() } else { vec![s] },
            Ok(ScriptEffect::Value(Value::Array(a))) => a.into_iter().map(|v| match v { Value::String(s) => s, Value::Number(n) => n.to_string(), Value::Bool(b) => b.to_string(), _ => String::new() }).filter(|s| !s.is_empty()).collect(),
            // Jint's result.AsBoolean() accepts any truthy value (bool true,
            // non-zero number, object) as "relay to this recipient".
            Ok(ScriptEffect::Value(v)) if js_truthy(&v) => vec![recipient.to_string()],
            _ => Vec::new(),
        }
    }
}

/// Result of command/message/recipient validation hooks. `Accept` lets the
/// command proceed; `Disconnect` closes the connection without a response
/// (reference `ConnectionUnexpectedlyClosedException`); `Response` writes the
/// supplied SMTP response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HookAction {
    Accept,
    Response(ScriptSmtpResponse),
    Disconnect,
}

/// Result of the credentials validation hook. `NoScript` means no script is
/// configured (or it was disabled by a parse error), so normal validation runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CredentialAction {
    NoScript,
    Result(AuthResult),
    Response(ScriptSmtpResponse),
    Disconnect,
}

/// Adds a PascalCase alias for every camelCase key recursively so scripts can
/// access injected objects using either .NET property names or camelCase names.
fn add_pascal_aliases(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for v in map.values_mut() {
                add_pascal_aliases(v);
            }
            let snapshot: Vec<(String, Value)> = map.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            for (k, v) in snapshot {
                let mut chars = k.chars();
                let Some(first) = chars.next() else { continue };
                let alias = first.to_ascii_uppercase().to_string() + chars.as_str();
                if !map.contains_key(&alias) {
                    map.insert(alias, v);
                }
            }
        }
        Value::Array(items) => {
            for item in items {
                add_pascal_aliases(item);
            }
        }
        _ => {}
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn js_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// Validates the five configured hook scripts at startup. The reference
/// ScriptingHost constructor calls Jint's Engine.PrepareScript, which throws
/// ScriptPreparationException on malformed expressions and aborts startup.
pub fn validate_script_syntax(server: &ServerOptions, relay: &RelayOptions) -> std::result::Result<(), String> {
    let entries = [
        ("AutomaticRelayExpression", relay.automatic_relay_expression.clone()),
        ("CredentialsValidationExpression", server.credentials_validation_expression.clone()),
        ("RecipientValidationExpression", server.recipient_validation_expression.clone()),
        ("MessageValidationExpression", server.message_validation_expression.clone()),
        ("CommandValidationExpression", server.command_validation_expression.clone()),
    ];
    for (name, expression) in entries {
        let Some(expression) = expression else { continue };
        if expression.trim().is_empty() { continue; }
        let mut context = Context::default();
        if let Err(e) = Script::parse(Source::from_bytes(expression.as_str()), None, &mut context) {
            return Err(format!("{name}: {e}"));
        }
    }
    Ok(())
}

/// Syntax-checks a JavaScript expression the same way the reference expression editor
/// validates with `new Function('return ' + expression)`.
pub fn validate_js_expression(expression: &str) -> std::result::Result<(), String> {
    let mut context = Context::default();
    let source = format!("(function(){{ return {expression}; }})");
    match context.eval(Source::from_bytes(&source)) {
        Ok(_) => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}


#[cfg(test)]
mod validation_tests {
    use super::*;

    #[test]
    fn expression_syntax_validation_matches_reference_rules() {
        assert!(validate_js_expression("").is_ok());
        assert!(validate_js_expression("credentials.Type == 'USERNAME_PASSWORD' && credentials.username == 'rob'").is_ok());
        assert!(validate_js_expression("!message.subject.includes(\"19\")").is_ok());
        assert!(validate_js_expression("message.subject.includes(\"19\") ? 441 : null").is_ok());
        assert!(validate_js_expression("recipient.replace(/@mailinator.com$/,'@smtp4dev.com')").is_ok());
        assert!(validate_js_expression("command.Verb == \"HELO\" && command.ArgumentsText == \"rob\" ? error(123, \"x\") : null").is_ok());
        // The reference validates with `new Function('return ' + expression)`, so statements
        // and unterminated expressions are syntax errors.
        assert!(validate_js_expression("message.subject.includes(").is_err());
        assert!(validate_js_expression("return true").is_err());
    }
}


#[cfg(test)]
mod scripting_hook_tests {
    use super::*;
    use crate::config::{RelayOptions, ServerOptions};

    fn host(server: ServerOptions) -> ScriptingHost {
        ScriptingHost::new(&server, &RelayOptions::default())
    }

    #[test]
    fn invalid_scripts_are_disabled_at_load() {
        let mut s = ServerOptions::default();
        s.command_validation_expression = Some("command.Verb === ".into());
        s.message_validation_expression = Some("message.subject.includes(".into());
        s.recipient_validation_expression = Some("recipient.includes(".into());
        s.credentials_validation_expression = Some("credentials.username ==".into());
        let h = host(s);
        assert!(!h.has_validate_command());
        assert!(!h.has_validate_message());
        assert_eq!(h.validate_command(json!({"verb":"EHLO"}), json!({})), HookAction::Accept);
        assert_eq!(h.validate_recipient("a@b", json!({})), HookAction::Accept);
        assert_eq!(h.validate_credentials(json!({"username":"x"}), json!({})), CredentialAction::NoScript);
    }

    #[test]
    fn startup_validation_rejects_malformed_scripts() {
        let mut s = ServerOptions::default();
        assert!(validate_script_syntax(&s, &RelayOptions::default()).is_ok());
        s.command_validation_expression = Some("command.Verb === ".into());
        assert!(validate_script_syntax(&s, &RelayOptions::default()).is_err());
    }

    #[test]
    fn command_and_message_hook_wording() {
        let mut s = ServerOptions::default();
        s.command_validation_expression = Some("false".into());
        s.message_validation_expression = Some("false".into());
        let h = host(s);
        assert_eq!(h.validate_command(json!({}), json!({})), HookAction::Response(ScriptSmtpResponse::new(554, "Message rejected by CommandValidationExpression")));
        assert_eq!(h.validate_message(json!({}), json!({})), HookAction::Response(ScriptSmtpResponse::new(554, "Message rejected by MessageValidationExpression")));

        let mut s = ServerOptions::default();
        s.command_validation_expression = Some("441".into());
        s.message_validation_expression = Some("442".into());
        let h = host(s);
        assert_eq!(h.validate_command(json!({}), json!({})), HookAction::Response(ScriptSmtpResponse::new(441, "Command rejected by CommandValidationExpression")));
        assert_eq!(h.validate_message(json!({}), json!({})), HookAction::Response(ScriptSmtpResponse::new(442, "Message rejected by MessageValidationExpression")));

        let mut s = ServerOptions::default();
        s.command_validation_expression = Some("error(451, 'custom!')".into());
        s.message_validation_expression = Some("'nope custom'".into());
        let h = host(s);
        assert_eq!(h.validate_command(json!({}), json!({})), HookAction::Response(ScriptSmtpResponse::new(451, "custom!")));
        assert_eq!(h.validate_message(json!({}), json!({})), HookAction::Response(ScriptSmtpResponse::new(554, "nope custom")));
    }

    #[test]
    fn automatic_relay_truthy_values_match_jint_boolean() {
        let mut r = RelayOptions::default();
        r.automatic_relay_expression = Some("1".into());
        let h = ScriptingHost::new(&ServerOptions::default(), &r);
        assert_eq!(h.get_auto_relay_recipients(json!({}), "a@b", json!({})), vec!["a@b".to_string()]);
        r.automatic_relay_expression = Some("0".into());
        let h = ScriptingHost::new(&ServerOptions::default(), &r);
        assert!(h.get_auto_relay_recipients(json!({}), "a@b", json!({})).is_empty());
    }

    #[test]
    fn runtime_errors_and_disconnect() {
        let mut s = ServerOptions::default();
        s.command_validation_expression = Some("missingGlobal.foo".into());
        s.message_validation_expression = Some("missingGlobal.foo".into());
        s.recipient_validation_expression = Some("missingGlobal.foo".into());
        s.credentials_validation_expression = Some("missingGlobal.foo".into());
        let h = host(s);
        assert_eq!(h.validate_command(json!({}), json!({})), HookAction::Response(ScriptSmtpResponse::new(554, "CommandValidationExpression failed")));
        assert_eq!(h.validate_message(json!({}), json!({})), HookAction::Response(ScriptSmtpResponse::new(554, "MessageValidationExpression failed")));
        assert_eq!(h.validate_recipient("a@b", json!({})), HookAction::Response(ScriptSmtpResponse::new(550, "Recipient rejected")));
        assert_eq!(h.validate_credentials(json!({}), json!({})), CredentialAction::Result(AuthResult::TemporaryFailure));

        let mut s = ServerOptions::default();
        s.command_validation_expression = Some("disconnect()".into());
        s.recipient_validation_expression = Some("disconnect()".into());
        s.credentials_validation_expression = Some("disconnect()".into());
        let h = host(s);
        assert_eq!(h.validate_command(json!({}), json!({})), HookAction::Disconnect);
        assert_eq!(h.validate_recipient("a@b", json!({})), HookAction::Disconnect);
        assert_eq!(h.validate_credentials(json!({}), json!({})), CredentialAction::Disconnect);
    }
}


#[cfg(test)]
mod alias_tests {
    use super::*;
    use crate::config::{RelayOptions, ServerOptions};

    #[test]
    fn injected_objects_support_pascal_and_camel_case_properties() {
        let mut s = ServerOptions::default();
        s.credentials_validation_expression = Some("credentials.Username == 'u' && credentials.username == 'u' && credentials.Password == 'p' && credentials.Type == 'USERNAME_PASSWORD' ? true : false".into());
        let h = ScriptingHost::new(&s, &RelayOptions::default());
        assert_eq!(
            h.validate_credentials(json!({"type":"USERNAME_PASSWORD","username":"u","password":"p"}), json!({"id":"x","clientAddress":"127.0.0.1"})),
            CredentialAction::Result(AuthResult::Success)
        );
    }
}
