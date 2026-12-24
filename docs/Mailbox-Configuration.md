# Mailbox Configuration

Route incoming mail into named virtual mailboxes using recipient, header, source and authenticated-user filters. For every mailbox-related setting, see the [Configuration Reference](Configuration-Reference.md#server-options).

smtp4dev supports multiple virtual mailboxes to organize incoming messages. This is particularly useful for testing applications that send different types of emails.

## How Mailbox Routing Works

1. **Processing Order**: Mailboxes are processed in the order they appear in the configuration
2. **First Match Wins**: Each recipient is matched against mailbox recipient patterns, and the first match determines the destination
3. **Default Mailbox**: A default mailbox with `Recipients="*"` (catch-all) is automatically added as the last mailbox
4. **Single Delivery**: Each message is delivered only once to each mailbox
5. **No Duplication**: Due to "first match wins" logic, messages go to exactly one mailbox per recipient
6. **Multiple Rules Per Mailbox**: The same mailbox name can appear multiple times with different filter combinations, enabling complex routing scenarios while maintaining a single mailbox instance

## Mailbox Filters

Mailboxes support multiple types of filters that can be combined:

**AuthenticatedUsers** (checked first):
- Matches messages from specific authenticated users
- Accepts an array of usernames (JSON array)
- Messages are routed to the user's configured `DefaultMailbox`
- Example: `"AuthenticatedUsers": ["alice", "bob"]`

**SourceFilters** (checked second):
- Matches based on client hostname or IP address
- Supports wildcards and regex patterns

**HeaderFilters** (checked third):
- Matches based on message header values
- All header filters must match for the mailbox to be selected

**Recipients** (checked last):
- Matches based on recipient email addresses
- Supports wildcards and regex patterns

## Recipient Pattern Syntax

**Wildcards** (recommended for simple patterns):
- `*@example.com` - Any user at example.com
- `user@*` - Specific user at any domain  
- `*sales*@*` - Any address containing "sales"

**Regular Expressions** (for complex patterns, surround with `/`):
- `/.*@(sales|marketing)\.com$/` - Addresses ending with @sales.com or @marketing.com
- `/^(admin|root)@.*$/` - Addresses starting with admin@ or root@

## Common Mailbox Scenarios

### Example: Department-Based Routing

```json
{
  "ServerOptions": {
    "Mailboxes": [
      {
        "Name": "Sales",
        "Recipients": "*@sales.example.com, sales@*"
      },
      {
        "Name": "Support", 
        "Recipients": "support@*, help@*"
      }
    ]
  }
}
```

With this configuration:
- `john@sales.example.com` → **Sales** mailbox only
- `support@company.com` → **Support** mailbox only  
- `admin@company.com` → **Default** mailbox only (no custom match)

### Example: Spam Filtering

```json
{
  "ServerOptions": {
    "Mailboxes": [
      {
        "Name": "Spam",
        "Recipients": "*spam*@*, *test*@*, *junk*@*"
      }
    ]
  }
}
```

With this configuration:
- `spam-user@example.com` → **Spam** mailbox only
- `test@company.com` → **Spam** mailbox only
- `regular@company.com` → **Default** mailbox only

## Advanced Configuration

### Custom Default Mailbox (Optional)

If you want to customize the default mailbox behavior, you can explicitly configure it:

```json
{
  "ServerOptions": {
    "Mailboxes": [
      {
        "Name": "Alerts",
        "Recipients": "*alert*@*, *notification*@*"
      },
      {
        "Name": "Default",
        "Recipients": "*"
      }
    ]
  }
}
```

**Note**: Explicitly configuring the default mailbox is typically unnecessary since it's automatically added with the same pattern (`*`).

## Header-Based Message Routing

In addition to recipient-based routing, smtp4dev supports routing messages based on email headers. This is useful when:
- Multiple applications share the same SMTP credentials but need separate mailboxes
- You want to filter by spam scores, antivirus headers, or custom application headers
- Messages need to be routed based on metadata that isn't in the recipient address

### Header Filter Configuration

Add `HeaderFilters` to any mailbox configuration:

```json
{
  "ServerOptions": {
    "Mailboxes": [
      {
        "Name": "SRS",
        "Recipients": "*",
        "HeaderFilters": [
          {
            "Header": "X-Application",
            "Pattern": "srs"
          }
        ]
      }
    ]
  }
}
```

**How it works:**
1. **All filters must match**: If multiple `HeaderFilters` are specified, ALL must match for the message to be routed to that mailbox
2. **Header filters checked first**: Before checking recipient patterns, header filters are evaluated
3. **First match wins**: Once a mailbox matches (headers + recipients), no other mailboxes are checked

### Header Pattern Types

**Exact/Wildcard Match (Glob):**
```json
{ "Header": "X-Application", "Pattern": "srs" }
{ "Header": "X-Mailer", "Pattern": "srs-*" }
```

**Regular Expression (case-insensitive, surround with `/`):**
```json
{ "Header": "X-Priority", "Pattern": "/^(high|urgent)$/" }
{ "Header": "X-Spam-Score", "Pattern": "/^[0-4]\\./" }
```

**Header Existence Check (any value):**
```json
{ "Header": "X-Antivirus", "Pattern": "" }
```

### Example Scenarios

**Route by Application Identifier:**
```json
{
  "Mailboxes": [
    {
      "Name": "SRS",
      "Recipients": "*",
      "HeaderFilters": [
        { "Header": "X-Application", "Pattern": "srs" }
      ]
    },
    {
      "Name": "USOSapi",
      "Recipients": "*"
    }
  ]
}
```
Messages with `X-Application: srs` go to "SRS" mailbox, all others go to "USOSapi" mailbox.

**Route Antivirus-Scanned Messages:**
```json
{
  "Mailboxes": [
    {
      "Name": "Scanned",
      "Recipients": "*",
      "HeaderFilters": [
        { "Header": "X-Antivirus", "Pattern": "" }
      ]
    }
  ]
}
```
Any message with an `X-Antivirus` header (regardless of value) goes to "Scanned" mailbox.

**Combine Multiple Header Filters:**
```json
{
  "Mailboxes": [
    {
      "Name": "Critical-Sales",
      "Recipients": "*@sales.com",
      "HeaderFilters": [
        { "Header": "X-Priority", "Pattern": "/^(high|urgent)$/" },
        { "Header": "X-Department", "Pattern": "sales" }
      ]
    }
  ]
}
```
Only messages to `@sales.com` with BOTH `X-Priority: high` (or `urgent`) AND `X-Department: sales` headers.

## Source-Based Message Routing

In addition to recipient and header-based routing, smtp4dev supports routing messages based on the source of the connection. This is useful when:
- Multiple test environments send emails through the same smtp4dev instance
- You want to compare outputs from different application stacks
- Messages need to be stratified based on the sending host or IP address

The source is determined from:
1. **Client Hostname**: The hostname provided by the client during EHLO/HELO command
2. **Client IP Address**: The IP address of the connecting client

### Source Filter Configuration

Add `SourceFilters` to any mailbox configuration:

```json
{
  "ServerOptions": {
    "Mailboxes": [
      {
        "Name": "Legacy Stack",
        "Recipients": "*",
        "SourceFilters": [
          {
            "Pattern": "legacy-stack.dev.example.org"
          }
        ]
      },
      {
        "Name": "Modern Stack",
        "Recipients": "*",
        "SourceFilters": [
          {
            "Pattern": "modern-stack.dev.example.org"
          }
        ]
      }
    ]
  }
}
```

**How it works:**
1. **All filters must match**: If multiple `SourceFilters` are specified, ALL must match for the message to be routed to that mailbox
2. **Source filters checked first**: Before checking header filters and recipient patterns, source filters are evaluated
3. **Matches hostname or IP**: The pattern is matched against both the client hostname and IP address (first successful match wins)
4. **First match wins**: Once a mailbox matches (source + headers + recipients), no other mailboxes are checked

### Source Pattern Types

**Exact Match (hostname or IP):**
```json
{ "Pattern": "legacy-stack.dev.example.org" }
{ "Pattern": "192.168.1.100" }
```

**Wildcard Match:**
```json
{ "Pattern": "*.dev.example.org" }
{ "Pattern": "192.168.1.*" }
{ "Pattern": "*-stack.dev.example.org" }
```

**Regular Expression (case-insensitive, surround with `/`):**
```json
{ "Pattern": "/^(legacy|modern)-stack\\.dev\\.example\\.org$/" }
{ "Pattern": "/^192\\.168\\.(1|2)\\..*$/" }
```

### Example Scenarios

**Route by Test Environment:**
```json
{
  "Mailboxes": [
    {
      "Name": "Legacy Stack",
      "Recipients": "*",
      "SourceFilters": [
        { "Pattern": "legacy-stack.dev.example.org" }
      ]
    },
    {
      "Name": "Modern Stack (DB v15)",
      "Recipients": "*",
      "SourceFilters": [
        { "Pattern": "p15.dev.example.org" }
      ]
    },
    {
      "Name": "Modern Stack (DB v18)",
      "Recipients": "*",
      "SourceFilters": [
        { "Pattern": "p18.dev.example.org" }
      ]
    }
  ]
}
```
Messages from `legacy-stack.dev.example.org` go to "Legacy Stack" mailbox, messages from `p15.dev.example.org` go to "Modern Stack (DB v15)" mailbox, etc.

**Route by IP Address Range:**
```json
{
  "Mailboxes": [
    {
      "Name": "Production Network",
      "Recipients": "*",
      "SourceFilters": [
        { "Pattern": "10.0.1.*" }
      ]
    },
    {
      "Name": "Staging Network",
      "Recipients": "*",
      "SourceFilters": [
        { "Pattern": "10.0.2.*" }
      ]
    }
  ]
}
```
Messages from IPs in `10.0.1.*` range go to "Production Network" mailbox, messages from `10.0.2.*` go to "Staging Network" mailbox.

**Combine Source, Header, and Recipient Filters:**
```json
{
  "Mailboxes": [
    {
      "Name": "Critical-Legacy-Sales",
      "Recipients": "*@sales.com",
      "SourceFilters": [
        { "Pattern": "legacy-stack.dev.example.org" }
      ],
      "HeaderFilters": [
        { "Header": "X-Priority", "Pattern": "high" }
      ]
    }
  ]
}
```
Only messages from `legacy-stack.dev.example.org` to `@sales.com` with `X-Priority: high` header.

## Authenticated User Routing

The `AuthenticatedUsers` property enables routing messages based on who sent them (the authenticated user), rather than just the recipient address. This is useful when multiple applications share the same SMTP credentials but need different routing.

> **Credential limitation:** authenticated-user routing (AuthenticatedUsers and the legacy DeliverMessagesToUsersDefaultMailbox) currently inspects only password-based SMTP credentials (PLAIN/LOGIN/CRAM-MD5). OAuth2/XOAUTH2-authenticated sessions do not match these rules; use recipient/header/source filters for OAuth2 traffic.

### Setup Users

First, configure users with their default mailboxes:

```json
{
  "ServerOptions": {
    "Users": [
      {
        "Username": "USOSapi",
        "Password": "secret",
        "DefaultMailbox": "USOSapi"
      },
      {
        "Username": "alice",
        "Password": "secret",
        "DefaultMailbox": "TeamMailbox"
      }
    ]
  }
}
```

### Example: Simple Authenticated User Routing

Route messages from specific authenticated users to their mailboxes:

```json
{
  "Mailboxes": [
    {
      "Name": "USOSapi",
      "Recipients": "*",
      "AuthenticatedUsers": ["USOSapi"]
    },
    {
      "Name": "TeamMailbox",
      "Recipients": "*",
      "AuthenticatedUsers": ["alice", "bob"]
    }
  ]
}
```

- Messages from user `USOSapi` → `USOSapi` mailbox
- Messages from users `alice` or `bob` → `TeamMailbox` mailbox  
- Messages from non-authenticated users → `Default` mailbox

### Example: Authenticated Users with Header-Based Override

This solves the common use case where multiple applications share SMTP credentials but need different routing based on custom headers:

```json
{
  "Mailboxes": [
    {
      "Name": "SRS",
      "Recipients": "*",
      "HeaderFilters": [
        { "Header": "X-Application", "Pattern": "srs" }
      ]
    },
    {
      "Name": "USOSapi",
      "Recipients": "*",
      "AuthenticatedUsers": ["USOSapi"]
    }
  ]
}
```

With user `USOSapi` configured with `DefaultMailbox: "USOSapi"`:
- Messages **with** `X-Application: srs` header → **SRS** mailbox (even from authenticated user `USOSapi`)
- Messages from `USOSapi` **without** that header → **USOSapi** mailbox
- Messages from non-authenticated users → **Default** mailbox

**Order matters!** Place specific routing rules (header filters, recipient patterns) before the `AuthenticatedUsers` rule to give them priority.

### Example: Same Mailbox with Multiple Rules

Mailboxes can appear multiple times with different filter combinations:

```json
{
  "Mailboxes": [
    {
      "Name": "TeamMailbox",
      "Recipients": "*@team.com",
      "AuthenticatedUsers": ["alice", "bob"]
    },
    {
      "Name": "TeamMailbox",
      "Recipients": "*",
      "HeaderFilters": [
        { "Header": "X-Team", "Pattern": "alpha" }
      ]
    }
  ]
}
```

This routes messages to `TeamMailbox` from multiple sources while maintaining a single mailbox instance:
- Messages from `alice` or `bob` to `@team.com` addresses
- Messages from anyone with `X-Team: alpha` header

## Important Notes

1. **No Message Duplication**: Due to "first match wins" logic, each recipient goes to exactly one mailbox

2. **Case Sensitivity**: All pattern matching (recipients, headers, source, and authenticated users) is case-insensitive

3. **Multiple Recipients**: When an email has multiple recipients, each recipient is processed independently and may go to different mailboxes

4. **Authenticated Users (DEPRECATED)**: `DeliverMessagesToUsersDefaultMailbox` is deprecated and defaults to **`true`**. While it is true, authenticated password-based SMTP users are routed directly to their `DefaultMailbox`, bypassing ALL mailbox filters/rules above. Set `"DeliverMessagesToUsersDefaultMailbox": false` to use the `AuthenticatedUsers` mailbox filter examples shown on this page. Only password-based SMTP authentication credentials (PLAIN/LOGIN/CRAM-MD5) participate in this legacy mapping; OAuth2/XOAUTH2 sessions do not.

5. **Performance**: Wildcard patterns are generally faster than regular expressions for simple matching

6. **Header Filter Performance**: Headers are only parsed when at least one mailbox has `HeaderFilters` configured

7. **Filter Evaluation Order**: AuthenticatedUsers → Source → Headers → Recipients (all applicable filters must match for a mailbox to be selected)

## Troubleshooting

**Messages not appearing in expected mailbox**: Verify the order of mailboxes - earlier mailboxes take precedence over later ones due to "first match wins" logic.

**Regex not working**: Ensure the pattern is surrounded by forward slashes (`/pattern/`) and test the regex with an online regex tester.

**Source filter not matching**: Check the SMTP logs to see what hostname/IP the client is using. Remember that patterns match against both hostname and IP address.
