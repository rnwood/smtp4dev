# <img src='assets/logo.png' alt='logo'/>
**smtp4dev - the fake SMTP email server for development and testing.**

[Website](https://smtp4dev.github.io/) · [Documentation](https://smtp4dev.github.io/docs/) · [Email testing guides](https://smtp4dev.github.io/guides/)

A dummy SMTP server for Windows, Linux, macOS, Docker and any platform where .NET 10 is available. Lets you test your application without spamming your real customers.

## v4: Rust rewrite

smtp4dev v4 is a feature-matched, drop-in Rust rewrite of the original .NET implementation. It keeps the same APIs, CLI options, environment variables, `appsettings.json` settings, SQLite database schema/migrations and SMTP/IMAP/POP3 behaviour, so existing v3 installations can upgrade without changing their data or configuration. The original .NET implementation is preserved on the [`V3` branch](https://github.com/smtp4dev/smtp4dev/tree/V3).

Why the move to Rust:
- **Fast and lightweight:** native binaries start quickly and use less memory, with no .NET runtime needed for standalone downloads.
- **One UI for desktop and browser:** the shared Fluent 2 interface is written once in Rust and runs both as a native Windows desktop app and in the browser via WebAssembly.
- **Same behaviour, fewer moving parts:** SMTP, IMAP, POP3, TLS, scripting, spam/grammar/HTML analysis and the REST/SignalR APIs live in one self-contained Rust workspace, released through the same WinGet, Docker Hub, GitHub Releases and NuGet channels.

See [RELEASING.md](RELEASING.md) for release channels and upgrade details, and [tests/parity/README.md](tests/parity/README.md) for parity coverage and known limitations.

smtp4dev support many advanced features:
- OpenAPI/Swagger API
- IMAP and POP3 access to retrieve and delete messages
- SMTP session logging
- Terminal User Interface (TUI) mode for terminal and SSH environments
- UTF8 support
- Viewport size switcher to simulate mobile etc
- Multipart MIME inspector
- HTML compatibility report and HTML validation
- TLS/SSL with implicit and STARTTLS modes and auto self-signed cert generation
- Authentication
- Multiple mailboxes along with rules to control what message goes where
- Reply, compose and relay messages (requires a configured relay SMTP server), including automatic-relay rules
- Scripting expressions including error simulation
- Background message analysis (spam, grammar, HTML compatibility and HTML validation) with rolled-up warnings in the message list and Analysis tab, exposed through the REST API

*If you're looking for the older v2 Windows only GUI version. [Grab it here](https://github.com/smtp4dev/smtp4dev/releases/tag/v2.0.10).*

## How smtp4dev Compares

There are several fake SMTP servers available for development and testing. Here's how smtp4dev stacks up against other popular options:

| Feature | smtp4dev | MailHog¹ | MailCatcher² | MailDev³ | FakeSMTP⁴ |
|---------|----------|----------|-------------|---------|-----------|
| **Web Interface** | ✅ Advanced | ✅ Basic | ✅ Basic | ✅ Basic | ❌ Desktop GUI |
| **Terminal UI (TUI)** | ✅ Messages and sessions | ❌ | ❌ | ❌ | ❌ |
| **SMTP Server** | ✅ | ✅ | ✅ | ✅ | ✅ |
| **IMAP Server** | ✅ | ❌ | ❌ | ❌ | ❌ |
| **API (REST/OpenAPI)** | ✅ Swagger docs | ✅ Basic⁵ | ✅ RESTful⁶ | ✅ Basic⁷ | ❌ |
| **HTML Email Rendering** | ✅ Advanced | ✅ Basic | ✅ Basic | ✅ Basic | ❌ |
| **HTML Compatibility Reports** | ✅ | ❌ | ❌ | ❌ | ❌ |
| **Responsive Email Testing** | ✅ Viewport switcher | ❌ | ❌ | ✅ Resizable⁸ | ❌ |
| **MIME Parts Inspector** | ✅ | ❌ | ❌ | ❌ | ❌ |
| **SMTP Session Logging** | ✅ Detailed | ❌ | ❌ | ❌ | ❌ |
| **TLS/SSL Support** | ✅ Auto-cert generation | ❌ | ❌ | ✅ Basic⁹ | ❌ |
| **Authentication** | ✅ | ✅ Basic¹⁰ | ❌ | ✅ Basic¹¹ | ❌ |
| **Multiple Mailboxes** | ✅ With rules | ❌ | ❌ | ❌ | ❌ |
| **Message Relay** | ✅ With rules | ✅ Basic¹² | ❌ | ✅ Basic¹³ | ❌ |
| **Message Composition** | ✅ | ❌ | ❌ | ❌ | ❌ |
| **Scripting & Error Simulation** | ✅ | ✅ Limited¹⁴ | ❌ | ❌ | ❌ |
| **Dark Mode** | ✅ | ❌ | ❌ | ❌ | ❌ |
| **Cross-Platform** | ✅ Rust native / .NET 10 | ✅ Go | ✅ Ruby | ✅ Node.js | ✅ Java |
| **Docker Support** | ✅ | ✅ | ✅ | ✅ | ❌ |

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

> <a style="float: right" href="https://www.patreon.com/bePatron?u=38204828" data-patreon-widget-type="become-patron-button"><img alt='Become a Patron' src='https://c5.patreon.com/external/logo/become_a_patron_button.png' height="30px"></a> <a  style="float: right" href='https://www.paypal.me/rnwood'><img alt='Donate' src='https://www.paypalobjects.com/webstatic/en_US/btn/btn_donate_pp_142x27.png'/></a> *If you find smtp4dev useful, please consider supporting further development by making a donation*
> .


## Getting Started
[Installation Instructions](https://smtp4dev.github.io/docs/installation/)

[Configuration](https://smtp4dev.github.io/docs/configuration/)

[Configuring your programs to send mails to smtp4dev](https://smtp4dev.github.io/docs/configuring-clients/)

[API](https://smtp4dev.github.io/docs/api/)

[📚 **View Full Documentation**](https://smtp4dev.github.io/docs/)

[🧭 **Email Testing Guides** — step-by-step setup for popular frameworks, apps and tools](https://smtp4dev.github.io/guides/)

## Security
**⚠️ Docker Users**: Please read [Docker Security Guidelines](https://smtp4dev.github.io/docs/docker-security/) to prevent accidental public exposure of your smtp4dev instance to the world!


## Screenshots

### Main Message Interface
The main interface showing received emails with sender, recipient, subject, and timestamps.
![Message List Interface](screenshots/fluent-messages.png)

### HTML Email Rendering & Viewport Simulation
View HTML emails with rich formatting, including viewport size simulation for testing responsive email designs.
![Message Detail View](screenshots/fluent-message-view.png)

### HTML Compatibility Analysis
Comprehensive email client compatibility reports showing which HTML/CSS features are supported across different email clients.
![HTML Analysis View](screenshots/fluent-analysis-compatibility.png)

### Message Source
Inspect the decoded HTML or plain-text message body with syntax highlighting and line numbers for debugging.
![Message Source View](screenshots/fluent-message-source.png)

### SMTP Session Logging
View detailed SMTP session logs to debug email delivery issues and protocol interactions.
![SMTP Sessions View](screenshots/fluent-sessions.png)

### MIME Parts Inspector
Analyze multipart emails with attachments using the built-in MIME inspector.
![MIME Parts Inspector](screenshots/fluent-mime-parts.png)

### Dark Mode Support
Full dark mode support for comfortable viewing in low-light environments.
![Dark Mode Interface](screenshots/fluent-preview-dark-force.png)

### Background Message Analysis
Messages appear in the list immediately and are analysed in the background with bundled Rspamd and Harper WebAssembly runtimes plus server-side HTML checks. The unified **Warnings** column shows the rolled-up warning count with details on hover and updates live when analysis completes. The **Analysis** tab contains Spam, Grammar, HTML Compatibility and HTML Validation results; clicking a grammar issue highlights it in the message preview. No message content leaves the machine, and all results are available through `GET /api/Messages/{id}/analysis`. See the Analysis settings for spam scoring and grammar configuration.
![Message List with Warnings](screenshots/fluent-messages.png)
![Analysis Tab](screenshots/fluent-analysis.png)
![Grammar Analysis](screenshots/fluent-analysis-grammar.png)
![Rspamd WebAssembly Setting](screenshots/fluent-settings-analysis.png)
[![FOSSA Status](https://app.fossa.com/api/projects/git%2Bgithub.com%2Fsmtp4dev%2Fsmtp4dev.svg?type=shield)](https://app.fossa.com/projects/git%2Bgithub.com%2Fsmtp4dev%2Fsmtp4dev?ref=badge_shield)

## Contributing

We welcome contributions! Before submitting a pull request, please:

1. Read our [Contributing Guide](CONTRIBUTING.md)
2. Sign the [Contributor License Agreement](CLA.md)

## License
[![FOSSA Status](https://app.fossa.com/api/projects/git%2Bgithub.com%2Fsmtp4dev%2Fsmtp4dev.svg?type=large)](https://app.fossa.com/projects/git%2Bgithub.com%2Fsmtp4dev%2Fsmtp4dev?ref=badge_large)
