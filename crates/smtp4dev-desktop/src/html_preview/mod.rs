//! HTML preview document preparation: HTML5 parsing, ammonia-backed
//! sanitisation matching the reference `sanitize-html` options, and
//! serialisation for the real browser preview surface (`wry`/WebView2 natively
//! and an `<iframe>` in the browser/WASM build).
pub mod dom;
pub mod style_attr;
pub mod viewport;

use dom::{Dom, NodeKind};
use std::sync::Arc;

/// Decoded image ready for GPUI preview rendering (used by attachment part
/// previews and the application logo).
#[derive(Clone)]
pub struct LoadedImage {
    pub render: Arc<gpui_fluent_ui::RenderImage>,
    pub width: u32,
    pub height: u32,
}

/// Parsed HTML body with sanitized DOM, stylesheet text and dark-mode metadata.
#[derive(Clone)]
pub struct HtmlDocument {
    pub dom: Dom,
    pub styles_text: String,
    pub was_sanitized: bool,
    pub supports_dark_mode: bool,
}

impl HtmlDocument {
    pub fn parse(html: &str, sanitize: bool) -> Self {
        let built = dom::build_dom(html, sanitize);
        let styles_text = dom::collect_style_text(&built.dom);
        let supports_dark_mode = dom::supports_dark_mode(&built.dom, &styles_text);
        Self {
            dom: built.dom,
            styles_text,
            was_sanitized: built.was_sanitized,
            supports_dark_mode,
        }
    }

    /// Serialize this parsed (and, when enabled, sanitized) document as a
    /// standalone HTML document suitable for a real browser preview surface
    /// (`iframe` `srcdoc` in the browser build, or `wry`/WebView2 natively).
    ///
    /// The real browser performs layout and painting; this only reproduces the
    /// reference component's document preparation: sanitized/raw markup plus
    /// `<base target="_blank">` so links open outside the preview, optional
    /// dark color-scheme override, and the forced-dark inversion style.
    pub fn to_preview_html(
        &self,
        is_dark: bool,
        force_dark: bool,
        base_href: Option<&str>,
    ) -> String {
        let mut out = String::with_capacity(self.styles_text.len() + 1024);
        out.push_str("<!DOCTYPE html>");
        let mut serializer = PreviewSerializer {
            dom: &self.dom,
            supports_dark: self.supports_dark_mode,
            scheme_order: if is_dark { "dark light" } else { "light dark" },
            base_href,
            force_dark,
            has_color_scheme_meta: false,
            out: &mut out,
        };
        serializer.has_color_scheme_meta = has_color_scheme_meta(&self.dom);
        serializer.write_children(self.dom.document);
        out
    }
}

fn has_color_scheme_meta(dom: &Dom) -> bool {
    fn walk(dom: &Dom, id: usize) -> bool {
        if let Some(el) = dom.element(id) {
            if el.tag == "meta"
                && el
                    .attr("name")
                    .map(|v| v.trim().eq_ignore_ascii_case("color-scheme"))
                    .unwrap_or(false)
            {
                return true;
            }
        }
        dom.nodes[id].children.iter().any(|&c| walk(dom, c))
    }
    walk(dom, dom.document)
}

struct PreviewSerializer<'a> {
    dom: &'a Dom,
    supports_dark: bool,
    scheme_order: &'static str,
    base_href: Option<&'a str>,
    force_dark: bool,
    has_color_scheme_meta: bool,
    out: &'a mut String,
}

impl PreviewSerializer<'_> {
    fn write_children(&mut self, parent: usize) {
        let children = self.dom.nodes[parent].children.clone();
        for child in children {
            self.write_node(child);
        }
    }

    fn write_node(&mut self, id: usize) {
        match &self.dom.nodes[id].kind {
            NodeKind::Document => self.write_children(id),
            NodeKind::Text(text) => escape_text_into(text, self.out),
            NodeKind::Element(el) => {
                let raw_text = matches!(el.tag.as_str(), "style" | "script");
                let is_void = is_void_tag(&el.tag);
                self.out.push('<');
                self.out.push_str(&el.tag);
                let color_meta = self.supports_dark
                    && el.tag == "meta"
                    && el
                        .attr("name")
                        .map(|v| v.trim().eq_ignore_ascii_case("color-scheme"))
                        .unwrap_or(false);
                if color_meta {
                    let mut wrote_content = false;
                    for (name, value) in &el.attrs {
                        if name.eq_ignore_ascii_case("content") {
                            if !wrote_content {
                                self.write_attr("content", self.scheme_order);
                                wrote_content = true;
                            }
                        } else {
                            self.write_attr(name, value);
                        }
                    }
                    if !wrote_content {
                        self.write_attr("content", self.scheme_order);
                    }
                } else {
                    for (name, value) in &el.attrs {
                        self.write_attr(name, value);
                    }
                }
                self.out.push('>');
                if el.tag == "head" {
                    self.write_head_injections();
                }
                if !is_void {
                    if raw_text {
                        for &child in &self.dom.nodes[id].children {
                            if let NodeKind::Text(text) = &self.dom.nodes[child].kind {
                                self.out.push_str(text);
                            } else {
                                self.write_node(child);
                            }
                        }
                    } else {
                        self.write_children(id);
                    }
                    self.out.push_str("</");
                    self.out.push_str(&el.tag);
                    self.out.push('>');
                }
            }
        }
    }

    fn write_head_injections(&mut self) {
        self.out.push_str("<base");
        if let Some(href) = self.base_href {
            self.write_attr("href", href);
        }
        self.write_attr("target", "_blank");
        self.out.push('>');
        if self.supports_dark {
            if !self.has_color_scheme_meta {
                self.out.push_str("<meta name=\"color-scheme\" content=\"");
                self.out.push_str(self.scheme_order);
                self.out.push_str("\">");
            }
            self.out.push_str("<style>:root { color-scheme: ");
            self.out.push_str(self.scheme_order);
            self.out.push_str("; }</style>");
        }
        if self.force_dark {
            self.out.push_str("<style>html { filter: invert(1); }</style>");
        }
    }

    fn write_attr(&mut self, name: &str, value: &str) {
        self.out.push(' ');
        self.out.push_str(name);
        self.out.push_str("=\"");
        escape_attr_into(value, self.out);
        self.out.push('"');
    }
}

fn is_void_tag(tag: &str) -> bool {
    matches!(
        tag,
        "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input"
            | "link" | "meta" | "param" | "source" | "track" | "wbr"
    )
}

fn escape_attr_into(value: &str, out: &mut String) {
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\u{00a0}' => out.push_str("&nbsp;"),
            _ => out.push(ch),
        }
    }
}

fn escape_text_into(text: &str, out: &mut String) {
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\u{00a0}' => out.push_str("&nbsp;"),
            _ => out.push(ch),
        }
    }
}

// ---------------------------------------------------------------------------
// Inline image decoding (attachment previews / app logo)
// ---------------------------------------------------------------------------

/// Decode PNG/JPEG/GIF/WebP/BMP bytes into a GPUI render image. GPUI expects
/// BGRA byte order in its RenderImage frames.
pub fn decode_image_bytes(bytes: &[u8]) -> Option<LoadedImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let mut rgba = img.to_rgba8();
    for px in rgba.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    let width = rgba.width();
    let height = rgba.height();
    let frame = image::Frame::new(rgba);
    let render = std::sync::Arc::new(gpui_fluent_ui::RenderImage::new(vec![frame]));
    Some(LoadedImage { render, width, height })
}

fn data_url_bytes(src: &str) -> Option<Vec<u8>> {
    let lower = src.to_ascii_lowercase();
    if !lower.starts_with("data:") {
        return None;
    }
    let comma = src.find(',')?;
    let meta = &src[5..comma];
    let payload = &src[comma + 1..];
    let is_base64 = meta.to_ascii_lowercase().contains(";base64");
    if is_base64 {
        use base64::Engine as _;
        let cleaned: String = payload.chars().filter(|c| !c.is_whitespace()).collect();
        base64::engine::general_purpose::STANDARD
            .decode(cleaned.as_bytes())
            .or_else(|_| base64::engine::general_purpose::STANDARD_NO_PAD.decode(cleaned.as_bytes()))
            .or_else(|_| base64::engine::general_purpose::URL_SAFE.decode(cleaned.as_bytes()))
            .ok()
    } else {
        // Percent-decoded (typically SVG or text); decode percent escapes.
        let bytes = payload.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] == b'%' && i + 2 < bytes.len() {
                let h = |b: u8| -> Option<u8> {
                    match b {
                        b'0'..=b'9' => Some(b - b'0'),
                        b'a'..=b'f' => Some(b - b'a' + 10),
                        b'A'..=b'F' => Some(b - b'A' + 10),
                        _ => None,
                    }
                };
                if let (Some(hi), Some(lo)) = (h(bytes[i + 1]), h(bytes[i + 2])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                    continue;
                }
            }
            out.push(bytes[i]);
            i += 1;
        }
        Some(out)
    }
}

/// Fetch and decode one preview image. Data URLs decode directly; relative
/// API paths and remote URLs are loaded through the local HTTP client.
pub async fn load_preview_image(api: &crate::api::Api, src: &str) -> Option<LoadedImage> {
    let lower = src.to_ascii_lowercase();
    if lower.starts_with("data:") {
        let bytes = data_url_bytes(src)?;
        return decode_image_bytes(&bytes);
    }
    if lower.starts_with("cid:") {
        return None;
    }
    if lower.starts_with("http://") || lower.starts_with("https://") {
        let bytes = api.get_bytes(src).await.ok()?;
        return decode_image_bytes(&bytes);
    }
    // Relative URL: the API helper resolves against the local base URL.
    let path = src.trim_start_matches('/');
    let bytes = api.get_bytes(path).await.ok()?;
    decode_image_bytes(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find_elements<'a>(doc: &'a HtmlDocument, tag: &str) -> Vec<&'a dom::ElementData> {
        doc.dom.nodes.iter().filter_map(|node| match &node.kind {
            NodeKind::Element(el) if el.tag == tag => Some(el),
            _ => None,
        }).collect()
    }

    #[test]
    fn sanitizer_matches_reference_options() {
        let html = r#"<style>.x{color:red}</style><script>alert(1)</script><div class="x" id="d" onclick="evil()" style="color: blue; font-size:20px">Hi <img src="http://example.com/x.png" alt="remote"><img src="data:image/png;base64,AAAA" width="20"><img src="api/Messages/1/part/2/content"><a href="javascript:evil()">bad</a><a href="https://example.com">ok</a></div>"#;
        let doc = HtmlDocument::parse(html, true);
        assert!(doc.was_sanitized);
        assert!(doc.styles_text.contains("color:red"));
        // Script element and its content removed.
        assert!(find_elements(&doc, "script").is_empty());
        assert!(!doc.to_preview_html(false, false, None).contains("alert(1)"));
        let div = find_elements(&doc, "div")[0];
        assert!(div.attrs.iter().any(|(k, v)| k == "class" && v == "x"));
        assert!(div.attrs.iter().any(|(k, v)| k == "id" && v == "d"));
        assert!(div.attrs.iter().any(|(k, v)| k == "style" && v == "color:blue;font-size:20px"));
        assert!(!div.attrs.iter().any(|(k, _)| k == "onclick"));
        let imgs: Vec<Option<&str>> = find_elements(&doc, "img").iter().map(|img| img.attr("src")).collect();
        assert_eq!(imgs, vec![None, Some("data:image/png;base64,AAAA"), Some("api/Messages/1/part/2/content")]);
        let anchors: Vec<Option<&str>> = find_elements(&doc, "a").iter().map(|a| a.attr("href")).collect();
        assert_eq!(anchors, vec![None, Some("https://example.com")]);

        // Originally clean allowed markup is not reported as sanitized.
        let clean = HtmlDocument::parse(r#"<div class="x" style="color:red">Hi</div>"#, true);
        assert!(!clean.was_sanitized);
        // Style spacing is normalised without counting as sanitisation.
        let clean_spacing = HtmlDocument::parse(r#"<div style="color: red; font-size: 20px">Hi</div>"#, true);
        assert!(!clean_spacing.was_sanitized);
        assert_eq!(find_elements(&clean_spacing, "div")[0].attr("style"), Some("color:red;font-size:20px"));

        // Raw mode keeps disallowed tags/attributes and never reports was_sanitized.
        let raw = HtmlDocument::parse("<script>x</script><div onclick=\"y\" style=\"color:red\">Hi</div>", false);
        assert!(!raw.was_sanitized);
        assert!(!find_elements(&raw, "script").is_empty());
        assert!(find_elements(&raw, "div")[0].attr("onclick").is_some());
    }

    #[test]
    fn sanitizer_preserves_document_tags_and_all_reference_rules() {
        let html = r#"<!DOCTYPE html><html lang="en" dir="ltr" onclick="bad()"><head><meta name="color-scheme" content="light dark"><meta http-equiv="refresh" content="0;url=javascript:evil()"><meta http-equiv="refresh" content="30;url=https://example.com"><title>Title text</title><style>.a { color: red }</style></head><body class="mail" id="b"><div><foo>kept child</foo><textarea><b>drop textarea content</b></textarea><option>drop option</option><xmp>drop xmp</xmp></div><img src="cid:logo" srcset="cid:small 1x, https://bad.test/x 2x, data:image/png;base64,AA== 3x" alt="" title=""><img src="javascript:alert(1)"><a href="cid:logo" name="n" target="_blank">link</a><blockquote cite="https://example.com">q</blockquote><div id="" class="" style="NOT VALID">empty attrs</div><div style="color: red; font-size: 20px !important">styled</div></body></html>"#;
        let doc = HtmlDocument::parse(html, true);
        assert!(doc.was_sanitized);
        let out = doc.to_preview_html(false, false, None);

        let html_el = find_elements(&doc, "html")[0];
        assert_eq!(html_el.attr("lang"), Some("en"));
        assert_eq!(html_el.attr("dir"), Some("ltr"));
        assert_eq!(html_el.attr("onclick"), None);
        let body = find_elements(&doc, "body")[0];
        assert_eq!(body.attr("class"), Some("mail"));
        assert_eq!(body.attr("id"), Some("b"));
        let metas = find_elements(&doc, "meta");
        assert!(metas.iter().any(|m| m.attr("name") == Some("color-scheme") && m.attr("content") == Some("light dark")));
        let refreshes: Vec<&dom::ElementData> = metas.iter().copied()
            .filter(|m| m.attr("http-equiv").map(|v| v.eq_ignore_ascii_case("refresh")).unwrap_or(false))
            .collect();
        assert_eq!(refreshes.len(), 2);
        assert_eq!(refreshes[0].attr("content"), None, "javascript meta refresh content dropped");
        assert_eq!(refreshes[1].attr("content"), Some("30;url=https://example.com"));
        assert!(doc.styles_text.contains(".a { color: red }"));
        assert!(out.contains(".a { color: red }"));
        assert!(out.contains("kept child"));
        assert!(!out.contains("foo>"));
        assert!(!out.contains("drop textarea content"));
        assert!(!out.contains("drop option"));
        assert!(!out.contains("drop xmp"));
        assert!(!out.contains("<title"));

        let imgs = find_elements(&doc, "img");
        assert_eq!(imgs[0].attr("src"), Some("cid:logo"));
        assert_eq!(imgs[0].attr("alt"), Some(""), "empty alt is the one allowedEmptyAttributes entry");
        assert_eq!(imgs[0].attr("title"), None, "empty title is dropped");
        assert_eq!(imgs[0].attr("srcset"), Some("cid:small 1x, data:image/png;base64,AA== 3x"));
        assert_eq!(imgs[1].attr("src"), None, "javascript img src stripped");

        let a = find_elements(&doc, "a")[0];
        assert_eq!(a.attr("href"), None, "cid scheme rejected on a tags");
        assert_eq!(a.attr("name"), Some("n"));
        assert_eq!(a.attr("target"), Some("_blank"));
        let bq = find_elements(&doc, "blockquote")[0];
        assert_eq!(bq.attr("cite"), None);

        let divs = find_elements(&doc, "div");
        assert_eq!(divs[1].attr("id"), None);
        assert_eq!(divs[1].attr("class"), None);
        assert_eq!(divs[1].attr("style"), None);
        assert_eq!(divs[2].attr("style"), Some("color:red;font-size:20px !important"));
        assert!(!out.contains("onclick"));
        assert!(!out.contains("javascript:"));
        assert!(!out.contains("https://bad.test/x"));
    }

    #[test]
    fn sanitizer_matches_reference_srcset_style_and_meta_refresh_details() {
        let cases = [
            ("https://bad.test/x 2x, cid:small 1x", Some("cid:small 1x")),
            ("data:image/png;base64,AA== 3x, cid:small 1x", Some("data:image/png;base64,AA== 3x, cid:small 1x")),
            ("cid:a 1x,cid:b 2x", Some("cid:a 1x, cid:b 2x")),
            ("cid:a 1.5x, data:image/svg+xml,%3Csvg%3E 2x", Some("cid:a 1.5x, data:image/svg+xml,%3Csvg%3E 2x")),
            ("javascript:alert(1) 1x, cid:ok 2x", Some("cid:ok 2x")),
            ("cid:a 1x,", Some("cid:a 1x")),
            ("data:text/plain,hello world 1x", None),
        ];
        for (input, expected) in cases {
            let html = format!(r#"<img srcset="{input}">"#);
            let doc = HtmlDocument::parse(&html, true);
            assert_eq!(find_elements(&doc, "img")[0].attr("srcset"), expected, "srcset {input:?}");
        }

        let styled = HtmlDocument::parse(r#"<div style="COLOR: red; Background-Color: #FFF">x</div>"#, true);
        assert_eq!(find_elements(&styled, "div")[0].attr("style"), Some("COLOR:red;Background-Color:#FFF"));
        assert!(!styled.was_sanitized);

        let meta_only = HtmlDocument::parse(
            r#"<meta http-equiv="refresh" content="0;url=javascript:evil()"><p>ok</p>"#,
            true,
        );
        assert_eq!(find_elements(&meta_only, "meta")[0].attr("content"), None);
        assert!(!meta_only.was_sanitized, "normalized-original also strips disallowed refresh targets");
    }

    #[test]
    fn sanitizer_rejects_internal_wrapper_and_srcset_attribute_names() {
        let html = r#"<div><smtp4dev-html lang="x"><b>inside</b></smtp4dev-html><img src="cid:ok" data-smtp4dev-srcset="cid:evil 1x"></div>"#;
        let doc = HtmlDocument::parse(html, true);
        assert!(doc.was_sanitized);
        assert_eq!(find_elements(&doc, "html").len(), 1, "internal wrapper name cannot create extra html tags");
        assert!(find_elements(&doc, "smtp4dev-html").is_empty());
        assert!(doc.to_preview_html(false, false, None).contains("inside"));
        let img = find_elements(&doc, "img")[0];
        assert_eq!(img.attr("src"), Some("cid:ok"));
        assert_eq!(img.attr("srcset"), None);
    }

    #[test]
    fn preview_document_serializes_sanitized_and_raw_markup() {
        let html = r#"<style>.x{color:red}</style><script>alert(1)</script><div class="x" onclick="evil()">A &amp; B <img src="cid:logo"></div>"#;
        let doc = HtmlDocument::parse(html, true);
        let out = doc.to_preview_html(false, false, Some("http://127.0.0.1:1234/"));
        assert!(out.starts_with("<!DOCTYPE html>"));
        assert!(out.contains("<base href=\"http://127.0.0.1:1234/\" target=\"_blank\">"));
        assert!(out.contains("<style>.x{color:red}</style>"));
        assert!(out.contains("<div class=\"x\">"));
        assert!(out.contains("A &amp; B"));
        assert!(out.contains("cid:logo"));
        assert!(!out.contains("script"));
        assert!(!out.contains("onclick"));

        let raw = HtmlDocument::parse(r#"<script>run()</script><div onclick="evil()">Raw &amp; text</div>"#, false);
        let out = raw.to_preview_html(false, true, None);
        assert!(out.contains("<base target=\"_blank\">"));
        assert!(out.contains("<script>run()</script>"));
        assert!(out.contains("onclick=\"evil()\""));
        assert!(out.contains("html { filter: invert(1); }"));

        let dark = HtmlDocument::parse(
            r#"<meta name="color-scheme" content="light"><style>@media (prefers-color-scheme: dark){body{background:#000}}</style><p>Dark</p>"#,
            true,
        );
        assert!(dark.supports_dark_mode);
        let out = dark.to_preview_html(true, false, None);
        assert!(out.contains("<meta name=\"color-scheme\" content=\"dark light\">"));
        assert!(out.contains("color-scheme: dark light"));
        assert!(!out.contains("content=\"light\""));
    }

    #[test]
    fn dark_mode_detection() {
        let html = r#"<style>@media (prefers-color-scheme: dark){body{background:#000000}}</style><meta name="color-scheme" content="light dark"><p>Hi</p>"#;
        let doc = HtmlDocument::parse(html, true);
        assert!(doc.supports_dark_mode);
        let no_dark = HtmlDocument::parse("<p>Hi</p>", true);
        assert!(!no_dark.supports_dark_mode);
    }

    #[test]
    fn load_preview_image_decodes_data_url() {
        let mut png = Vec::new();
        let img = image::RgbaImage::from_pixel(4, 3, image::Rgba([1, 2, 3, 255]));
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        use base64::Engine as _;
        let data_url = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(&png));
        let loaded = decode_image_bytes(&data_url_bytes(&data_url).expect("data URL bytes")).expect("data URL image");
        assert_eq!((loaded.width, loaded.height), (4, 3));
    }
}
