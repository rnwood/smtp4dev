using System;
using System.Text.Json;
using Rnwood.Smtp4dev.ApiModel;

namespace Rnwood.Smtp4dev.Server
{
    public static class MessageAnalysisJson
    {
        public static readonly JsonSerializerOptions Options = new JsonSerializerOptions(JsonSerializerDefaults.Web)
        {
            PropertyNameCaseInsensitive = true
        };

        public static string Serialize<T>(T value)
        {
            return JsonSerializer.Serialize(value, Options);
        }

        public static T Deserialize<T>(string json) where T : class
        {
            if (string.IsNullOrWhiteSpace(json))
            {
                return null;
            }

            try
            {
                return JsonSerializer.Deserialize<T>(json, Options);
            }
            catch (JsonException)
            {
                return null;
            }
        }

        public static AnalysisSummary ParseSummary(string json)
        {
            return Deserialize<AnalysisSummary>(json);
        }

        public static MessageAnalysisResults ParseResults(string json)
        {
            return Deserialize<MessageAnalysisResults>(json);
        }

        public static AnalysisSummary CreateFallbackSummary(string status, int fallbackWarningCount)
        {
            return new AnalysisSummary
            {
                Status = string.IsNullOrWhiteSpace(status) ? AnalysisStatuses.NotAnalyzed : status,
                WarningCount = fallbackWarningCount
            };
        }

        public static MessageAnalysisDetails BuildDetails(DbModel.Message message, string statusOverride = null)
        {
            var summary = ParseSummary(message.AnalysisSummaryJson);
            var fallbackWarningCount = message.AnalysisStatus == AnalysisStatuses.Complete || message.AnalysisStatus == AnalysisStatuses.Partial
                ? message.AnalysisWarningCount
                : 0;
            summary ??= CreateFallbackSummary(message.AnalysisStatus ?? AnalysisStatuses.NotAnalyzed, fallbackWarningCount);
            var results = ParseResults(message.AnalysisResultsJson) ?? new MessageAnalysisResults();
            var status = statusOverride
                ?? (string.IsNullOrWhiteSpace(summary.Status) ? AnalysisStatuses.NotAnalyzed : summary.Status);
            summary.Status = status;

            return new MessageAnalysisDetails
            {
                MessageId = message.Id,
                Status = status,
                WarningCount = summary.WarningCount,
                Summary = summary,
                Warnings = results.Findings,
                Checks = results.Checks
            };
        }
    }
}
