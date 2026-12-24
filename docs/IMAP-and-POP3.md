# IMAP and POP3

smtp4dev includes IMAP and POP3 servers so normal email clients can retrieve and delete captured mail. Both are enabled by default on ports **143** (IMAP) and **110** (POP3).

> **Security:** IMAP and POP3 are plain TCP by default and are intended for local development networks. See [Security and Authentication](Security-and-Authentication.md) and [Docker Security](Docker-Security.md) before exposing these ports.

## Shared server settings

- **Listen address**: `AllowRemoteConnections` (default `true`), `BindAddress` and `DisableIPv6` apply to SMTP, IMAP and POP3. When `AllowRemoteConnections=false`, listeners bind to loopback only.
- **Users**: `ServerOptions:Users` supplies usernames, passwords and default mailboxes shared with SMTP/web authentication.
- **Authentication**: `AuthenticationRequired` (default `false`) controls whether SMTP, IMAP and POP3 require authentication. See the authentication details for each protocol below.
- **Retention**: `NumberOfMessagesToKeep` (default `100` per mailbox) and `NumberOfSessionsToKeep` (default `100`) limit stored data.

## IMAP

### Configuration

```json
{
  "ServerOptions": {
    "ImapPort": 143,
    "HostName": "localhost",
    "AuthenticationRequired": true,
    "Users": [
      { "Username": "dev", "Password": "secret", "DefaultMailbox": "Default" }
    ]
  }
}
```

- `ImapPort` defaults to `143`. Set it to `null`/empty (`--imapport=""`) to disable IMAP. A value of `0` requests an OS-assigned ephemeral port; it does not disable the server.
- Use `--imapport=1143` for a non-privileged alternative port. IMAP TLS is not currently implemented by smtp4dev's built-in listener; connect with plain TCP on a trusted network or put a TLS tunnel/proxy in front of it.

### Authentication and mailboxes

- When `AuthenticationRequired=false`, the server accepts any login and uses the default mailbox (`Default`); clients still need to issue an IMAP `LOGIN` command.
- When `AuthenticationRequired=true`, the username/password must match an entry in `Users` (username comparison is case-insensitive; password comparison is exact). After login, the user's `DefaultMailbox` is selected; if it is not set, `Default` is used.
- Each mailbox has an `INBOX` folder and a `Sent` folder. Additional folders are stored per mailbox and addressed using `/` as the hierarchy delimiter.
- `INBOX` and `Sent` are default folders and cannot be deleted or renamed. Other folders can be created, renamed and deleted through IMAP.
- Messages received over SMTP or imported via the API are stored in `INBOX` and are unread until marked `\Seen` (opening a message in the web UI or using IMAP `STORE`).

### Supported IMAP operations

- Mailbox commands: `LIST`/`LSUB` (folders), `SELECT`/`EXAMINE`, `CREATE`, `DELETE`, `RENAME`, `SUBSCRIBE`/`UNSUBSCRIBE`, `STATUS`.
- Message retrieval: `FETCH` returns the full raw message and flags. `UID FETCH`, `UID SEARCH`, `SEARCH` and `COPY`/`UID COPY` are supported.
- Append/move/delete: `APPEND` stores a message in a folder (unread unless the `\Seen` flag is supplied); `STORE` can change flags (including `\Seen` to mark read/unread and `\Deleted`) and `EXPUNGE` removes deleted messages.
- Search criteria include `ALL`, `FROM`, `TO`, `SUBJECT`, `HEADER`, `SINCE`, `BEFORE`, `YOUNGER`, `OLDER`, `UID`, `SEEN`, `UNSEEN`, `NOT`, `OR` and parenthesized groups. Unsupported criteria return `NO`.
- `NOOP`, `CHECK`, `CLOSE`, `LOGOUT`, `CAPABILITY` and `ID` are handled as expected by common clients.

### Client setup

| Setting | Value |
|---|---|
| Server/host | `localhost` or smtp4dev machine hostname/IP |
| Port | `143` (or your `ImapPort`) |
| Encryption | `None`/plain TCP (unless using an external TLS tunnel/proxy) |
| Username/password | A configured user's credentials when authentication is required; otherwise any login |

On first connect, most clients list `INBOX`/`Sent` and any custom folders. Use the client's refresh action after sending new test mail.

## POP3

### Configuration

```json
{
  "ServerOptions": {
    "Pop3Port": 110,
    "Pop3TlsMode": "None",
    "Pop3SecureConnectionRequired": false
  }
}
```

- `Pop3Port` defaults to `110`; null/empty disables POP3, and `0` assigns an ephemeral port.
- `Pop3TlsMode` is independent of SMTP's `TlsMode`:
  - `None` (default): plain POP3.
  - `StartTls`: clients can issue `STLS` to upgrade the connection; `STLS` is advertised in `CAPA`.
  - `ImplicitTls`: TLS is negotiated immediately on connect (typically published/configured as port 995).
- Certificate settings are shared with SMTP; see [SMTP TLS/SSL](TLS-SSL-for-SMTP.md#certificate-configuration).
- **`Pop3SecureConnectionRequired` / `--pop3secureconnectionrequired` is exposed in configuration, CLI and the settings UI but is not enforced by the current POP3 server.** To require encryption, set `Pop3TlsMode` to `ImplicitTls` and control access to the port; for STARTTLS-only requirements use network controls until enforcement is available.

Use `--pop3tlsmode=ImplicitTls` (or configuration) for implicit TLS. Example client settings:

| Setting | Value |
|---|---|
| Server/host | `localhost` or smtp4dev machine hostname/IP |
| Port | `110` plain/STARTTLS, or implicit TLS port (commonly `995`) |
| Encryption | `None`, `STARTTLS`/`STLS` when `Pop3TlsMode=StartTls`, or `SSL/TLS` when `Pop3TlsMode=ImplicitTls` |
| Username | Any non-empty value; when `AuthenticationRequired=true`, a configured username selects that user's `DefaultMailbox` |
| Password | Any non-empty value (POP3 `PASS` currently does not validate passwords) |

### Supported POP3 operations and behaviour

Supported commands: `USER`, `PASS`, `STAT`, `LIST`, `RETR`, `DELE`, `RSET`, `NOOP`, `UIDL`, `CAPA`, `QUIT`, and `STLS` when `Pop3TlsMode=StartTls`.

- `DELE` deletes the message immediately from the repository; `RSET` is accepted but does not restore already-deleted messages.
- `UIDL` returns a stable unique identifier for each message.
- With `AuthenticationRequired=false`, POP3 accesses the `Default` mailbox. With `AuthenticationRequired=true`, the username is matched to a configured user's `DefaultMailbox`; the password is not currently verified by the POP3 server.

## Related pages

- [Configuring Clients](Configuring-Clients.md)
- [Configuration Reference](Configuration-Reference.md)
- [Security and Authentication](Security-and-Authentication.md)
- [SMTP TLS/SSL](TLS-SSL-for-SMTP.md)
