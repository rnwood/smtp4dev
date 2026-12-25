//! HTML5 parsing and a sanitizer matching the reference browser UI's
//! `sanitize-html` configuration (`messageviewhtml.vue`).
use html5ever::driver::ParseOpts;
use html5ever::parse_document;
use html5ever::tendril::TendrilSink;
use markup5ever_rcdom::{Handle, NodeData, RcDom};
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct ElementData {
    pub tag: String,
    pub attrs: Vec<(String, String)>,
    pub id: Option<String>,
    pub classes: Vec<String>,
}

impl ElementData {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

#[derive(Clone, Debug)]
pub enum NodeKind {
    Document,
    Element(ElementData),
    Text(String),
}

#[derive(Clone, Debug)]
pub struct DomNode {
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub kind: NodeKind,
}

#[derive(Clone, Debug, Default)]
pub struct Dom {
    pub nodes: Vec<DomNode>,
    pub document: usize,
    pub html: Option<usize>,
    pub head: Option<usize>,
    pub body: Option<usize>,
}

impl Dom {
    pub fn element(&self, id: usize) -> Option<&ElementData> {
        match &self.nodes.get(id)?.kind {
            NodeKind::Element(e) => Some(e),
            _ => None,
        }
    }
    pub fn text(&self, id: usize) -> Option<&str> {
        match &self.nodes.get(id)?.kind {
            NodeKind::Text(t) => Some(t.as_str()),
            _ => None,
        }
    }
    pub fn tag(&self, id: usize) -> Option<&str> {
        self.element(id).map(|e| e.tag.as_str())
    }
    pub fn parent_element(&self, id: usize) -> Option<usize> {
        let parent = self.nodes.get(id)?.parent?;
        match self.nodes.get(parent)?.kind {
            NodeKind::Element(_) => Some(parent),
            _ => self.nodes.get(parent)?.parent,
        }
    }
}

pub struct BuiltDom {
    pub dom: Dom,
    pub was_sanitized: bool,
}

/// Tags allowed by sanitize-html's defaults plus the extra tags enabled by the
/// reference `messageviewhtml.vue` sanitization options.
fn tag_allowed(tag: &str) -> bool {
    matches!(
        tag,
        "address" | "article" | "aside" | "footer" | "header"
            | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "hgroup"
            | "main" | "nav" | "section"
            | "blockquote" | "dd" | "div" | "dl" | "dt" | "figcaption" | "figure"
            | "hr" | "li" | "menu" | "ol" | "p" | "pre" | "ul"
            | "a" | "abbr" | "b" | "bdi" | "bdo" | "br" | "cite" | "code" | "data" | "dfn"
            | "em" | "i" | "kbd" | "mark" | "q"
            | "rb" | "rp" | "rt" | "rtc" | "ruby"
            | "s" | "samp" | "small" | "span" | "strong" | "sub" | "sup" | "time" | "u" | "var" | "wbr"
            | "caption" | "col" | "colgroup" | "table" | "tbody" | "td" | "tfoot" | "th"
            | "thead" | "tr"
            // added by the reference options:
            | "img" | "style" | "meta" | "head" | "html" | "body"
    )
}

/// Tags whose contents are discarded together with the tag when disallowed.
fn non_text_tag(tag: &str) -> bool {
    matches!(tag, "script" | "textarea" | "option" | "xmp")
}

fn attr_allowed(tag: &str, attr: &str) -> bool {
    // The reference options add `"*": ["style", "class", "id"]`.
    if matches!(attr, "style" | "class" | "id") {
        return true;
    }
    match tag {
        "a" => matches!(attr, "href" | "name" | "target"),
        "img" => matches!(attr, "src" | "srcset" | "alt" | "title" | "width" | "height" | "loading"),
        "meta" => matches!(attr, "name" | "content" | "charset" | "http-equiv"),
        "html" => matches!(attr, "lang" | "dir"),
        "body" => attr == "class",
        _ => false,
    }
}

/// sanitize-html's naughtyHref scheme policy. `img` uses the per-tag
/// `allowedSchemesByTag: { img: ["cid", "data"] }` override; other tags use
/// the default `http, https, ftp, mailto, tel`.
fn url_allowed(tag: &str, value: &str) -> bool {
    let cleaned: String = value
        .trim()
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r' | '\u{000c}'))
        .collect();
    let lower = cleaned.to_ascii_lowercase();
    if lower.is_empty() {
        return true;
    }
    // Relative URLs, fragments and query-only URLs have no scheme.
    if lower.starts_with('#') || lower.starts_with('?') || lower.starts_with('/') && !lower.starts_with("//") {
        return true;
    }
    if lower.starts_with("//") {
        // allowProtocolRelative is true in the reference defaults.
        return true;
    }
    let Some(colon) = lower.find(':') else {
        // No colon before any slash/query/hash means relative path.
        return true;
    };
    let before = &lower[..colon];
    if before.contains('/') || before.contains('?') || before.contains('#') {
        return true;
    }
    // Schemes must consist of scheme characters; otherwise treat as relative.
    if before.is_empty() || !before.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')) {
        return true;
    }
    if tag == "img" {
        matches!(before, "cid" | "data")
    } else {
        matches!(before, "http" | "https" | "ftp" | "mailto" | "tel")
    }
}

/// Checks `<meta http-equiv="refresh" content="0;url=...">` the way
/// sanitize-html does; returns true when the content must be removed.
fn meta_refresh_disallowed(content: &str) -> bool {
    let s = content.trim();
    let lower = s.to_ascii_lowercase();
    // Time part must begin with digits.
    let digit_end = lower.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(lower.len());
    if digit_end == 0 {
        return true;
    }
    let rest = lower[digit_end..].trim_start();
    if rest.is_empty() {
        return false; // refresh the current document
    }
    let rest = rest.strip_prefix(';').or_else(|| rest.strip_prefix(',')).unwrap_or(rest).trim_start();
    if rest.is_empty() {
        return false;
    }
    let url = if let Some(after) = rest.strip_prefix("url") {
        let after = after.trim_start().strip_prefix('=').unwrap_or(after).trim_start();
        after
    } else {
        rest
    };
    let url = url.trim_matches(|c| c == '"' || c == '\'' || c == ' ' || c == '\t');
    let global_ok = !url.contains(':')
        || {
            let scheme = url.split(':').next().unwrap_or("").to_ascii_lowercase();
            matches!(scheme.as_str(), "http" | "https" | "ftp" | "mailto" | "tel")
        };
    !global_ok
}

/// Filter a `srcset` attribute; each candidate URL is checked with the
/// per-tag scheme policy, disallowed candidates removed, attribute dropped if
/// none remain.
fn filter_srcset(tag: &str, value: &str) -> Option<String> {
    let mut kept: Vec<String> = Vec::new();
    // Split candidates on commas that separate entries. Data URLs contain
    // commas in their payload; treat a comma followed by a URL start as a
    // separator only when the current candidate already has a descriptor or
    // was not a data URL.
    let mut candidates: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_data = false;
    for (i, ch) in value.chars().enumerate() {
        if ch == ',' {
            let next_is_url = value[i + 1..].trim_start().chars().next().map(|c| !c.is_whitespace()).unwrap_or(false);
            if next_is_url && (!in_data || cur.split_whitespace().count() > 1) {
                candidates.push(cur.trim().to_string());
                cur.clear();
                in_data = false;
                continue;
            }
        }
        if ch.is_whitespace() && cur.to_ascii_lowercase().starts_with("data:") && !cur.contains(';') {
            in_data = true;
        }
        cur.push(ch);
    }
    if !cur.trim().is_empty() {
        candidates.push(cur.trim().to_string());
    }
    for cand in candidates {
        let mut parts = cand.split_whitespace();
        let Some(url) = parts.next() else { continue };
        let descriptor: Vec<&str> = parts.collect();
        if url_allowed(tag, url) {
            if descriptor.is_empty() {
                kept.push(url.to_string());
            } else {
                kept.push(format!("{} {}", url, descriptor.join(" ")));
            }
        }
    }
    if kept.is_empty() { None } else { Some(kept.join(", ")) }
}

struct Builder {
    dom: Dom,
    was_sanitized: bool,
}

impl Builder {
    fn new() -> Self {
        Self { dom: Dom::default(), was_sanitized: false }
    }
    fn alloc(&mut self, parent: Option<usize>, kind: NodeKind) -> usize {
        let id = self.dom.nodes.len();
        self.dom.nodes.push(DomNode { parent, children: Vec::new(), kind });
        if let Some(p) = parent {
            self.dom.nodes[p].children.push(id);
        }
        id
    }
    fn text(&mut self, parent: usize, text: String) {
        if text.is_empty() { return; }
        self.alloc(Some(parent), NodeKind::Text(text));
    }
    fn build_children(&mut self, handle: &Handle, parent: usize, sanitize: bool) {
        let children = handle.children.borrow().clone();
        for child in children {
            self.build_node(&child, parent, sanitize);
        }
    }
    fn build_node(&mut self, handle: &Handle, parent: usize, sanitize: bool) {
        match &handle.data {
            NodeData::Document => {
                let doc = self.dom.document;
                self.build_children(handle, doc, sanitize);
            }
            NodeData::Doctype { .. } | NodeData::ProcessingInstruction { .. } | NodeData::Comment { .. } => {}
            NodeData::Text { contents } => {
                let text = contents.borrow().to_string();
                self.text(parent, text);
            }
            NodeData::Element { name, attrs, .. } => {
                let tag = name.local.to_string().to_ascii_lowercase();
                let raw_attrs: Vec<(String, String)> = attrs
                    .borrow()
                    .iter()
                    .map(|a| (a.name.local.to_string().to_ascii_lowercase(), a.value.to_string()))
                    .collect();

                if sanitize {
                    if !tag_allowed(&tag) {
                        self.was_sanitized = true;
                        if non_text_tag(&tag) {
                            return; // drop element and contents
                        }
                        // Drop the tag but retain children inside the parent.
                        self.build_children(handle, parent, sanitize);
                        return;
                    }

                    let mut filtered: Vec<(String, String)> = Vec::new();
                    for (name, value) in raw_attrs {
                        if !attr_allowed(&tag, &name) {
                            self.was_sanitized = true;
                            continue;
                        }
                        // Empty-valued known non-boolean attributes are dropped;
                        // `alt` is the single allowedEmptyAttributes entry.
                        if value.is_empty() && name != "alt" {
                            continue;
                        }
                        let mut value = value;
                        if matches!(name.as_str(), "href" | "src") {
                            if !url_allowed(&tag, &value) {
                                self.was_sanitized = true;
                                continue;
                            }
                        } else if name == "srcset" {
                            match filter_srcset(&tag, &value) {
                                Some(v) => value = v,
                                None => {
                                    self.was_sanitized = true;
                                    continue;
                                }
                            }
                        } else if tag == "meta" && name == "content" {
                            let is_refresh = filtered.iter().any(|(k, v)| k == "http-equiv" && v.trim().eq_ignore_ascii_case("refresh"));
                            if is_refresh && meta_refresh_disallowed(&value) {
                                self.was_sanitized = true;
                                continue;
                            }
                        } else if name == "style" {
                            match crate::html_preview::css::normalize_style_attribute(&value) {
                                Some(v) => value = v,
                                None => continue,
                            }
                        }
                        if value.is_empty() && name != "alt" {
                            continue;
                        }
                        filtered.push((name, value));
                    }
                    let cls = filtered
                        .iter()
                        .find(|(k, _)| k == "class")
                        .map(|(_, v)| v.split_whitespace().map(|s| s.to_string()).collect())
                        .unwrap_or_default();
                    let id = filtered.iter().find(|(k, _)| k == "id").map(|(_, v)| v.clone());
                    let elem_id = self.alloc(
                        Some(parent),
                        NodeKind::Element(ElementData { tag: tag.clone(), attrs: filtered, id, classes: cls }),
                    );
                    match tag.as_str() {
                        "html" => self.dom.html = Some(elem_id),
                        "head" => self.dom.head = Some(elem_id),
                        "body" => self.dom.body = Some(elem_id),
                        _ => {}
                    }
                    self.build_children(handle, elem_id, sanitize);
                } else {
                    // Raw mode: keep every tag and attribute. Comments are still
                    // omitted from the native render tree.
                    let cls = raw_attrs
                        .iter()
                        .find(|(k, _)| k == "class")
                        .map(|(_, v)| v.split_whitespace().map(|s| s.to_string()).collect())
                        .unwrap_or_default();
                    let id = raw_attrs.iter().find(|(k, _)| k == "id").map(|(_, v)| v.clone());
                    let elem_id = self.alloc(
                        Some(parent),
                        NodeKind::Element(ElementData { tag: tag.clone(), attrs: raw_attrs, id, classes: cls }),
                    );
                    match tag.as_str() {
                        "html" => self.dom.html = Some(elem_id),
                        "head" => self.dom.head = Some(elem_id),
                        "body" => self.dom.body = Some(elem_id),
                        _ => {}
                    }
                    self.build_children(handle, elem_id, sanitize);
                }
            }
        }
    }
}

pub fn build_dom(html: &str, sanitize: bool) -> BuiltDom {
    let parsed = parse_document(RcDom::default(), ParseOpts::default()).one(html.to_string());
    let mut builder = Builder::new();
    let document = builder.alloc(None, NodeKind::Document);
    builder.dom.document = document;
    builder.build_node(&parsed.document, document, sanitize);
    // html5ever always synthesizes html/head/body in a document parse, but be
    // defensive if a future parser configuration omits them.
    let dom = builder.dom;
    BuiltDom { dom, was_sanitized: builder.was_sanitized }
}

/// Collect all `<style>` element text in document order.
pub fn collect_style_text(dom: &Dom) -> String {
    let mut out = String::new();
    fn walk(dom: &Dom, id: usize, out: &mut String) {
        if let Some(el) = dom.element(id) {
            if el.tag == "style" {
                for &c in &dom.nodes[id].children {
                    if let Some(t) = dom.text(c) {
                        out.push_str(t);
                        out.push('\n');
                    }
                }
                return;
            }
        }
        for &c in &dom.nodes[id].children {
            walk(dom, c, out);
        }
    }
    walk(dom, dom.document, &mut out);
    out
}

/// Locate the element to start layout from: `<body>` if present, otherwise
/// the document root's element children.
pub fn body_node(dom: &Dom) -> usize {
    if let Some(b) = dom.body {
        return b;
    }
    if let Some(h) = dom.html {
        return h;
    }
    // Find the first element child of the document.
    for &c in &dom.nodes[dom.document].children {
        if matches!(dom.nodes[c].kind, NodeKind::Element(_)) {
            return c;
        }
    }
    dom.document
}

/// Returns true when the document advertises dark color-scheme support via
/// meta tags or CSS `prefers-color-scheme: dark` queries.
pub fn supports_dark_mode(dom: &Dom, css_text: &str) -> bool {
    fn parse_values(content: &str) -> bool {
        content
            .split(|c: char| c.is_whitespace() || c == ',')
            .any(|v| v.trim().eq_ignore_ascii_case("dark"))
    }
    fn walk(dom: &Dom, id: usize) -> bool {
        if let Some(el) = dom.element(id) {
            if el.tag == "meta" {
                let name = el.attr("name").unwrap_or("").trim().to_ascii_lowercase();
                if (name == "color-scheme" || name == "supported-color-schemes")
                    && parse_values(el.attr("content").unwrap_or(""))
                {
                    return true;
                }
            }
        }
        for &c in &dom.nodes[id].children {
            if walk(dom, c) { return true; }
        }
        false
    }
    if walk(dom, dom.document) {
        return true;
    }
    let lower = css_text.to_ascii_lowercase();
    lower.contains("@media")
        && lower.contains("prefers-color-scheme")
        && lower.contains("dark")
}

/// Collect image URLs from `img[src]` and CSS `url(...)` values, for the
/// native preview's inline-image loader.
pub fn collect_image_sources(dom: &Dom, css_text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    fn push(out: &mut Vec<String>, src: &str) {
        let s = src.trim();
        if s.is_empty() { return; }
        if !out.iter().any(|x| x == s) {
            out.push(s.to_string());
        }
    }
    fn walk(dom: &Dom, id: usize, out: &mut Vec<String>) {
        if let Some(el) = dom.element(id) {
            if el.tag == "img" {
                if let Some(src) = el.attr("src") {
                    push(out, src);
                }
            }
            if let Some(style) = el.attr("style") {
                for u in extract_css_urls(style) {
                    push(out, &u);
                }
            }
            if el.tag == "style" {
                // Already covered by the concatenated stylesheet text below.
                return;
            }
        }
        for &c in &dom.nodes[id].children {
            walk(dom, c, out);
        }
    }
    walk(dom, dom.document, &mut out);
    for u in extract_css_urls(css_text) {
        push(&mut out, &u);
    }
    out.retain(|src| {
        let lower = src.to_ascii_lowercase();
        // Only local API-relative URLs, protocol-relative/relative URLs and
        // data URLs are fetched; absolute remote URLs are not loaded.
        !(lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("ftp:"))
            && !lower.starts_with("cid:")
    });
    out
}

pub fn extract_css_urls(css: &str) -> Vec<String> {
    let mut urls = Vec::new();
    let lower = css.to_ascii_lowercase();
    let bytes = css.as_bytes();
    let mut search_from = 0usize;
    while let Some(pos) = lower[search_from..].find("url(") {
        let start = search_from + pos + 4;
        let mut i = start;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() { i += 1; }
        let quote = if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
            let q = bytes[i]; i += 1; Some(q)
        } else { None };
        let val_start = i;
        if let Some(q) = quote {
            while i < bytes.len() && bytes[i] != q { i += 1; }
        } else {
            while i < bytes.len() && bytes[i] != b')' { i += 1; }
        }
        if i > val_start && i <= bytes.len() {
            if let Ok(s) = std::str::from_utf8(&bytes[val_start..i]) {
                let s = s.trim();
                if !s.is_empty() { urls.push(s.to_string()); }
            }
        }
        search_from = i.min(bytes.len());
        // advance past ")" to avoid re-matching
        if search_from < bytes.len() { search_from += 1; }
    }
    urls
}

/// Build a lookup of element id -> attributes for quick matching.
pub fn element_map(dom: &Dom) -> HashMap<usize, ElementData> {
    dom.nodes
        .iter()
        .enumerate()
        .filter_map(|(i, n)| match &n.kind {
            NodeKind::Element(e) => Some((i, e.clone())),
            _ => None,
        })
        .collect()
}
