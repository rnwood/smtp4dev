Configure your application to send SMTP mail to the host and port where smtp4dev is listening. These examples assume smtp4dev is running in Docker with ports published for host applications:

```sh
docker run --rm -p 127.0.0.1:5000:80 -p 127.0.0.1:2525:25 rnwood/smtp4dev:v3
```

For applications running on the same host, use SMTP host `127.0.0.1`, port `2525`, and API base URL `http://127.0.0.1:5000`. Applications in another container on the same Docker network should use the smtp4dev service name and its container ports (SMTP `25`, HTTP `80`) instead. The examples below use host-published ports.

## SMTP settings

| Option | Value |
|---|---|
| SMTP hostname | `127.0.0.1` from the host, or the smtp4dev service name from another container |
| SMTP port | `2525` from the host, or `25` from another container |
| SSL/TLS | Off by default. smtp4dev supports TLS when enabled in its configuration. |
| Authentication | Not required by default. If a client requires credentials, smtp4dev accepts arbitrary credentials unless that option is disabled. |

See [configuration](Configuration.md) to enable SMTP authentication or TLS.

## Laravel / PHP

Set the mail transport in Laravel's `.env`:

```dotenv
MAIL_MAILER=smtp
MAIL_HOST=127.0.0.1
MAIL_PORT=2525
MAIL_USERNAME=
MAIL_PASSWORD=
MAIL_ENCRYPTION=
MAIL_SCHEME=null
MAIL_FROM_ADDRESS="dev@example.test"
MAIL_FROM_NAME="${APP_NAME}"
```

A feature test can send a message and poll smtp4dev's API:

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
        $response = Http::get('http://127.0.0.1:5000/api/messages', [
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

## Node.js

Install Nodemailer (`npm install nodemailer`) and use this in a Node 20+ test:

```js
import assert from 'node:assert/strict';
import nodemailer from 'nodemailer';

const subject = 'Node smtp4dev smoke test';
const smtp = nodemailer.createTransport({
  host: '127.0.0.1',
  port: 2525,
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
  const url = new URL('http://127.0.0.1:5000/api/messages');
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

## Python

This standard-library test sends with SMTP and polls the API:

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

with smtplib.SMTP("127.0.0.1", 2525) as smtp:
    smtp.send_message(message)

query = urllib.parse.urlencode({
    "searchTerms": subject,
    "mailboxName": "Default",
    "pageSize": 10,
})
for _ in range(20):
    with urllib.request.urlopen(f"http://127.0.0.1:5000/api/messages?{query}") as response:
        results = json.load(response)["results"]
    if any(item["subject"] == subject for item in results):
        break
    time.sleep(0.25)
else:
    raise AssertionError("smtp4dev did not receive the test message")
```

## Read mail over IMAP

smtp4dev also exposes an IMAP inbox for use with real mail clients and test libraries. The default IMAP port is `143`; see [configuration](Configuration.md) if you have changed the listener or authentication settings.

## API

The REST API is documented in the running instance at `http://127.0.0.1:5000/api`. The message-list endpoint returns a paginated object whose message summaries are in `results`; full details and raw RFC 822 content are available from `/api/messages/{id}` and `/api/messages/{id}/raw`. See the [API guide](API.md).
