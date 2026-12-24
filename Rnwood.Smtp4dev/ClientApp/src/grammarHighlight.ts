export interface GrammarHighlightIssue {
    problemText?: string;
    start?: number;
}

interface TextMatch {
    node: Text;
    index: number;
    absoluteOffset: number;
}

/**
 * Marks the grammar issue's text in the rendered preview iframe document and scrolls it into view.
 * When the issue start offset is available, the closest matching occurrence is highlighted so
 * repeated words select the right one.
 */
export function highlightGrammarIssue(doc: Document, issue: GrammarHighlightIssue | null | undefined): void {
    if (!doc.body) {
        return;
    }

    doc.querySelectorAll("mark.grammar-highlight").forEach(mark => {
        const parent = mark.parentNode;
        if (!parent) {
            return;
        }
        parent.replaceChild(doc.createTextNode(mark.textContent || ""), mark);
        parent.normalize();
    });

    const needle = (issue?.problemText || "").trim();
    if (!needle) {
        return;
    }

    const needleLower = needle.toLowerCase();
    const walker = doc.createTreeWalker(doc.body, NodeFilter.SHOW_TEXT);
    const matches: TextMatch[] = [];
    let offset = 0;
    let node: Node | null;

    while ((node = walker.nextNode())) {
        const text = node.nodeValue || "";
        const parent = node.parentElement;
        const skipped = !parent || ["SCRIPT", "STYLE", "NOSCRIPT", "TEXTAREA"].includes(parent.tagName);

        if (!skipped) {
            const textLower = text.toLowerCase();
            let index = textLower.indexOf(needleLower);
            while (index >= 0) {
                matches.push({ node: node as Text, index, absoluteOffset: offset + index });
                index = textLower.indexOf(needleLower, index + 1);
            }
        }

        offset += text.length;
    }

    if (matches.length === 0) {
        return;
    }

    const selected = typeof issue?.start === "number"
        ? matches.reduce((best, match) =>
            Math.abs(match.absoluteOffset - issue.start) < Math.abs(best.absoluteOffset - issue.start)
                ? match
                : best)
        : matches[0];

    const text = selected.node.nodeValue || "";
    const before = text.slice(0, selected.index);
    const match = text.slice(selected.index, selected.index + needle.length);
    const after = text.slice(selected.index + needle.length);

    const mark = doc.createElement("mark");
    mark.className = "grammar-highlight";
    mark.textContent = match;
    mark.style.cssText = "background:#ffdd57;color:#000;padding:0 1px;border-radius:2px;outline:2px solid #f0a000;";

    const parent = selected.node.parentNode;
    if (!parent) {
        return;
    }
    parent.insertBefore(doc.createTextNode(before), selected.node);
    parent.insertBefore(mark, selected.node);
    parent.insertBefore(doc.createTextNode(after), selected.node);
    parent.removeChild(selected.node);

    mark.scrollIntoView({ behavior: "smooth", block: "center" });
}
