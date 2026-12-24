# Direct SMTP Server Component (.NET)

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
