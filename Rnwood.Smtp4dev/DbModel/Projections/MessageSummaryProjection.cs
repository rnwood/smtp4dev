using System;

namespace Rnwood.Smtp4dev.DbModel.Projections;

public class MessageSummaryProjection
{
    public Guid Id { get; set; }
    public string From { get; set; }
    public string To { get; set; }
    public DateTime ReceivedDate { get; set; }
    public string Subject { get; set; }
    public int AttachmentCount { get; set; }
    public bool IsRelayed { get; set; }
    public string DeliveredTo { get; set; }
    public bool IsUnread { get; set; }
    public bool HasBareLineFeed { get; set; }
    public double? SpamScore { get; set; }
    public double? SpamThreshold { get; set; }
    public bool? SpamIsSpam { get; set; }
    public string SpamAction { get; set; }
    public string SpamRules { get; set; }
    public string SpamSymbols { get; set; }
    public string SpamThresholds { get; set; }
    public string AnalysisStatus { get; set; }
    public int AnalysisWarningCount { get; set; }
    public string AnalysisSummaryJson { get; set; }
    public string MimeMetadata { get; set; }
    public string BodyText { get; set; }
}