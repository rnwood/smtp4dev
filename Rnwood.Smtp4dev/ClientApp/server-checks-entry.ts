import { HtmlValidate } from "html-validate";
import { doIUseEmail } from "@jsx-email/doiuse-email";

function parseWarning(warning: string, isError: boolean) {
  const details: any = { message: warning, type: "", feature: "", browser: "", url: "", isError: false };
  const detailsMatch = warning.match(/^`(.+)` (support )?is (.+) (by|for) `(.+)`$/);
  if (detailsMatch) {
    details.feature = detailsMatch[1] ?? "";
    details.type = detailsMatch[3] ?? "";
    details.browser = detailsMatch[5] ?? "";
    details.isError = isError;
    if (details.feature.endsWith(" element")) {
      details.url = `https://www.caniemail.com/features/html-${details.feature.replace("<", "").replace("> element", "")}/`;
    } else {
      details.url = `https://www.caniemail.com/features/css-${details.feature.replace(":", "-")}/`;
    }
  } else {
    details.type = warning;
  }
  return {
    message: details.message,
    feature: details.feature,
    type: details.type,
    browsers: [details.browser],
    url: details.url,
    isError: details.isError,
  };
}

(globalThis as any).smtp4devChecks = {
  validateHtml(html: string, configJson: any) {
    const config = typeof configJson === "string" ? JSON.parse(configJson) : configJson;
    const validator = new HtmlValidate(config);
    const report = validator.validateStringSync(html, "messagebody");
    const warnings: any[] = [];
    for (const r of report.results) {
      warnings.push(...r.messages);
    }
    return JSON.stringify(warnings);
  },
  checkCompatibility(html: string) {
    const doIUseResults = doIUseEmail(html, { emailClients: ["*"] });
    const allWarnings: any[] = [];
    for (const warning of doIUseResults.warnings) {
      allWarnings.push(parseWarning(warning, false));
    }
    if (doIUseResults.success === false) {
      for (const warning of doIUseResults.errors) {
        allWarnings.push(parseWarning(warning, true));
      }
    }
    const grouped: Record<string, any[]> = {};
    for (const item of allWarnings) {
      const key = item.feature + " " + item.type;
      (grouped[key] ||= []).push(item);
    }
    const result = Object.values(grouped).map(items => ({
      type: items[0].type,
      feature: items[0].feature,
      message: items[0].message,
      url: items[0].url,
      browsers: Array.from(new Set(items.map(i => i.browsers[0]))),
      isError: items[0].isError,
    }));
    return JSON.stringify(result);
  },
};
