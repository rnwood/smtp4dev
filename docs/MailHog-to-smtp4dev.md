# MailHog to smtp4dev in 5 minutes

smtp4dev is a local SMTP test server with an inbox you can also access over IMAP. The MailHog-compatible Docker image keeps the familiar SMTP and web UI ports, so existing applications can keep sending to port `1025` and you can keep opening port `8025`.

## 1. Change the image

Keep your Compose service name, port mappings, and application SMTP settings. Change only the image:

```yaml
services:
  mailhog:
    image: rnwood/smtp4dev:mailhog
    ports:
      - "1025:1025"
      - "8025:8025"
```

The `mailhog` tag is a Linux image for amd64 and arm64. If your existing Compose file uses other MailHog settings such as `MH_STORAGE`, remove or translate them: smtp4dev uses its own settings and does not interpret MailHog environment variables. Add a volume at `/smtp4dev` if you want to persist smtp4dev's database across container recreation.

The service is still called `mailhog`, so other containers can keep using `mailhog:1025`. The web UI is at [http://localhost:8025](http://localhost:8025). The compatibility image exposes SMTP on `1025` and HTTP on `8025` inside the container. It also includes smtp4dev's REST API and MCP endpoint on the HTTP port.

> **Security:** bind ports to localhost unless other machines need access: use `127.0.0.1:1025:1025` and `127.0.0.1:8025:8025`. See [Docker security](Docker-Security.md).

## 2. Send a test message

From the Docker host, this Python smoke test sends a message and confirms it appears in the UI/API:

```python
from email.message import EmailMessage
import smtplib
import time
import urllib.parse
import urllib.request
import json

subject = "smtp4dev migration smoke test"
message = EmailMessage()
message["From"] = "sender@example.test"
message["To"] = "recipient@example.test"
message["Subject"] = subject
message.set_content("The SMTP connection is working.")

with smtplib.SMTP("127.0.0.1", 1025) as smtp:
    smtp.send_message(message)

url = "http://127.0.0.1:8025/api/messages?" + urllib.parse.urlencode({
    "searchTerms": subject,
    "mailboxName": "Default",
    "pageSize": 10,
})
for _ in range(20):
    with urllib.request.urlopen(url) as response:
        messages = json.load(response)["results"]
    if messages:
        print("Message received:", messages[0]["subject"])
        break
    time.sleep(0.25)
else:
    raise TimeoutError("smtp4dev did not receive the test message")
```

## 3. Configure common stacks

When the application runs in another Compose container, use the Compose service name (`mailhog`) as the SMTP host. When it runs on your host, use `127.0.0.1`.

### Laravel / PHP

Set the mail transport in `.env`:

```dotenv
MAIL_MAILER=smtp
MAIL_HOST=127.0.0.1
MAIL_PORT=1025
MAIL_USERNAME=
MAIL_PASSWORD=
MAIL_ENCRYPTION=
MAIL_SCHEME=null
MAIL_FROM_ADDRESS="dev@example.test"
MAIL_FROM_NAME="${APP_NAME}"
```

In a Laravel feature test, send a message and poll smtp4dev's API:

```php
use Illuminate\Support\Facades\Http;
use Illuminate\Support\Facades\Mail;

public function test_mail_is_received_by_smtp4dev(): void
{
    $subject = 'Laravel smtp4dev smoke test';
    Mail::raw('The SMTP connection is working.', function ($mail) use ($subject) {
        $mail->to('recipient@example.test')->subject($subject);
    });

    $message = null;
    for ($attempt = 0; $attempt < 20; $attempt++) {
        $response = Http::get('http://127.0.0.1:8025/api/messages', [
            'searchTerms' => $subject,
            'mailboxName' => 'Default',
            'pageSize' => 10,
        ])->throw();

        $message = collect($response->json('results', []))
            ->first(fn ($item) => $item['subject'] === $subject);
        if ($message !== null) {
            break;
        }
        usleep(250_000);
    }

    $this->assertNotNull($message);
}
```

### Node.js

Install Nodemailer (`npm install nodemailer`) and use this in a Node 20+ test:

```js
import assert from 'node:assert/strict';
import nodemailer from 'nodemailer';

const subject = 'Node smtp4dev smoke test';
const smtp = nodemailer.createTransport({
  host: '127.0.0.1',
  port: 1025,
  secure: false,
});

await smtp.sendMail({
  from: 'sender@example.test',
  to: 'recipient@example.test',
  subject,
  text: 'The SMTP connection is working.',
});

const deadline = Date.now() + 5000;
let message;
while (!message && Date.now() < deadline) {
  const url = new URL('http://127.0.0.1:8025/api/messages');
  url.searchParams.set('searchTerms', subject);
  url.searchParams.set('mailboxName', 'Default');
  url.searchParams.set('pageSize', '10');
  const response = await fetch(url);
  if (!response.ok) throw new Error(`smtp4dev API returned ${response.status}`);
  const { results } = await response.json();
  message = results.find(item => item.subject === subject);
  if (!message) await new Promise(resolve => setTimeout(resolve, 250));
}
assert.ok(message, 'smtp4dev did not receive the test message');
```

### Python

The following standard-library test sends with SMTP and polls the API:

```python
from email.message import EmailMessage
import json
import smtplib
import time
import urllib.parse
import urllib.request

subject = "Python smtp4dev smoke test"
message = EmailMessage()
message["From"] = "sender@example.test"
message["To"] = "recipient@example.test"
message["Subject"] = subject
message.set_content("The SMTP connection is working.")

with smtplib.SMTP("127.0.0.1", 1025) as smtp:
    smtp.send_message(message)

query = urllib.parse.urlencode({
    "searchTerms": subject,
    "mailboxName": "Default",
    "pageSize": 10,
})
for _ in range(20):
    with urllib.request.urlopen(f"http://127.0.0.1:8025/api/messages?{query}") as response:
        results = json.load(response)["results"]
    if any(item["subject"] == subject for item in results):
        break
    time.sleep(0.25)
else:
    raise AssertionError("smtp4dev did not receive the test message")
```

## 4. Adapt API polling

SMTP compatibility does not imply HTTP API compatibility:

- MailHog clients commonly poll `/api/v2/messages`.
- Mailpit clients commonly poll `/api/v1/messages`.
- smtp4dev exposes an OpenAPI-documented API at `/api`; list messages with `GET /api/messages?searchTerms=...&mailboxName=Default&pageSize=10`. The response is paginated and the summaries are in its `results` array.
- Fetch full details using `GET /api/messages/{id}` or raw RFC 822 content using `GET /api/messages/{id}/raw`.

The examples above poll for a subject instead of depending on either competitor's JSON shape. For the complete endpoint reference, open `/api` on the running instance or read the [API guide](API.md).

## 5. Try a real mail client or an AI agent

Use the IMAP server at port `143` to connect Thunderbird or another mail client and inspect the same inbox. See [configuring clients](Configuring-Clients.md) for the connection details. AI coding agents can use smtp4dev's read-only [MCP tools](MCP.md) to search the inbox and wait for a test message.
