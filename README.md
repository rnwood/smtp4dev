# <img src='assets/logo.png' alt='logo'/>
**smtp4dev - the fake SMTP email server for development and testing.**

[Website](https://smtp4dev.github.io/) · [Documentation](https://smtp4dev.github.io/docs/) · [Email testing guides](https://smtp4dev.github.io/guides/) · [Rust port releases](https://github.com/smtp4dev/smtp4dev-rust/releases)

> **Rust 4.x implementation:** This repository is the Rust implementation of smtp4dev. It keeps the official APIs, CLI, environment variables, settings files, database schema/migrations and SMTP/IMAP/POP3 behaviour, while providing native Windows, browser and terminal UIs. Releases publish through the existing smtp4dev channels: WinGet (`Rnwood.Smtp4dev`, `Rnwood.Smtp4dev.Desktop`), Docker Hub (`rnwood/smtp4dev`), the `Rnwood.Smtp4dev` .NET global tool package and the same GitHub release asset names. Rust release numbering is independent from the upstream API version; `/api/Version` follows the selected upstream 3.21.0 baseline (`3.21.0.0`). See [RELEASING.md](RELEASING.md) for the channel map and seamless-upgrade design.

A dummy SMTP server for Windows, Linux, macOS and any platform where .NET 10 is available. Lets you test your application without spamming your real customers.

smtp4dev supports many advanced features:
- OpenAPI/Swagger API
- IMAP and POP3 access to retrieve and delete messages
- SMTP session logging
- Terminal User Interface (TUI) mode for terminal and SSH environments
- UTF8 support
- Viewport size switcher to simulate mobile etc (81 device viewports, rotate and zoom)
- Multipart MIME inspector
- HTML compatibility report and HTML validation
- TLS/SSL with implicit and STARTTLS modes and auto self-signed cert generation
- Authentication (including OAuth2/XOAUTH2)
- Multiple mailboxes along with rules to control what message goes where
- Reply, compose and relay messages (requires a configured relay SMTP server), including automatic-relay rules
- Scripting expressions including error simulation
- Background message analysis (spam, grammar, HTML compatibility and HTML validation) with rolled-up warnings in the message list and Analysis tab, exposed through the REST API
- Native Fluent 2 desktop app (`gpui-fluent-ui`) with tray integration and the same backend/API as the browser and CLI hosts

*If you're looking for the older v2 Windows only GUI version. [Grab it here](https://github.com/smtp4dev/smtp4dev/releases/tag/v2.0.10).*

## Download and install

smtp4dev 4.x is available through the same channels and package names as the .NET 3.x releases:

**Windows Package Manager (WinGet)** — Windows 10/11:

```powershell
winget install Rnwood.Smtp4dev             # console/server edition
winget install Rnwood.Smtp4dev.Desktop     # desktop app edition (Windows x64, tray icon)
winget upgrade Rnwood.Smtp4dev
winget upgrade Rnwood.Smtp4dev.Desktop
```

**Docker Hub** — Linux and Windows container images (`latest`, `v4`, `v4.<minor>`, `prerelease`):

```bash
docker run --rm -it \
  -p 127.0.0.1:5000:80 -p 127.0.0.1:25:25 -p 127.0.0.1:143:143 -p 127.0.0.1:110:110 \
  -v smtp4dev-data:/smtp4dev rnwood/smtp4dev:v4
```

**NuGet / .NET global tool** — same `Rnwood.Smtp4dev` package ID and `smtp4dev` command, recommended for macOS and any platform with the .NET 10 SDK/runtime:

```bash
dotnet tool install -g Rnwood.Smtp4dev
dotnet tool update -g Rnwood.Smtp4dev
```

**GitHub Releases** — download archives from [smtp4dev-rust releases](https://github.com/smtp4dev/smtp4dev-rust/releases) with the upstream asset names:

| Asset | Platform |
| --- | --- |
| `Rnwood.Smtp4dev-win-x64-<tag>.zip` | Windows x64 standalone server/console binary |
| `Rnwood.Smtp4dev-win-arm64-<tag>.zip` | Windows ARM64 standalone server/console binary |
| `Rnwood.Smtp4dev.Desktop-win-x64-<tag>.zip` | Windows x64 native Fluent 2 desktop app (`smtp4dev.exe`) |
| `Rnwood.Smtp4dev-linux-x64-<tag>.zip` | Linux x64 standalone binary |
| `Rnwood.Smtp4dev-linux-arm64-<tag>.zip` | Linux ARM64 standalone binary |
| `Rnwood.Smtp4dev-linux-arm-<tag>.zip` | Linux ARM32 standalone binary |
| `Rnwood.Smtp4dev-linux-musl-x64-<tag>.zip` | Linux x64 MUSL standalone binary (Alpine) |
| `Rnwood.Smtp4dev-macos-x64-<tag>.zip` / `...-macos-arm64-...zip` | macOS Intel / Apple Silicon standalone binaries |
| `Rnwood.Smtp4dev-noruntime-<tag>.zip` | Architecture-independent .NET 10 launcher with bundled native runtimes for Windows, Linux and macOS |
| `SHA256SUMS.txt` | SHA-256 checksums for the archives |

Each server archive contains `smtp4dev`/`smtp4dev.exe`, the legacy `Rnwood.Smtp4dev` launcher shim, `appsettings.json`, `wwwroot/`, `harper-wasi/` and `rspamd-wasi/` next to the executable. The desktop archive contains `smtp4dev.exe`, `Rnwood.Smtp4dev.Desktop.cmd`, the web/runtime assets and `appsettings.json`. Extract, then run:

```powershell
# Desktop app (Windows archive)
smtp4dev.exe --baseappdatapath "$env:TEMP\smtp4dev-rust-data" --smtpport=2527 --imapport=1145 --pop3port=1112

# Web/API/CLI/TUI host
smtp4dev.exe --baseappdatapath "$env:TEMP\smtp4dev-rust-data" --urls=http://localhost:5000 --smtpport=2525 --imapport=1143 --pop3port=1110
```

On Linux/macOS, `chmod +x smtp4dev` if the extractor did not preserve permissions.

**Windows service** — run as Administrator from the extracted Windows archive:

```powershell
smtp4dev --install-service
sc.exe start Smtp4dev
smtp4dev --uninstall-service
```

### Seamless upgrade from .NET 3.x

Keep your existing `%APPDATA%\smtp4dev` (or `$XDG_CONFIG_HOME/smtp4dev` / Docker volume). The SQLite `database.db` schema and 26 EF migration rows, `appsettings.json` user settings, environment variables, certificates and ports are shared with 3.21.0 and round-trip compatible. Update with the existing channel commands (`winget upgrade`, `dotnet tool update -g Rnwood.Smtp4dev`, `docker pull rnwood/smtp4dev:latest`, or extract the new GitHub archive over the old installation while keeping the data directory). See [RELEASING.md](RELEASING.md) for the full channel and upgrade contract.

## How smtp4dev Compares

There are several fake SMTP servers available for development and testing. Here's how smtp4dev stacks up against other popular options:

| Feature | smtp4dev (Rust port) | MailHog | MailCatcher | MailDev | FakeSMTP4 |
|---------|----------------------|---------|-------------|---------|-----------|
| **Web Interface** | ✅ Advanced | ✅ Basic | ✅ Basic | ✅ Basic | ✅ Desktop GUI |
| **Terminal UI (TUI)** | ✅ Messages and sessions | — | — | — | — |
| **SMTP Server** | ✅ | ✅ | ✅ | ✅ | ✅ |
| **IMAP Server** | ✅ | — | — | — | — |
| **API (REST/OpenAPI)** | ✅ Swagger docs | ✅ Basic | ✅ RESTful | ✅ Basic | — |
| **HTML Email Rendering** | ✅ Advanced | ✅ Basic | ✅ Basic | ✅ Basic | ✅ Basic |
| **HTML Compatibility Reports** | ✅ | — | — | — | — |
| **Responsive Email Testing** | ✅ Viewport switcher | — | — | ✅ Resizable | — |
| **MIME Parts Inspector** | ✅ | — | — | — | — |
| **SMTP Session Logging** | ✅ Detailed | — | — | — | — |
| **TLS/SSL Support** | ✅ Auto-cert generation | — | ✅ | ✅ Basic | — |
| **Authentication** | ✅ | ✅ Basic | — | ✅ Basic | — |
| **Multiple Mailboxes** | ✅ With rules | — | — | — | — |
| **Message Relay** | ✅ With rules | ✅ Basic | — | ✅ Basic | — |
| **Message Composition** | ✅ | — | — | — | — |
| **Scripting & Error Simulation** | ✅ | ✅ Limited | — | — | — |
| **Dark Mode** | ✅ Email preview dark colour schemes | — | — | — | — |
| **Cross-Platform** | ✅ Rust | ✅ Go | ✅ Ruby | ✅ Node.js | ✅ Java |
| **Docker Support** | - | ✅ | ✅ | ✅ | - |

### Sources

1. [MailHog GitHub Repository](https://github.com/mailhog/MailHog) - Features verified from official documentation
2. [MailCatcher GitHub Repository](https://github.com/sj26/mailcatcher) - Features verified from official documentation
3. [MailDev GitHub Repository](https://github.com/maildev/maildev) - Features verified from official documentation
4. [FakeSMTP GitHub Repository](https://github.com/Nilhcem/FakeSMTP) - Features verified from official documentation
5. MailHog API: [APIv1](https://github.com/mailhog/MailHog/blob/master/docs/APIv1.md) and [APIv2](https://github.com/mailhog/MailHog/blob/master/docs/APIv2.md) documentation
6. MailCatcher API: RESTful URLs documented in [README](https://github.com/sj26/mailcatcher#api) but no formal API documentation
7. MailDev API: [REST API documentation](https://github.com/maildev/maildev/blob/master/docs/rest.md)
8. MailDev responsive testing: ["Test responsive emails with resizable preview pane"](https://github.com/maildev/maildev#features)
9. MailDev TLS/SSL: [SSL options documented](https://github.com/maildev/maildev#usage) (`--incoming-secure`, `--incoming-cert`, `--incoming-key`)
10. MailHog authentication: [HTTP basic authentication](https://github.com/mailhog/MailHog/blob/master/docs/Auth.md) for UI and API
11. MailDev authentication: [Authentication options](https://github.com/maildev/maildev#usage) (`--incoming-user/pass`, `--web-user/pass`)
12. MailHog relay: ["Release messages to real SMTP servers"](https://github.com/mailhog/MailHog#features)
13. MailDev relay: ["Ability to relay email to an upstream SMTP server"](https://github.com/maildev/maildev#features) with auto-relay mode
14. MailHog scripting: [Chaos Monkey for failure testing](https://github.com/mailhog/MailHog/blob/master/docs/JIM.md)

### Why Choose smtp4dev?

**For Advanced Development & Testing**: If you need comprehensive email testing capabilities, smtp4dev offers features not found in other tools like HTML compatibility analysis, responsive design testing, and detailed SMTP session logging.

**For Production-Like Testing**: With IMAP support, TLS/SSL, authentication, and multiple mailboxes, smtp4dev can simulate real email server behavior more accurately.

**For Team Workflows**: The advanced web interface, API documentation, and message relay capabilities make smtp4dev ideal for development teams and CI/CD pipelines.

**For Modern Email Development**: Responsive email testing, HTML validation, and compatibility reports help ensure your emails work across all clients and devices.

> <a style="float: right" href="https://www.patreon.com/bePatron?u=38204828" data-patreon-widget-type="become-patron-button"><img alt='Become a Patreon' src='https://c5.patreon.com/external/logo/become_a_patron_button.png' height="30px"></a> <a style="float: right" href='https://www.paypal.me/rnwood'><img alt='Donate' src='https://www.paypalobjects.com/webstatic/en_US/btn/btn_donate_pp_142x27.png'/></a> *If you find smtp4dev useful, please consider supporting further development by making a donation to the upstream project*

## Getting Started

[Installation Instructions](https://smtp4dev.github.io/docs/installation/)

[Configuration](https://smtp4dev.github.io/docs/configuration/)

[Configuring your programs to send mails to smtp4dev](https://smtp4dev.github.io/docs/configuring-clients/)

[API](https://smtp4dev.github.io/docs/api/)

[View Full Documentation](https://smtp4dev.github.io/docs/)

[**Email Testing Guides** - step-by-step setup for popular frameworks, apps and tools](https://smtp4dev.github.io/guides/)

For this Rust port, see [Build](#build) below for building the native desktop app and CLI from source.

## Security

**Docker Users**: Please read [Docker Security Guidelines](https://smtp4dev.github.io/docs/docker-security/) to prevent accidental public exposure of your smtp4dev instance to the world!

## Screenshots

The screenshots below are from the native Fluent 2 desktop app (generated from the headless `capture` example against a live backend); the browser UI exposes the same messages, analysis and settings.

### Main Message Interface
The main interface showing received emails with sender, recipient, subject, warnings, and timestamps.
![Message List Interface](screenshots/fluent-messages.png)

### HTML Email Rendering & Viewport Simulation
View HTML emails with rich formatting, CSS grid/gradients/backgrounds/transforms, and viewport size simulation for testing responsive email designs.
![Message Detail View](screenshots/fluent-message-view.png)
![Mobile Viewport Preview](screenshots/fluent-preview-mobile.png)
![50% Zoom Preview](screenshots/fluent-preview-zoom50.png)

### HTML Compatibility Analysis
Comprehensive email client compatibility reports showing which HTML/CSS features are supported across different email clients.
![HTML Analysis View](screenshots/fluent-analysis-compatibility.png)

### Message Source
Inspect the raw source of the message for debugging.
![Message Source View](screenshots/fluent-message-source.png)

### SMTP Session Logging
View detailed SMTP session logs to debug email delivery issues and protocol interactions.
![SMTP Sessions View](screenshots/fluent-sessions.png)

### MIME Parts Inspector
Analyze multipart emails with attachments using the built-in MIME inspector.
![MIME Parts Inspector](screenshots/fluent-mime-parts.png)

### Dark Mode Support
Email preview dark colour-scheme modes (Auto, Auto force, Light force, Dark/Dark force) with the reference forced-dark `invert()` behaviour for light-only emails. Additional native Fluent theme polish remains in progress.
![Dark Mode Preview](screenshots/fluent-preview-dark-force.png)

### Background Message Analysis
Messages appear in the list immediately and are analysed in the background with bundled Rspamd and Harper WebAssembly runtimes plus server-side HTML checks. The unified **Warnings** column shows the rolled-up warning count with details on hover and updates live when analysis completes. The **Analysis** tab contains Spam, Grammar, HTML Compatibility and HTML Validation results. No message content leaves the machine, and all results are available through `GET /api/Messages/{id}/analysis`. See [Spam Scoring](https://smtp4dev.github.io/docs/Spam-Scoring/) and [Grammar Check](https://smtp4dev.github.io/docs/Grammar-Check/).
![Message List with Warnings](screenshots/fluent-messages.png)
![Analysis Tab](screenshots/fluent-analysis.png)
![Grammar Analysis](screenshots/fluent-analysis-grammar.png)
![HTML Compatibility Analysis](screenshots/fluent-analysis-compatibility.png)
![HTML Validation Analysis](screenshots/fluent-analysis-validation.png)
![Analysis Settings](screenshots/fluent-settings-analysis.png)
[![FOSSA Status](https://app.fossa.com/api/projects/git%2Bgithub.com%2Fsmtp4dev%2Fsmtp4dev.svg?type=shield)](https://app.fossa.com/projects/git%2Bgithub.com%2Fsmtp4dev%2Fsmtp4dev?ref=badge_shield)

## Rust port details

## Workspace

| Crate | Purpose |
| --- | --- |
| `crates/smtp4dev-core` | Settings/CLI layering, SQLite schema/migrations, MIME/EML parsing, SMTP, IMAP, POP3, relay, server log, Rspamd/Harper WASI scanners, server-side HTML checks (Boa), Jint-compatible expression host, unified analysis worker |
| `crates/smtp4dev-web` | Axum REST API, auth, ETag, BasePath, Swagger, SignalR-compatible notification hub |
| `crates/smtp4dev-gpui-web` | Single-threaded GPUI Web/WASM launcher for the shared `smtp4dev-desktop` UI library, served at `/` |
| `crates/smtp4dev-cli` | `smtp4dev` binary, CLI parsing/help, service install helpers, startup orchestration |
| `crates/smtp4dev-desktop` | Native Fluent 2 desktop app (`smtp4dev-desktop.exe`), tray integration, headless screenshot example |
| `vendor/` | Small patches needed for dependency resolution / Boa compatibility: `boa_parser`, `boa_engine`, `gpui_renderer_d3d11` |

## Native desktop (`gpui-fluent-ui`)

`smtp4dev-desktop` starts the complete Rust backend in-process on an ephemeral loopback URL (`http://127.0.0.1:0`) and drives the same REST API as the browser UI. It includes:

- Fluent `TitleBar`, `Nav`, `DataGrid`, `TabList`, `Input`/`SearchBox`/`Textarea`, `Select`, `Switch`, `Button`, `Badge`, `ProgressBar`, `MessageBar`, `Dialog`, `Toaster`, etc.
- Message list with upstream-style toolbar actions (Compose, Import, Delete, Relay, Refresh, Mark all as read, Clear), mailbox/folder selection, search, sortable columns, warnings badges, pagination and live refresh over the SignalR-compatible WebSocket hub (`Live` status). The sidebar nests mailboxes and their folders using the same Element Plus icons as the existing smtp4dev UI.
- Message detail: native HTML preview rendered with a CSS/DOM box-layout engine (HTML5 DOM + sanitize-html-equivalent markup filtering, `<style>` and inline style cascade with specificity/`!important`/variables/calc/media queries, block/inline formatting, tables, flexbox, CSS grid, floats, positioning, lists, typography, backgrounds/borders/radius, gradients, background-size/repeat/position, transforms, clip-path, inline `cid:`/`data:` images and CSS `url()` background images, plus the reference sanitization warning with **Disable (DANGER!)**). Preview toolbar: all 81 reference device viewport sizes with rotate and 5px frame, zoom 150%/125%/100%/75%/50%, and Auto / Auto (force) / Light (force) / Dark (or Dark (force)) colour-scheme selector using the reference `filter: invert()` forced-dark behaviour and persisted preference.
- Plain text, headers, MIME parts, source and unified analysis tabs (Spam/Rspamd, Grammar/Harper, HTML Compatibility, HTML Validation).
- Reply, Reply all, Relay and Delete flows.
- Compose dialog (HTML body) through the configured relay.
- Sessions list + session log; Server Log view with level/source/search filters and Clear.
- Server settings tabs (General, SMTP, IMAP, POP3, Relay, Analysis, Desktop) with locked-field handling, users/mailboxes JSON editors, save/reload.
- Windows tray icon matching the .NET desktop app: Hide/Show, Show/Hide console, Exit, left-click toggle, and minimise-to-tray following `desktopMinimiseToTrayIcon`.

### Build

With the standard MSVC toolchain and Windows SDK (Visual Studio Build Tools with the C++ workload):

```powershell
cargo build --release -p smtp4dev-desktop --bin smtp4dev-desktop
```

On this machine no MSVC linker/Windows SDK was available, so the app was built with the **GNU** toolchain plus a shader compiler. GPUI embeds Direct3D shaders compiled by `fxc`; `fxc2` (MSYS2 `mingw-w64-fxc2`, which emits a C array) was wrapped to translate `/nologo /T /E /Fo /Od /Zi` arguments and convert its C array into raw `.cso` DXBC files:

```powershell
$env:GPUI_FXC_PATH = "$env:TEMP\fxc2\ucrt64\bin\fxc.exe"   # wrapper around fxc-real.exe + d3dcompiler_47.dll
$env:CARGO_TARGET_DIR = "$env:TEMP\smtp4dev-target"         # path must not contain spaces (windres)
cargo +stable-x86_64-pc-windows-gnu build -p smtp4dev-desktop --bin smtp4dev-desktop
```

`vendor/gpui_renderer_d3d11` adds context to pipeline creation errors only; it compiles the same shaders.

### Run

Run from the repository root so bundled `assets/` and `appsettings.json` are found (or ship them beside the exe):

```powershell
smtp4dev-desktop.exe --baseappdatapath "$env:TEMP\smtp4dev-native-data" --smtpport=2527 --imapport=1145 --pop3port=1112
```

Set `SMTP4DEV_SHOW_CONSOLE=1` to keep the console visible at startup.

### Headless screenshots / UI verification

The `capture` example renders the real `DesktopApp` view offscreen through GPUI's Direct3D 11 renderer (`Window::capture_screenshot`) against a running backend. This works without a visible desktop session:

```powershell
cargo +stable-x86_64-pc-windows-gnu build -p smtp4dev-desktop --example capture
target\debug\examples\capture.exe http://localhost:<port> screenshots
```

Generated screenshots live in `screenshots/`:

- `fluent-messages.png`
- `fluent-message-view.png`
- `fluent-preview-mobile.png`
- `fluent-preview-zoom50.png`
- `fluent-preview-dark-force.png`
- `fluent-message-source.png`
- `fluent-mime-parts.png`
- `fluent-analysis.png`
- `fluent-analysis-grammar.png`
- `fluent-analysis-compatibility.png`
- `fluent-analysis-validation.png`
- `fluent-sessions.png`
- `fluent-serverlog.png`
- `fluent-settings.png`
- `fluent-settings-smtp.png`
- `fluent-settings-analysis.png`
- `fluent-compose.png`

### GPUI browser frontend (WASM)

The shared GPUI Fluent UI is compiled for GPUI's single-threaded Web platform and is the only browser frontend served by the Rust host. With the matching `wasm-bindgen-cli` version (`0.2.131` for the current lockfile), run:

```powershell
cargo install wasm-bindgen-cli --version 0.2.131 --locked
.\scripts\build-gpui-wasm.ps1 -Profile release
```

Then open `/` on the running smtp4dev host (`/gpui` is an alias). The release bundle emits a ~21 MB WASM module plus JS glue; the server host serves it from `wwwroot/assets/gpui-web` (release archives bundle it automatically).

## PR-stage features

- **#2199 HTML checks**: bundled `html-validate` + `doiuse-email` server bundle with Boa. The upstream bundle was transformed with Babel's arrow-function plugin (`scripts/transform-server-checks.cjs`) because Boa 0.22 loses the lexical `this` binding of nested arrow functions inside class methods, which broke every `html-validate` rule. ES2023 array/grouping helpers used by the bundle are polyfilled in `analysis.rs`. Regression tests: `crates/smtp4dev-core/tests/html_checks.rs`.
- **#2200 Rspamd spam scoring**: WASI Rspamd scanner via Wasmtime 52; scores, thresholds, rules and symbols are surfaced in the API and native Analysis pane.
- **#2201 unified background analysis**: single worker produces MIME, spam, grammar (Harper WASI) and server-side HTML compatibility/validation results, persisted as analysis summary/results.

## Verified in this working session

- `cargo check --workspace` passes with GNU toolchain; `cargo check -p smtp4dev-gpui-web --target wasm32-unknown-unknown` passes.
- `cargo test -p smtp4dev-core --test html_checks`: **4 passed; 0 failed** (invalid markup produces rule warnings, valid markup none, empty config none, compatibility reports warnings).
- Native `smtp4dev-desktop.exe` starts, logs `Fluent window opened`, listens on SMTP/IMAP/POP3 + ephemeral web URL, accepts SMTP mail, runs unified analysis with real HTML validation warnings, and refreshes the Fluent UI through the live hub.
- Real rendered Fluent views captured from the running backend (see `screenshots/`).
- **PR-stage analysis parity** against the reference .NET binary: identical spam scores/rules/symbols, identical Harper grammar lint lists *including character offsets* (`10/2/0` lints for Quarterly/WIN/EML), identical HTML compatibility and HTML validation arrays, and identical unified `/analysis` JSON.
- **API/DTO parity — ALL PASS against upstream 3.21.0** (`tests/parity/test_api_parity.py`): Version, ClientSettings, Server DTO, Mailboxes, folders, summaries, detail DTOs (parts/headers/sizes/addresses), `/html`, `/plaintext`, `/source`, `/raw`, `/download` bodies + cache headers, ETag/304, grammar/compat/validation/analysis endpoints, ProblemDetails 400s, 404 statuses/content types/bodies, and sessions lists.
- **Server log API parity — ALL PASS against upstream 3.21.0** (`tests/parity/test_serverlog_parity.py`): fresh-start `/api/ServerLog/entries` (23 identical entries including migration, mailbox/folder creation, TLS/listener startup and runtime lines), `/api/ServerLog/sources`, `/api/ServerLog/levels`, `/api/ServerLog` text, and the five SMTP-delivery entries; normalized only for dynamic timestamps/UUIDs/durations, runtime description, paths and bound ports. `/api/ServerLog` text now uses the reference CRLF-terminated `formattedMessage` lines, and timestamp JSON matches System.Text.Json's trimmed fractional format.
- **DB upgrade compatibility — ALL PASS against upstream 3.21.0** (`tests/parity/test_db_upgrade.py`): a synthetic database created by the official 3.20.1 release (22 migrations, 2 messages, 3 sessions) is migrated by Rust to 26 migrations while preserving data; the result opens again in .NET 3.21.0 with data intact; fresh .NET/Rust databases have identical tables, migrations and normalized SQL; upgraded table structures match a fresh 3.21.0 schema. The committed fixture is synthetic; `APPDATA_DB` can point at a user-provided database, which the test copies before opening.
- **CLI/help/env/failure parity — ALL PASS against upstream 3.21.0** (`tests/parity/test_cli_parity.py`, 27 checks): `--help`, `-h`, `-?` output is identical to Mono.Options (exact 191-line count and 180-line option-description body, including hyphen/URL wrapping); unknown/positional arguments, missing option values and `--unknown --help` match; invalid Int32/Int64/Boolean/enum configuration values from both CLI options and environment variables produce the reference `.NET` `InvalidOperationException`/`ArgumentException`/`FormatException` wording and binder/hosting stack shape; environment-variable binding for `ServerOptions`, `RelayOptions` and `DesktopOptions` scalar/boolean/nested-array values (Users, Mailboxes, AutomaticEmails), single-underscore variables being ignored, CLI precedence over env, `lockedSettings`, mailbox ordering and `/api/Server` DTO are identical. The underlying `--urls` runtime-only binding, console log format (`[INF] ...` etc.) and startup log ordering were also aligned.
- **Settings API edge-case parity — ALL PASS against upstream 3.21.0** (`tests/parity/test_settings_parity.py`): verifies `settingsAreEditable`, `lockedSettings` keys and `relayPassword` visibility for default, `--nousersettings`, `--locksettings`, combined and `--relaypassword` modes, plus identical 401 status/body for POST attempts against locked settings and locked CLI properties.
- **JavaScript expression editor parity - ALL PASS** (`crates/smtp4dev-expr-help` unit tests: 5 passed; syntax-validation unit test: 1 passed): the GPUI Fluent settings UI implements the reference `jsexpressioneditor.vue` behavior — type-specific header/description/return values/placeholder, collapsible **Available Variables** with expandable property tables and click-to-insert, **Standard API Functions**, **JavaScript Operators**, **Example Expressions**, validation using `new Function('return ' + expression)` semantics with the exact success/syntax-error messages and Save disabled after invalid validation, and local draft edits committed only by Save Expression. Native and WASM GPUI use this shared implementation.
- **Scripting hook parity - ALL PASS against upstream 3.21.0** (`tests/parity/test_scripting_parity.py`, 54 checks; core scripting unit tests: 7 passed): command, recipient, message and credential validation hooks compared against the running reference for numeric/string/boolean false/custom `error(code,msg)`/runtime JS failure/disconnect outcomes; Jint-compatible case-insensitive (PascalCase and camelCase) injected `.NET` object properties and fields including command `Text`/`IsValid`/`IsEmpty`, session fields, message `Subject`/`From` and CRAM-MD5/XOAUTH2 credential properties; `disconnect()` closes the connection without an SMTP response while `error()` returns the custom response; malformed hook expressions fail startup with `Hosting failed to start` like the reference; automatic-relay truthiness matches Jint `AsBoolean()`.
- **Native HTML preview parity - ALL PASS** (`crates/smtp4dev-desktop/src/html_preview` unit tests: 18 passed; `tests/parity/test_native_preview.py`, 20 checks): HTML5 parsing and sanitizer parity (disallowed tags/attributes, `img` `cid`/`data`-only scheme override, `a` URL schemes, style normalization, `wasSanitized` detection, dark-mode detection); CSS cascade/specificity/`!important`/inheritance/`var()`/`calc()`/units/`@media (prefers-color-scheme)`; native layout geometry for content-box borders/padding/margins, wrapping inline text, tables with percentage columns and cell backgrounds, flexbox grow/gap/stretch, CSS grid (`fr`, fixed columns, `repeat(auto-fill,minmax())`, gaps, spans/placement), absolute positioning, float wrapping, lists/markers, shrink-to-fit inline-blocks, inline images at intrinsic/CSS sizes with data-URL and `cid:` decoding, CSS background-image painting with `background-size`/`repeat`/`position` tiling, linear/multi-stop gradients (2-stop native GPUI gradient, multi-stop/radial sampled), `transform` translate/scale, `clip-path` inset/circle/ellipse and vector-clipped solid polygon fills, and placeholder fallback. The full desktop capture regression seeds a `multipart/related` message with CSS, a `cid:` logo, a `data:` image, CSS background image, grid, gradient, tiled/positioned background and inset/polygon clip-path boxes; runs the headless GPUI `capture` example and verifies the rendered pixel bounds plus toolbar variant screenshots (mobile viewport 5px frame, 50% zoom, forced-dark inversion).
- **OAuth2/XOAUTH2 token validation parity — ALL PASS** (`tests/parity/test_oauth2_parity.py`, 24 checks against a local HTTPS OpenID Connect mock): OpenID discovery + JWKS retrieval over HTTPS (HTTP authorities rejected like the reference), RS256/RS384/RS512 RSA signature verification, `exp`/`nbf` lifetime with 5-minute clock skew and NotBefore-vs-Expires check, issuer/audience validation, subject claim order (`preferred_username`, `email`, `upn`, `sub`, NameIdentifier), case-insensitive username match against configured users, all signing keys tried regardless of `kid`, and identical 235/535 SMTP responses for every case. `SSL_CERT_FILE` can add extra trusted roots for private authorities.
- Native compose supports file attachments through the file picker and multipart/form-data upload matching the browser UI.
- GPUI WASM browser checks: the release WASM module compiled and loaded in Chromium from `/`; `/gpui` is an alias. The host served the page, JS glue (`text/javascript`) and WASM (`application/wasm`) with HTTP 200, and `/api/Version` reported the selected baseline’s `3.21.0.0`. The rendered Fluent canvas fetches same-origin API data and refreshes after local SMTP delivery. The GPUI UI now mirrors the reference settings tabs (General, User Settings, SMTP Server, IMAP Server, POP3 Server, Message Relay, Users, Mailboxes, Desktop) with structured Users/Mailboxes editors, validation, message-relay toggle and User Settings persistence (page size, auto-view, dark mode with Fluent dark appearance) under the reference `smtp4dev-client-settings` localStorage key. The sidebar lists Mailboxes before the Server group, shows per-folder unread counts and bolds folders with unread mail; message detail tabs use the vendored Element Plus icons and include selectable MIME parts with per-part Headers/Source/Encoded Source/preview. Headless Edge tests select multiple files through the browser chooser, cancel a second picker without disturbing the selection, verify exact filename/MIME/bytes against the 3.21.0 multipart contract, save server/User/Users/Mailboxes settings through the UI, load a message detail with HTML/plain-text previews and part source requests, then restart the Rust server and verify SignalR reconnects. Protocol parity covers negotiate, handshake, no-echo keepalive ping, exact delivery event ordering (`serverlogreceived`, `sessionupdated`, `messageschanged`, `sessionschanged`), identical normalized `serverlogreceived` payloads and `messageschanged`; three unit tests cover handshake/error/invocation handling. Broader browser interaction regressions remain open.

- **HTTPS web listener parity - ALL PASS** (`tests/parity/test_https_parity.py`, 12 checks): Kestrel-compatible HTTPS support with PFX/PKCS#12 certificates (path + password), Windows certificate-store references (`Location`, `Store`, `Subject`, `AllowInvalid`), environment-variable configuration (`Kestrel__Certificates__Default__*`, `ServerOptions__Urls`), multi-URL `https://...;http://...` binding, and per-endpoint `Kestrel:Endpoints` certificates with empty `ServerOptions:Urls`. Both binaries serve identical `/api/Version` and index responses over TLS, verified against a generated test CA. PFX/store loading is shared by SMTP/POP3 TLS configuration (`TlsCertificate`, `TlsCertificateStoreThumbprint`), including loading existing .NET `selfsigned-certificate.pfx` files.
- **TLS protocol parity - ALL PASS against upstream 3.21.0** (`tests/parity/test_tls_protocol_parity.py`, 19 checks): generated CA-signed certificate/PFX used via CLI `--tlscertificate`/`--tlscertificatepassword`; SMTP STARTTLS and implicit-TLS handshakes (post-TLS EHLO drops STARTTLS, TLS 1.3, certificate chain verified against the test CA, transcript identical), POP3 STLS and implicit-TLS handshakes (CAPA STLS before/after, certificate verified, transcript identical), and IMAP STARTTLS matching the reference's no-certificate `NO TLS not available: Server has no SSL certificate.` plus stalled-connection behaviour.
- **Protocol failure-path parity — ALL PASS against upstream 3.21.0** (`tests/parity/test_protocol_failures.py`, 70 checks across default / authentication-required / max-message-size scenarios): exact reference responses for SMTP syntax/sequence errors, SIZE parameter handling (advertised but ignored values incl. malformed/zero/negative), BODY/SMTPUTF8/AUTH/unknown parameters, STARTTLS when TLS mode is None (`500 Command unrecognised`), bad-command counter close after 10, DATA size 552 + close; IMAP unauthenticated errors, unknown commands, AUTHENTICATE, SEARCH empty criteria/`BADCHARSET`/`HEADER.FIELDS`, FETCH data items/`BODY[1]`/`RFC822.HEADER` and failure wording, STORE flag responses, QUOTA/ACL commands, 18 APPEND parse-validation/TRYCREATE/literal variants, stalled-connection behaviour after failed/unauthenticated APPEND or STARTTLS, and 31-bad-command close; POP3 pre-auth/argument/unknown-command errors and seeded LIST/UIDL/RETR/TOP/DELE/RSET flow; SMTP AUTH PLAIN/LOGIN/CRAM-MD5/XOAUTH2 failure/cancel flows, IMAP LOGIN failures and POP3 USER/PASS failures under `--authenticationrequired`. Dynamic IMAP command timings, POP3 UUIDs and CRAM-MD5 challenge timestamps are normalized; all other lines compare exactly.
- **TUI mode parity - ALL PASS** (`tests/parity/test_tui_parity.py`): `smtp4dev --tui` now runs a native Windows console TUI with the Terminal.Gui reference layout and features - Messages/Sessions tabs, status bar (F1 Help, F5 Refresh, F9 Settings, F10 Quit + version), live 3-second refresh, message search, message detail tabs (Message/Headers/Parts/Attachments/Raw Source), attachment-save notice, relay Compose dialog, message delete/delete-all confirmations, session errors-only filter/search and protocol log, and the Settings dialog with all ServerOptions/RelayOptions fields, Manage Users and Manage Mailboxes (add/remove with validation). Mouse clicks and keyboard shortcuts are supported. TUI settings persistence writes only `ServerOptions` and `RelayOptions` to `appsettings.json` with .NET-compatible PascalCase names and numeric enum values (`TlsMode`, MailKit `SecureSocketOptions`); the test parses the resulting file and confirms it is semantically identical to the reference's output. TUI config parsing also accepts numeric enum values from files saved by the reference TUI, and `--urls` remains a runtime-only binding like the reference (not written into `ServerOptions.Urls`). A cross-platform `crossterm` console backend provides the same TUI on Linux/macOS release binaries.
- **BasePath / IIS hosting parity - ALL PASS** (`tests/parity/test_basepath_parity.py`, `smtp4dev-gpui-web` unit test): with `--basepath=/smtp4dev` both servers redirect `/` and `/smtp4dev` to `/smtp4dev/`, serve the UI at `/smtp4dev/` and `/smtp4dev/index.html`, expose `/smtp4dev/api/Version` identically, and return 404 outside the virtual directory. The binary honors ANCM `ASPNETCORE_PORT`/`ASPNETCORE_APPL_PATH` and keeps IIS data under `<site>/smtp4dev`; the WASM launcher derives the same API base for `/`, `/index.html`, `/gpui`, `/smtp4dev/`, `/smtp4dev/index.html` and `/smtp4dev/gpui`, and `/favicon.ico` no longer 404s.
- **Release channel parity** (`.github/workflows/ci.yml`, `winget-stable.yml`, `cleanup-releases.yml`, `Dockerfile.*`, `scripts/package-release.ps1`, `scripts/smoke-test-archive.ps1`, `compat/legacy-tool`, `RELEASING.md`): GitHub release assets use the upstream `Rnwood.Smtp4dev-<platform>-<tag>.zip` names and legacy `.cmd`/shell shims; WinGet updates keep identifiers `Rnwood.Smtp4dev` and `Rnwood.Smtp4dev.Desktop`; Docker Hub keeps repository `rnwood/smtp4dev`, architecture tags and moving tags `latest`/`v4`/`v4.0`/`prerelease`; NuGet keeps package ID `Rnwood.Smtp4dev` and tool command `smtp4dev` via a .NET 10 compatibility launcher that runs bundled native Rust binaries; `noruntime` ships an architecture-independent .NET launcher with bundled Windows/Linux/macOS runtimes. The same data directory, EF database schema/migrations and settings files give a seamless 3.x-to-4.x upgrade across channels. Local release validation passed: `win-x64` (44.6 MB), desktop (54.4 MB), `noruntime` (145.1 MB) and NuGet package (144.6 MB, under the NuGet size limit) archives were built from release binaries; the archive smoke test verified `/api/Version`, `/`, the JS/WASM bundles and SMTP-to-API delivery; the installed `.NET` tool (which extracts its payload and supplies `--installpath`) and the `noruntime` `dotnet smtp4dev.dll` launcher both served the API and browser UI. Windows server/desktop archives include legacy shims and `web.config` (IIS `OutOfProcess` hosting with ANCM `ASPNETCORE_PORT`/`ASPNETCORE_APPL_PATH` and sitepath data dir support).

See `tests/parity/README.md` for how to run these parity and upgrade suites.

## Known remaining gaps

This is not yet a byte-for-byte 100% UI parity claim. Main known differences:

- Native HTML preview advanced CSS is functional rather than a full browser engine: multi-stop and radial gradients are approximated by sampled quads (2-stop linear gradients use GPUI's native gradient), transforms support translate/scale (not rotate/skew/perspective), circle/ellipse clipping is approximated with 64-segment paths, polygon clipping is vector-accurate for solid borderless box backgrounds while text/images/bordered child content still use an axis-aligned clip, background tiling is capped at 400 tiles, and CSS filters beyond the reference forced-dark `invert()` are not implemented.
- The native desktop HTML email preview currently uses that custom GPUI canvas renderer. The planned desktop direction is to embed a real browser webview for message HTML (for browser-grade CSS fidelity) while retaining the Fluent-native application shell.
- Preview colour-scheme persistence is stored in `%LOCALAPPDATA%\smtp4dev\desktop-preview-color-scheme` (same value/migration rules as the reference browser `localStorage` key, separate storage backend).
- Uncommon protocol combinations beyond the covered SMTP/IMAP/POP3/TLS/scripting matrices remain to be exhaustively compared.
- The Rust Dioxus frontend and its dependencies/assets have been removed; `/` and `/gpui` now serve the shared GPUI `DesktopApp` compiled to WebAssembly. The Fluent title bar includes the smtp4dev logo without a backing panel. Release bundle loading, same-origin API fetch, automatic refresh, multi-file attachment selection/cancellation/relay against 3.21.0, structured settings saves, User Settings persistence/dark mode, folder unread counts, message detail/part rendering, server-log and SignalR parity, and browser reconnect after server restart have regression coverage. Broader browser interaction regressions remain open. Server-host dependencies remain native-target-only.

## Contributing

We welcome contributions! Before submitting a pull request, please:

1. Read our [Contributing Guide](CONTRIBUTING.md)
2. Sign the [Contributor License Agreement](CLA.md)

## License

This Rust port follows the upstream smtp4dev license (BSD 3-Clause). See [LICENSE.md](LICENSE.md).

[![FOSSA Status](https://app.fossa.com/api/projects/git%2Bgithub.com%2Fsmtp4dev%2Fsmtp4dev.svg?type=large)](https://app.fossa.com/projects/git%2Bgithub.com%2Fsmtp4dev%2Fsmtp4dev?ref=badge_large)
