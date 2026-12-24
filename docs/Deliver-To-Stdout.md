# Deliver to Stdout

smtp4dev can write raw message content to stdout for CI pipelines, automated tests and integration with other tools. Combine it with `--exitafter` for short-lived test runs.

## Configuration options

### DeliverToStdout

Specifies which mailboxes have their messages written to stdout:

- **`*`** - all mailboxes
- **`mailbox1,mailbox2`** - only the named mailboxes (comma-separated, case-insensitive)
- **Empty string** (default) - disabled

**Command line:** `--delivertostdout="*"` or `--delivertostdout="Sales,Support"`

**Configuration file:**

```json
{
  "ServerOptions": {
    "DeliverToStdout": "*"
  }
}
```

### ExitAfterMessages

Exit after delivering a specified number of messages to stdout. Only messages matching `DeliverToStdout` are counted.

**Command line:** `--exitafter=5`

**Configuration file:**

```json
{
  "ServerOptions": {
    "ExitAfterMessages": 5
  }
}
```

## Output format

Raw message bytes are wrapped with ASCII delimiters. Binary/8-bit content and attachments are preserved between them:

```text
--- BEGIN SMTP4DEV MESSAGE ---
<raw message bytes>
--- END SMTP4DEV MESSAGE ---
```

## Logging behavior

When `--delivertostdout` is supplied on the command line, smtp4dev redirects startup diagnostics and console application logs to stderr so stdout contains only message blocks. If you enable `DeliverToStdout` only through `appsettings.json` or an environment variable, message output still works but logs may also appear on stdout — use the command-line flag (or redirect logs explicitly) for clean capture.

## Examples

Capture all messages and exit after 10:

```bash
smtp4dev --delivertostdout="*" --exitafter=10 --smtpport=2525 > messages.txt 2> logs.txt
```

Capture only Sales mailbox messages:

```bash
smtp4dev --mailbox="Sales=*sales*@*" --delivertostdout="Sales" --smtpport=2525 > sales-messages.txt
```

CI pipeline usage (empty IMAP/POP3 ports disable those listeners):

```bash
smtp4dev --delivertostdout="*" --exitafter=3 --smtpport=2525 --imapport="" --pop3port="" > captured-emails.txt 2> logs.txt &
# ... send test emails ...
# process captured-emails.txt
```

## Parsing captured output

Parse the captured stream as bytes rather than decoded text, especially when messages may contain binary attachments. Example Node.js parser:

```javascript
const fs = require("node:fs");
const data = fs.readFileSync("captured-emails.txt");
const begin = Buffer.from("--- BEGIN SMTP4DEV MESSAGE ---\n");
const end = Buffer.from("\n--- END SMTP4DEV MESSAGE ---");
const messages = [];
let offset = 0;
while (true) {
  const start = data.indexOf(begin, offset);
  if (start === -1) break;
  const contentStart = start + begin.length;
  const finish = data.indexOf(end, contentStart);
  if (finish === -1) break;
  messages.push(data.subarray(contentStart, finish));
  offset = finish + end.length;
}
console.log(`Parsed ${messages.length} raw messages`);
```

> For fully binary-safe capture, use a byte-oriented parser like the one above (or Python `bytes`) rather than line-based text splitting.
