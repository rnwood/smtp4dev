# Using smtp4dev in Automated Tests

This guide shows how to run smtp4dev for automated tests, read captured messages through the REST API or stdout, use SignalR notifications, and use Testcontainers. For the complete endpoint list and response fields, see the [REST API Reference](API.md) and [Configuration Reference](Configuration-Reference.md).

## On this page

- [Running smtp4dev and using the API](#running-smtp4dev-and-using-the-api)
- [Using SignalR for real-time updates](#using-signalr-for-real-time-updates)
- [Advanced topics](#advanced-topics)
- [Best practices](#best-practices)
- [Troubleshooting](#troubleshooting)

## Running smtp4dev and using the API

### API response shape

`GET /api/Messages` returns a **paged object**, not an array:

```json
{
  "results": [
    {
      "id": "0f5b4e4a-8a6f-4f3e-9f8a-4a6e0c6f1a2b",
      "from": "test@example.com",
      "to": ["recipient@example.com"],
      "receivedDate": "2026-12-24T12:00:00Z",
      "subject": "Test Email",
      "attachmentCount": 0,
      "isUnread": true,
      "isRelayed": false,
      "deliveredTo": ["recipient@example.com"],
      "hasWarnings": false
    }
  ],
  "currentPage": 1,
  "pageSize": 50,
  "pageCount": 1,
  "rowCount": 1,
  "firstRowOnPage": 1,
  "lastRowOnPage": 1
}
```

- Default `pageSize` is **5** and default mailbox/folder is `Default`/`INBOX`. Pass `?pageSize=50` (and `mailboxName`/`folderName` if needed) when polling tests.
- Read the `results` array. JSON property names are camelCase.
- Clear messages between tests with `DELETE /api/Messages/*` — the `*` is literal. `DELETE /api/Messages` returns `405 Method Not Allowed`.
- Raw RFC822 source is `GET /api/Messages/{id}/raw`; decoded body is `/source`, `/plaintext` or `/html`.
- All examples below use `--imapport=0 --pop3port=0`, which bind ephemeral ports rather than disabling IMAP/POP3. Use `--imapport= --pop3port=` (empty values) to disable them.

### Starting smtp4dev programmatically

The simplest reliable approach is to start smtp4dev as a process, wait until `GET /api/Version` returns `200`, run the test, then terminate the process. For Docker/Testcontainers examples see [Testcontainers](Testcontainers.md).

#### .NET (xUnit)

Add `System.Net.Http.Json` and use `JsonSerializerOptions { PropertyNameCaseInsensitive = true }` or match camelCase with `JsonPropertyName` attributes:

```csharp
using System;
using System.Diagnostics;
using System.Linq;
using System.Net.Http;
using System.Net.Http.Json;
using System.Text.Json;
using System.Threading.Tasks;
using Xunit;

public class EmailIntegrationTests : IAsyncLifetime
{
    private Process smtp4devProcess = null!;
    private HttpClient httpClient = null!;
    private const string BaseUrl = "http://localhost:5000";
    private const int SmtpPort = 2525;

    private sealed record PagedResult<T>(T[] Results, int CurrentPage, int PageSize, int RowCount);
    private sealed record MessageSummary(Guid Id, string Subject, string From, string[] To);

    public async Task InitializeAsync()
    {
        smtp4devProcess = Process.Start(new ProcessStartInfo
        {
            FileName = "smtp4dev",
            Arguments = $"--urls={BaseUrl} --smtpport={SmtpPort} --imapport=0 --pop3port=0 --db= --nousersettings",
            UseShellExecute = false,
            RedirectStandardOutput = true,
            RedirectStandardError = true
        })!;

        httpClient = new HttpClient { BaseAddress = new Uri(BaseUrl) };
        for (var i = 0; i < 50; i++)
        {
            try
            {
                if ((await httpClient.GetAsync("/api/Version")).IsSuccessStatusCode) return;
            }
            catch (HttpRequestException) { }
            await Task.Delay(200);
        }
        throw new TimeoutException("smtp4dev did not start");
    }

    [Fact]
    public async Task SendEmail_ShouldAppearInAPI()
    {
        (await httpClient.DeleteAsync("/api/Messages/*")).EnsureSuccessStatusCode();

        using var smtpClient = new System.Net.Mail.SmtpClient("localhost", SmtpPort);
        await smtpClient.SendMailAsync(new System.Net.Mail.MailMessage(
            "test@example.com", "recipient@example.com", "Test Email", "This is a test email"));

        var options = new JsonSerializerOptions { PropertyNameCaseInsensitive = true };
        PagedResult<MessageSummary>? page = null;
        for (var i = 0; i < 25; i++)
        {
            page = await httpClient.GetFromJsonAsync<PagedResult<MessageSummary>>(
                "/api/Messages?pageSize=50", options);
            if (page?.Results.Any(m => m.Subject == "Test Email") == true) break;
            await Task.Delay(200);
        }

        Assert.NotNull(page);
        var message = Assert.Single(page!.Results, m => m.Subject == "Test Email");
        Assert.Equal("test@example.com", message.From);
        var raw = await httpClient.GetStringAsync($"/api/Messages/{message.Id}/raw");
        Assert.Contains("Test Email", raw);
    }

    public Task DisposeAsync()
    {
        httpClient?.Dispose();
        if (smtp4devProcess is { HasExited: false }) smtp4devProcess.Kill(entireProcessTree: true);
        smtp4devProcess?.Dispose();
        return Task.CompletedTask;
    }
}
```

The same pattern works with a published `smtp4dev.exe` or `dotnet Rnwood.Smtp4dev.dll` by changing `FileName`/`Arguments`; avoid `dotnet run` waiting for a build in timing-sensitive tests.

#### Node.js / JavaScript (Jest or Vitest)

```javascript
const { spawn } = require("node:child_process");
const axios = require("axios");
const nodemailer = require("nodemailer");

const baseUrl = "http://localhost:5000";
const smtpPort = 2525;
let smtp4devProcess;

async function waitForApi() {
  for (let i = 0; i < 50; i++) {
    try {
      await axios.get(`${baseUrl}/api/Version`);
      return;
    } catch {
      await new Promise((resolve) => setTimeout(resolve, 200));
    }
  }
  throw new Error("smtp4dev did not start");
}

beforeAll(async () => {
  smtp4devProcess = spawn("smtp4dev", [
    `--urls=${baseUrl}`,
    `--smtpport=${smtpPort}`,
    "--imapport=0",
    "--pop3port=0",
    "--db=",
    "--nousersettings"
  ]);
  await waitForApi();
});

afterAll(() => {
  smtp4devProcess?.kill();
});

test("captures sent email", async () => {
  await axios.delete(`${baseUrl}/api/Messages/*`);

  const transporter = nodemailer.createTransport({
    host: "localhost",
    port: smtpPort,
    secure: false
  });

  await transporter.sendMail({
    from: "test@example.com",
    to: "recipient@example.com",
    subject: "Test Email",
    text: "This is a test email"
  });

  let captured;
  for (let i = 0; i < 25 && !captured; i++) {
    const response = await axios.get(`${baseUrl}/api/Messages?pageSize=50`);
    captured = response.data.results.find((m) => m.subject === "Test Email");
    if (!captured) await new Promise((resolve) => setTimeout(resolve, 200));
  }

  expect(captured).toBeDefined();
  const raw = await axios.get(`${baseUrl}/api/Messages/${captured.id}/raw`);
  expect(raw.data).toContain("Test Email");
});
```

#### Python (pytest or unittest)

```python
import subprocess
import time
import requests
import smtplib
from email.mime.text import MIMEText

class EmailIntegrationTests:
    @classmethod
    def setup_class(cls):
        cls.base_url = "http://localhost:5000"
        cls.smtp_port = 2525
        cls.process = subprocess.Popen([
            "smtp4dev",
            f"--urls={cls.base_url}",
            f"--smtpport={cls.smtp_port}",
            "--imapport=0",
            "--pop3port=0",
            "--db=",
            "--nousersettings",
        ])
        for _ in range(50):
            try:
                if requests.get(f"{cls.base_url}/api/Version", timeout=1).ok:
                    return
            except requests.RequestException:
                pass
            time.sleep(0.2)
        raise RuntimeError("smtp4dev did not start")

    @classmethod
    def teardown_class(cls):
        cls.process.terminate()
        cls.process.wait(timeout=10)

    def test_send_email_appears_in_api(self):
        requests.delete(f"{self.base_url}/api/Messages/*", timeout=5).raise_for_status()

        msg = MIMEText("This is a test email")
        msg["Subject"] = "Test Email"
        msg["From"] = "test@example.com"
        msg["To"] = "recipient@example.com"
        with smtplib.SMTP("localhost", self.smtp_port) as smtp:
            smtp.send_message(msg)

        captured = None
        for _ in range(25):
            page = requests.get(f"{self.base_url}/api/Messages?pageSize=50", timeout=5).json()
            captured = next((m for m in page["results"] if m["subject"] == "Test Email"), None)
            if captured:
                break
            time.sleep(0.2)
        assert captured is not None
        raw = requests.get(f"{self.base_url}/api/Messages/{captured['id']}/raw", timeout=5).text
        assert "Test Email" in raw
```

### Authentication in tests

If `WebAuthenticationRequired=true` is enabled, pass HTTP Basic credentials on every API request, for example `httpClient.DefaultRequestHeaders.Authorization = new AuthenticationHeaderValue("Basic", Convert.ToBase64String(Encoding.UTF8.GetBytes("user:pass")))`, `axios.create({ auth: { username, password } })`, or `requests.get(url, auth=("user", "pass"))`. Add `accessTokenFactory: () => btoa("user:pass")` (Node) or `options.AccessTokenProvider = () => Task.FromResult("base64(user:pass)")` with `WithUrl(..., o => o.HttpMessageHandlerFactory = ...)` in SignalR when authentication is enabled; see your SignalR client version docs. In tests, running on localhost without web authentication is simpler.

## Using SignalR for real-time updates

The hub is at `/hubs/notifications`. Events: `messageschanged` (mailbox name argument), `folderschanged` (mailbox name), `serverchanged`, `sessionschanged`, `sessionupdated` (session GUID), `mailboxeschanged` and `serverlogreceived` (log entry).

### .NET SignalR client

Add `Microsoft.AspNetCore.SignalR.Client` and use:

```csharp
using Microsoft.AspNetCore.SignalR.Client;

var connection = new HubConnectionBuilder()
    .WithUrl("http://localhost:5000/hubs/notifications")
    .Build();

connection.On<string>("messageschanged", mailbox =>
{
    Console.WriteLine($"Messages changed in mailbox: {mailbox}");
});

connection.On("sessionschanged", () =>
{
    Console.WriteLine("SMTP sessions changed");
});

await connection.StartAsync();
// ... send email ...
await connection.DisposeAsync();
```

### JavaScript SignalR client

```javascript
const signalR = require("@microsoft/signalr");

const connection = new signalR.HubConnectionBuilder()
  .withUrl("http://localhost:5000/hubs/notifications")
  .build();

connection.on("messageschanged", (mailbox) => {
  console.log("Messages changed in mailbox:", mailbox);
});
connection.on("sessionschanged", () => {
  console.log("SMTP sessions changed");
});

await connection.start();
// ... send email ...
await connection.stop();
```

## Advanced topics

- [Testcontainers examples](Testcontainers.md) - .NET, Java, Python and Go container setups
- [Capturing raw messages via stdout](Deliver-To-Stdout.md) - `--delivertostdout` / `--exitafter` and binary-safe parsing
- [Direct SMTP Server component (.NET)](Direct-SMTP-Server.md) - embed `Rnwood.SmtpServer` without the full smtp4dev host
- [REST API reference](API.md) - complete endpoint and response documentation

## Best practices

1. **Use unique or ephemeral ports** (`--smtpport=0`, `--urls=http://127.0.0.1:0` only works with a chosen port for polling; prefer a fixed high port per test run).
2. **Wait for readiness** by polling `/api/Version` rather than sleeping a fixed time.
3. **Clear state**: use `DELETE /api/Messages/*` and `DELETE /api/Sessions/*` before tests, or start a fresh container/process per test class.
4. **Use in-memory storage in tests**: `--db=` avoids disk state, and `--nousersettings` avoids writing user configuration.
5. **Poll with `pageSize`**: `GET /api/Messages` defaults to 5 results. Poll `?pageSize=50` and check `results`.
6. **Dispose resources**: stop processes/containers and dispose `HttpClient` instances in teardown.
7. **Authentication**: if `WebAuthenticationRequired=true`, send Basic auth headers on every request and SignalR connection.

## Troubleshooting

- **Port conflicts**: change `--smtpport`, `--urls`, `--imapport` or `--pop3port`; use `--imapport= --pop3port=` to disable IMAP/POP3 when not needed.
- **Timing issues**: poll the API in a loop instead of relying on long fixed sleeps.
- **Container networking**: from the test runner use `localhost:<mapped-port>`; from another container use the Compose service name and internal port.
- **Debug logging**: `--debugsettings` prints resolved configuration values at startup; it does not change log verbosity. Adjust `Serilog:MinimumLevel` in `appsettings.json` (or configure a log sink) for verbose logs.
- **404 on bulk delete**: use `DELETE /api/Messages/*` (with asterisk) and URL-encode if needed by your HTTP client.
- **API returns an object, not an array**: read `results`; see [API response shape](#api-response-shape).

## Additional resources

- [REST API Reference](API.md)
- [Configuration Reference](Configuration-Reference.md)
- [Web Interface Guide](Web-Interface.md)
- [TLS/SSL for SMTP](TLS-SSL-for-SMTP.md)
