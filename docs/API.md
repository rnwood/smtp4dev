# REST API Reference

smtp4dev exposes a REST API for integrating captured email into automated tests and external tools. The interactive OpenAPI/Swagger explorer is available at:

```text
http://localhost:5000/api
```

The root `/api` URL redirects to `/api/index.html`. The OpenAPI document is served at `/api/v1/swagger.json`. If `BasePath` is configured, both URLs are prefixed with it (for example `/smtp4dev/api`).

## On this page

- [Authentication and CORS](#authentication-and-cors)
- [Response conventions](#response-conventions)
- [Messages](#messages)
- [Sessions](#sessions)
- [Mailboxes, server, logs and version](#mailboxes-server-logs-and-version)
- [SignalR notifications](#signalr-notifications)
- [Error responses](#error-responses)

## Authentication and CORS

- By default the REST API, web UI data calls, Swagger explorer and SignalR hub are **unauthenticated**.
- Set `WebAuthenticationRequired=true` and configure at least one entry in `ServerOptions:Users` to require HTTP Basic authentication on API endpoints, web UI data requests and the SignalR hub. Supply credentials with `Authorization: Basic ...` or `curl -u username:password`.
- Note: the static Swagger UI (`/api/index.html`) and OpenAPI schema (`/api/v1/swagger.json`) are served before the authentication middleware and remain reachable without credentials even when web authentication is enabled. They expose API shape only, not captured email or user data; do not rely on authentication to hide the API schema.
- All configured users have full access to the API, including `POST /api/Server` when settings are editable.
- `GET /api/Server` returns configured users and, when settings are editable, the relay password. Protect API access and use HTTPS/reverse-proxy TLS in any shared environment.
- There is **no CORS support**. Browser applications on another origin cannot call the API or SignalR hub directly; call it from a test runner/backend or proxy it through your application's origin.

## Response conventions

- JSON properties are camelCase.
- List endpoints return a paged envelope:

```json
{
  "results": [],
  "currentPage": 1,
  "pageSize": 5,
  "pageCount": 0,
  "rowCount": 0,
  "firstRowOnPage": 1,
  "lastRowOnPage": 0
}
```

- GUID identifiers are returned as strings.
- `GET` endpoints on messages, sessions, mailboxes and version may return an `ETag` and `304 Not Modified` for conditional requests.

## Messages

Base path: `/api/Messages`

| Method and path | Purpose / important parameters |
|---|---|
| `GET /api/Messages` | Paged message summaries. Query: `searchTerms`, `mailboxName` (default `Default`), `folderName` (default `INBOX`), `sortColumn` (default `receivedDate`), `sortIsDescending` (default `true`), `page` (default `1`), `pageSize` (default `5`). Search covers subject, from/to, cc and indexed MIME/body/attachment metadata. |
| `GET /api/Messages/new` | New message summaries since `lastSeenMessageId` (optional), for `mailboxName` (default `Default`), limited by `pageSize` (default `50`). Returns an array, not a paged envelope. |
| `GET /api/Messages/{id}` | Message detail including addresses, headers, MIME part tree and warnings. `404` if not found. |
| `GET /api/Messages/{id}/raw` | Full raw RFC822 message source. |
| `GET /api/Messages/{id}/source` | Decoded HTML body if present, otherwise decoded plain-text body (no headers). |
| `GET /api/Messages/{id}/plaintext` | Decoded plain-text body. |
| `GET /api/Messages/{id}/html` | HTML body with `cid:` image URLs rewritten to part content URLs. |
| `GET /api/Messages/{id}/analysis` | Unified background analysis result: `{ messageId, status, warningCount, summary, warnings[], checks }`. Status is `notAnalyzed`, `pending`, `partial`, `complete` or `failed`. Queues analysis when it has not started. |
| `POST /api/Messages/{id}/analysis` | Queue a fresh analysis (ignoring cached results) and return `202 Accepted` with the pending analysis shape. |
| `GET /api/Messages/{id}/grammar` | Raw on-demand check of the message body grammar with the bundled Harper WebAssembly runtime. Returns `{ lints: [{ message, kind, problemText, suggestions, start, end }], count }`. |
| `GET /api/Messages/{id}/html-compatibility` | Check the HTML body for email-client compatibility issues. Returns an array of compatibility warnings, or an empty array when there is no HTML body or the check is disabled. |
| `GET /api/Messages/{id}/html-validation` | Validate the HTML body with the configured `HtmlValidateConfig` rules. Returns an array of validation messages, or an empty array when there is no HTML body, the check is disabled or there are no findings. |
| `GET /api/Messages/{id}/download` | Download the message as an `.eml` file (`message/rfc822`). |
| `GET /api/Messages/{id}/part/{partId}/content?download=false` | Download/inline a MIME part. Raster images (`png`, `jpeg`, `gif`, `webp`) may be inline when `download=false`; other types are attachments. `download=true` forces attachment disposition. |
| `GET /api/Messages/{id}/part/{partId}/source` | Decoded text of a MIME part. |
| `GET /api/Messages/{id}/part/{partId}/raw` | Raw MIME source of a part. |
| `POST /api/Messages/{id}/reply` | Send a reply **through the configured relay SMTP server**. Consumes `text/html` or `multipart/form-data` (not JSON). Query/form fields include `to`, `cc`, `bcc`, `from`, `subject`, `deliverToAll`; multipart accepts HTML body and attachments (10 MB per attachment). Adds `References`/`In-Reply-To`. Requires relay; returns `404` if the original message is missing. |
| `POST /api/Messages/send` | Send a new message through the configured relay SMTP server. Consumes `text/html` or `multipart/form-data`; requires relay. |
| `POST /api/Messages/{id}/relay` | Relay a captured message. JSON body: `{ "overrideRecipientAddresses": ["a@example.com"] }`. Without overrides, configured automatic-relay rules apply. If relay is disabled or no recipient qualifies, the current implementation returns `200` without relaying. |
| `POST /api/Messages/{id}/markRead` | Mark one message read. No-op with `200` for an unknown id. |
| `POST /api/Messages/markAllRead?mailboxName=Default` | Mark all messages in a mailbox read. |
| `DELETE /api/Messages/{id}` | Delete one message. No-op with `200` for an unknown id. |
| `DELETE /api/Messages/*?mailboxName=Default` | Delete all messages in a mailbox. The `*` is literal; `DELETE /api/Messages` returns `405`. |
| `PUT /api/Messages?mailboxName=Default` | Import an RFC822/EML message (`Content-Type: message/rfc822`). Creates the mailbox if needed, stores the message unread in `INBOX`, and returns the new message GUID. Invalid content returns `400`. |
| `GET /api/Messages/folders?mailboxName=Default` | List folder names for a mailbox. |

### Message shapes

`MessageSummary` fields: `id`, `from`, `to[]`, `receivedDate`, `subject`, `attachmentCount`, `isUnread`, `isRelayed`, `deliveredTo[]`, `hasWarnings`, `warningCount`, `analysisStatus`, `analysis`, `spamScore`, `spamThreshold`, `spamThresholds`, `isSpam`, `spamAction`, `spamRules[]`, `spamSymbols[]`.

`analysis` on a summary is a compact roll-up: `{ status, warningCount, categories: { mime, spam, grammar, htmlCompatibility, htmlValidation } }` where each category has `{ status, count, summary, details[] }`. Details are capped to the first few items per category; use `GET /api/Messages/{id}/analysis` for the full result. While analysis is pending, `analysisStatus` is `pending` and the warning count is not final.

`Message` detail fields: `id`, `from`, `to[]`, `cc[]`, `bcc[]`, `deliveredTo[]`, `receivedDate`, `subject`, `secureConnection`, `sessionEncoding`, `eightBitTransport`, `parts[]`, `headers[]`, `mimeParseError`, `relayError`, `warnings[]`, `hasHtmlBody`, `hasPlainTextBody`, `warningCount`, `analysisStatus`, `analysis`, `spamScore`, `spamThreshold`, `spamThresholds`, `isSpam`, `spamAction`, `spamRules[]`, `spamSymbols[]`.

The unified analysis response `GET /api/Messages/{id}/analysis` returns `{ messageId, status, warningCount, summary, warnings: [{ category, severity, title, detail, data }], checks: { mime, spam, grammar, htmlCompatibility, htmlValidation } }`. Each check has a `status` of `pending`, `complete`, `failed`, `disabled` or `skipped`. Spam findings only count toward `warningCount` when the message was classified as spam; non-spam scores appear in the compact spam category summary/details. MIME, grammar, HTML compatibility and HTML validation findings are counted according to their severity (`warning`/`error`). Failed checks are surfaced as error findings and counted; disabled or skipped checks are not counted. For a forced re-analysis (`POST`), a request made while a job is already queued or running is scheduled to run again after the current job completes. Analysis is queued automatically after SMTP receipt or EML import; existing unanalysed messages are backfilled in the background.

Spam fields are populated by the bundled Rspamd WebAssembly scanner. `spamScore` and `spamThreshold` are `null` when a message was not scored (for example scoring is disabled or the runtime is unavailable); `spamThreshold` is Rspamd's `add header` action threshold (falling back to `required_score`); `spamThresholds` maps Rspamd action names (for example `greylist`, `add header`, `reject`) to their configured thresholds; `spamAction` is Rspamd's recommended action; `spamRules` lists the triggered Rspamd symbol names; `spamSymbols` contains `{ name, score, description }` entries sorted highest score first (description comes from Rspamd's symbol `description` field when present). See [Spam Scoring](Spam-Scoring.md).

Nested `part` fields: `id`, `headers`, `childParts`, `name`, `messageId`, `contentId`, `attachments`, `warnings`, `size`, `isAttachment`.

`AttachmentSummary` fields: `fileName`, `contentId`, `id`, `url`.

## Sessions

Base path: `/api/Sessions`

| Method and path | Purpose |
|---|---|
| `GET /api/Sessions?page=1&pageSize=5` | Paged SMTP session summaries sorted by `startDate` descending. Shape includes `clientAddress`, `clientName`, `numberOfMessages`, `id`, `endDate`, `startDate`, `terminatedWithError`, `size`, `hasWarnings`. |
| `GET /api/Sessions/{id}` | Session detail: `id`, `clientAddress`, `clientName`, `errorType`, `startDate`, `error`, `warnings[]`. Returns `404` if the session does not exist. |
| `GET /api/Sessions/{id}/log` | Plain-text SMTP protocol log for a session. |
| `DELETE /api/Sessions/{id}` | Delete one session. |
| `DELETE /api/Sessions/*` | Delete all ended sessions. Active sessions remain. The `*` is literal; `DELETE /api/Sessions` returns `405`. |

## Mailboxes, server, logs and version

| Method and path | Purpose |
|---|---|
| `GET /api/Mailboxes` | Return configured mailboxes from the database (`id`, `name`, `mailboxFolders`). Read-only; there is no create/update/delete API. Manage mailboxes via settings, configuration or EML import. |
| `GET /api/Server` | Return server state, editable/locked settings, auth/TLS/relay configuration, users, mailboxes and OAuth2 settings. Passwords are included in `users` and, when editable, `relayPassword`. |
| `POST /api/Server` | Update settings and start/stop servers. This is a full-object update: omitted fields reset to defaults, so send the complete object returned by `GET /api/Server`. Returns `401` when settings are locked/not editable or a locked property changes. |
| `GET /api/ServerLog` | Return the server log as plain text. |
| `GET /api/ServerLog/entries?level=&source=&search=` | Return structured log entries (`timestamp`, `level`, `message`, `exception`, `source`, `formattedMessage`). `level`/`source` are exact case-insensitive matches; `search` matches message/exception text. |
| `GET /api/ServerLog/sources` | List log source names. |
| `GET /api/ServerLog/levels` | List log levels. |
| `DELETE /api/ServerLog` | Clear the in-memory server log. |
| `GET /api/Version` | Return `{ version, infoVersion }`. |
| `GET /api/ClientSettings` | Return defaults for UI client behaviour: `{ pageSize, autoViewNewMessages, darkMode }`. |

## SignalR notifications

The SignalR hub is at `/hubs/notifications`, which is also protected by HTTP Basic authentication when `WebAuthenticationRequired=true`. Events broadcast by the hub:

| Event | Payload | Meaning |
|---|---|---|
| `messageschanged` | mailbox name | Messages in a mailbox were added, deleted or updated. |
| `folderschanged` | mailbox name | Folders in a mailbox changed. |
| `serverchanged` | none | Server settings/state changed. |
| `sessionschanged` | none | Session list changed. |
| `sessionupdated` | session GUID | A session was updated. |
| `mailboxeschanged` | none | Mailbox list changed. |
| `serverlogreceived` | log entry object | A new server log entry arrived. |

Example with the JavaScript client:

```js
const signalR = require("@microsoft/signalr");

const connection = new signalR.HubConnectionBuilder()
  .withUrl("http://localhost:5000/hubs/notifications")
  .build();

connection.on("messageschanged", (mailbox) => {
  console.log("Mail changed in", mailbox);
});

await connection.start();
```

## Error responses

- `400` — invalid input (for example invalid EML on import or a parse failure).
- `401` — missing/invalid Basic credentials, or an attempt to change locked server settings.
- `404` — missing message, part or session resource on GET endpoints.
- `405` — wrong method or a missing literal `*` on bulk delete routes.
- `500` — relay not configured or relay send failure on `/send`, `/reply` and `/relay`; inspect the response/logs.

See the [Testing Guide](Testing.md) for runnable integration examples and [Security and Authentication](Security-and-Authentication.md) for protecting the API.
