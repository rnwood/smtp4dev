# Security and Authentication

smtp4dev is a development and testing tool. It captures email in plaintext storage, exposes captured mail through its UI/API/IMAP/POP3, and can relay mail through a real SMTP server. Treat it as a sensitive internal service and never expose it directly to the internet.

## Defaults to know

- **Web UI, REST API, Swagger UI and SignalR hub are unauthenticated by default.**
- **SMTP requires no authentication and accepts any credentials** when authentication is required (`AuthenticationRequired=false`, `SmtpAllowAnyCredentials=true` by default).
- **IMAP and POP3 are plain TCP**; IMAP has no TLS listener and POP3 TLS is opt-in via `Pop3TlsMode`.
- The database is an unencrypted SQLite file and stored messages/attachments can be read from disk.
- `GET /api/Server` returns configured users (including passwords) and, when settings are editable, the relay password to admins, which means everyone when `WebAuthenticationRequired=false`. Never expose the API to untrusted callers.

See [Docker Security](Docker-Security.md) for safe container port publishing and [HTTPS for Web Interface](HTTPS-TLS-SSL-for-the-web-interface.md) for TLS/reverse-proxy options.

## Users and mailboxes

Users are configured in `ServerOptions:Users` (or **Settings → Users**):

```json
{
  "ServerOptions": {
    "Users": [
      { "Username": "dev", "Password": "secret", "DefaultMailbox": "Default" }
    ]
  }
}
```

- `Username` and `Password` are shared by web/API Basic auth, SMTP authentication and IMAP login.
- `DefaultMailbox` selects the mailbox for IMAP/POP3 and authenticated-user mailbox routing; it must name a configured mailbox (or `Default`).
- Usernames are compared case-insensitively; passwords are compared exactly.
- `IsAdmin` (default `false`) marks a web/API admin, see [Admins and mailbox users](#admins-and-mailbox-users).

## Admins and mailbox users

These rules apply to the web interface, the API and live notifications when `WebAuthenticationRequired=true`. When it is `false`, everyone has full access.

- If at least one user has `IsAdmin=true`, only the marked users are admins.
- If no user is marked, the users whose `DefaultMailbox` is `Default` are the admins.
- Admins can access all mailboxes, sessions, the server log and settings.
- Every other user can access only the mailbox in their `DefaultMailbox`: read, mark as read and delete its messages. Relaying, replying, sending and importing are for admins only. A message in another mailbox is reported as not found (404), other refused requests return 403.
- The web interface hides what the user cannot access. Their settings dialog contains only the **User Settings** stored in the browser.
- API requests without `mailboxName` use the user's own mailbox.
- Settings cannot be saved with web authentication on and no admin.

Set the **Admin** checkbox under **Settings > Users**, or `"IsAdmin": true` in the settings file. Changes apply immediately.

These rules do not cover IMAP and POP3, see [below](#imap-and-pop3-authentication).

## Web and API authentication

Set `WebAuthenticationRequired=true` (`--webauthenticationrequired`) and configure at least one user:

- REST API endpoints and the SignalR hub require **HTTP Basic authentication** (realm `smtp4dev`); the web UI prompts for credentials when it calls the API.
- Send credentials with `Authorization: Basic base64(username:password)`, or `curl -u username:password`.
- HTTP Basic is not encryption. Use HTTPS (Kestrel or a TLS reverse proxy) whenever credentials cross a network.
- The static Swagger UI (`/api/index.html`) and OpenAPI schema (`/api/v1/swagger.json`) are currently registered before the authentication middleware and are reachable without credentials even when `WebAuthenticationRequired=true`. They do not expose captured data or credentials, but do not rely on authentication to hide the API schema.
- Swagger UI does not configure a separate API key/OAuth scheme; use HTTP Basic credentials from the browser session or an HTTP client with an `Authorization` header. The OpenAPI schema at `/api/v1/swagger.json` itself does not document a security scheme.

If `WebAuthenticationRequired=false` (default), no login is required even if users exist.

## SMTP authentication

`ServerOptions:AuthenticationRequired=true` makes SMTP authentication mandatory before mail commands. The SMTP server supports:

| Mechanism | Notes |
|---|---|
| `PLAIN` | Username/password in base64; disable on non-TLS connections if desired. |
| `LOGIN` | Username/password challenge/response. |
| `CRAM-MD5` | Challenge-response; requires access to the configured user password. |
| `XOAUTH2` | OAuth2 bearer token; see [OAuth2](#oauth2xoauth2). |
| `ANONYMOUS` | Anonymous SASL mechanism; only enable deliberately. |

Configure mechanisms separately for secure and non-secure connections:

- `SmtpEnabledAuthTypesWhenNotSecureConnection` (`--SmtpAuthTypesNotSecure`), default `PLAIN,LOGIN,CRAM-MD5,XOAUTH2`.
- `SmtpEnabledAuthTypesWhenSecureConnection` (`--SmtpAuthTypesSecure`), default `PLAIN,LOGIN,CRAM-MD5,XOAUTH2`.

Other controls:

- `SmtpAllowAnyCredentials` (default `true`): when authentication is required, accept any credentials without checking `Users`. Set to `false` to validate usernames/passwords against `Users`.
- `SecureConnectionRequired` (`--secureconnectionrequired`): require TLS before authentication/mail commands. Configure `TlsMode` to `StartTls` or `ImplicitTls` (see [SMTP TLS/SSL](TLS-SSL-for-SMTP.md)).
- `CredentialsValidationExpression`: optional JavaScript validation used in addition to normal credential checks (see [Relay and Scripting](Relay-and-Scripting.md#scripting-expressions)).
- `DeliverMessagesToUsersDefaultMailbox` (default `true`, deprecated): when an authenticated SMTP user matches `Users`, messages are routed to the user's `DefaultMailbox` and bypass all mailbox filters/rules. Set to `false` to use normal mailbox routing and the `AuthenticatedUsers` mailbox filter. Only password-based authenticated credentials (PLAIN/LOGIN/CRAM-MD5) participate in this legacy mapping; OAuth2/XOAUTH2 sessions do not.
- For newer mailbox-oriented authenticated routing, see [Mailbox Configuration](Mailbox-Configuration.md#authenticated-user-routing) and note the same password-credential limitation.

### OAuth2/XOAUTH2

smtp4dev can validate XOAUTH2 tokens against an OAuth2/OpenID Connect identity provider. With `SmtpAllowAnyCredentials=true`, any token is accepted without validation. With `SmtpAllowAnyCredentials=false`, configure `OAuth2Authority` (required for validation), optionally `OAuth2Audience` and `OAuth2Issuer`, and add allowed usernames to `Users`. The token's subject claim (order: `preferred_username`, `email`, `upn`, `sub`, then `NameIdentifier`) must match a configured username case-insensitively. Audience validation only happens when `OAuth2Audience` is non-empty.

See [OAuth2/XOAUTH2 Authentication](OAuth2-XOAUTH2.md) for complete settings and examples.

## IMAP and POP3 authentication

- **IMAP**: when `AuthenticationRequired=true`, IMAP login requires a configured username/password and selects the user's `DefaultMailbox`. When false, any login is accepted (the client still sends `LOGIN`) and `Default` mailbox is used. IMAP currently has no TLS listener.
- **POP3**: `USER`/`PASS` require non-empty values. When `AuthenticationRequired=true`, the username selects a configured user's `DefaultMailbox`; **POP3 does not currently verify the password**. `Pop3SecureConnectionRequired` is exposed but not enforced; use `Pop3TlsMode=ImplicitTls` or network controls. See [IMAP and POP3](IMAP-and-POP3.md).

## Protecting settings and deployments

- `LockSettings=true` (`--locksettings`) prevents changes from the web UI/API and marks settings locked.
- `--nousersettings` disables loading/writing the user `appsettings.json`, making settings non-editable via the UI/API.
- Settings passed by command line or environment variables are locked in the UI/API.
- In editing deployments, restrict filesystem permissions on the SQLite database and settings files (they contain messages, user passwords and possibly relay credentials).
- Use `WebAuthenticationRequired=true` plus a TLS reverse proxy or Kestrel HTTPS for any multi-user or non-localhost deployment.
- Restrict SMTP/IMAP/POP3 ports with firewall rules or bind to localhost/private interfaces (`AllowRemoteConnections=false`, `BindAddress`).
- Change or remove `Users` and relay credentials before sharing a deployment; do not use real production credentials.
- Review the **Server Log** and keep smtp4dev updated.

## CORS and browser security

There is no CORS support for the API or SignalR hub. A browser application served from a different origin cannot directly call smtp4dev; use a server-side test runner or proxy API requests through the application's own origin. HTML email previews are sanitized by default; disabling sanitisation (`DisableMessageSanitisation=true` or the per-view DANGER button) allows untrusted HTML/scripts into the preview iframe and should only be used with trusted messages.
