# Parity and upgrade tests

The source-of-truth is the upstream `3.21.0` release tag at commit `53b660a27c80de2d8d11bd755a566eec1fd5a41e`. That tag includes the merged PR-stage features #2199 (Harper grammar), #2200 (Rspamd scoring) and #2201 (unified background analysis). The parity scripts default to the official Windows x64 release extracted under `%TEMP%\smtp4dev-3.21.0-release`; this package includes the Harper and Rspamd WASI assets needed for analysis parity. Do not silently substitute the older `3.20.1` PR-branch binary.

```powershell
$zip = Join-Path $env:TEMP "Rnwood.Smtp4dev-win-x64-3.21.0.zip"
Invoke-WebRequest "https://github.com/smtp4dev/smtp4dev/releases/download/3.21.0/Rnwood.Smtp4dev-win-x64-3.21.0.zip" -OutFile $zip
if ((Get-FileHash $zip -Algorithm SHA256).Hash.ToLowerInvariant() -ne "3a7d79dc0789cd1baf24f5552e684a33f9a62302d8ac3f320d4a91199f2ccdd7") { throw "Release checksum mismatch" }
Expand-Archive $zip (Join-Path $env:TEMP "smtp4dev-3.21.0-release") -Force
```

## API parity (`test_api_parity.py`)

On a clean pair of data directories, start both servers with the same options (only ports differ), seed identical fixed raw SMTP messages, and run the comparison:

```powershell
# .NET reference (run from the reference project dir so it finds wwwroot/appsettings.json)
smtp4dev.exe --baseappdatapath <ref-data> --urls=http://127.0.0.1:5301 --smtpport=2601 --imapport=1201 --pop3port=1101
# smtp4dev-rust (run from the Rust repo root)
smtp4dev.exe --baseappdatapath <rust-data> --urls=http://127.0.0.1:5302 --smtpport=2602 --imapport=1202 --pop3port=1102

python tests/parity/seed_messages.py 2601 2602
$env:REF_URL='http://127.0.0.1:5301'; $env:RUST_URL='http://127.0.0.1:5302'
python tests/parity/test_api_parity.py
```

`seed_messages.py` sends three byte-identical MIME messages (fixed MIME boundaries) over SMTP so raw/detail/part comparisons can be exact. The API test waits for unified analysis to complete on both servers, then compares:

- `/api/Version`, `/api/ClientSettings`, `/api/Server` (apart from bound ports), `/api/Mailboxes`, `/api/Messages/folders`
- message summaries (warnings, spam scores/symbols/rules/thresholds, analysis categories)
- message detail DTOs including part tree, headers, sizes, addresses and relay error
- `/html`, `/plaintext`, `/source`, `/raw`, `/download` status, content type, body and cache headers
- ETag conditional requests (304)
- `/grammar`, `/html-compatibility`, `/html-validation`, `/analysis` JSON
- 400 ProblemDetails validation errors, 404 statuses/content types/bodies
- sessions list values and counts

## API operations parity (`test_api_operations_parity.py`)

```powershell
python tests/parity/test_api_operations_parity.py
```

Starts an isolated pair (including local SMTP capture relay servers) and compares `/api/Messages/new` paging/ETag/last-seen behavior, list search/sort/paging metadata, message-detail part trees and every part `/content` (inline and download), `/source` and `/raw` response including headers, Content-Disposition formatting, charset/session decoding and .NET `MemoryStream.GetBuffer()` capacity padding; mark-read/mark-all-read state; EML `PUT` import and empty/invalid media errors; analysis queue POST; send/reply/relay SMTP wire headers and envelope recipients; session detail (including `errorType: "None"`), log, delete and delete-all; ServerLog filtering/clear; message delete/delete-all; and locked `/api/Server` property rejection. A successful reference `/api/Server` update is intentionally not exercised with `--baseappdatapath` because the 3.21.0 reference helper writes that update to the real `%APPDATA%\smtp4dev\appsettings.json` instead of the isolated data path.

## OAuth2 / XOAUTH2 parity (`test_oauth2_parity.py`)

```powershell
python tests/parity/test_oauth2_parity.py
```

Starts a local HTTPS mock OpenID Connect provider (CA + leaf certificate generated with OpenSSL), temporarily trusts the test CA in the current user's Root store so the .NET `HttpClient` accepts it (and removes it afterwards), starts both binaries with `--smtpallowanycredentials- --authenticationrequired --user=alice@example.com=secret` and OAuth2 authority/audience/issuer options, and runs SMTP `AUTH XOAUTH2` exchanges for valid, mismatched-subject, unconfigured-user, wrong-audience, wrong-issuer, expired, no-exp, no-subject, claim-order, unknown-kid and invalid-signature tokens. The Rust server gets `SSL_CERT_FILE=<test CA>` to trust the same local CA.

Windows shows a "Security Warning" dialog when adding/removing a root certificate; the script detects that dialog for its `powershell.exe` process and clicks Yes automatically.

## HTTPS / certificate configuration parity (`test_https_parity.py`)

```powershell
python tests/parity/test_https_parity.py
```

Generates a test CA + leaf certificate for `127.0.0.1` with OpenSSL and exports PFX files. Runs both binaries through three certificate scenarios:

1. `Kestrel:Certificates:Default` with a PFX path/password in the user `appsettings.json`, while `ServerOptions:Urls` / `--urls` listens on both `https://127.0.0.1:<port>` and `http://127.0.0.1:<port>`.
2. Certificate store reference configured entirely through environment variables (`ServerOptions__Urls`, `Kestrel__Certificates__Default__Location=CurrentUser`, `Store=My`, `Subject=127.0.0.1`, `AllowInvalid=true`), with the leaf PFX temporarily imported into `CurrentUser\My` and removed afterwards.
3. `Kestrel:Endpoints:Https` with a per-endpoint PFX certificate and `ServerOptions:Urls` set to `""`.

Each scenario verifies TLS actually serves the configured certificate/private key (Python validates the chain against the test CA) and compares the HTTPS `/api/Version` status/body/content-type, the index page, and the side-by-side plain HTTP listener against the reference.

## TUI parity (`test_tui_parity.py`)

```powershell
python tests/parity/test_tui_parity.py
```

Runs both binaries in their own Windows console windows, resizes the console via the small raster font so the 100x40 settings dialog fits, injects keyboard/mouse console input events, and reads the visible screen buffer. Covers:

- Main Messages/Sessions tabs, status bar, F1 help dialog, F5 refresh, F10 quit, tab switching by mouse
- SMTP message receipt into the TUI, message selection, detail overview/body, live search, detail tabs (Message, Headers, Parts, Attachments, Raw Source)
- Compose dialog fields, delivery through a mock relay SMTP server, success confirmation, and no capture of sent mail
- Message delete via confirmation (`Delete` button)
- Sessions list/details/log, Errors Only filter, session search
- Settings dialog sections/buttons, hostname editing, Manage Users/Manage Mailboxes dialogs and validation, Cancel behavior, and Add User/Add Mailbox dialogs

Persistence is verified by comparing the final `%TEMP%` data-dir `appsettings.json` written by the reference and Rust TUI flows (semantically identical JSON, only `ServerOptions` and `RelayOptions` sections, PascalCase names, numeric TLS enum values, added user/mailbox and edited hostname preserved). In the current reference .NET build, `SettingsManager.SaveSettings(...).Wait()` freezes the Terminal.Gui UI after the file has been written, so the reference persistence scenario performs Add User, Settings Save (hostname), and Add Mailbox in three consecutive restarts of the same data directory; the Rust scenario performs the same actions in one running session.

## CLI / environment / failure parity (`test_cli_parity.py`)

```powershell
python tests/parity/test_cli_parity.py
```

Compares the reference and Rust binaries byte-for-byte (normalizing only the runtime implementation description and the reference's `Program.cs:line` source locations in exception stacks) for:

- `--help`, `-h`, `-?` (exact Mono.Options wrapping, 191 lines including splash/logs; 180-line option body)
- unknown and positional arguments, unknown argument combined with `--help`, missing required values (`--smtpport`, `--user`)
- CLI configuration conversion failures: invalid Int32 (`Port`, `ImapPort`, relay `SmtpPort`), Int64 (`MaxMessageSize`), Boolean/enum (`TlsMode`, relay `TlsMode`) and empty `--smtpport=` (including info-log ordering before/after binding and exception stack shape)
- environment configuration conversion failures and the delayed `RelayOptions` binding path (`[ERR] Hosting failed to start` followed by `[FTL] A unhandled exception occurred.`)
- a live environment-bound server using `ServerOptions__*`, `RelayOptions__*`, `DesktopOptions__*`, nested arrays (`Users__0__*`, `Mailboxes__0__*`, `AutomaticEmails__0/1`), ignored single-underscore keys and CLI `--sessionstokeep` precedence; compares `/api/Server` (including `lockedSettings`), `/api/Mailboxes` order/shape and `/api/Version`

## HTML preview and sanitisation (`test_gpui_html_preview_e2e.py` + `smtp4dev-desktop` unit tests)

```powershell
cargo test --offline -p smtp4dev-desktop --lib html_preview
cargo build --offline -p smtp4dev-cli --bin smtp4dev
powershell -File scripts/build-gpui-wasm.ps1 -Profile release
python tests/parity/test_gpui_html_preview_e2e.py
```

The HTML preview uses a real browser engine in both builds: the native desktop embeds a `wry` child webview over the GPUI preview pane, and the browser/WASM build overlays a real `<iframe>` (`srcdoc`) over the canvas. There is no GPUI canvas HTML renderer fallback; when no browser surface is available the pane reports that HTML preview is unavailable.

Sanitisation is performed by the `ammonia` crate with a builder configured to reproduce the reference `sanitize-html` rules from `messageviewhtml.vue`: the default allowed tags plus `img`, `style`, `meta`, `head`, `html`, `body`; global `style`/`class`/`id`; tag-specific `a`/`img`/`meta`/`html`/`body` attributes; `script`/`textarea`/`option`/`xmp` content stripping; default URL schemes with the `img` override limited to `cid`/`data`; protocol-relative/relative URLs; empty-attribute handling; meta-refresh URL filtering; inline style declaration normalisation; and `srcset` candidate filtering. Document wrappers are preserved across ammonia's fragment parser via internal synthetic tags that are mapped back to `html`/`head`/`body` before the final DOM is built.

The unit tests verify reference sanitisation rules, raw/sanitised serialisation, dark color-scheme detection and inline image decoding. `test_gpui_html_preview_e2e.py` drives the real browser UI in headless Edge and verifies the iframe preview surface, sanitisation, CSS/DOM/flex/gradient rendering, CID/data images, iframe positioning, plain-text hiding and forced-dark filtering.

## SMTP/IMAP/POP3 success-path parity (`test_protocol_parity.py`)

```powershell
python tests/parity/test_protocol_parity.py
```

Compares successful protocol flows against the reference with exact transcripts (normalizing only IMAP completion timings, UIDs, internal dates and POP3 UID values): multipart/related and 8BITMIME SMTP deliveries, raw stored bodies and summary fields; POP3 CAPA/USER/PASS/STAT/LIST/UIDL/RETR/TOP/NOOP/RSET/DELE/QUIT and immediate deletion; IMAP LOGIN/LIST/LSUB/STATUS/SELECT/FETCH (envelope, body structure, header/body sections, UID), SEARCH, STORE/EXPUNGE flag semantics, COPY, APPEND, CREATE/RENAME/DELETE/SUBSCRIBE, CLOSE/EXAMINE and final folder/read-state checks through the REST API; and SMTP mailbox routing for recipient/header/source filters.

## SMTP/IMAP/POP3 failure-path parity (`test_protocol_failures.py`)

```powershell
python tests/parity/test_protocol_failures.py
```

Starts both binaries in three scenarios (default, `--authenticationrequired --smtpallowanycredentials- --user=alice@example.com=secret`, and `--maxmessagesize=100`) and compares exact protocol transcripts, normalizing only dynamic IMAP `Completed in N.NN seconds` values, POP3 UID UUIDs and the SMTP CRAM-MD5 challenge timestamp. Coverage includes:

- SMTP: unknown/malformed/sequence errors, RCPT syntax, `MAIL FROM` `SIZE`/`BODY`/`SMTPUTF8`/`AUTH`/unknown parameter handling (the reference advertises `SIZE` but ignores its value), STARTTLS when TLS mode is None, bad-command close after 10, DATA delivery and max-message-size `552` + close.
- IMAP: unauthenticated commands and login argument errors, SEARCH (empty, `ALL`, `CHARSET`, bad charset `BADCHARSET`, `SEEN`/`UNSEEN`/`FROM`/`SUBJECT`/`HEADER ""`), FETCH data items (`BODY[HEADER.FIELDS (...)]`, `BODY.PEEK`, `BODY[]`, `BODY[1]`, `BODY[1.MIME]`, `RFC822*`, invalid item/sequence-set wording), STORE add/remove/replace flags and response shapes, COPY/SELECT/CLOSE/EXPUNGE errors, QUOTA/NAMESPACE/ACL commands, 18 APPEND variants including parse-validation wording, TRYCREATE early error, literal completion and LumiSoft stalled-connection behaviour after APPEND/STARTTLS failure, and the 31-bad-command limit.
- POP3: pre-auth errors, seeded `LIST`/`UIDL`/`RETR`/`TOP`/`DELE`/`RSET`/`STAT` flow, missing-argument and extra-token cases, unknown commands.
- Authentication-required scenarios: SMTP AUTH PLAIN/LOGIN/CRAM-MD5/XOAUTH2 malformed/wrong/cancel/success paths + authenticated DATA delivery, IMAP LOGIN failures/success, POP3 USER/PASS failures/success.

## Expression editor and validation (`smtp4dev-expr-help`, `smtp4dev-core` unit tests)

```powershell
cargo test --offline -p smtp4dev-expr-help
cargo test --offline -p smtp4dev-core scripting
```

Verifies the expression-editor help data transcribed from the reference `jsexpressioneditor.vue` (type titles/descriptions/return values/placeholders, top-level variable properties, available variable names per type, 5 standard API functions, 17 JavaScript operators, 11 examples per type), plus Boa-based `new Function('return ' + expression)` syntax-check semantics used by the shared GPUI Fluent settings UI compiled for native and WebAssembly.

## Scripting hooks (`test_scripting_parity.py`)

```powershell
python tests/parity/test_scripting_parity.py
```

Compares 54 scripting-hook checks against the reference with `appsettings.json` expressions:

- `CommandValidationExpression`, `RecipientValidationExpression` and `MessageValidationExpression`: accept (`true`/`null`/truthy), number return (custom code + reference rejection wording, including the command hook's `Message rejected by CommandValidationExpression` typo), string return (`554 <string>`), `false` (specific rejection wording), `error(code, message)` custom response, runtime JS exception wording (`...ValidationExpression failed`, recipient `550 Recipient rejected`), and `disconnect()` closing silently without an SMTP response.
- `CredentialsValidationExpression`: `true` -> `235 Authenticated OK`, `false` and runtime JS errors -> `535 Authentication failure`, `error()` custom response, `disconnect()` silent close; CRAM-MD5 and XOAUTH2 credential `Type`/fields.
- Injected property access matches Jint's .NET interop: both PascalCase and camelCase (`command.Verb`/`command.verb`, `credentials.Username`/`credentials.username`, `message.Subject`/`message.subject`, `session.Id`/`session.id`), plus command `Text`, `IsValid`, `IsEmpty`, message `From` from the MIME From header (and empty when absent), and session fields.
- Malformed expressions in `appsettings.json` make both binaries exit nonzero at startup with `Hosting failed to start` (the reference Jint `Engine.PrepareScript` throws `ScriptPreparationException`).

Dynamic CRAM-MD5 challenges are normalized in the comparison.

## TLS protocol parity (`test_tls_protocol_parity.py`)

```powershell
python tests/parity/test_tls_protocol_parity.py
```

Generates a CA/leaf certificate and PFX with OpenSSL, starts both binaries with `--tlsmode=StartTls --pop3tlsmode=StartTls --tlscertificate=<pfx> --tlscertificatepassword=change-me` (and a second `ImplicitTls` scenario), and verifies 19 checks:

- SMTP STARTTLS: `220 Ready to start TLS`, real TLS handshake validated against the test CA, presented certificate DER identical to the leaf, post-TLS EHLO drops `STARTTLS`, exact transcript match.
- SMTP implicit TLS: handshake from connect, certificate validation, EHLO/STARTTLS/QUIT transcript match.
- POP3 STLS: `+OK Begin TLS negotiation`, real TLS handshake + certificate verification, CAPA advertises STLS before/after, USER/PASS/STAT/QUIT transcript match.
- POP3 implicit TLS: handshake from connect, CAPA omits STLS, transcript match.
- IMAP STARTTLS: reference IMAP server has no SSL certificate bound, so both return `a2 NO TLS not available: Server has no SSL certificate.` and stall the connection without processing further commands.

## SignalR/WebSocket notification parity (`test_websocket_notifications.py`)

```powershell
python tests/parity/test_websocket_notifications.py
```

Against the pinned 3.21.0 release, verifies `/hubs/notifications/negotiate` advertises WebSockets, the direct WebSocket upgrade and SignalR JSON handshake, no response to client keepalive type-6 frames, exact delivery event ordering (`serverlogreceived`, `sessionupdated`, `messageschanged`, `sessionschanged`), identical normalized `serverlogreceived` payloads and `messageschanged` after a local SMTP delivery.

## Server log API parity (`test_serverlog_parity.py`)

```powershell
python tests/parity/test_serverlog_parity.py
```

Against the pinned 3.21.0 release, compares the 23 fresh-start `/api/ServerLog/entries` entries (Program, SQLite, EF migrations and migration warnings, mailbox/folder creation, TLS/listeners, web listener), `/api/ServerLog/sources`, `/api/ServerLog/levels`, the CRLF `GET /api/ServerLog` text, and five SMTP-delivery entries (session start/message received/processing/processing complete/session complete). Only dynamic timestamps, UUIDs, durations, paths, bound ports and the runtime-description line are normalized.

## Settings API edge-case parity (`test_settings_parity.py`)

```powershell
python tests/parity/test_settings_parity.py
```

Against the pinned 3.21.0 release, verifies `/api/Server` `settingsAreEditable`, `lockedSettings` keys and `relayPassword` visibility for default, `--nousersettings`, `--locksettings`, combined and `--relaypassword` scenarios. It also compares 401 status/body for POST attempts against locked settings and locked CLI properties.

## GPUI browser attachment E2E (`test_gpui_attachment_e2e.py`)

Requires Microsoft Edge, the Python `websocket-client` package, and the release WASM bundle:

```powershell
python -m pip install websocket-client
python tests/parity/test_gpui_attachment_e2e.py
```

Runs GPUI in headless Edge, drives Compose, selects multiple temporary files through the actual browser file chooser, dispatches cancellation on a second picker, and sends them through an isolated local SMTP relay. It compares filenames, MIME types, exact bytes and HTML body against the 3.21.0 `/api/Messages/send` multipart contract. It edits and saves the host name through the GPUI settings screen, then delivers a local SMTP message and verifies its unread state in the message list, that selecting its row loads the detail DTO, HTML and plain-text bodies, source and analysis, that opening it clears the folder unread state, and that selecting a MIME part loads per-part source/encoded source. It then exercises User Settings (page size, auto-view, dark mode, reference `smtp4dev-client-settings` localStorage and Fluent dark appearance), structured Users and Mailboxes tabs (validation rejection, saved rows, header filters and appdata persistence), checks that the browser console has no App-borrow or font-resolution panics, and restarts the Rust server to verify SignalR reconnect. No message is sent outside localhost.

## Database upgrade compatibility (`test_db_upgrade.py`)

Run from the repository root with the Rust server binary available at `%TEMP%\smtp4dev-target\debug\smtp4dev.exe` (or set `RUST_EXE`). By default this uses the small synthetic `tests/parity/fixtures/smtp4dev-3.20.1-upgrade.db` fixture (22 migrations, 2 messages, 3 sessions); set `APPDATA_DB` to a copy of a specific older-version database to test it instead. The source DB is only copied and is never opened for writing by the test.

```powershell
python tests/parity/test_db_upgrade.py
```

It verifies:

1. An existing older-version `.NET` database (`%APPDATA%\smtp4dev\database.db`, 22 migrations, 2 messages, 3 sessions) is migrated by Rust to all 26 migrations with messages/sessions still readable/parsable.
2. The Rust-migrated database is then opened by the current `.NET` binary and both messages and sessions remain readable (round trip).
3. Fresh databases created by `.NET` and Rust have identical table sets, migrations and normalized `CREATE TABLE` SQL.
4. The upgraded old database's table structures (columns/types/defaults/FKs/indexes via SQLite PRAGMAs) match a fresh current `.NET` database.
