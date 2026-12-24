# Terminal User Interface (TUI)

smtp4dev includes a terminal interface built with **Terminal.Gui 1.19.0**. It is intended for servers, SSH sessions and terminals where a graphical browser is inconvenient. The TUI runs on top of the same smtp4dev host, database, SMTP/IMAP/POP3 services and configuration as the web interface.

## Starting the TUI

```bash
smtp4dev --tui --smtpport=2525 --imapport=1143
```

Use an interactive terminal (not piped/redirected). The status bar and layout work best at 100x30 or larger; 80x24 is the practical minimum. The configured web listener still starts unless you change/disable its URL; the TUI is simply the foreground interface for the running host.

## Keyboard shortcuts

| Key | Action |
|---|---|
| `F1` | Show help |
| `F5` | Refresh current tab |
| `F9` | Open settings dialog |
| `F10` | Quit application |
| `Tab` / `Shift+Tab` | Move focus between controls |
| `Up` / `Down` | Navigate lists |
| `Enter` | Open/select item or activate control |
| `Esc` | Close dialog |
| `Delete` / `Backspace` | Delete selected item in messages/sessions lists |

Mouse clicking and scrolling work in supported terminals; split-pane resizing depends on the terminal emulator.

## Messages tab

- Shows the latest **100 messages** across all mailboxes (there is no mailbox/folder selector in the TUI). Columns include From, To, Subject and received time.
- **Search** filters in real time on From, To or Subject (it does not search message bodies).
- **Refresh (F5)** reloads the list.
- **Message detail tabs** for the selected message:
  - **Message** — combined overview and decoded body text;
  - **Headers** — message headers;
  - **Parts** — flat list of MIME `Content-Type` / `Content-Transfer-Encoding` lines found in the raw source (not a hierarchical tree and no attachment sizes);
  - **Attachments** — attachment list, with a reminder to use the web interface to save attachments;
  - **Raw Source** — full raw message source.
- Body text is displayed as plain text; the TUI does not render HTML or show HTML validation/compatibility reports.
- **Compose** sends a message through the configured **relay SMTP server** via `ISmtp4devServer.Send`. It requires `RelayOptions:SmtpServer` to be configured and does **not** add the sent message to smtp4dev's message list or trigger a message notification. With no relay configured, Compose fails.
- **Delete** removes the selected message. **Delete all messages** deletes messages in the first mailbox returned by the internal query only — use the web UI/API if you need to clear a specific mailbox or all mailboxes.
- The TUI does not provide Reply, Relay, EML Import, attachment saving or HTML preview. Use the web interface for those features.

## Sessions tab

- Lists completed SMTP sessions (latest **100**, sessions with an end date), with client address, message count, timestamps and error/warning indicators.
- **Search** filters by client address/name; the **Errors Only** option shows failed sessions.
- Selecting a session shows client/start/end/duration details, errors/warnings and the full SMTP protocol log.
- Delete selected or delete all sessions from the list; refresh with F5.

## Settings dialog (F9)

The dialog provides an editable subset of `ServerOptions` and `RelayOptions`:

- Hostname, allow remote connections, bind address, disable IPv6;
- SMTP port, TLS mode/certificate/password, require secure connection, authentication required, messages/sessions to keep, HTML sanitisation/validation toggles;
- IMAP port and POP3 port (POP3 TLS mode and `Pop3SecureConnectionRequired` are not exposed in this dialog);
- Relay SMTP server, port, TLS mode, login/password and sender address (no automatic-relay list/expression fields);
- User management: add/remove usernames and passwords (the `DefaultMailbox` field is not exposed; added users default to `Default`);
- Mailbox management: add/remove mailbox names and recipient patterns (header/source/authenticated-user filters and mailbox ordering are not exposed).

**Important persistence limitations:**

- Saving writes **only** `ServerOptions` and `RelayOptions` to `<dataDir>/appsettings.json` using default serialization. Other sections/comments in the file (for example `DesktopOptions`, `ClientOptions`, `Serilog`) are discarded/replaced. Back up the file or use the web UI/API for complex configurations.
- The dialog ignores `--nousersettings` and `LockSettings`; do not use it when settings are locked or user settings are disabled.
- Restart smtp4dev after saving changes to ensure all options (especially POP3 listener/TLS, URLs and validation expressions) take effect. Some SMTP/IMAP settings hot-reload, but restart is the safe default.
- Clearing an IMAP/POP3 port text field does not disable that listener; it leaves the existing value unchanged. Edit `appsettings.json` and set the port to `null` (or start with `--imapport= --pop3port=`) to disable it.

## Real-time behaviour

- Lists refresh on a timer (about every 3 seconds) and after manual refresh.
- Message/session deletes performed through the shared repository can trigger SignalR notifications for connected web clients.
- Compose/relay and settings edits are not emitted as message/settings notifications, so the web UI does not treat them as new captured mail.

## Troubleshooting

- **TUI does not start or looks corrupted:** ensure you are in an interactive terminal with Unicode support, at least 80x24 (prefer 100x30+), and not redirecting stdout to a file/pipe.
- **Compose fails:** configure a relay SMTP server in `appsettings.json`/the web settings dialog; Compose is not a loopback capture.
- **Settings did not persist:** the dialog overwrites other `appsettings.json` sections; restore your file from backup and configure via JSON or the web UI instead.
- **Missing HTML/attachments/import/reply features:** use the web interface ([Web Interface](Web-Interface.md)); the TUI is intentionally limited to the features listed above.
