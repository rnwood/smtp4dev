using System;
using System.Collections.Generic;
using System.Text.Json;
using Rnwood.Smtp4dev.Server;

namespace Rnwood.Smtp4dev.ApiModel
{
    public static class AnalysisStatuses
    {
        public const string NotAnalyzed = "notAnalyzed";
        public const string Pending = "pending";
        public const string Partial = "partial";
        public const string Complete = "complete";
        public const string Failed = "failed";
    }

    public static class AnalysisCheckStatuses
    {
        public const string Pending = "pending";
        public const string Complete = "complete";
        public const string Failed = "failed";
        public const string Disabled = "disabled";
        public const string Skipped = "skipped";
    }

    public static class AnalysisCategories
    {
        public const string Mime = "mime";
        public const string Spam = "spam";
        public const string Grammar = "grammar";
        public const string HtmlCompatibility = "htmlCompatibility";
        public const string HtmlValidation = "htmlValidation";
    }

    public static class AnalysisSeverities
    {
        public const string Info = "info";
        public const string Warning = "warning";
        public const string Error = "error";
    }

    public class AnalysisCategorySummary
    {
        public string Status { get; set; } = AnalysisCheckStatuses.Pending;
        public int Count { get; set; }
        public string Summary { get; set; }
        public List<string> Details { get; set; } = new List<string>();
    }

    public class AnalysisSummary
    {
        public string Status { get; set; } = AnalysisStatuses.NotAnalyzed;
        public int WarningCount { get; set; }
        public Dictionary<string, AnalysisCategorySummary> Categories { get; set; } = new Dictionary<string, AnalysisCategorySummary>();
    }

    public class AnalysisFinding
    {
        public string Category { get; set; }
        public string Severity { get; set; } = AnalysisSeverities.Warning;
        public string Title { get; set; }
        public string Detail { get; set; }
        public JsonElement? Data { get; set; }
    }

    public class SpamAnalysisCheck
    {
        public string Status { get; set; } = AnalysisCheckStatuses.Pending;
        public double? Score { get; set; }
        public double? Threshold { get; set; }
        public Dictionary<string, double> Thresholds { get; set; } = new Dictionary<string, double>();
        public bool? IsSpam { get; set; }
        public string Action { get; set; }
        public string[] Rules { get; set; } = Array.Empty<string>();
        public List<SpamSymbol> Symbols { get; set; } = new List<SpamSymbol>();
    }

    public class GrammarAnalysisCheck
    {
        public string Status { get; set; } = AnalysisCheckStatuses.Pending;
        public List<HarperLint> Lints { get; set; } = new List<HarperLint>();
    }

    public class HtmlCompatibilityAnalysisCheck
    {
        public string Status { get; set; } = AnalysisCheckStatuses.Pending;
        public List<HtmlCompatibilityWarning> Warnings { get; set; } = new List<HtmlCompatibilityWarning>();
    }

    public class HtmlValidationAnalysisCheck
    {
        public string Status { get; set; } = AnalysisCheckStatuses.Pending;
        public JsonElement? Messages { get; set; }
    }

    public class MimeAnalysisCheck
    {
        public string Status { get; set; } = AnalysisCheckStatuses.Complete;
        public List<MessageWarning> Warnings { get; set; } = new List<MessageWarning>();
    }

    public class MessageAnalysisChecks
    {
        public MimeAnalysisCheck Mime { get; set; } = new MimeAnalysisCheck();
        public SpamAnalysisCheck Spam { get; set; } = new SpamAnalysisCheck();
        public GrammarAnalysisCheck Grammar { get; set; } = new GrammarAnalysisCheck();
        public HtmlCompatibilityAnalysisCheck HtmlCompatibility { get; set; } = new HtmlCompatibilityAnalysisCheck();
        public HtmlValidationAnalysisCheck HtmlValidation { get; set; } = new HtmlValidationAnalysisCheck();
    }

    public class MessageAnalysisResults
    {
        public MessageAnalysisChecks Checks { get; set; } = new MessageAnalysisChecks();
        public List<AnalysisFinding> Findings { get; set; } = new List<AnalysisFinding>();
    }

    public class MessageAnalysisDetails
    {
        public Guid MessageId { get; set; }
        public string Status { get; set; } = AnalysisStatuses.NotAnalyzed;
        public int WarningCount { get; set; }
        public AnalysisSummary Summary { get; set; } = new AnalysisSummary();
        public List<AnalysisFinding> Warnings { get; set; } = new List<AnalysisFinding>();
        public MessageAnalysisChecks Checks { get; set; } = new MessageAnalysisChecks();
    }
}
