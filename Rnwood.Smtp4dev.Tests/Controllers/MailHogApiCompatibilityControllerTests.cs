using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Threading.Tasks;
using Microsoft.AspNetCore.Mvc;
using Microsoft.Extensions.Configuration;
using MimeKit;
using NSubstitute;
using Rnwood.Smtp4dev.Controllers;
using Rnwood.Smtp4dev.DbModel;
using Rnwood.Smtp4dev.Server;
using Rnwood.Smtp4dev.Server.Settings;
using Xunit;

namespace Rnwood.Smtp4dev.Tests.Controllers
{
    public class MailHogApiCompatibilityControllerTests
    {
        [Fact]
        public void GetV2Messages_returnsMailHogShapeAndPagination()
        {
            var repository = CreateRepository(
                CreateMessage("sender@example.test", "recipient@example.test", "First", "first body", DateTime.UtcNow.AddMinutes(-1)),
                CreateMessage("other@example.test", "recipient@example.test", "Second", "second body", DateTime.UtcNow));
            var controller = CreateController(repository, enabled: true);

            var result = Assert.IsType<OkObjectResult>(controller.GetV2Messages(start: 1, limit: 1));
            using var json = JsonDocument.Parse(JsonSerializer.Serialize(result.Value));
            var root = json.RootElement;
            Assert.Equal(2, root.GetProperty("total").GetInt32());
            Assert.Equal(1, root.GetProperty("count").GetInt32());
            Assert.Equal(1, root.GetProperty("start").GetInt32());

            var message = root.GetProperty("items")[0];
            Assert.Equal("First", message.GetProperty("Content").GetProperty("Headers").GetProperty("Subject")[0].GetString());
            Assert.Equal("sender", message.GetProperty("From").GetProperty("Mailbox").GetString());
            Assert.Equal("example.test", message.GetProperty("To")[0].GetProperty("Domain").GetString());
            Assert.Contains("first body", message.GetProperty("Content").GetProperty("Body").GetString());
            Assert.Contains("first body", message.GetProperty("Raw").GetProperty("Data").GetString());
        }

        [Fact]
        public void SearchV2Messages_searchesEnvelopeAddresses()
        {
            var repository = CreateRepository(
                CreateMessage("sender@example.test", "recipient@example.test", "Subject", "body", DateTime.UtcNow));
            var controller = CreateController(repository, enabled: true);

            var result = Assert.IsType<OkObjectResult>(controller.SearchV2Messages("to", "RECIPIENT@EXAMPLE.TEST"));
            using var json = JsonDocument.Parse(JsonSerializer.Serialize(result.Value));
            Assert.Equal(1, json.RootElement.GetProperty("total").GetInt32());
        }

        [Fact]
        public void SearchV2Messages_searchesMimeHeadersAndEncodedContent()
        {
            var message = CreateMessage("relay@example.test", "envelope@example.test", "Subject", "body", DateTime.UtcNow);
            message.Data = Encoding.ASCII.GetBytes(
                "From: Header <header@example.test>\r\nTo: header-recipient@example.test\r\nSubject: Subject\r\n\r\nbody =C3=BC");
            var controller = CreateController(CreateRepository(message), enabled: true);

            var fromResult = Assert.IsType<OkObjectResult>(controller.SearchV2Messages("from", "header@example.test"));
            using var fromJson = JsonDocument.Parse(JsonSerializer.Serialize(fromResult.Value));
            Assert.Equal(1, fromJson.RootElement.GetProperty("total").GetInt32());

            var envelopeFromResult = Assert.IsType<OkObjectResult>(controller.SearchV2Messages("from", "relay@example.test"));
            using var envelopeFromJson = JsonDocument.Parse(JsonSerializer.Serialize(envelopeFromResult.Value));
            Assert.Equal(1, envelopeFromJson.RootElement.GetProperty("total").GetInt32());

            var containingResult = Assert.IsType<OkObjectResult>(controller.SearchV2Messages("containing", "=C3=BC"));
            using var containingJson = JsonDocument.Parse(JsonSerializer.Serialize(containingResult.Value));
            Assert.Equal(1, containingJson.RootElement.GetProperty("total").GetInt32());
        }

        [Fact]
        public void GetV2Messages_includesRootMimeHeadersInContent()
        {
            var message = CreateMessage("sender@example.test", "recipient@example.test", "Subject", "body", DateTime.UtcNow);
            message.Data = Encoding.ASCII.GetBytes(
                "Content-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\nFrom: sender@example.test\r\nTo: recipient@example.test\r\n\r\nYm9keQ==");
            var controller = CreateController(CreateRepository(message), enabled: true);

            var result = Assert.IsType<OkObjectResult>(controller.GetV2Messages());
            using var json = JsonDocument.Parse(JsonSerializer.Serialize(result.Value));
            var headers = json.RootElement.GetProperty("items")[0]
                .GetProperty("Content")
                .GetProperty("Headers");
            Assert.Equal("text/plain; charset=utf-8", headers.GetProperty("Content-Type")[0].GetString());
            Assert.Equal("base64", headers.GetProperty("Content-Transfer-Encoding")[0].GetString());
        }

        [Fact]
        public async Task V1MessageCanBeFetchedAndDeleted()
        {
            var repository = CreateRepository(
                CreateMessage("sender@example.test", "recipient@example.test", "Subject", "body", DateTime.UtcNow));
            var controller = CreateController(repository, enabled: true);
            var messageId = repository.GetAllMessages().Single().Id;

            var result = Assert.IsType<OkObjectResult>(controller.GetV1Message(messageId));
            using var json = JsonDocument.Parse(JsonSerializer.Serialize(result.Value));
            Assert.Equal(messageId.ToString(), json.RootElement.GetProperty("ID").GetString());

            Assert.IsType<OkResult>(await controller.DeleteV1Message(messageId));
            Assert.Empty(repository.GetAllMessages());
        }

        [Fact]
        public async Task DeleteV1Messages_onlyDeletesInboxMessages()
        {
            var inboxMessage = CreateMessage("sender@example.test", "recipient@example.test", "Inbox", "body", DateTime.UtcNow);
            var sentMessage = CreateMessage("sender@example.test", "recipient@example.test", "Sent", "body", DateTime.UtcNow, MailboxFolder.SENT);
            var repository = CreateRepository(inboxMessage, sentMessage);
            var controller = CreateController(repository, enabled: true);

            var result = await controller.DeleteV1Messages();

            Assert.IsType<OkResult>(result);
            Assert.Equal(new[] { sentMessage.Id }, repository.GetAllMessages().Select(message => message.Id));
        }

        [Fact]
        public void ReleaseV1Message_relaysUsingMailHogRequestSettings()
        {
            var message = CreateMessage("sender@example.test", "recipient@example.test", "Subject", "body", DateTime.UtcNow);
            var repository = CreateRepository(message);
            var server = Substitute.For<ISmtp4devServer>();
            server.TryRelayMessage(Arg.Any<Message>(), Arg.Any<MailboxAddress[]>(), Arg.Any<RelayOptions>())
                .Returns(new RelayResult());
            var controller = CreateController(repository, enabled: true, server);

            var result = controller.ReleaseV1Message(message.Id, new MailHogReleaseRequest
            {
                Host = "smtp.example.test",
                Port = 587,
                Email = "release@example.test"
            });

            Assert.IsType<OkResult>(result);
            server.Received(1).TryRelayMessage(
                Arg.Is<Message>(candidate => candidate.Id == message.Id),
                Arg.Is<MailboxAddress[]>(recipients => recipients.Length == 1 && recipients[0].Address == "release@example.test"),
                Arg.Is<RelayOptions>(options => options.SmtpServer == "smtp.example.test" && options.SmtpPort == 587));
        }

        [Fact]
        public void ReleaseV1Message_usesNamedOutgoingSmtpEnvironmentConfiguration()
        {
            var message = CreateMessage("sender@example.test", "recipient@example.test", "Subject", "body", DateTime.UtcNow);
            var repository = CreateRepository(message);
            var server = Substitute.For<ISmtp4devServer>();
            server.TryRelayMessage(Arg.Any<Message>(), Arg.Any<MailboxAddress[]>(), Arg.Any<RelayOptions>())
                .Returns(new RelayResult());
            var configPath = System.IO.Path.GetTempFileName();

            try
            {
                System.IO.File.WriteAllText(configPath,
                    "{\"server\":{\"name\":\"mailhog\",\"host\":\"smtp.example.test\",\"port\":\"587\",\"email\":\"release@example.test\",\"username\":\"user\",\"password\":\"secret\",\"mechanism\":\"PLAIN\"}}");
                var controller = CreateController(repository, enabled: true, server, configPath);

                var result = controller.ReleaseV1Message(message.Id, new MailHogReleaseRequest { Name = "MailHog" });

                Assert.IsType<OkResult>(result);
                server.Received(1).TryRelayMessage(
                    Arg.Any<Message>(),
                    Arg.Is<MailboxAddress[]>(recipients => recipients.Length == 1 && recipients[0].Address == "release@example.test"),
                    Arg.Is<RelayOptions>(options =>
                        options.SmtpServer == "smtp.example.test" &&
                        options.SmtpPort == 587 &&
                        options.Login == "user" &&
                        options.Password == "secret" &&
                        options.AuthenticationMechanism == "PLAIN"));
            }
            finally
            {
                System.IO.File.Delete(configPath);
            }
        }

        [Fact]
        public void CompatibilityEndpointsAreNotFoundWhenDisabled()
        {
            var controller = CreateController(CreateRepository(), enabled: false);

            Assert.IsType<NotFoundResult>(controller.GetV2Messages());
        }

        private static MailHogApiCompatibilityController CreateController(
            Rnwood.Smtp4dev.Tests.TestHelpers.TestMessagesRepository repository,
            bool enabled,
            ISmtp4devServer server = null,
            string outgoingSmtpPath = null)
        {
            var settings = new Dictionary<string, string>
            {
                ["SMTP4DEV_MAILHOG_API_COMPATIBILITY"] = enabled.ToString()
            };
            if (outgoingSmtpPath != null)
            {
                settings["MH_OUTGOING_SMTP"] = outgoingSmtpPath;
            }

            var configuration = new ConfigurationBuilder()
                .AddInMemoryCollection(settings)
                .Build();
            return new MailHogApiCompatibilityController(repository, server ?? Substitute.For<ISmtp4devServer>(), configuration);
        }

        private static Rnwood.Smtp4dev.Tests.TestHelpers.TestMessagesRepository CreateRepository(params Message[] messages)
        {
            var repository = new Rnwood.Smtp4dev.Tests.TestHelpers.TestMessagesRepository();
            foreach (var message in messages)
            {
                repository.AddMessage(message);
            }

            return repository;
        }

        private static Message CreateMessage(
            string from,
            string to,
            string subject,
            string body,
            DateTime receivedDate,
            string folderName = MailboxFolder.INBOX)
        {
            var mailbox = new Mailbox { Name = MailboxOptions.DEFAULTNAME };
            var folder = new MailboxFolder { Name = folderName, Mailbox = mailbox };
            var raw = $"From: {from}\r\nTo: {to}\r\nSubject: {subject}\r\n\r\n{body}";
            return new Message
            {
                Id = Guid.NewGuid(),
                From = from,
                To = to,
                Subject = subject,
                ReceivedDate = receivedDate,
                Data = Encoding.ASCII.GetBytes(raw),
                Mailbox = mailbox,
                MailboxFolder = folder,
                BodyText = body
            };
        }
    }
}
