using System;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Threading.Tasks;
using Microsoft.EntityFrameworkCore;
using Microsoft.Extensions.Logging.Abstractions;
using Rnwood.Smtp4dev.ApiModel;
using Rnwood.Smtp4dev.Data;
using Rnwood.Smtp4dev.DbModel;
using Rnwood.Smtp4dev.Hubs;
using Rnwood.Smtp4dev.Server;
using Rnwood.Smtp4dev.Server.Settings;
using Rnwood.Smtp4dev.Tests.DBMigrations.Helpers;
using Rnwood.Smtp4dev.Tests.TestHelpers;
using Xunit;

namespace Rnwood.Smtp4dev.Tests.Server
{
    public class MessageAnalysisTests
    {
        private static DbModel.Message CreateMessage()
        {
            string raw = "From: alice@example.com\r\n" +
                         "To: team@example.com\r\n" +
                         "Subject: Analysis test\r\n" +
                         "MIME-Version: 1.0\r\n" +
                         "Content-Type: text/html; charset=utf-8\r\n" +
                         "\r\n" +
                         "<html><body><p>Hello team,</p><p>I could of finished it earlier.</p><p><img src=\"https://example.com/image.png\"></p></body></html>";

            return new DbModel.Message
            {
                Id = Guid.NewGuid(),
                From = "alice@example.com",
                To = "team@example.com",
                Subject = "Analysis test",
                ReceivedDate = DateTime.Now,
                Data = Encoding.UTF8.GetBytes(raw),
                BodyText = "Hello team, I could of finished it earlier.",
                AnalysisStatus = AnalysisStatuses.Pending
            };
        }

        private static MessageAnalysisRunner CreateRunner(ServerOptions options)
        {
            var optionsMonitor = new TestOptionsMonitor<ServerOptions>(options);
            var rspamd = new RspamdService(optionsMonitor, NullLogger<RspamdService>.Instance);
            var harper = new HarperService(NullLogger<HarperService>.Instance);
            var htmlChecks = new ServerHtmlChecksService(NullLogger<ServerHtmlChecksService>.Instance);
            return new MessageAnalysisRunner(
                rspamd,
                harper,
                htmlChecks,
                new MimeProcessingService(),
                optionsMonitor,
                NullLogger<MessageAnalysisRunner>.Instance);
        }

        [Fact]
        public void AnalysisQueue_DeduplicatesUntilCompleted()
        {
            var queue = new MessageAnalysisQueue();
            Guid id = Guid.NewGuid();

            Assert.True(queue.Enqueue(id));
            Assert.False(queue.Enqueue(id));
            queue.MarkCompleted(id);
            Assert.True(queue.Enqueue(id));
        }

        [Fact]
        public async Task Runner_CollectsAllChecksAndBuildsRollup()
        {
            var options = new ServerOptions
            {
                SpamScoringEnabled = true,
                HtmlValidateConfig = "{ \"extends\": [ \"html-validate:recommended\" ] }"
            };
            var runner = CreateRunner(options);
            var message = CreateMessage();

            MessageAnalysisOutcome outcome = await runner.AnalyzeAsync(message);

            Assert.Equal(AnalysisStatuses.Complete, outcome.Summary.Status);
            Assert.True(outcome.Summary.WarningCount > 0);
            Assert.Contains(AnalysisCategories.Grammar, outcome.Summary.Categories.Keys);
            Assert.Contains(AnalysisCategories.Spam, outcome.Summary.Categories.Keys);
            Assert.Contains(AnalysisCategories.HtmlCompatibility, outcome.Summary.Categories.Keys);
            Assert.Contains(AnalysisCategories.HtmlValidation, outcome.Summary.Categories.Keys);
            Assert.Contains(AnalysisCategories.Mime, outcome.Summary.Categories.Keys);

            Assert.Equal(AnalysisCheckStatuses.Complete, outcome.Results.Checks.Grammar.Status);
            Assert.True(outcome.Results.Checks.Grammar.Lints.Count > 0);
            Assert.Equal(AnalysisCheckStatuses.Complete, outcome.Results.Checks.Spam.Status);
            Assert.NotNull(outcome.Results.Checks.Spam.Score);
            Assert.Equal(AnalysisCheckStatuses.Complete, outcome.Results.Checks.HtmlCompatibility.Status);
            Assert.NotEmpty(outcome.Results.Checks.HtmlCompatibility.Warnings);
            Assert.Equal(AnalysisCheckStatuses.Complete, outcome.Results.Checks.HtmlValidation.Status);
            Assert.NotNull(outcome.Results.Checks.HtmlValidation.Messages);
            Assert.Equal(JsonValueKind.Array, outcome.Results.Checks.HtmlValidation.Messages.Value.ValueKind);
            Assert.True(outcome.Results.Checks.HtmlValidation.Messages.Value.GetArrayLength() > 0);

            Assert.Contains(outcome.Results.Findings, finding => finding.Category == AnalysisCategories.Grammar);
            Assert.Contains(outcome.Results.Findings, finding => finding.Category == AnalysisCategories.HtmlCompatibility);
            Assert.Contains(outcome.Results.Findings, finding => finding.Category == AnalysisCategories.HtmlValidation);
        }

        [Fact]
        public async Task Service_PersistsAnalysisAndBuildsDetails()
        {
            var sqlite = new SqliteInMemory();
            await using var context = new Smtp4devDbContext(sqlite.ContextOptions);
            await context.Database.MigrateAsync();

            var mailbox = new Mailbox { Name = "Default" };
            context.Mailboxes.Add(mailbox);
            var message = CreateMessage();
            message.Mailbox = mailbox;
            context.Messages.Add(message);
            await context.SaveChangesAsync();

            var runner = CreateRunner(new ServerOptions
            {
                SpamScoringEnabled = true,
                HtmlValidateConfig = "{ \"extends\": [ \"html-validate:recommended\" ] }"
            });
            var service = new MessageAnalysisService(
                context,
                runner,
                new NotificationsHub(),
                NullLogger<MessageAnalysisService>.Instance);

            AnalysisSummary summary = await service.AnalyzeAndSaveAsync(message.Id);
            context.ChangeTracker.Clear();
            var saved = await context.Messages.SingleAsync(m => m.Id == message.Id);

            Assert.Equal(AnalysisStatuses.Complete, summary.Status);
            Assert.Equal(AnalysisStatuses.Complete, saved.AnalysisStatus);
            Assert.Equal(summary.WarningCount, saved.AnalysisWarningCount);
            Assert.False(string.IsNullOrWhiteSpace(saved.AnalysisSummaryJson));
            Assert.False(string.IsNullOrWhiteSpace(saved.AnalysisResultsJson));
            Assert.NotNull(saved.SpamScore);
            Assert.NotNull(saved.SpamSymbols);

            MessageAnalysisDetails details = MessageAnalysisJson.BuildDetails(saved);
            Assert.Equal(message.Id, details.MessageId);
            Assert.Equal(AnalysisStatuses.Complete, details.Status);
            Assert.Equal(summary.WarningCount, details.WarningCount);
            Assert.NotEmpty(details.Warnings);
            Assert.NotEmpty(details.Checks.Grammar.Lints);
            Assert.NotEmpty(details.Checks.HtmlCompatibility.Warnings);

            var summaryRebuilt = new MessageSummary(saved);
            Assert.Equal(AnalysisStatuses.Complete, summaryRebuilt.AnalysisStatus);
            Assert.Equal(summary.WarningCount, summaryRebuilt.WarningCount);
            Assert.NotNull(summaryRebuilt.Analysis);
        }
    }
}
