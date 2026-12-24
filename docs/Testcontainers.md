# Testcontainers Examples

Testcontainers starts `rnwood/smtp4dev:v3` in Docker. Publish the web port and the SMTP port; the examples poll the API for up to a few seconds. Remember to delete messages with `DELETE /api/Messages/*` between tests.

## .NET Testcontainers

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

## Java Testcontainers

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

## Python Testcontainers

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

## Go Testcontainers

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
