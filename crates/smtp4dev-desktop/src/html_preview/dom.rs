//! HTML5 parsing and a sanitizer matching the reference browser UI's
//! `sanitize-html` configuration (`messageviewhtml.vue`), backed by the
//! `ammonia` sanitizer.
use html5ever::driver::ParseOpts;
use html5ever::{parse_document, parse_fragment, LocalName, Namespace, QualName};
use html5ever::tendril::TendrilSink;
use markup5ever_rcdom::{Handle, NodeData, RcDom};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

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

/// Tags allowed by sanitize-html defaults plus the extra tags enabled by the
/// reference `messageviewhtml.vue` sanitization options. Ammonia parses input
/// as a fragment and strips real `<html>/<head>/<body>` tags, so document
/// wrappers are mapped to allowed synthetic tag names for sanitization and
/// mapped back to their real names when the sanitized fragment is parsed.
const DOC_HTML_TAG: &str = "smtp4dev-html";
const DOC_HEAD_TAG: &str = "smtp4dev-head";
const DOC_BODY_TAG: &str = "smtp4dev-body";
// Ammonia rewrites `srcset` after attribute filters using its own parser,
// which splits data: URLs at their embedded comma. Route srcset through a
// temporary attribute name so our reference-compatible candidate filter owns
// the final value, then rename it back when building the sanitized DOM.
const SRCSET_ATTR: &str = "data-smtp4dev-srcset";

const ALLOWED_TAGS: &[&str] = &[
    "address", "article", "aside", "footer", "header",
    "h1", "h2", "h3", "h4", "h5", "h6", "hgroup",
    "main", "nav", "section",
    "blockquote", "dd", "div", "dl", "dt", "figcaption", "figure",
    "hr", "li", "menu", "ol", "p", "pre", "ul",
    "a", "abbr", "b", "bdi", "bdo", "br", "cite", "code", "data", "dfn",
    "em", "i", "kbd", "mark", "q",
    "rb", "rp", "rt", "rtc", "ruby",
    "s", "samp", "small", "span", "strong", "sub", "sup", "time", "u", "var", "wbr",
    "caption", "col", "colgroup", "table", "tbody", "td", "tfoot", "th",
    "thead", "tr",
    // added by the reference options:
    "img", "style", "meta",
    // synthetic document wrapper tags (mapped to html/head/body):
    DOC_HTML_TAG, DOC_HEAD_TAG, DOC_BODY_TAG,
];

fn reference_attr_allowed(tag: &str, attr: &str) -> bool {
    // The reference options add `"*": ["style", "class", "id"]`.
    if matches!(attr, "style" | "class" | "id") {
        return true;
    }
    match tag {
        "a" => matches!(attr, "href" | "name" | "target"),
        "img" => matches!(attr, "src" | "srcset" | "alt" | "title" | "width" | "height" | "loading"),
        "meta" => matches!(attr, "name" | "content" | "charset" | "http-equiv"),
        "html" | DOC_HTML_TAG => matches!(attr, "lang" | "dir"),
        "body" | DOC_BODY_TAG => attr == "class",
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

fn srcset_is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{000c}')
}

fn srcset_valid_float(s: &str) -> bool {
    // Matches parse-srcset's HTML-spec floating point regex:
    // ^-?(?:[0-9]+|[0-9]*\.[0-9]+)(?:[eE][+-]?[0-9]+)?$
    let t = s.strip_prefix('-').unwrap_or(s);
    if t.is_empty() { return false; }
    let (mantissa, exp) = match t.find(['e', 'E']) {
        Some(pos) => (&t[..pos], Some(&t[pos + 1..])),
        None => (t, None),
    };
    let mantissa_ok = if let Some((a, b)) = mantissa.split_once('.') {
        !b.is_empty() && a.chars().all(|c| c.is_ascii_digit()) && b.chars().all(|c| c.is_ascii_digit())
    } else {
        !mantissa.is_empty() && mantissa.chars().all(|c| c.is_ascii_digit())
    };
    if !mantissa_ok { return false; }
    if let Some(e) = exp {
        let e = e.strip_prefix(['+', '-']).unwrap_or(e);
        !e.is_empty() && e.chars().all(|c| c.is_ascii_digit())
    } else {
        true
    }
}

fn format_srcset_number(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

/// Filter a `srcset` attribute following the reference sanitize-html /
/// parse-srcset behavior: parse candidates with the HTML srcset algorithm,
/// check each URL with the per-tag scheme policy, drop invalid/disallowed
/// candidates and normalize the serialized candidate list.
fn filter_srcset(tag: &str, value: &str) -> Option<String> {
    #[derive(Clone)]
    struct Candidate {
        url: String,
        w: Option<i64>,
        h: Option<i64>,
        d: Option<f64>,
    }
    let chars: Vec<char> = value.chars().collect();
    let len = chars.len();
    let mut pos = 0usize;
    let mut candidates: Vec<Candidate> = Vec::new();

    fn parse_descriptors(url: String, descriptors: &[String], out: &mut Vec<Candidate>) {
        let mut error = false;
        let mut w: Option<i64> = None;
        let mut d: Option<f64> = None;
        let mut h: Option<i64> = None;
        for desc in descriptors {
            let Some(last) = desc.chars().last() else {
                error = true;
                continue;
            };
            let val = &desc[..desc.len() - last.len_utf8()];
            let all_digits = !val.is_empty() && val.chars().all(|c| c.is_ascii_digit());
            if all_digits && last == 'w' {
                if w.is_some() || d.is_some() { error = true; }
                match val.parse::<i64>() {
                    Ok(0) | Err(_) => error = true,
                    Ok(n) => w = Some(n),
                }
            } else if srcset_valid_float(val) && last == 'x' {
                if w.is_some() || d.is_some() || h.is_some() { error = true; }
                match val.parse::<f64>() {
                    Ok(v) if v >= 0.0 => d = Some(v),
                    _ => error = true,
                }
            } else if all_digits && last == 'h' {
                if h.is_some() || d.is_some() { error = true; }
                match val.parse::<i64>() {
                    Ok(0) | Err(_) => error = true,
                    Ok(n) => h = Some(n),
                }
            } else {
                error = true;
            }
        }
        if !error {
            out.push(Candidate { url, w, h, d });
        }
    }

    while pos < len {
        while pos < len && (chars[pos] == ',' || srcset_is_space(chars[pos])) { pos += 1; }
        if pos >= len { break; }
        let url_start = pos;
        while pos < len && !srcset_is_space(chars[pos]) { pos += 1; }
        let mut url: String = chars[url_start..pos].iter().collect();
        if url.ends_with(',') {
            while url.ends_with(',') { url.pop(); }
            parse_descriptors(url, &[], &mut candidates);
            continue;
        }
        let mut descriptors: Vec<String> = Vec::new();
        while pos < len && srcset_is_space(chars[pos]) { pos += 1; }
        let mut current = String::new();
        // 0 = in descriptor, 1 = in parens, 2 = after descriptor
        let mut state = 0u8;
        loop {
            let c = chars.get(pos).copied();
            match state {
                0 => {
                    match c {
                        None => {
                            if !current.is_empty() { descriptors.push(std::mem::take(&mut current)); }
                            parse_descriptors(std::mem::take(&mut url), &descriptors, &mut candidates);
                            break;
                        }
                        Some(ch) if srcset_is_space(ch) => {
                            if !current.is_empty() {
                                descriptors.push(std::mem::take(&mut current));
                                state = 2;
                            }
                        }
                        Some(',') => {
                            if !current.is_empty() { descriptors.push(std::mem::take(&mut current)); }
                            pos += 1;
                            parse_descriptors(std::mem::take(&mut url), &descriptors, &mut candidates);
                            break;
                        }
                        Some('(') => { current.push('('); state = 1; }
                        Some(ch) => current.push(ch),
                    }
                }
                1 => {
                    match c {
                        None => {
                            descriptors.push(std::mem::take(&mut current));
                            parse_descriptors(std::mem::take(&mut url), &descriptors, &mut candidates);
                            break;
                        }
                        Some(')') => { current.push(')'); state = 0; }
                        Some(ch) => current.push(ch),
                    }
                }
                _ => {
                    match c {
                        None => {
                            parse_descriptors(std::mem::take(&mut url), &descriptors, &mut candidates);
                            break;
                        }
                        Some(ch) if srcset_is_space(ch) => {}
                        Some(_) => { state = 0; continue; } // re-read same char in descriptor state
                    }
                }
            }
            match c {
                None => break,
                Some(_) => pos += 1,
            }
        }
    }

    let mut kept: Vec<String> = Vec::new();
    for cand in candidates {
        if !url_allowed(tag, &cand.url) { continue; }
        let mut s = cand.url;
        if let Some(w) = cand.w { s.push_str(&format!(" {w}w")); }
        if let Some(h) = cand.h { s.push_str(&format!(" {h}h")); }
        if let Some(d) = cand.d {
            if d != 0.0 { s.push_str(&format!(" {}x", format_srcset_number(d))); }
        }
        kept.push(s);
    }
    if kept.is_empty() { None } else { Some(kept.join(", ")) }
}

struct Builder {
    dom: Dom,
    rename_wrappers: bool,
}

impl Builder {
    fn new(rename_wrappers: bool) -> Self {
        Self { dom: Dom::default(), rename_wrappers }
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
    fn build_children(&mut self, handle: &Handle, parent: usize) {
        let children = handle.children.borrow().clone();
        for child in children {
            self.build_node(&child, parent);
        }
    }
    fn build_node(&mut self, handle: &Handle, parent: usize) {
        match &handle.data {
            NodeData::Document => {
                let doc = self.dom.document;
                self.build_children(handle, doc);
            }
            NodeData::Doctype { .. } | NodeData::ProcessingInstruction { .. } | NodeData::Comment { .. } => {}
            NodeData::Text { contents } => {
                let text = contents.borrow().to_string();
                self.text(parent, text);
            }
            NodeData::Element { name, attrs, .. } => {
                let raw_tag = name.local.to_string().to_ascii_lowercase();
                let tag = if self.rename_wrappers {
                    match raw_tag.as_str() {
                        DOC_HTML_TAG => "html".to_string(),
                        DOC_HEAD_TAG => "head".to_string(),
                        DOC_BODY_TAG => "body".to_string(),
                        _ => raw_tag,
                    }
                } else {
                    raw_tag
                };
                let attrs: Vec<(String, String)> = attrs
                    .borrow()
                    .iter()
                    .map(|a| {
                        let mut name = a.name.local.to_string().to_ascii_lowercase();
                        if self.rename_wrappers && name == SRCSET_ATTR {
                            name = "srcset".to_string();
                        }
                        (name, a.value.to_string())
                    })
                    .collect();
                let cls = attrs
                    .iter()
                    .find(|(k, _)| k == "class")
                    .map(|(_, v)| v.split_whitespace().map(|s| s.to_string()).collect())
                    .unwrap_or_default();
                let id = attrs.iter().find(|(k, _)| k == "id").map(|(_, v)| v.clone());
                let elem_id = self.alloc(
                    Some(parent),
                    NodeKind::Element(ElementData { tag: tag.clone(), attrs, id, classes: cls }),
                );
                match tag.as_str() {
                    "html" => self.dom.html = Some(elem_id),
                    "head" => self.dom.head = Some(elem_id),
                    "body" => self.dom.body = Some(elem_id),
                    _ => {}
                }
                self.build_children(handle, elem_id);
            }
        }
    }
}

fn dom_from_document(html: &str) -> Dom {
    let parsed = parse_document(RcDom::default(), ParseOpts::default()).one(html.to_string());
    let mut builder = Builder::new(false);
    let document = builder.alloc(None, NodeKind::Document);
    builder.dom.document = document;
    builder.build_node(&parsed.document, document);
    builder.dom
}

fn dom_from_sanitized_fragment(html: &str) -> Dom {
    let context = QualName::new(
        None,
        Namespace::from("http://www.w3.org/1999/xhtml"),
        LocalName::from("div"),
    );
    let parsed = parse_fragment(RcDom::default(), ParseOpts::default(), context, Vec::new())
        .one(html.to_string());
    let mut builder = Builder::new(true);
    let document = builder.alloc(None, NodeKind::Document);
    builder.dom.document = document;
    // html5ever's fragment parser creates an implicit `<html>` root element.
    // Our serialized input always starts with the synthetic document wrapper,
    // so unwrap that implicit root before renaming the synthetic tags.
    let root_children = parsed.document.children.borrow().clone();
    let mut unwrapped = false;
    if root_children.len() == 1 {
        if let NodeData::Element { name, .. } = &root_children[0].data {
            if name.local.to_string().eq_ignore_ascii_case("html") {
                let inner = root_children[0].children.borrow().clone();
                if inner.iter().any(|c| matches!(&c.data, NodeData::Element { name, .. } if name.local.to_string() == DOC_HTML_TAG)) {
                    for child in inner {
                        builder.build_node(&child, document);
                    }
                    unwrapped = true;
                }
            }
        }
    }
    if !unwrapped {
        builder.build_node(&parsed.document, document);
    }
    builder.dom
}

fn escape_canonical_text(text: &str, out: &mut String) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
}

fn escape_canonical_attr(value: &str, out: &mut String) {
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
}

fn is_void_element(tag: &str) -> bool {
    matches!(
        tag,
        "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input"
            | "link" | "meta" | "param" | "source" | "track" | "wbr"
    )
}

fn serialize_dom_internal(dom: &Dom, synthetic_wrappers: bool, prefilter_srcset: bool) -> String {
    fn walk(dom: &Dom, id: usize, out: &mut String, synthetic_wrappers: bool, prefilter_srcset: bool) {
        match &dom.nodes[id].kind {
            NodeKind::Document => {
                for &c in &dom.nodes[id].children {
                    walk(dom, c, out, synthetic_wrappers, prefilter_srcset);
                }
            }
            NodeKind::Text(text) => escape_canonical_text(text, out),
            NodeKind::Element(el) => {
                let out_tag = if synthetic_wrappers {
                    match el.tag.as_str() {
                        "html" => DOC_HTML_TAG,
                        "head" => DOC_HEAD_TAG,
                        "body" => DOC_BODY_TAG,
                        // User-authored tags that collide with our internal
                        // wrapper names must not be promoted to document tags.
                        DOC_HTML_TAG | DOC_HEAD_TAG | DOC_BODY_TAG => "smtp4dev-stripped-tag",
                        other => other,
                    }
                } else {
                    el.tag.as_str()
                };
                out.push('<');
                out.push_str(out_tag);
                for (name, value) in &el.attrs {
                    if prefilter_srcset && name == SRCSET_ATTR {
                        continue; // synthetic attribute name is internal only
                    }
                    if prefilter_srcset && name == "srcset" {
                        match filter_srcset(&el.tag, value) {
                            Some(filtered) => {
                                out.push(' ');
                                out.push_str(SRCSET_ATTR);
                                out.push_str("=\"");
                                escape_canonical_attr(&filtered, out);
                                out.push('"');
                            }
                            None => {}
                        }
                        continue;
                    }
                    out.push(' ');
                    out.push_str(name);
                    out.push_str("=\"");
                    escape_canonical_attr(value, out);
                    out.push('"');
                }
                out.push('>');
                if is_void_element(&el.tag) {
                    return;
                }
                if matches!(el.tag.as_str(), "style" | "script") {
                    for &c in &dom.nodes[id].children {
                        match &dom.nodes[c].kind {
                            NodeKind::Text(t) => out.push_str(t),
                            _ => walk(dom, c, out, synthetic_wrappers, prefilter_srcset),
                        }
                    }
                } else {
                    for &c in &dom.nodes[id].children {
                        walk(dom, c, out, synthetic_wrappers, prefilter_srcset);
                    }
                }
                out.push_str("</");
                out.push_str(out_tag);
                out.push('>');
            }
        }
    }
    let mut out = String::new();
    walk(dom, dom.document, &mut out, synthetic_wrappers, prefilter_srcset);
    out
}

fn map_synthetic_tag(tag: &str) -> &str {
    match tag {
        DOC_HTML_TAG => "html",
        DOC_HEAD_TAG => "head",
        DOC_BODY_TAG => "body",
        other => other,
    }
}

fn sanitize_attribute<'a>(tag: &str, attr: &str, value: &'a str) -> Option<Cow<'a, str>> {
    let tag = map_synthetic_tag(tag);
    if value.is_empty() && attr != "alt" {
        return None;
    }
    match attr {
        "href" | "src" => {
            if !url_allowed(tag, value) {
                return None;
            }
        }
        "srcset" | SRCSET_ATTR => match filter_srcset(tag, value) {
            Some(filtered) => {
                if filtered != value {
                    return Some(Cow::Owned(filtered));
                }
            }
            None => return None,
        },
        "style" => match crate::html_preview::style_attr::normalize_style_attribute(value) {
            Some(normalized) => {
                if normalized != value {
                    return Some(Cow::Owned(normalized));
                }
            }
            None => return None,
        },
        _ => {}
    }
    Some(Cow::Borrowed(value))
}

fn sanitizer_builder() -> ammonia::Builder<'static> {
    let tags: HashSet<&'static str> = ALLOWED_TAGS.iter().copied().collect();
    let clean_content_tags: HashSet<&'static str> =
        ["script", "textarea", "option", "xmp"].into_iter().collect();
    let mut tag_attributes: HashMap<&'static str, HashSet<&'static str>> = HashMap::new();
    tag_attributes.insert("a", ["href", "name", "target"].into_iter().collect());
    tag_attributes.insert("img", ["src", SRCSET_ATTR, "alt", "title", "width", "height", "loading"].into_iter().collect());
    tag_attributes.insert("meta", ["name", "content", "charset", "http-equiv"].into_iter().collect());
    tag_attributes.insert(DOC_HTML_TAG, ["lang", "dir"].into_iter().collect());
    tag_attributes.insert(DOC_BODY_TAG, ["class"].into_iter().collect());
    let generic_attributes: HashSet<&'static str> = ["style", "class", "id"].into_iter().collect();
    let url_schemes: HashSet<&'static str> =
        ["http", "https", "ftp", "mailto", "tel", "cid", "data"].into_iter().collect();

    let mut builder = ammonia::Builder::new();
    builder
        .tags(tags)
        .clean_content_tags(clean_content_tags)
        .tag_attributes(tag_attributes)
        .generic_attributes(generic_attributes)
        .url_schemes(url_schemes)
        .link_rel(None)
        .attribute_filter(sanitize_attribute);
    builder
}

fn normalize_dom_for_compare(dom: &mut Dom) {
    for node in &mut dom.nodes {
        let NodeKind::Element(el) = &mut node.kind else { continue; };
        let tag = el.tag.clone();
        let mut attrs = Vec::with_capacity(el.attrs.len());
        for (name, value) in el.attrs.drain(..) {
            if value.is_empty() && name != "alt" && reference_attr_allowed(&tag, &name) {
                continue;
            }
            let mut value = value;
            if name == "style" && reference_attr_allowed(&tag, "style") {
                match crate::html_preview::style_attr::normalize_style_attribute(&value) {
                    Some(normalized) => value = normalized,
                    None => continue,
                }
            } else if name == "srcset" && reference_attr_allowed(&tag, "srcset") {
                if let Some(filtered) = filter_srcset(&tag, &value) {
                    value = filtered;
                }
            }
            attrs.push((name, value));
        }
        // The reference's normalized-original pass also strips disallowed
        // meta-refresh targets, so this alone does not set wasSanitized.
        if tag == "meta" {
            let is_refresh = attrs.iter().any(|(k, v)| {
                k.eq_ignore_ascii_case("http-equiv") && v.trim().eq_ignore_ascii_case("refresh")
            });
            if is_refresh {
                attrs.retain(|(k, v)| {
                    !(k.eq_ignore_ascii_case("content") && meta_refresh_disallowed(v))
                });
            }
        }
        el.attrs = attrs;
    }
}

fn postprocess_sanitized_dom(dom: &mut Dom) {
    for node in &mut dom.nodes {
        let NodeKind::Element(el) = &mut node.kind else { continue; };
        if el.tag != "meta" {
            continue;
        }
        let is_refresh = el.attrs.iter().any(|(k, v)| {
            k.eq_ignore_ascii_case("http-equiv") && v.trim().eq_ignore_ascii_case("refresh")
        });
        if !is_refresh {
            continue;
        }
        let disallowed = el.attrs.iter().find(|(k, _)| k.eq_ignore_ascii_case("content"))
            .map(|(_, v)| meta_refresh_disallowed(v))
            .unwrap_or(false);
        if disallowed {
            el.attrs.retain(|(k, _)| !k.eq_ignore_ascii_case("content"));
        }
    }
}

pub fn build_dom(html: &str, sanitize: bool) -> BuiltDom {
    let raw_dom = dom_from_document(html);
    if !sanitize {
        return BuiltDom { dom: raw_dom, was_sanitized: false };
    }

    // Ammonia parses fragments and drops real html/head/body tags; serialize
    // document wrappers as allowed synthetic tags so the reference's allowed
    // document tags and their attributes survive sanitization unchanged.
    let input = serialize_dom_internal(&raw_dom, true, true);
    let sanitized = sanitizer_builder().clean(&input).to_string();
    let mut dom = dom_from_sanitized_fragment(&sanitized);
    postprocess_sanitized_dom(&mut dom);

    let mut raw_compare = raw_dom;
    normalize_dom_for_compare(&mut raw_compare);
    let mut sanitized_compare = dom.clone();
    normalize_dom_for_compare(&mut sanitized_compare);
    let was_sanitized = serialize_dom_internal(&raw_compare, false, false)
        != serialize_dom_internal(&sanitized_compare, false, false);
    BuiltDom { dom, was_sanitized }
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
