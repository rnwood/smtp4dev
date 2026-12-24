using MailKit.Net.Smtp;
using MailKit.Security;
using MimeKit;

var builder = WebApplication.CreateBuilder(args);
var app = builder.Build();

app.MapPost("/welcome", async (WelcomeRequest request, IConfiguration config) =>
{
    var message = new MimeMessage();
    message.From.Add(MailboxAddress.Parse("dev@example.com"));
    message.To.Add(MailboxAddress.Parse(request.To ?? "user@example.com"));
    message.Subject = "Welcome aboard";
    message.Body = new TextPart("plain")
    {
        Text = $"Hello {request.Name ?? "friend"}, your account is ready."
    };

    var host = config["Smtp:Host"] ?? "127.0.0.1";
    var port = int.Parse(config["Smtp:Port"] ?? "2525");

    using var client = new SmtpClient();
    await client.ConnectAsync(host, port, SecureSocketOptions.None);
    await client.SendAsync(message);
    await client.DisconnectAsync(true);

    return Results.Accepted(value: new { queued = true });
});

app.Run();

public record WelcomeRequest(string? Name, string? To);

public partial class Program;
