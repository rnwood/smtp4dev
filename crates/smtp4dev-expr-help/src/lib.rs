//! Expression-editor header text, variable/function/operator/example help data.
//!
//! Mirrors `ClientApp/src/components/jsexpressioneditor.vue` from the reference so the
//! web expression editor exposes the same help sections, variable metadata, examples and
//! validation messages.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VariableProperty {
    pub name: &'static str,
    pub ty: &'static str,
    pub description: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TopLevelVariable {
    pub name: &'static str,
    pub ty: &'static str,
    pub description: &'static str,
    pub properties: &'static [VariableProperty],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Variable {
    pub name: &'static str,
    pub ty: &'static str,
    pub description: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ApiFunction {
    pub name: &'static str,
    pub returns: &'static str,
    pub description: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Operator {
    pub operator: &'static str,
    pub name: &'static str,
    pub description: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Example {
    pub title: &'static str,
    pub code: &'static str,
    pub description: &'static str,
}

pub const SESSION_PROPERTIES: &[VariableProperty] = &[
    VariableProperty { name: "id", ty: "string", description: "Unique session identifier" },
    VariableProperty { name: "startDate", ty: "Date", description: "When the session started" },
    VariableProperty { name: "clientAddress", ty: "string", description: "IP address of the connecting client" },
    VariableProperty { name: "clientName", ty: "string", description: "Hostname of the connecting client" },
    VariableProperty { name: "error", ty: "string", description: "Session error message if any" },
    VariableProperty { name: "errorType", ty: "string", description: "Session error type if any" },
];

pub const MESSAGE_PROPERTIES: &[VariableProperty] = &[
    VariableProperty { name: "id", ty: "string", description: "Unique message identifier" },
    VariableProperty { name: "from", ty: "string", description: "From address of the message" },
    VariableProperty { name: "to", ty: "string[]", description: "Array of To addresses" },
    VariableProperty { name: "cc", ty: "string[]", description: "Array of CC addresses" },
    VariableProperty { name: "bcc", ty: "string[]", description: "Array of BCC addresses" },
    VariableProperty { name: "deliveredTo", ty: "string[]", description: "Array of addresses message was delivered to" },
    VariableProperty { name: "subject", ty: "string", description: "Subject line of the message" },
    VariableProperty { name: "receivedDate", ty: "Date", description: "When the message was received" },
    VariableProperty { name: "secureConnection", ty: "boolean", description: "Whether connection used TLS/SSL" },
    VariableProperty { name: "hasHtmlBody", ty: "boolean", description: "Whether message has HTML body" },
    VariableProperty { name: "hasPlainTextBody", ty: "boolean", description: "Whether message has plain text body" },
    VariableProperty { name: "headers", ty: "Header[]", description: "Array of message headers" },
    VariableProperty { name: "parts", ty: "MessagePart[]", description: "Array of message parts/attachments" },
    VariableProperty { name: "mimeParseError", ty: "string", description: "MIME parsing error if any" },
    VariableProperty { name: "relayError", ty: "string", description: "Relay error if any" },
];

pub const COMMAND_PROPERTIES: &[VariableProperty] = &[
    VariableProperty { name: "verb", ty: "string", description: "SMTP command verb (HELO, MAIL, RCPT, etc.)" },
    VariableProperty { name: "argumentsText", ty: "string", description: "Arguments provided with the command" },
    VariableProperty { name: "text", ty: "string", description: "Full command text as received" },
    VariableProperty { name: "isValid", ty: "boolean", description: "Whether command syntax is valid" },
    VariableProperty { name: "isEmpty", ty: "boolean", description: "Whether command is empty" },
];

pub const CREDENTIALS_PROPERTIES: &[VariableProperty] = &[
    VariableProperty { name: "type", ty: "string", description: "Authentication type (e.g., USERNAME_PASSWORD)" },
    VariableProperty { name: "username", ty: "string", description: "Provided username (for USERNAME_PASSWORD type)" },
    VariableProperty { name: "password", ty: "string", description: "Provided password (for USERNAME_PASSWORD type)" },
];

const SESSION_VAR: TopLevelVariable = TopLevelVariable {
    name: "session",
    ty: "object",
    description: "Current SMTP session information",
    properties: SESSION_PROPERTIES,
};

const CREDENTIALS_VAR: TopLevelVariable = TopLevelVariable {
    name: "credentials",
    ty: "object",
    description: "Authentication credentials provided by client",
    properties: CREDENTIALS_PROPERTIES,
};

const RECIPIENT_VAR: TopLevelVariable = TopLevelVariable {
    name: "recipient",
    ty: "string",
    description: "Email address of the recipient being validated",
    properties: &[],
};

const RELAY_RECIPIENT_VAR: TopLevelVariable = TopLevelVariable {
    name: "recipient",
    ty: "string",
    description: "Original recipient email address",
    properties: &[],
};

const MESSAGE_VAR: TopLevelVariable = TopLevelVariable {
    name: "message",
    ty: "object",
    description: "Email message being processed",
    properties: MESSAGE_PROPERTIES,
};

const RELAY_MESSAGE_VAR: TopLevelVariable = TopLevelVariable {
    name: "message",
    ty: "object",
    description: "Email message to be relayed",
    properties: MESSAGE_PROPERTIES,
};

const COMMAND_VAR: TopLevelVariable = TopLevelVariable {
    name: "command",
    ty: "object",
    description: "SMTP command being processed",
    properties: COMMAND_PROPERTIES,
};

/// Maps a `ServerDto` expression field key to the editor expression type.
pub fn expression_type_for_field(field_key: &str) -> &'static str {
    match field_key {
        "credentialsValidationExpression" => "credentials",
        "recipientValidationExpression" => "recipient",
        "messageValidationExpression" => "message",
        "commandValidationExpression" => "command",
        "relayAutomaticRelayExpression" => "relay",
        _ => "generic",
    }
}

pub fn expression_title(expression_type: &str) -> &'static str {
    match expression_type {
        "credentials" => "Credentials Validation",
        "recipient" => "Recipient Validation",
        "message" => "Message Validation",
        "command" => "Command Validation",
        "relay" => "Auto Relay Logic",
        _ => "Expression Editor",
    }
}

pub fn expression_description(expression_type: &str) -> &'static str {
    match expression_type {
        "credentials" => "Validate SMTP authentication credentials before allowing access.",
        "recipient" => "Control which recipients are accepted by the SMTP server.",
        "message" => "Filter messages based on content, headers, or other properties.",
        "command" => "Validate SMTP commands before they are processed.",
        "relay" => "Define logic for automatically relaying messages to external servers.",
        _ => "Create JavaScript expressions for smtp4dev functionality.",
    }
}

pub fn return_value_description(expression_type: &str) -> &'static str {
    match expression_type {
        "credentials" => "Return true to accept credentials, false to reject.",
        "recipient" => "Return true to accept recipient, false to reject.",
        "message" | "command" => "Return true to accept, false to reject, number for error code, or string for error message.",
        "relay" => "Return string/array of recipients to relay to, true for original recipient, false/null to not relay.",
        _ => "Return appropriate value based on expression type.",
    }
}

pub fn expression_placeholder(expression_type: &str) -> &'static str {
    match expression_type {
        "credentials" => "Enter JavaScript expression to validate credentials (e.g., credentials.username === \"admin\")",
        "recipient" => "Enter JavaScript expression to validate recipients (e.g., recipient.endsWith(\"@example.com\"))",
        "message" => "Enter JavaScript expression to validate messages (e.g., !message.subject.includes(\"spam\"))",
        "command" => "Enter JavaScript expression to validate commands (e.g., command.Verb === \"HELO\")",
        "relay" => "Enter JavaScript expression for auto relay logic (e.g., recipient.replace(\"@test.com\", \"@prod.com\"))",
        _ => "Enter JavaScript expression...",
    }
}

pub fn top_level_variables(expression_type: &str) -> Vec<TopLevelVariable> {
    match expression_type {
        "credentials" => vec![CREDENTIALS_VAR, SESSION_VAR],
        "recipient" => vec![RECIPIENT_VAR, SESSION_VAR],
        "message" => vec![MESSAGE_VAR, SESSION_VAR],
        "command" => vec![COMMAND_VAR, SESSION_VAR],
        "relay" => vec![RELAY_RECIPIENT_VAR, RELAY_MESSAGE_VAR, SESSION_VAR],
        _ => vec![SESSION_VAR],
    }
}

pub fn available_variables(expression_type: &str) -> Vec<Variable> {
    let common = [
        Variable { name: "session.clientAddress", ty: "string", description: "IP address of the connecting client" },
        Variable { name: "session.clientName", ty: "string", description: "Hostname of the connecting client" },
        Variable { name: "session.id", ty: "string", description: "Unique session identifier" },
    ];
    let mut out: Vec<Variable> = match expression_type {
        "credentials" => vec![
            Variable { name: "credentials.Type", ty: "string", description: "Authentication type (e.g., USERNAME_PASSWORD)" },
            Variable { name: "credentials.username", ty: "string", description: "Provided username" },
            Variable { name: "credentials.password", ty: "string", description: "Provided password" },
        ],
        "recipient" => vec![Variable { name: "recipient", ty: "string", description: "Email address of the recipient" }],
        "message" => vec![
            Variable { name: "message.subject", ty: "string", description: "Subject line of the message" },
            Variable { name: "message.from", ty: "string", description: "From address of the message" },
            Variable { name: "message.id", ty: "string", description: "Unique message identifier" },
            Variable { name: "message.size", ty: "number", description: "Size of the message in bytes" },
        ],
        "command" => vec![
            Variable { name: "command.Verb", ty: "string", description: "SMTP command verb (HELO, MAIL, RCPT, etc.)" },
            Variable { name: "command.ArgumentsText", ty: "string", description: "Arguments provided with the command" },
        ],
        "relay" => vec![
            Variable { name: "recipient", ty: "string", description: "Email address of the recipient" },
            Variable { name: "message.subject", ty: "string", description: "Subject line of the message" },
            Variable { name: "message.from", ty: "string", description: "From address of the message" },
        ],
        _ => Vec::new(),
    };
    out.extend(common);
    out
}

pub fn standard_api_functions() -> Vec<ApiFunction> {
    vec![
        ApiFunction { name: "delay(seconds)", returns: "boolean", description: "Delays for specified seconds and returns true. If seconds is -1, delay is almost infinite." },
        ApiFunction { name: "random(minValue, maxValue)", returns: "number", description: "Generates a random integer from minValue inclusive to maxValue exclusive." },
        ApiFunction { name: "error(code, message)", returns: "void", description: "Returns a specific SMTP error code and message." },
        ApiFunction { name: "throttle(bps)", returns: "boolean", description: "Throttles connect speed to specified bits per second. Returns true." },
        ApiFunction { name: "disconnect()", returns: "void", description: "Disconnects the session immediately." },
    ]
}

pub fn javascript_operators() -> Vec<Operator> {
    vec![
        Operator { operator: "==", name: "Equal", description: "Compares two values for equality" },
        Operator { operator: "!=", name: "Not Equal", description: "Compares two values for inequality" },
        Operator { operator: "===", name: "Strict Equal", description: "Compares two values for strict equality (type and value)" },
        Operator { operator: "!==", name: "Strict Not Equal", description: "Compares two values for strict inequality" },
        Operator { operator: "<", name: "Less Than", description: "Checks if left value is less than right value" },
        Operator { operator: ">", name: "Greater Than", description: "Checks if left value is greater than right value" },
        Operator { operator: "<=", name: "Less/Equal", description: "Checks if left value is less than or equal to right value" },
        Operator { operator: ">=", name: "Greater/Equal", description: "Checks if left value is greater than or equal to right value" },
        Operator { operator: "&&", name: "Logical AND", description: "Returns true if both operands are true" },
        Operator { operator: "||", name: "Logical OR", description: "Returns true if either operand is true" },
        Operator { operator: "!", name: "Logical NOT", description: "Returns the opposite boolean value" },
        Operator { operator: "+", name: "Addition", description: "Adds two numbers or concatenates strings" },
        Operator { operator: "-", name: "Subtraction", description: "Subtracts the right operand from the left operand" },
        Operator { operator: "*", name: "Multiplication", description: "Multiplies two numbers" },
        Operator { operator: "/", name: "Division", description: "Divides the left operand by the right operand" },
        Operator { operator: "%", name: "Modulo", description: "Returns the remainder of a division operation" },
        Operator { operator: "?:", name: "Ternary", description: "Conditional operator: condition ? valueIfTrue : valueIfFalse" },
    ]
}

pub fn example_expressions(expression_type: &str) -> Vec<Example> {
    match expression_type {
        "credentials" => vec![
            Example {
                title: "Simple Username/Password Check",
                code: "credentials.Type == 'USERNAME_PASSWORD' && credentials.username == 'rob' && credentials.password == 'pass'",
                description: "Accept only specific username and password combination (from config file example)",
            },
        ],
        "recipient" => vec![
            Example { title: "Accept Specific Recipient", code: "recipient == \"foo@bar.com\"", description: "Accepts this recipient only" },
            Example { title: "Reject Specific Recipient", code: "recipient != \"foo@bar.com\"", description: "Rejects this recipient only" },
        ],
        "message" => vec![
            Example { title: "Subject Content Filter", code: "!message.subject.includes(\"19\")", description: "Rejects messages that include \"19\" in the subject" },
            Example { title: "Conditional Response Code", code: "message.subject.includes(\"19\") ? 441 : null", description: "Rejects messages that include \"19\" with a 441 error code, otherwise accepts" },
        ],
        "command" => vec![
            Example { title: "HELO Command Validation", code: "command.Verb == \"HELO\" && command.ArgumentsText == \"rob\"", description: "Rejects \"HELO rob\" command" },
            Example { title: "Custom Error Response", code: "command.Verb == \"HELO\" && command.ArgumentsText == \"rob\" ? error(123, \"Rob is not welcome here\") : null", description: "Rejects \"HELO rob\" with a custom error message" },
        ],
        "relay" => vec![
            Example { title: "Subject-based Relay", code: "message.subject.includes('QP')", description: "If message includes QP in the subject then relay to original recipient" },
            Example { title: "Domain Replacement", code: "recipient.replace(/@mailinator.com$/,'@smtp4dev.com')", description: "Relay all messages to their original recipient except those to @mailinator.com, which are relayed instead to @smtp4dev.com" },
            Example { title: "Conditional Recipient Override", code: "message.subject.includes('QP') ? 'newrecip@test.com' : null", description: "If message includes QP in the subject then relay to newrecip@test.com, otherwise don't relay" },
            Example { title: "Conditional Recipient or Original", code: "message.subject.includes('QP') ? 'newrecip@test.com' : recipient", description: "If message includes QP in the subject then relay to newrecip@test.com, otherwise relay to original recipient" },
        ],
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_key_mapping_matches_reference_settings() {
        assert_eq!(expression_type_for_field("credentialsValidationExpression"), "credentials");
        assert_eq!(expression_type_for_field("recipientValidationExpression"), "recipient");
        assert_eq!(expression_type_for_field("messageValidationExpression"), "message");
        assert_eq!(expression_type_for_field("commandValidationExpression"), "command");
        assert_eq!(expression_type_for_field("relayAutomaticRelayExpression"), "relay");
        assert_eq!(expression_type_for_field("unknown"), "generic");
    }

    #[test]
    fn header_text_matches_reference_editor() {
        let cases = [
            ("credentials", "Credentials Validation", "Validate SMTP authentication credentials before allowing access.", "Return true to accept credentials, false to reject."),
            ("recipient", "Recipient Validation", "Control which recipients are accepted by the SMTP server.", "Return true to accept recipient, false to reject."),
            ("message", "Message Validation", "Filter messages based on content, headers, or other properties.", "Return true to accept, false to reject, number for error code, or string for error message."),
            ("command", "Command Validation", "Validate SMTP commands before they are processed.", "Return true to accept, false to reject, number for error code, or string for error message."),
            ("relay", "Auto Relay Logic", "Define logic for automatically relaying messages to external servers.", "Return string/array of recipients to relay to, true for original recipient, false/null to not relay."),
            ("generic", "Expression Editor", "Create JavaScript expressions for smtp4dev functionality.", "Return appropriate value based on expression type."),
        ];
        for (ty, title, desc, ret) in cases {
            assert_eq!(expression_title(ty), title);
            assert_eq!(expression_description(ty), desc);
            assert_eq!(return_value_description(ty), ret);
            assert!(!expression_placeholder(ty).is_empty());
        }
    }

    #[test]
    fn top_level_variables_and_properties_match_reference() {
        assert_eq!(top_level_variables("generic").iter().map(|v| v.name).collect::<Vec<_>>(), vec!["session"]);
        assert_eq!(top_level_variables("message").iter().map(|v| v.name).collect::<Vec<_>>(), vec!["message", "session"]);
        assert_eq!(top_level_variables("relay").iter().map(|v| v.name).collect::<Vec<_>>(), vec!["recipient", "message", "session"]);
        let msg = top_level_variables("message");
        assert_eq!(msg[0].properties.len(), 15);
        assert_eq!(msg[0].properties[0], VariableProperty { name: "id", ty: "string", description: "Unique message identifier" });
        assert_eq!(msg[0].properties[14].name, "relayError");
        let session = top_level_variables("generic");
        assert_eq!(session[0].properties.len(), 6);
        assert_eq!(session[0].properties[1].name, "startDate");
        let creds = top_level_variables("credentials");
        assert_eq!(creds[0].name, "credentials");
        assert_eq!(creds[0].properties.iter().map(|p| p.name).collect::<Vec<_>>(), vec!["type", "username", "password"]);
        let cmd = top_level_variables("command");
        assert_eq!(cmd[0].properties.len(), 5);
        assert_eq!(cmd[0].properties[4].name, "isEmpty");
    }

    #[test]
    fn available_variables_match_reference_per_type() {
        let names = |ty: &str| available_variables(ty).iter().map(|v| v.name).collect::<Vec<_>>();
        assert_eq!(names("credentials"), vec!["credentials.Type", "credentials.username", "credentials.password", "session.clientAddress", "session.clientName", "session.id"]);
        assert_eq!(names("recipient"), vec!["recipient", "session.clientAddress", "session.clientName", "session.id"]);
        assert_eq!(names("message"), vec!["message.subject", "message.from", "message.id", "message.size", "session.clientAddress", "session.clientName", "session.id"]);
        assert_eq!(names("command"), vec!["command.Verb", "command.ArgumentsText", "session.clientAddress", "session.clientName", "session.id"]);
        assert_eq!(names("relay"), vec!["recipient", "message.subject", "message.from", "session.clientAddress", "session.clientName", "session.id"]);
        assert_eq!(names("generic"), vec!["session.clientAddress", "session.clientName", "session.id"]);
    }

    #[test]
    fn api_functions_operators_and_examples_match_reference() {
        let funcs = standard_api_functions();
        assert_eq!(funcs.iter().map(|f| f.name).collect::<Vec<_>>(), vec!["delay(seconds)", "random(minValue, maxValue)", "error(code, message)", "throttle(bps)", "disconnect()"]);
        assert_eq!(funcs.iter().map(|f| f.returns).collect::<Vec<_>>(), vec!["boolean", "number", "void", "boolean", "void"]);
        let ops = javascript_operators();
        assert_eq!(ops.len(), 17);
        assert_eq!(ops[0].operator, "==");
        assert_eq!(ops[16].operator, "?:");
        assert_eq!(ops[16].name, "Ternary");
        let titles = |ty: &str| example_expressions(ty).iter().map(|e| e.title).collect::<Vec<_>>();
        assert_eq!(titles("credentials"), vec!["Simple Username/Password Check"]);
        assert_eq!(titles("recipient"), vec!["Accept Specific Recipient", "Reject Specific Recipient"]);
        assert_eq!(titles("message"), vec!["Subject Content Filter", "Conditional Response Code"]);
        assert_eq!(titles("command"), vec!["HELO Command Validation", "Custom Error Response"]);
        assert_eq!(titles("relay"), vec!["Subject-based Relay", "Domain Replacement", "Conditional Recipient Override", "Conditional Recipient or Original"]);
        assert!(titles("generic").is_empty());
        let relay = example_expressions("relay");
        assert!(relay[1].code.contains("/@mailinator.com$/"));
        assert!(relay[3].code.contains(": recipient"));
    }
}
