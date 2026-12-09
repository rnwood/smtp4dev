# <img src='Rnwood.Smtp4dev/ClientApp/public/logo.png' alt='logo'/>
**smtp4dev is the local mail server that behaves like a real one.**

Catch test email on Windows, Linux, macOS, or Docker. The Docker image needs no local .NET installation, and smtp4dev is licensed under BSD-3-Clause.

Unlike a mail catcher that only shows messages in a web page, smtp4dev also lets your tests and real mail clients retrieve them over IMAP. Use it with any application stack.

```sh
docker run --rm -p 127.0.0.1:8025:80 -p 127.0.0.1:1025:25 rnwood/smtp4dev:v3
```

Open [http://localhost:8025](http://localhost:8025). Send test mail to `localhost:1025`. For a MailHog/Mailpit Compose setup that preserves their container ports, use the [`mailhog` image tag](docs/MailHog-to-smtp4dev.md).

## Why choose smtp4dev?

**Test mail over IMAP.** Connect Thunderbird or another real mail client, and exercise the same retrieval protocol your application uses. Mailboxes can be routed with rules, so tests can validate different recipients and flows independently.

smtp4dev also includes detailed SMTP session logs, an OpenAPI-documented REST API, HTML compatibility reports and validation, MIME inspection, TLS, message relay, and configurable error simulation.

### How smtp4dev compares

| Capability | smtp4dev | MailHog | Mailpit |
|---|---|---|---|
| SMTP capture and web inbox | Yes | Yes | Yes |
| MailHog-style Docker ports (SMTP 1025, UI 8025) | `:mailhog` image | Default | Default |
| IMAP server for real mail clients | Yes | No | No |
| Multiple mailboxes with routing rules | Yes | No | No |
| SMTP session logs | Detailed | No | No |
| HTML compatibility | Detailed reports | Basic rendering | HTML/CSS compatibility check |
| SMTP error simulation | Scripting | JIM chaos testing | Chaos testing |
| API | REST/OpenAPI; `:mailhog` image supports MailHog inbox APIs | MailHog API | Mailpit REST API |
| Docker image | Yes | Yes | Yes |

See the official [MailHog project](https://github.com/mailhog/MailHog) and [Mailpit project](https://github.com/axllent/mailpit) documentation for their current features and APIs. The `:mailhog` image supports MailHog's common inbox API routes; other MailHog endpoints and Mailpit's API are not drop-in compatible. The [migration guide](docs/MailHog-to-smtp4dev.md) documents the supported MailHog inbox endpoints and limitations.

### Other features

- **Terminal UI** with full server functionality
- HTML rendering, compatibility checks, and responsive viewport preview
- Multipart MIME inspector and UTF-8 support
- TLS/SSL with implicit and STARTTLS modes
- Authentication, reply/compose/relay, and scripting
- Docker images for Linux and Windows

*The server is built with .NET 10. You do not need to install .NET to use the Docker image; other installation options are in the [installation guide](docs/Installation.md).*

*If you're looking for the older v2 Windows-only GUI version, [download it here](https://github.com/rnwood/smtp4dev/releases/tag/v2.0.10).*

> <a style="float: right" href="https://www.patreon.com/bePatron?u=38204828" data-patreon-widget-type="become-patron-button"><img alt='Become a Patreon' src='https://c5.patreon.com/external/logo/become_a_patron_button.png' height="30px"></a> <a  style="float: right" href='https://www.paypal.me/rnwood'><img alt='Donate' src='https://www.paypalobjects.com/webstatic/en_US/btn/btn_donate_pp_142x27.png'/></a> *If you find smtp4dev useful, please consider supporting further development by making a donation*
> .


## Getting Started
[Installation Instructions](docs/Installation.md)

[MailHog to smtp4dev in 5 minutes](docs/MailHog-to-smtp4dev.md)

[Configuration](docs/Configuration.md)

[Configuring your programs to send mails to smtp4dev](docs/Configuring-Clients.md)

[API](docs/API.md)

[MCP server for AI coding agents](docs/MCP.md)

[📚 **View Full Documentation**](docs/README.md)

## Security
**⚠️ Docker Users**: Please read [Docker Security Guidelines](docs/Docker-Security.md) to prevent accidental public exposure of your smtp4dev instance to the world!


## Screenshots

### Main Message Interface
The main interface showing received emails with sender, recipient, subject, and timestamps.
![Message List Interface](docs/message-list-interface.png)

### HTML Email Rendering & Viewport Simulation
View HTML emails with rich formatting, including viewport size simulation for testing responsive email designs.
![Message Detail View](docs/message-detail-view.png)

### HTML Compatibility Analysis
Comprehensive email client compatibility reports showing which HTML/CSS features are supported across different email clients.
![HTML Analysis View](docs/html-analysis-view.png)

### Message Source & Raw Content
Inspect the raw message source with syntax highlighting and line numbers for debugging.
![Message Source View](docs/message-source-view.png)

### SMTP Session Logging
View detailed SMTP session logs to debug email delivery issues and protocol interactions.
![SMTP Sessions View](docs/smtp-sessions-view.png)

### MIME Parts Inspector
Analyze multipart emails with attachments using the built-in MIME inspector.
![MIME Parts Inspector](docs/mime-parts-inspector.png)

### Dark Mode Support
Full dark mode support for comfortable viewing in low-light environments.
![Dark Mode Interface](docs/dark-mode-interface.png)
[![FOSSA Status](https://app.fossa.com/api/projects/git%2Bgithub.com%2Frnwood%2Fsmtp4dev.svg?type=shield)](https://app.fossa.com/projects/git%2Bgithub.com%2Frnwood%2Fsmtp4dev?ref=badge_shield)

## Contributing

We welcome contributions! Before submitting a pull request, please:

1. Read our [Contributing Guide](CONTRIBUTING.md)
2. Sign the [Contributor License Agreement](CLA.md)

## License
[![FOSSA Status](https://app.fossa.com/api/projects/git%2Bgithub.com%2Frnwood%2Fsmtp4dev.svg?type=large)](https://app.fossa.com/projects/git%2Bgithub.com%2Frnwood%2Fsmtp4dev?ref=badge_large)
