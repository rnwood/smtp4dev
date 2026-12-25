# Configuration Reference

This page is the complete reference for smtp4dev's configuration files, environment variables and command-line options. For focused guides, see [Configuration](Configuration.md), [Spam Scoring (Rspamd WebAssembly)](Spam-Scoring.md), [Mailbox Configuration](Mailbox-Configuration.md), [Deliver to Stdout](Deliver-To-Stdout.md) and [OAuth2/XOAUTH2](OAuth2-XOAUTH2.md).

## On this page

- [Configuration sources and precedence](#configuration-sources-and-precedence)
- [Server options](#server-options)
- [Relay options](#relay-options)
- [Desktop, client and logging options](#desktop-client-and-logging-options)
- [Locked settings and reload behaviour](#locked-settings-and-reload-behaviour)
- [Notes and known limitations](#notes-and-known-limitations-319x)


## Configuration sources and precedence

smtp4dev loads configuration in this order (later sources override earlier ones):

1. Default `appsettings.json` next to the installed application (`<install>/appsettings.json`). This file is replaced on upgrade; do not put permanent customizations here.
2. User settings file at `<dataDir>/appsettings.json`.
3. Environment variables using `__` as the section/property separator.
4. Command-line options.

The data directory (`<dataDir>`) is:

- Windows: `%APPDATA%\smtp4dev`
- Linux/macOS: `$XDG_CONFIG_HOME/smtp4dev` or `~/.config/smtp4dev`
- `--baseappdatapath=<path>` overrides it.
- Under IIS in-process hosting, `<contentRoot>/smtp4dev` is used unless `--baseappdatapath` is set.
- The Linux Docker image sets `XDG_CONFIG_HOME=/`, so its data directory is `/smtp4dev`.

Use `--nousersettings` to skip the user settings file. When neither settings are editable nor a source is writable, UI/API settings are locked (`LockSettings` or `--nousersettings`); see [Locked settings](#locked-settings-and-reload-behaviour).

Example environment variables:

```bash
ServerOptions__Port=2525
ServerOptions__Users__0__Username=dev
ServerOptions__Users__0__Password=secret
ServerOptions__Mailboxes__0=Sales=*@sales.example.test
RelayOptions__SmtpServer=smtp.example.test
RelayOptions__AutomaticEmails__0=archive@example.test
DesktopOptions__MinimiseToTrayIcon=true
```

Comma-separated strings are used for list-like settings exposed as strings (for example `ServerOptions__SmtpEnabledAuthTypesWhenNotSecureConnection=PLAIN,LOGIN`); array settings use indexed keys (`__0`, `__1`, ...). The older `ServerOptions__Users__0__User` example is invalid — the property is `Username`.

## Server options

All properties below live under the `ServerOptions` section (environment prefix `ServerOptions__`). Defaults are the effective values in the shipped `appsettings.json`; where the code fallback differs it is noted.

| Setting / CLI option | Default | Description |
|---|---|---|
| `Urls` / `--urls` | `http://localhost:5000` | Kestrel listening URL(s), separated by `;`, for example `http://*:5000` or `https://localhost:5001`. Ignored by the desktop app (always uses `http://127.0.0.1:0`). Requires restart. |
| `BasePath` / `--basepath` | `/` | Virtual path prefix for the web UI/API (for example `/smtp4dev`). Also prefixes Swagger and `/hubs/notifications`. Requires restart. The CLI option is not available in the desktop app, and the desktop window always opens the root URL, so leave `BasePath` at `/` for desktop use. |
| `LockSettings` / `--locksettings` | `false` | Prevent changes to settings through the web UI/API. |
| `HostName` / `--hostname` | machine DNS name | Hostname used for generated TLS certificates and IMAP greeting; should match the name clients use. |
| `Port` / `--smtpport` | `25` | SMTP listen port. `0` assigns an ephemeral port automatically. |
| `AllowRemoteConnections` / `--allowremoteconnections` | `true` | When `false`, SMTP, IMAP and POP3 bind to loopback only. |
| `BindAddress` / `--bindaddress` | `null` | Specific IP address to bind for SMTP, IMAP and POP3. Overrides `AllowRemoteConnections`. Invalid addresses fail startup. |
| `DisableIPv6` / `--disableipv6` | `false` | Do not use IPv6 dual-stack listeners for SMTP/IMAP/POP3. |
| `Database` / `--db` | `database.db` | SQLite database path relative to the data directory (or absolute). An empty value (`--db=`) uses an in-memory database (data is lost on exit). |
| `NumberOfMessagesToKeep` / `--messagestokeep` | `100` | Maximum messages retained per mailbox. |
| `NumberOfSessionsToKeep` / `--sessionstokeep` | `100` | Maximum SMTP sessions retained. |
| `RecreateDb` / `--recreatedb` | `false` | Delete and recreate the database on startup if it exists. |
| `TlsMode` / `--tlsmode` | `None` | SMTP TLS mode: `None`, `StartTls` or `ImplicitTls`. See [SMTP TLS/SSL](TLS-SSL-for-SMTP.md). |
| `Pop3TlsMode` / `--pop3tlsmode` | `None` | POP3 TLS mode: `None`, `StartTls` or `ImplicitTls`; independent of `TlsMode`. |
| `Pop3SecureConnectionRequired` / `--pop3secureconnectionrequired` | `false` | Exposed in config/UI/CLI but **not enforced** by the 3.19.x POP3 server. Use `Pop3TlsMode=ImplicitTls` or network controls. |
| `TlsCertificate` / `--tlscertificate` | `""` | Certificate file (`.pfx`/`.p12` bundle, or certificate file with key supplied separately). Empty uses store thumbprint or auto-generated cert. |
| `TlsCertificatePrivateKey` / `--tlscertificateprivatekey` | `""` | PEM private key file corresponding to `TlsCertificate` (RSA, DSA or ECDSA). |
| `TlsCertificatePassword` / `--tlscertificatepassword` | `""` | Password for the certificate/private key PKCS#12 data. |
| `TlsCertificateStoreThumbprint` / `--tlscertificatestorethumbprint` | `""` | Thumbprint of a certificate in `LocalMachine\My` (with readable private key); takes precedence over `TlsCertificate`. |
| `SslProtocols` / `--sslprotocols` | `""` | Comma-separated allowed TLS protocol names (for example `Tls12,Tls13`). Empty uses OS defaults. |
| `TlsCipherSuites` / `--tlsciphersuites` | `""` | Comma-separated TLS cipher suites (not supported on Windows). Empty uses system defaults. |
| `ImapPort` / `--imapport` | `143` | IMAP port. `null`/empty (`--imapport=""`) disables IMAP; `0` assigns an ephemeral port. |
| `Pop3Port` / `--pop3port` | `110` | POP3 port. `null`/empty (`--pop3port=""`) disables POP3; `0` assigns an ephemeral port. |
| `DisableMessageSanitisation` / `--disablemessagesanitisation` | `false` | Disable HTML sanitisation in the preview. Dangerous with untrusted messages. |
| `AuthenticationRequired` / `--authenticationrequired` | `false` | Require SMTP/IMAP/POP3 authentication (web/API auth is controlled separately by `WebAuthenticationRequired`). |
| `SmtpAllowAnyCredentials` / `--smtpallowanycredentials` | `true` | When SMTP auth is required, accept any credentials without checking `Users`. Set `false` to validate against configured users. |
| `SmtpEnabledAuthTypesWhenNotSecureConnection` / `--SmtpAuthTypesNotSecure` | `PLAIN,LOGIN,CRAM-MD5,XOAUTH2` | Comma-separated SMTP SASL mechanisms allowed on non-TLS connections (`ANONYMOUS`, `PLAIN`, `LOGIN`, `CRAM-MD5`, `XOAUTH2`). |
| `SmtpEnabledAuthTypesWhenSecureConnection` / `--SmtpAuthTypesSecure` | `PLAIN,LOGIN,CRAM-MD5,XOAUTH2` | Same, for TLS connections. |
| `SecureConnectionRequired` / `--secureconnectionrequired` | `false` | Require TLS on SMTP sessions (configure `TlsMode` too). |
| `WebAuthenticationRequired` / `--webauthenticationrequired` | `false` | Require HTTP Basic authentication for web UI, REST API, Swagger and SignalR using `Users`. |
| `DeliverMessagesToUsersDefaultMailbox` / `--delivermessagestousersdefaultmailbox` | `true` (deprecated) | Legacy behaviour: authenticated password-based SMTP users are routed directly to their `DefaultMailbox`, bypassing all mailbox filters/rules. Set `false` to use mailbox `AuthenticatedUsers` routing. |
| `Users` / `--user=username=password` (repeatable) | `[]` | Shared web/API, SMTP and IMAP users: `{ Username, Password, DefaultMailbox, IsAdmin }`. `DefaultMailbox` defaults to `Default`. CLI format `username=password`. |
| `Mailboxes` / `--mailbox=Name=Recipients` or JSON (repeatable) | `[]` | Mailbox routing rules (including `HeaderFilters`, `SourceFilters`, `AuthenticatedUsers`). See [Mailbox Configuration](Mailbox-Configuration.md). A catch-all `Default` mailbox is always added last. |
| `CredentialsValidationExpression` | `""` | JavaScript credential validation expression; see [Relay and Scripting](Relay-and-Scripting.md#scripting-expressions). |
| `RecipientValidationExpression` | `""` | JavaScript recipient validation expression. |
| `MessageValidationExpression` | `""` | JavaScript message validation/error simulation expression. |
| `CommandValidationExpression` | `""` | JavaScript SMTP command validation/override expression. |
| `HtmlValidateConfig` / `--HtmlValidateConfigfile=<path>` | `{"$schema":"https://html-validate.org/schemas/config.json","extends":["html-validate:recommended"]}` | `html-validate` configuration JSON for the HTML Validation report; CLI reads the JSON from a file path. |
| `DisableHtmlValidation` | `false` | Disable HTML Validation report (useful for large messages). |
| `DisableHtmlCompatibilityCheck` | `false` | Disable HTML Compatibility report. |
| `SpamScoringEnabled` / `--spamscoringenabled-` | `true` | Score received and imported messages locally with the bundled Rspamd WebAssembly runtime hosted in-process by Wasmtime. The CLI flag form sets it to `false`. If the bundled runtime is unavailable, messages are accepted unscored. See [Spam Scoring](Spam-Scoring.md). |
| `SpamScoringConfigPath` / `--spamscoringconfigpath=<path>` | `""` | Optional path to a custom Rspamd config file or directory of config overrides. A file replaces the bundled `rspamd.conf`; a directory is overlaid onto the bundled Rspamd config directory (`local.d`, `override.d`, `maps.d`, etc.). Requires restart. If the path does not exist, smtp4dev logs a warning and uses the bundled default. See [Overriding the default Rspamd configuration](Spam-Scoring.md#overriding-the-default-rspamd-configuration). |
| `MaxMessageSize` / `--maxmessagesize` | `null` | Maximum accepted SMTP message size in bytes; when set, advertises SIZE with that value. |
| `DeliverToStdout` / `--delivertostdout` | `""` | `*` for all mailboxes or a comma-separated list of mailbox names whose raw messages are written to stdout. See [Deliver to Stdout](Deliver-To-Stdout.md). |
| `ExitAfterMessages` / `--exitafter` | `null` | Exit the process after this many messages were written to stdout (used with `DeliverToStdout`). |
| `OAuth2Authority`, `OAuth2Audience`, `OAuth2Issuer` / `--oauth2authority`, `--oauth2audience`, `--oauth2issuer` | `null` | OAuth2/XOAUTH2 token validation settings. See [OAuth2/XOAUTH2](OAuth2-XOAUTH2.md). |

Additional top-level/process options:

| Option | Default | Description |
|---|---|---|
| `--help` (`-h`, `-?`) | — | Print command-line help and exit. |
| `--baseappdatapath=<path>` | platform data dir | Override the data/config directory (database, user `appsettings.json`, auto-generated cert files when working there). |
| `--nousersettings` | off | Do not load the user `appsettings.json`; disables editable settings and makes them non-editable via UI/API. |
| `--debugsettings` | off | Print resolved configuration/values on startup for diagnostics. This is not a log-level switch; configure logging via `Serilog` in `appsettings.json`. |
| `--installpath=<path>` | application directory | Override the path containing `wwwroot` and other application files. |
| `--tui` | off | Run the Terminal UI instead of the web UI. Ignored by the desktop app. |
| `--service`, `--install-service`, `--uninstall-service` | — | Windows service hosting/installation options (not available in desktop build). |
| `--applicationName=<name>` | unused | Reserved/hidden option; it is parsed but not used by the current application. |
| `SMTP4DEV_RSPAMD_WASI_DIR` (environment variable) | `rspamd-wasi/` next to executable | Override the directory containing the bundled Rspamd WASI runtime (`rspamd-wasi-scan.wasm` and `runtime/`). See [Spam Scoring](Spam-Scoring.md#runtime-location). |

## Relay options

Under `RelayOptions` (environment prefix `RelayOptions__`). See [Relay and Scripting](Relay-and-Scripting.md).

| Setting / CLI option | Default | Description |
|---|---|---|
| `SmtpServer` / `--relaysmtpserver` | `""` | Upstream SMTP server hostname; empty disables relay and Send/Reply. |
| `SmtpPort` / `--relaysmtpport` | `25` | Upstream SMTP port (1–65535). |
| `TlsMode` / `--relaytlsmode` | `Auto` | Upstream connection security: `None`, `Auto`, `SslOnConnect`, `StartTls`, `StartTlsWhenAvailable`. |
| `Login` / `--relayusername` | `""` | Upstream SMTP username; empty disables auth. |
| `Password` / `--relaypassword` | `""` | Upstream SMTP password. |
| `SenderAddress` / `--relaysenderaddress` | `""` | MAIL FROM for relayed messages; empty uses original sender. Headers are not rewritten. |
| `AutomaticEmails` / `--relayautomaticallyemails` | `[]` | Recipient list that automatically triggers relay. CLI accepts a comma-separated list. |
| `AutomaticRelayExpression` | `""` | JavaScript expression for automatic relay recipients (no dedicated CLI option; configure via JSON/environment). |
| `SslCipherSuitesPolicy` | `[]` | TLS cipher suite names for relay connections (ignored on Windows). |
| `CheckCertificateRevocation` | `true` | Check certificate revocation for relay TLS connections. |

## Desktop, client and logging options

### DesktopOptions

Used by the Windows desktop app (environment prefix `DesktopOptions__`):

| Setting | Default | Description |
|---|---|---|
| `MinimiseToTrayIcon` | `true` in shipped `appsettings.json` (code default `false` when omitted) | Minimize to system tray icon and show the tray icon. Also editable in **Settings → Desktop**. |

> Older builds shipped this as `DesktopSettings`, which was not bound by the app. Use `DesktopOptions` (or `DesktopOptions__MinimiseToTrayIcon`). The desktop app's JSON settings file and API use `DesktopOptions`.

### ClientOptions

Browser-side defaults (environment prefix `ClientOptions__`); some values are user-overridable in browser local storage/UI settings:

| Setting | Default | Description |
|---|---|---|
| `PageSize` | `30` in shipped `appsettings.json` (code fallback `25`) | Default message list page size; editable in **Settings → User Settings**. |
| `AutoViewNewMessages` | `false` | Automatically open/view newly arriving messages. |
| `DarkMode` | `"follow"` | Theme: `"follow"` (system), `"dark"` or `"light"`. |

### Serilog

Logging is configured through the standard Serilog section in `appsettings.json` (`MinimumLevel`, `WriteTo`, etc.). Use `--debugsettings` only to print resolved settings; to diagnose issues, adjust `Serilog:MinimumLevel` or add a console/file sink. When `DeliverToStdout` is enabled from the command line, smtp4dev sends console logging/hints to stderr so stdout contains only message blocks.

## Locked settings and reload behaviour

- Settings supplied via command line or environment variables are locked from UI/API changes; the settings API exposes a `lockedSettings` map explaining why each is locked.
- Running in a container also locks SMTP/IMAP/AllowRemoteConnections port settings in the API because they must be changed with container port mappings.
- `LockSettings=true`/`--locksettings` locks all settings. `--nousersettings` also makes settings non-editable.
- `appsettings.json` is loaded with live reload, and many settings apply automatically:
  - **SMTP**: server options changes restart/reconfigure SMTP (where possible).
  - **IMAP**: changes restart IMAP if it is already running; enabling IMAP from a disabled state may require a restart.
  - **Scripting**: validation/relay expressions are re-parsed when options change.
  - **Spam scoring**: `SpamScoringEnabled` is read for each newly received or imported message. `SpamScoringConfigPath` is read at startup and requires a restart.
  - **Desktop**: `DesktopOptions` changes update tray/minimize behaviour.
- Some changes require a restart or do not hot-reload in every case:
  - Kestrel `Urls` and `BasePath` are read at startup and require a restart.
  - POP3 does not subscribe to settings changes; restart after changing `Pop3Port`, `Pop3TlsMode`, bind address or certificate settings used by POP3.
  - For predictable results after editing `appsettings.json`, restart smtp4dev — especially in production/service deployments.
- The UI Settings dialog saves only values that differ from defaults into the user `appsettings.json`.

## Notes and known limitations (3.19.x)

- `Pop3SecureConnectionRequired` is not enforced.
- POP3 `PASS` does not validate passwords; when `AuthenticationRequired=true` the username selects a user's `DefaultMailbox`.
- `ValidateBareLineFeed` exists as an internal `ServerOptions` property but is unused and not exposed in `appsettings.json`; do not rely on it.
- OAuth2/XOAUTH2 authenticated sessions cannot participate in `AuthenticatedUsers`/legacy default-mailbox routing because only password-based credentials are inspected.
- `GET /api/Server` exposes user passwords and (when editable) relay password; lock settings and protect the API/UI.

For task-focused documentation, continue to [Spam Scoring](Spam-Scoring.md), [Mailbox Configuration](Mailbox-Configuration.md), [Deliver to Stdout](Deliver-To-Stdout.md) and [OAuth2/XOAUTH2](OAuth2-XOAUTH2.md).
