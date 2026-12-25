//! Native HTML/CSS box layout engine producing a compact display list for
//! GPUI canvas painting. It implements the CSS box model, block and inline
//! formatting contexts, floats, flexbox, HTML tables, positioning, lists,
//! backgrounds/borders and inline images.
use super::css::{compute_all_styles, MediaContext, Stylesheet};
use super::dom::{Dom, NodeKind};
use super::style::*;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct LoadedImage {
    pub render: Arc<gpui_fluent_ui::RenderImage>,
    pub render_inverted: Arc<gpui_fluent_ui::RenderImage>,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug)]
pub struct TextStyle {
    pub font_family: String,
    pub font_size: f32,
    pub font_weight: u16,
    pub italic: bool,
    pub color: Color,
    pub underline: bool,
    pub strikethrough: bool,
    pub overline: bool,
    pub background_color: Option<Color>,
    pub line_height: f32,
    /// Positive values raise the glyph baseline (super / positive length).
    pub vertical_shift: f32,
}

impl TextStyle {
    pub fn from_style(
        style: &ComputedStyle,
        inherited_decoration: TextDecoration,
        inherited_inline_bg: Option<Color>,
        opacity: f32,
    ) -> Self {
        let dec = TextDecoration {
            underline: style.text_decoration.underline || inherited_decoration.underline,
            line_through: style.text_decoration.line_through || inherited_decoration.line_through,
            overline: style.text_decoration.overline || inherited_decoration.overline,
        };
        let shift = match style.vertical_align {
            VerticalAlign::Super => style.font_size * 0.35,
            VerticalAlign::Sub => -style.font_size * 0.2,
            VerticalAlign::Length(v) => v,
            _ => 0.0,
        };
        let bg = style.background_color.or(inherited_inline_bg);
        Self {
            font_family: style.font_family.clone(),
            font_size: style.font_size,
            font_weight: style.font_weight,
            italic: matches!(style.font_style, FontStyleKind::Italic),
            color: style.color.with_alpha(opacity),
            underline: dec.underline,
            strikethrough: dec.line_through,
            overline: dec.overline,
            background_color: bg.map(|c| c.with_alpha(opacity)),
            line_height: style.line_height_px().max(1.0),
            vertical_shift: shift,
        }
    }
    pub fn approx_ascent(&self) -> f32 {
        (self.line_height - self.font_size) / 2.0 + self.font_size * 0.8
    }
    pub fn approx_descent(&self) -> f32 {
        (self.line_height - self.font_size) / 2.0 + self.font_size * 0.2
    }
}

#[derive(Clone, Copy, Debug)]
pub struct BorderPaint {
    pub width: f32,
    pub color: Color,
    pub style: BorderStyle,
}

#[derive(Clone)]
pub enum DrawItem {
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        fill: Option<Color>,
        border: [BorderPaint; 4],
        radius: [f32; 4],
    },
    Text {
        x: f32,
        y: f32,
        width: f32,
        line_height: f32,
        text: String,
        style: TextStyle,
    },
    Image {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        image: Arc<gpui_fluent_ui::RenderImage>,
    },
    Placeholder {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: String,
        fill: Color,
        border: Color,
        text_color: Color,
    },
    BackgroundImage {
        /// Visible/clipped destination rectangle.
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        /// Full destination image bounds (used to crop partially visible tiles).
        full_x: f32,
        full_y: f32,
        full_w: f32,
        full_h: f32,
        image: Arc<gpui_fluent_ui::RenderImage>,
    },
    Gradient {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        gradient: Gradient,
    },
    /// Vector-clipped solid background generated for a CSS `clip-path: polygon()`.
    PolygonFill {
        points: Vec<(f32, f32)>,
        fill: Color,
    },
}

#[derive(Clone)]
pub struct DisplayList {
    pub width: f32,
    pub height: f32,
    pub background: Color,
    pub items: Vec<DrawItem>,
}

/// Text measurement abstraction. Production uses GPUI's real text shaper; unit
/// tests use a deterministic monospace estimate.
pub trait TextMeasurer {
    fn measure(&self, text: &str, style: &TextStyle) -> f32;
}

pub struct ApproxMeasurer;

impl TextMeasurer for ApproxMeasurer {
    fn measure(&self, text: &str, style: &TextStyle) -> f32 {
        let factor = if style.font_weight >= 600 { 0.60 } else { 0.54 };
        let mut max_w = 0.0f32;
        for line in text.split('\n') {
            let w: f32 = line
                .chars()
                .map(|c| if c == ' ' { 0.30 } else if c.is_ascii_punctuation() { 0.45 } else if !c.is_ascii() { 1.0 } else { factor })
                .sum::<f32>()
                * style.font_size;
            max_w = max_w.max(w);
        }
        max_w
    }
}

pub fn layout_document(
    dom: &Dom,
    sheet: &Stylesheet,
    images: &HashMap<String, LoadedImage>,
    viewport_width: f32,
    dark: bool,
    measurer: &dyn TextMeasurer,
) -> DisplayList {
    layout_document_with_options(dom, sheet, images, viewport_width, dark, false, measurer)
}

/// Layout variant used by the preview toolbar when dark mode is forced by
/// inverting a message that does not advertise dark-mode support.
pub fn layout_document_with_options(
    dom: &Dom,
    sheet: &Stylesheet,
    images: &HashMap<String, LoadedImage>,
    viewport_width: f32,
    dark: bool,
    invert: bool,
    measurer: &dyn TextMeasurer,
) -> DisplayList {
    let media = MediaContext { dark, width: viewport_width, height: 600.0, root_font_size: 16.0 };
    let styles = compute_all_styles(dom, sheet, &media);
    let root_node = dom.html.or(dom.body).unwrap_or(dom.document);
    let root_style = dom
        .element(root_node)
        .and_then(|_| styles.get(&root_node).cloned())
        .unwrap_or_else(ComputedStyle::initial);

    let mut ctx = LayoutCtx {
        invert,
        dom,
        styles: &styles,
        images,
        measurer,
        viewport_width,
        viewport_height: 600.0,
        items: Vec::new(),
        pending_abs: Vec::new(),
    };
    let mut floats: Vec<FloatInfo> = Vec::new();
    let result = layout_block(
        &mut ctx,
        root_node,
        &root_style,
        Containing { x: 0.0, width: viewport_width, height: None },
        0.0,
        None,
        None,
        1.0,
        false,
        true,
        &mut floats,
        None,
        0.0,
    );

    // Canvas background: html background, else body background, else white.
    let html_bg = dom.html.and_then(|h| styles.get(&h)).and_then(|s| s.background_color);
    let body_bg = dom.body.and_then(|b| styles.get(&b)).and_then(|s| s.background_color);
    let background = html_bg.or(body_bg).unwrap_or(Color::white());

    let height = (result.border_y + result.border_height).max(1.0);
    let mut list = DisplayList {
        width: viewport_width,
        height,
        background,
        items: ctx.items,
    };
    if invert {
        invert_display_list(&mut list);
    }
    list
}

// ---------------------------------------------------------------------------
// Layout context and helper types
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
struct Containing {
    x: f32,
    width: f32,
    height: Option<f32>,
}

#[derive(Clone, Debug)]
struct BoxResult {
    border_x: f32,
    border_y: f32,
    border_width: f32,
    border_height: f32,
    content_x: f32,
    content_y: f32,
    content_width: f32,
    content_height: f32,
    margin: [f32; 4],
    outer_width: f32,
}

#[derive(Clone, Debug)]
struct FloatInfo {
    side: FloatSide,
    outer_left: f32,
    outer_right: f32,
    outer_top: f32,
    outer_bottom: f32,
}

#[derive(Clone, Debug)]
struct PendingAbs {
    node: usize,
    static_x: f32,
    static_y: f32,
    opacity: f32,
    hidden: bool,
}

struct LayoutCtx<'a> {
    invert: bool,
    dom: &'a Dom,
    styles: &'a HashMap<usize, ComputedStyle>,
    images: &'a HashMap<String, LoadedImage>,
    measurer: &'a dyn TextMeasurer,
    viewport_width: f32,
    viewport_height: f32,
    items: Vec<DrawItem>,
    pending_abs: Vec<PendingAbs>,
}

impl<'a> LayoutCtx<'a> {
    fn style_of(&self, node: usize) -> Option<&ComputedStyle> {
        self.styles.get(&node)
    }
}

fn resolve_height_size(size: Size, containing: Containing) -> Option<f32> {
    match size {
        Size::Auto => None,
        Size::Px(v) => Some(v),
        Size::Pct(p) => containing.height.map(|h| h * p / 100.0),
        Size::Calc { px, pct } => containing.height.map(|h| px + h * pct / 100.0),
    }
}

fn initial_containing_height(cont: Containing) -> Option<f32> {
    cont.height
}

/// Compute border-box width for an element with an explicit `width` property
/// (or forced border width). Returns `(border_width, content_width)`.
fn explicit_width_pair(style: &ComputedStyle, containing_width: f32, spec: f32, forced_border_box: bool) -> (f32, f32) {
    let pad_val = |p: Size| match p {
        Size::Px(v) => v.max(0.0),
        Size::Pct(p) => containing_width * p / 100.0,
        Size::Calc { px, pct } => (px + containing_width * pct / 100.0).max(0.0),
        Size::Auto => 0.0,
    };
    let pad_border = pad_val(style.padding[1]) + pad_val(style.padding[3])
        + style.border[1].effective_width() + style.border[3].effective_width();
    if forced_border_box || matches!(style.box_sizing, BoxSizing::BorderBox) {
        let bw = spec;
        let cw = (bw - pad_border).max(0.0);
        (bw, cw)
    } else {
        let cw = spec.max(0.0);
        (cw + pad_border, cw)
    }
}

fn clamp_width(style: &ComputedStyle, containing_width: f32, border_w: f32, content_w: f32) -> (f32, f32) {
    let (mut bw, mut cw) = (border_w, content_w);
    if !style.max_width.is_auto() {
        if let Some(max_w) = style.max_width.resolve_width(containing_width) {
            if bw > max_w {
                bw = max_w.max(0.0);
                cw = (bw - (border_w - content_w)).max(0.0);
            }
        }
    }
    if !style.min_width.is_auto() {
        if let Some(min_w) = style.min_width.resolve_width(containing_width) {
            if bw < min_w {
                bw = min_w.max(0.0);
                cw = (bw - (border_w - content_w)).max(0.0);
            }
        }
    }
    (bw, cw)
}

fn clamp_height(style: &ComputedStyle, containing: Containing, border_h: f32, content_h: f32) -> (f32, f32) {
    let (mut bh, mut ch) = (border_h, content_h);
    if !style.max_height.is_auto() {
        if let Some(max_h) = resolve_height_size(style.max_height, containing) {
            if bh > max_h {
                bh = max_h.max(0.0);
                ch = (bh - (border_h - content_h)).max(0.0);
            }
        }
    }
    if !style.min_height.is_auto() {
        if let Some(min_h) = resolve_height_size(style.min_height, containing) {
            if bh < min_h {
                bh = min_h.max(0.0);
                ch = (bh - (border_h - content_h)).max(0.0);
            }
        }
    }
    (bh, ch)
}

fn border_paints(style: &ComputedStyle, current_color: Color, opacity: f32) -> [BorderPaint; 4] {
    let mut out: [BorderPaint; 4] = std::array::from_fn(|_| BorderPaint { width: 0.0, color: Color::transparent(), style: BorderStyle::None });
    for i in 0..4 {
        let side = &style.border[i];
        let w = side.effective_width();
        if w > 0.0 {
            let c = side.color.unwrap_or(current_color).with_alpha(opacity);
            out[i] = BorderPaint { width: w, color: c, style: side.style };
        }
    }
    out
}

fn corner_radii(style: &ComputedStyle, w: f32, h: f32) -> [f32; 4] {
    let mut out = [0.0f32; 4];
    for i in 0..4 {
        let mut r = style.border_radius[i];
        if style.border_radius_pct[i] > 0.0 {
            // CSS percentages for border-radius resolve horizontally against
            // width and vertically against height; use min for circular corners.
            r = r.max(style.border_radius_pct[i] / 100.0 * w.min(h));
        }
        let limit = if i == 0 || i == 2 { w.min(h) } else { w.min(h) };
        out[i] = r.clamp(0.0, (limit / 2.0).max(0.0));
    }
    out
}

fn effective_visibility(style: &ComputedStyle, hidden: bool) -> bool {
    match style.visibility {
        Visibility::Visible => false,
        Visibility::Hidden | Visibility::Collapse => true,
    }
    .max(hidden)
}

// ---------------------------------------------------------------------------
// Preferred (intrinsic) widths
// ---------------------------------------------------------------------------

fn preferred_content_width(ctx: &mut LayoutCtx, node: usize, style: &ComputedStyle, available_width: f32) -> f32 {
    if matches!(style.display, Display::None) {
        return 0.0;
    }
    match &ctx.dom.nodes[node].kind {
        NodeKind::Text(text) => {
            let tstyle = TextStyle::from_style(style, style.text_decoration, style.background_color, 1.0);
            let collapsed = collapse_for_measure(text, style.white_space);
            ctx.measurer.measure(&collapsed, &tstyle)
        }
        NodeKind::Element(el) => {
            // Replaced elements.
            if el.tag == "img" {
                return image_intrinsic_outer_width(ctx, node, style);
            }
            // Explicit width on inline-block/flex/table items.
            match style.display {
                Display::Flex | Display::InlineFlex => {
                    let mut total = 0.0f32;
                    let children: Vec<usize> = ctx.dom.nodes[node].children.clone();
                    let mut first = true;
                    for child in children {
                        if matches!(&ctx.dom.nodes[child].kind, NodeKind::Text(t) if t.trim().is_empty()) && is_whitespace_text(&ctx.dom.nodes[child]) {
                            continue;
                        }
                        let cstyle = child_style_or_anonymous(ctx, child, style);
                        if matches!(cstyle.display, Display::None) || matches!(cstyle.position, Position::Absolute | Position::Fixed) || matches!(cstyle.float, FloatSide::Left | FloatSide::Right) {
                            continue;
                        }
                        let w = preferred_border_width(ctx, child, &cstyle, available_width);
                        if !first { total += style.column_gap; }
                        total += w;
                        first = false;
                    }
                    total
                }
                Display::Table | Display::InlineTable => {
                    table_preferred_content_width(ctx, node, style, available_width)
                }
                _ => {
                    // Normal block/inline container: max-content of children.
                    let children: Vec<usize> = ctx.dom.nodes[node].children.clone();
                    let mut max_line = 0.0f32;
                    let mut cur_line = 0.0f32;
                    let mut has_block = false;
                    let mut block_max = 0.0f32;
                    for child in children {
                        let (is_block, cstyle) = match &ctx.dom.nodes[child].kind {
                            NodeKind::Text(_) => (false, style.clone()),
                            NodeKind::Element(_) => {
                                let Some(cs) = ctx.styles.get(&child).cloned() else { continue };
                                if matches!(cs.display, Display::None) { continue; }
                                (cs.display.is_block_level(), cs)
                            }
                            _ => continue,
                        };
                        if matches!(cstyle.position, Position::Absolute | Position::Fixed) {
                            continue;
                        }
                        if is_block || matches!(cstyle.float, FloatSide::Left | FloatSide::Right) {
                            // Flush inline line.
                            if cur_line > 0.0 {
                                max_line = max_line.max(cur_line);
                                cur_line = 0.0;
                            }
                            has_block = true;
                            let w = preferred_border_width(ctx, child, &cstyle, available_width);
                            let margins = cstyle.resolved_margin(available_width);
                            block_max = block_max.max(w + margins[1] + margins[3]);
                        } else {
                            let w = inline_preferred_width(ctx, child, &cstyle, available_width);
                            cur_line += w;
                        }
                    }
                    if cur_line > 0.0 { max_line = max_line.max(cur_line); }
                    if has_block { max_line.max(block_max) } else { max_line }
                }
            }
        }
        _ => 0.0,
    }
}

fn child_style_or_anonymous(ctx: &LayoutCtx, child: usize, parent_style: &ComputedStyle) -> ComputedStyle {
    ctx.styles.get(&child).cloned().unwrap_or_else(|| {
        let mut s = ComputedStyle::inherited_from(parent_style);
        s.display = Display::Block;
        s
    })
}

fn is_whitespace_text(node: &super::dom::DomNode) -> bool {
    matches!(&node.kind, NodeKind::Text(t) if t.trim().is_empty())
}

fn collapse_for_measure(text: &str, ws: WhiteSpace) -> String {
    match ws {
        WhiteSpace::Pre | WhiteSpace::PreWrap => text.to_string(),
        WhiteSpace::PreLine => text.replace(['\r', '\t'], " "),
        _ => {
            let mut out = String::new();
            let mut prev_space = false;
            for c in text.chars() {
                if c.is_whitespace() {
                    if !prev_space {
                        out.push(' ');
                        prev_space = true;
                    }
                } else {
                    out.push(c);
                    prev_space = false;
                }
            }
            out.trim().to_string()
        }
    }
}

/// Preferred border-box width of an inline-level child when measuring inline
/// max-content width.
fn inline_preferred_width(ctx: &mut LayoutCtx, node: usize, style: &ComputedStyle, available_width: f32) -> f32 {
    match &ctx.dom.nodes[node].kind {
        NodeKind::Text(text) => {
            let tstyle = TextStyle::from_style(style, style.text_decoration, style.background_color, 1.0);
            let collapsed = collapse_for_measure(text, style.white_space);
            ctx.measurer.measure(&collapsed, &tstyle)
        }
        NodeKind::Element(el) => {
            if el.tag == "br" {
                return 0.0;
            }
            match style.display {
                Display::None => 0.0,
                Display::InlineBlock | Display::InlineFlex | Display::InlineGrid | Display::InlineTable => {
                    let margins = style.resolved_margin(available_width);
                    let bw = preferred_border_width(ctx, node, style, available_width);
                    bw + margins[1].max(0.0) + margins[3].max(0.0)
                }
                _ => {
                    // Regular inline element: sum its inline children widths.
                    let children: Vec<usize> = ctx.dom.nodes[node].children.clone();
                    let mut total = 0.0f32;
                    for child in children {
                        let cstyle = match &ctx.dom.nodes[child].kind {
                            NodeKind::Text(_) => style.clone(),
                            _ => match ctx.styles.get(&child).cloned() {
                                Some(cs) => cs,
                                None => continue,
                            },
                        };
                        if matches!(cstyle.display, Display::None) { continue; }
                        if cstyle.display.is_block_level() {
                            total = total.max(preferred_border_width(ctx, child, &cstyle, available_width));
                        } else {
                            total += inline_preferred_width(ctx, child, &cstyle, available_width);
                        }
                    }
                    total
                }
            }
        }
        _ => 0.0,
    }
}

/// Preferred border-box width for a block/flex/table element (used for
/// shrink-to-fit sizes of floats, inline-blocks and absolutely positioned
/// boxes). Includes box-sizing effects of explicit widths but not margins.
fn preferred_border_width(ctx: &mut LayoutCtx, node: usize, style: &ComputedStyle, available_width: f32) -> f32 {
    if matches!(style.display, Display::None) {
        return 0.0;
    }
    if !style.width.is_auto() {
        if let Some(spec) = style.width.resolve_width(available_width) {
            let (bw, _) = explicit_width_pair(style, available_width, spec, false);
            let (bw, _) = clamp_width(style, available_width, bw, (bw - (bw - bw)).max(0.0));
            return bw.max(0.0);
        }
    }
    let content = preferred_content_width(ctx, node, style, available_width);
    let pval = |p: Size| match p { Size::Px(v) => v.max(0.0), Size::Pct(p) => available_width * p / 100.0, Size::Calc { px, pct } => px + available_width * pct / 100.0, Size::Auto => 0.0 };
    let pad_border = pval(style.padding[1]) + pval(style.padding[3])
        + style.border[1].effective_width() + style.border[3].effective_width();
    let mut bw = content + pad_border;
    if !style.max_width.is_auto() {
        if let Some(m) = style.max_width.resolve_width(available_width) { bw = bw.min(m); }
    }
    if !style.min_width.is_auto() {
        if let Some(m) = style.min_width.resolve_width(available_width) { bw = bw.max(m); }
    }
    bw.max(0.0)
}

// Image helpers -----------------------------------------------------------------

fn image_src(style: &ComputedStyle, img: &super::dom::ElementData) -> Option<String> {
    img.attr("src").map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn image_content_size(ctx: &LayoutCtx, node: usize, style: &ComputedStyle, containing_width: f32, containing: Containing) -> (f32, f32, bool) {
    let Some(el) = ctx.dom.element(node) else { return (0.0, 0.0, false) };
    let src = image_src(style, el);
    let loaded = src.as_ref().and_then(|s| ctx.images.get(s));
    let (mut nat_w, mut nat_h, mut is_loaded) = match loaded {
        Some(img) => (img.width as f32, img.height as f32, true),
        None => (20.0, 20.0, false),
    };
    let mut w_opt: Option<f32> = None;
    let mut h_opt: Option<f32> = None;
    if !style.width.is_auto() {
        w_opt = style.width.resolve_width(containing_width);
    }
    if !style.height.is_auto() {
        h_opt = resolve_height_size(style.height, containing);
    }
    let (w, h) = match (w_opt, h_opt) {
        (Some(w), Some(h)) => (w, h),
        (Some(w), None) => {
            let h = if nat_w > 0.0 { w * nat_h / nat_w } else { nat_h };
            (w, h)
        }
        (None, Some(h)) => {
            let w = if nat_h > 0.0 { h * nat_w / nat_h } else { nat_w };
            (w, h)
        }
        (None, None) => (nat_w, nat_h),
    };
    let mut w = w;
    let mut h = h;
    // max-width: 100% (and other max-width constraints) scale preserving ratio.
    if !style.max_width.is_auto() {
        if let Some(max_w) = style.max_width.resolve_width(containing_width) {
            if w > max_w && w > 0.0 {
                let scale = max_w / w;
                w = max_w;
                h *= scale;
            }
        }
    }
    if !style.min_width.is_auto() {
        if let Some(min_w) = style.min_width.resolve_width(containing_width) {
            if w < min_w && w > 0.0 {
                let scale = min_w / w;
                w = min_w;
                h *= scale;
            }
        }
    }
    (w.max(0.0), h.max(0.0), is_loaded)
}

fn image_intrinsic_outer_width(ctx: &mut LayoutCtx, node: usize, style: &ComputedStyle) -> f32 {
    let (cw, _, _) = image_content_size(ctx, node, style, 1000.0, Containing { x: 0.0, width: 1000.0, height: None });
    let margins = style.resolved_margin(1000.0);
    let pad_border = 0.0; // approximate without viewport context: padding percent rare
    let _ = pad_border;
    let pad = match style.padding[1] { Size::Px(v) => v.max(0.0), _ => 0.0 } + match style.padding[3] { Size::Px(v) => v.max(0.0), _ => 0.0 };
    let bw = style.border[1].effective_width() + style.border[3].effective_width();
    cw + pad + bw + margins[1].max(0.0) + margins[3].max(0.0)
}

// ---------------------------------------------------------------------------
// Main block layout
// ---------------------------------------------------------------------------

fn layout_block(
    ctx: &mut LayoutCtx,
    node: usize,
    style_in: &ComputedStyle,
    cont: Containing,
    border_y: f32,
    force_width: Option<f32>,
    force_height: Option<f32>,
    opacity_parent: f32,
    hidden_parent: bool,
    root_abs_containing: bool,
    floats: &mut Vec<FloatInfo>,
    list_marker: Option<String>,
    content_top_offset: f32,
) -> BoxResult {
    let style = style_in.clone();
    if matches!(style.display, Display::None) {
        return BoxResult {
            border_x: cont.x, border_y, border_width: 0.0, border_height: 0.0,
            content_x: cont.x, content_y: border_y, content_width: 0.0, content_height: 0.0,
            margin: [0.0; 4], outer_width: 0.0,
        };
    }
    let opacity = (opacity_parent * style.opacity).clamp(0.0, 1.0);
    let paint_enabled = !(hidden_parent && style.visibility != Visibility::Visible) && style.visibility == Visibility::Visible;
    let hidden = effective_visibility(&style, hidden_parent);
    let abs_scope_start = ctx.pending_abs.len();
    let start_idx = ctx.items.len();
    // Reserve the background/border and background-image slots so later
    // insertions never shift inline-block item ranges recorded for children.
    ctx.items.push(DrawItem::Rect {
        x: 0.0, y: 0.0, w: 0.0, h: 0.0,
        fill: None,
        border: std::array::from_fn(|_| BorderPaint { width: 0.0, color: Color::transparent(), style: BorderStyle::None }),
        radius: [0.0; 4],
    });
    let bg_image_slot = ctx.items.len();
    ctx.items.push(DrawItem::Rect {
        x: 0.0, y: 0.0, w: 0.0, h: 0.0,
        fill: None,
        border: std::array::from_fn(|_| BorderPaint { width: 0.0, color: Color::transparent(), style: BorderStyle::None }),
        radius: [0.0; 4],
    });

    let margins_raw = style.resolved_margin(cont.width);
    let margins = [margins_raw[0], margins_raw[1], margins_raw[2], margins_raw[3]];
    let padding = style.resolved_padding(cont.width);
    let border_w = style.border_widths();
    let pad_border_x = padding[1] + padding[3] + border_w[1] + border_w[3];
    let pad_border_y = padding[0] + padding[2] + border_w[0] + border_w[2];

    // ---- Horizontal sizing ----
    let is_table = matches!(style.display, Display::Table | Display::InlineTable);
    let (mut border_width, mut content_width);
    let mut ml = margins[1];
    let mut mr = margins[3];
    let auto_ml = style.margin[3].is_auto();
    let auto_mr = style.margin[1].is_auto();
    if let Some(fw) = force_width {
        let (bw, cw) = explicit_width_pair(&style, cont.width, fw, true);
        let (bw, cw) = clamp_width(&style, cont.width, bw, cw);
        border_width = bw;
        content_width = cw;
    } else if let Some(spec) = style.width.resolve_width(cont.width) {
        let (bw, cw) = explicit_width_pair(&style, cont.width, spec, false);
        let (bw, cw) = clamp_width(&style, cont.width, bw, cw);
        border_width = bw;
        content_width = cw;
    } else if is_table {
        // Auto table width: shrink-to-fit based on column content.
        let avail = (cont.width - margins[1] - margins[3] - pad_border_x).max(0.0);
        let natural = table_preferred_content_width(ctx, node, &style, avail);
        let (bw, cw) = explicit_width_pair(&style, cont.width, natural, false);
        let (bw, cw) = clamp_width(&style, cont.width, bw, cw);
        border_width = bw;
        content_width = cw;
    } else {
        let avail_content = cont.width - margins[1] - margins[3] - pad_border_x;
        let cw = avail_content.max(0.0);
        let bw = cw + pad_border_x;
        let (bw, cw) = clamp_width(&style, cont.width, bw, cw);
        border_width = bw;
        content_width = cw;
    }

    // Auto horizontal margins.
    let remaining = cont.width - border_width - ml - mr;
    if auto_ml && auto_mr {
        let half = (remaining / 2.0).max(0.0);
        ml = half;
        mr = remaining - half;
        if mr < 0.0 { mr = 0.0; }
    } else if auto_ml {
        ml = remaining.max(0.0);
    } else if auto_mr {
        mr = remaining.max(0.0);
    }
    let border_x = cont.x + ml;
    let content_x = border_x + border_w[3] + padding[3];
    let border_top_pad = border_y + border_w[0] + padding[0] + content_top_offset;

    // ---- Height sizing ----
    let mut fixed_border_height: Option<f32> = None;
    let mut content_h_spec: Option<f32> = None;
    if let Some(fh) = force_height {
        fixed_border_height = Some(fh.max(0.0));
        content_h_spec = Some((fh - pad_border_y).max(0.0));
    } else if let Some(spec) = resolve_height_size(style.height, cont) {
        let (bw_h, cw_h) = explicit_height_pair(&style, spec, cont.width);
        fixed_border_height = Some(bw_h);
        content_h_spec = Some(cw_h);
    }
    let _ = initial_containing_height(cont);

    // ---- Content layout ----
    let content_rect = Containing { x: content_x, width: content_width, height: cont.height };
    let mut content_height: f32;
    match style.display {
        Display::Flex | Display::InlineFlex => {
            let h = layout_flex_children(ctx, node, &style, content_x, border_top_pad, content_width, content_h_spec, opacity, hidden, abs_scope_start);
            content_height = h;
        }
        Display::Grid | Display::InlineGrid => {
            let h = layout_grid_children(ctx, node, &style, content_x, border_top_pad, content_width, content_h_spec, opacity, hidden, abs_scope_start);
            content_height = h;
        }
        Display::Table | Display::InlineTable => {
            let h = layout_table(ctx, node, &style, content_x, border_top_pad, content_width, content_h_spec, opacity, hidden, abs_scope_start);
            content_height = h;
        }
        _ => {
            let mut local_floats_active = false;
            let _ = &mut local_floats_active;
            let h = layout_normal_children(ctx, node, &style, content_x, border_top_pad, content_width, content_h_spec, opacity, hidden, floats, abs_scope_start);
            content_height = h;
        }
    }

    // Apply fixed / min / max heights.
    let mut border_height: f32;
    if let Some(spec_bh) = fixed_border_height {
        border_height = spec_bh;
        content_height = content_h_spec.unwrap_or((border_height - pad_border_y).max(0.0));
    } else {
        let bh_raw = content_height + pad_border_y;
        let (bh, ch) = clamp_height(&style, cont, bh_raw, content_height);
        border_height = bh;
        content_height = ch;
    }
    // Recompute content_h_spec for percentage children now that height is known?
    // Children were laid out above; CSS percentage heights in auto-height
    // parents resolve to auto which matches our containing.height=None.

    // Fill the reserved background/border slot (background paints before descendants).
    let bg = if paint_enabled { style.background_color.map(|c| c.with_alpha(opacity)) } else { None };
    let borders = if paint_enabled { border_paints(&style, style.color, opacity) } else { [BorderPaint { width: 0.0, color: Color::transparent(), style: BorderStyle::None }; 4] };
    let radii = corner_radii(&style, border_width, border_height);
    if bg.is_some() || borders.iter().any(|b| b.width > 0.0) {
        ctx.items[start_idx] = DrawItem::Rect {
            x: border_x,
            y: border_y,
            w: border_width,
            h: border_height,
            fill: bg,
            border: borders,
            radius: radii,
        };
    }
    if paint_enabled {
        emit_background_items(
            ctx, &style, opacity, border_x, border_y, border_width, border_height, border_w, bg_image_slot,
        );
    }

    // List marker.
    let content_bottom = border_top_pad + content_height;
    if let Some(marker) = &list_marker {
        if paint_enabled && style.visibility == Visibility::Visible && matches!(style.display, Display::ListItem) && !marker.is_empty() {
            let tstyle = TextStyle::from_style(&style, style.text_decoration, None, opacity);
            let mw = ctx.measurer.measure(marker, &tstyle);
            let marker_x = border_x - mw.max(style.font_size * 0.6) - 4.0;
            let marker_x = marker_x.min(content_x - mw - 4.0).max(0.0);
            let line_h = tstyle.line_height;
            let y = border_top_pad + ((tstyle.approx_ascent() + tstyle.approx_descent() - line_h) / 2.0).min(0.0);
            ctx.items.push(DrawItem::Text {
                x: marker_x,
                y,
                width: mw,
                line_height: line_h,
                text: marker.clone(),
                style: tstyle,
            });
        }
    }

    // Drain absolute descendants when this box is the containing block.
    let is_containing_block = root_abs_containing || !matches!(style.position, Position::Static);
    if is_containing_block && ctx.pending_abs.len() > abs_scope_start {
        let pending: Vec<PendingAbs> = ctx.pending_abs.drain(abs_scope_start..).collect();
        let cb = Containing {
            x: border_x + border_w[3],
            width: content_width + padding[1] + padding[3],
            height: Some(content_height + padding[0] + padding[2]),
        };
        let cb_y = border_top_pad - padding[0];
        for p in pending {
            layout_absolute(ctx, p, cb, cb_y);
        }
    }

    // Relative positioning shifts the whole rendered subtree.
    let (mut rel_dx, mut rel_dy) = (0.0f32, 0.0f32);
    if matches!(style.position, Position::Relative) {
        let (dx, dy) = relative_offset(&style, cont, content_width, content_height, pad_border_x, pad_border_y, border_width, border_height);
        rel_dx = dx;
        rel_dy = dy;
        if dx != 0.0 || dy != 0.0 {
            for item in &mut ctx.items[start_idx..] {
                shift_item(item, dx, dy);
            }
        }
    }
    apply_transform_and_clip(
        ctx, &style, start_idx, border_x + rel_dx, border_y + rel_dy, border_width, border_height,
    );

    let _ = content_bottom;
    BoxResult {
        border_x,
        border_y,
        border_width,
        border_height,
        content_x,
        content_y: border_top_pad,
        content_width,
        content_height,
        margin: [margins[0], ml, margins[2], mr],
        outer_width: border_width + ml + mr,
    }
}

fn explicit_height_pair(style: &ComputedStyle, spec: f32, containing_width: f32) -> (f32, f32) {
    let pad_val = |p: Size| match p {
        Size::Px(v) => v.max(0.0),
        Size::Pct(p) => containing_width * p / 100.0,
        Size::Calc { px, pct } => (px + containing_width * pct / 100.0).max(0.0),
        Size::Auto => 0.0,
    };
    let pad_border_y = pad_val(style.padding[0]) + pad_val(style.padding[2])
        + style.border[0].effective_width() + style.border[2].effective_width();
    if matches!(style.box_sizing, BoxSizing::BorderBox) {
        (spec.max(0.0), (spec - pad_border_y).max(0.0))
    } else {
        (spec.max(0.0) + pad_border_y, spec.max(0.0))
    }
}

fn relative_offset(style: &ComputedStyle, cont: Containing, content_width: f32, _content_height: f32, _pbx: f32, _pby: f32, _bw: f32, _bh: f32) -> (f32, f32) {
    let left_px = style.left.resolve_width(cont.width);
    let right_px = style.right.resolve_width(cont.width);
    let dx = if let Some(l) = left_px { l } else if let Some(r) = right_px { -r } else { 0.0 };
    let top_px = resolve_height_size(style.top, cont);
    let bottom_px = resolve_height_size(style.bottom, cont);
    let dy = if let Some(t) = top_px { t } else if let Some(b) = bottom_px { -b } else { 0.0 };
    (dx, dy)
}

fn shift_item(item: &mut DrawItem, dx: f32, dy: f32) {
    match item {
        DrawItem::Rect { x, y, .. } => { *x += dx; *y += dy; }
        DrawItem::Text { x, y, .. } => { *x += dx; *y += dy; }
        DrawItem::Image { x, y, .. } => { *x += dx; *y += dy; }
        DrawItem::Placeholder { x, y, .. } => { *x += dx; *y += dy; }
        DrawItem::BackgroundImage { x, y, full_x, full_y, .. } => {
            *x += dx; *y += dy; *full_x += dx; *full_y += dy;
        }
        DrawItem::Gradient { x, y, .. } => { *x += dx; *y += dy; }
        DrawItem::PolygonFill { points, .. } => {
            for (x, y) in points {
                *x += dx;
                *y += dy;
            }
        }
    }
}

fn layout_absolute(ctx: &mut LayoutCtx, p: PendingAbs, cb: Containing, cb_y: f32) {
    let Some(style) = ctx.styles.get(&p.node).cloned() else { return };
    if matches!(style.display, Display::None) {
        return;
    }
    let opacity = (p.opacity * style.opacity).clamp(0.0, 1.0);
    let hidden = p.hidden && style.visibility == Visibility::Visible;
    let margins = style.resolved_margin(cb.width);
    let ml = margins[1];
    let mr = margins[3];
    let mt = margins[0];
    let mb = margins[2];
    let left = style.left.resolve_width(cb.width);
    let right = style.right.resolve_width(cb.width);
    let top = resolve_height_size(style.top, cb);
    let bottom = resolve_height_size(style.bottom, cb);

    let force_w: Option<f32> = if style.width.is_auto() {
        if let (Some(l), Some(r)) = (left, right) {
            Some((cb.width - l - r - ml - mr).max(0.0))
        } else {
            let avail = cb.width - left.unwrap_or(0.0) - right.unwrap_or(0.0) - ml - mr;
            let mut w = preferred_border_width(ctx, p.node, &style, cb.width.max(1.0));
            if !style.max_width.is_auto() {
                if let Some(m) = style.max_width.resolve_width(cb.width) { w = w.min(m); }
            }
            Some(w.min(avail.max(0.0)))
        }
    } else {
        None
    };

    let force_h: Option<f32> = if style.height.is_auto() {
        if let (Some(t), Some(b)) = (top, bottom) {
            cb.height.map(|ch| (ch - t - b - mt - mb).max(0.0))
        } else {
            None
        }
    } else {
        None
    };

    let start = ctx.items.len();
    let mut local_floats: Vec<FloatInfo> = Vec::new();
    let res = layout_block(
        ctx,
        p.node,
        &style,
        Containing { x: 0.0, width: cb.width, height: cb.height },
        0.0,
        force_w,
        force_h,
        opacity,
        hidden,
        false,
        &mut local_floats,
        None,
        0.0,
    );
    let end = ctx.items.len();

    let desired_x = if let Some(l) = left {
        cb.x + l + ml
    } else if let Some(r) = right {
        cb.x + cb.width - r - mr - res.border_width
    } else {
        p.static_x + ml
    };
    let desired_y = if let Some(t) = top {
        cb_y + t + mt
    } else if let Some(b) = bottom {
        cb_y + cb.height.unwrap_or(0.0) - b - mb - res.border_height
    } else {
        p.static_y + mt
    };
    let dx = desired_x - res.border_x;
    let dy = desired_y - res.border_y;
    if dx != 0.0 || dy != 0.0 {
        for item in &mut ctx.items[start..end] {
            shift_item(item, dx, dy);
        }
    }
}

// ---------------------------------------------------------------------------
// Normal flow children
// ---------------------------------------------------------------------------

fn layout_normal_children(
    ctx: &mut LayoutCtx,
    parent: usize,
    parent_style: &ComputedStyle,
    content_x: f32,
    content_y: f32,
    content_width: f32,
    content_height_spec: Option<f32>,
    opacity: f32,
    hidden: bool,
    floats: &mut Vec<FloatInfo>,
    _abs_scope_start: usize,
) -> f32 {
    let parent_tag = ctx.dom.tag(parent).unwrap_or("").to_string();
    let child_ids: Vec<usize> = ctx.dom.nodes[parent].children.clone();
    let floats_start = floats.len();
    let mut cursor = 0.0f32; // relative to content_y; bottom of previous border box
    let mut prev_mb = 0.0f32;
    let mut has_prev_block = false;
    let mut has_any = false;
    let mut list_counter: i32 = 0;
    let mut i = 0usize;

    while i < child_ids.len() {
        let child = child_ids[i];
        match &ctx.dom.nodes[child].kind {
            NodeKind::Text(text) => {
                let text = text.clone();
                if text.trim().is_empty() {
                    // Whitespace-only text: ignore entirely in block flow.
                    i += 1;
                    continue;
                }
                // Inline group starting with text.
                let (group, next_i) = collect_inline_group(ctx, &child_ids, i);
                let top_gap = if has_prev_block { prev_mb } else { 0.0 };
                let start_y = content_y + cursor + top_gap;
                let h = layout_inline_group(ctx, &group, parent_style, content_x, start_y, content_width, opacity, hidden, floats);
                cursor = (start_y - content_y) + h;
                prev_mb = 0.0;
                has_prev_block = true;
                has_any = true;
                if h > 0.0 {}
                i = next_i;
            }
            NodeKind::Element(el) => {
                let Some(cstyle) = ctx.styles.get(&child).cloned() else { i += 1; continue; };
                if matches!(cstyle.display, Display::None) { i += 1; continue; }
                let inner_start = ctx.pending_abs.len();
                if matches!(cstyle.position, Position::Absolute | Position::Fixed) {
                    ctx.pending_abs.push(PendingAbs {
                        node: child,
                        static_x: content_x + 0.0,
                        static_y: content_y + cursor,
                        opacity,
                        hidden,
                    });
                    let _ = inner_start;
                    i += 1;
                    continue;
                }
                if matches!(cstyle.float, FloatSide::Left | FloatSide::Right) {
                    // Float is out of normal flow; lay it out and record it.
                    layout_float(ctx, child, &cstyle, content_x, content_y + cursor, content_width, opacity, hidden, floats);
                    has_any = true;
                    i += 1;
                    continue;
                }
                if !cstyle.display.is_block_level() {
                    let (group, next_i) = collect_inline_group(ctx, &child_ids, i);
                    let top_gap = if has_prev_block { prev_mb } else { 0.0 };
                    let start_y = content_y + cursor + top_gap;
                    let h = layout_inline_group(ctx, &group, parent_style, content_x, start_y, content_width, opacity, hidden, floats);
                    cursor = (start_y - content_y) + h;
                    prev_mb = 0.0;
                    has_prev_block = true;
                    has_any = true;
                    i = next_i;
                    continue;
                }
                // Block-level child.
                let _ = el;
                let cm = cstyle.resolved_margin(content_width);
                let mt = cm[0];
                let mb = cm[2];
                // Clear property.
                let mut clear_y = cursor;
                if let Some(clear) = cstyle.clear {
                    for f in floats.iter() {
                        let matches_side = match clear {
                            FloatSide::Left => f.side == FloatSide::Left,
                            FloatSide::Right => f.side == FloatSide::Right || f.side == FloatSide::Left,
                            FloatSide::None => false,
                        };
                        if matches_side {
                            clear_y = clear_y.max(f.outer_bottom - content_y);
                        }
                    }
                }
                let top_gap = if has_prev_block { prev_mb.max(mt) } else { mt };
                let border_y = content_y + clear_y + top_gap;
                let marker = if matches!(cstyle.display, Display::ListItem) {
                    make_list_marker(&cstyle, &parent_tag, &mut list_counter)
                } else {
                    None
                };
                let child_cont = Containing { x: content_x, width: content_width, height: content_height_spec };
                let res = layout_block(
                    ctx,
                    child,
                    &cstyle,
                    child_cont,
                    border_y,
                    None,
                    None,
                    opacity,
                    hidden,
                    false,
                    floats,
                    marker,
                    0.0,
                );
                cursor = (border_y - content_y) + res.border_height;
                prev_mb = mb;
                has_prev_block = true;
                has_any = true;
                i += 1;
            }
            _ => { i += 1; }
        }
    }

    let mut height = if has_any { cursor + prev_mb } else { 0.0 };
    // Include floats belonging to this block formatting context so following
    // content does not overlap them and the parent background wraps them.
    for f in &floats[floats_start..] {
        if f.outer_bottom > content_y {
            height = height.max(f.outer_bottom - content_y);
        }
    }
    height.max(0.0)
}

fn make_list_marker(style: &ComputedStyle, parent_tag: &str, counter: &mut i32) -> Option<String> {
    let ty = style.list_style_type;
    if matches!(ty, ListStyleType::None) {
        return None;
    }
    if matches!(ty, ListStyleType::Disc | ListStyleType::Circle | ListStyleType::Square) {
        return Some(match ty {
            ListStyleType::Circle => "◦".into(),
            ListStyleType::Square => "▪".into(),
            _ => "•".into(),
        });
    }
    if parent_tag == "ol" || !matches!(parent_tag, "ul" | "menu") {
        *counter += 1;
    } else if parent_tag == "ol" {
        *counter += 1;
    } else if matches!(parent_tag, "ul" | "menu") {
        *counter += 1;
    }
    let n = (*counter).max(1);
    Some(match ty {
        ListStyleType::Decimal => format!("{n}."),
        ListStyleType::DecimalLeadingZero => format!("{n:02}."),
        ListStyleType::LowerAlpha => format!("{}.", alpha_num(n).to_ascii_lowercase()),
        ListStyleType::UpperAlpha => format!("{}.", alpha_num(n).to_ascii_uppercase()),
        ListStyleType::LowerRoman => format!("{}.", roman_num(n).to_ascii_lowercase()),
        ListStyleType::UpperRoman => format!("{}.", roman_num(n)),
        ListStyleType::Disc | ListStyleType::Circle | ListStyleType::Square => n.to_string(),
        ListStyleType::None => return None,
    })
}

fn alpha_num(mut n: i32) -> String {
    let mut out = String::new();
    while n > 0 {
        n -= 1;
        out.insert(0, (b'a' + (n % 26) as u8) as char);
        n /= 26;
    }
    out
}

fn roman_num(mut n: i32) -> String {
    const TABLE: &[(i32, &str)] = &[
        (1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"),
        (50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I"),
    ];
    let mut out = String::new();
    for (val, sym) in TABLE {
        while n >= *val {
            out.push_str(sym);
            n -= *val;
        }
    }
    out
}

fn layout_float(
    ctx: &mut LayoutCtx,
    node: usize,
    style: &ComputedStyle,
    content_x: f32,
    y_margin_top: f32,
    content_width: f32,
    opacity: f32,
    hidden: bool,
    floats: &mut Vec<FloatInfo>,
) {
    let margin_top = style.resolved_margin(content_width)[0];
    let margins = style.resolved_margin(content_width);
    let ml = margins[1];
    let mr = margins[3];
    let mb = margins[2];
    let chosen_border_w = choose_shrink_border_width(ctx, node, style, content_width);
    let mut desired_y = y_margin_top.max(0.0) + margin_top;
    let mut desired_x = content_x;
    for _ in 0..8 {
        let mut left_edge = content_x;
        let mut right_edge = content_x + content_width;
        let mut max_bottom = desired_y;
        for f in floats.iter() {
            if desired_y >= f.outer_top && desired_y < f.outer_bottom {
                if f.side == FloatSide::Left {
                    left_edge = left_edge.max(f.outer_right);
                    max_bottom = max_bottom.max(f.outer_bottom);
                } else {
                    right_edge = right_edge.min(f.outer_left);
                    max_bottom = max_bottom.max(f.outer_bottom);
                }
            }
        }
        let outer_w = chosen_border_w + ml + mr;
        if style.float == FloatSide::Left {
            if left_edge + outer_w <= right_edge + 0.5 {
                desired_x = left_edge + ml;
            } else {
                desired_y = max_bottom;
                continue;
            }
        } else {
            if right_edge - outer_w >= left_edge - 0.5 {
                desired_x = right_edge - mr - chosen_border_w;
            } else {
                desired_y = max_bottom;
                continue;
            }
        }
        break;
    }
    let start = ctx.items.len();
    let mut local_floats: Vec<FloatInfo> = Vec::new();
    let res = layout_block(
        ctx,
        node,
        style,
        Containing { x: 0.0, width: content_width, height: None },
        0.0,
        Some(chosen_border_w),
        None,
        opacity,
        hidden,
        false,
        &mut local_floats,
        None,
        0.0,
    );
    let end = ctx.items.len();
    let dx = desired_x - res.border_x;
    let dy = desired_y - res.border_y;
    if dx != 0.0 || dy != 0.0 {
        for item in &mut ctx.items[start..end] {
            shift_item(item, dx, dy);
        }
    }
    let border_x = desired_x;
    let border_y = desired_y;
    floats.push(FloatInfo {
        side: style.float,
        outer_left: border_x - ml,
        outer_right: border_x + res.border_width + mr,
        outer_top: border_y - margin_top,
        outer_bottom: border_y + res.border_height + mb,
    });
}

fn choose_shrink_border_width(ctx: &mut LayoutCtx, node: usize, style: &ComputedStyle, available_width: f32) -> f32 {
    if !style.width.is_auto() {
        if let Some(spec) = style.width.resolve_width(available_width) {
            let (bw, _) = explicit_width_pair(style, available_width, spec, false);
            let extra = bw - spec.max(0.0);
            let (bw2, _) = clamp_width(style, available_width, bw, (bw - extra).max(0.0));
            return bw2.max(0.0);
        }
    }
    let content = preferred_content_width(ctx, node, style, available_width);
    let pval = |p: Size| match p { Size::Px(v) => v.max(0.0), Size::Pct(p) => available_width * p / 100.0, Size::Calc { px, pct } => px + available_width * pct / 100.0, Size::Auto => 0.0 };
    let pad_border = pval(style.padding[1]) + pval(style.padding[3])
        + style.border[1].effective_width() + style.border[3].effective_width();
    let margins = style.resolved_margin(available_width);
    let avail = (available_width - margins[1] - margins[3]).max(0.0);
    let mut bw = content + pad_border;
    if !style.max_width.is_auto() {
        if let Some(m) = style.max_width.resolve_width(available_width) { bw = bw.min(m); }
    }
    if !style.min_width.is_auto() {
        if let Some(m) = style.min_width.resolve_width(available_width) { bw = bw.max(m); }
    }
    bw.min(avail.max(bw.min(style.min_width.resolve_width(available_width).unwrap_or(0.0)))).max(0.0)
}

// ---------------------------------------------------------------------------
// Inline formatting context
// ---------------------------------------------------------------------------

#[derive(Clone)]
enum InlineToken {
    Word { text: String, style: TextStyle, width: f32 },
    Space { style: TextStyle, width: f32 },
    Break { style: TextStyle },
    Image {
        node: usize,
        style: ComputedStyle,
        src: Option<String>,
        loaded: Option<LoadedImage>,
        content_w: f32,
        content_h: f32,
        margins: [f32; 4],
        pad: [f32; 4],
        border: [f32; 4],
        border_color: Color,
    },
    InlineBox {
        node: usize,
        style: ComputedStyle,
        border_w: f32,
        margins: [f32; 4],
        display_override: Option<Display>,
    },
}

fn collect_inline_group(ctx: &LayoutCtx, children: &[usize], start: usize) -> (Vec<usize>, usize) {
    let mut group = Vec::new();
    let mut i = start;
    while i < children.len() {
        let child = children[i];
        match &ctx.dom.nodes[child].kind {
            NodeKind::Text(_) => { group.push(child); i += 1; }
            NodeKind::Element(_) => {
                let Some(cs) = ctx.styles.get(&child) else { i += 1; continue; };
                if matches!(cs.display, Display::None) { i += 1; continue; }
                if matches!(cs.position, Position::Absolute | Position::Fixed) { break; }
                if matches!(cs.float, FloatSide::Left | FloatSide::Right) { break; }
                if !cs.display.is_inline_level() { break; }
                group.push(child);
                i += 1;
            }
            _ => { i += 1; }
        }
    }
    (group, i)
}

fn layout_inline_group(
    ctx: &mut LayoutCtx,
    group: &[usize],
    container_style: &ComputedStyle,
    content_x: f32,
    start_y: f32,
    content_width: f32,
    opacity: f32,
    hidden: bool,
    floats: &[FloatInfo],
) -> f32 {
    let mut tokens: Vec<InlineToken> = Vec::new();
    let parent_decor = container_style.text_decoration;
    let parent_bg = container_style.background_color;
    for &child in group {
        collect_inline_node(ctx, child, container_style, parent_decor, parent_bg, opacity, content_width, &mut tokens);
    }
    layout_inline_tokens(ctx, tokens, container_style, content_x, start_y, content_width, opacity, hidden, floats)
}

fn collect_inline_node(
    ctx: &mut LayoutCtx,
    node: usize,
    inherited_style: &ComputedStyle,
    inherited_decor: TextDecoration,
    inherited_bg: Option<Color>,
    opacity: f32,
    containing_width: f32,
    tokens: &mut Vec<InlineToken>,
) {
    match &ctx.dom.nodes[node].kind {
        NodeKind::Text(text) => {
            let text = text.clone();
            let style = inherited_style;
            let tstyle = TextStyle::from_style(style, inherited_decor, inherited_bg, opacity);
            tokenize_text(&text, &tstyle, style.white_space, style.text_transform, ctx.measurer, tokens);
        }
        NodeKind::Element(el) => {
            let Some(style) = ctx.styles.get(&node).cloned() else { return };
            if matches!(style.display, Display::None) { return; }
            let op = opacity * style.opacity;
            let decor = TextDecoration {
                underline: inherited_decor.underline || style.text_decoration.underline,
                line_through: inherited_decor.line_through || style.text_decoration.line_through,
                overline: inherited_decor.overline || style.text_decoration.overline,
            };
            let bg = style.background_color.or(inherited_bg);
            let tag = el.tag.as_str();
            if tag == "br" {
                let tstyle = TextStyle::from_style(&style, decor, bg, op);
                tokens.push(InlineToken::Break { style: tstyle });
                return;
            }
            if tag == "img" {
                let margins = style.resolved_margin(containing_width);
                let pad_r = style.resolved_padding(containing_width);
                let pad = [pad_r[0], pad_r[1], pad_r[2], pad_r[3]];
                let bw = style.border_widths();
                let (cw, ch, loaded) = image_content_size(ctx, node, &style, containing_width, Containing { x: 0.0, width: containing_width, height: None });
                let src = image_src(&style, el);
                let loaded_img = src.as_ref().and_then(|s| ctx.images.get(s).cloned());
                let border_color = style.color;
                tokens.push(InlineToken::Image {
                    node,
                    style: style.clone(),
                    src,
                    loaded: loaded_img,
                    content_w: cw,
                    content_h: ch,
                    margins,
                    pad,
                    border: bw,
                    border_color,
                });
                return;
            }
            if el.tag == "wbr" {
                return;
            }
            match style.display {
                Display::InlineBlock | Display::InlineFlex | Display::InlineGrid | Display::InlineTable => {
                    let margins = style.resolved_margin(containing_width);
                    // Inline-block width is resolved now (shrink-to-fit when auto).
                    let mut forced_display = None;
                    let border_w = choose_shrink_border_width(ctx, node, &style, containing_width);
                    if matches!(style.display, Display::InlineFlex) {
                        forced_display = Some(Display::Flex);
                    } else if matches!(style.display, Display::InlineGrid) {
                        forced_display = Some(Display::Grid);
                    } else if matches!(style.display, Display::InlineTable) {
                        forced_display = Some(Display::Table);
                    }
                    tokens.push(InlineToken::InlineBox {
                        node,
                        style,
                        border_w,
                        margins,
                        display_override: forced_display,
                    });
                }
                Display::Inline => {
                    // Recurse into children.
                    let children: Vec<usize> = ctx.dom.nodes[node].children.clone();
                    for c in children {
                        collect_inline_node(ctx, c, &style, decor, bg, op, containing_width, tokens);
                    }
                }
                _ => {
                    // An inline element can contain block children in malformed
                    // HTML; browser splits it into anonymous blocks. For native
                    // preview, lay out its text content inline as a fallback.
                    let children: Vec<usize> = ctx.dom.nodes[node].children.clone();
                    for c in children {
                        collect_inline_node(ctx, c, &style, decor, bg, op, containing_width, tokens);
                    }
                }
            }
        }
        _ => {}
    }
}

fn apply_text_transform(text: &str, transform: TextTransform) -> String {
    match transform {
        TextTransform::None => text.to_string(),
        TextTransform::Uppercase => text.to_chars_upper(),
        TextTransform::Lowercase => text.to_ascii_lowercase(),
        TextTransform::Capitalize => {
            let mut out = String::with_capacity(text.len());
            let mut new_word = true;
            for c in text.chars() {
                if c.is_whitespace() {
                    new_word = true;
                    out.push(c);
                } else if new_word {
                    for u in c.to_uppercase() { out.push(u); }
                    new_word = false;
                } else {
                    out.push(c);
                }
            }
            out
        }
    }
}

trait ToCharsUpper {
    fn to_chars_upper(&self) -> String;
}
impl ToCharsUpper for str {
    fn to_chars_upper(&self) -> String {
        self.chars().flat_map(|c| c.to_uppercase()).collect()
    }
}

fn tokenize_text(
    text: &str,
    style: &TextStyle,
    ws: WhiteSpace,
    transform: TextTransform,
    measurer: &dyn TextMeasurer,
    tokens: &mut Vec<InlineToken>,
) {
    let chars: Vec<char> = text.chars().collect();
    let push_word = |word: &mut String, tokens: &mut Vec<InlineToken>| {
        if word.is_empty() { return; }
        let t = apply_text_transform(word, transform);
        let w = measurer.measure(&t, style);
        tokens.push(InlineToken::Word { text: t, style: style.clone(), width: w });
        word.clear();
    };
    let push_space = |sp: &str, tokens: &mut Vec<InlineToken>| {
        let w = measurer.measure(sp, style);
        tokens.push(InlineToken::Space { style: style.clone(), width: w });
    };
    match ws {
        WhiteSpace::Pre | WhiteSpace::PreWrap => {
            let mut i = 0usize;
            let mut word = String::new();
            while i < chars.len() {
                let c = chars[i];
                if c == '\r' { i += 1; continue; }
                if c == '\n' {
                    push_word(&mut word, tokens);
                    tokens.push(InlineToken::Break { style: style.clone() });
                    i += 1;
                } else if c == ' ' || c == '\t' {
                    push_word(&mut word, tokens);
                    let mut sp = String::new();
                    while i < chars.len() && (chars[i] == ' ' || chars[i] == '\t') {
                        if chars[i] == '\t' { sp.push_str("    "); } else { sp.push(' '); }
                        i += 1;
                    }
                    push_space(&sp, tokens);
                } else {
                    word.push(c);
                    i += 1;
                }
            }
            push_word(&mut word, tokens);
        }
        WhiteSpace::PreLine => {
            let mut i = 0usize;
            let mut word = String::new();
            while i < chars.len() {
                let c = chars[i];
                if c == '\r' { i += 1; continue; }
                if c == '\n' {
                    push_word(&mut word, tokens);
                    tokens.push(InlineToken::Break { style: style.clone() });
                    i += 1;
                } else if c.is_whitespace() {
                    push_word(&mut word, tokens);
                    let mut has_newline = false;
                    while i < chars.len() && chars[i].is_whitespace() {
                        if chars[i] == '\n' { has_newline = true; }
                        i += 1;
                    }
                    if has_newline {
                        tokens.push(InlineToken::Break { style: style.clone() });
                    } else {
                        push_space(" ", tokens);
                    }
                } else {
                    word.push(c);
                    i += 1;
                }
            }
            push_word(&mut word, tokens);
        }
        WhiteSpace::Normal | WhiteSpace::Nowrap => {
            let mut word = String::new();
            let mut in_space = false;
            for c in chars {
                if c == '\r' { continue; }
                if c.is_whitespace() {
                    push_word(&mut word, tokens);
                    if !in_space {
                        push_space(" ", tokens);
                        in_space = true;
                    }
                } else {
                    in_space = false;
                    word.push(c);
                }
            }
            push_word(&mut word, tokens);
        }
    }
}

#[derive(Clone)]
enum LineEntryKind {
    Text { text: String, style: TextStyle, width: f32 },
    Image {
        style: ComputedStyle,
        loaded: Option<LoadedImage>,
        content_w: f32,
        content_h: f32,
        margins: [f32; 4],
        pad: [f32; 4],
        border: [f32; 4],
        border_color: Color,
        placeholder_label: String,
    },
    InlineBox {
        items_start: usize,
        items_end: usize,
        result_border_x: f32,
        border_h: f32,
        margins: [f32; 4],
        vertical_align: VerticalAlign,
        outer_w: f32,
    },
}

#[derive(Clone)]
struct LineEntry {
    x_rel: f32,
    kind: LineEntryKind,
}

fn inline_region(floats: &[FloatInfo], content_x: f32, content_width: f32, y: f32) -> (f32, f32) {
    let mut left = content_x;
    let mut right = content_x + content_width;
    for f in floats {
        if y >= f.outer_top && y < f.outer_bottom {
            if f.side == FloatSide::Left {
                left = left.max(f.outer_right);
            } else {
                right = right.min(f.outer_left);
            }
        }
    }
    if right - left < 1.0 {
        (content_x, content_width)
    } else {
        (left, right - left)
    }
}

fn layout_inline_tokens(
    ctx: &mut LayoutCtx,
    tokens: Vec<InlineToken>,
    container_style: &ComputedStyle,
    content_x: f32,
    start_y: f32,
    content_width: f32,
    opacity: f32,
    hidden: bool,
    floats: &[FloatInfo],
) -> f32 {
    let strut_style = TextStyle::from_style(container_style, container_style.text_decoration, None, opacity);
    let mut out_y = start_y;
    let mut current_entries: Vec<LineEntry> = Vec::new();
    let mut line_cursor = 0.0f32;
    let mut line_content_w = 0.0f32;
    let mut pending_space: Option<(TextStyle, f32)> = None;
    let mut line_region = inline_region(floats, content_x, content_width, out_y);
    let mut line_x = line_region.0;
    let mut line_w = line_region.1;

    let mut finish_line = |ctx: &mut LayoutCtx,
                          entries: &mut Vec<LineEntry>,
                          line_x: f32,
                          line_w: f32,
                          line_top: f32,
                          line_content_w: f32,
                          strut_style: &TextStyle,
                          align: TextAlign,
                          opacity: f32|
     -> f32 {
        // Compute vertical metrics with baseline alignment.
        let mut baseline_above = strut_style.approx_ascent();
        let mut baseline_below = strut_style.approx_descent();
        let mut max_box_outer_h = 0.0f32;
        for e in entries.iter() {
            match &e.kind {
                LineEntryKind::Text { style, .. } => {
                    baseline_above = baseline_above.max(style.approx_ascent() + style.vertical_shift);
                    baseline_below = baseline_below.max((style.approx_descent() - style.vertical_shift).max(0.0));
                }
                LineEntryKind::Image { content_h, margins, pad, border, style, .. } => {
                    let border_h = content_h + pad[0] + pad[2] + border[0] + border[2];
                    let outer_h = border_h + margins[0] + margins[2];
                    max_box_outer_h = max_box_outer_h.max(outer_h);
                    if matches!(style.vertical_align, VerticalAlign::Baseline | VerticalAlign::TextTop) {
                        baseline_above = baseline_above.max(margins[0] + border_h);
                        baseline_below = baseline_below.max(margins[2]);
                    }
                }
                LineEntryKind::InlineBox { border_h, margins, vertical_align, .. } => {
                    let outer_h = border_h + margins[0] + margins[2];
                    max_box_outer_h = max_box_outer_h.max(outer_h);
                    if matches!(vertical_align, VerticalAlign::Baseline) {
                        baseline_above = baseline_above.max(border_h + margins[0]);
                        baseline_below = baseline_below.max(margins[2]);
                    }
                }
            }
        }
        let mut line_h = baseline_above + baseline_below;
        if line_h < max_box_outer_h {
            line_h = max_box_outer_h;
        }
        line_h = line_h.max(strut_style.line_height).max(1.0);
        let baseline_rel = baseline_above;
        let line_top_abs = line_top;
        let line_bottom_abs = line_top + line_h;
        let align_shift = match align {
            TextAlign::Center => ((line_w - line_content_w) / 2.0).max(0.0),
            TextAlign::Right => (line_w - line_content_w).max(0.0),
            _ => 0.0,
        };
        for e in entries.iter() {
            let x_rel = e.x_rel;
            match &e.kind {
                LineEntryKind::Text { text, style, width } => {
                    if hidden || text.is_empty() || !style.color.is_visible() {
                        continue;
                    }
                    let y = line_top_abs + baseline_rel - style.vertical_shift
                        - ((style.line_height - style.font_size) / 2.0 + style.font_size * 0.8);
                    ctx.items.push(DrawItem::Text {
                        x: line_x + align_shift + x_rel,
                        y,
                        width: *width,
                        line_height: style.line_height,
                        text: text.clone(),
                        style: style.clone(),
                    });
                }
                LineEntryKind::Image {
                    style,
                    loaded,
                    content_w,
                    content_h,
                    margins,
                    pad,
                    border,
                    border_color,
                    placeholder_label,
                } => {
                    let border_w = content_w + pad[1] + pad[3] + border[1] + border[3];
                    let border_h = content_h + pad[0] + pad[2] + border[0] + border[2];
                    let outer_h = border_h + margins[0] + margins[2];
                    let box_x = line_x + align_shift + x_rel + margins[1];
                    let box_y = vertical_box_top(
                        style.vertical_align,
                        line_top_abs,
                        line_h,
                        baseline_rel,
                        outer_h,
                        border_h,
                        margins[0],
                        margins[2],
                        container_style.font_size,
                    );
                    if !hidden && style.visibility == Visibility::Visible {
                        let op = (opacity * style.opacity).clamp(0.0, 1.0);
                        let bg = style.background_color.map(|c| c.with_alpha(op));
                        let paints = border_paints(style, *border_color, op);
                        let radii = corner_radii(style, border_w, border_h);
                        if bg.is_some() || paints.iter().any(|b| b.width > 0.0) {
                            ctx.items.push(DrawItem::Rect { x: box_x, y: box_y, w: border_w, h: border_h, fill: bg, border: paints, radius: radii });
                        }
                        let cx = box_x + border[3] + pad[3];
                        let cy = box_y + border[0] + pad[0];
                        match loaded {
                            Some(img) => {
                                let render = if ctx.invert { img.render_inverted.clone() } else { img.render.clone() };
                                ctx.items.push(DrawItem::Image { x: cx, y: cy, w: *content_w, h: *content_h, image: render });
                            }
                            None => {
                                ctx.items.push(DrawItem::Placeholder {
                                    x: cx, y: cy, w: *content_w, h: *content_h,
                                    label: placeholder_label.clone(),
                                    fill: Color::rgba(245, 245, 245, 255).with_alpha(op),
                                    border: Color::rgba(190, 190, 190, 255).with_alpha(op),
                                    text_color: Color::rgba(90, 90, 90, 255).with_alpha(op),
                                });
                            }
                        }
                    }
                }
                LineEntryKind::InlineBox {
                    items_start,
                    items_end,
                    result_border_x,
                    border_h,
                    margins,
                    vertical_align,
                    outer_w: _,
                } => {
                    let outer_h = border_h + margins[0] + margins[2];
                    let desired_border_y = vertical_box_top(
                        *vertical_align,
                        line_top_abs,
                        line_h,
                        baseline_rel,
                        outer_h,
                        *border_h,
                        margins[0],
                        margins[2],
                        container_style.font_size,
                    );
                    let dx = line_x + align_shift - result_border_x;
                    let dy = desired_border_y;
                    if hidden {
                        // keep layout but suppress paint by shifting off? Better
                        // remove items would alter recorded indices; simply leave
                        // (visibility:hidden on inline-block rare) but hide via
                        // clearing item range not needed for now.
                        let _ = (items_start, items_end, dx, dy);
                    } else if dx != 0.0 || dy != 0.0 {
                        for item in &mut ctx.items[*items_start..*items_end] {
                            shift_item(item, dx, dy);
                        }
                    }
                }
            }
        }
        line_h
    };

    let finalize_current = |ctx: &mut LayoutCtx,
                            entries: &mut Vec<LineEntry>,
                            line_x: f32,
                            line_w: f32,
                            line_top: f32,
                            line_content_w: f32,
                            strut_style: &TextStyle,
                            align: TextAlign,
                            opacity: f32|
     -> f32 {
        let h = finish_line(ctx, entries, line_x, line_w, line_top, line_content_w, strut_style, align, opacity);
        entries.clear();
        h
    };

    let mut i = 0usize;
    while i < tokens.len() {
        let token = tokens[i].clone();
        match token {
            InlineToken::Space { style, width } => {
                if !current_entries.is_empty() {
                    if let Some((_, existing)) = &pending_space {
                        pending_space = Some((style, existing + width));
                    } else {
                        pending_space = Some((style, width));
                    }
                }
                i += 1;
            }
            InlineToken::Break { style: _ } => {
                pending_space = None;
                let h = finalize_current(
                    ctx, &mut current_entries, line_x, line_w, out_y, line_content_w, &strut_style, container_style.text_align, opacity,
                );
                out_y += h;
                line_cursor = 0.0;
                line_content_w = 0.0;
                line_region = inline_region(floats, content_x, content_width, out_y);
                line_x = line_region.0;
                line_w = line_region.1;
                i += 1;
            }
            InlineToken::Word { text, style, width } => {
                let mut remaining_text = text;
                let mut remaining_width = width;
                loop {
                    let space_w = pending_space.as_ref().map(|(_, w)| *w).unwrap_or(0.0);
                    let try_cursor = line_cursor + space_w + remaining_width;
                    let no_wrap = matches!(container_style.white_space, WhiteSpace::Nowrap | WhiteSpace::Pre) || matches!(style.font_size, _f if false);
                    let fits = try_cursor <= line_w + 0.01 || no_wrap || current_entries.is_empty() && try_cursor <= line_w + 0.01;
                    if fits || (no_wrap && current_entries.is_empty()) || (current_entries.is_empty() && remaining_width <= line_w + 0.01) {
                        if let Some((_, sw)) = pending_space.take() {
                            line_cursor += sw;
                            line_content_w = line_cursor;
                        }
                        current_entries.push(LineEntry {
                            x_rel: line_cursor,
                            kind: LineEntryKind::Text { text: remaining_text, style: style.clone(), width: remaining_width },
                        });
                        line_cursor += remaining_width;
                        line_content_w = line_cursor;
                        break;
                    }
                    if !current_entries.is_empty() {
                        // Wrap current line; drop pending space at line end.
                        pending_space = None;
                        let h = finalize_current(
                            ctx, &mut current_entries, line_x, line_w, out_y, line_content_w, &strut_style, container_style.text_align, opacity,
                        );
                        out_y += h;
                        line_cursor = 0.0;
                        line_content_w = 0.0;
                        line_region = inline_region(floats, content_x, content_width, out_y);
                        line_x = line_region.0;
                        line_w = line_region.1;
                        continue;
                    }
                    // Line is empty and a single word is wider than the line:
                    // hard-break at character boundaries.
                    if no_wrap {
                        // Place overflowing word anyway on nowrap/pre line.
                        current_entries.push(LineEntry {
                            x_rel: line_cursor,
                            kind: LineEntryKind::Text { text: remaining_text, style: style.clone(), width: remaining_width },
                        });
                        line_cursor += remaining_width;
                        line_content_w = line_cursor;
                        break;
                    }
                    // Find largest prefix that fits line_w.
                    let mut fit_bytes = 0usize;
                    let mut fit_w = 0.0f32;
                    let mut chunks = remaining_text.char_indices().peekable();
                    let mut last_good = None;
                    while let Some((idx, ch)) = chunks.next() {
                        let next_idx = chunks.peek().map(|(i, _)| *i).unwrap_or(remaining_text.len());
                        let part = &remaining_text[idx..next_idx];
                        let pw = ctx.measurer.measure(part, &style);
                        if fit_w + pw > line_w + 0.01 && fit_bytes > 0 {
                            break;
                        }
                        fit_bytes = next_idx;
                        fit_w += pw;
                        last_good = Some((fit_bytes, fit_w));
                        let _ = ch;
                    }
                    let (take_bytes, take_w) = last_good.unwrap_or((remaining_text.len(), remaining_width));
                    let chunk = remaining_text[..take_bytes].to_string();
                    let rest = remaining_text[take_bytes..].to_string();
                    current_entries.push(LineEntry {
                        x_rel: line_cursor,
                        kind: LineEntryKind::Text { text: chunk, style: style.clone(), width: take_w },
                    });
                    line_cursor += take_w;
                    line_content_w = line_cursor;
                    let h = finalize_current(
                        ctx, &mut current_entries, line_x, line_w, out_y, line_content_w, &strut_style, container_style.text_align, opacity,
                    );
                    out_y += h;
                    line_cursor = 0.0;
                    line_content_w = 0.0;
                    line_region = inline_region(floats, content_x, content_width, out_y);
                    line_x = line_region.0;
                    line_w = line_region.1;
                    if rest.is_empty() {
                        break;
                    }
                    remaining_text = rest;
                    remaining_width = ctx.measurer.measure(&remaining_text, &style);
                }
                i += 1;
            }
            InlineToken::Image {
                node,
                style,
                src: _,
                loaded,
                content_w,
                content_h,
                margins,
                pad,
                border,
                border_color,
            } => {
                let outer_w = content_w + pad[1] + pad[3] + border[1] + border[3] + margins[1] + margins[3];
                let outer_h = content_h + pad[0] + pad[2] + border[0] + border[2] + margins[0] + margins[2];
                let _ = outer_h;
                let space_w = pending_space.as_ref().map(|(_, w)| *w).unwrap_or(0.0);
                if line_cursor + space_w + outer_w > line_w + 0.01 && !current_entries.is_empty() {
                    pending_space = None;
                    let h = finalize_current(
                        ctx, &mut current_entries, line_x, line_w, out_y, line_content_w, &strut_style, container_style.text_align, opacity,
                    );
                    out_y += h;
                    line_cursor = 0.0;
                    line_content_w = 0.0;
                    line_region = inline_region(floats, content_x, content_width, out_y);
                    line_x = line_region.0;
                    line_w = line_region.1;
                }
                if line_cursor == 0.0 {
                    pending_space = None;
                } else if let Some((_, sw)) = pending_space.take() {
                    line_cursor += sw;
                }
                let label = ctx.dom.element(node).and_then(|e| e.attr("alt")).unwrap_or("Image").to_string();
                current_entries.push(LineEntry {
                    x_rel: line_cursor,
                    kind: LineEntryKind::Image {
                        style,
                        loaded,
                        content_w,
                        content_h,
                        margins,
                        pad,
                        border,
                        border_color,
                        placeholder_label: label,
                    },
                });
                line_cursor += outer_w;
                line_content_w = line_cursor;
                i += 1;
            }
            InlineToken::InlineBox { node, style, border_w, margins, display_override } => {
                let outer_w = border_w + margins[1] + margins[3];
                let space_w = pending_space.as_ref().map(|(_, w)| *w).unwrap_or(0.0);
                if line_cursor + space_w + outer_w > line_w + 0.01 && !current_entries.is_empty() {
                    pending_space = None;
                    let h = finalize_current(
                        ctx, &mut current_entries, line_x, line_w, out_y, line_content_w, &strut_style, container_style.text_align, opacity,
                    );
                    out_y += h;
                    line_cursor = 0.0;
                    line_content_w = 0.0;
                    line_region = inline_region(floats, content_x, content_width, out_y);
                    line_x = line_region.0;
                    line_w = line_region.1;
                }
                if line_cursor == 0.0 {
                    pending_space = None;
                } else if let Some((_, sw)) = pending_space.take() {
                    line_cursor += sw;
                }
                let mut eff_style = style.clone();
                if let Some(d) = display_override {
                    eff_style.display = d;
                }
                // Blockified inline-level boxes always lay out as block/flex/table.
                if eff_style.display == Display::Inline {
                    eff_style.display = Display::Block;
                }
                let items_start = ctx.items.len();
                let mut local_floats: Vec<FloatInfo> = Vec::new();
                let res = layout_block(
                    ctx,
                    node,
                    &eff_style,
                    Containing { x: line_cursor, width: line_region.1.max(1.0), height: None },
                    0.0,
                    Some(border_w),
                    None,
                    opacity,
                    hidden,
                    false,
                    &mut local_floats,
                    None,
                    0.0,
                );
                let items_end = ctx.items.len();
                let vertical_align = style.vertical_align;
                let border_h = res.border_height;
                current_entries.push(LineEntry {
                    x_rel: line_cursor,
                    kind: LineEntryKind::InlineBox {
                        items_start,
                        items_end,
                        result_border_x: res.border_x,
                        border_h,
                        margins,
                        vertical_align,
                        outer_w,
                    },
                });
                line_cursor += outer_w;
                line_content_w = line_cursor;
                i += 1;
            }
        }
    }

    if !current_entries.is_empty() {
        let h = finalize_current(
            ctx, &mut current_entries, line_x, line_w, out_y, line_content_w, &strut_style, container_style.text_align, opacity,
        );
        out_y += h;
    }
    (out_y - start_y).max(0.0)
}

#[allow(clippy::too_many_arguments)]
fn vertical_box_top(
    align: VerticalAlign,
    line_top: f32,
    line_h: f32,
    baseline_rel: f32,
    outer_h: f32,
    border_h: f32,
    margin_top: f32,
    margin_bottom: f32,
    container_font_size: f32,
) -> f32 {
    match align {
        VerticalAlign::Baseline => line_top + baseline_rel - margin_bottom - border_h,
        VerticalAlign::Top | VerticalAlign::TextTop => line_top + margin_top,
        VerticalAlign::Bottom | VerticalAlign::TextBottom => line_top + line_h - margin_bottom - border_h,
        VerticalAlign::Middle => {
            let center = line_top + baseline_rel - container_font_size * 0.25;
            center - outer_h / 2.0 + margin_top
        }
        VerticalAlign::Sub => line_top + baseline_rel + container_font_size * 0.2 - margin_bottom - border_h,
        VerticalAlign::Super => line_top + baseline_rel - container_font_size * 0.35 - margin_bottom - border_h,
        VerticalAlign::Length(v) => line_top + baseline_rel - v - margin_bottom - border_h,
    }
}

fn min_content_width_for_text(ctx: &mut LayoutCtx, text: &str, style: &TextStyle) -> f32 {
    let mut max_w = 0.0f32;
    for tok in text.split_whitespace() {
        let w = ctx.measurer.measure(tok, style);
        max_w = max_w.max(w);
    }
    max_w
}

fn table_min_content_width_placeholder() -> f32 { 0.0 }

// ---------------------------------------------------------------------------
// Flex layout
// ---------------------------------------------------------------------------

#[derive(Clone)]
enum FlexItemKind {
    Element { node: usize, style: ComputedStyle },
    Text { nodes: Vec<usize>, style: ComputedStyle },
    Break { style: ComputedStyle },
}

#[derive(Clone)]
struct FlexItem {
    order: i32,
    dom_order: usize,
    kind: FlexItemKind,
}

fn flex_item_style(item: &FlexItem) -> &ComputedStyle {
    match &item.kind {
        FlexItemKind::Element { style, .. } => style,
        FlexItemKind::Text { style, .. } => style,
        FlexItemKind::Break { style } => style,
    }
}

fn flex_item_margins(item: &FlexItem, content_width: f32) -> [f32; 4] {
    flex_item_style(item).resolved_margin(content_width)
}

fn layout_flex_children(
    ctx: &mut LayoutCtx,
    node: usize,
    style: &ComputedStyle,
    content_x: f32,
    content_y: f32,
    content_width: f32,
    content_h_spec: Option<f32>,
    opacity: f32,
    hidden: bool,
    abs_scope_start: usize,
) -> f32 {
    let child_ids: Vec<usize> = ctx.dom.nodes[node].children.clone();
    let mut items: Vec<FlexItem> = Vec::new();
    let mut i = 0usize;
    let mut dom_order = 0usize;
    let mut text_run: Vec<usize> = Vec::new();
    let flush_text = |ctx: &mut LayoutCtx, text_run: &mut Vec<usize>, items: &mut Vec<FlexItem>, style: &ComputedStyle, dom_order: &mut usize| {
        if text_run.is_empty() { return; }
        // Ignore whitespace-only anonymous items.
        let has_text = text_run.iter().any(|&n| ctx.dom.text(n).map(|t| !t.trim().is_empty()).unwrap_or(false));
        if has_text {
            let mut s = ComputedStyle::inherited_from(style);
            s.display = Display::Block;
            items.push(FlexItem { order: 0, dom_order: *dom_order, kind: FlexItemKind::Text { nodes: text_run.clone(), style: s } });
            *dom_order += 1;
        }
        text_run.clear();
    };
    while i < child_ids.len() {
        let child = child_ids[i];
        match &ctx.dom.nodes[child].kind {
            NodeKind::Text(_) => text_run.push(child),
            NodeKind::Element(_) => {
                flush_text(ctx, &mut text_run, &mut items, style, &mut dom_order);
                let Some(cs) = ctx.styles.get(&child).cloned() else { i += 1; continue; };
                if matches!(cs.display, Display::None) { i += 1; continue; }
                if matches!(cs.position, Position::Absolute | Position::Fixed) {
                    ctx.pending_abs.push(PendingAbs {
                        node: child,
                        static_x: content_x,
                        static_y: content_y,
                        opacity,
                        hidden,
                    });
                    i += 1;
                    continue;
                }
                let mut s = cs;
                // Flex items are blockified.
                if s.display.is_inline_level() {
                    s.display = match s.display {
                        Display::InlineFlex => Display::Flex,
                        Display::InlineGrid => Display::Grid,
                        Display::InlineTable => Display::Table,
                        Display::InlineBlock => Display::Block,
                        _ => Display::Block,
                    };
                } else if s.display == Display::ListItem {
                    s.display = Display::Block;
                }
                if s.float != FloatSide::None { s.float = FloatSide::None; }
                if s.position == Position::Relative { /* relative offset applied inside item */ }
                items.push(FlexItem { order: s.order, dom_order, kind: FlexItemKind::Element { node: child, style: s } });
                dom_order += 1;
            }
            _ => {}
        }
        i += 1;
    }
    flush_text(ctx, &mut text_run, &mut items, style, &mut dom_order);
    items.sort_by_key(|it| (it.order, it.dom_order));

    if items.is_empty() {
        return 0.0;
    }
    let dir = style.flex_direction;
    let is_row = matches!(dir, FlexDirection::Row | FlexDirection::RowReverse);
    let reverse = matches!(dir, FlexDirection::RowReverse | FlexDirection::ColumnReverse);

    // Helper to lay out a flex item in measure mode or final mode.
    let measure_item = |ctx: &mut LayoutCtx,
                        item: &FlexItem,
                        main_size: Option<f32>,
                        cross_size: Option<f32>,
                        containing: Containing,
                        border_y: f32,
                        opacity: f32,
                        hidden: bool|
     -> BoxResult {
        match &item.kind {
            FlexItemKind::Element { node, style } => {
                let mut local_floats = Vec::new();
                let (fw, fh) = if is_row { (main_size, cross_size) } else { (cross_size, main_size) };
                let start_items = ctx.items.len();
                let start_abs = ctx.pending_abs.len();
                let res = layout_block(ctx, *node, style, containing, border_y, fw, fh, opacity, hidden, false, &mut local_floats, None, 0.0);
                res
            }
            FlexItemKind::Text { nodes, style } => {
                // Anonymous flex item containing only inline text.
                let group: Vec<usize> = nodes.clone();
                let start_items = ctx.items.len();
                let start_abs = ctx.pending_abs.len();
                let _ = (start_items, start_abs);
                let (bw, _) = if let Some(mw) = main_size {
                    if is_row { explicit_width_pair(style, containing.width.max(1.0), mw, true) } else { (containing.width, containing.width) }
                } else {
                    let w = choose_shrink_border_width(ctx, *nodes.first().unwrap_or(&0), style, containing.width.max(1.0));
                    (w, w)
                };
                let mut res_style = style.clone();
                res_style.display = Display::Block;
                let pad_x = style.resolved_padding(containing.width)[1] + style.resolved_padding(containing.width)[3]
                    + style.border[1].effective_width() + style.border[3].effective_width();
                let bw_force = if is_row { main_size } else { cross_size.map(|cw| cw.max(0.0)) };
                let content_x = containing.x;
                let content_y_start = border_y;
                // Lay out inline tokens directly.
                let mut tokens = Vec::new();
                for &n in &group {
                    collect_inline_node(ctx, n, style, style.text_decoration, style.background_color, opacity * style.opacity, containing.width, &mut tokens);
                }
                // If height/main size forced, we need block shell; use a synthetic
                // inline layout with background/border.
                let start_slot = ctx.items.len();
                ctx.items.push(DrawItem::Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0, fill: None, border: std::array::from_fn(|_| BorderPaint { width: 0.0, color: Color::transparent(), style: BorderStyle::None }), radius: [0.0; 4] });
                let padding = style.resolved_padding(containing.width);
                let borders = style.border_widths();
                let inner_x = content_x + borders[3] + padding[3];
                let inner_y = content_y_start + borders[0] + padding[0];
                let inner_w = if let Some(w) = bw_force {
                    if is_row {
                        (w - borders[1] - borders[3] - padding[1] - padding[3]).max(0.0)
                    } else {
                        (w - borders[1] - borders[3] - padding[1] - padding[3]).max(0.0)
                    }
                } else {
                    let pref = inline_tokens_max_width(ctx, &tokens, style);
                    (pref - borders[1] - borders[3] - padding[1] - padding[3]).max(0.0)
                };
                let mut tokens2 = Vec::new();
                for &n in &group {
                    collect_inline_node(ctx, n, style, style.text_decoration, style.background_color, opacity * style.opacity, inner_w, &mut tokens2);
                }
                let h = layout_inline_tokens(ctx, tokens2, style, inner_x, inner_y, inner_w, opacity * style.opacity, hidden, &[]);
                let content_h = if is_row {
                    match cross_size {
                        Some(ch) => (ch - borders[0] - borders[2] - padding[0] - padding[2]).max(0.0),
                        None => h,
                    }
                } else {
                    match main_size {
                        Some(mh) => (mh - borders[0] - borders[2] - padding[0] - padding[2]).max(0.0),
                        None => h,
                    }
                };
                let border_w = inner_w + borders[1] + borders[3] + padding[1] + padding[3];
                let border_h = if content_h + borders[0] + borders[2] + padding[0] + padding[2] < h {
                    h + borders[0] + borders[2] + padding[0] + padding[2]
                } else {
                    content_h + borders[0] + borders[2] + padding[0] + padding[2]
                };
                let bg = style.background_color.map(|c| c.with_alpha(opacity * style.opacity));
                let paints = border_paints(style, style.color, opacity * style.opacity);
                if bg.is_some() || paints.iter().any(|b| b.width > 0.0) {
                    ctx.items[start_slot] = DrawItem::Rect {
                        x: content_x, y: content_y_start, w: border_w, h: border_h,
                        fill: bg, border: paints, radius: corner_radii(style, border_w, border_h),
                    };
                }
                BoxResult {
                    border_x: content_x, border_y: content_y_start, border_width: border_w, border_height: border_h,
                    content_x: inner_x, content_y: inner_y, content_width: inner_w, content_height: content_h,
                    margin: [0.0; 4], outer_width: border_w,
                }
            }
            FlexItemKind::Break { style } => {
                BoxResult {
                    border_x: containing.x + content_x * 0.0, border_y, border_width: 0.5, border_height: style.line_height_px(),
                    content_x: 0.0, content_y: border_y, content_width: 0.0, content_height: 0.0, margin: [0.0; 4], outer_width: 0.5,
                }
            }
        }
    };

    // Margin helpers are free functions below to avoid closure lifetime issues.

    // Preferred/main base size for each item.
    let mut base_border_sizes: Vec<f32> = Vec::new();
    let mut cross_fixed: Vec<Option<f32>> = Vec::new();
    // For row: base main = border width. For column: base main = natural height (needs measure).
    if is_row {
        for item in &items {
            let st = flex_item_style(item);
            let margins = flex_item_margins(item, content_width);
            let basis = if !st.flex_basis.is_auto() {
                st.flex_basis.resolve_width(content_width).map(|spec| {
                    let (bw, _) = explicit_width_pair(st, content_width, spec, false);
                    bw
                })
            } else if !st.width.is_auto() {
                st.width.resolve_width(content_width).map(|spec| {
                    let (bw, _) = explicit_width_pair(st, content_width, spec, false);
                    bw
                })
            } else {
                None
            };
            let mut bw = basis.unwrap_or_else(|| match &item.kind {
                FlexItemKind::Element { node, style } => preferred_border_width(ctx, *node, style, content_width),
                FlexItemKind::Text { nodes, style } => {
                    let mut tokens = Vec::new();
                    for &n in nodes {
                        collect_inline_node(ctx, n, style, style.text_decoration, style.background_color, 1.0, content_width, &mut tokens);
                    }
                    let w = inline_tokens_max_width(ctx, &tokens, style);
                    let padb = style.resolved_padding(content_width)[1] + style.resolved_padding(content_width)[3]
                        + style.border[1].effective_width() + style.border[3].effective_width();
                    w + padb
                }
                FlexItemKind::Break { .. } => 0.0,
            });
            // Clamp by min/max width.
            if !st.max_width.is_auto() {
                if let Some(m) = st.max_width.resolve_width(content_width) { bw = bw.min(m); }
            }
            if !st.min_width.is_auto() {
                if let Some(m) = st.min_width.resolve_width(content_width) { bw = bw.max(m); }
            }
            base_border_sizes.push(bw.max(0.0));
            let ch = if !st.height.is_auto() {
                resolve_height_size(st.height, Containing { x: 0.0, width: content_width, height: content_h_spec })
                    .map(|spec| explicit_height_pair(st, spec, content_width).0)
            } else {
                None
            };
            cross_fixed.push(ch);
            let _ = margins;
        }
    } else {
        for item in &items {
            let st = flex_item_style(item);
            let basis = if !st.flex_basis.is_auto() {
                resolve_height_size(st.flex_basis, Containing { x: 0.0, width: content_width, height: content_h_spec })
                    .map(|spec| explicit_height_pair(st, spec, content_width).0)
            } else if !st.height.is_auto() {
                resolve_height_size(st.height, Containing { x: 0.0, width: content_width, height: content_h_spec })
                    .map(|spec| explicit_height_pair(st, spec, content_width).0)
            } else {
                None
            };
            let mut bh = if let Some(b) = basis {
                b
            } else {
                // Measure natural height at chosen cross width.
                let margins = flex_item_margins(item, content_width);
                let align = effective_align_items(st, style);
                let natural_w = if !st.width.is_auto() {
                    st.width.resolve_width(content_width).map(|spec| explicit_width_pair(st, content_width, spec, false).0)
                } else {
                    None
                };
                let cw = match (natural_w, align) {
                    (Some(w), _) => Some(w),
                    (None, AlignItems::Stretch) => Some((content_width - margins[1] - margins[3]).max(0.0)),
                    (None, _) => Some(choose_shrink_border_width(ctx, 0, st, content_width).min((content_width - margins[1] - margins[3]).max(0.0))),
                };
                let save_items = ctx.items.len();
                let save_abs = ctx.pending_abs.len();
                let res = measure_item(ctx, item, None, cw, Containing { x: 0.0, width: content_width, height: content_h_spec }, 0.0, opacity, hidden);
                ctx.items.truncate(save_items);
                ctx.pending_abs.truncate(save_abs);
                res.border_height
            };
            if !st.max_height.is_auto() {
                if let Some(m) = resolve_height_size(st.max_height, Containing { x: 0.0, width: content_width, height: content_h_spec }) {
                    bh = bh.min(m);
                }
            }
            if !st.min_height.is_auto() {
                if let Some(m) = resolve_height_size(st.min_height, Containing { x: 0.0, width: content_width, height: content_h_spec }) {
                    bh = bh.max(m);
                }
            }
            base_border_sizes.push(bh.max(0.0));
            cross_fixed.push(None);
        }
    }

    let main_gap = if is_row { style.column_gap } else { style.row_gap };
    let cross_gap = if is_row { style.row_gap } else { style.column_gap };
    let inner_main_available = if is_row {
        content_width
    } else {
        content_h_spec.unwrap_or(0.0)
    };

    let mut total_height = 0.0f32;
    if is_row {
        // Build flex lines (nowrap keeps a single line).
        let mut lines: Vec<Vec<usize>> = Vec::new();
        let wrap = matches!(style.flex_wrap, FlexWrap::Wrap | FlexWrap::WrapReverse);
        if wrap {
            let mut cur: Vec<usize> = Vec::new();
            let mut cur_outer = 0.0f32;
            for (idx, item) in items.iter().enumerate() {
                let m = flex_item_margins(item, content_width);
                let outer = base_border_sizes[idx] + m[1] + m[3];
                let gap = if cur.is_empty() { 0.0 } else { main_gap };
                if !cur.is_empty() && cur_outer + gap + outer > content_width + 0.5 {
                    lines.push(cur);
                    cur = Vec::new();
                    cur_outer = 0.0;
                }
                cur_outer += if cur.is_empty() { outer } else { gap + outer };
                cur.push(idx);
            }
            if !cur.is_empty() { lines.push(cur); }
        } else {
            lines.push((0..items.len()).collect());
        }
        if matches!(style.flex_wrap, FlexWrap::WrapReverse) {
            lines.reverse();
        }
        let mut line_y = 0.0f32;
        for line_indices in lines.iter() {
            // Compute outer sizes, distribute free space by grow/shrink.
            let mut sizes: Vec<f32> = line_indices.iter().map(|&idx| base_border_sizes[idx]).collect();
            let mut margins_v: Vec<[f32; 4]> = line_indices.iter().map(|&idx| flex_item_margins(&items[idx], content_width)).collect();
            let gaps_total = if line_indices.len() > 1 { main_gap * (line_indices.len() as f32 - 1.0) } else { 0.0 };
            let margin_total: f32 = margins_v.iter().map(|m| m[1] + m[3]).sum();
            let base_total: f32 = sizes.iter().sum();
            let inner_free = content_width - gaps_total - margin_total - base_total;
            if inner_free > 0.0 {
                let grow_total: f32 = line_indices.iter().map(|&idx| flex_item_style(&items[idx]).flex_grow).sum();
                if grow_total > 0.0 {
                    for (k, &idx) in line_indices.iter().enumerate() {
                        let g = flex_item_style(&items[idx]).flex_grow;
                        sizes[k] += inner_free * g / grow_total;
                    }
                }
            } else if inner_free < 0.0 {
                let shrink_total: f32 = line_indices.iter().enumerate().map(|(k, &idx)| {
                    flex_item_style(&items[idx]).flex_shrink * base_border_sizes[idx].max(1.0)
                }).sum();
                if shrink_total > 0.0 {
                    for (k, &idx) in line_indices.iter().enumerate() {
                        let st = flex_item_style(&items[idx]);
                        let factor = st.flex_shrink * base_border_sizes[idx].max(1.0) / shrink_total;
                        sizes[k] = (sizes[k] + inner_free * factor).max(0.0);
                    }
                }
            }
            // Re-clamp min/max.
            for (k, &idx) in line_indices.iter().enumerate() {
                let st = flex_item_style(&items[idx]);
                if !st.max_width.is_auto() {
                    if let Some(m) = st.max_width.resolve_width(content_width) { sizes[k] = sizes[k].min(m); }
                }
                if !st.min_width.is_auto() {
                    if let Some(m) = st.min_width.resolve_width(content_width) { sizes[k] = sizes[k].max(m); }
                }
            }
            // Measure natural heights for cross sizing.
            let mut natural_heights: Vec<f32> = Vec::new();
            for (k, &idx) in line_indices.iter().enumerate() {
                let st = flex_item_style(&items[idx]);
                let force_h = cross_fixed[idx];
                let save_items = ctx.items.len();
                let save_abs = ctx.pending_abs.len();
                let res = measure_item(
                    ctx, &items[idx], Some(sizes[k]), force_h,
                    Containing { x: 0.0, width: content_width, height: content_h_spec },
                    0.0, opacity, hidden,
                );
                ctx.items.truncate(save_items);
                ctx.pending_abs.truncate(save_abs);
                natural_heights.push(res.border_height);
                let _ = st;
            }
            let mut line_cross = 0.0f32;
            for (k, _) in line_indices.iter().enumerate() {
                line_cross = line_cross.max(natural_heights[k] + margins_v[k][0] + margins_v[k][2]);
            }
            // Horizontal placement offsets.
            let total_outer: f32 = sizes.iter().enumerate().map(|(k, s)| s + margins_v[k][1] + margins_v[k][3]).sum::<f32>() + gaps_total;
            let leftover = (content_width - total_outer).max(0.0);
            let (mut start_offset, spacing_extra) = match style.justify_content {
                JustifyContent::FlexStart => (0.0, 0.0),
                JustifyContent::FlexEnd => (leftover, 0.0),
                JustifyContent::Center => (leftover / 2.0, 0.0),
                JustifyContent::SpaceBetween => {
                    let extra = if line_indices.len() > 1 { leftover / (line_indices.len() as f32 - 1.0) } else { 0.0 };
                    (0.0, extra)
                }
                JustifyContent::SpaceAround => {
                    let extra = leftover / line_indices.len() as f32;
                    (extra / 2.0, extra)
                }
                JustifyContent::SpaceEvenly => {
                    let extra = leftover / (line_indices.len() as f32 + 1.0);
                    (extra, extra)
                }
            };
            if reverse {
                // Reversed rows lay items from the right; handled simply by
                // reversing placement order.
            }
            let align_line = style.align_items;
            let mut order_indices: Vec<(usize, usize)> = line_indices.iter().enumerate().map(|(k, &i)| (k, i)).collect();
            if reverse { order_indices.reverse(); }
            for (k, idx) in order_indices {
                let item = &items[idx];
                let st = flex_item_style(item);
                let align = match st.align_self {
                    AlignSelf::Auto => align_line,
                    AlignSelf::Stretch => AlignItems::Stretch,
                    AlignSelf::FlexStart => AlignItems::FlexStart,
                    AlignSelf::FlexEnd => AlignItems::FlexEnd,
                    AlignSelf::Center => AlignItems::Center,
                    AlignSelf::Baseline => AlignItems::Baseline,
                };
                let outer_h = natural_heights[k] + margins_v[k][0] + margins_v[k][2];
                let (cross_offset, force_h) = match align {
                    AlignItems::FlexStart | AlignItems::Baseline => (0.0, cross_fixed[idx]),
                    AlignItems::FlexEnd => (line_cross - outer_h, cross_fixed[idx]),
                    AlignItems::Center => ((line_cross - outer_h) / 2.0, cross_fixed[idx]),
                    AlignItems::Stretch => {
                        if st.height.is_auto() {
                            let fh = (line_cross - margins_v[k][0] - margins_v[k][2]).max(0.0);
                            (0.0, Some(fh))
                        } else {
                            (0.0, cross_fixed[idx])
                        }
                    }
                };
                let item_margin_box_x = content_x + start_offset;
                let border_y = content_y + line_y + cross_offset + margins_v[k][0];
                let res = measure_item(
                    ctx, item, Some(sizes[k]), force_h,
                    Containing { x: item_margin_box_x, width: content_width, height: content_h_spec },
                    border_y, opacity, hidden,
                );
                // Advance start_offset by item outer width + gap + extra.
                start_offset += margins_v[k][1] + sizes[k] + margins_v[k][3] + main_gap + spacing_extra;
                let _ = res;
                if reverse {
                    // Not exact for reversed with justify, but items already laid.
                }
            }
            let _ = style.align_items == AlignItems::Stretch;
            line_y += line_cross + cross_gap;
        }
        total_height = (line_y - cross_gap).max(0.0);
        if content_h_spec.is_some() {
            total_height = content_h_spec.unwrap_or(total_height);
        }
    } else {
        // Column flex layout.
        let mut main_sizes = base_border_sizes.clone();
        let outer_total: f32 = main_sizes.iter().enumerate().map(|(k, s)| s + flex_item_margins(&items[k], content_width)[0] + flex_item_margins(&items[k], content_width)[2]).sum::<f32>()
            + if items.len() > 1 { main_gap * (items.len() as f32 - 1.0) } else { 0.0 };
        if let Some(ch) = content_h_spec {
            if outer_total < ch {
                let grow_total: f32 = items.iter().map(|i| flex_item_style(i).flex_grow).sum();
                let free = ch - outer_total;
                if grow_total > 0.0 {
                    for (k, item) in items.iter().enumerate() {
                        let g = flex_item_style(item).flex_grow;
                        main_sizes[k] += free * g / grow_total;
                    }
                }
            } else if outer_total > ch {
                let shrink_total: f32 = items.iter().enumerate().map(|(k, item)| flex_item_style(item).flex_shrink * base_border_sizes[k].max(1.0)).sum();
                let free = ch - outer_total;
                if shrink_total > 0.0 {
                    for (k, item) in items.iter().enumerate() {
                        let st = flex_item_style(item);
                        let factor = st.flex_shrink * base_border_sizes[k].max(1.0) / shrink_total;
                        main_sizes[k] = (main_sizes[k] + free * factor).max(0.0);
                    }
                }
            }
        }
        // Cross widths.
        let mut cross_widths: Vec<f32> = Vec::new();
        for (k, item) in items.iter().enumerate() {
            let st = flex_item_style(item);
            let margins = flex_item_margins(item, content_width);
            let align = effective_align_items(st, style);
            let bw = if let Some(spec) = st.width.resolve_width(content_width) {
                explicit_width_pair(st, content_width, spec, false).0
            } else if matches!(align, AlignItems::Stretch) {
                (content_width - margins[1] - margins[3]).max(0.0)
            } else {
                let pref = match &item.kind {
                    FlexItemKind::Element { node, style } => preferred_border_width(ctx, *node, style, content_width),
                    FlexItemKind::Text { nodes, style } => {
                        let mut tokens = Vec::new();
                        for &n in nodes {
                            collect_inline_node(ctx, n, style, style.text_decoration, style.background_color, 1.0, content_width, &mut tokens);
                        }
                        inline_tokens_max_width(ctx, &tokens, style)
                    }
                    FlexItemKind::Break { .. } => 0.0,
                };
                pref.min((content_width - margins[1] - margins[3]).max(0.0))
            };
            cross_widths.push(bw);
            let _ = k;
        }
        let total_outer: f32 = main_sizes.iter().enumerate().map(|(k, s)| s + flex_item_margins(&items[k], content_width)[0] + flex_item_margins(&items[k], content_width)[2]).sum::<f32>()
            + if items.len() > 1 { main_gap * (items.len() as f32 - 1.0) } else { 0.0 };
        let container_h = content_h_spec.unwrap_or(total_outer);
        let leftover = (container_h - total_outer).max(0.0);
        let (mut cursor_y, spacing_extra) = match style.justify_content {
            JustifyContent::FlexStart => (0.0, 0.0),
            JustifyContent::FlexEnd => (leftover, 0.0),
            JustifyContent::Center => (leftover / 2.0, 0.0),
            JustifyContent::SpaceBetween => {
                let extra = if items.len() > 1 { leftover / (items.len() as f32 - 1.0) } else { 0.0 };
                (0.0, extra)
            }
            JustifyContent::SpaceAround => {
                let extra = leftover / items.len() as f32;
                (extra / 2.0, extra)
            }
            JustifyContent::SpaceEvenly => {
                let extra = leftover / (items.len() as f32 + 1.0);
                (extra, extra)
            }
        };
        let mut indices: Vec<usize> = (0..items.len()).collect();
        if reverse { indices.reverse(); }
        for idx in indices {
            let item = &items[idx];
            let st = flex_item_style(item);
            let margins = flex_item_margins(item, content_width);
            let align = match st.align_self {
                AlignSelf::Auto => style.align_items,
                AlignSelf::Stretch => AlignItems::Stretch,
                AlignSelf::FlexStart => AlignItems::FlexStart,
                AlignSelf::FlexEnd => AlignItems::FlexEnd,
                AlignSelf::Center => AlignItems::Center,
                AlignSelf::Baseline => AlignItems::Baseline,
            };
            let bw = cross_widths[idx];
            let outer_w = bw + margins[1] + margins[3];
            let cross_offset = match align {
                AlignItems::Stretch => 0.0,
                AlignItems::FlexStart | AlignItems::Baseline => 0.0,
                AlignItems::FlexEnd => (content_width - outer_w).max(0.0),
                AlignItems::Center => ((content_width - outer_w) / 2.0).max(0.0),
            };
            let margin_box_x = content_x + cross_offset;
            let border_y = content_y + cursor_y + margins[0];
            let res = measure_item(
                ctx, item, Some(main_sizes[idx]), Some(bw),
                Containing { x: margin_box_x, width: content_width, height: content_h_spec },
                border_y, opacity, hidden,
            );
            let _ = res;
            cursor_y += margins[0] + main_sizes[idx] + margins[2] + main_gap + spacing_extra;
        }
        total_height = content_h_spec.unwrap_or(total_cross_height(&mut cursor_y, main_gap, spacing_extra));
        let _ = abs_scope_start;
    }
    total_height
}

fn total_cross_height(cursor_y: &mut f32, main_gap: f32, spacing_extra: f32) -> f32 {
    (*cursor_y - main_gap - spacing_extra).max(0.0)
}

fn effective_align_items(item_style: &ComputedStyle, container_style: &ComputedStyle) -> AlignItems {
    match item_style.align_self {
        AlignSelf::Auto => container_style.align_items,
        AlignSelf::Stretch => AlignItems::Stretch,
        AlignSelf::FlexStart => AlignItems::FlexStart,
        AlignSelf::FlexEnd => AlignItems::FlexEnd,
        AlignSelf::Center => AlignItems::Center,
        AlignSelf::Baseline => AlignItems::Baseline,
    }
}

fn inline_tokens_max_width(ctx: &mut LayoutCtx, tokens: &[InlineToken], container_style: &ComputedStyle) -> f32 {
    let mut max_w = 0.0f32;
    let mut cur = 0.0f32;
    let mut proc = false;
    for tok in tokens {
        match tok {
            InlineToken::Word { width, .. } => {
                if proc { cur += width; }
                else { cur = *width; proc = true; }
            }
            InlineToken::Space { width, .. } => {
                if proc { cur += width; }
            }
            InlineToken::Break { .. } => {
                max_w = max_w.max(cur);
                cur = 0.0;
                proc = false;
            }
            InlineToken::Image { content_w, content_h, margins, pad, border, .. } => {
                let w = content_w + pad[1] + pad[3] + border[1] + border[3] + margins[1] + margins[3];
                if proc { cur += w; } else { cur = w; proc = true; }
            }
            InlineToken::InlineBox { border_w, margins, .. } => {
                let w = border_w + margins[1] + margins[3];
                if proc { cur += w; } else { cur = w; proc = true; }
            }
        }
    }
    max_w.max(cur)
}

// ---------------------------------------------------------------------------
// Table layout
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct TableCellSlot {
    node: usize,
    row: usize,
    col: usize,
    colspan: usize,
    rowspan: usize,
}

#[derive(Clone, Default)]
struct TableGrid {
    row_count: usize,
    col_count: usize,
    slots: Vec<TableCellSlot>,
}

fn parse_span_attr(el: &super::dom::ElementData, name: &str) -> usize {
    el.attr(name).and_then(|v| v.trim().parse::<usize>().ok()).unwrap_or(1).max(1)
}

fn build_table_grid(ctx: &LayoutCtx, table_node: usize) -> TableGrid {
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let children: Vec<usize> = ctx.dom.nodes[table_node].children.clone();
    for child in children {
        let Some(cs) = ctx.styles.get(&child) else { continue };
        if matches!(cs.display, Display::None) { continue; }
        match cs.display {
            Display::TableRow => rows.push(vec![child]),
            Display::TableRowGroup | Display::TableHeaderGroup | Display::TableFooterGroup => {
                let row_nodes: Vec<usize> = ctx.dom.nodes[child].children.clone();
                for rn in row_nodes {
                    if let Some(rs) = ctx.styles.get(&rn) {
                        if matches!(rs.display, Display::None) { continue; }
                        if matches!(rs.display, Display::TableRow) {
                            rows.push(vec![rn]);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    // Expand each row into cells (cells can also be direct children of a row).
    let mut cell_rows: Vec<Vec<usize>> = Vec::new();
    for row in &rows {
        let tr = row[0];
        let cells: Vec<usize> = ctx.dom.nodes[tr].children.clone();
        let filtered: Vec<usize> = cells.into_iter().filter(|&c| {
            if let Some(s) = ctx.styles.get(&c) {
                if matches!(s.display, Display::None) { return false; }
                matches!(s.display, Display::TableCell)
                    || ctx.dom.tag(c).map(|t| t == "td" || t == "th").unwrap_or(false)
            } else {
                false
            }
        }).collect();
        cell_rows.push(filtered);
    }
    let row_count = cell_rows.len();
    let mut occupied: Vec<Vec<bool>> = vec![vec![]; row_count];
    let mut slots: Vec<TableCellSlot> = Vec::new();
    let mut col_count = 0usize;
    for (r, cells) in cell_rows.iter().enumerate() {
        let mut next_col = 0usize;
        for &cell in cells {
            let el = match ctx.dom.element(cell) { Some(e) => e, None => continue };
            let colspan = parse_span_attr(el, "colspan");
            let rowspan = parse_span_attr(el, "rowspan").min(row_count.saturating_sub(r).max(1));
            // Find next free column at or after next_col.
            let mut col = next_col;
            loop {
                if col >= occupied[r].len() {
                    occupied[r].resize(col + 1, false);
                }
                if !occupied[r][col] { break; }
                col += 1;
            }
            // Mark occupancy.
            for rr in r..(r + rowspan).min(row_count).max(r + 1) {
                if occupied.len() <= rr { break; }
                if occupied[rr].len() < col + colspan {
                    occupied[rr].resize(col + colspan, false);
                }
                for cc in col..(col + colspan) {
                    occupied[rr][cc] = true;
                }
            }
            col_count = col_count.max(col + colspan);
            slots.push(TableCellSlot { node: cell, row: r, col, colspan, rowspan });
            next_col = col + colspan;
        }
        if occupied[r].len() > col_count {
            col_count = occupied[r].len();
        }
    }
    TableGrid { row_count, col_count, slots }
}

fn cell_preferred_width(ctx: &mut LayoutCtx, cell_node: usize, cell_style: &ComputedStyle, available: f32) -> f32 {
    // Explicit width on the cell itself.
    if let Some(spec) = cell_style.width.resolve_width(available) {
        return explicit_width_pair(cell_style, available, spec, false).0;
    }
    let pad_border = cell_style.resolved_padding(available)[1] + cell_style.resolved_padding(available)[3]
        + cell_style.border[1].effective_width() + cell_style.border[3].effective_width();
    let children: Vec<usize> = ctx.dom.nodes[cell_node].children.clone();
    let mut max_line = 0.0f32;
    let mut cur = 0.0f32;
    let mut block_max = 0.0f32;
    let mut has_block = false;
    for child in children {
        match &ctx.dom.nodes[child].kind {
            NodeKind::Text(text) => {
                let tstyle = TextStyle::from_style(cell_style, cell_style.text_decoration, cell_style.background_color, 1.0);
                let collapsed = collapse_for_measure(text, cell_style.white_space);
                if !collapsed.trim().is_empty() {
                    let w = ctx.measurer.measure(&collapsed, &tstyle);
                    cur += w;
                }
            }
            NodeKind::Element(_) => {
                let Some(cs) = ctx.styles.get(&child).cloned() else { continue };
                if matches!(cs.display, Display::None) { continue; }
                if cs.display.is_block_level() || cs.float != FloatSide::None {
                    max_line = max_line.max(cur);
                    cur = 0.0;
                    has_block = true;
                    let w = preferred_border_width(ctx, child, &cs, available);
                    let m = cs.resolved_margin(available);
                    block_max = block_max.max(w + m[1] + m[3]);
                } else {
                    let w = inline_preferred_width(ctx, child, &cs, available);
                    cur += w;
                }
            }
            _ => {}
        }
    }
    max_line = max_line.max(cur);
    let content = if has_block { max_line.max(block_max) } else { max_line };
    content + pad_border
}

fn table_preferred_content_width(ctx: &mut LayoutCtx, table_node: usize, style: &ComputedStyle, available: f32) -> f32 {
    let grid = build_table_grid(ctx, table_node);
    if grid.col_count == 0 {
        return 0.0;
    }
    let mut col_pref = vec![0.0f32; grid.col_count];
    for slot in &grid.slots {
        let Some(cs) = ctx.styles.get(&slot.node).cloned() else { continue };
        let w = cell_preferred_width(ctx, slot.node, &cs, available);
        if slot.colspan == 1 {
            col_pref[slot.col] = col_pref[slot.col].max(w);
        } else {
            let span = slot.colspan.min(grid.col_count - slot.col);
            let existing: f32 = (slot.col..slot.col + span).map(|c| col_pref[c]).sum();
            if existing < w {
                let deficit = (w - existing) / span as f32;
                for c in slot.col..slot.col + span { col_pref[c] += deficit; }
            }
        }
    }
    // Apply col/colgroup style widths.
    apply_col_widths(ctx, table_node, &grid, available, &mut col_pref, true);
    let spacing = table_spacing(style, ctx.dom.element(table_node));
    let collapse = matches!(style.border_collapse, BorderCollapse::Collapse);
    let gap = if collapse { 0.0 } else { spacing[0] * (grid.col_count as f32 + 1.0) };
    col_pref.iter().sum::<f32>() + gap
}

fn apply_col_widths(ctx: &LayoutCtx, table_node: usize, grid: &TableGrid, available: f32, col_pref: &mut [f32], intrinsic: bool) {
    let mut col_index = 0usize;
    let children: Vec<usize> = ctx.dom.nodes[table_node].children.clone();
    fn handle_col(ctx: &LayoutCtx, col: usize, grid: &TableGrid, available: f32, col_pref: &mut [f32], intrinsic: bool) {
        if col >= grid.col_count { return; }
        let Some(cs) = ctx.styles.get(&col) else { return };
        if let Some(spec) = cs.width.resolve_width(available) {
            let (bw, _) = explicit_width_pair(cs, available, spec, false);
            if intrinsic { col_pref[col] = col_pref[col].max(bw); } else { col_pref[col] = bw; }
        }
    }
    for child in children {
        if let Some(el) = ctx.dom.element(child) {
            if el.tag == "col" {
                handle_col(ctx, child, grid, available, col_pref, intrinsic);
                col_index += 1;
            } else if el.tag == "colgroup" {
                let cols: Vec<usize> = ctx.dom.nodes[child].children.clone();
                let mut group_col = col_index;
                let mut group_span = 0usize;
                for c in cols {
                    if let Some(cel) = ctx.dom.element(c) {
                        if cel.tag == "col" {
                            handle_col(ctx, c, grid, available, col_pref, intrinsic);
                            group_col += 1;
                            group_span += 1;
                        }
                    }
                }
                if group_span == 0 {
                    if let Some(cs) = ctx.styles.get(&child) {
                        if let Some(spec) = cs.width.resolve_width(available) {
                            let (bw, _) = explicit_width_pair(cs, available, spec, false);
                            if col_index < grid.col_count {
                                if intrinsic { col_pref[col_index] = col_pref[col_index].max(bw); } else { col_pref[col_index] = bw; }
                            }
                        }
                    }
                }
                col_index = group_col;
            }
        }
    }
}

fn table_spacing(style: &ComputedStyle, table_el: Option<&super::dom::ElementData>) -> [f32; 2] {
    if matches!(style.border_collapse, BorderCollapse::Collapse) {
        return [0.0, 0.0];
    }
    if let Some(el) = table_el {
        if let Some(cs) = el.attr("cellspacing") {
            if let Ok(v) = cs.trim().parse::<f32>() {
                return [v.max(0.0), v.max(0.0)];
            }
        }
    }
    style.border_spacing
}

fn layout_table(
    ctx: &mut LayoutCtx,
    table_node: usize,
    style: &ComputedStyle,
    content_x: f32,
    content_y: f32,
    content_width: f32,
    content_h_spec: Option<f32>,
    opacity: f32,
    hidden: bool,
    _abs_scope_start: usize,
) -> f32 {
    let grid = build_table_grid(ctx, table_node);
    if grid.col_count == 0 {
        return 0.0;
    }
    let spacing = table_spacing(style, ctx.dom.element(table_node));
    let collapse = matches!(style.border_collapse, BorderCollapse::Collapse);
    let sx = if collapse { 0.0 } else { spacing[0] };
    let sy = if collapse { 0.0 } else { spacing[1] };
    let cols = grid.col_count;
    let table_border_attr = ctx
        .dom
        .element(table_node)
        .and_then(|e| e.attr("border"))
        .map(|b| !b.trim().is_empty() && b.trim() != "0")
        .unwrap_or(false);
    let cellpadding_attr: Option<f32> = ctx
        .dom
        .element(table_node)
        .and_then(|e| e.attr("cellpadding"))
        .and_then(|v| v.trim().parse::<f32>().ok());

    // Column widths: preferred width from cells.
    let avail_for_cells = content_width;
    let mut col_pref: Vec<f32> = vec![0.0; cols];
    let mut col_min: Vec<f32> = vec![0.0; cols];
    let mut col_fixed: Vec<Option<f32>> = vec![None; cols];
    let mut col_pct: Vec<Option<f32>> = vec![None; cols];
    for slot in &grid.slots {
        let Some(cs) = ctx.styles.get(&slot.node).cloned() else { continue };
        let pref = cell_preferred_width(ctx, slot.node, &cs, avail_for_cells);
        let span = slot.colspan.min(cols - slot.col);
        // Minimum column width estimate: at least the cell's padding+border and
        // longest unbreakable word.
        let padb = cs.resolved_padding(avail_for_cells)[1] + cs.resolved_padding(avail_for_cells)[3]
            + cs.border[1].effective_width() + cs.border[3].effective_width();
        let children: Vec<usize> = ctx.dom.nodes[slot.node].children.clone();
        let mut longest = 0.0f32;
        for child in children {
            if let NodeKind::Text(text) = &ctx.dom.nodes[child].kind {
                let tstyle = TextStyle::from_style(&cs, cs.text_decoration, cs.background_color, 1.0);
                longest = longest.max(min_content_width_for_text(ctx, text, &tstyle));
            }
        }
        let minw = (longest + padb).max(4.0);
        if span == 1 {
            col_pref[slot.col] = col_pref[slot.col].max(pref);
            col_min[slot.col] = col_min[slot.col].max(minw);
            if let Some(spec) = cs.width.resolve_width(avail_for_cells) {
                if matches!(cs.width, Size::Pct(_)) {
                    if let Size::Pct(p) = cs.width {
                        col_pct[slot.col] = Some(p);
                    }
                } else {
                    let (bw, _) = explicit_width_pair(&cs, avail_for_cells, spec, false);
                    col_fixed[slot.col] = Some(col_fixed[slot.col].map(|x| x.max(bw)).unwrap_or(bw));
                    col_pref[slot.col] = col_pref[slot.col].max(bw);
                }
            }
        } else {
            let existing: f32 = (slot.col..slot.col + span).map(|c| col_pref[c]).sum();
            if existing < pref {
                let deficit = (pref - existing) / span as f32;
                for c in slot.col..slot.col + span { col_pref[c] += deficit; }
            }
            let existing_min: f32 = (slot.col..slot.col + span).map(|c| col_min[c]).sum();
            if existing_min < minw {
                let deficit = (minw - existing_min) / span as f32;
                for c in slot.col..slot.col + span { col_min[c] += deficit; }
            }
        }
    }
    apply_col_widths(ctx, table_node, &grid, avail_for_cells, &mut col_pref, true);

    // Distribute table content width among columns.
    let spacing_total = sx * (cols as f32 + 1.0);
    let mut col_widths = vec![0.0f32; cols];
    if collapse {
        // Collapsed borders don't remove spacing width but column borders overlap;
        // columns still share the full content width.
    }
    let target_cols_width = (content_width - spacing_total).max(0.0);
    // Begin with preferred widths scaled/allocated to target.
    let mut fixed_total = 0.0f32;
    let mut pct_total = 0.0f32;
    let mut auto_indices: Vec<usize> = Vec::new();
    for c in 0..cols {
        if let Some(f) = col_fixed[c] {
            col_widths[c] = f;
            fixed_total += f;
        } else if let Some(p) = col_pct[c] {
            let w = target_cols_width * p / 100.0;
            col_widths[c] = w;
            pct_total += w;
        } else {
            auto_indices.push(c);
        }
    }
    let remaining = (target_cols_width - fixed_total - pct_total).max(0.0);
    let auto_pref_total: f32 = auto_indices.iter().map(|&c| col_pref[c].max(col_min[c])).sum();
    if auto_indices.is_empty() {
        // Scale fixed/pct widths down if they exceed the target.
        let used = fixed_total + pct_total;
        if used > target_cols_width && used > 0.0 {
            let scale = target_cols_width / used;
            for c in 0..cols { col_widths[c] *= scale; }
        }
    } else if auto_pref_total > 0.0 && remaining > 0.0 {
        for &c in &auto_indices {
            col_widths[c] = remaining * col_pref[c].max(col_min[c]) / auto_pref_total;
        }
    } else if !auto_indices.is_empty() {
        let each = remaining / auto_indices.len() as f32;
        for &c in &auto_indices { col_widths[c] = each; }
    }
    // Ensure very narrow columns remain usable; allow overflow only when fixed
    // widths demand it. If auto columns shrink below their min width scale all.
    let min_total: f32 = col_min.iter().sum();
    if min_total > target_cols_width && auto_indices.len() > 0 {
        let current_auto: Vec<usize> = auto_indices.clone();
        let current_tot: f32 = current_auto.iter().map(|&c| col_widths[c]).sum();
        let min_auto_tot: f32 = current_auto.iter().map(|&c| col_min[c]).sum();
        if current_tot > 0.0 && min_auto_tot > 0.0 {
            let factor = (min_auto_tot / current_tot).min(1.0);
            let _ = factor;
        }
        // Keep min widths if they fit after scaling fixed? simplify.
    }

    // Collect cell styles and measure rows.
    let mut measured_cell_heights: Vec<f32> = vec![0.0; grid.slots.len()];
    let mut cell_border_widths: Vec<f32> = vec![0.0; grid.slots.len()];
    let mut cell_natural_content_h: Vec<f32> = vec![0.0; grid.slots.len()];
    let mut cell_x_rel: Vec<f32> = vec![0.0; grid.slots.len()];
    for (si, slot) in grid.slots.iter().enumerate() {
        let span = slot.colspan.min(cols - slot.col);
        let bw: f32 = (slot.col..slot.col + span).map(|c| col_widths[c]).sum::<f32>()
            + if span > 1 { sx * (span as f32 - 1.0) } else { 0.0 };
        cell_border_widths[si] = bw;
        cell_x_rel[si] = sx + (0..slot.col).map(|c| col_widths[c]).sum::<f32>() + sx * slot.col as f32;
        let mut cs = ctx.styles.get(&slot.node).cloned().unwrap_or_else(ComputedStyle::initial);
        cs.margin = [Size::Px(0.0); 4];
        cs.position = Position::Static;
        cs.float = FloatSide::None;
        // Default UA padding overridden by HTML cellpadding attribute.
        if let Some(cp) = cellpadding_attr {
            cs.padding = [Size::Px(cp.max(0.0)); 4];
        }
        if table_border_attr && cs.border.iter().all(|b| b.effective_width() == 0.0) && collapse == false {
            for side in cs.border.iter_mut() {
                side.width = 1.0;
                side.style = BorderStyle::Solid;
                side.color = Some(Color::rgba(128, 128, 128, 255));
            }
        }
        // Measure pass into temporary items (discard).
        let save_items = ctx.items.len();
        let save_abs = ctx.pending_abs.len();
        let mut lf = Vec::new();
        let res = layout_block(
            ctx, slot.node, &cs,
            Containing { x: 0.0, width: bw, height: None },
            0.0, Some(bw), None, opacity, hidden, false, &mut lf, None, 0.0,
        );
        let natural_border_h = res.border_height;
        ctx.items.truncate(save_items);
        ctx.pending_abs.truncate(save_abs);
        measured_cell_heights[si] = natural_border_h;
        let padb_y = cs.resolved_padding(bw)[0] + cs.resolved_padding(bw)[2]
            + cs.border[0].effective_width() + cs.border[2].effective_width();
        cell_natural_content_h[si] = (natural_border_h - padb_y).max(0.0);
    }

    // Row heights from single-row cells, then account for rowspan cells.
    let mut row_heights = vec![0.0f32; grid.row_count];
    for (si, slot) in grid.slots.iter().enumerate() {
        if slot.rowspan <= 1 {
            row_heights[slot.row] = row_heights[slot.row].max(measured_cell_heights[si]);
        }
    }
    // Rowspan deficits in increasing row order.
    let mut order: Vec<usize> = (0..grid.slots.len()).collect();
    order.sort_by_key(|&si| grid.slots[si].row);
    for si in order {
        let slot = &grid.slots[si];
        if slot.rowspan > 1 {
            let r0 = slot.row;
            let r1 = (r0 + slot.rowspan).min(grid.row_count);
            let span_gap = if collapse { 0.0 } else { sy * (r1 - r0 - 1) as f32 };
            let existing: f32 = row_heights[r0..r1].iter().sum::<f32>() + span_gap;
            if existing < measured_cell_heights[si] && r1 > r0 {
                let deficit = measured_cell_heights[si] - existing;
                row_heights[r1 - 1] += deficit;
            }
        }
    }

    // Caption layout.
    let mut caption_h = 0.0f32;
    let caption_nodes: Vec<usize> = ctx.dom.nodes[table_node].children.clone();
    for c in caption_nodes {
        if ctx.styles.get(&c).map(|s| matches!(s.display, Display::TableCaption)).unwrap_or(false) {
            let Some(cs) = ctx.styles.get(&c).cloned() else { continue };
            let mut lf = Vec::new();
            let res = layout_block(
                ctx, c, &cs,
                Containing { x: content_x, width: content_width, height: None },
                content_y, None, None, opacity, hidden, false, &mut lf, None, 0.0,
            );
            caption_h += res.border_height;
            break;
        }
    }

    // Total table content height.
    let rows_total: f32 = row_heights.iter().sum::<f32>()
        + if collapse { 0.0 } else { sy * (grid.row_count as f32 + 1.0) };
    let total_content_h = caption_h + rows_total;

    // Final cell layout and placement.
    let mut row_y = vec![0.0f32; grid.row_count];
    let mut y_cursor = caption_h + sy;
    for r in 0..grid.row_count {
        row_y[r] = y_cursor;
        y_cursor += row_heights[r] + sy;
    }
    for (si, slot) in grid.slots.iter().enumerate() {
        let mut cs = ctx.styles.get(&slot.node).cloned().unwrap_or_else(ComputedStyle::initial);
        cs.margin = [Size::Px(0.0); 4];
        cs.position = Position::Static;
        cs.float = FloatSide::None;
        if let Some(cp) = cellpadding_attr {
            cs.padding = [Size::Px(cp.max(0.0)); 4];
        }
        if table_border_attr && cs.border.iter().all(|b| b.effective_width() == 0.0) && !collapse {
            for side in cs.border.iter_mut() {
                side.width = 1.0;
                side.style = BorderStyle::Solid;
                side.color = Some(Color::rgba(128, 128, 128, 255));
            }
        }
        let bw = cell_border_widths[si];
        let r0 = slot.row;
        let r1 = (r0 + slot.rowspan).min(grid.row_count).max(r0 + 1);
        let span_height: f32 = row_heights[r0..r1].iter().sum::<f32>()
            + if collapse { 0.0 } else { sy * (r1 - r0 - 1) as f32 };
        let padb_y = cs.resolved_padding(bw)[0] + cs.resolved_padding(bw)[2]
            + cs.border[0].effective_width() + cs.border[2].effective_width();
        let natural_content = cell_natural_content_h[si];
        let available_content = (span_height - padb_y).max(natural_content);
        let extra = (available_content - natural_content).max(0.0);
        let valign_off = match cs.vertical_align {
            VerticalAlign::Middle => extra / 2.0,
            VerticalAlign::Bottom => extra,
            _ => 0.0,
        };
        let items_start = ctx.items.len();
        let mut lf = Vec::new();
        let res = layout_block(
            ctx, slot.node, &cs,
            Containing { x: 0.0, width: bw, height: Some(span_height) },
            0.0,
            Some(bw),
            Some(span_height),
            opacity,
            hidden,
            false,
            &mut lf,
            None,
            valign_off,
        );
        let items_end = ctx.items.len();
        let abs_x = content_x + cell_x_rel[si];
        let abs_y = content_y + row_y[slot.row];
        let dx = abs_x - res.border_x;
        let dy = abs_y - res.border_y;
        if dx != 0.0 || dy != 0.0 {
            for item in &mut ctx.items[items_start..items_end] {
                shift_item(item, dx, dy);
            }
        }
    }

    let _ = content_h_spec;
    total_content_h
}

// ---------------------------------------------------------------------------
// Background layers, gradients, background-size/repeat/position
// ---------------------------------------------------------------------------

fn resolve_bg_dim(size: Size, base: f32) -> Option<f32> {
    match size {
        Size::Auto => None,
        Size::Px(v) => Some(v),
        Size::Pct(p) => Some(base * p / 100.0),
        Size::Calc { px, pct } => Some(px + base * pct / 100.0),
    }
}

fn bg_position_offset(pos: BackgroundPosition, area_len: f32, tile_len: f32) -> f32 {
    match pos {
        BackgroundPosition::Pct(p) => (area_len - tile_len) * p / 100.0,
        BackgroundPosition::Px(v) => v,
    }
}

fn emit_background_items(
    ctx: &mut LayoutCtx,
    style: &ComputedStyle,
    opacity: f32,
    border_x: f32,
    border_y: f32,
    border_width: f32,
    border_height: f32,
    border_w: [f32; 4],
    bg_image_slot: usize,
) {
    let ix = border_x + border_w[3];
    let iy = border_y + border_w[0];
    let iw = (border_width - border_w[1] - border_w[3]).max(0.0);
    let ih = (border_height - border_w[0] - border_w[2]).max(0.0);
    if iw <= 0.0 || ih <= 0.0 {
        return;
    }
    let mut items: Vec<DrawItem> = Vec::new();
    if let Some(gradient) = style.background_gradient.clone() {
        items.push(DrawItem::Gradient {
            x: ix, y: iy, w: iw, h: ih, gradient,
        });
    } else if let Some(bg_url) = style.background_image.as_deref() {
        if !bg_url.to_ascii_lowercase().contains("gradient(") {
            if let Some(img) = ctx.images.get(bg_url) {
                let img_w = img.width as f32;
                let img_h = img.height as f32;
                if img_w > 0.0 && img_h > 0.0 {
                    let (mut tile_w, mut tile_h) = match style.background_size {
                        BackgroundSize::Auto => (img_w, img_h),
                        BackgroundSize::Cover => {
                            let s = (iw / img_w).max(ih / img_h);
                            (img_w * s, img_h * s)
                        }
                        BackgroundSize::Contain => {
                            let s = (iw / img_w).min(ih / img_h);
                            (img_w * s, img_h * s)
                        }
                        BackgroundSize::Explicit { w, h } => {
                            let rw = resolve_bg_dim(w, iw);
                            let rh = resolve_bg_dim(h, ih);
                            match (rw, rh) {
                                (Some(wv), Some(hv)) => (wv, hv),
                                (Some(wv), None) => (wv, wv * img_h / img_w),
                                (None, Some(hv)) => (hv * img_w / img_h, hv),
                                (None, None) => (img_w, img_h),
                            }
                        }
                    };
                    tile_w = tile_w.max(1.0);
                    tile_h = tile_h.max(1.0);
                    let off_x = bg_position_offset(style.background_position[0], iw, tile_w);
                    let off_y = bg_position_offset(style.background_position[1], ih, tile_h);
                    let rep_x = matches!(style.background_repeat[0], BgRepeat::Repeat | BgRepeat::Space | BgRepeat::Round);
                    let rep_y = matches!(style.background_repeat[1], BgRepeat::Repeat | BgRepeat::Space | BgRepeat::Round);
                    let kx_range: Vec<i32> = if rep_x {
                        let k_start = ((-off_x - tile_w) / tile_w).floor() as i32 + 1;
                        let k_end = ((iw - off_x) / tile_w).ceil() as i32;
                        (k_start..=k_end).collect()
                    } else { vec![0] };
                    let ky_range: Vec<i32> = if rep_y {
                        let k_start = ((-off_y - tile_h) / tile_h).floor() as i32 + 1;
                        let k_end = ((ih - off_y) / tile_h).ceil() as i32;
                        (k_start..=k_end).collect()
                    } else { vec![0] };
                    let render = if ctx.invert { img.render_inverted.clone() } else { img.render.clone() };
                    let mut count = 0usize;
                    'tiles: for &ky in &ky_range {
                        for &kx in &kx_range {
                            if count >= 400 { break 'tiles; }
                            let fx = ix + off_x + kx as f32 * tile_w;
                            let fy = iy + off_y + ky as f32 * tile_h;
                            let vx0 = fx.max(ix);
                            let vy0 = fy.max(iy);
                            let vx1 = (fx + tile_w).min(ix + iw);
                            let vy1 = (fy + tile_h).min(iy + ih);
                            if vx1 - vx0 <= 0.01 || vy1 - vy0 <= 0.01 { continue; }
                            items.push(DrawItem::BackgroundImage {
                                x: vx0, y: vy0, w: vx1 - vx0, h: vy1 - vy0,
                                full_x: fx, full_y: fy, full_w: tile_w, full_h: tile_h,
                                image: render.clone(),
                            });
                            count += 1;
                        }
                    }
                    let _ = opacity;
                }
            }
        }
    }
    if !items.is_empty() {
        ctx.items[bg_image_slot] = items.remove(0);
        for (i, item) in items.into_iter().enumerate() {
            ctx.items.insert(bg_image_slot + 1 + i, item);
        }
    }
}

// ---------------------------------------------------------------------------
// Display list post-processing: invert / zoom / transforms / clip-path
// ---------------------------------------------------------------------------

fn invert_color(c: Color) -> Color {
    Color { r: 255 - c.r, g: 255 - c.g, b: 255 - c.b, a: c.a }
}

pub fn invert_display_list(list: &mut DisplayList) {
    list.background = invert_color(list.background);
    for item in &mut list.items {
        match item {
            DrawItem::Rect { fill, border, .. } => {
                if let Some(c) = fill { *c = invert_color(*c); }
                for b in border.iter_mut() { b.color = invert_color(b.color); }
            }
            DrawItem::Text { style, .. } => {
                style.color = invert_color(style.color);
                if let Some(c) = &mut style.background_color { *c = invert_color(*c); }
            }
            DrawItem::Placeholder { fill, border, text_color, .. } => {
                *fill = invert_color(*fill);
                *border = invert_color(*border);
                *text_color = invert_color(*text_color);
            }
            DrawItem::Gradient { gradient, .. } => {
                for s in gradient.stops.iter_mut() { s.color = invert_color(s.color); }
            }
            DrawItem::PolygonFill { fill, .. } => *fill = invert_color(*fill),
            _ => {}
        }
    }
}

pub fn scale_display_list(list: &mut DisplayList, scale: f32) {
    if (scale - 1.0).abs() < 0.0001 { return; }
    list.width *= scale;
    list.height *= scale;
    for item in &mut list.items {
        match item {
            DrawItem::Rect { x, y, w, h, border, radius, .. } => {
                *x *= scale; *y *= scale; *w *= scale; *h *= scale;
                for b in border.iter_mut() { b.width *= scale; }
                for r in radius.iter_mut() { *r *= scale; }
            }
            DrawItem::Text { x, y, width, line_height, style, .. } => {
                *x *= scale; *y *= scale; *width *= scale; *line_height *= scale;
                style.font_size *= scale;
                style.line_height *= scale;
                style.vertical_shift *= scale;
            }
            DrawItem::Image { x, y, w, h, .. } | DrawItem::Placeholder { x, y, w, h, .. } => {
                *x *= scale; *y *= scale; *w *= scale; *h *= scale;
            }
            DrawItem::BackgroundImage { x, y, w, h, full_x, full_y, full_w, full_h, .. } => {
                *x *= scale; *y *= scale; *w *= scale; *h *= scale;
                *full_x *= scale; *full_y *= scale; *full_w *= scale; *full_h *= scale;
            }
            DrawItem::Gradient { x, y, w, h, .. } => { *x *= scale; *y *= scale; *w *= scale; *h *= scale; }
            DrawItem::PolygonFill { points, .. } => {
                for (x, y) in points {
                    *x *= scale;
                    *y *= scale;
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Mat { a: f32, c: f32, e: f32, b: f32, d: f32, f: f32 }
impl Mat {
    fn identity() -> Self { Self { a: 1.0, c: 0.0, e: 0.0, b: 0.0, d: 1.0, f: 0.0 } }
    fn mul(self, rhs: Mat) -> Self {
        Self {
            a: self.a * rhs.a + self.c * rhs.b,
            c: self.a * rhs.c + self.c * rhs.d,
            e: self.a * rhs.e + self.c * rhs.f + self.e,
            b: self.b * rhs.a + self.d * rhs.b,
            d: self.b * rhs.c + self.d * rhs.d,
            f: self.b * rhs.e + self.d * rhs.f + self.f,
        }
    }
}

fn resolve_transform_len(size: Size, base: f32) -> f32 {
    match size {
        Size::Auto => 0.0,
        Size::Px(v) => v,
        Size::Pct(p) => base * p / 100.0,
        Size::Calc { px, pct } => px + base * pct / 100.0,
    }
}

fn transform_matrix(ops: &[TransformOp], border_w: f32, border_h: f32) -> Mat {
    let mut m = Mat::identity();
    for op in ops {
        let lm = match op {
            TransformOp::Translate(x, y) => Mat { a: 1.0, c: 0.0, e: resolve_transform_len(*x, border_w), b: 0.0, d: 1.0, f: resolve_transform_len(*y, border_h) },
            TransformOp::Scale(sx, sy) => Mat { a: *sx, c: 0.0, e: 0.0, b: 0.0, d: *sy, f: 0.0 },
        };
        m = m.mul(lm);
    }
    m
}

fn apply_transform_and_clip(
    ctx: &mut LayoutCtx,
    style: &ComputedStyle,
    start_idx: usize,
    border_x: f32,
    border_y: f32,
    border_width: f32,
    border_height: f32,
) {
    if start_idx >= ctx.items.len() { return; }
    let mut tb_x = border_x;
    let mut tb_y = border_y;
    let mut tb_w = border_width;
    let mut tb_h = border_height;
    if !style.transform_ops.is_empty() {
        let m = transform_matrix(&style.transform_ops, border_width, border_height);
        let ox = border_x + resolve_transform_len(style.transform_origin[0], border_width);
        let oy = border_y + resolve_transform_len(style.transform_origin[1], border_height);
        let ax = m.a.abs();
        let ay = m.d.abs();
        let tx = ox + m.a * (border_x - ox) + m.e;
        let ty = oy + m.d * (border_y - oy) + m.f;
        tb_x = tx;
        tb_y = ty;
        tb_w = border_width * ax;
        tb_h = border_height * ay;
        let avg_scale = ((ax * ay).sqrt()).max(0.0001);
        for item in &mut ctx.items[start_idx..] {
            match item {
                DrawItem::Rect { x, y, w, h, border, radius, .. } => {
                    let old = (*x, *y);
                    *x = ox + m.a * (old.0 - ox) + m.e;
                    *y = oy + m.d * (old.1 - oy) + m.f;
                    *w *= ax; *h *= ay;
                    for (idx, b) in border.iter_mut().enumerate() {
                        b.width *= if idx == 1 || idx == 3 { ax } else { ay };
                    }
                    for r in radius.iter_mut() { *r *= avg_scale; }
                }
                DrawItem::Text { x, y, width, line_height, style, .. } => {
                    let old = (*x, *y);
                    *x = ox + m.a * (old.0 - ox) + m.e;
                    *y = oy + m.d * (old.1 - oy) + m.f;
                    *width *= ax;
                    *line_height *= ay;
                    style.font_size *= ay;
                    style.line_height *= ay;
                    style.vertical_shift *= ay;
                }
                DrawItem::Image { x, y, w, h, .. } | DrawItem::Placeholder { x, y, w, h, .. } => {
                    let old = (*x, *y);
                    *x = ox + m.a * (old.0 - ox) + m.e;
                    *y = oy + m.d * (old.1 - oy) + m.f;
                    *w *= ax; *h *= ay;
                }
                DrawItem::BackgroundImage { x, y, w, h, full_x, full_y, full_w, full_h, .. } => {
                    let old = (*x, *y, *full_x, *full_y);
                    *x = ox + m.a * (old.0 - ox) + m.e;
                    *y = oy + m.d * (old.1 - oy) + m.f;
                    *full_x = ox + m.a * (old.2 - ox) + m.e;
                    *full_y = oy + m.d * (old.3 - oy) + m.f;
                    *w *= ax; *h *= ay; *full_w *= ax; *full_h *= ay;
                }
                DrawItem::Gradient { x, y, w, h, .. } => {
                    let old = (*x, *y);
                    *x = ox + m.a * (old.0 - ox) + m.e;
                    *y = oy + m.d * (old.1 - oy) + m.f;
                    *w *= ax; *h *= ay;
                }
                DrawItem::PolygonFill { points, .. } => {
                    for (x, y) in points {
                        *x = ox + m.a * (*x - ox) + m.e;
                        *y = oy + m.d * (*y - oy) + m.f;
                    }
                }
            }
        }
    }
    if let Some(clip) = style.clip_path.as_ref() {
        let build_len = |sz: Size, base: f32| resolve_transform_len(sz, base);
        let mut polygon_clip: Option<Vec<(f32, f32)>> = None;
        let bbox: Option<(f32, f32, f32, f32)> = match clip {
            ClipPath::Inset { top, right, bottom, left } => {
                let t = build_len(*top, tb_h);
                let r = build_len(*right, tb_w);
                let b = build_len(*bottom, tb_h);
                let l = build_len(*left, tb_w);
                Some((tb_x + l, tb_y + t, (tb_w - l - r).max(0.0), (tb_h - t - b).max(0.0)))
            }
            ClipPath::Rect { top, right, bottom, left } => {
                let t = match top { Size::Auto => 0.0, _ => build_len(*top, tb_h) };
                let r = match right { Size::Auto => tb_w, _ => build_len(*right, tb_w) };
                let b = match bottom { Size::Auto => tb_h, _ => build_len(*bottom, tb_h) };
                let l = match left { Size::Auto => 0.0, _ => build_len(*left, tb_w) };
                Some((tb_x + l, tb_y + t, (r - l).max(0.0), (b - t).max(0.0)))
            }
            ClipPath::Circle { radius, cx, cy } => {
                let r = match radius {
                    Size::Pct(p) => tb_w.min(tb_h) * p / 100.0,
                    other => build_len(*other, tb_w.min(tb_h)),
                };
                let cxv = build_len(*cx, tb_w);
                let cyv = build_len(*cy, tb_h);
                let (ccx, ccy) = (tb_x + cxv, tb_y + cyv);
                polygon_clip = Some(ellipse_polygon(ccx, ccy, r.max(0.0), r.max(0.0)));
                Some((ccx - r, ccy - r, r * 2.0, r * 2.0))
            }
            ClipPath::Ellipse { rx, ry, cx, cy } => {
                let rxv = match rx { Size::Pct(p) => tb_w * p / 100.0, other => build_len(*other, tb_w) };
                let ryv = match ry { Size::Pct(p) => tb_h * p / 100.0, other => build_len(*other, tb_h) };
                let cxv = build_len(*cx, tb_w);
                let cyv = build_len(*cy, tb_h);
                let (ccx, ccy) = (tb_x + cxv, tb_y + cyv);
                polygon_clip = Some(ellipse_polygon(ccx, ccy, rxv.max(0.0), ryv.max(0.0)));
                Some((ccx - rxv, ccy - ryv, rxv * 2.0, ryv * 2.0))
            }
            ClipPath::Polygon(pts) => {
                if pts.is_empty() { None } else {
                    let absolute: Vec<(f32, f32)> = pts
                        .iter()
                        .map(|(x, y)| (tb_x + x * tb_w, tb_y + y * tb_h))
                        .collect();
                    let minx = pts.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
                    let maxx = pts.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max);
                    let miny = pts.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
                    let maxy = pts.iter().map(|p| p.1).fold(f32::NEG_INFINITY, f32::max);
                    polygon_clip = Some(absolute);
                    Some((tb_x + minx * tb_w, tb_y + miny * tb_h, (maxx - minx) * tb_w, (maxy - miny) * tb_h))
                }
            }
        };
        if let Some((cx, cy, cw, ch)) = bbox {
            let cx0 = cx;
            let cy0 = cy;
            let cx1 = cx + cw.max(0.0);
            let cy1 = cy + ch.max(0.0);
            let mut polygon_fills = Vec::new();
            for (relative_idx, item) in ctx.items[start_idx..].iter_mut().enumerate() {
                match item {
                    DrawItem::Rect { x, y, w, h, fill, border, .. } => {
                        // Keep solid, borderless box backgrounds faithful to a
                        // polygon clip instead of reducing the polygon to its AABB.
                        // Image/text/border clipping below remains rectangular.
                        if let (Some(poly), Some(color)) = (polygon_clip.as_ref(), *fill) {
                            if color.is_visible() && border.iter().all(|side| side.width <= 0.0) {
                                let clipped = clip_polygon_to_rect(poly, *x, *y, *x + *w, *y + *h);
                                if clipped.len() >= 3 {
                                    polygon_fills.push((start_idx + relative_idx, clipped, color));
                                }
                                *fill = None;
                            }
                        }
                        let nx0 = (*x).max(cx0);
                        let ny0 = (*y).max(cy0);
                        let nx1 = (*x + *w).min(cx1);
                        let ny1 = (*y + *h).min(cy1);
                        if nx1 <= nx0 || ny1 <= ny0 {
                            *w = 0.0; *h = 0.0;
                        } else {
                            *x = nx0; *y = ny0; *w = nx1 - nx0; *h = ny1 - ny0;
                        }
                    }
                    DrawItem::Image { x, y, w, h, .. } |
                    DrawItem::Placeholder { x, y, w, h, .. } |
                    DrawItem::Gradient { x, y, w, h, .. } => {
                        let nx0 = (*x).max(cx0);
                        let ny0 = (*y).max(cy0);
                        let nx1 = (*x + *w).min(cx1);
                        let ny1 = (*y + *h).min(cy1);
                        if nx1 <= nx0 || ny1 <= ny0 {
                            *w = 0.0; *h = 0.0;
                        } else {
                            *x = nx0; *y = ny0; *w = nx1 - nx0; *h = ny1 - ny0;
                        }
                    }
                    DrawItem::BackgroundImage { x, y, w, h, .. } => {
                        let nx0 = (*x).max(cx0);
                        let ny0 = (*y).max(cy0);
                        let nx1 = (*x + *w).min(cx1);
                        let ny1 = (*y + *h).min(cy1);
                        if nx1 <= nx0 || ny1 <= ny0 {
                            *w = 0.0; *h = 0.0;
                        } else {
                            *x = nx0; *y = ny0; *w = nx1 - nx0; *h = ny1 - ny0;
                        }
                    }
                    DrawItem::PolygonFill { points, .. } => {
                        *points = clip_polygon_to_rect(points, cx0, cy0, cx1, cy1);
                    }
                    DrawItem::Text { x, y, width, line_height, text, .. } => {
                        let tx0 = *x; let ty0 = *y;
                        let tx1 = tx0 + *width; let ty1 = ty0 + *line_height;
                        if tx1 <= cx0 || tx0 >= cx1 || ty1 <= cy0 || ty0 >= cy1 {
                            text.clear();
                            *width = 0.0;
                        }
                    }
                }
            }
            for (idx, points, fill) in polygon_fills {
                ctx.items[idx] = DrawItem::PolygonFill { points, fill };
            }
        }
    }
}

/// Approximate a circle/ellipse with a smooth 64-vertex path. GPUI supports
/// vector path fills but not arbitrary per-item clip masks.
fn ellipse_polygon(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<(f32, f32)> {
    const SEGMENTS: usize = 64;
    (0..SEGMENTS)
        .map(|i| {
            let angle = std::f32::consts::TAU * i as f32 / SEGMENTS as f32;
            (cx + rx * angle.cos(), cy + ry * angle.sin())
        })
        .collect()
}

/// Clip an arbitrary simple polygon against an axis-aligned rectangle using
/// Sutherland-Hodgman. The rectangle is convex, so concave CSS polygon subjects
/// remain valid single contours after clipping.
fn clip_polygon_to_rect(
    polygon: &[(f32, f32)],
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
) -> Vec<(f32, f32)> {
    if polygon.len() < 3 || right <= left || bottom <= top {
        return Vec::new();
    }
    let edges: [(u8, f32); 4] = [(0, left), (1, right), (2, top), (3, bottom)];
    let mut output = polygon.to_vec();
    for (edge, limit) in edges {
        if output.is_empty() { break; }
        let input = std::mem::take(&mut output);
        let inside = |(x, y): (f32, f32)| match edge {
            0 => x >= limit,
            1 => x <= limit,
            2 => y >= limit,
            _ => y <= limit,
        };
        let intersection = |a: (f32, f32), b: (f32, f32)| -> (f32, f32) {
            match edge {
                0 | 1 => {
                    let dx = b.0 - a.0;
                    let t = if dx.abs() < f32::EPSILON { 0.0 } else { (limit - a.0) / dx };
                    (limit, a.1 + (b.1 - a.1) * t)
                }
                _ => {
                    let dy = b.1 - a.1;
                    let t = if dy.abs() < f32::EPSILON { 0.0 } else { (limit - a.1) / dy };
                    (a.0 + (b.0 - a.0) * t, limit)
                }
            }
        };
        let mut previous = *input.last().unwrap();
        let mut previous_inside = inside(previous);
        for current in input {
            let current_inside = inside(current);
            match (previous_inside, current_inside) {
                (true, true) => output.push(current),
                (true, false) => output.push(intersection(previous, current)),
                (false, true) => {
                    output.push(intersection(previous, current));
                    output.push(current);
                }
                (false, false) => {}
            }
            previous = current;
            previous_inside = current_inside;
        }
    }
    output
}

// ---------------------------------------------------------------------------
// CSS grid layout
// ---------------------------------------------------------------------------

#[derive(Clone)]
enum GridChildKind {
    Element { node: usize, style: ComputedStyle },
    Text { nodes: Vec<usize>, style: ComputedStyle },
}

#[derive(Clone)]
struct GridChild {
    order: i32,
    dom_order: usize,
    kind: GridChildKind,
}

fn grid_child_style(child: &GridChild) -> &ComputedStyle {
    match &child.kind {
        GridChildKind::Element { style, .. } => style,
        GridChildKind::Text { style, .. } => style,
    }
}

fn layout_anonymous_text_block(
    ctx: &mut LayoutCtx,
    nodes: &[usize],
    style_in: &ComputedStyle,
    cont: Containing,
    border_y: f32,
    force_w: Option<f32>,
    force_h: Option<f32>,
    opacity_parent: f32,
    hidden: bool,
) -> BoxResult {
    let style = style_in.clone();
    let opacity = (opacity_parent * style.opacity).clamp(0.0, 1.0);
    let hidden_eff = effective_visibility(&style, hidden);
    let padding = style.resolved_padding(cont.width);
    let bw = style.border_widths();
    let pad_border_x = padding[1] + padding[3] + bw[1] + bw[3];
    let pad_border_y = padding[0] + padding[2] + bw[0] + bw[2];
    let margins = style.resolved_margin(cont.width);
    let ml = margins[1]; let mr = margins[3];
    let (border_w, content_w) = if let Some(fw) = force_w {
        let (b, c) = explicit_width_pair(&style, cont.width, fw, true);
        clamp_width(&style, cont.width, b, c)
    } else {
        let pref = preferred_border_width(ctx, *nodes.first().unwrap_or(&0), &style, cont.width.max(1.0));
        let (b, c) = explicit_width_pair(&style, cont.width, pref, false);
        clamp_width(&style, cont.width, b, c)
    };
    let border_x = cont.x + ml;
    let start_idx = ctx.items.len();
    ctx.items.push(DrawItem::Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0, fill: None, border: std::array::from_fn(|_| BorderPaint { width: 0.0, color: Color::transparent(), style: BorderStyle::None }), radius: [0.0; 4] });
    let inner_x = border_x + bw[3] + padding[3];
    let inner_y = border_y + bw[0] + padding[0];
    let mut tokens = Vec::new();
    for &n in nodes {
        collect_inline_node(ctx, n, &style, style.text_decoration, style.background_color, opacity, content_w, &mut tokens);
    }
    let content_h_nat = layout_inline_tokens(ctx, tokens, &style, inner_x, inner_y, content_w, opacity, hidden_eff, &[]);
    let fixed_bh = force_h.map(|fh| {
        let (b, _) = explicit_height_pair(&style, fh, cont.width);
        b
    });
    let (border_h, content_h) = if let Some(fh) = fixed_bh {
        (fh, (fh - pad_border_y).max(0.0))
    } else {
        let raw = content_h_nat + pad_border_y;
        let (b, c) = clamp_height(&style, cont, raw, content_h_nat);
        (b, c)
    };
    let bg = style.background_color.map(|c| c.with_alpha(opacity));
    let borders = border_paints(&style, style.color, opacity);
    if bg.is_some() || borders.iter().any(|b| b.width > 0.0) {
        ctx.items[start_idx] = DrawItem::Rect {
            x: border_x, y: border_y, w: border_w, h: border_h,
            fill: bg, border: borders, radius: corner_radii(&style, border_w, border_h),
        };
    }
    let _ = pad_border_x;
    BoxResult {
        border_x, border_y, border_width: border_w, border_height: border_h,
        content_x: inner_x, content_y: inner_y, content_width: content_w, content_height: content_h,
        margin: [margins[0], ml, margins[2], mr], outer_width: border_w + ml + mr,
    }
}

fn grid_item_preferred_width(ctx: &mut LayoutCtx, child: &GridChild, available: f32) -> f32 {
    match &child.kind {
        GridChildKind::Element { node, style } => preferred_border_width(ctx, *node, style, available),
        GridChildKind::Text { nodes, style } => {
            let mut tokens = Vec::new();
            for &n in nodes {
                collect_inline_node(ctx, n, style, style.text_decoration, style.background_color, 1.0, available, &mut tokens);
            }
            let w = inline_tokens_max_width(ctx, &tokens, style);
            let padb = style.resolved_padding(available)[1] + style.resolved_padding(available)[3]
                + style.border[1].effective_width() + style.border[3].effective_width();
            w + padb
        }
    }
}

fn layout_grid_child(
    ctx: &mut LayoutCtx,
    child: &GridChild,
    cont: Containing,
    border_y: f32,
    force_w: Option<f32>,
    force_h: Option<f32>,
    opacity: f32,
    hidden: bool,
) -> BoxResult {
    match &child.kind {
        GridChildKind::Element { node, style } => {
            let mut local_floats = Vec::new();
            layout_block(ctx, *node, style, cont, border_y, force_w, force_h, opacity, hidden, false, &mut local_floats, None, 0.0)
        }
        GridChildKind::Text { nodes, style } => {
            layout_anonymous_text_block(ctx, nodes, style, cont, border_y, force_w, force_h, opacity, hidden)
        }
    }
}

fn grid_track_min_estimate(t: &GridTrack, available: f32) -> f32 {
    match t {
        GridTrack::Px(v) => *v,
        GridTrack::Pct(p) => available * p / 100.0,
        GridTrack::Fr(_) => 20.0,
        GridTrack::Auto => 40.0,
        GridTrack::MinMax(min, _) => grid_track_min_estimate(min, available),
        GridTrack::AutoRepeat { .. } => 40.0,
    }
}

fn expand_auto_repeat_tracks(tracks: &[GridTrack], available: f32, gap: f32) -> Vec<GridTrack> {
    let mut out = Vec::new();
    for tr in tracks {
        if let GridTrack::AutoRepeat { tracks: pat, .. } = tr {
            let pat_w: f32 = pat.iter().map(|t| grid_track_min_estimate(t, available)).sum::<f32>()
                + gap * (pat.len().saturating_sub(1) as f32);
            let denom = (pat_w + gap).max(1.0);
            let count = (((available + gap) / denom).floor() as usize).clamp(1, 80);
            for _ in 0..count { out.extend(pat.iter().cloned()); }
        } else {
            out.push(tr.clone());
        }
    }
    out
}

fn implicit_track_for(implicit: &[GridTrack], idx: usize) -> GridTrack {
    if implicit.is_empty() { GridTrack::Auto }
    else { implicit[idx % implicit.len()].clone() }
}

fn layout_grid_children(
    ctx: &mut LayoutCtx,
    node: usize,
    style: &ComputedStyle,
    content_x: f32,
    content_y: f32,
    content_width: f32,
    content_h_spec: Option<f32>,
    opacity: f32,
    hidden: bool,
    _abs_scope_start: usize,
) -> f32 {
    let child_ids: Vec<usize> = ctx.dom.nodes[node].children.clone();
    let mut children: Vec<GridChild> = Vec::new();
    let mut text_run: Vec<usize> = Vec::new();
    let mut dom_order = 0usize;
    let mut flush_text = |ctx: &mut LayoutCtx, text_run: &mut Vec<usize>, children: &mut Vec<GridChild>, style: &ComputedStyle, dom_order: &mut usize| {
        if text_run.is_empty() { return; }
        let has_text = text_run.iter().any(|&n| ctx.dom.text(n).map(|t| !t.trim().is_empty()).unwrap_or(false));
        if has_text {
            let mut s = ComputedStyle::inherited_from(style);
            s.display = Display::Block;
            children.push(GridChild { order: 0, dom_order: *dom_order, kind: GridChildKind::Text { nodes: text_run.clone(), style: s } });
            *dom_order += 1;
        }
        text_run.clear();
    };
    for child in child_ids {
        match &ctx.dom.nodes[child].kind {
            NodeKind::Text(_) => text_run.push(child),
            NodeKind::Element(_) => {
                flush_text(ctx, &mut text_run, &mut children, style, &mut dom_order);
                let Some(cs) = ctx.styles.get(&child).cloned() else { continue; };
                if matches!(cs.display, Display::None) { continue; }
                if matches!(cs.position, Position::Absolute | Position::Fixed) {
                    ctx.pending_abs.push(PendingAbs { node: child, static_x: content_x, static_y: content_y, opacity, hidden });
                    continue;
                }
                let mut s = cs;
                if s.display.is_inline_level() {
                    s.display = match s.display {
                        Display::InlineFlex => Display::Flex,
                        Display::InlineGrid => Display::Grid,
                        Display::InlineTable => Display::Table,
                        _ => Display::Block,
                    };
                } else if s.display == Display::ListItem { s.display = Display::Block; }
                if s.float != FloatSide::None { s.float = FloatSide::None; }
                children.push(GridChild { order: s.order, dom_order, kind: GridChildKind::Element { node: child, style: s } });
                dom_order += 1;
            }
            _ => {}
        }
    }
    flush_text(ctx, &mut text_run, &mut children, style, &mut dom_order);
    if children.is_empty() { return 0.0; }
    children.sort_by_key(|c| (c.order, c.dom_order));

    let col_gap = style.column_gap;
    let row_gap = style.row_gap;
    let mut col_tracks = expand_auto_repeat_tracks(&style.grid_template_columns, content_width, col_gap);
    // Determine required explicit column count from item placements.
    let mut required_cols = col_tracks.len().max(1);
    for c in &children {
        let st = grid_child_style(c);
        let cs = st.grid_column.span.max(1) as usize;
        let start = st.grid_column.start.unwrap_or(1).max(1) as usize;
        required_cols = required_cols.max((start + cs - 1).max(cs));
    }
    while col_tracks.len() < required_cols {
        let idx = col_tracks.len();
        let tr = implicit_track_for(&style.grid_auto_columns, idx.saturating_sub(style.grid_template_columns.len()));
        col_tracks.push(tr);
    }
    let cols = col_tracks.len().max(1);

    #[derive(Clone, Copy)]
    struct GridPlace { child: usize, row: usize, col: usize, row_span: usize, col_span: usize }
    let mut occupancy: Vec<Vec<bool>> = Vec::new();
    let ensure_row = |occ: &mut Vec<Vec<bool>>, r: usize| {
        while occ.len() <= r { occ.push(vec![false; cols]); }
    };
    let is_free = |occ: &Vec<Vec<bool>>, r: usize, c: usize, rs: usize, cs: usize| -> bool {
        if c + cs > cols { return false; }
        for rr in r..r + rs {
            for cc in c..c + cs {
                if occ.get(rr).and_then(|row| row.get(cc)).copied().unwrap_or(false) { return false; }
            }
        }
        true
    };
    let mark = |occ: &mut Vec<Vec<bool>>, r: usize, c: usize, rs: usize, cs: usize| {
        ensure_row(occ, r + rs - 1);
        for rr in r..r + rs {
            for cc in c..c + cs { occ[rr][cc] = true; }
        }
    };
    let mut places: Vec<GridPlace> = Vec::new();
    let mut cursor_r = 0usize;
    let mut cursor_c = 0usize;
    let dense = matches!(style.grid_auto_flow, GridAutoFlow::RowDense | GridAutoFlow::ColumnDense);
    let flow_col = matches!(style.grid_auto_flow, GridAutoFlow::Column | GridAutoFlow::ColumnDense);
    let flow_rows_hint = style.grid_template_rows.len().max(1);

    for (idx, c) in children.iter().enumerate() {
        let st = grid_child_style(c);
        let cs = (st.grid_column.span.max(1) as usize).min(cols.max(1));
        let rs = st.grid_row.span.max(1) as usize;
        let col_start = st.grid_column.start.map(|v| (v - 1).max(0) as usize);
        let row_start = st.grid_row.start.map(|v| (v - 1).max(0) as usize);
        let (r, col) = match (row_start, col_start) {
            (Some(r), Some(col)) => {
                let col = col.min(cols.saturating_sub(cs));
                (r, col)
            }
            (None, Some(col)) => {
                let col = col.min(cols.saturating_sub(cs));
                let mut r = 0usize;
                loop {
                    ensure_row(&mut occupancy, r + rs - 1);
                    if is_free(&occupancy, r, col, rs, cs) { break; }
                    r += 1;
                    if r > 4096 { break; }
                }
                (r, col)
            }
            (Some(r), None) => {
                let mut rr = r;
                let mut found_col: Option<usize> = None;
                loop {
                    ensure_row(&mut occupancy, rr + rs - 1);
                    let mut cc = 0usize;
                    while cc + cs <= cols {
                        if is_free(&occupancy, rr, cc, rs, cs) { found_col = Some(cc); break; }
                        cc += 1;
                    }
                    if found_col.is_some() { break; }
                    rr += 1;
                    if rr > 4096 { found_col = Some(0); break; }
                }
                (rr, found_col.unwrap_or(0))
            }
            (None, None) => {
                if flow_col {
                    let max_r = flow_rows_hint;
                    let mut r = cursor_r.min(max_r.saturating_sub(1));
                    let mut col = cursor_c;
                    loop {
                        if r + rs > max_r { r = 0; col += 1; }
                        ensure_row(&mut occupancy, r + rs - 1);
                        if col + cs <= cols && is_free(&occupancy, r, col, rs, cs) {
                            cursor_r = r + rs;
                            cursor_c = col;
                            break;
                        }
                        r += 1;
                        if r > 4096 || col > 4096 { break; }
                    }
                    (r, col)
                } else if dense {
                    let mut rr = 0usize;
                    let mut found = (0usize, 0usize);
                    'dense: loop {
                        ensure_row(&mut occupancy, rr + rs - 1);
                        let mut cc = 0usize;
                        while cc + cs <= cols {
                            if is_free(&occupancy, rr, cc, rs, cs) {
                                found = (rr, cc);
                                break 'dense;
                            }
                            cc += 1;
                        }
                        rr += 1;
                        if rr > 4096 { break; }
                    }
                    found
                } else {
                    loop {
                        if cursor_c + cs > cols {
                            cursor_r += 1;
                            cursor_c = 0;
                        }
                        ensure_row(&mut occupancy, cursor_r + rs - 1);
                        if is_free(&occupancy, cursor_r, cursor_c, rs, cs) {
                            let res = (cursor_r, cursor_c);
                            cursor_c += cs;
                            break res;
                        }
                        cursor_c += 1;
                        if cursor_r > 4096 { break (0, 0); }
                    }
                }
            }
        };
        mark(&mut occupancy, r, col, rs, cs);
        places.push(GridPlace { child: idx, row: r, col, row_span: rs, col_span: cs });
    }
    let row_count = places.iter().map(|p| p.row + p.row_span).max().unwrap_or(1).max(1);

    // Intrinsic column widths from single-column items.
    let mut auto_pref = vec![0.0f32; cols];
    for p in &places {
        if p.col_span == 1 {
            let c = &children[p.child];
            let st = grid_child_style(c);
            let pref = grid_item_preferred_width(ctx, c, content_width);
            let margins = st.resolved_margin(content_width);
            auto_pref[p.col] = auto_pref[p.col].max(pref + margins[1].max(0.0) + margins[3].max(0.0));
        }
    }
    // Spanning items contribute to auto columns they cover.
    for p in &places {
        if p.col_span > 1 {
            let c = &children[p.child];
            let st = grid_child_style(c);
            let span_all_auto = (p.col..p.col + p.col_span).all(|ci| matches!(col_tracks[ci], GridTrack::Auto | GridTrack::MinMax(_, _)));
            if span_all_auto {
                let pref = grid_item_preferred_width(ctx, c, content_width);
                let margins = st.resolved_margin(content_width);
                let need = pref + margins[1].max(0.0) + margins[3].max(0.0);
                let existing: f32 = auto_pref[p.col..p.col + p.col_span].iter().map(|v| *v + col_gap).sum::<f32>()
                    - col_gap * (p.col_span.saturating_sub(1) as f32);
                if existing < need {
                    let deficit = (need - existing) / p.col_span as f32;
                    for ci in p.col..p.col + p.col_span { auto_pref[ci] += deficit; }
                }
            }
        }
    }

    // Resolve column track sizes.
    let mut base = vec![0.0f32; cols];
    let mut fr = vec![0.0f32; cols];
    let mut auto_stretch = vec![false; cols];
    let resolve_fixed = |t: &GridTrack, auto_val: f32| -> f32 {
        match t {
            GridTrack::Px(v) => *v,
            GridTrack::Pct(p) => content_width * p / 100.0,
            _ => auto_val,
        }
    };
    for (ci, t) in col_tracks.iter().enumerate() {
        match t {
            GridTrack::Px(v) => base[ci] = *v,
            GridTrack::Pct(p) => base[ci] = content_width * p / 100.0,
            GridTrack::Auto => { base[ci] = auto_pref[ci]; auto_stretch[ci] = true; }
            GridTrack::Fr(f) => { base[ci] = 0.0; fr[ci] = *f; }
            GridTrack::MinMax(min, max) => {
                match &**min {
                    GridTrack::Px(v) => base[ci] = *v,
                    GridTrack::Pct(p) => base[ci] = content_width * p / 100.0,
                    _ => base[ci] = auto_pref[ci],
                }
                match &**max {
                    GridTrack::Fr(f) => fr[ci] = *f,
                    GridTrack::Px(v) => base[ci] = base[ci].max(*v),
                    GridTrack::Pct(p) => base[ci] = base[ci].max(content_width * p / 100.0),
                    _ => auto_stretch[ci] = true,
                }
            }
            GridTrack::AutoRepeat { .. } => { base[ci] = auto_pref[ci]; auto_stretch[ci] = true; }
        }
        let _ = &resolve_fixed;
    }
    let gap_total = col_gap * (cols.saturating_sub(1) as f32);
    let available_cols = (content_width - gap_total).max(0.0);
    let mut widths = base.clone();
    let base_total: f32 = base.iter().sum();
    let fr_total: f32 = fr.iter().sum();
    if fr_total > 0.0 {
        let free = available_cols - base_total;
        if free > 0.0 {
            for ci in 0..cols {
                if fr[ci] > 0.0 { widths[ci] = base[ci] + free * fr[ci] / fr_total; }
            }
        } else {
            // Shrink fr tracks down to their base sizes when overflowing.
            for ci in 0..cols {
                if fr[ci] > 0.0 { widths[ci] = base[ci]; }
            }
        }
    } else {
        let free = available_cols - base_total;
        if free > 0.0 && matches!(style.justify_content, JustifyContent::FlexStart) {
            let auto_cols: Vec<usize> = (0..cols).filter(|&ci| auto_stretch[ci]).collect();
            if !auto_cols.is_empty() {
                let share = free / auto_cols.len() as f32;
                for ci in auto_cols { widths[ci] += share; }
            }
        }
    }
    // Track alignment (justify-content) for any remaining leftover.
    let total_track_width: f32 = widths.iter().sum::<f32>() + gap_total;
    let leftover_x = (content_width - total_track_width).max(0.0);
    let (col_offset, col_extra) = match style.justify_content {
        JustifyContent::FlexEnd => (leftover_x, 0.0),
        JustifyContent::Center => (leftover_x / 2.0, 0.0),
        JustifyContent::SpaceBetween => (0.0, if cols > 1 { leftover_x / (cols - 1) as f32 } else { 0.0 }),
        JustifyContent::SpaceAround => { let extra = leftover_x / cols as f32; (extra / 2.0, extra) }
        JustifyContent::SpaceEvenly => { let extra = leftover_x / (cols + 1) as f32; (extra, extra) }
        JustifyContent::FlexStart => (0.0, 0.0),
    };
    let eff_col_gap = col_gap + col_extra;
    let mut col_pos = vec![0.0f32; cols];
    let mut cx_acc = content_x + col_offset;
    for ci in 0..cols {
        col_pos[ci] = cx_acc;
        cx_acc += widths[ci] + eff_col_gap;
    }

    // Measure items at their grid column widths.
    let mut nat_heights = vec![0.0f32; places.len()];
    let mut item_border_w = vec![0.0f32; places.len()];
    let mut item_margins = vec![[0.0f32; 4]; places.len()];
    let mut item_force_w: Vec<Option<f32>> = vec![None; places.len()];
    let mut item_outer_w = vec![0.0f32; places.len()];
    for (pi, p) in places.iter().enumerate() {
        let child = &children[p.child];
        let st = grid_child_style(child);
        let margins = st.resolved_margin(content_width);
        item_margins[pi] = margins;
        let cell_w: f32 = widths[p.col..p.col + p.col_span].iter().sum::<f32>()
            + eff_col_gap * (p.col_span.saturating_sub(1) as f32);
        let justify = match st.justify_self {
            AlignSelf::Auto => style.justify_items,
            other => other,
        };
        let force_w = if !st.width.is_auto() {
            item_border_w[pi] = st.width.resolve_width(cell_w).map(|spec| {
                let (bw, _) = explicit_width_pair(st, cell_w, spec, false);
                clamp_width(st, cell_w, bw, (bw - (bw - bw)).max(0.0)).0
            }).unwrap_or(cell_w);
            None
        } else if matches!(justify, AlignSelf::Stretch | AlignSelf::Auto) {
            let fw = (cell_w - margins[1] - margins[3]).max(0.0);
            item_border_w[pi] = fw;
            Some(fw)
        } else {
            let pref = grid_item_preferred_width(ctx, child, content_width);
            let mut bw = pref;
            if !st.max_width.is_auto() { if let Some(m) = st.max_width.resolve_width(cell_w) { bw = bw.min(m); } }
            if !st.min_width.is_auto() { if let Some(m) = st.min_width.resolve_width(cell_w) { bw = bw.max(m); } }
            let bw = bw.min((cell_w - margins[1] - margins[3]).max(0.0));
            item_border_w[pi] = bw;
            Some(bw)
        };
        item_force_w[pi] = force_w;
        item_outer_w[pi] = item_border_w[pi] + margins[1].max(0.0) + margins[3].max(0.0);
        let save_items = ctx.items.len();
        let save_abs = ctx.pending_abs.len();
        let res = layout_grid_child(
            ctx, child,
            Containing { x: 0.0, width: cell_w, height: content_h_spec },
            0.0, force_w, None, opacity, hidden,
        );
        nat_heights[pi] = res.border_height;
        ctx.items.truncate(save_items);
        ctx.pending_abs.truncate(save_abs);
    }

    // Resolve row heights.
    let mut row_base = vec![0.0f32; row_count];
    let mut row_fr = vec![0.0f32; row_count];
    let mut row_stretch = vec![false; row_count];
    let row_track = |r: usize| -> GridTrack {
        if r < style.grid_template_rows.len() { style.grid_template_rows[r].clone() }
        else { implicit_track_for(&style.grid_auto_rows, r.saturating_sub(style.grid_template_rows.len())) }
    };
    let mut row_fixed = vec![false; row_count];
    for r in 0..row_count {
        let tr = row_track(r);
        match tr {
            GridTrack::Px(v) => { row_base[r] = v; row_fixed[r] = true; }
            GridTrack::Pct(p) => {
                if let Some(ch) = content_h_spec { row_base[r] = ch * p / 100.0; row_fixed[r] = true; }
                else { row_stretch[r] = true; }
            }
            GridTrack::Fr(f) => { row_fr[r] = f; row_stretch[r] = true; }
            GridTrack::Auto => row_stretch[r] = true,
            GridTrack::MinMax(min, max) => {
                match *min {
                    GridTrack::Px(v) => { row_base[r] = v; row_fixed[r] = true; }
                    GridTrack::Pct(p) => { if let Some(ch) = content_h_spec { row_base[r] = ch * p / 100.0; row_fixed[r] = true; } }
                    _ => {}
                }
                match *max {
                    GridTrack::Fr(f) => row_fr[r] = f,
                    GridTrack::Px(v) => { row_base[r] = row_base[r].max(v); row_fixed[r] = true; }
                    _ => { if !row_fixed[r] { row_stretch[r] = true; } }
                }
            }
            GridTrack::AutoRepeat { .. } => row_stretch[r] = true,
        }
    }
    for (pi, p) in places.iter().enumerate() {
        if p.row_span == 1 {
            let outer = nat_heights[pi] + item_margins[pi][0].max(0.0) + item_margins[pi][2].max(0.0);
            if !row_fixed[p.row] {
                row_base[p.row] = row_base[p.row].max(outer);
            }
        }
    }
    for (pi, p) in places.iter().enumerate() {
        if p.row_span > 1 {
            let outer = nat_heights[pi] + item_margins[pi][0].max(0.0) + item_margins[pi][2].max(0.0);
            let r0 = p.row;
            let r1 = (p.row + p.row_span).min(row_count);
            let span_gap = row_gap * (p.row_span.saturating_sub(1) as f32);
            let existing: f32 = row_base[r0..r1].iter().sum::<f32>() + span_gap;
            if existing < outer && r1 > r0 {
                row_base[r1 - 1] += outer - existing;
            }
        }
    }
    let gap_y_total = row_gap * (row_count.saturating_sub(1) as f32);
    if let Some(ch) = content_h_spec {
        let base_total: f32 = row_base.iter().sum::<f32>() + gap_y_total;
        let fr_total: f32 = row_fr.iter().sum();
        let free = ch - base_total;
        if free > 0.0 && fr_total > 0.0 {
            for r in 0..row_count {
                if row_fr[r] > 0.0 { row_base[r] += free * row_fr[r] / fr_total; }
            }
        } else if free > 0.0 && matches!(style.align_content, AlignContent::Stretch) {
            let auto_rows: Vec<usize> = (0..row_count).filter(|&r| row_stretch[r] && !row_fixed[r]).collect();
            if !auto_rows.is_empty() {
                let share = free / auto_rows.len() as f32;
                for r in auto_rows { row_base[r] += share; }
            }
        }
    }
    let total_rows: f32 = row_base.iter().sum::<f32>() + gap_y_total;
    let container_h = content_h_spec.unwrap_or(total_rows);
    let leftover_y = (container_h - total_rows).max(0.0);
    let (row_offset, row_extra) = match style.align_content {
        AlignContent::FlexEnd => (leftover_y, 0.0),
        AlignContent::Center => (leftover_y / 2.0, 0.0),
        AlignContent::SpaceBetween => (0.0, if row_count > 1 { leftover_y / (row_count - 1) as f32 } else { 0.0 }),
        AlignContent::SpaceAround => { let extra = leftover_y / row_count as f32; (extra / 2.0, extra) }
        AlignContent::SpaceEvenly => { let extra = leftover_y / (row_count + 1) as f32; (extra, extra) }
        AlignContent::Stretch | AlignContent::FlexStart => (0.0, 0.0),
    };
    let eff_row_gap = row_gap + row_extra;
    let mut row_pos = vec![0.0f32; row_count];
    let mut cy_acc = content_y + row_offset;
    for r in 0..row_count {
        row_pos[r] = cy_acc;
        cy_acc += row_base[r] + eff_row_gap;
    }

    // Final layout.
    for (pi, p) in places.iter().enumerate() {
        let child = &children[p.child];
        let st = grid_child_style(child);
        let margins = item_margins[pi];
        let cell_w: f32 = widths[p.col..p.col + p.col_span].iter().sum::<f32>()
            + eff_col_gap * (p.col_span.saturating_sub(1) as f32);
        let cell_h: f32 = row_base[p.row..(p.row + p.row_span).min(row_count)].iter().sum::<f32>()
            + eff_row_gap * (p.row_span.saturating_sub(1) as f32);
        let justify = match st.justify_self {
            AlignSelf::Auto => style.justify_items,
            other => other,
        };
        let force_w = item_force_w[pi];
        let outer_w = item_outer_w[pi];
        let offset_x = match justify {
            AlignSelf::Center => ((cell_w - outer_w) / 2.0).max(0.0),
            AlignSelf::FlexEnd => (cell_w - outer_w).max(0.0),
            _ => 0.0,
        };
        let align = match st.align_self {
            AlignSelf::Auto => match style.align_items {
                AlignItems::FlexStart => AlignSelf::FlexStart,
                AlignItems::FlexEnd => AlignSelf::FlexEnd,
                AlignItems::Center => AlignSelf::Center,
                AlignItems::Baseline => AlignSelf::Baseline,
                AlignItems::Stretch => AlignSelf::Stretch,
            },
            other => other,
        };
        let natural_outer_h = nat_heights[pi] + margins[0].max(0.0) + margins[2].max(0.0);
        let (merge_h, offset_y) = if matches!(align, AlignSelf::Stretch) && st.height.is_auto() {
            (Some((cell_h - margins[0] - margins[2]).max(0.0)), 0.0)
        } else {
            let oy = match align {
                AlignSelf::Center => ((cell_h - natural_outer_h) / 2.0).max(0.0),
                AlignSelf::FlexEnd => (cell_h - natural_outer_h).max(0.0),
                _ => 0.0,
            };
            (None, oy)
        };
        // explicit height items keep their CSS height.
        let force_h = merge_h;
        let layout_x = col_pos[p.col] + offset_x;
        let border_y = row_pos[p.row] + offset_y + margins[0];
        let res = layout_grid_child(
            ctx, child,
            Containing { x: layout_x, width: cell_w, height: content_h_spec },
            border_y, force_w, force_h, opacity, hidden,
        );
        let _ = res;
    }
    let _ = item_border_w;
    content_h_spec.unwrap_or(total_rows)
}


