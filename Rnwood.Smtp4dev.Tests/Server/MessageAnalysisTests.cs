using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.AspNetCore.Mvc;
using Microsoft.EntityFrameworkCore;
using Microsoft.Extensions.Logging.Abstractions;
using Rnwood.Smtp4dev.ApiModel;
using Rnwood.Smtp4dev.Controllers;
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

        private sealed class ThrowingRunner : MessageAnalysisRunner
        {
            public ThrowingRunner() : base(null, null, null, null, null, NullLogger<MessageAnalysisRunner>.Instance)
            {
            }

            public override Task<MessageAnalysisOutcome> AnalyzeAsync(DbModel.Message message, CancellationToken cancellationToken = default)
            {
                return Task.FromException<MessageAnalysisOutcome>(new InvalidOperationException("boom"));
            }
        }

        private sealed class RecordingHub : NotificationsHub
        {
            public List<(Guid MessageId, string Mailbox, AnalysisSummary Summary)> Calls { get; } = new();

            public override Task OnMessageAnalysisChanged(Guid messageId, string mailbox, object analysis)
            {
                Calls.Add((messageId, mailbox, (AnalysisSummary)analysis));
                return Task.CompletedTask;
            }
        }

        [Fact]
        public void AnalysisQueue_DeduplicatesAndSchedulesForcedRerun()
        {
            var queue = new MessageAnalysisQueue();
            Guid id = Guid.NewGuid();

            Assert.True(queue.Enqueue(id));
            Assert.False(queue.Enqueue(id));
            Assert.True(queue.Enqueue(id, forceRerun: true));
            Assert.True(queue.MarkCompleted(id));
            Assert.False(queue.MarkCompleted(id));
            Assert.True(queue.Enqueue(id));
        }

        [Fact]
        public async Task AnalysisQueue_ConcurrentCompletionAndForcedRerunDoesNotLoseMessage()
        {
            var queue = new MessageAnalysisQueue();
            for (int i = 0; i < 500; i++)
            {
                Guid id = Guid.NewGuid();
                Assert.True(queue.Enqueue(id));

                Task<bool> completion = Task.Run(() => queue.MarkCompleted(id));
                Task<bool> requeue = Task.Run(() => queue.Enqueue(id, forceRerun: true));
                await Task.WhenAll(completion, requeue);

                // The message must still be tracked as pending or scheduled for a rerun.
                Assert.False(queue.Enqueue(id));
                while (queue.MarkCompleted(id))
                {
                }
            }
        }

        [Fact]
        public void ApplySpamFields_ClearsStaleValuesWhenSpamCheckNotComplete()
        {
            foreach (string status in new[]
                     {
                         AnalysisCheckStatuses.Disabled,
                         AnalysisCheckStatuses.Skipped,
                         AnalysisCheckStatuses.Failed
                     })
            {
                var message = new DbModel.Message
                {
                    SpamScore = 8.5,
                    SpamThreshold = 6.0,
                    SpamIsSpam = true,
                    SpamAction = "add header",
                    SpamRules = "[\"RULE\"]",
                    SpamSymbols = "[{\"name\":\"RULE\",\"score\":8.5}]",
                    SpamThresholds = "{\"add header\":6.0}"
                };

                MessageAnalysisService.ApplySpamFields(message, new SpamAnalysisCheck { Status = status });

                Assert.Null(message.SpamScore);
                Assert.Null(message.SpamThreshold);
                Assert.Null(message.SpamIsSpam);
                Assert.Null(message.SpamAction);
                Assert.Null(message.SpamRules);
                Assert.Null(message.SpamSymbols);
                Assert.Null(message.SpamThresholds);
            }
        }

        [Fact]
        public void BuildSummary_CountsWarningsAndExcludesNonSpamAndDisabledChecks()
        {
            var emptyMessages = JsonDocument.Parse("[]").RootElement.Clone();
            var checks = new MessageAnalysisChecks
            {
                Mime = new MimeAnalysisCheck
                {
                    Status = AnalysisCheckStatuses.Complete,
                    Warnings = { new MessageWarning { Details = "MIME warning" } }
                },
                Spam = new SpamAnalysisCheck
                {
                    Status = AnalysisCheckStatuses.Complete,
                    IsSpam = false,
                    Score = 0.3,
                    Threshold = 6.0,
                    Action = "no action",
                    Rules = new[] { "MIME_UNKNOWN" }
                },
                Grammar = new GrammarAnalysisCheck
                {
                    Status = AnalysisCheckStatuses.Complete,
                    Lints =
                    {
                        new HarperLint { Kind = "Word Choice", Message = "Use have rather than of here.", ProblemText = "could of" },
                        new HarperLint { Kind = "Grammar", Message = "Did you mean they're?", ProblemText = "Their" }
                    }
                },
                HtmlCompatibility = new HtmlCompatibilityAnalysisCheck
                {
                    Status = AnalysisCheckStatuses.Complete,
                    Warnings =
                    {
                        new HtmlCompatibilityWarning
                        {
                            Message = "`<body> element` is partially supported",
                            Feature = "<body> element",
                            Type = "partially supported",
                            IsError = false
                        }
                    }
                },
                HtmlValidation = new HtmlValidationAnalysisCheck
                {
                    Status = AnalysisCheckStatuses.Disabled,
                    Messages = emptyMessages
                }
            };

            AnalysisSummary summary = MessageAnalysisRunner.BuildSummary(checks);

            Assert.Equal(4, summary.WarningCount);
            Assert.Equal(1, summary.Categories[AnalysisCategories.Mime].Count);
            Assert.Equal(0, summary.Categories[AnalysisCategories.Spam].Count);
            Assert.Contains("not spam", summary.Categories[AnalysisCategories.Spam].Summary);
            Assert.Contains(summary.Categories[AnalysisCategories.Spam].Details, detail => detail.Contains("MIME_UNKNOWN"));
            Assert.Equal(2, summary.Categories[AnalysisCategories.Grammar].Count);
            Assert.Contains("could of", summary.Categories[AnalysisCategories.Grammar].Details.First());
            Assert.Equal(1, summary.Categories[AnalysisCategories.HtmlCompatibility].Count);
            Assert.Equal(0, summary.Categories[AnalysisCategories.HtmlValidation].Count);
            Assert.Equal(AnalysisStatuses.Complete, summary.Status);
        }

        [Fact]
        public void BuildSummary_CountsFailedChecksAndExcludesSkippedOrDisabledChecks()
        {
            var emptyMessages = JsonDocument.Parse("[]").RootElement.Clone();
            var checks = new MessageAnalysisChecks
            {
                Mime = new MimeAnalysisCheck { Status = AnalysisCheckStatuses.Complete },
                Spam = new SpamAnalysisCheck { Status = AnalysisCheckStatuses.Failed },
                Grammar = new GrammarAnalysisCheck { Status = AnalysisCheckStatuses.Failed },
                HtmlCompatibility = new HtmlCompatibilityAnalysisCheck { Status = AnalysisCheckStatuses.Skipped },
                HtmlValidation = new HtmlValidationAnalysisCheck { Status = AnalysisCheckStatuses.Disabled, Messages = emptyMessages }
            };

            AnalysisSummary summary = MessageAnalysisRunner.BuildSummary(checks);

            Assert.Equal(2, summary.WarningCount);
            Assert.Equal(1, summary.Categories[AnalysisCategories.Spam].Count);
            Assert.Equal(1, summary.Categories[AnalysisCategories.Grammar].Count);
            Assert.Equal(0, summary.Categories[AnalysisCategories.HtmlCompatibility].Count);
            Assert.Equal(0, summary.Categories[AnalysisCategories.HtmlValidation].Count);
            Assert.Contains("failed", summary.Categories[AnalysisCategories.Grammar].Details.Last(), StringComparison.OrdinalIgnoreCase);
            Assert.Equal(AnalysisStatuses.Partial, summary.Status);
        }

        [Fact]
        public async Task QueueMessageAnalysis_ForInFlightMessage_SchedulesRerun()
        {
            var message = CreateMessage();
            message.AnalysisStatus = AnalysisStatuses.Complete;
            var queue = new MessageAnalysisQueue();
            Assert.True(queue.Enqueue(message.Id));
            var repository = new TestHelpers.TestMessagesRepository();
            await repository.AddMessage(message);
            var controller = new MessagesController(
                repository,
                null,
                new MimeProcessingService(),
                analysisQueue: queue);

            var result = await controller.QueueMessageAnalysis(message.Id);

            Assert.IsType<AcceptedResult>(result.Result);
            Assert.Equal(AnalysisStatuses.Pending, message.AnalysisStatus);
            Assert.True(queue.MarkCompleted(message.Id));
            Assert.False(queue.MarkCompleted(message.Id));
        }

        [Fact]
        public async Task Service_FailurePathPersistsFailedStateAndNotifiesClients()
        {
            var sqlite = new SqliteInMemory();
            await using var context = new Smtp4devDbContext(sqlite.ContextOptions);
            await context.Database.MigrateAsync();

            var mailbox = new Mailbox { Name = "Default" };
            context.Mailboxes.Add(mailbox);
            var message = CreateMessage();
            message.Mailbox = mailbox;
            message.SpamScore = 8.5;
            message.SpamThreshold = 6.0;
            message.SpamIsSpam = true;
            message.SpamAction = "add header";
            message.SpamRules = "[\"RULE\"]";
            message.SpamSymbols = "[{\"name\":\"RULE\",\"score\":8.5}]";
            message.SpamThresholds = "{\"add header\":6.0}";
            context.Messages.Add(message);
            await context.SaveChangesAsync();

            var hub = new RecordingHub();
            var service = new MessageAnalysisService(
                context,
                new ThrowingRunner(),
                hub,
                NullLogger<MessageAnalysisService>.Instance);

            AnalysisSummary summary = await service.AnalyzeAndSaveAsync(message.Id);
            context.ChangeTracker.Clear();
            var saved = await context.Messages.SingleAsync(m => m.Id == message.Id);

            Assert.Equal(AnalysisStatuses.Failed, summary.Status);
            Assert.Equal(AnalysisStatuses.Failed, saved.AnalysisStatus);
            Assert.Equal(1, saved.AnalysisWarningCount);
            Assert.False(string.IsNullOrWhiteSpace(saved.AnalysisSummaryJson));
            Assert.False(string.IsNullOrWhiteSpace(saved.AnalysisResultsJson));
            Assert.Null(saved.SpamScore);
            Assert.Null(saved.SpamThreshold);
            Assert.Null(saved.SpamIsSpam);
            Assert.Null(saved.SpamAction);
            Assert.Null(saved.SpamRules);
            Assert.Null(saved.SpamSymbols);
            Assert.Null(saved.SpamThresholds);
            Assert.Single(hub.Calls);
            Assert.Equal(message.Id, hub.Calls[0].MessageId);
            Assert.Equal(AnalysisStatuses.Failed, hub.Calls[0].Summary.Status);

            MessageAnalysisDetails details = MessageAnalysisJson.BuildDetails(saved);
            Assert.Equal(AnalysisStatuses.Failed, details.Status);
            Assert.NotEmpty(details.Warnings);
            Assert.Equal(AnalysisCheckStatuses.Failed, details.Checks.Grammar.Status);
            Assert.Equal(AnalysisCheckStatuses.Failed, details.Checks.Spam.Status);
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
