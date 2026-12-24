//MessageEntitySummary[] from Message
import MessageEntitySummary from "./MessageEntitySummary";
//Header[] from Message 
import Header from "./Header";
import MessageWarning from "./MessageWarning";
import type { AnalysisSummary } from "./MessageAnalysis";
export default class Message {
  deliveredTo: string[];
  constructor(
    id: string,
    from: string,
    to: string[],
    cc: string[],
    bcc: string[],
    deliveredTo: string[],
    receivedDate: Date,
    subject: string,
    parts: MessageEntitySummary[],
    headers: Header[],
    mimeParseError: string,
    relayError: string,
    secureConnection: boolean,
    hasHtmlBody: boolean,
    hasPlainTextBody: boolean,
    warnings: MessageWarning[]
  ) {
    this.id = id;
    this.from = from;
    this.to = to;
    this.cc = cc;
    this.bcc = bcc;
    this.deliveredTo = deliveredTo;
    this.receivedDate = receivedDate;
    this.subject = subject;
    this.parts = parts;
    this.headers = headers;
    this.mimeParseError = mimeParseError;
    this.relayError = relayError;
    this.secureConnection = secureConnection;
    this.hasHtmlBody = hasHtmlBody;
    this.hasPlainTextBody = hasPlainTextBody;
    this.warnings = warnings;
  }

  id: string;
  from: string;
  to: string[];
  cc: string[];
  bcc: string[];
  receivedDate: Date;
  subject: string;
  parts: MessageEntitySummary[];
  headers: Header[];
  mimeParseError: string;
  relayError: string;
  secureConnection: boolean;
  hasHtmlBody: boolean;
  hasPlainTextBody: boolean;
  warnings: MessageWarning[];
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
