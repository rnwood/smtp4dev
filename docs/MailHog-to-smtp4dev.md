# MailHog to smtp4dev in 5 minutes

The `rnwood/smtp4dev:mailhog` Linux image keeps MailHog's default SMTP and web ports and translates its common inbox API, so most applications and tests can keep their existing connection settings.

## Switch the image

Change only the image in your Compose service; keep the service name, port mappings, and application SMTP settings:

```yaml
services:
  mailhog:
    image: rnwood/smtp4dev:mailhog
    ports:
      - "1025:1025"
      - "8025:8025"
```

Other containers on the same Compose network can continue to connect to `mailhog:1025`. The web UI remains at [http://localhost:8025](http://localhost:8025). The image is published for Linux amd64 and arm64.

For general Laravel/PHP, Node.js, and Python SMTP examples and inbox polling tests, see [configuring clients](Configuring-Clients.md).

## MailHog environment variables

The image entrypoint translates these commonly used MailHog settings:

| MailHog variable | smtp4dev behavior |
|---|---|
| `MH_HOSTNAME` | Sets smtp4dev's server hostname. |
| `MH_SMTP_BIND_ADDR` | Sets the SMTP port and, for a specific IP, the bind address. A specific IP also applies to smtp4dev's IMAP and POP3 listeners. |
| `MH_UI_BIND_ADDR`, `MH_API_BIND_ADDR` | Set the shared web/API listener address. If both are set, they must match because smtp4dev uses one listener for both. |
| `MH_UI_WEB_PATH` | Sets smtp4dev's web base path. |
| `MH_OUTGOING_SMTP` | Path to MailHog's outgoing SMTP JSON configuration. The release API can select a named profile with `Name`, or use the only profile when host, port, or recipient are omitted. |
| (default) or `MH_STORAGE=memory` | Uses an in-memory SQLite database, matching MailHog's default storage mode. |

Equivalent `SERVEROPTIONS__...` variables take precedence. `maildir` and MongoDB storage, `MH_CORS_ORIGIN`, and `MH_AUTH_FILE` do not have direct equivalents; the entrypoint prints a warning when these settings are present. smtp4dev stores messages in SQLite. To persist them, mount a volume at `/smtp4dev` and set `SERVEROPTIONS__DATABASE` to a database filename in that volume.

## MailHog API compatibility

The image enables a compatibility layer for the common inbox API operations:

- `GET /api/v2/messages?start=0&limit=50` lists inbox messages with MailHog's paginated response shape.
- `GET /api/v2/search?kind=from|to|containing&query=...&start=0&limit=50` searches the inbox.
- `GET /api/v1/messages` and `GET /api/v1/messages/{id}` list and fetch messages.
- `DELETE /api/v1/messages` and `DELETE /api/v1/messages/{id}` clear or delete messages.
- `GET /api/v1/messages/{id}/download` and `GET /api/v1/messages/{id}/mime/part/{part}/download` download message content.
- `POST /api/v1/messages/{id}/release` relays a captured message to the SMTP host, port, and recipient in the request (`host`, `port`, `email`). Optional `username`, `password`, and `mechanism` fields support authenticated relays.

These compatibility endpoints operate on smtp4dev's `Default` mailbox `INBOX`. The v2 response retains MailHog's `total`, `count`, `start`, and `items` envelope and its message field names. Message IDs are smtp4dev IDs, so treat them as opaque values. smtp4dev's own REST API remains available at `/api`.

The `MH_OUTGOING_SMTP` file uses MailHog's named-server JSON format. A release request can set `Name` to select a configured profile; if there is exactly one profile, it is used as the default. Explicit request fields override profile values. The SMTP relay itself uses smtp4dev's relay implementation.

The compatibility image also accepts messages sent without SMTP envelope recipients, as MailHog does. When available, `To`, `Cc`, and `Bcc` headers are used for routing and inbox search; messages without recipient headers are stored in the `Default` mailbox.

This is inbox and release API compatibility, not a replacement for every MailHog endpoint. MailHog's `/api/v1/events`, v2 WebSocket, JIM, and other non-inbox APIs are not implemented. smtp4dev also has its own configurable SMTP error simulation and automatic relay rules.

## Additional capabilities

The same captured inbox is accessible over IMAP on port `143`, so you can inspect messages in a real mail client or test IMAP retrieval. AI coding agents can use smtp4dev's read-only [MCP tools](MCP.md) to search the inbox and wait for test messages.

Bind published ports to localhost unless other machines need access; see [Docker security](Docker-Security.md).
