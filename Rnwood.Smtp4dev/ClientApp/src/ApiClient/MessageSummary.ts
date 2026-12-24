import type { AnalysisSummary } from "./MessageAnalysis";

export default class MessageSummary {
  deliveredTo: string[];
  constructor(
    id: string,
    from: string,
      to: string[],
    deliveredTo: string[],
    receivedDate: Date,
    subject: string,
    attachmentCount: number,
    isUnread: boolean,
    isRelayed: boolean,
    hasWarnings: boolean,
  ) {
    this.id = id;
    this.from = from;
      this.to = to;
      this.deliveredTo = to;
    this.receivedDate = receivedDate;
    this.subject = subject;
    this.attachmentCount = attachmentCount;
    this.isUnread = isUnread;
    this.isRelayed = isRelayed;
    this.hasWarnings = hasWarnings;
  }

  id: string;
  from: string;
  to: string[];
  receivedDate: Date;
  subject: string;
  attachmentCount: number;
  isUnread: boolean;
  isRelayed: boolean;
  hasWarnings: boolean;
  spamScore?: number | null;
  spamThreshold?: number | null;
  isSpam?: boolean | null;
  spamAction?: string | null;
  spamRules?: string[] | null;
  spamSymbols?: { name: string; score: number; description?: string }[] | null;
  spamThresholds?: Record<string, number> | null;
  warningCount?: number;
  analysisStatus?: string;
  analysis?: AnalysisSummary | null;
}
