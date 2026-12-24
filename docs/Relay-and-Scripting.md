# Relay and Scripting

smtp4dev can relay captured messages to a real SMTP server, and can use JavaScript expressions to validate SMTP commands/credentials/recipients/messages and to decide automatic relay recipients.

## Message relay

Relay is configured under `RelayOptions` (or the **Message Relay** tab in Settings). It is disabled by default because `SmtpServer` is empty.

| Setting | Default | Purpose |
|---|---|---|
| `SmtpServer` | `""` | Hostname/address of the upstream SMTP server. Empty disables relay. |
| `SmtpPort` | `25` | Upstream SMTP port (1–65535). |
| `TlsMode` | `Auto` | Connection security: `None`, `Auto`, `SslOnConnect`, `StartTls` or `StartTlsWhenAvailable`. |
| `Login` | `""` | Upstream SMTP username. Empty means no authentication. |
| `Password` | `""` | Upstream SMTP password. |
| `SenderAddress` | `""` | MAIL FROM used when relaying; if empty the original sender is used. Message headers are not rewritten. |
| `AutomaticEmails` | `[]` | Recipient addresses that trigger automatic relay. |
| `AutomaticRelayExpression` | `""` | JavaScript expression deciding automatic relay recipients (see below). |
| `SslCipherSuitesPolicy` | `[]` | Optional TLS cipher suite names for relay connections (ignored on Windows). |
| `CheckCertificateRevocation` | `true` | Whether relay TLS checks certificate revocation. |

CLI equivalents include `--relaysmtpserver`, `--relaysmtpport`, `--relaytlsmode`, `--relayusername`, `--relaypassword`, `--relaysenderaddress` and `--relayautomaticallyemails`; `AutomaticRelayExpression` is configurable in `appsettings.json` (there is no dedicated CLI option). See [Configuration Reference](Configuration-Reference.md#relay-options).

### Automatic relay

For each recipient, smtp4dev checks:

1. `AutomaticEmails` — if the recipient matches an address in this list, it is relayed.
2. `AutomaticRelayExpression` — evaluated with `recipient`, `message` and `session` variables. It can return:
   - `null`/`false` → do not relay for this rule;
   - `true` → relay to the original recipient;
   - a string → relay to that recipient address;
   - an array of strings → relay to those recipients.

An empty `AutomaticEmails` list does not disable relay if `AutomaticRelayExpression` returns recipients; the two rules are combined (each can independently select recipients).

### Manual and UI relay

- **Web UI**: select a message and use **Relay...** to relay to comma-separated addresses, or click **Compose** / **Reply** to send a new/reply message through the relay server. Compose/Reply are disabled when no relay server is configured.
- **REST API**: `POST /api/Messages/{id}/relay` with `{ "overrideRecipientAddresses": ["..."] }`, `POST /api/Messages/{id}/reply`, `POST /api/Messages/send`. If relay is not configured or no recipient is selected, `/relay` currently returns `200` without relaying. `/send` and `/reply` require a relay server and accept `text/html` or `multipart/form-data`, not JSON.

Note: `RelayOptions.Password` is returned by `GET /api/Server` when settings are editable. Protect the API.

## Scripting expressions

Several settings accept JavaScript expressions evaluated by smtp4dev:

- `CredentialsValidationExpression` — validate SMTP authentication credentials.
- `RecipientValidationExpression` — accept/reject each `RCPT TO` recipient.
- `MessageValidationExpression` — accept/reject each message during SMTP `DATA` processing.
- `CommandValidationExpression` — validate/override an SMTP command.
- `RelayOptions:AutomaticRelayExpression` — choose automatic relay recipients.

They can be edited in **Settings → SMTP Server** using the expression editor (**Edit** button), or configured via `appsettings.json`/environment variables. The editor offers syntax highlighting, snippets, a **Validate** syntax check, collapsible variable/function help and example expressions.

### Standard JavaScript API

Expressions run in a JavaScript engine with standard JS objects/arrays/strings/numbers and these helpers:

| Function | Return | Description |
|---|---|---|
| `delay(seconds)` | `true` | Pause the SMTP session for the given number of seconds. Negative values block indefinitely; avoid them in tests as the session will hang until it is terminated. |
| `random(minValue, maxValue)` | number | Random integer from `minValue` (inclusive) to `maxValue` (exclusive). |
| `error(code, message)` | value | Return/throw a specific SMTP error code and optional message. Use in an expression result; `error(441, "Rejected")`. |
| `throttle(bps)` | `true` | Limit connection speed to approximately `bps` bits per second. |
| `disconnect()` | — | Disconnect the SMTP session immediately. |

### Expression variables and return values

- **Credentials validation** (`credentials`): return truthy to accept or falsy to reject. Example:

  ```js
  credentials.Type === 'USERNAME_PASSWORD' &&
    credentials.username === 'dev' &&
    credentials.password === 'secret'
  ```

  Supported credential types include `USERNAME_PASSWORD` and `OAUTH2`/XOAUTH2 details; see the expression editor help for the properties available in your version.

- **Recipient validation** (`recipient`, `session`): return `true` to accept, `false` to reject. Example:

  ```js
  recipient === 'foo@bar.com' || recipient.endsWith('@example.test')
  ```

- **Message validation** (`message`, `session`): return `true` to accept, `false` to reject, a number to reject with that SMTP code, or a string to reject with an error message. Example:

  ```js
  message.subject.includes('19') ? 441 : true
  ```

- **Command validation** (`command`, `session`): return `true` to allow, `false`/number/string to reject with a status/error. `command.Verb` and `command.ArgumentsText` describe the SMTP command. Example:

  ```js
  command.Verb === 'HELO' && command.ArgumentsText === 'rob'
    ? error(123, 'Rob is not welcome here')
    : true
  ```

- **Automatic relay expression** (`recipient`, `message`, `session`): return `null`/no relay, `true` (original recipient), a recipient string, or an array of recipient strings. Example:

  ```js
  message.subject.includes('QP') ? 'newrecip@test.com'
    : recipient.endsWith('@mailinator.com') ? recipient.replace(/@mailinator\.com$/, '@smtp4dev.com')
    : null
  ```

Scripts are evaluated synchronously in the SMTP/session path; syntax errors or exceptions reject the relevant operation. The expression editor's **Validate** button checks syntax only, not runtime behavior.

See the JSON comments in `Rnwood.Smtp4dev/appsettings.json` for up-to-date examples and the full `ServerOptions`/`RelayOptions` defaults in [Configuration Reference](Configuration-Reference.md).
