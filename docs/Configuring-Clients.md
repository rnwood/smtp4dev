# Configuring Clients

Configure your application or email client to send mail through smtp4dev, or to read captured mail over IMAP/POP3.

## SMTP

| Option | Value |
|---|---|
| SMTP hostname | `localhost` when the client runs on the same machine as smtp4dev, otherwise the hostname or IP address of the machine running smtp4dev (for Docker, see [Docker networking](#docker-networking)). |
| SMTP port | Default `25`, or the port configured with `--smtpport` / `Port`. Docker examples often publish `2525:25`, in which case use `2525`. |
| SSL/TLS / encryption | `None`/`Off` by default. Set `TlsMode` to `StartTls` for STARTTLS or `ImplicitTls` for SMTPS. The client setting must match. See [SMTP TLS/SSL](TLS-SSL-for-SMTP.md). |
| Authentication | Not required by default. When `AuthenticationRequired=true`, configure `Users` and use a matching username/password. `SmtpAllowAnyCredentials=true` (default) accepts any credentials while authentication is required; set it to `false` to validate against `Users`. |
| Username/password | Empty by default. When authentication is required, use a user from `Users` unless `SmtpAllowAnyCredentials` is enabled. |

## IMAP

| Option | Value |
|---|---|
| IMAP hostname | `localhost` or the smtp4dev machine's hostname/IP. |
| IMAP port | Default `143`, or `ImapPort`. Use an empty value (`--imapport=""`) to disable IMAP. |
| Encryption | IMAP is currently plain TCP on port 143; there is no IMAP STARTTLS/implicit TLS listener. Use a trusted network, SSH tunnel or reverse proxy for remote access. |
| Authentication | Login with a username and password from `Users`. When `AuthenticationRequired=false`, any login is accepted; when `true`, a configured username/password is required and the user's `DefaultMailbox` selects which mailbox is shown. See [IMAP and POP3](IMAP-and-POP3.md). |

> **Note:** smtp4dev's web endpoint is HTTP by default. Do not expose unencrypted IMAP or HTTP to untrusted networks.

## POP3

| Option | Value |
|---|---|
| POP3 hostname | `localhost` or the smtp4dev machine's hostname/IP. |
| POP3 port | Default `110`, or `Pop3Port`. Use an empty value (`--pop3port=""`) to disable POP3. |
| Encryption | Set `Pop3TlsMode` to `StartTls` (STLS on port 110) or `ImplicitTls` (typically port 995). `None` disables TLS. `Pop3SecureConnectionRequired` is exposed but currently not enforced by the server; use `ImplicitTls` or network controls if encryption is required. |
| Authentication | Send any non-empty username/password. When `AuthenticationRequired=true`, the username selects a configured user's `DefaultMailbox`; the POP3 implementation currently does not verify the password. Restrict network access accordingly. |

## Docker networking

- **App or client on the same host:** publish `-p 127.0.0.1:2525:25` and connect to `localhost:2525`.
- **App in another container on the same Docker network:** connect to the smtp4dev service name, e.g. `smtp4dev:25`.
- **App or client on another machine:** bind to a non-loopback interface and only allow access from trusted networks. See [Docker Security](Docker-Security.md).

## Client guides

Step-by-step setup and integration examples for popular frameworks, languages, CMSs and tools are available on the website:

- [Email testing guides](https://smtp4dev.github.io/guides/)
- [Tested integration-testing guides](https://smtp4dev.github.io/guides/integration-testing/)

For all server options, see the [Configuration Reference](Configuration-Reference.md).
