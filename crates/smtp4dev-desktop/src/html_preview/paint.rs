//! GPUI canvas painting and text shaping for the native HTML preview.
use super::layout::{ApproxMeasurer, DisplayList, DrawItem, TextMeasurer, TextStyle};
use std::cell::RefCell;
use std::collections::HashMap;

use gpui_fluent_ui::{
    AnyElement, Background, BorderStyle as GpuiBorderStyle, Bounds, Corners, Edges, FontStyle, FontWeight, Hsla, IntoElement,
    ParentElement as _, Pixels, Point, RenderImage, ShapedLine, SharedString, StrikethroughStyle,
    Styled as _, TextAlign, TextRun, UnderlineStyle, Window, WindowTextSystem, canvas, font,
    linear_color_stop, linear_gradient, point, px, quad, size,
    PathBuilder,
};

#[derive(Clone, PartialEq, Eq, Hash)]
struct MeasureKey {
    text: String,
    family: String,
    size_bits: u32,
    weight: u16,
    italic: bool,
}

/// Real GPUI text shaper used for HTML layout measurement.
pub struct GpuiMeasurer<'a> {
    text_system: &'a WindowTextSystem,
    cache: RefCell<HashMap<MeasureKey, f32>>,
}

impl<'a> GpuiMeasurer<'a> {
    pub fn new(text_system: &'a WindowTextSystem) -> Self {
        Self { text_system, cache: RefCell::new(HashMap::new()) }
    }
}

#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
fn bundled_preview_font(family: &str, weight: u16) -> (&'static str, u16) {
    // The browser build only has the Fluent bundled faces registered. CSS
    // families such as Times New Roman, Arial and Consolas are not present in
    // the WebAssembly font book, so resolve them to a bundled family instead
    // of letting GPUI panic while shaping the preview.
    let lower = family.to_ascii_lowercase();
    let mono = lower.contains("mono")
        || lower.contains("consolas")
        || lower.contains("courier")
        || lower.contains("menlo")
        || lower.contains("monaco")
        || lower.contains("jetbrains");
    if mono {
        ("JetBrains Mono NL", if weight <= 400 { 400 } else { 700 })
    } else {
        let weight = if weight <= 400 { 400 } else if weight <= 600 { 600 } else { 700 };
        ("Selawik", weight)
    }
}

fn gpui_font(style: &TextStyle) -> gpui_fluent_ui::Font {
    #[cfg(target_arch = "wasm32")]
    let (family, weight) = bundled_preview_font(&style.font_family, style.font_weight);
    #[cfg(not(target_arch = "wasm32"))]
    let (family, weight) = (style.font_family.as_str(), style.font_weight);

    let mut f = font(SharedString::from(family.to_string()));
    f.weight = FontWeight(weight as f32);
    f.style = if style.italic { FontStyle::Italic } else { FontStyle::Normal };
    f
}

#[cfg(test)]
mod tests {
    use super::bundled_preview_font;

    #[test]
    fn css_families_map_to_bundled_wasm_faces() {
        assert_eq!(bundled_preview_font("Times New Roman", 400), ("Selawik", 400));
        assert_eq!(bundled_preview_font("Arial", 700), ("Selawik", 700));
        assert_eq!(bundled_preview_font("Segoe UI", 500), ("Selawik", 600));
        assert_eq!(bundled_preview_font("Consolas", 400), ("JetBrains Mono NL", 400));
        assert_eq!(bundled_preview_font("monospace", 700), ("JetBrains Mono NL", 700));
    }
}

fn shape_plain(text: &str, style: &TextStyle, text_system: &WindowTextSystem) -> Option<ShapedLine> {
    if text.is_empty() || text.contains('\n') {
        return None;
    }
    let color: Hsla = gpui_fluent_ui::rgba(
        ((style.color.r as u32) << 24)
            | ((style.color.g as u32) << 16)
            | ((style.color.b as u32) << 8)
            | style.color.a as u32,
    )
    .into();
    let thickness = px((style.font_size * 0.06).max(1.0));
    let underline = if style.underline {
        Some(UnderlineStyle { thickness, color: Some(color), wavy: false })
    } else {
        None
    };
    let strikethrough = if style.strikethrough {
        Some(StrikethroughStyle { thickness, color: Some(color) })
    } else {
        None
    };
    let bg: Option<Hsla> = style.background_color.map(|c| {
        gpui_fluent_ui::rgba(((c.r as u32) << 24) | ((c.g as u32) << 16) | ((c.b as u32) << 8) | c.a as u32).into()
    });
    let run = TextRun {
        len: text.len(),
        font: gpui_font(style),
        color,
        background_color: bg,
        underline,
        strikethrough,
    };
    Some(text_system.shape_line(SharedString::from(text.to_string()), px(style.font_size), &[run], None))
}

impl<'a> TextMeasurer for GpuiMeasurer<'a> {
    fn measure(&self, text: &str, style: &TextStyle) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        if text.contains('\n') {
            return text
                .split('\n')
                .map(|line| self.measure(line, style))
                .fold(0.0f32, f32::max);
        }
        let key = MeasureKey {
            text: text.to_string(),
            family: style.font_family.clone(),
            size_bits: style.font_size.to_bits(),
            weight: style.font_weight,
            italic: style.italic,
        };
        if let Some(w) = self.cache.borrow().get(&key) {
            return *w;
        }
        let w = shape_plain(text, style, self.text_system)
            .map(|line| f32::from(line.width()))
            .unwrap_or_else(|| ApproxMeasurer.measure(text, style));
        self.cache.borrow_mut().insert(key, w);
        w
    }
}

struct ResolvedItem {
    shaped: Option<ShapedLine>,
    placeholder_line: Option<ShapedLine>,
}

struct ResolvedDisplay {
    display: DisplayList,
    resolved: Vec<ResolvedItem>,
}

fn to_hsla(c: super::style::Color) -> Hsla {
    gpui_fluent_ui::rgba(((c.r as u32) << 24) | ((c.g as u32) << 16) | ((c.b as u32) << 8) | c.a as u32).into()
}

fn color_background(c: super::style::Color) -> Background {
    to_hsla(c).into()
}

fn corners(r: [f32; 4]) -> Corners<Pixels> {
    Corners {
        top_left: px(r[0]),
        top_right: px(r[1]),
        bottom_right: px(r[2]),
        bottom_left: px(r[3]),
    }
}

fn edges(w: [f32; 4]) -> Edges<Pixels> {
    Edges { top: px(w[0]), right: px(w[1]), bottom: px(w[2]), left: px(w[3]) }
}

fn paint_border_side(window: &mut Window, x: f32, y: f32, length: f32, thickness: f32, horizontal: bool, color: super::style::Color, style: super::style::BorderStyle) {
    if thickness <= 0.0 || length <= 0.0 || color.a == 0 {
        return;
    }
    let mut draw_rect = |sx: f32, sy: f32, sw: f32, sh: f32| {
        if sw <= 0.0 || sh <= 0.0 { return; }
        let b = Bounds { origin: point(px(sx), px(sy)), size: size(px(sw), px(sh)) };
        window.paint_quad(quad(b, corners([0.0; 4]), color_background(color), edges([0.0; 4]), Hsla::default(), GpuiBorderStyle::Solid));
    };
    match style {
        super::style::BorderStyle::Dashed | super::style::BorderStyle::Dotted => {
            let dash = if style == super::style::BorderStyle::Dotted { thickness.max(1.0) } else { thickness.max(1.0) * 3.0 };
            let gap = if style == super::style::BorderStyle::Dotted { thickness.max(1.0) } else { thickness.max(1.0) * 2.0 };
            let mut pos = 0.0f32;
            while pos < length {
                let len = dash.min(length - pos);
                if horizontal {
                    draw_rect(x + pos, y, len, thickness);
                } else {
                    draw_rect(x, y + pos, thickness, len);
                }
                pos += dash + gap;
            }
        }
        _ => {
            if horizontal {
                draw_rect(x, y, length, thickness);
            } else {
                draw_rect(x, y, thickness, length);
            }
        }
    }
}

fn paint_resolved(resolved: &ResolvedDisplay, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut gpui_fluent_ui::App) {
    let origin = bounds.origin;
    // Canvas background fills the whole preview viewport.
    let bg_bounds = Bounds {
        origin,
        size: size(px(resolved.display.width), px(resolved.display.height)),
    };
    window.paint_quad(quad(
        bg_bounds,
        corners([0.0; 4]),
        color_background(resolved.display.background),
        edges([0.0; 4]),
        Hsla::default(),
        GpuiBorderStyle::Solid,
    ));

    for (idx, item) in resolved.display.items.iter().enumerate() {
        match item {
            DrawItem::Rect { x, y, w, h, fill, border, radius } => {
                if *w <= 0.0 || *h <= 0.0 {
                    continue;
                }
                let rect_bounds = Bounds { origin: point(origin.x + px(*x), origin.y + px(*y)), size: size(px(*w), px(*h)) };
                let all_same = border.iter().all(|b| b.width == border[0].width && b.color == border[0].color && b.style == border[0].style);
                if all_same && (border[0].style == super::style::BorderStyle::Solid || border[0].width == 0.0) {
                    let fill_bg: Background = match fill {
                        Some(c) => color_background(*c),
                        None => Hsla::default().into(),
                    };
                    window.paint_quad(quad(
                        rect_bounds,
                        corners(*radius),
                        fill_bg,
                        edges([border[0].width, border[1].width, border[2].width, border[3].width]),
                        to_hsla(border[0].color),
                        GpuiBorderStyle::Solid,
                    ));
                } else {
                    if let Some(c) = fill {
                        if c.a > 0 {
                            window.paint_quad(quad(
                                rect_bounds,
                                corners(*radius),
                                color_background(*c),
                                edges([0.0; 4]),
                                Hsla::default(),
                                GpuiBorderStyle::Solid,
                            ));
                        }
                    }
                    // Paint per-side borders as filled quads.
                    let bw = [border[0].width, border[1].width, border[2].width, border[3].width];
                    if border[0].width > 0.0 {
                        paint_border_side(window, *x, *y, *w, bw[0], true, border[0].color, border[0].style);
                    }
                    if border[2].width > 0.0 {
                        paint_border_side(window, *x, *y + *h - bw[2], *w, bw[2], true, border[2].color, border[2].style);
                    }
                    if border[3].width > 0.0 {
                        paint_border_side(window, *x, *y, *h, bw[3], false, border[3].color, border[3].style);
                    }
                    if border[1].width > 0.0 {
                        paint_border_side(window, *x + *w - bw[1], *y, *h, bw[1], false, border[1].color, border[1].style);
                    }
                }
            }
            DrawItem::Text { x, y, width, line_height, text, style } => {
                if let Some(shaped) = &resolved.resolved[idx].shaped {
                    let text_origin = point(origin.x + px(*x), origin.y + px(*y));
                    let _ = shaped.paint(text_origin, px(*line_height), TextAlign::Left, None, window, cx);
                    if style.overline {
                        let b = Bounds {
                            origin: text_origin + point(px(0.0), px((style.font_size * 0.08).max(1.0))),
                            size: size(px(*width), px((style.font_size * 0.06).max(1.0))),
                        };
                        window.paint_quad(quad(b, corners([0.0; 4]), color_background(style.color), edges([0.0; 4]), Hsla::default(), GpuiBorderStyle::Solid));
                    }
                }
                let _ = text;
            }
            DrawItem::Image { x, y, w, h, image } => {
                if *w <= 0.0 || *h <= 0.0 {
                    continue;
                }
                let img_bounds = Bounds { origin: point(origin.x + px(*x), origin.y + px(*y)), size: size(px(*w), px(*h)) };
                let _ = window.paint_image(img_bounds, img_bounds, Corners::default(), image.clone(), 0, false);
            }
            DrawItem::BackgroundImage { x, y, w, h, full_x, full_y, full_w, full_h, image } => {
                if *w <= 0.0 || *h <= 0.0 || *full_w <= 0.0 || *full_h <= 0.0 {
                    continue;
                }
                let vis_bounds = Bounds { origin: point(origin.x + px(*x), origin.y + px(*y)), size: size(px(*w), px(*h)) };
                let full_bounds = Bounds { origin: point(origin.x + px(*full_x), origin.y + px(*full_y)), size: size(px(*full_w), px(*full_h)) };
                let _ = window.paint_image(vis_bounds, full_bounds, Corners::default(), image.clone(), 0, false);
            }
            DrawItem::Gradient { x, y, w, h, gradient } => {
                if *w <= 0.0 || *h <= 0.0 || gradient.stops.is_empty() {
                    continue;
                }
                let gb = Bounds { origin: point(origin.x + px(*x), origin.y + px(*y)), size: size(px(*w), px(*h)) };
                paint_gradient(window, gb, gradient);
            }
            DrawItem::PolygonFill { points, fill } => {
                if points.len() < 3 || !fill.is_visible() {
                    continue;
                }
                let vertices: Vec<Point<Pixels>> = points
                    .iter()
                    .map(|(x, y)| point(origin.x + px(*x), origin.y + px(*y)))
                    .collect();
                let mut builder = PathBuilder::fill();
                builder.add_polygon(&vertices, true);
                if let Ok(path) = builder.build() {
                    window.paint_path(path, color_background(*fill));
                }
            }
            DrawItem::Placeholder { x, y, w, h, fill, border, .. } => {
                if *w <= 0.0 || *h <= 0.0 {
                    continue;
                }
                let rect_bounds = Bounds { origin: point(origin.x + px(*x), origin.y + px(*y)), size: size(px(*w), px(*h)) };
                window.paint_quad(quad(
                    rect_bounds,
                    corners([0.0; 4]),
                    color_background(*fill),
                    edges([1.0, 1.0, 1.0, 1.0]),
                    to_hsla(*border),
                    GpuiBorderStyle::Solid,
                ));
                if let Some(line) = &resolved.resolved[idx].placeholder_line {
                    let _ = line.paint(
                        point(origin.x + px(*x + 4.0), origin.y + px(*y + 2.0)),
                        px(16.0),
                        TextAlign::Left,
                        None,
                        window,
                        cx,
                    );
                }
            }
        }
    }
}

fn lerp_color(a: super::style::Color, b: super::style::Color, t: f32) -> super::style::Color {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round().clamp(0.0, 255.0) as u8;
    super::style::Color {
        r: mix(a.r, b.r), g: mix(a.g, b.g), b: mix(a.b, b.b), a: mix(a.a, b.a),
    }
}

fn sample_gradient_stops(stops: &[super::style::GradientStop], t: f32) -> super::style::Color {
    if stops.is_empty() { return super::style::Color::transparent(); }
    if stops.len() == 1 { return stops[0].color; }
    let t = t.clamp(0.0, 1.0);
    let pos_of = |i: usize| stops[i].pos.unwrap_or(if i == 0 { 0.0 } else if i + 1 == stops.len() { 1.0 } else { i as f32 / (stops.len() - 1) as f32 });
    if t <= pos_of(0) { return stops[0].color; }
    let last = stops.len() - 1;
    if t >= pos_of(last) { return stops[last].color; }
    for i in 0..last {
        let p0 = pos_of(i);
        let p1 = pos_of(i + 1);
        if t >= p0 && t <= p1 {
            let local = if p1 > p0 { (t - p0) / (p1 - p0) } else { 1.0 };
            return lerp_color(stops[i].color, stops[i + 1].color, local);
        }
    }
    stops[last].color
}

fn gradient_t_at(gradient: &super::style::Gradient, u: f32, v: f32, w: f32, h: f32) -> f32 {
    match gradient.kind {
        super::style::GradientKind::Linear => {
            let angle = gradient.angle.to_radians();
            let dx = angle.sin();
            let dy = -angle.cos();
            let line_len = (w * dx.abs() + h * dy.abs()).max(1.0);
            let px = (u - 0.5) * w;
            let py = (v - 0.5) * h;
            (0.5 + (px * dx + py * dy) / line_len).clamp(0.0, 1.0)
        }
        super::style::GradientKind::Radial => {
            let cx = match gradient.radial_position[0] {
                super::style::BackgroundPosition::Pct(p) => p / 100.0,
                super::style::BackgroundPosition::Px(p) => p / w.max(1.0),
            };
            let cy = match gradient.radial_position[1] {
                super::style::BackgroundPosition::Pct(p) => p / 100.0,
                super::style::BackgroundPosition::Px(p) => p / h.max(1.0),
            };
            let ddx = (u - cx) * w;
            let ddy = (v - cy) * h;
            let maxd = ((cx.max(1.0 - cx) * w).powi(2) + (cy.max(1.0 - cy) * h).powi(2)).sqrt().max(1.0);
            ((ddx * ddx + ddy * ddy).sqrt() / maxd).clamp(0.0, 1.0)
        }
    }
}

fn paint_gradient(window: &mut Window, bounds: Bounds<Pixels>, gradient: &super::style::Gradient) {
    use super::style::GradientKind;
    if gradient.kind == GradientKind::Linear && gradient.stops.len() == 2 {
        let s0 = &gradient.stops[0];
        let s1 = &gradient.stops[1];
        let bg = linear_gradient(
            gradient.angle,
            linear_color_stop(to_hsla(s0.color), s0.pos.unwrap_or(0.0)),
            linear_color_stop(to_hsla(s1.color), s1.pos.unwrap_or(1.0)),
        );
        window.paint_quad(quad(bounds, corners([0.0; 4]), bg, edges([0.0; 4]), Hsla::default(), GpuiBorderStyle::Solid));
        return;
    }
    // Multi-stop linear and radial gradients are sampled into a grid of
    // colored quads (GPUI's built-in linear gradient carries two stops).
    let cols = 24usize;
    let rows = 24usize;
    let bw = f32::from(bounds.size.width);
    let bh = f32::from(bounds.size.height);
    let cw = bw / cols as f32;
    let ch = bh / rows as f32;
    for gy in 0..rows {
        for gx in 0..cols {
            let u = (gx as f32 + 0.5) / cols as f32;
            let v = (gy as f32 + 0.5) / rows as f32;
            let t = gradient_t_at(gradient, u, v, bw, bh);
            let color = sample_gradient_stops(&gradient.stops, t);
            if !color.is_visible() { continue; }
            let cell = Bounds {
                origin: point(bounds.origin.x + px(gx as f32 * cw), bounds.origin.y + px(gy as f32 * ch)),
                size: size(px(cw + 0.5), px(ch + 0.5)),
            };
            window.paint_quad(quad(cell, corners([0.0; 4]), color_background(color), edges([0.0; 4]), Hsla::default(), GpuiBorderStyle::Solid));
        }
    }
}

/// Build the GPUI canvas element for a laid-out HTML document.
pub fn render_display(display: DisplayList) -> AnyElement {
    let width = display.width;
    let height = display.height.max(1.0);
    let prepaint_display = display.clone();
    let canvas_el = canvas(
        move |_bounds, window, _cx| {
            let mut resolved: Vec<ResolvedItem> = Vec::with_capacity(prepaint_display.items.len());
            for item in &prepaint_display.items {
                let mut shaped = None;
                let mut placeholder_line = None;
                match item {
                    DrawItem::Text { text, style, .. } => {
                        shaped = shape_plain(text, style, window.text_system());
                    }
                    DrawItem::Placeholder { label, text_color, .. } => {
                        if !label.is_empty() {
                            let style = TextStyle {
                                font_family: "Segoe UI".into(),
                                font_size: 11.0,
                                font_weight: 400,
                                italic: false,
                                color: *text_color,
                                underline: false,
                                strikethrough: false,
                                overline: false,
                                background_color: None,
                                line_height: 14.0,
                                vertical_shift: 0.0,
                            };
                            placeholder_line = shape_plain(label, &style, window.text_system());
                        }
                    }
                    _ => {}
                }
                resolved.push(ResolvedItem { shaped, placeholder_line });
            }
            ResolvedDisplay { display: prepaint_display.clone(), resolved }
        },
        move |_bounds, resolved, window, cx| {
            paint_resolved(&resolved, _bounds, window, cx);
        },
    )
    .w(px(width))
    .h(px(height));
    canvas_el.into_any_element()
}

// Keep imports referenced in helper types.
#[allow(dead_code)]
fn _point_type_hint(_p: Point<Pixels>) {}

#[allow(dead_code)]
fn _image_type_hint(_r: &RenderImage) {}
