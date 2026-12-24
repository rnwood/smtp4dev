# Configuration

smtp4dev can be configured with `appsettings.json`, environment variables and command-line options. This page covers where configuration lives and how it is loaded. Use the [Configuration Reference](Configuration-Reference.md) for every setting, default value and CLI flag, and the focused pages below for larger topics.

## In the User Interface

Many settings can be edited in the web UI (**Settings** icon, top right). Saved changes are written to the user settings file (`<dataDir>/appsettings.json`). Settings supplied by command line, environment variables or containers are locked in the UI.

## Configuration Files

The default settings file is `<installlocation>/appsettings.json`. It is overwritten when you update smtp4dev; put customizations in a user settings file under the data directory instead:

- Windows: `%APPDATA%\smtp4dev`
- Linux/macOS: `$XDG_CONFIG_HOME/smtp4dev` (default `~/.config/smtp4dev`)
- Overridden by `--baseappdatapath=<path>`
- IIS in-process hosting: `<contentRoot>/smtp4dev` unless `--baseappdatapath` is set

Use `--nousersettings` to skip the user settings file. Configuration precedence, from lowest to highest: default `appsettings.json`, user `appsettings.json`, environment variables, command-line options. Configuration reloads live for many settings; `Urls`, `BasePath`, POP3 listener/TLS changes and enabling a previously disabled IMAP/POP3 listener require a restart. See [Locked settings and reload behaviour](Configuration-Reference.md#locked-settings-and-reload-behaviour).

## Environment Variables

Override settings using `__` as the section/property separator, for example `ServerOptions__HostName` or `RelayOptions__SmtpServer`. Arrays use indexed keys such as `ServerOptions__Users__0__Username`, `ServerOptions__Users__0__Password` and `ServerOptions__Users__0__DefaultMailbox`, or `RelayOptions__AutomaticEmails__0=archive@example.test`.

## Command Line Options

Run `smtp4dev --help` for the built-in help. See the [Configuration Reference](Configuration-Reference.md#server-options) for every option, its settings mapping and defaults.

## Mailbox Configuration

Route incoming mail into named virtual mailboxes using recipient, header, source and authenticated-user filters. See [Mailbox Configuration](Mailbox-Configuration.md).

## Deliver to Stdout Feature

Write raw captured messages to stdout for CI and automated tests, with optional automatic exit after a fixed count. See [Deliver to Stdout](Deliver-To-Stdout.md).

## OAuth2/XOAUTH2 Authentication

Validate OAuth2 bearer tokens for SMTP XOAUTH2 authentication against an OpenID Connect identity provider. See [OAuth2/XOAUTH2 Authentication](OAuth2-XOAUTH2.md).

## Spam Scoring (Rspamd WebAssembly)

smtp4dev scores received and imported messages locally with Rspamd compiled to WebAssembly and hosted in-process with Wasmtime. No external Rspamd or SpamAssassin service is required. Scoring is controlled by `SpamScoringEnabled` (default `true`) and uses the bundled `rspamd-wasi/` runtime folder next to the executable; set `SMTP4DEV_RSPAMD_WASI_DIR` to point at a different runtime location. Use `SpamScoringConfigPath` to override the bundled Rspamd configuration with a custom config file or directory of `local.d`/`override.d` overrides (requires restart). See [Spam Scoring (Rspamd WebAssembly)](Spam-Scoring.md) for details, configuration examples, platform notes and screenshots.

## Related configuration guides

- [Configuration Reference](Configuration-Reference.md) - complete option and CLI reference
- [Spam Scoring (Rspamd WebAssembly)](Spam-Scoring.md) - bundled Rspamd scoring, runtime assets and results
- [Configuring Clients](Configuring-Clients.md) - SMTP, IMAP and POP3 client setup
- [SMTP TLS/SSL](TLS-SSL-for-SMTP.md) and [HTTPS for Web Interface](HTTPS-TLS-SSL-for-the-web-interface.md)
- [Relay and Scripting](Relay-and-Scripting.md) — outbound relay and validation expressions
- [Security and Authentication](Security-and-Authentication.md)
- [IMAP and POP3](IMAP-and-POP3.md)
