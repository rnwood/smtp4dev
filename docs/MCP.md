# MCP server

smtp4dev exposes a read-only Model Context Protocol (MCP) server over HTTP so compatible AI coding agents can inspect the local test inbox. With the default web path, the endpoint is `http://localhost:5000/mcp`; in Docker, use the published web port (for example `http://localhost:8025/mcp`).

The server provides two tools:

- `search_inbox`: search a mailbox's INBOX by text in the subject, sender, recipients, or plain-text body. Returns message metadata and a body excerpt (up to 2,000 characters). `limit` is clamped to 1-50.
- `wait_for_message`: wait for a new matching message in the selected mailbox. `timeoutSeconds` is clamped to 1-60; a timeout returns `{"timedOut":true,"message":null}`.

Both tools default to the `Default` mailbox. They do not delete, modify, or send messages. The HTTP transport is stateless and uses the same web authentication configuration as smtp4dev's other endpoints.

## Connect a client

For example, add this server to an MCP client that supports Streamable HTTP:

```json
{
  "servers": {
    "smtp4dev": {
      "type": "http",
      "url": "http://localhost:8025/mcp"
    }
  }
}
```

Change the port to match your web UI address. If you enabled web authentication, configure your MCP client to send the same credentials. Keep the web endpoint bound to localhost unless remote access is intentional; see [Docker security](Docker-Security.md).
