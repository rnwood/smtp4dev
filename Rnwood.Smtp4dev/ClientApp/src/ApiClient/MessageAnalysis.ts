export interface AnalysisCategorySummary {
    status: string;
    count: number;
    summary?: string | null;
    details?: string[] | null;
}

export interface AnalysisSummary {
    status: string;
    warningCount: number;
    categories?: Record<string, AnalysisCategorySummary> | null;
}

export interface AnalysisFinding {
    category: string;
    severity: string;
    title: string;
    detail?: string | null;
    data?: any;
}

export interface SpamSymbol {
    name: string;
    score: number;
    description?: string;
}

export interface SpamAnalysisCheck {
    status: string;
    score?: number | null;
    threshold?: number | null;
    thresholds?: Record<string, number> | null;
    isSpam?: boolean | null;
    action?: string | null;
    rules?: string[] | null;
    symbols?: SpamSymbol[] | null;
}

export interface HarperLint {
    message: string;
    kind: string;
    problemText: string;
    suggestions: string[];
    start: number;
    end: number;
}

export interface GrammarAnalysisCheck {
    status: string;
    lints?: HarperLint[] | null;
}

export interface HtmlCompatibilityWarning {
    message: string;
    feature: string;
    type: string;
    browsers: string[];
    url: string;
    isError: boolean;
}

export interface HtmlCompatibilityAnalysisCheck {
    status: string;
    warnings?: HtmlCompatibilityWarning[] | null;
}

export interface HtmlValidationAnalysisCheck {
    status: string;
    messages?: any[] | null;
}

export interface MimeAnalysisCheck {
    status: string;
    warnings?: { details: string }[] | null;
}

export interface MessageAnalysisChecks {
    mime?: MimeAnalysisCheck | null;
    spam?: SpamAnalysisCheck | null;
    grammar?: GrammarAnalysisCheck | null;
    htmlCompatibility?: HtmlCompatibilityAnalysisCheck | null;
    htmlValidation?: HtmlValidationAnalysisCheck | null;
}

export interface MessageAnalysisDetails {
    messageId: string;
    status: string;
    warningCount: number;
    summary?: AnalysisSummary | null;
    warnings?: AnalysisFinding[] | null;
    checks?: MessageAnalysisChecks | null;
}
