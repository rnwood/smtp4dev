# smtp4dev Documentation

smtp4dev is a fake SMTP server for development and testing. It captures email instead of delivering it to real recipients and gives you a web interface, a REST API, IMAP/POP3 access, a terminal UI and a desktop app to inspect and test that mail.

## Getting started

- [Getting Started](Getting-Started.md) - run smtp4dev and send your first email
- [Installation](Installation.md) - Windows, macOS, Linux, Docker, Windows service and IIS
- [Web Interface](Web-Interface.md) - messages, sessions, server log, settings, compose/reply/relay, HTML preview and MIME inspection
- [Grammar Check](Grammar-Check.md) - server-side Harper WebAssembly grammar checking and HTML analysis APIs
- [Desktop App](Desktop-App.md) - Windows tray application
- [TUI Mode](TUI-Terminal.Gui.md) - terminal interface for server and SSH environments

## Configuration

- [Configuration](Configuration.md) - configuration overview: files, environment variables and precedence
- [Configuration Reference](Configuration-Reference.md) - every setting, command-line option and environment variable
- [Spam Scoring (Rspamd WebAssembly)](Spam-Scoring.md) - bundled in-process Rspamd scoring, runtime location and results
- [Mailbox Configuration](Mailbox-Configuration.md) - recipient, header, source and authenticated-user mailbox routing
- [Deliver to Stdout](Deliver-To-Stdout.md) - stdout capture for CI and automated tests
- [OAuth2/XOAUTH2](OAuth2-XOAUTH2.md) - OAuth2 token validation for SMTP authentication
- [Configuring Clients](Configuring-Clients.md) - connect SMTP, IMAP and POP3 clients
- [SMTP TLS/SSL](TLS-SSL-for-SMTP.md) - STARTTLS/implicit TLS and certificate options
- [HTTPS for Web Interface](HTTPS-TLS-SSL-for-the-web-interface.md) - Kestrel HTTPS and reverse-proxy deployments
- [Relay and Scripting](Relay-and-Scripting.md) - outbound relay, auto-relay and JavaScript validation expressions
- [IMAP and POP3](IMAP-and-POP3.md) - mailbox access, folders, clients and limitations
- [Security and Authentication](Security-and-Authentication.md) - SMTP/IMAP/POP3/web authentication, TLS and safe deployment
- [Docker Security](Docker-Security.md) - prevent accidental public exposure of a development mail server

## Integration and testing

- [REST API](API.md) - endpoints, response shapes, SignalR and authentication
- [Testing Guide](Testing.md) - programmatic startup, API response shape and SignalR examples
- [Testcontainers Examples](Testcontainers.md) - .NET, Java, Python and Go container setups
- [Direct SMTP Server Component](Direct-SMTP-Server.md) - embed Rnwood.SmtpServer in .NET tests
- [Email testing guides](https://smtp4dev.github.io/guides/) - framework-, language- and tool-specific setup guides
- [Tested integration-testing articles](https://smtp4dev.github.io/guides/integration-testing/) - executed CLI and REST API integration tests for common frameworks

## Contributing, developing and maintaining

- [Developer Documentation](dev/README.md) - contributor, developer and maintainer documentation index
- [Development Guide](dev/development-guide.md) - architecture, build, run and test workflow
- [Maintainer and Release Guide](dev/release-guide.md) - releases, packages, GitHub Pages and repository operations
- [PR Failure Notifications](dev/pr-failure-notifications.md) - automated build-failure comments for @copilot PRs
- [PR Title Validation](dev/pr-title-validation.md) - Conventional Commits enforcement
- [CLA Management](dev/CLA_MANAGEMENT.md) - Contributor License Agreement automation
- [Memory Leak Stress Test](dev/stress-test-memory-leak.md) - internal stress-test notes

## Additional resources

- [Website](https://smtp4dev.github.io/)
- [GitHub Repository](https://github.com/smtp4dev/smtp4dev)
- [Release Downloads](https://github.com/smtp4dev/smtp4dev/releases)
- [Website Source Repository](https://github.com/smtp4dev/smtp4dev.github.io)
- [Docker Hub](https://hub.docker.com/r/rnwood/smtp4dev)
