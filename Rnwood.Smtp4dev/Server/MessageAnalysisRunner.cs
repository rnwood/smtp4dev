using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Threading;
using System.Threading.Tasks;
using Microsoft.Extensions.Logging;
using Microsoft.Extensions.Options;
using Rnwood.Smtp4dev.ApiModel;
using Rnwood.Smtp4dev.Server.Settings;

namespace Rnwood.Smtp4dev.Server
{
    public class MessageAnalysisOutcome
    {
        public AnalysisSummary Summary { get; set; } = new AnalysisSummary();
        public MessageAnalysisResults Results { get; set; } = new MessageAnalysisResults();
    }

    /// <summary>
    /// Runs the individual server-side message checks and builds the unified analysis roll-up.
    /// </summary>
    public class MessageAnalysisRunner
    {
        private readonly RspamdService rspamdService;
        private readonly HarperService harperService;
        private readonly ServerHtmlChecksService htmlChecksService;
        private readonly MimeProcessingService mimeProcessingService;
        private readonly IOptionsMonitor<ServerOptions> serverOptions;
        private readonly ILogger<MessageAnalysisRunner> logger;

        public MessageAnalysisRunner(
            RspamdService rspamdService,
            HarperService harperService,
            ServerHtmlChecksService htmlChecksService,
            MimeProcessingService mimeProcessingService,
            IOptionsMonitor<ServerOptions> serverOptions,
            ILogger<MessageAnalysisRunner> logger)
        {
            this.rspamdService = rspamdService;
            this.harperService = harperService;
            this.htmlChecksService = htmlChecksService;
            this.mimeProcessingService = mimeProcessingService;
            this.serverOptions = serverOptions;
            this.logger = logger;
        }

        public virtual async Task<MessageAnalysisOutcome> AnalyzeAsync(DbModel.Message message, CancellationToken cancellationToken = default)
        {
            var checks = new MessageAnalysisChecks();
            var findings = new List<AnalysisFinding>();

            ApiModel.Message apiMessage = null;
            try
            {
                apiMessage = new ApiModel.Message(message);
            }
            catch (Exception ex)
            {
                logger?.LogWarning(ex, "Failed to parse message for analysis. MessageId: {messageId}", message.Id);
            }

            checks.Mime = BuildMimeCheck(apiMessage, findings);

            var spamTask = RunSpamCheckAsync(message, cancellationToken);
            var grammarTask = RunGrammarCheckAsync(message, apiMessage, cancellationToken);
            var compatibilityTask = RunHtmlCompatibilityCheckAsync(apiMessage, cancellationToken);
            var validationTask = RunHtmlValidationCheckAsync(apiMessage, cancellationToken);

            await Task.WhenAll(spamTask, grammarTask, compatibilityTask, validationTask).ConfigureAwait(false);

            checks.Spam = await spamTask.ConfigureAwait(false);
            checks.Grammar = await grammarTask.ConfigureAwait(false);
            checks.HtmlCompatibility = await compatibilityTask.ConfigureAwait(false);
            checks.HtmlValidation = await validationTask.ConfigureAwait(false);

            AddSpamFindings(checks.Spam, findings);
            AddGrammarFindings(checks.Grammar, findings);
            AddCompatibilityFindings(checks.HtmlCompatibility, findings);
            AddValidationFindings(checks.HtmlValidation, findings);
            AddFailedCheckFindings(checks, findings);

            var summary = BuildSummary(checks);
            return new MessageAnalysisOutcome
            {
                Summary = summary,
                Results = new MessageAnalysisResults { Checks = checks, Findings = findings }
            };
        }

        private MimeAnalysisCheck BuildMimeCheck(ApiModel.Message apiMessage, List<AnalysisFinding> findings)
        {
            var check = new MimeAnalysisCheck { Status = AnalysisCheckStatuses.Complete };
            if (apiMessage == null)
            {
                return check;
            }

            foreach (var warning in apiMessage.Warnings)
            {
                AddMimeWarning(check, findings, warning);
            }

            CollectPartWarnings(apiMessage.Parts, check, findings);
            return check;
        }

        private void CollectPartWarnings(IEnumerable<MessageEntitySummary> parts, MimeAnalysisCheck check, List<AnalysisFinding> findings)
        {
            if (parts == null)
            {
                return;
            }

            foreach (var part in parts)
            {
                foreach (var warning in part.Warnings)
                {
                    AddMimeWarning(check, findings, warning);
                }

                CollectPartWarnings(part.ChildParts, check, findings);
            }
        }

        private static void AddMimeWarning(MimeAnalysisCheck check, List<AnalysisFinding> findings, MessageWarning warning)
        {
            if (warning == null || string.IsNullOrWhiteSpace(warning.Details))
            {
                return;
            }

            check.Warnings.Add(warning);
            findings.Add(new AnalysisFinding
            {
                Category = AnalysisCategories.Mime,
                Severity = AnalysisSeverities.Warning,
                Title = "MIME warning",
                Detail = warning.Details
            });
        }

        private async Task<SpamAnalysisCheck> RunSpamCheckAsync(DbModel.Message message, CancellationToken cancellationToken)
        {
            var options = serverOptions?.CurrentValue ?? new ServerOptions();
            if (!options.SpamScoringEnabled)
            {
                return new SpamAnalysisCheck { Status = AnalysisCheckStatuses.Disabled };
            }

            if (rspamdService == null || !rspamdService.IsAvailable)
            {
                return new SpamAnalysisCheck { Status = AnalysisCheckStatuses.Skipped };
            }

            if (message.Data == null || message.Data.Length == 0)
            {
                return new SpamAnalysisCheck { Status = AnalysisCheckStatuses.Skipped };
            }

            try
            {
                var result = await rspamdService.CheckAsync(message.Data, cancellationToken).ConfigureAwait(false);
                if (result == null)
                {
                    return new SpamAnalysisCheck { Status = AnalysisCheckStatuses.Skipped };
                }

                return new SpamAnalysisCheck
                {
                    Status = AnalysisCheckStatuses.Complete,
                    Score = result.Score,
                    Threshold = result.Threshold,
                    Thresholds = result.Thresholds,
                    IsSpam = result.IsSpam,
                    Action = result.Action,
                    Rules = result.Rules,
                    Symbols = result.Symbols.Select(s => new SpamSymbol
                    {
                        Name = s.Name,
                        Score = s.Score,
                        Description = s.Description
                    }).ToList()
                };
            }
            catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
            {
                throw;
            }
            catch (Exception ex)
            {
                logger?.LogWarning(ex, "Rspamd WASI check failed while analysing message. MessageId: {messageId}", message.Id);
                return new SpamAnalysisCheck { Status = AnalysisCheckStatuses.Failed };
            }
        }

        private async Task<GrammarAnalysisCheck> RunGrammarCheckAsync(DbModel.Message message, ApiModel.Message apiMessage, CancellationToken cancellationToken)
        {
            if (harperService == null || !harperService.IsAvailable)
            {
                return new GrammarAnalysisCheck { Status = AnalysisCheckStatuses.Skipped };
            }

            try
            {
                string text = apiMessage?.MimeMessage != null
                    ? mimeProcessingService.ExtractBodyText(apiMessage.MimeMessage)
                    : Encoding.UTF8.GetString(message.Data ?? Array.Empty<byte>());

                if (string.IsNullOrWhiteSpace(text))
                {
                    return new GrammarAnalysisCheck { Status = AnalysisCheckStatuses.Skipped };
                }

                var result = await harperService.CheckAsync(text, "american", cancellationToken).ConfigureAwait(false);
                if (result == null)
                {
                    return new GrammarAnalysisCheck { Status = AnalysisCheckStatuses.Failed };
                }

                if (string.Equals(result.Status, "unavailable", StringComparison.OrdinalIgnoreCase))
                {
                    return new GrammarAnalysisCheck { Status = AnalysisCheckStatuses.Skipped };
                }

                if (string.Equals(result.Status, "failed", StringComparison.OrdinalIgnoreCase))
                {
                    return new GrammarAnalysisCheck { Status = AnalysisCheckStatuses.Failed };
                }

                return new GrammarAnalysisCheck
                {
                    Status = AnalysisCheckStatuses.Complete,
                    Lints = result.Lints ?? new List<HarperLint>()
                };
            }
            catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
            {
                throw;
            }
            catch (Exception ex)
            {
                logger?.LogWarning(ex, "Harper WASI check failed while analysing message. MessageId: {messageId}", message.Id);
                return new GrammarAnalysisCheck { Status = AnalysisCheckStatuses.Failed };
            }
        }

        private async Task<HtmlCompatibilityAnalysisCheck> RunHtmlCompatibilityCheckAsync(ApiModel.Message apiMessage, CancellationToken cancellationToken)
        {
            var options = serverOptions?.CurrentValue ?? new ServerOptions();
            if (apiMessage == null || !apiMessage.HasHtmlBody || string.IsNullOrEmpty(apiMessage.MimeMessage?.HtmlBody))
            {
                return new HtmlCompatibilityAnalysisCheck { Status = AnalysisCheckStatuses.Skipped };
            }

            if (options.DisableHtmlCompatibilityCheck)
            {
                return new HtmlCompatibilityAnalysisCheck { Status = AnalysisCheckStatuses.Disabled };
            }

            if (htmlChecksService == null)
            {
                return new HtmlCompatibilityAnalysisCheck { Status = AnalysisCheckStatuses.Skipped };
            }

            try
            {
                var warnings = await htmlChecksService.CheckCompatibilityAsync(apiMessage.MimeMessage.HtmlBody, cancellationToken).ConfigureAwait(false);
                return new HtmlCompatibilityAnalysisCheck
                {
                    Status = AnalysisCheckStatuses.Complete,
                    Warnings = warnings ?? new List<HtmlCompatibilityWarning>()
                };
            }
            catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
            {
                throw;
            }
            catch (Exception ex)
            {
                logger?.LogWarning(ex, "HTML compatibility check failed while analysing message. MessageId: {messageId}", apiMessage.Id);
                return new HtmlCompatibilityAnalysisCheck { Status = AnalysisCheckStatuses.Failed };
            }
        }

        private async Task<HtmlValidationAnalysisCheck> RunHtmlValidationCheckAsync(ApiModel.Message apiMessage, CancellationToken cancellationToken)
        {
            var options = serverOptions?.CurrentValue ?? new ServerOptions();
            if (apiMessage == null || !apiMessage.HasHtmlBody || string.IsNullOrEmpty(apiMessage.MimeMessage?.HtmlBody))
            {
                return new HtmlValidationAnalysisCheck { Status = AnalysisCheckStatuses.Skipped };
            }

            if (options.DisableHtmlValidation)
            {
                return new HtmlValidationAnalysisCheck { Status = AnalysisCheckStatuses.Disabled };
            }

            if (htmlChecksService == null)
            {
                return new HtmlValidationAnalysisCheck { Status = AnalysisCheckStatuses.Skipped };
            }

            try
            {
                var messages = await htmlChecksService.ValidateHtmlAsync(
                    apiMessage.MimeMessage.HtmlBody,
                    options.HtmlValidateConfig ?? "{}",
                    cancellationToken).ConfigureAwait(false);
                return new HtmlValidationAnalysisCheck
                {
                    Status = AnalysisCheckStatuses.Complete,
                    Messages = messages
                };
            }
            catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
            {
                throw;
            }
            catch (Exception ex)
            {
                logger?.LogWarning(ex, "HTML validation failed while analysing message. MessageId: {messageId}", apiMessage.Id);
                return new HtmlValidationAnalysisCheck { Status = AnalysisCheckStatuses.Failed };
            }
        }

        private static void AddSpamFindings(SpamAnalysisCheck spam, List<AnalysisFinding> findings)
        {
            if (spam.Status != AnalysisCheckStatuses.Complete || spam.IsSpam != true)
            {
                return;
            }

            string detail = $"Score {FormatScore(spam.Score)} (threshold {FormatScore(spam.Threshold)})";
            if (!string.IsNullOrWhiteSpace(spam.Action))
            {
                detail += $", action: {spam.Action}";
            }

            findings.Add(new AnalysisFinding
            {
                Category = AnalysisCategories.Spam,
                Severity = AnalysisSeverities.Warning,
                Title = "Message classified as spam",
                Detail = detail
            });
        }

        private static void AddGrammarFindings(GrammarAnalysisCheck grammar, List<AnalysisFinding> findings)
        {
            if (grammar.Status != AnalysisCheckStatuses.Complete || grammar.Lints == null)
            {
                return;
            }

            foreach (var lint in grammar.Lints)
            {
                findings.Add(new AnalysisFinding
                {
                    Category = AnalysisCategories.Grammar,
                    Severity = AnalysisSeverities.Warning,
                    Title = $"{(string.IsNullOrWhiteSpace(lint.Kind) ? "Grammar" : lint.Kind)}: {lint.Message}",
                    Detail = lint.ProblemText,
                    Data = JsonSerializer.SerializeToElement(lint, MessageAnalysisJson.Options)
                });
            }
        }

        private static void AddCompatibilityFindings(HtmlCompatibilityAnalysisCheck compatibility, List<AnalysisFinding> findings)
        {
            if (compatibility.Status != AnalysisCheckStatuses.Complete || compatibility.Warnings == null)
            {
                return;
            }

            foreach (var warning in compatibility.Warnings)
            {
                findings.Add(new AnalysisFinding
                {
                    Category = AnalysisCategories.HtmlCompatibility,
                    Severity = warning.IsError ? AnalysisSeverities.Error : AnalysisSeverities.Warning,
                    Title = string.IsNullOrWhiteSpace(warning.Feature) ? warning.Type : $"{warning.Feature}: {warning.Type}",
                    Detail = warning.Message,
                    Data = JsonSerializer.SerializeToElement(warning, MessageAnalysisJson.Options)
                });
            }
        }

        private static void AddValidationFindings(HtmlValidationAnalysisCheck validation, List<AnalysisFinding> findings)
        {
            if (validation.Status != AnalysisCheckStatuses.Complete || validation.Messages == null || validation.Messages.Value.ValueKind != JsonValueKind.Array)
            {
                return;
            }

            foreach (var item in validation.Messages.Value.EnumerateArray())
            {
                string message = GetString(item, "message");
                string ruleId = GetString(item, "ruleId");
                int? line = GetInt(item, "line");
                int? column = GetInt(item, "column");
                string location = line.HasValue ? $"Line {line}{(column.HasValue ? $", column {column}" : "")}" : "";
                string detail = string.Join(" — ", new[] { ruleId, location }.Where(part => !string.IsNullOrWhiteSpace(part)));
                int? severity = GetInt(item, "severity");

                findings.Add(new AnalysisFinding
                {
                    Category = AnalysisCategories.HtmlValidation,
                    Severity = severity == 2 ? AnalysisSeverities.Error : AnalysisSeverities.Warning,
                    Title = string.IsNullOrWhiteSpace(message) ? "HTML validation issue" : message,
                    Detail = detail,
                    Data = item.Clone()
                });
            }
        }

        private static void AddFailedCheckFindings(MessageAnalysisChecks checks, List<AnalysisFinding> findings)
        {
            if (checks.Spam.Status == AnalysisCheckStatuses.Failed)
            {
                findings.Add(new AnalysisFinding
                {
                    Category = AnalysisCategories.Spam,
                    Severity = AnalysisSeverities.Error,
                    Title = "Spam scoring failed",
                    Detail = "The spam scoring check failed for this message."
                });
            }

            if (checks.Grammar.Status == AnalysisCheckStatuses.Failed)
            {
                findings.Add(new AnalysisFinding
                {
                    Category = AnalysisCategories.Grammar,
                    Severity = AnalysisSeverities.Error,
                    Title = "Grammar check failed",
                    Detail = "The grammar check failed for this message."
                });
            }

            if (checks.HtmlCompatibility.Status == AnalysisCheckStatuses.Failed)
            {
                findings.Add(new AnalysisFinding
                {
                    Category = AnalysisCategories.HtmlCompatibility,
                    Severity = AnalysisSeverities.Error,
                    Title = "HTML compatibility check failed",
                    Detail = "The HTML compatibility check failed for this message."
                });
            }

            if (checks.HtmlValidation.Status == AnalysisCheckStatuses.Failed)
            {
                findings.Add(new AnalysisFinding
                {
                    Category = AnalysisCategories.HtmlValidation,
                    Severity = AnalysisSeverities.Error,
                    Title = "HTML validation failed",
                    Detail = "The HTML validation check failed for this message."
                });
            }
        }

        internal static AnalysisSummary BuildSummary(MessageAnalysisChecks checks)
        {
            var summary = new AnalysisSummary();
            int total = 0;

            summary.Categories[AnalysisCategories.Mime] = BuildCategory(
                AnalysisCheckStatuses.Complete,
                checks.Mime.Warnings.Count,
                null,
                checks.Mime.Warnings.Select(w => w.Details));
            total += checks.Mime.Warnings.Count;

            bool spamFailed = checks.Spam.Status == AnalysisCheckStatuses.Failed;
            int spamCount = (checks.Spam.Status == AnalysisCheckStatuses.Complete && checks.Spam.IsSpam == true ? 1 : 0) + (spamFailed ? 1 : 0);
            string spamSummary = checks.Spam.Status switch
            {
                AnalysisCheckStatuses.Complete => $"Score {FormatScore(checks.Spam.Score)} (threshold {FormatScore(checks.Spam.Threshold)}): {(checks.Spam.IsSpam == true ? "spam" : "not spam")}",
                AnalysisCheckStatuses.Disabled => "Spam scoring disabled",
                AnalysisCheckStatuses.Skipped => "Spam scoring unavailable",
                AnalysisCheckStatuses.Failed => "Spam scoring failed",
                _ => null
            };
            var spamDetails = new List<string>();
            if (checks.Spam.Status == AnalysisCheckStatuses.Complete && !string.IsNullOrWhiteSpace(checks.Spam.Action))
            {
                spamDetails.Add($"Action: {checks.Spam.Action}");
            }
            if (checks.Spam.Status == AnalysisCheckStatuses.Complete && checks.Spam.Rules != null && checks.Spam.Rules.Length > 0)
            {
                spamDetails.Add($"Symbols: {string.Join(", ", checks.Spam.Rules.Take(5))}");
            }
            if (spamFailed)
            {
                spamDetails.Add("The spam scoring check failed.");
            }
            summary.Categories[AnalysisCategories.Spam] = BuildCategory(checks.Spam.Status, spamCount, spamSummary, spamDetails);
            total += spamCount;

            var grammarDetails = checks.Grammar.Lints
                .Select(l => $"{(string.IsNullOrWhiteSpace(l.Kind) ? "Grammar" : l.Kind)}: {l.Message}" +
                    (string.IsNullOrWhiteSpace(l.ProblemText) ? "" : $" ({l.ProblemText})"))
                .ToList();
            int grammarCount = checks.Grammar.Lints.Count + (checks.Grammar.Status == AnalysisCheckStatuses.Failed ? 1 : 0);
            if (checks.Grammar.Status == AnalysisCheckStatuses.Failed)
            {
                grammarDetails.Add("The grammar check failed.");
            }
            summary.Categories[AnalysisCategories.Grammar] = BuildCategory(
                checks.Grammar.Status,
                grammarCount,
                null,
                grammarDetails);
            total += grammarCount;

            var compatibilityDetails = checks.HtmlCompatibility.Warnings.Select(w => w.Message).ToList();
            int compatibilityCount = checks.HtmlCompatibility.Warnings.Count + (checks.HtmlCompatibility.Status == AnalysisCheckStatuses.Failed ? 1 : 0);
            if (checks.HtmlCompatibility.Status == AnalysisCheckStatuses.Failed)
            {
                compatibilityDetails.Add("The HTML compatibility check failed.");
            }
            summary.Categories[AnalysisCategories.HtmlCompatibility] = BuildCategory(
                checks.HtmlCompatibility.Status,
                compatibilityCount,
                null,
                compatibilityDetails);
            total += compatibilityCount;

            var validationMessages = GetArray(checks.HtmlValidation.Messages);
            var validationDetails = validationMessages.Select(item => GetString(item, "message")).Where(m => !string.IsNullOrWhiteSpace(m)).ToList();
            int validationCount = validationMessages.Count + (checks.HtmlValidation.Status == AnalysisCheckStatuses.Failed ? 1 : 0);
            if (checks.HtmlValidation.Status == AnalysisCheckStatuses.Failed)
            {
                validationDetails.Add("The HTML validation check failed.");
            }
            summary.Categories[AnalysisCategories.HtmlValidation] = BuildCategory(
                checks.HtmlValidation.Status,
                validationCount,
                null,
                validationDetails);
            total += validationCount;

            summary.WarningCount = total;
            summary.Status = ComputeOverallStatus(checks);
            return summary;
        }

        private static AnalysisCategorySummary BuildCategory(string status, int count, string summary, IEnumerable<string> details)
        {
            return new AnalysisCategorySummary
            {
                Status = status,
                Count = count,
                Summary = summary,
                Details = details?.Where(d => !string.IsNullOrWhiteSpace(d)).Take(5).ToList() ?? new List<string>()
            };
        }

        private static string ComputeOverallStatus(MessageAnalysisChecks checks)
        {
            var statuses = new[]
            {
                checks.Mime.Status,
                checks.Spam.Status,
                checks.Grammar.Status,
                checks.HtmlCompatibility.Status,
                checks.HtmlValidation.Status
            };

            bool anyFailed = statuses.Any(s => s == AnalysisCheckStatuses.Failed);
            if (!anyFailed)
            {
                return AnalysisStatuses.Complete;
            }

            bool anyCompleted = statuses.Any(s => s == AnalysisCheckStatuses.Complete);
            return anyCompleted ? AnalysisStatuses.Partial : AnalysisStatuses.Failed;
        }

        private static List<JsonElement> GetArray(JsonElement? element)
        {
            var result = new List<JsonElement>();
            if (element.HasValue && element.Value.ValueKind == JsonValueKind.Array)
            {
                foreach (var item in element.Value.EnumerateArray())
                {
                    result.Add(item);
                }
            }
            return result;
        }

        private static string GetString(JsonElement element, string propertyName)
        {
            return element.ValueKind == JsonValueKind.Object &&
                   element.TryGetProperty(propertyName, out var value) &&
                   value.ValueKind == JsonValueKind.String
                ? value.GetString() ?? ""
                : "";
        }

        private static int? GetInt(JsonElement element, string propertyName)
        {
            if (element.ValueKind == JsonValueKind.Object &&
                element.TryGetProperty(propertyName, out var value) &&
                value.ValueKind == JsonValueKind.Number &&
                value.TryGetInt32(out var number))
            {
                return number;
            }
            return null;
        }

        private static string FormatScore(double? score)
        {
            return score.HasValue ? score.Value.ToString("0.0", CultureInfo.InvariantCulture) : "-";
        }
    }
}
