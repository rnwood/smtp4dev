# Web Interface

smtp4dev's web interface runs at the URL printed on startup (default <http://localhost:5000>). It has three main tabs: **Messages**, **Sessions** and **Server Log**. The layout remembers resizable pane sizes in the browser.

## On this page

- [Header controls](#header-controls)
- [Messages tab](#messages-tab)
- [Sessions tab](#sessions-tab)
- [Server Log tab](#server-log-tab)
- [Settings dialog](#settings-dialog)
- [Browser notifications](#browser-notifications)

## Header controls

- **Server status button**: shows whether the SMTP server is running and the port it listens on (for example `SMTP server listening on port 25`). Click to start/stop the SMTP, IMAP and POP3 servers. Errors such as port conflicts are displayed here. The button is disabled when settings are locked or the server is controlled by configuration.
- **Version**: shows the server version from `/api/Version`.
- **Auto-refresh indicator**: shows the SignalR connection state. Click to pause/resume live auto-refresh.
- **Dark mode toggle**: switches the UI theme quickly. The default theme mode and more client options are in **Settings → User Settings**.
- **More menu**: links to the API/Swagger explorer, help/issues and the project website.
- **Settings**: opens the settings dialog described below.

## Messages tab

### Message list toolbar

- **Mailbox selector** and **folder selector** (defaults to `Default` mailbox and `INBOX` folder). Folders are created by IMAP clients and can be viewed here.
- **Search** filters messages using server-side search across subject, From, To, CC, body text and indexed MIME metadata (including attachment names).
- **Sort** by clicking column headers (Received, From, To, Subject).
- **Page size** and page navigation controls; the page size preference is stored per browser.
- **Compose** opens the compose dialog. It is enabled only when an outbound relay SMTP server is configured.
- **Import EML** imports one or more `.eml` files into the selected mailbox via `PUT /api/Messages`; progress and completion are shown as notifications.
- **Delete**, **Mark all as read**, **Refresh** and **Clear** (delete all messages in the selected mailbox, with confirmation).

Rows show unread status (bold), relay status, attachment counts and a unified **Warnings** column. The column shows the rolled-up warning count across MIME, Spam, Grammar, HTML Compatibility and HTML Validation; hover the count for grouped details. New messages appear immediately with a loading indicator while background analysis runs, then update live when results are ready. Click a message to open it; mailbox, folder, message and session URLs are bookmarkable routes.

### Composing, replying and relaying

Compose and Reply use the configured **relay** SMTP server; they do not loop mail back into smtp4dev. Configure `RelayOptions`/relay settings first (see [Relay and Scripting](Relay-and-Scripting.md)). If no relay server is configured, the buttons are disabled or the API returns an error.

- **Compose**: From, To, CC, BCC, `Deliver to all recipients`, Subject, rich-text HTML body and multiple attachments. `Deliver to all recipients` controls whether envelope recipients include CC/BCC addresses.
- **Reply / Reply All**: pre-fills From (from original delivered recipients), To/CC, `Re:` subject and quoted original body, adds `References`/`In-Reply-To` headers, and supports attachments.
- **Relay**: select a captured message and choose **Relay...** to enter comma-separated recipient addresses (defaults to the original recipients) or use the configured automatic-relay rules. This calls `POST /api/Messages/{id}/relay`.
- **Download**: downloads the message as `.eml` from `GET /api/Messages/{id}/download`.

### Reading a message

The message view has these tabs:

- **Message**: preview of the HTML and/or plain-text body. HTML-only or plain-text-only messages show the available version; when both exist, subtabs switch between **HTML** and **Plain text**. Opening an unread message marks it read after a short delay; use the read/mark-all-read actions for manual control.
- **Headers**: sortable table of headers.
- **Parts**: expandable MIME part tree. Selecting a part shows tabs for **Preview** (raster images only), **Headers**, **Source** and **Source (Encoded)**, with open/download buttons.
- **Attachments**: quick list/buttons for attachments and inline parts.
- **Analysis**: rolled-up server-side message analysis with sub-tabs for **Spam**, **Grammar**, **HTML Compatibility** and **HTML Validation**. The tab label shows the total warning count, each sub-tab shows its category count, and results update live after background analysis completes. Spam shows the classification, score meter, thresholds, action and triggered symbols; Grammar lists issues and suggestions and lets you click an issue to highlight it in the message preview. See [Spam Scoring](Spam-Scoring.md) and [Grammar Check](Grammar-Check.md).
- **Source**: syntax-highlighted decoded message body (HTML if present, otherwise plain text) with an Open button that calls `/api/Messages/{id}/source`.

Warnings shown in the message view include MIME parse errors, relay errors, bare line feeds, duplicate/missing content headers and attachment issues.

### HTML preview and analysis

For HTML messages, the preview toolbar provides:

- **Viewport size** selector to simulate desktop/mobile sizes, plus **Rotate** and zoom levels (50%–150%).
- **Preview color scheme** (`Auto`, forced light/dark options) for testing dark-mode-aware HTML emails. smtp4dev detects `color-scheme`/`supported-color-schemes` meta tags and `prefers-color-scheme` CSS and can force dark-mode rendering for emails that do not support it.
- **Sanitisation alert**: HTML is sanitized in the preview iframe by default. The alert offers a per-view `Disable (DANGER!)` action; `DisableMessageSanitisation=true` disables sanitization globally (only use with trusted messages).
- Links open in a new tab; `cid:` images are rewritten to the part content endpoint.

The **Analysis** tab contains four reports:

- **Spam**: Rspamd WebAssembly scoring result with classification, score meter, thresholds, action and triggered symbols.
- **Grammar**: Harper WebAssembly grammar issues, suggestions and click-to-highlight in the preview.
- **HTML Compatibility**: lists CSS/HTML features used by the email, affected browser families and links to compatibility references.
- **HTML Validation**: lists validation messages with line/column and source snippets, using `html-validate` with `HtmlValidateConfig`.

All checks run automatically in the background after a message is stored. The full rolled-up result is exposed by `GET /api/Messages/{id}/analysis`.

Set `DisableHtmlCompatibilityCheck=true` or `DisableHtmlValidation=true` to turn off expensive checks for large messages. `HtmlValidateConfig` or `--HtmlValidateConfigfile=<path>` customizes validation rules.

## Sessions tab

Lists SMTP sessions with end time, client address, message count, status/warning icons, sorting and pagination. A session that is still active is polled. Select a session to see:

- client address/name, start/end times, duration, error/warning messages;
- **Log**: the complete SMTP protocol log, with an Open button to view/download `GET /api/Sessions/{id}/log`.

Toolbar actions: **Delete** selected, **Refresh** and **Clear** all ended sessions.

## Server Log tab

Shows live server log entries from `/api/ServerLog` and the `serverlogreceived` SignalR event (up to 500 entries in the UI). Toolbar actions include **Clear**, **Refresh**, **Auto-scroll**, **Level** filter, **Source** filter and debounced **Search** (message/exception text). The current filters and search are stored in the URL query string (`/serverlog?level=...&source=...&search=...`).

## Settings dialog

Settings save to the editable settings file (normally `{AppData}/smtp4dev/appsettings.json`) unless disabled or locked. Fields controlled by command line/environment variables or containers show a lock icon and cannot be edited in the UI. Tabs:

- **General**: hostname, allow remote connections, bind address, disable IPv6, require authentication (SMTP/IMAP/POP3 and web/API), messages/sessions to keep, disable HTML sanitisation, disable HTML validation/compatibility checks, enable spam scoring and spam scoring config path (custom Rspamd config file or override directory; requires restart).
- **User Settings** (browser/client preferences): page size, auto-view new messages, dark mode (`Follow system`, `Dark`, `Light`).
- **SMTP Server**: port, TLS mode, require secure connection, non-secure/secure auth type lists, allow any credentials, OAuth2 Authority/Audience/Issuer and validation expressions with an **Edit** button that opens a JavaScript expression editor (syntax highlighting, snippets, Validate button, variable/function help and examples).
- **IMAP Server**: IMAP port.
- **POP3 Server**: POP3 port, POP3 TLS mode, require secure connection (note: `Pop3SecureConnectionRequired` is currently not enforced by the POP3 server; see [IMAP and POP3](IMAP-and-POP3.md)).
- **Message Relay**: enable relay, SMTP server/port, TLS mode, login/password, sender address, automatic relay expression and automatic-relay recipient list with add/remove.
- **Users**: shared web/API, SMTP and IMAP users with username, password and default mailbox.
- **Mailboxes**: legacy `Deliver messages to sending user's default mailbox` option, mailbox order up/down, name, recipient patterns, header filters, source filters, add/delete.
- **Desktop** (desktop app only): minimise to system tray icon.

Validation rules (for example unique non-default mailbox names, unique users, web auth requiring a user) are reported in the dialog. Saving writes only values that differ from defaults.

## Browser notifications

When permission is granted, smtp4dev can show browser notifications for newly received messages, including a summary of recent senders/subjects. Clicking a notification opens the relevant message. Notification permission is controlled by the browser; smtp4dev does not send email or push notifications to a remote service.

## Related pages

- [Configuration Reference](Configuration-Reference.md)
- [Spam Scoring (Rspamd WebAssembly)](Spam-Scoring.md)
- [Grammar Check](Grammar-Check.md)
- [REST API](API.md)
- [Relay and Scripting](Relay-and-Scripting.md)
- [Security and Authentication](Security-and-Authentication.md)
