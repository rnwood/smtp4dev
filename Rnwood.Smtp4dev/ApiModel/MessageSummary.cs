using Rnwood.Smtp4dev.Migrations;
using Rnwood.Smtp4dev.Server;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace Rnwood.Smtp4dev.ApiModel
{
    public class SpamSymbol
    {
        public string Name { get; set; } = "";
        public double Score { get; set; }
        public string Description { get; set; } = "";
    }

    public class MessageSummary : ICacheByKey
    {
        private string analysisCacheKey = "";

        public MessageSummary(DbModel.Message dbMessage)
        {
            Id = dbMessage.Id;
            From = dbMessage.From;
            To = dbMessage.To?.Split(',').Select(email => email.Trim()).ToArray() ?? Array.Empty<string>();
            ReceivedDate = dbMessage.ReceivedDate;
            Subject = dbMessage.Subject;
            AttachmentCount = dbMessage.AttachmentCount;
            IsUnread = dbMessage.IsUnread;
            IsRelayed = dbMessage.Relays.Count > 0;
            DeliveredTo = dbMessage.DeliveredTo ?? "";
            HasWarnings = dbMessage.HasBareLineFeed;
            SpamScore = dbMessage.SpamScore;
            SpamThreshold = dbMessage.SpamThreshold;
            IsSpam = dbMessage.SpamIsSpam;
            SpamAction = dbMessage.SpamAction;
            SpamRules = ParseSpamRules(dbMessage.SpamRules);
            SpamSymbols = ParseSpamSymbols(dbMessage.SpamSymbols, SpamRules);
            SpamThresholds = ParseSpamThresholds(dbMessage.SpamThresholds);
            SetAnalysis(dbMessage.AnalysisStatus, dbMessage.AnalysisWarningCount, dbMessage.AnalysisSummaryJson, HasWarnings);
        }
        
        public MessageSummary(DbModel.Projections.MessageSummaryProjection messagesSummaryProjection)
        {
            Id = messagesSummaryProjection.Id;
            From = messagesSummaryProjection.From;
            To = messagesSummaryProjection.To?.Split(',').Select(email => email.Trim()).ToArray() ?? Array.Empty<string>();
            ReceivedDate = messagesSummaryProjection.ReceivedDate;
            Subject = messagesSummaryProjection.Subject;
            AttachmentCount = messagesSummaryProjection.AttachmentCount;
            IsUnread = messagesSummaryProjection.IsUnread;
            IsRelayed = messagesSummaryProjection.IsRelayed;
            DeliveredTo = messagesSummaryProjection.DeliveredTo ?? "";
            SpamScore = messagesSummaryProjection.SpamScore;
            SpamThreshold = messagesSummaryProjection.SpamThreshold;
            IsSpam = messagesSummaryProjection.SpamIsSpam;
            SpamAction = messagesSummaryProjection.SpamAction;
            SpamRules = ParseSpamRules(messagesSummaryProjection.SpamRules);
            SpamSymbols = ParseSpamSymbols(messagesSummaryProjection.SpamSymbols, SpamRules);
            SpamThresholds = ParseSpamThresholds(messagesSummaryProjection.SpamThresholds);

            MimeMetadata mimeMetadata = !string.IsNullOrEmpty(messagesSummaryProjection.MimeMetadata) ?
                JsonSerializer.Deserialize<MimeMetadata>(messagesSummaryProjection.MimeMetadata)
                : null;

            HasWarnings = messagesSummaryProjection.HasBareLineFeed
            || (mimeMetadata?.HasDuplicatedContentIds.GetValueOrDefault() ?? false);

            SetAnalysis(messagesSummaryProjection.AnalysisStatus, messagesSummaryProjection.AnalysisWarningCount,
                messagesSummaryProjection.AnalysisSummaryJson, HasWarnings);
        }

        private void SetAnalysis(string analysisStatus, int analysisWarningCount, string analysisSummaryJson, bool fallbackHasWarnings)
        {
            AnalysisStatus = string.IsNullOrWhiteSpace(analysisStatus) ? AnalysisStatuses.NotAnalyzed : analysisStatus;
            var summary = MessageAnalysisJson.ParseSummary(analysisSummaryJson);
            if (summary != null)
            {
                Analysis = summary;
                WarningCount = summary.WarningCount;
                analysisCacheKey = analysisSummaryJson;
            }
            else
            {
                WarningCount = fallbackHasWarnings ? 1 : 0;
                Analysis = MessageAnalysisJson.CreateFallbackSummary(AnalysisStatus, WarningCount);
                analysisCacheKey = AnalysisStatus + ":" + WarningCount;
            }
        }

        public bool IsRelayed { get; set; }
        public string DeliveredTo { get; set; }
        public Guid Id { get; set; }

        public string From { get; set; }
        public string[] To { get; set; }
        public DateTime ReceivedDate { get; set; }

        public string Subject { get; set; }

        public int AttachmentCount { get; set; }

        public bool IsUnread { get; set; }

        public bool HasWarnings { get; set; }

        public int WarningCount { get; set; }

        public string AnalysisStatus { get; set; } = AnalysisStatuses.NotAnalyzed;

        public AnalysisSummary Analysis { get; set; } = new AnalysisSummary();

        public double? SpamScore { get; set; }

        public double? SpamThreshold { get; set; }

        public bool? IsSpam { get; set; }

        public string SpamAction { get; set; }

        public string[] SpamRules { get; set; } = Array.Empty<string>();

        public SpamSymbol[] SpamSymbols { get; set; } = Array.Empty<SpamSymbol>();

        public Dictionary<string, double> SpamThresholds { get; set; } = new Dictionary<string, double>();

        internal static string[] ParseSpamRules(string spamRules)
        {
            if (string.IsNullOrWhiteSpace(spamRules))
            {
                return Array.Empty<string>();
            }

            try
            {
                return JsonSerializer.Deserialize<string[]>(spamRules) ?? Array.Empty<string>();
            }
            catch (JsonException)
            {
                return spamRules.Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
            }
        }

        internal static SpamSymbol[] ParseSpamSymbols(string spamSymbols, string[] spamRules)
        {
            if (!string.IsNullOrWhiteSpace(spamSymbols))
            {
                try
                {
                    var parsed = JsonSerializer.Deserialize<SpamSymbol[]>(
                        spamSymbols,
                        new JsonSerializerOptions { PropertyNameCaseInsensitive = true });
                    if (parsed != null)
                    {
                        return parsed;
                    }
                }
                catch (JsonException)
                {
                    // Fall back to rule names below.
                }
            }

            return (spamRules ?? Array.Empty<string>())
                .Select(name => new SpamSymbol { Name = name })
                .ToArray();
        }

        internal static Dictionary<string, double> ParseSpamThresholds(string spamThresholds)
        {
            if (string.IsNullOrWhiteSpace(spamThresholds))
            {
                return new Dictionary<string, double>();
            }

            try
            {
                return JsonSerializer.Deserialize<Dictionary<string, double>>(
                    spamThresholds,
                    new JsonSerializerOptions { PropertyNameCaseInsensitive = true })
                    ?? new Dictionary<string, double>();
            }
            catch (JsonException)
            {
                return new Dictionary<string, double>();
            }
        }

        [JsonIgnore]
        string ICacheByKey.CacheKey => Id.ToString() + IsUnread + IsRelayed + HasWarnings + WarningCount + SpamScore + SpamThreshold + IsSpam + SpamAction + string.Join(",", SpamRules ?? Array.Empty<string>()) + string.Join(",", SpamSymbols?.Select(s => s.Name + ":" + s.Score) ?? Array.Empty<string>()) + string.Join(",", SpamThresholds?.Select(t => t.Key + ":" + t.Value) ?? Array.Empty<string>()) + analysisCacheKey + "v9";
    }
}
