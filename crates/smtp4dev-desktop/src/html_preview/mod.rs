//! Native HTML preview: HTML5 parsing, sanitisation matching the reference
//! `sanitize-html` options, CSS cascade and a native GPUI paint backend.
pub mod css;
pub mod dom;
pub mod layout;
pub mod paint;
pub mod style;
pub mod viewport;

use dom::Dom;
use css::Stylesheet;

/// Parsed HTML body with sanitized DOM, stylesheet and dark-mode metadata.
#[derive(Clone)]
pub struct HtmlDocument {
    pub dom: Dom,
    pub sheet: Stylesheet,
    pub styles_text: String,
    pub was_sanitized: bool,
    pub supports_dark_mode: bool,
}

impl HtmlDocument {
    pub fn parse(html: &str, sanitize: bool) -> Self {
        let built = dom::build_dom(html, sanitize);
        let styles_text = dom::collect_style_text(&built.dom);
        let sheet = css::parse_stylesheet(&styles_text);
        let supports_dark_mode = dom::supports_dark_mode(&built.dom, &styles_text);
        Self {
            dom: built.dom,
            sheet,
            styles_text,
            was_sanitized: built.was_sanitized,
            supports_dark_mode,
        }
    }

    pub fn image_sources(&self) -> Vec<String> {
        dom::collect_image_sources(&self.dom, &self.styles_text)
    }
}

// ---------------------------------------------------------------------------
// Inline image decoding
// ---------------------------------------------------------------------------

/// Decode PNG/JPEG/GIF/WebP/BMP bytes into a GPUI render image. GPUI expects
/// BGRA byte order in its RenderImage frames.
pub fn decode_image_bytes(bytes: &[u8]) -> Option<layout::LoadedImage> {
    let img = image::load_from_memory(bytes).ok()?;
    let mut rgba = img.to_rgba8();
    for px in rgba.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    let width = rgba.width();
    let height = rgba.height();
    let frame = image::Frame::new(rgba);
    let render = std::sync::Arc::new(gpui_fluent_ui::RenderImage::new(vec![frame]));
    let mut inverted = img.to_rgba8();
    for px in inverted.chunks_exact_mut(4) {
        px.swap(0, 2);
        px[0] = 255 - px[0];
        px[1] = 255 - px[1];
        px[2] = 255 - px[2];
    }
    let frame_inv = image::Frame::new(inverted);
    let render_inverted = std::sync::Arc::new(gpui_fluent_ui::RenderImage::new(vec![frame_inv]));
    Some(layout::LoadedImage { render, render_inverted, width, height })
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
/// API paths are loaded through the local HTTP client. Remote http(s) URLs are
/// also fetched for unsanitised previews; failures produce a placeholder.
pub async fn load_preview_image(api: &crate::api::Api, src: &str) -> Option<layout::LoadedImage> {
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
    use crate::html_preview::layout::{layout_document, ApproxMeasurer, DisplayList, DrawItem, LoadedImage};
    use crate::html_preview::style::Color;
    use std::collections::HashMap;

    fn lay(html: &str, width: f32, dark: bool, images: &HashMap<String, LoadedImage>) -> (HtmlDocument, DisplayList) {
        let doc = HtmlDocument::parse(html, true);
        let list = layout_document(&doc.dom, &doc.sheet, images, width, dark, &ApproxMeasurer);
        (doc, list)
    }

    fn texts(list: &DisplayList) -> Vec<(String, f32, f32, Color, f32)> {
        list.items.iter().filter_map(|i| match i {
            DrawItem::Text { text, x, y, style, .. } => Some((text.clone(), *x, *y, style.color, style.font_size)),
            _ => None,
        }).collect()
    }

    fn rects(list: &DisplayList) -> Vec<(f32, f32, f32, f32, Option<Color>)> {
        list.items.iter().filter_map(|i| match i {
            DrawItem::Rect { x, y, w, h, fill, .. } if *w > 0.0 && *h > 0.0 => Some((*x, *y, *w, *h, *fill)),
            _ => None,
        }).collect()
    }

    #[test]
    fn sanitizer_matches_reference_options() {
        let html = r#"<style>.x{color:red}</style><script>alert(1)</script><div class="x" id="d" onclick="evil()" style="color: blue; font-size:20px">Hi <img src="http://example.com/x.png" alt="remote"><img src="data:image/png;base64,AAAA" width="20"><img src="api/Messages/1/part/2/content"><a href="javascript:evil()">bad</a><a href="https://example.com">ok</a></div>"#;
        let doc = HtmlDocument::parse(html, true);
        assert!(doc.was_sanitized);
        assert!(doc.styles_text.contains("color:red"));
        // Script element and content removed.
        let mut script_found = false;
        let mut div_attrs: Vec<(String,String)> = Vec::new();
        let mut imgs: Vec<Option<String>> = Vec::new();
        let mut anchors: Vec<Option<String>> = Vec::new();
        for node in &doc.dom.nodes {
            if let dom::NodeKind::Element(el) = &node.kind {
                match el.tag.as_str() {
                    "script" => script_found = true,
                    "div" => div_attrs = el.attrs.clone(),
                    "img" => imgs.push(el.attr("src").map(|s| s.to_string())),
                    "a" => anchors.push(el.attr("href").map(|s| s.to_string())),
                    _ => {}
                }
            }
        }
        assert!(!script_found);
        assert!(div_attrs.iter().any(|(k, v)| k == "class" && v == "x"));
        assert!(div_attrs.iter().any(|(k, v)| k == "id" && v == "d"));
        assert!(div_attrs.iter().any(|(k, v)| k == "style" && v == "color:blue;font-size:20px"));
        assert!(!div_attrs.iter().any(|(k, _)| k == "onclick"));
        assert_eq!(imgs.len(), 3);
        assert_eq!(imgs[0], None, "remote http image src is stripped by the img scheme override");
        assert_eq!(imgs[1].as_deref(), Some("data:image/png;base64,AAAA"));
        assert_eq!(imgs[2].as_deref(), Some("api/Messages/1/part/2/content"));
        assert_eq!(anchors[0], None, "javascript href is stripped");
        assert_eq!(anchors[1].as_deref(), Some("https://example.com"));

        // Originally clean allowed markup is not reported as sanitized.
        let clean = HtmlDocument::parse(r#"<div class="x" style="color:red">Hi</div>"#, true);
        assert!(!clean.was_sanitized);

        // Raw mode keeps disallowed tags/attributes and never reports was_sanitized.
        let raw = HtmlDocument::parse("<script>x</script><div onclick=\"y\" style=\"color:red\">Hi</div>", false);
        assert!(!raw.was_sanitized);
        assert!(raw.dom.nodes.iter().any(|n| matches!(&n.kind, dom::NodeKind::Element(e) if e.tag == "script")));
        assert!(raw.dom.nodes.iter().any(|n| matches!(&n.kind, dom::NodeKind::Element(e) if e.tag == "div" && e.attr("onclick").is_some())));
    }

    #[test]
    fn css_cascade_inheritance_and_specificity() {
        let (_, list) = lay(
            r#"<style>p{color:green}.c{color:red}#x{color:blue}</style><div style="font-size:20px;color:#010203"><p id="x" class="c" style="color:#123456">Hello</p></div>"#,
            400.0, false, &HashMap::new(),
        );
        let t = texts(&list);
        let hello = t.iter().find(|x| x.0 == "Hello").expect("Hello text");
        assert_eq!(hello.3, Color::rgba(0x12, 0x34, 0x56, 255));
        assert_eq!(hello.4, 20.0, "font-size inherits from parent");
        assert!(t[0].1 >= 8.0);

        let (_, list) = lay(
            r#"<style>p{color:green !important}</style><p style="color:red">Imp</p>"#,
            400.0, false, &HashMap::new(),
        );
        let t = texts(&list);
        let imp = t.iter().find(|x| x.0 == "Imp").unwrap();
        assert_eq!(imp.3, Color::rgba(0, 128, 0, 255));

        // Inherited color from span parent; style rules with class and descendant selectors.
        let (_, list) = lay(
            r#"<style>.outer span { color: rgb(10, 20, 30); text-transform: uppercase; }</style><div class="outer"><span>abc</span></div>"#,
            400.0, false, &HashMap::new(),
        );
        let t = texts(&list);
        assert!(t.iter().any(|x| x.0 == "ABC" && x.3 == Color::rgba(10, 20, 30, 255)));
    }

    #[test]
    fn block_box_model_background_border_and_margins() {
        let (_, list) = lay(
            r#"<div style="width:200px;height:100px;background:#ff0000;padding:10px;border:2px solid #0000ff;margin:5px">Hi</div>"#,
            400.0, false, &HashMap::new(),
        );
        let r = rects(&list);
        let box_rect = r.iter().find(|(_, _, _, _, fill)| *fill == Some(Color::rgba(255, 0, 0, 255))).expect("red box");
        // body margin 8 + div margin 5 = 13; content-box 200 wide + padding 20 + border 4 = 224.
        assert!((box_rect.0 - 13.0).abs() < 0.01);
        assert!((box_rect.1 - 13.0).abs() < 0.01);
        assert!((box_rect.2 - 224.0).abs() < 0.01);
        assert!((box_rect.3 - 124.0).abs() < 0.01);
        let t = texts(&list);
        let hi = t.iter().find(|x| x.0 == "Hi").unwrap();
        assert!((hi.1 - 25.0).abs() < 0.01);
        assert!((hi.2 - 25.0).abs() < 0.5, "text top {}", hi.2);
        // Border color/width was applied from the shorthand.
        let border_item = list.items.iter().find_map(|i| match i {
            DrawItem::Rect { border, .. } if border[0].width > 0.0 => Some(border[0].color),
            _ => None,
        });
        assert_eq!(border_item, Some(Color::rgba(0, 0, 255, 255)));
    }

    #[test]
    fn inline_words_wrap_to_multiple_lines() {
        let (_, list) = lay(r#"<div style="width:100px">aaaa bbbb cccc dddd</div>"#, 400.0, false, &HashMap::new());
        let t = texts(&list);
        let ys: std::collections::BTreeSet<i32> = t.iter().map(|x| x.2.round() as i32).collect();
        assert!(ys.len() >= 2, "expected wrapped text lines, got texts {:?}", t);
        let aaaa = t.iter().find(|x| x.0 == "aaaa").unwrap();
        let dddd = t.iter().find(|x| x.0 == "dddd").unwrap();
        assert!(dddd.2 > aaaa.2);
    }

    #[test]
    fn table_cells_distribute_width_and_backgrounds() {
        let (_, list) = lay(
            r#"<table style="width:100%;border-collapse:collapse"><tr><td style="width:50%;background:#ff0000">A</td><td style="background:#0000ff">B</td></tr></table>"#,
            400.0, false, &HashMap::new(),
        );
        let r = rects(&list);
        let red = r.iter().find(|(_, _, _, _, f)| *f == Some(Color::rgba(255, 0, 0, 255))).expect("red cell");
        let blue = r.iter().find(|(_, _, _, _, f)| *f == Some(Color::rgba(0, 0, 255, 255))).expect("blue cell");
        assert!((red.2 - 192.0).abs() < 1.0, "red width {}", red.2);
        assert!((blue.2 - 192.0).abs() < 1.0, "blue width {}", blue.2);
        assert!((red.0 - 8.0).abs() < 0.2);
        assert!((blue.0 - 200.0).abs() < 0.2);
        let t = texts(&list);
        assert!(t.iter().any(|x| x.0 == "A"));
        assert!(t.iter().any(|x| x.0 == "B"));
    }

    #[test]
    fn flex_row_grows_items_with_gap() {
        let (_, list) = lay(
            r#"<div style="display:flex;width:300px;gap:10px"><div style="flex:1;background:#ff0000">A</div><div style="flex:1;background:#0000ff">B</div></div>"#,
            400.0, false, &HashMap::new(),
        );
        let r = rects(&list);
        let red = r.iter().find(|(_, _, _, _, f)| *f == Some(Color::rgba(255, 0, 0, 255))).expect("red flex item");
        let blue = r.iter().find(|(_, _, _, _, f)| *f == Some(Color::rgba(0, 0, 255, 255))).expect("blue flex item");
        assert!((red.2 - 145.0).abs() < 1.0, "red width {}", red.2);
        assert!((blue.2 - 145.0).abs() < 1.0, "blue width {}", blue.2);
        assert!((blue.0 - 163.0).abs() < 1.0, "blue x {}", blue.0);
        assert!((red.1 - 8.0).abs() < 0.2);
        assert!((red.3 - blue.3).abs() < 0.2, "stretch heights should match: {} vs {}", red.3, blue.3);
    }

    #[test]
    fn absolute_positioning_and_float_wrapping() {
        let (_, list) = lay(
            r#"<div style="position:relative;width:200px;height:100px"><div style="position:absolute;left:20px;top:30px;width:50px;height:20px;background:#ff0000"></div></div>"#,
            400.0, false, &HashMap::new(),
        );
        let r = rects(&list);
        let red = r.iter().find(|(_, _, _, _, f)| *f == Some(Color::rgba(255, 0, 0, 255))).unwrap();
        assert!((red.0 - 28.0).abs() < 0.01);
        assert!((red.1 - 38.0).abs() < 0.01);
        assert!((red.2 - 50.0).abs() < 0.01);
        assert!((red.3 - 20.0).abs() < 0.01);

        let (_, list) = lay(
            r#"<div style="width:300px"><div style="float:left;width:50px;height:30px;background:#ff0000"></div><span>Hello world</span></div>"#,
            400.0, false, &HashMap::new(),
        );
        let r = rects(&list);
        let red = r.iter().find(|(_, _, _, _, f)| *f == Some(Color::rgba(255, 0, 0, 255))).unwrap();
        assert!((red.0 - 8.0).abs() < 0.01);
        let t = texts(&list);
        let hello = t.iter().find(|x| x.0 == "Hello").unwrap();
        assert!(hello.1 >= 58.0 - 0.01, "text should wrap beside float, x={}", hello.1);
    }

    #[test]
    fn lists_markers_inline_blocks_and_display_none() {
        let (_, list) = lay(
            r#"<ul><li>First</li><li>Second</li></ul><ol><li>One</li></ol><p style="display:none">Hidden</p><div style="width:300px"><span style="display:inline-block;padding:5px;background:#ff0000">Hi</span></div>"#,
            400.0, false, &HashMap::new(),
        );
        let t = texts(&list);
        assert!(t.iter().any(|x| x.0 == "•"));
        assert!(t.iter().any(|x| x.0 == "1."));
        assert!(t.iter().any(|x| x.0 == "First"));
        assert!(!t.iter().any(|x| x.0 == "Hidden"));
        let r = rects(&list);
        let inline = r.iter().find(|(_, _, w, _, f)| *f == Some(Color::rgba(255, 0, 0, 255)) && *w < 100.0).expect("shrink-to-fit inline block");
        assert!(inline.2 > 15.0 && inline.2 < 60.0, "inline block width {}", inline.2);
    }

    #[test]
    fn dark_mode_detection_and_media_query() {
        let html = r#"<style>@media (prefers-color-scheme: dark){body{background:#000000}}</style><meta name="color-scheme" content="light dark"><p>Hi</p>"#;
        let (doc, light) = lay(html, 400.0, false, &HashMap::new());
        assert!(doc.supports_dark_mode);
        assert_eq!(light.background, Color::white());
        let (_, dark) = lay(html, 400.0, true, &HashMap::new());
        assert_eq!(dark.background, Color::black());
    }

    #[test]
    fn inline_image_data_url_and_size() {
        let mut png = Vec::new();
        let img = image::RgbaImage::from_pixel(20, 10, image::Rgba([200, 30, 40, 255]));
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        use base64::Engine as _;
        let data_url = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(&png));
        let decoded = decode_image_bytes(&png).expect("decode png");
        assert_eq!((decoded.width, decoded.height), (20, 10));

        let mut images = HashMap::new();
        images.insert(data_url.clone(), decoded);
        let html = format!(r#"<p style="width:400px">Before <img src="{}" alt="pic"> After</p>"#, data_url);
        let (_, list) = lay(&html, 800.0, false, &images);
        let img_item = list.items.iter().find_map(|i| match i {
            DrawItem::Image { x, y, w, h, .. } => Some((*x, *y, *w, *h)),
            _ => None,
        }).expect("inline image item");
        assert!((img_item.2 - 20.0).abs() < 0.01);
        assert!((img_item.3 - 10.0).abs() < 0.01);
        let t = texts(&list);
        let before = t.iter().find(|x| x.0 == "Before").unwrap();
        let after = t.iter().find(|x| x.0 == "After").unwrap();
        assert!(img_item.0 > before.1);
        assert!(after.1 >= img_item.0 + 20.0 - 0.02);
        assert_eq!(before.2, after.2, "image and text share the same line");

        // Missing image renders a placeholder box with alt label.
        let html = r#"<p><img src="api/Messages/1/part/2/content" alt="broken" width="30" height="15"></p>"#;
        let (_, list) = lay(html, 400.0, false, &HashMap::new());
        assert!(list.items.iter().any(|i| matches!(i, DrawItem::Placeholder { label, w, h, .. } if label == "broken" && (*w - 30.0).abs() < 0.01 && (*h - 15.0).abs() < 0.01)));
    }

    #[test]
    fn css_variables_calc_units_keyframes_and_comments() {
        let (_, list) = lay(
            r#"<style>
                /* comment with { braces } and "quotes" */
                :root { --brand: #112233; --pad: 6px; }
                @keyframes spin { from { color: red; } to { color: blue; } }
                .card { width: calc(100% - 40px); padding: var(--pad); color: var(--brand); background: #ffffff; margin: 0 auto; font-size: 1.25rem; }
            </style><div class="card">Card</div>"#,
            400.0, false, &HashMap::new(),
        );
        let r = rects(&list);
        let card = r.iter().find(|(_, _, w, _, _)| *w > 300.0).expect("card rect");
        // body content 384; width calc(100% - 40px) against containing 384 => 344.
        assert!((card.2 - 356.0).abs() < 1.0, "card border width {}", card.2);
        let t = texts(&list);
        let card_text = t.iter().find(|x| x.0 == "Card").unwrap();
        assert_eq!(card_text.3, Color::rgba(0x11, 0x22, 0x33, 255));
        assert_eq!(card_text.4, 20.0, "1.25rem = 20px");
    }

    #[test]
    fn css_grid_columns_gap_and_span() {
        let (_, list) = lay(
            r#"<div style="display:grid;grid-template-columns:100px 1fr;gap:10px;width:300px">
                <div style="background:#ff0000;height:40px">A</div>
                <div style="background:#0000ff;height:30px">B</div>
                <div style="grid-column: span 2;background:#009900;height:20px">C</div>
            </div>"#,
            400.0, false, &HashMap::new(),
        );
        let r = rects(&list);
        let red = r.iter().find(|(_, _, _, _, f)| *f == Some(Color::rgba(255, 0, 0, 255))).expect("red item");
        let blue = r.iter().find(|(_, _, _, _, f)| *f == Some(Color::rgba(0, 0, 255, 255))).expect("blue item");
        let green = r.iter().find(|(_, _, _, _, f)| *f == Some(Color::rgba(0, 153, 0, 255))).expect("green item");
        assert!((red.0 - 8.0).abs() < 0.01 && (red.2 - 100.0).abs() < 0.01, "red {:?}", red);
        assert!((blue.0 - 118.0).abs() < 0.01 && (blue.2 - 190.0).abs() < 0.01, "blue {:?}", blue);
        assert!((green.0 - 8.0).abs() < 0.01 && (green.2 - 300.0).abs() < 0.01, "green {:?}", green);
        assert!((green.1 - 58.0).abs() < 0.01, "spanning item wraps to row 2: {:?}", green);
    }

    #[test]
    fn css_grid_auto_repeat_minmax_wraps_items() {
        let html = r#"<div style="display:grid;grid-template-columns:repeat(auto-fill,minmax(80px,1fr));gap:10px;width:300px">
            <div style="background:#ff0000;height:20px">1</div>
            <div style="background:#00ff00;height:20px">2</div>
            <div style="background:#0000ff;height:20px">3</div>
            <div style="background:#ffff00;height:20px">4</div>
        </div>"#;
        let (_, list) = lay(html, 400.0, false, &HashMap::new());
        let r = rects(&list);
        let red = r.iter().find(|(_, _, _, _, f)| *f == Some(Color::rgba(255, 0, 0, 255))).unwrap();
        let green = r.iter().find(|(_, _, _, _, f)| *f == Some(Color::rgba(0, 255, 0, 255))).unwrap();
        let blue = r.iter().find(|(_, _, _, _, f)| *f == Some(Color::rgba(0, 0, 255, 255))).unwrap();
        let yellow = r.iter().find(|(_, _, _, _, f)| *f == Some(Color::rgba(255, 255, 0, 255))).unwrap();
        // Three columns fit: (300 - 2*10) / 3 = 93.33, fourth item wraps to row 2.
        assert!((red.2 - 93.33).abs() < 0.1, "red width {}", red.2);
        assert!((green.0 - red.0 - red.2 - 10.0).abs() < 0.1);
        assert!((blue.0 - green.0 - green.2 - 10.0).abs() < 0.1);
        assert!((yellow.0 - red.0).abs() < 0.01 && yellow.1 > red.1 + 20.0, "yellow wraps: {:?}", yellow);
    }

    #[test]
    fn css_linear_gradient_and_shorthand_with_size_and_repeat() {
        let (_, list) = lay(
            r#"<div style="width:200px;height:50px;background:#ffffff linear-gradient(to right, #ff0000, #0000ff) no-repeat center / cover">G</div>"#,
            400.0, false, &HashMap::new(),
        );
        let g = list.items.iter().find_map(|i| match i {
            DrawItem::Gradient { x, y, w, h, gradient } => Some((*x, *y, *w, *h, gradient.clone())),
            _ => None,
        }).expect("gradient item");
        assert!((g.2 - 200.0).abs() < 0.01 && (g.3 - 50.0).abs() < 0.01);
        assert_eq!(g.4.kind, crate::html_preview::style::GradientKind::Linear);
        assert!((g.4.angle - 90.0).abs() < 0.01, "angle {}", g.4.angle);
        assert_eq!(g.4.stops.len(), 2);
        assert_eq!(g.4.stops[0].color, Color::rgba(255, 0, 0, 255));
        assert_eq!(g.4.stops[1].color, Color::rgba(0, 0, 255, 255));
        assert_eq!(g.4.stops[0].pos, Some(0.0));
        assert_eq!(g.4.stops[1].pos, Some(1.0));
        // Multi-stop gradient retains all stops.
        let (_, list) = lay(
            r#"<div style="width:100px;height:20px;background-image:linear-gradient(45deg, red 0%, lime 25%, blue 100%)"></div>"#,
            400.0, false, &HashMap::new(),
        );
        let stops = list.items.iter().find_map(|i| match i {
            DrawItem::Gradient { gradient, .. } => Some(gradient.stops.clone()),
            _ => None,
        }).unwrap();
        assert_eq!(stops.len(), 3);
        assert!((stops[1].pos.unwrap() - 0.25).abs() < 0.001);
    }

    #[test]
    fn css_background_size_repeat_and_position() {
        let mut png = Vec::new();
        let img = image::RgbaImage::from_pixel(10, 10, image::Rgba([10, 120, 30, 255]));
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        use base64::Engine as _;
        let data_url = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(&png));
        let mut images = HashMap::new();
        images.insert(data_url.clone(), decode_image_bytes(&png).unwrap());

        let (_, list) = lay(
            &format!(r#"<div style="width:100px;height:60px;background-image:url('{}');background-repeat:no-repeat;background-size:20px 20px;background-position:right bottom"></div>"#, data_url),
            400.0, false, &images,
        );
        let bg = list.items.iter().find_map(|i| match i {
            DrawItem::BackgroundImage { x, y, w, h, .. } => Some((*x, *y, *w, *h)),
            _ => None,
        }).expect("positioned bg");
        // body margin 8; box 100x60 at (8,8); 20x20 tile at right/bottom => (88,48).
        assert!((bg.0 - 88.0).abs() < 0.01 && (bg.1 - 48.0).abs() < 0.01, "bg {:?}", bg);
        assert!((bg.2 - 20.0).abs() < 0.01 && (bg.3 - 20.0).abs() < 0.01);

        // Repeat tiles the 20x20 image: 5x3 = 15 tiles.
        let (_, list) = lay(
            &format!(r#"<div style="width:100px;height:60px;background-image:url('{}');background-repeat:repeat;background-size:20px 20px"></div>"#, data_url),
            400.0, false, &images,
        );
        let tiles: Vec<(f32, f32, f32, f32)> = list.items.iter().filter_map(|i| match i {
            DrawItem::BackgroundImage { x, y, w, h, .. } if *w > 0.0 => Some((*x, *y, *w, *h)),
            _ => None,
        }).collect();
        assert_eq!(tiles.len(), 15);
        assert!((tiles[0].0 - 8.0).abs() < 0.01 && (tiles[0].1 - 8.0).abs() < 0.01);
        assert!((tiles[14].0 - 88.0).abs() < 0.01 && (tiles[14].1 - 48.0).abs() < 0.01);

        // Cover scales 10x10 to 100x100 and clips vertically to the 60px box.
        let (_, list) = lay(
            &format!(r#"<div style="width:100px;height:60px;background-image:url('{}');background-size:cover;background-repeat:no-repeat"></div>"#, data_url),
            400.0, false, &images,
        );
        let info = list.items.iter().find_map(|i| match i {
            DrawItem::BackgroundImage { x, y, w, h, full_x, full_y, full_w, full_h, .. } => Some((*x, *y, *w, *h, *full_x, *full_y, *full_w, *full_h)),
            _ => None,
        }).expect("cover bg");
        assert!((info.2 - 100.0).abs() < 0.01 && (info.3 - 60.0).abs() < 0.01, "visible {:?}", info);
        assert!((info.6 - 100.0).abs() < 0.01 && (info.7 - 100.0).abs() < 0.01, "full tile {:?}", info);
    }

    #[test]
    fn css_transform_translate_scale_and_clip_path() {
        let (_, list) = lay(
            r#"<div style="width:100px;height:40px;background:#ff0000;transform:translate(10px,5px)"></div>"#,
            400.0, false, &HashMap::new(),
        );
        let red = rects(&list).into_iter().find(|r| r.4 == Some(Color::rgba(255, 0, 0, 255))).unwrap();
        assert!((red.0 - 18.0).abs() < 0.01 && (red.1 - 13.0).abs() < 0.01, "translated {:?}", red);
        assert!((red.2 - 100.0).abs() < 0.01 && (red.3 - 40.0).abs() < 0.01);

        let (_, list) = lay(
            r#"<div style="width:100px;height:40px;background:#ff0000;transform:scale(2);transform-origin:left top"></div>"#,
            400.0, false, &HashMap::new(),
        );
        let red = rects(&list).into_iter().find(|r| r.4 == Some(Color::rgba(255, 0, 0, 255))).unwrap();
        assert!((red.0 - 8.0).abs() < 0.01 && (red.1 - 8.0).abs() < 0.01, "scaled origin {:?}", red);
        assert!((red.2 - 200.0).abs() < 0.01 && (red.3 - 80.0).abs() < 0.01, "scaled size {:?}", red);

        let (_, list) = lay(
            r#"<div style="width:100px;height:60px;background:#ff0000;clip-path:inset(10px 20px 5px 15px)"></div>"#,
            400.0, false, &HashMap::new(),
        );
        let red = rects(&list).into_iter().find(|r| r.4 == Some(Color::rgba(255, 0, 0, 255))).unwrap();
        assert!((red.0 - 23.0).abs() < 0.01 && (red.1 - 18.0).abs() < 0.01, "clip origin {:?}", red);
        assert!((red.2 - 65.0).abs() < 0.01 && (red.3 - 45.0).abs() < 0.01, "clip size {:?}", red);

        let (_, list) = lay(
            r#"<div style="width:100px;height:60px;background:#ff0000;clip-path:circle(25% at 50% 50%)"></div>"#,
            400.0, false, &HashMap::new(),
        );
        let circle = list.items.iter().find_map(|i| match i {
            DrawItem::PolygonFill { points, fill } if *fill == Color::rgba(255, 0, 0, 255) => Some(points),
            _ => None,
        }).expect("circle-clipped fill item");
        assert_eq!(circle.len(), 64);
        let bbox = (
            circle.iter().map(|p| p.0).fold(f32::INFINITY, f32::min),
            circle.iter().map(|p| p.1).fold(f32::INFINITY, f32::min),
            circle.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max),
            circle.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max),
        );
        // Radius is 25% of min(100,60)=15, centered at (58,38).
        assert!((bbox.0 - 43.0).abs() < 0.01 && (bbox.1 - 23.0).abs() < 0.01, "circle bbox {:?}", bbox);
        assert!((bbox.2 - 73.0).abs() < 0.01 && (bbox.3 - 53.0).abs() < 0.01);

        let (_, list) = lay(
            r#"<div style="width:100px;height:60px;background:#00aa44;clip-path:ellipse(50% 25% at 50% 50%)"></div>"#,
            400.0, false, &HashMap::new(),
        );
        let ellipse = list.items.iter().find_map(|i| match i {
            DrawItem::PolygonFill { points, fill } if *fill == Color::rgba(0, 170, 68, 255) => Some(points),
            _ => None,
        }).expect("ellipse-clipped fill item");
        assert_eq!(ellipse.len(), 64);
        let bbox = (
            ellipse.iter().map(|p| p.0).fold(f32::INFINITY, f32::min),
            ellipse.iter().map(|p| p.1).fold(f32::INFINITY, f32::min),
            ellipse.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max),
            ellipse.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max),
        );
        assert!((bbox.0 - 8.0).abs() < 0.01 && (bbox.1 - 23.0).abs() < 0.01, "ellipse bbox {:?}", bbox);
        assert!((bbox.2 - 108.0).abs() < 0.01 && (bbox.3 - 53.0).abs() < 0.01);

        let (_, list) = lay(
            r#"<div style="width:100px;height:60px;background:#ff0000;clip-path:polygon(50% 0,100% 100%,0 100%)"></div>"#,
            400.0, false, &HashMap::new(),
        );
        let triangle = list.items.iter().find_map(|i| match i {
            DrawItem::PolygonFill { points, fill } if *fill == Color::rgba(255, 0, 0, 255) => Some(points),
            _ => None,
        }).expect("polygon-clipped fill item");
        assert_eq!(triangle.len(), 3);
        assert_eq!(triangle[0], (58.0, 8.0));
        assert_eq!(triangle[1], (108.0, 68.0));
        assert_eq!(triangle[2], (8.0, 68.0));
    }

    #[test]
    fn css_background_image_is_painted() {
        let mut png = Vec::new();
        let img = image::RgbaImage::from_pixel(8, 8, image::Rgba([10, 120, 30, 255]));
        image::DynamicImage::ImageRgba8(img)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        use base64::Engine as _;
        let data_url = format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(&png));
        let mut images = HashMap::new();
        images.insert(data_url.clone(), decode_image_bytes(&png).unwrap());
        let html = format!(r#"<div style="width:120px;height:60px;background:#0000ff url({}) no-repeat center/cover;border:1px solid #ff0000">X</div>"#, data_url);
        let (_, list) = lay(&html, 400.0, false, &images);
        let bg = list.items.iter().find_map(|i| match i {
            DrawItem::BackgroundImage { x, y, w, h, .. } => Some((*x, *y, *w, *h)),
            _ => None,
        }).expect("background image item");
        assert!(bg.2 > 100.0 && bg.3 > 40.0);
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
