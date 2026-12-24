using System.Globalization;
using System.Net;
using System.Net.Http.Json;
using System.Text.Json;
using Microsoft.AspNetCore.Hosting;
using Microsoft.AspNetCore.Mvc.Testing;
using Microsoft.Extensions.Configuration;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.Hosting;
using Xunit;

namespace MailDemo.Tests;

public class EmailApiTests
{
    private static readonly JsonSerializerOptions JsonOptions = new()
    {
        PropertyNameCaseInsensitive = true,
    };

    [Fact]
    public async Task Asserts_welcome_email_through_the_rest_api()
    {
        await using var smtp4dev = await Smtp4devServer.StartAsync(
            new[]
            {
                "--smtpport=2526",
                "--urls=http://127.0.0.1:5001",
                "--imapport=0",
                "--pop3port=0",
                "--db=",
                "--nousersettings",
            },
            readyPort: 2526);

        using var api = new HttpClient { BaseAddress = new Uri("http://127.0.0.1:5001") };
        await WaitForApiAsync(api);

        var clear = await api.DeleteAsync("/api/Messages/*");
        clear.EnsureSuccessStatusCode();

        using var factory = CreateFactory(2526);
        var client = factory.CreateClient();

        var response = await client.PostAsJsonAsync(
            "/welcome",
            new { name = "Grace", to = "grace@example.com" });
        Assert.Equal(HttpStatusCode.Accepted, response.StatusCode);

        MessageSummary? message = null;
        var deadline = DateTime.UtcNow.AddSeconds(10);
        while (message is null)
        {
            var list = await api.GetFromJsonAsync<MessageList>("/api/Messages?pageSize=50", JsonOptions);
            message = list?.Results.FirstOrDefault(item => item.Subject == "Welcome aboard");
            if (message is null)
            {
                Assert.True(DateTime.UtcNow < deadline, "Welcome email was not captured.");
                await Task.Delay(150);
            }
        }

        Assert.Contains("dev@example.com", message.From);
        Assert.Contains("grace@example.com", message.To);

        var raw = await api.GetStringAsync($"/api/Messages/{message.Id}/raw");
        Assert.Contains("Subject: Welcome aboard", raw);
        Assert.Contains("Hello Grace, your account is ready.", raw);

        var plain = await api.GetStringAsync($"/api/Messages/{message.Id}/plaintext");
        Assert.Contains("Hello Grace, your account is ready.", plain);
    }

    static async Task WaitForApiAsync(HttpClient api)
    {
        var deadline = DateTime.UtcNow.AddSeconds(15);
        while (true)
        {
            try
            {
                using var response = await api.GetAsync("/api/Messages?pageSize=50");
                if (response.IsSuccessStatusCode)
                {
                    return;
                }
            }
            catch (HttpRequestException)
            {
                // smtp4dev has not started listening yet.
            }

            if (DateTime.UtcNow > deadline)
            {
                throw new TimeoutException("smtp4dev API did not become ready.");
            }

            await Task.Delay(150);
        }
    }

    static WebApplicationFactory<Program> CreateFactory(int smtpPort) =>
        new WebApplicationFactory<Program>().WithWebHostBuilder(builder =>
        {
            builder.ConfigureAppConfiguration((_, config) =>
            {
                config.AddInMemoryCollection(new Dictionary<string, string?>
                {
                    ["Smtp:Host"] = "127.0.0.1",
                    ["Smtp:Port"] = smtpPort.ToString(CultureInfo.InvariantCulture),
                });
            });
        });

    sealed record MessageList(MessageSummary[] Results);

    sealed record MessageSummary(string Id, string Subject, string From, string[] To);
}
