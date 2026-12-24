using System.Globalization;
using System.Net;
using System.Net.Http.Json;
using Microsoft.AspNetCore.Hosting;
using Microsoft.AspNetCore.Mvc.Testing;
using Microsoft.Extensions.Configuration;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.Extensions.Hosting;
using Xunit;

namespace MailDemo.Tests;

public class EmailCliTests
{
    private const string Begin = "--- BEGIN SMTP4DEV MESSAGE ---";
    private const string End = "--- END SMTP4DEV MESSAGE ---";

    [Fact]
    public async Task Captures_welcome_email_from_cli_stdout()
    {
        await using var smtp4dev = await Smtp4devServer.StartAsync(
            new[]
            {
                "--delivertostdout=*",
                "--exitafter=1",
                "--smtpport=2525",
                "--imapport=0",
                "--pop3port=0",
                "--db=",
                "--nousersettings",
                "--urls=http://127.0.0.1:0",
            },
            readyPort: 2525);

        using var factory = CreateFactory(2525);
        var client = factory.CreateClient();

        var response = await client.PostAsJsonAsync(
            "/welcome",
            new { name = "Ada", to = "ada@example.com" });

        Assert.Equal(HttpStatusCode.Accepted, response.StatusCode);

        var stdout = await smtp4dev.WaitForStdoutAsync(TimeSpan.FromSeconds(15));
        var begin = stdout.IndexOf(Begin, StringComparison.Ordinal);
        var end = stdout.IndexOf(End, StringComparison.Ordinal);
        Assert.True(begin >= 0 && end > begin, "smtp4dev marker lines were not found on stdout.");

        var raw = stdout[(begin + Begin.Length)..end].Trim();
        Assert.Contains("To: ada@example.com", raw);
        Assert.Contains("Subject: Welcome aboard", raw);
        Assert.Contains("Hello Ada, your account is ready.", raw);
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
}
