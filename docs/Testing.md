# Using smtp4dev in Automated Tests

This guide shows how to run smtp4dev for automated tests, read captured messages through the REST API or stdout, use SignalR notifications, and use Testcontainers. For the complete endpoint list and response fields, see the [REST API Reference](API.md) and [Configuration Reference](Configuration-Reference.md).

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

The simplest reliable approach is to start smtp4dev as a process, wait until `GET /api/Version` returns `200`, run the test, then terminate the process. For Docker/Testcontainers examples see [Testcontainers](#testcontainers-examples).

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

## Testcontainers examples

Testcontainers starts `rnwood/smtp4dev:v3` in Docker. Publish the web port and the SMTP port; the examples poll the API for up to a few seconds. Remember to delete messages with `DELETE /api/Messages/*` between tests.

### .NET Testcontainers

Install the `Testcontainers` NuGet package (the container builder API varies slightly between Testcontainers versions):

```xml
<PackageReference Include="Testcontainers" Version="4.*" />
```

```csharp
using DotNet.Testcontainers.Builders;
using DotNet.Testcontainers.Containers;
using System.Linq;
using System.Net.Http.Json;
using System.Text.Json;
using Xunit;

public class SmtpTestcontainersTests : IAsyncLifetime
{
    private IContainer smtp4dev = null!;
    private HttpClient http = null!;
    private string baseUrl = null!;
    private int smtpPort;

    private sealed record PagedResult<T>(T[] Results);
    private sealed record MessageSummary(string Subject);

    public async Task InitializeAsync()
    {
        smtp4dev = new ContainerBuilder()
            .WithImage("rnwood/smtp4dev:v3")
            .WithPortBinding(80, true)
            .WithPortBinding(25, true)
            .WithEnvironment("ServerOptions__Urls", "http://*:80")
            .WithWaitStrategy(Wait.ForUnixContainer().UntilHttpRequestIsSucceeded(r => r.ForPort(80)))
            .Build();

        await smtp4dev.StartAsync();
        baseUrl = $"http://localhost:{smtp4dev.GetMappedPublicPort(80)}";
        smtpPort = smtp4dev.GetMappedPublicPort(25);
        http = new HttpClient { BaseAddress = new Uri(baseUrl) };
    }

    [Fact]
    public async Task CapturesEmail()
    {
        await http.DeleteAsync("/api/Messages/*");
        using var smtp = new System.Net.Mail.SmtpClient("localhost", smtpPort);
        await smtp.SendMailAsync(new System.Net.Mail.MailMessage(
            "test@example.com", "recipient@example.com", "Test Subject", "Test Body"));

        var options = new JsonSerializerOptions { PropertyNameCaseInsensitive = true };
        PagedResult<MessageSummary>? page = null;
        for (var i = 0; i < 25; i++)
        {
            page = await http.GetFromJsonAsync<PagedResult<MessageSummary>>(
                "/api/Messages?pageSize=50", options);
            if (page?.Results.Any(m => m.Subject == "Test Subject") == true) break;
            await Task.Delay(200);
        }
        Assert.Contains(page!.Results, m => m.Subject == "Test Subject");
    }

    public async Task DisposeAsync()
    {
        http?.Dispose();
        if (smtp4dev != null) await smtp4dev.DisposeAsync();
    }
}
```

If your Testcontainers version uses the v3 API, keep `using Testcontainers.Containers;` and `new ContainerBuilder().WithImage(...)...` instead; the container image, environment variable and HTTP assertion are unchanged.

### Java Testcontainers

With JUnit 5, `org.testcontainers:testcontainers` and Jakarta Mail:

```java
import org.testcontainers.containers.GenericContainer;
import org.testcontainers.containers.wait.strategy.Wait;
import java.net.URI;
import java.net.http.*;
import java.time.Duration;

var smtp4dev = new GenericContainer<>("rnwood/smtp4dev:v3")
    .withExposedPorts(80, 25)
    .withEnv("ServerOptions__Urls", "http://*:80")
    .waitingFor(Wait.forHttp("/api/Version").forPort(80).withStartupTimeout(Duration.ofSeconds(30)));
smtp4dev.start();
String baseUrl = "http://localhost:" + smtp4dev.getMappedPort(80);
int smtpPort = smtp4dev.getMappedPort(25);

// Send mail using JavaMail/your SMTP code to localhost:smtpPort.
// Poll GET /api/Messages?pageSize=50 and read the "results" JSON array.
// Clear with DELETE /api/Messages/*
smtp4dev.stop();
```

### Python Testcontainers

```python
from testcontainers.generic import GenericContainer
import requests

smtp4dev = GenericContainer("rnwood/smtp4dev:v3").with_exposed_ports(80, 25)
smtp4dev.with_env("ServerOptions__Urls", "http://*:80")
smtp4dev.start()
try:
    base_url = f"http://localhost:{smtp4dev.get_exposed_port(80)}"
    smtp_port = smtp4dev.get_exposed_port(25)
    requests.delete(f"{base_url}/api/Messages/*", timeout=5)
    # Send mail with smtplib to localhost:smtp_port, then:
    messages = requests.get(f"{base_url}/api/Messages?pageSize=50", timeout=5).json()["results"]
    assert any(m["subject"] == "Test Subject" for m in messages)
finally:
    smtp4dev.stop()
```

### Go Testcontainers

```go
package tests

import (
    "context"
    "fmt"
    "io"
    "net/http"
    "testing"
    "time"

    "github.com/testcontainers/testcontainers-go"
    "github.com/testcontainers/testcontainers-go/wait"
)

func TestSmtp4dev(t *testing.T) {
    ctx := context.Background()
    c, err := testcontainers.GenericContainer(ctx, testcontainers.GenericContainerRequest{
        ContainerRequest: testcontainers.ContainerRequest{
            Image:        "rnwood/smtp4dev:v3",
            ExposedPorts: []string{"80/tcp", "25/tcp"},
            Env:          map[string]string{"ServerOptions__Urls": "http://*:80"},
            WaitingFor:   wait.ForHTTP("/api/Version").WithPort("80/tcp").WithStartupTimeout(30 * time.Second),
        },
        Started: true,
    })
    if err != nil {
        t.Fatal(err)
    }
    defer c.Terminate(ctx)

    webPort, err := c.MappedPort(ctx, "80")
    if err != nil {
        t.Fatal(err)
    }
    smtpPort, err := c.MappedPort(ctx, "25")
    if err != nil {
        t.Fatal(err)
    }
    baseURL := fmt.Sprintf("http://localhost:%s", webPort.Port())
    smtpAddress := fmt.Sprintf("localhost:%s", smtpPort.Port())

    // Send an email to smtpAddress using net/smtp or your SMTP client.
    // Then poll:
    resp, err := http.Get(baseURL + "/api/Messages?pageSize=50")
    if err != nil {
        t.Fatal(err)
    }
    defer resp.Body.Close()
    body, _ := io.ReadAll(resp.Body)
    t.Logf("smtp4dev API response: %s", body)
}
```

## Capturing raw messages via stdout (`--delivertostdout`)

For CI and short-lived tests you can have smtp4dev write raw message bytes to stdout and exit after a set number of messages. Use **empty** IMAP/POP3 ports to disable those listeners.

```bash
smtp4dev --delivertostdout="*" --exitafter=3 --smtpport=2525 --imapport="" --pop3port="" > captured-emails.txt 2> logs.txt
```

- `--delivertostdout="*"` captures all mailboxes; `--delivertostdout="Sales,Support"` captures only named mailboxes (case-insensitive).
- `--exitafter=N` exits after `N` messages have been written to stdout (only messages matching `DeliverToStdout` count).
- When the flag is supplied on the command line, smtp4dev redirects console diagnostics/logs to stderr. If you enable `DeliverToStdout` only via `appsettings.json` or environment variables, log output may still appear on stdout; use the CLI flag for clean capture.
- The format is:

```text
--- BEGIN SMTP4DEV MESSAGE ---
<raw message bytes>
--- END SMTP4DEV MESSAGE ---
```

Binary/8-bit content is preserved between the delimiters. Message blocks are separated by a newline. Parse bytes, not decoded text, if messages may contain binary attachments. Example Node.js parser:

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

> For fully binary-safe stdout capture, use a binary parser like the one above or parse in Python with `bytes` rather than line-based text splitting.

## Direct SMTP Server component usage (.NET)

Advanced .NET tests can host `Rnwood.SmtpServer` directly without the smtp4dev web dashboard or database.

Install the package:

```bash
dotnet add package Rnwood.SmtpServer
```

Basic usage with xUnit:

```csharp
using System.Collections.Concurrent;
using System.Security.Authentication;
using System.Threading.Tasks;
using MailKit.Net.Smtp;
using MimeKit;
using Rnwood.SmtpServer;
using Xunit;

public class DirectSmtpServerTests : IDisposable
{
    private readonly SmtpServer smtpServer;
    private readonly ConcurrentBag<IMessage> received = new();

    public DirectSmtpServerTests()
    {
        var options = new ServerOptions(
            allowRemoteConnections: false,
            enableIpV6: false,
            domainName: "localhost",
            portNumber: 0, // assign an ephemeral port automatically
            requireAuthentication: false,
            nonSecureAuthMechanismIds: System.Array.Empty<string>(),
            secureAuthMechanismNamesIds: System.Array.Empty<string>(),
            implcitTlsCertificate: null,
            startTlsCertificate: null,
            sslProtocols: SslProtocols.None,
            tlsCipherSuites: null,
            maxMessageSize: null);

        smtpServer = new SmtpServer(options);
        smtpServer.MessageReceivedEventHandler += (_, args) =>
        {
            received.Add(args.Message);
            return Task.CompletedTask;
        };
        smtpServer.Start();
    }

    [Fact]
    public async Task ReceivesMessage()
    {
        var port = smtpServer.ListeningEndpoints[0].Port;
        var message = new MimeMessage();
        message.From.Add(MailboxAddress.Parse("sender@example.com"));
        message.To.Add(MailboxAddress.Parse("recipient@example.com"));
        message.Subject = "Direct SMTP";
        message.Body = new TextPart("plain") { Text = "Hello" };

        using (var client = new SmtpClient())
        {
            await client.ConnectAsync("localhost", port, MailKit.Security.SecureSocketOptions.None);
            await client.SendAsync(message);
            await client.DisconnectAsync(true);
        }

        var receivedMessage = Assert.Single(received);
        Assert.Equal("sender@example.com", receivedMessage.From);
        using var stream = await receivedMessage.GetData();
        var parsed = await MimeMessage.LoadAsync(stream);
        Assert.Equal("Direct SMTP", parsed.Subject);
    }

    public void Dispose()
    {
        smtpServer.Stop();
        smtpServer.Dispose();
    }
}
```

`ServerOptions` constructor parameter names in the installed `Rnwood.SmtpServer` version can differ slightly; inspect with `dotnet add package Rnwood.SmtpServer` and IntelliSense if upgrading. `IMessage.GetData()` returns `Task<Stream>`; read it into a `MimeMessage` or copy to a buffer as needed.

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
