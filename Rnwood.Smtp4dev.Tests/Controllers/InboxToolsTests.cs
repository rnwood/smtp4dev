using System;
using System.Text.Json;
using System.Threading.Tasks;
using Rnwood.Smtp4dev.Server;
using Xunit;

namespace Rnwood.Smtp4dev.Tests.Controllers
{
    public class InboxToolsTests
    {
        [Fact]
        public async Task SearchInbox_returnsMatchingMessageAndBodyExcerpt()
        {
            var repository = new Rnwood.Smtp4dev.Tests.TestHelpers.TestMessagesRepository();
            var messageToAdd = new DbModel.Message
            {
                Id = Guid.NewGuid(),
                From = "sender@example.test",
                To = "recipient@example.test",
                ReceivedDate = DateTime.Now,
                Subject = "Build completed",
                BodyText = "The test run succeeded."
            };
            await repository.AddMessage(messageToAdd);

            var tools = new InboxTools(repository);
            using var result = JsonDocument.Parse(tools.SearchInbox("succeeded"));

            var message = Assert.Single(result.RootElement.EnumerateArray());
            Assert.Equal("Build completed", message.GetProperty("Subject").GetString());
            Assert.Equal("The test run succeeded.", message.GetProperty("BodyText").GetString());
        }

        [Fact]
        public async Task WaitForMessage_returnsARecentlyReceivedMatch()
        {
            var repository = new Rnwood.Smtp4dev.Tests.TestHelpers.TestMessagesRepository();
            var tools = new InboxTools(repository);
            var wait = tools.WaitForMessage("invoice", timeoutSeconds: 5);

            await Task.Delay(300);
            await repository.AddMessage(new DbModel.Message
            {
                Id = Guid.NewGuid(),
                From = "billing@example.test",
                To = "recipient@example.test",
                ReceivedDate = DateTime.Now,
                Subject = "New invoice",
                BodyText = "Invoice 42"
            });

            using var result = JsonDocument.Parse(await wait);
            Assert.False(result.RootElement.GetProperty("timedOut").GetBoolean());
            Assert.Equal("New invoice", result.RootElement.GetProperty("message").GetProperty("Subject").GetString());
        }
    }
}
