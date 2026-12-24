using System;
using System.Linq;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.EntityFrameworkCore;
using Microsoft.Extensions.Logging;
using Rnwood.Smtp4dev.ApiModel;
using Rnwood.Smtp4dev.Data;
using Rnwood.Smtp4dev.Hubs;

namespace Rnwood.Smtp4dev.Server
{
    /// <summary>
    /// Runs analysis for one message, saves the per-check results and roll-up summary, and
    /// notifies connected UI clients that the message's analysis changed.
    /// </summary>
    public class MessageAnalysisService
    {
        private readonly Smtp4devDbContext dbContext;
        private readonly MessageAnalysisRunner runner;
        private readonly NotificationsHub notificationsHub;
        private readonly ILogger<MessageAnalysisService> logger;

        public MessageAnalysisService(
            Smtp4devDbContext dbContext,
            MessageAnalysisRunner runner,
            NotificationsHub notificationsHub,
            ILogger<MessageAnalysisService> logger)
        {
            this.dbContext = dbContext;
            this.runner = runner;
            this.notificationsHub = notificationsHub;
            this.logger = logger;
        }

        public async Task<AnalysisSummary> AnalyzeAndSaveAsync(Guid messageId, CancellationToken cancellationToken = default)
        {
            var message = await dbContext.Messages
                .Include(m => m.Mailbox)
                .SingleOrDefaultAsync(m => m.Id == messageId, cancellationToken)
                .ConfigureAwait(false);
            if (message == null)
            {
                return null;
            }

            string previousStatus = message.AnalysisStatus;
            message.AnalysisStatus = AnalysisStatuses.Pending;
            if (previousStatus != AnalysisStatuses.Pending)
            {
                await dbContext.SaveChangesAsync(cancellationToken).ConfigureAwait(false);
            }

            // Diagnostic/test hook for simulating a slower analysis worker; not a user setting.
            if (int.TryParse(Environment.GetEnvironmentVariable("SMTP4DEV_ANALYSIS_DELAY_MS"), out var delayMs) && delayMs > 0)
            {
                await Task.Delay(delayMs, cancellationToken).ConfigureAwait(false);
            }

            MessageAnalysisOutcome outcome;
            try
            {
                outcome = await runner.AnalyzeAsync(message, cancellationToken).ConfigureAwait(false);
            }
            catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
            {
                throw;
            }
            catch (Exception ex)
            {
                logger?.LogWarning(ex, "Message analysis failed. MessageId: {messageId}", message.Id);
                var failedChecks = new MessageAnalysisChecks
                {
                    Mime = new MimeAnalysisCheck { Status = AnalysisCheckStatuses.Failed },
                    Spam = new SpamAnalysisCheck { Status = AnalysisCheckStatuses.Failed },
                    Grammar = new GrammarAnalysisCheck { Status = AnalysisCheckStatuses.Failed },
                    HtmlCompatibility = new HtmlCompatibilityAnalysisCheck { Status = AnalysisCheckStatuses.Failed },
                    HtmlValidation = new HtmlValidationAnalysisCheck { Status = AnalysisCheckStatuses.Failed }
                };
                var failedSummary = new AnalysisSummary
                {
                    Status = AnalysisStatuses.Failed,
                    WarningCount = 1,
                    Categories = new System.Collections.Generic.Dictionary<string, AnalysisCategorySummary>
                    {
                        [AnalysisCategories.Mime] = new AnalysisCategorySummary { Status = AnalysisCheckStatuses.Failed, Summary = "Analysis failed" },
                        [AnalysisCategories.Spam] = new AnalysisCategorySummary { Status = AnalysisCheckStatuses.Failed, Summary = "Analysis failed" },
                        [AnalysisCategories.Grammar] = new AnalysisCategorySummary { Status = AnalysisCheckStatuses.Failed, Summary = "Analysis failed" },
                        [AnalysisCategories.HtmlCompatibility] = new AnalysisCategorySummary { Status = AnalysisCheckStatuses.Failed, Summary = "Analysis failed" },
                        [AnalysisCategories.HtmlValidation] = new AnalysisCategorySummary { Status = AnalysisCheckStatuses.Failed, Summary = "Analysis failed" }
                    }
                };
                var failedResults = new MessageAnalysisResults
                {
                    Checks = failedChecks,
                    Findings = new System.Collections.Generic.List<AnalysisFinding>
                    {
                        new AnalysisFinding
                        {
                            Category = "analysis",
                            Severity = AnalysisSeverities.Error,
                            Title = "Message analysis failed",
                            Detail = "The background message analysis job failed."
                        }
                    }
                };

                ApplySpamFields(message, failedChecks.Spam);
                message.AnalysisStatus = failedSummary.Status;
                message.AnalysisWarningCount = failedSummary.WarningCount;
                message.AnalysisSummaryJson = MessageAnalysisJson.Serialize(failedSummary);
                message.AnalysisResultsJson = MessageAnalysisJson.Serialize(failedResults);
                await dbContext.SaveChangesAsync(cancellationToken).ConfigureAwait(false);

                if (notificationsHub != null)
                {
                    await notificationsHub.OnMessageAnalysisChanged(message.Id, message.Mailbox?.Name, failedSummary).ConfigureAwait(false);
                }

                return failedSummary;
            }

            ApplySpamFields(message, outcome.Results.Checks.Spam);
            message.AnalysisStatus = outcome.Summary.Status;
            message.AnalysisWarningCount = outcome.Summary.WarningCount;
            message.AnalysisSummaryJson = MessageAnalysisJson.Serialize(outcome.Summary);
            message.AnalysisResultsJson = MessageAnalysisJson.Serialize(outcome.Results);

            await dbContext.SaveChangesAsync(cancellationToken).ConfigureAwait(false);

            if (notificationsHub != null && message.Mailbox != null)
            {
                await notificationsHub.OnMessageAnalysisChanged(message.Id, message.Mailbox.Name, outcome.Summary).ConfigureAwait(false);
            }

            return outcome.Summary;
        }

        internal static void ApplySpamFields(DbModel.Message message, SpamAnalysisCheck spam)
        {
            if (spam?.Status != AnalysisCheckStatuses.Complete)
            {
                // Re-analysis may disable or skip spam scoring, or the check may fail. Do not keep
                // stale spam values from a previous analysis run.
                message.SpamScore = null;
                message.SpamThreshold = null;
                message.SpamIsSpam = null;
                message.SpamAction = null;
                message.SpamRules = null;
                message.SpamSymbols = null;
                message.SpamThresholds = null;
                return;
            }

            message.SpamScore = spam.Score;
            message.SpamThreshold = spam.Threshold;
            message.SpamIsSpam = spam.IsSpam;
            message.SpamAction = spam.Action;
            message.SpamRules = JsonSerializer.Serialize(spam.Rules ?? Array.Empty<string>());
            message.SpamSymbols = JsonSerializer.Serialize(spam.Symbols ?? new System.Collections.Generic.List<SpamSymbol>());
            message.SpamThresholds = JsonSerializer.Serialize(spam.Thresholds ?? new System.Collections.Generic.Dictionary<string, double>());
        }
    }
}
