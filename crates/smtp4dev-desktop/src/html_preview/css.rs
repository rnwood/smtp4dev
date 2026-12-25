//! CSS stylesheet parser, selector matching, cascade and computed styles.
use super::dom::{Dom, NodeKind};
use super::style::*;
use std::collections::HashMap;

#[derive(Clone, Debug)]
pub struct MediaContext {
    pub dark: bool,
    pub width: f32,
    pub height: f32,
    pub root_font_size: f32,
}

impl Default for MediaContext {
    fn default() -> Self {
        Self { dark: false, width: 840.0, height: 600.0, root_font_size: 16.0 }
    }
}

#[derive(Clone, Debug)]
pub struct Declaration {
    pub prop: String,
    pub value: String,
    pub important: bool,
}

#[derive(Clone, Debug)]
pub struct Rule {
    pub selectors: Vec<Selector>,
    pub declarations: Vec<Declaration>,
    pub media: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Stylesheet {
    pub rules: Vec<Rule>,
    pub via_imported: Vec<String>,
}

// ---------------------------------------------------------------------------
// Style attribute / declaration parsing
// ---------------------------------------------------------------------------

/// Parse a CSS declaration list. Returns `Err(())` for malformed syntax that
/// postcss (used by sanitize-html's `parseStyleAttributes`) would reject.
pub fn parse_declarations_checked(text: &str) -> Result<Vec<Declaration>, ()> {
    let stripped = strip_css_comments(text);
    let chars: Vec<char> = stripped.chars().collect();
    let mut decls: Vec<Declaration> = Vec::new();
    let mut i = 0usize;
    let mut start = 0usize;
    let mut quote: Option<char> = None;
    let mut paren = 0i32;
    let mut brace = 0i32;
    let mut flush = |segment: &[char], decls: &mut Vec<Declaration>| -> Result<(), ()> {
        let seg: String = segment.iter().collect();
        let s = seg.trim();
        if s.is_empty() {
            return Ok(());
        }
        let Some(colon) = s.find(':') else { return Err(()) };
        let prop_raw = s[..colon].trim();
        let mut value = s[colon + 1..].trim().to_string();
        if prop_raw.is_empty() {
            return Err(());
        }
        let prop_lower = prop_raw.to_ascii_lowercase();
        let prop = if prop_raw.starts_with("--") {
            prop_raw.to_string()
        } else {
            if !prop_lower.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                return Err(());
            }
            prop_lower
        };
        let mut important = false;
        let lower = value.to_ascii_lowercase();
        if let Some(pos) = lower.rfind("!important") {
            let after = &value[pos + "!important".len()..];
            if after.trim().is_empty() {
                important = true;
                value = value[..pos].trim().to_string();
            }
        } else if let Some(bang) = value.rfind('!') {
            // allow whitespace between ! and important
            if value[bang + 1..].trim().eq_ignore_ascii_case("important") {
                important = true;
                value = value[..bang].trim().to_string();
            }
        }
        decls.push(Declaration { prop, value, important });
        Ok(())
    };
    while i < chars.len() {
        let c = chars[i];
        if let Some(q) = quote {
            if c == '\\' && i + 1 < chars.len() {
                i += 2;
                continue;
            }
            if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '(' => paren += 1,
            ')' => {
                if paren == 0 { return Err(()); }
                paren -= 1;
            }
            '{' => brace += 1,
            '}' => {
                if brace == 0 { return Err(()); }
                brace -= 1;
            }
            ';' if paren == 0 && brace == 0 => {
                flush(&chars[start..i], &mut decls)?;
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    if quote.is_some() || paren != 0 || brace != 0 {
        return Err(());
    }
    flush(&chars[start..], &mut decls)?;
    Ok(decls)
}

pub fn parse_declarations(text: &str) -> Vec<Declaration> {
    parse_declarations_checked(text).unwrap_or_default()
}

pub fn strip_css_comments(css: &str) -> String {
    let chars: Vec<char> = css.chars().collect();
    let mut out = String::with_capacity(css.len());
    let mut i = 0usize;
    let mut quote: Option<char> = None;
    while i < chars.len() {
        let c = chars[i];
        if let Some(q) = quote {
            out.push(c);
            if c == '\\' && i + 1 < chars.len() {
                out.push(chars[i + 1]);
                i += 2;
                continue;
            }
            if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if c == '"' || c == '\'' {
            quote = Some(c);
            out.push(c);
            i += 1;
            continue;
        }
        if c == '/' && i + 1 < chars.len() && chars[i + 1] == '*' {
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                i += 1;
            }
            i = (i + 2).min(chars.len());
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// Normalize an inline `style` attribute the way sanitize-html's
/// `parseStyleAttributes` option does (postcss parse, declarations joined by
/// `;` without trailing semicolon, `!important` preserved).
pub fn normalize_style_attribute(value: &str) -> Option<String> {
    let decls = parse_declarations_checked(value).ok()?;
    if decls.is_empty() {
        return None;
    }
    let mut out = Vec::new();
    for d in decls {
        let mut s = format!("{}:{}", d.prop, d.value);
        if d.important {
            s.push_str(" !important");
        }
        out.push(s);
    }
    Some(out.join(";"))
}

// ---------------------------------------------------------------------------
// Color parsing
// ---------------------------------------------------------------------------

pub fn named_color(name: &str) -> Option<u32> {
    Some(match name {
        "aliceblue" => 0xf0f8ff, "antiquewhite" => 0xfaebd7, "aqua" => 0x00ffff,
        "aquamarine" => 0x7fffd4, "azure" => 0xf0ffff, "beige" => 0xf5f5dc,
        "bisque" => 0xffe4c4, "black" => 0x000000, "blanchedalmond" => 0xffebcd,
        "blue" => 0x0000ff, "blueviolet" => 0x8a2be2, "brown" => 0xa52a2a,
        "burlywood" => 0xdeb887, "cadetblue" => 0x5f9ea0, "chartreuse" => 0x7fff00,
        "chocolate" => 0xd2691e, "coral" => 0xff7f50, "cornflowerblue" => 0x6495ed,
        "cornsilk" => 0xfff8dc, "crimson" => 0xdc143c, "cyan" => 0x00ffff,
        "darkblue" => 0x00008b, "darkcyan" => 0x008b8b, "darkgoldenrod" => 0xb8860b,
        "darkgray" | "darkgrey" => 0xa9a9a9, "darkgreen" => 0x006400,
        "darkkhaki" => 0xbdb76b, "darkmagenta" => 0x8b008b, "darkolivegreen" => 0x556b2f,
        "darkorange" => 0xff8c00, "darkorchid" => 0x9932cc, "darkred" => 0x8b0000,
        "darksalmon" => 0xe9967a, "darkseagreen" => 0x8fbc8f, "darkslateblue" => 0x483d8b,
        "darkslategray" | "darkslategrey" => 0x2f4f4f, "darkturquoise" => 0x00ced1,
        "darkviolet" => 0x9400d3, "deeppink" => 0xff1493, "deepskyblue" => 0x00bfff,
        "dimgray" | "dimgrey" => 0x696969, "dodgerblue" => 0x1e90ff,
        "firebrick" => 0xb22222, "floralwhite" => 0xfffaf0, "forestgreen" => 0x228b22,
        "fuchsia" => 0xff00ff, "gainsboro" => 0xdcdcdc, "ghostwhite" => 0xf8f8ff,
        "gold" => 0xffd700, "goldenrod" => 0xdaa520, "gray" | "grey" => 0x808080,
        "green" => 0x008000, "greenyellow" => 0xadff2f, "honeydew" => 0xf0fff0,
        "hotpink" => 0xff69b4, "indianred" => 0xcd5c5c, "indigo" => 0x4b0082,
        "ivory" => 0xfffff0, "khaki" => 0xf0e68c, "lavender" => 0xe6e6fa,
        "lavenderblush" => 0xfff0f5, "lawngreen" => 0x7cfc00, "lemonchiffon" => 0xfffacd,
        "lightblue" => 0xadd8e6, "lightcoral" => 0xf08080, "lightcyan" => 0xe0ffff,
        "lightgoldenrodyellow" => 0xfafad2, "lightgray" | "lightgrey" => 0xd3d3d3,
        "lightgreen" => 0x90ee90, "lightpink" => 0xffb6c1, "lightsalmon" => 0xffa07a,
        "lightseagreen" => 0x20b2aa, "lightskyblue" => 0x87cefa,
        "lightslategray" | "lightslategrey" => 0x778899, "lightsteelblue" => 0xb0c4de,
        "lightyellow" => 0xffffe0, "lime" => 0x00ff00, "limegreen" => 0x32cd32,
        "linen" => 0xfaf0e6, "magenta" => 0xff00ff, "maroon" => 0x800000,
        "mediumaquamarine" => 0x66cdaa, "mediumblue" => 0x0000cd,
        "mediumorchid" => 0xba55d3, "mediumpurple" => 0x9370db,
        "mediumseagreen" => 0x3cb371, "mediumslateblue" => 0x7b68ee,
        "mediumspringgreen" => 0x00fa9a, "mediumturquoise" => 0x48d1cc,
        "mediumvioletred" => 0xc71585, "midnightblue" => 0x191970,
        "mintcream" => 0xf5fffa, "mistyrose" => 0xffe4e1, "moccasin" => 0xffe4b5,
        "navajowhite" => 0xffdead, "navy" => 0x000080, "oldlace" => 0xfdf5e6,
        "olive" => 0x808000, "olivedrab" => 0x6b8e23, "orange" => 0xffa500,
        "orangered" => 0xff4500, "orchid" => 0xda70d6, "palegoldenrod" => 0xeee8aa,
        "palegreen" => 0x98fb98, "paleturquoise" => 0xafeeee, "palevioletred" => 0xdb7093,
        "papayawhip" => 0xffefd5, "peachpuff" => 0xffdab9, "peru" => 0xcd853f,
        "pink" => 0xffc0cb, "plum" => 0xdda0dd, "powderblue" => 0xb0e0e6,
        "purple" => 0x800080, "rebeccapurple" => 0x663399, "red" => 0xff0000,
        "rosybrown" => 0xbc8f8f, "royalblue" => 0x4169e1, "saddlebrown" => 0x8b4513,
        "salmon" => 0xfa8072, "sandybrown" => 0xf4a460, "seagreen" => 0x2e8b57,
        "seashell" => 0xfff5ee, "sienna" => 0xa0522d, "silver" => 0xc0c0c0,
        "skyblue" => 0x87ceeb, "slateblue" => 0x6a5acd, "slategray" | "slategrey" => 0x708090,
        "snow" => 0xfffafa, "springgreen" => 0x00ff7f, "steelblue" => 0x4682b4,
        "tan" => 0xd2b48c, "teal" => 0x008080, "thistle" => 0xd8bfd8,
        "tomato" => 0xff6347, "turquoise" => 0x40e0d0, "violet" => 0xee82ee,
        "wheat" => 0xf5deb3, "white" => 0xffffff, "whitesmoke" => 0xf5f5f5,
        "yellow" => 0xffff00, "yellowgreen" => 0x9acd32,
        _ => return None,
    })
}

pub fn parse_color(value: &str) -> Option<Color> {
    let v = value.trim().to_ascii_lowercase();
    if v == "transparent" {
        return Some(Color::transparent());
    }
    if let Some(hex) = v.strip_prefix('#') {
        let bytes = hex.as_bytes();
        if !bytes.iter().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let h = |s: &str| u8::from_str_radix(s, 16).ok();
        return match hex.len() {
            3 => Some(Color::rgba(
                h(&hex[0..1])? * 17,
                h(&hex[1..2])? * 17,
                h(&hex[2..3])? * 17,
                255,
            )),
            4 => Some(Color::rgba(
                h(&hex[0..1])? * 17,
                h(&hex[1..2])? * 17,
                h(&hex[2..3])? * 17,
                h(&hex[3..4])? * 17,
            )),
            6 => Some(Color::rgba(h(&hex[0..2])?, h(&hex[2..4])?, h(&hex[4..6])?, 255)),
            8 => Some(Color::rgba(
                h(&hex[0..2])?,
                h(&hex[2..4])?,
                h(&hex[4..6])?,
                h(&hex[6..8])?,
            )),
            _ => None,
        };
    }
    if let Some(inner) = v.strip_prefix("rgb(").or_else(|| v.strip_prefix("rgba(")) {
        let inner = inner.strip_suffix(')')?;
        let parts = split_color_args(inner);
        if parts.len() < 3 {
            return None;
        }
        let channel = |s: &str| -> Option<u8> {
            let s = s.trim();
            if let Some(p) = s.strip_suffix('%') {
                let val: f32 = p.trim().parse().ok()?;
                Some((val.clamp(0.0, 100.0) * 2.55).round() as u8)
            } else {
                let val: f32 = s.parse().ok()?;
                Some(val.clamp(0.0, 255.0).round() as u8)
            }
        };
        let r = channel(&parts[0])?;
        let g = channel(&parts[1])?;
        let b = channel(&parts[2])?;
        let a = if parts.len() >= 4 {
            let s = parts[3].trim();
            let val: f32 = if let Some(p) = s.strip_suffix('%') {
                p.trim().parse::<f32>().ok()? / 100.0
            } else {
                s.parse::<f32>().ok()?
            };
            (val.clamp(0.0, 1.0) * 255.0).round() as u8
        } else {
            255
        };
        return Some(Color::rgba(r, g, b, a));
    }
    if let Some(inner) = v.strip_prefix("hsl(").or_else(|| v.strip_prefix("hsla(")) {
        let inner = inner.strip_suffix(')')?;
        let parts = split_color_args(inner);
        if parts.len() < 3 {
            return None;
        }
        let h: f32 = parts[0].trim().trim_end_matches("deg").parse().ok()?;
        let s: f32 = parts[1].trim().trim_end_matches('%').parse::<f32>().ok()? / 100.0;
        let l: f32 = parts[2].trim().trim_end_matches('%').parse::<f32>().ok()? / 100.0;
        let a = if parts.len() >= 4 {
            let s = parts[3].trim();
            let val: f32 = if let Some(p) = s.strip_suffix('%') {
                p.trim().parse::<f32>().ok()? / 100.0
            } else {
                s.parse::<f32>().ok()?
            };
            (val.clamp(0.0, 1.0) * 255.0).round() as u8
        } else {
            255
        };
        let (r, g, b) = hsl_to_rgb(h, s.clamp(0.0, 1.0), l.clamp(0.0, 1.0));
        return Some(Color::rgba(r, g, b, a));
    }
    if let Some(hex) = named_color(&v) {
        return Some(Color::rgba((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255));
    }
    None
}

fn split_color_args(inner: &str) -> Vec<String> {
    if inner.contains(',') {
        inner.split(',').map(|s| s.trim().to_string()).collect()
    } else {
        // CSS Color 4 space syntax with optional slash for alpha:
        // `rgb(0 0 0 / 50%)`
        let mut out: Vec<String> = Vec::new();
        for tok in inner.split(|c: char| c.is_whitespace() || c == '/') {
            if !tok.trim().is_empty() {
                out.push(tok.trim().to_string());
            }
        }
        out
    }
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (u8, u8, u8) {
    let h = ((h % 360.0) + 360.0) % 360.0 / 360.0;
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = c * (1.0 - ((h * 6.0) % 2.0 - 1.0).abs());
    let m = l - c / 2.0;
    let (r, g, b) = match (h * 6.0).floor() as i32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    (
        ((r + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    )
}

// ---------------------------------------------------------------------------
// Selectors
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Combinator { Descendant, Child, Adjacent, General }

#[derive(Clone, Debug)]
pub enum AttrOp { Exists, Equals, Includes, Dash, Prefix, Suffix, Substring }

#[derive(Clone, Debug)]
pub struct AttrSel {
    pub name: String,
    pub op: AttrOp,
    pub value: Option<String>,
    pub case_insensitive: bool,
}

#[derive(Clone, Debug)]
pub enum Pseudo {
    Root,
    FirstChild,
    LastChild,
    OnlyChild,
    Empty,
    Link,
    Hover,
    Active,
    Focus,
    Visited,
    Disabled,
    Enabled,
    Checked,
    FirstOfType,
    LastOfType,
    OnlyOfType,
    NthChild(i32, i32),
    NthLastChild(i32, i32),
    NthOfType(i32, i32),
    NthLastOfType(i32, i32),
    Not(Vec<Selector>),
    Is(Vec<Selector>),
    Where(Vec<Selector>),
    Lang(String),
    AlwaysTrue,
    Never,
}

#[derive(Clone, Debug, Default)]
pub struct Compound {
    pub tag: Option<String>,
    pub id: Option<String>,
    pub classes: Vec<String>,
    pub attrs: Vec<AttrSel>,
    pub pseudos: Vec<Pseudo>,
}

#[derive(Clone, Debug)]
pub struct SelectorPart {
    pub compound: Compound,
    /// Relation of this part to the previous (left-hand) part.
    pub combinator: Combinator,
}

#[derive(Clone, Debug)]
pub struct Selector {
    pub parts: Vec<SelectorPart>,
    pub specificity: (u16, u16, u16),
}

fn parse_ident(s: &str, i: &mut usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    while *i < chars.len() {
        let c = chars[*i];
        if c == '\\' && *i + 1 < chars.len() {
            out.push(chars[*i + 1]);
            *i += 2;
            continue;
        }
        if c.is_ascii_alphanumeric() || c == '-' || c == '_' || !c.is_ascii() {
            out.push(c);
            *i += 1;
        } else {
            break;
        }
    }
    out
}

fn split_top_level(s: &str, sep: char) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut paren = 0i32;
    let mut bracket = 0i32;
    let mut quote: Option<char> = None;
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if let Some(q) = quote {
            cur.push(c);
            if c == '\\' && i + 1 < chars.len() {
                cur.push(chars[i + 1]);
                i += 2;
                continue;
            }
            if c == q { quote = None; }
            i += 1;
            continue;
        }
        match c {
            '"' | '\'' => { quote = Some(c); cur.push(c); }
            '(' => { paren += 1; cur.push(c); }
            ')' => { paren -= 1; cur.push(c); }
            '[' => { bracket += 1; cur.push(c); }
            ']' => { bracket -= 1; cur.push(c); }
            _ if c == sep && paren == 0 && bracket == 0 => {
                parts.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(c),
        }
        i += 1;
    }
    if !cur.trim().is_empty() || !parts.is_empty() {
        parts.push(cur.trim().to_string());
    }
    parts.retain(|p| !p.is_empty());
    parts
}

pub fn parse_selector_list(input: &str) -> Vec<Selector> {
    let mut out = Vec::new();
    for raw in split_top_level(input, ',') {
        if let Some(sel) = parse_selector(raw.trim()) {
            out.push(sel);
        }
    }
    out
}

fn parse_selector(input: &str) -> Option<Selector> {
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0usize;
    let mut parts: Vec<SelectorPart> = Vec::new();
    let mut spec = (0u16, 0u16, 0u16);
    skip_ws(&chars, &mut i);
    if i >= chars.len() {
        return None;
    }
    let mut next_combinator = Combinator::Descendant;
    let mut first = true;
    loop {
        let start = i;
        let mut paren = 0i32;
        let mut bracket = 0i32;
        let mut quote: Option<char> = None;
        while i < chars.len() {
            let c = chars[i];
            if let Some(q) = quote {
                if c == '\\' && i + 1 < chars.len() { i += 2; continue; }
                if c == q { quote = None; }
                i += 1;
                continue;
            }
            match c {
                '"' | '\'' => quote = Some(c),
                '(' => paren += 1,
                ')' => paren -= 1,
                '[' => bracket += 1,
                ']' => bracket -= 1,
                _ if paren == 0 && bracket == 0 && (c.is_whitespace() || c == '>' || c == '+' || c == '~') => break,
                _ => {}
            }
            i += 1;
        }
        if i == start {
            return None;
        }
        let compound_str: String = chars[start..i].iter().collect();
        let (compound, cspec) = parse_compound(&compound_str)?;
        if !first {
            // next_combinator was determined by the separator scanned below.
        }
        parts.push(SelectorPart { compound, combinator: if first { Combinator::Descendant } else { next_combinator } });
        spec.0 = spec.0.saturating_add(cspec.0);
        spec.1 = spec.1.saturating_add(cspec.1);
        spec.2 = spec.2.saturating_add(cspec.2);
        first = false;

        // Scan separator/combinator.
        let ws_start = i;
        skip_ws(&chars, &mut i);
        let had_ws = i > ws_start;
        if i >= chars.len() {
            break;
        }
        let c = chars[i];
        if c == '>' || c == '+' || c == '~' {
            next_combinator = match c {
                '>' => Combinator::Child,
                '+' => Combinator::Adjacent,
                _ => Combinator::General,
            };
            i += 1;
            skip_ws(&chars, &mut i);
            if i >= chars.len() {
                return None;
            }
        } else if had_ws {
            next_combinator = Combinator::Descendant;
        } else {
            return None;
        }
    }
    if parts.is_empty() { None } else { Some(Selector { parts, specificity: spec }) }
}

fn skip_ws(chars: &[char], i: &mut usize) {
    while *i < chars.len() && chars[*i].is_whitespace() {
        *i += 1;
    }
}

fn parse_compound(s: &str) -> Option<(Compound, (u16, u16, u16))> {
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0usize;
    let mut comp = Compound::default();
    let mut spec = (0u16, 0u16, 0u16);
    if i < chars.len() {
        if chars[i] == '*' {
            comp.tag = Some("*".into());
            i += 1;
        } else if chars[i].is_ascii_alphabetic() || chars[i] == '-' || chars[i] == '_' {
            let mut ident = String::new();
            while i < chars.len() {
                let c = chars[i];
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    ident.push(c.to_ascii_lowercase());
                    i += 1;
                } else {
                    break;
                }
            }
            if !ident.is_empty() {
                comp.tag = Some(ident);
                spec.2 += 1;
            }
        }
    }
    while i < chars.len() {
        match chars[i] {
            '.' => {
                i += 1;
                let ident = read_ident_chars(&chars, &mut i);
                if ident.is_empty() { return None; }
                comp.classes.push(ident);
                spec.1 += 1;
            }
            '#' => {
                i += 1;
                let ident = read_ident_chars(&chars, &mut i);
                if ident.is_empty() { return None; }
                comp.id = Some(ident);
                spec.0 += 1;
            }
            '[' => {
                i += 1;
                let start = i;
                let mut quote: Option<char> = None;
                while i < chars.len() {
                    let c = chars[i];
                    if let Some(q) = quote {
                        if c == '\\' && i + 1 < chars.len() { i += 2; continue; }
                        if c == q { quote = None; }
                        i += 1;
                        continue;
                    }
                    if c == '"' || c == '\'' { quote = Some(c); i += 1; continue; }
                    if c == ']' { break; }
                    i += 1;
                }
                if i >= chars.len() { return None; }
                let inner: String = chars[start..i].iter().collect();
                i += 1;
                comp.attrs.push(parse_attr_sel(&inner)?);
                spec.1 += 1;
            }
            ':' => {
                i += 1;
                if i < chars.len() && chars[i] == ':' {
                    // Pseudo-elements are not supported; skip the entire rule.
                    return None;
                }
                let name = read_ident_chars(&chars, &mut i).to_ascii_lowercase();
                let mut arg = String::new();
                if i < chars.len() && chars[i] == '(' {
                    i += 1;
                    let start = i;
                    let mut depth = 1i32;
                    let mut quote: Option<char> = None;
                    while i < chars.len() {
                        let c = chars[i];
                        if let Some(q) = quote {
                            if c == '\\' && i + 1 < chars.len() { i += 2; continue; }
                            if c == q { quote = None; }
                            i += 1;
                            continue;
                        }
                        if c == '"' || c == '\'' { quote = Some(c); i += 1; continue; }
                        if c == '(' { depth += 1; }
                        if c == ')' { depth -= 1; if depth == 0 { break; } }
                        i += 1;
                    }
                    if i >= chars.len() { return None; }
                    arg = chars[start..i].iter().collect();
                    i += 1;
                }
                match name.as_str() {
                    "root" => { comp.pseudos.push(Pseudo::Root); spec.1 += 1; }
                    "first-child" => { comp.pseudos.push(Pseudo::FirstChild); spec.1 += 1; }
                    "last-child" => { comp.pseudos.push(Pseudo::LastChild); spec.1 += 1; }
                    "only-child" => { comp.pseudos.push(Pseudo::OnlyChild); spec.1 += 1; }
                    "empty" => { comp.pseudos.push(Pseudo::Empty); spec.1 += 1; }
                    "link" | "any-link" => { comp.pseudos.push(Pseudo::Link); spec.1 += 1; }
                    "hover" => { comp.pseudos.push(Pseudo::Hover); spec.1 += 1; }
                    "active" => { comp.pseudos.push(Pseudo::Active); spec.1 += 1; }
                    "focus" | "focus-visible" | "focus-within" => { comp.pseudos.push(Pseudo::Focus); spec.1 += 1; }
                    "visited" => { comp.pseudos.push(Pseudo::Visited); spec.1 += 1; }
                    "disabled" => { comp.pseudos.push(Pseudo::Disabled); spec.1 += 1; }
                    "enabled" => { comp.pseudos.push(Pseudo::Enabled); spec.1 += 1; }
                    "checked" => { comp.pseudos.push(Pseudo::Checked); spec.1 += 1; }
                    "first-of-type" => { comp.pseudos.push(Pseudo::FirstOfType); spec.1 += 1; }
                    "last-of-type" => { comp.pseudos.push(Pseudo::LastOfType); spec.1 += 1; }
                    "only-of-type" => { comp.pseudos.push(Pseudo::OnlyOfType); spec.1 += 1; }
                    "nth-child" | "nth-last-child" | "nth-of-type" | "nth-last-of-type" => {
                        let Some((a, b)) = parse_nth(&arg) else { return None };
                        let p = match name.as_str() {
                            "nth-child" => Pseudo::NthChild(a, b),
                            "nth-last-child" => Pseudo::NthLastChild(a, b),
                            "nth-of-type" => Pseudo::NthOfType(a, b),
                            _ => Pseudo::NthLastOfType(a, b),
                        };
                        comp.pseudos.push(p);
                        spec.1 += 1;
                    }
                    "not" => {
                        let inner = parse_selector_list(&arg);
                        if inner.is_empty() { return None; }
                        let max = inner.iter().map(|s| s.specificity).max().unwrap_or((1, 0, 0));
                        spec.0 = spec.0.saturating_add(max.0);
                        spec.1 = spec.1.saturating_add(max.1);
                        spec.2 = spec.2.saturating_add(max.2);
                        comp.pseudos.push(Pseudo::Not(inner));
                    }
                    "is" => {
                        let inner = parse_selector_list(&arg);
                        if inner.is_empty() { return None; }
                        let max = inner.iter().map(|s| s.specificity).max().unwrap_or((0, 0, 0));
                        spec.0 = spec.0.saturating_add(max.0);
                        spec.1 = spec.1.saturating_add(max.1);
                        spec.2 = spec.2.saturating_add(max.2);
                        comp.pseudos.push(Pseudo::Is(inner));
                    }
                    "where" => {
                        let inner = parse_selector_list(&arg);
                        if inner.is_empty() { return None; }
                        comp.pseudos.push(Pseudo::Where(inner));
                    }
                    "lang" => {
                        let lang = arg.trim().trim_matches(|c| c == '"' || c == '\'').to_ascii_lowercase();
                        comp.pseudos.push(Pseudo::Lang(lang));
                        spec.1 += 1;
                    }
                    "has" | "host" | "host-context" | "part" | "slotted" => {
                        comp.pseudos.push(Pseudo::Never);
                        spec.1 += 1;
                    }
                    "scope" | "target" | "required" | "optional" | "read-only" | "read-write"
                    | "placeholder-shown" | "valid" | "invalid" | "in-range" | "out-of-range"
                    | "indeterminate" | "default" | "autofill" | "defined" | "fullscreen"
                    | "modal" | "popover-open" | "user-valid" | "user-invalid" => {
                        comp.pseudos.push(Pseudo::Never);
                        spec.1 += 1;
                    }
                    _ => {
                        // Unknown pseudo-class: never matches.
                        comp.pseudos.push(Pseudo::Never);
                        spec.1 += 1;
                    }
                }
            }
            _ => return None,
        }
    }
    Some((comp, spec))
}

fn read_ident_chars(chars: &[char], i: &mut usize) -> String {
    let mut out = String::new();
    while *i < chars.len() {
        let c = chars[*i];
        if c == '\\' && *i + 1 < chars.len() {
            out.push(chars[*i + 1]);
            *i += 2;
            continue;
        }
        if c.is_ascii_alphanumeric() || c == '-' || c == '_' || !c.is_ascii() {
            out.push(c);
            *i += 1;
        } else {
            break;
        }
    }
    out
}

fn parse_attr_sel(inner: &str) -> Option<AttrSel> {
    let s = inner.trim();
    // name up to operator/whitespace
    let bytes: Vec<char> = s.chars().collect();
    let mut i = 0usize;
    let mut name = String::new();
    while i < bytes.len() {
        let c = bytes[i];
        if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ':' {
            name.push(c.to_ascii_lowercase());
            i += 1;
        } else {
            break;
        }
    }
    if name.is_empty() { return None; }
    while i < bytes.len() && bytes[i].is_whitespace() { i += 1; }
    if i >= bytes.len() {
        return Some(AttrSel { name, op: AttrOp::Exists, value: None, case_insensitive: false });
    }
    let (op, oplen) = match bytes[i] {
        '=' => (AttrOp::Equals, 1),
        '~' if i + 1 < bytes.len() && bytes[i + 1] == '=' => (AttrOp::Includes, 2),
        '|' if i + 1 < bytes.len() && bytes[i + 1] == '=' => (AttrOp::Dash, 2),
        '^' if i + 1 < bytes.len() && bytes[i + 1] == '=' => (AttrOp::Prefix, 2),
        '$' if i + 1 < bytes.len() && bytes[i + 1] == '=' => (AttrOp::Suffix, 2),
        '*' if i + 1 < bytes.len() && bytes[i + 1] == '=' => (AttrOp::Substring, 2),
        _ => return None,
    };
    i += oplen;
    let rest: String = bytes[i..].iter().collect();
    let rest = rest.trim();
    let mut case_insensitive = false;
    let mut val = rest.to_string();
    if let Some(stripped) = val.strip_suffix('i').or_else(|| val.strip_suffix('I')) {
        if stripped.trim_end().ends_with(char::is_whitespace) {
            case_insensitive = true;
            val = stripped.trim_end().to_string();
        }
    } else if let Some(stripped) = val.strip_suffix('s').or_else(|| val.strip_suffix('S')) {
        if stripped.trim_end().ends_with(char::is_whitespace) {
            val = stripped.trim_end().to_string();
        }
    }
    let val = val.trim();
    let val = if (val.starts_with('"') && val.ends_with('"') && val.len() >= 2)
        || (val.starts_with('\'') && val.ends_with('\'') && val.len() >= 2)
    {
        val[1..val.len() - 1].to_string()
    } else {
        val.to_string()
    };
    Some(AttrSel { name, op, value: Some(val), case_insensitive })
}

fn parse_nth(arg: &str) -> Option<(i32, i32)> {
    let s = arg.trim().to_ascii_lowercase().replace(' ', "");
    if s.is_empty() { return None; }
    if s == "odd" { return Some((2, 1)); }
    if s == "even" { return Some((2, 0)); }
    if let Some(npos) = s.find('n') {
        let before = &s[..npos];
        let a = match before {
            "" | "+" => 1,
            "-" => -1,
            _ => before.parse::<i32>().ok()?,
        };
        let after = &s[npos + 1..];
        let b = if after.is_empty() { 0 } else { after.replace(' ', "").parse::<i32>().ok()? };
        Some((a, b))
    } else {
        Some((0, s.parse::<i32>().ok()?))
    }
}

// Pseudo needed for :lang is added through a tiny extension below; we keep it
// as Never when unsupported. Defined here via a separate enum variant would
// require changing the enum above; use AlwaysTrue for now.

// ---------------------------------------------------------------------------
// Stylesheet parser
// ---------------------------------------------------------------------------

struct CssParser {
    chars: Vec<char>,
    pos: usize,
}

impl CssParser {
    fn new(css: &str) -> Self {
        Self { chars: strip_css_comments(css).chars().collect(), pos: 0 }
    }
    fn peek(&self) -> Option<char> { self.chars.get(self.pos).copied() }
    fn bump(&mut self) -> Option<char> {
        let c = self.peek();
        if c.is_some() { self.pos += 1; }
        c
    }
    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(c) if c.is_whitespace()) { self.pos += 1; }
    }
    fn read_until(&mut self, stops: &[char]) -> String {
        let mut out = String::new();
        let mut quote: Option<char> = None;
        let mut paren = 0i32;
        let mut bracket = 0i32;
        while let Some(c) = self.peek() {
            if let Some(q) = quote {
                out.push(c);
                self.pos += 1;
                if c == '\\' {
                    if let Some(n) = self.peek() { out.push(n); self.pos += 1; }
                    continue;
                }
                if c == q { quote = None; }
                continue;
            }
            match c {
                '"' | '\'' => { quote = Some(c); out.push(c); self.pos += 1; }
                '(' => { paren += 1; out.push(c); self.pos += 1; }
                ')' => { paren -= 1; out.push(c); self.pos += 1; }
                '[' => { bracket += 1; out.push(c); self.pos += 1; }
                ']' => { bracket -= 1; out.push(c); self.pos += 1; }
                _ if paren == 0 && bracket == 0 && stops.contains(&c) => break,
                _ => { out.push(c); self.pos += 1; }
            }
        }
        out
    }
    fn parse_rules(&mut self, sheet: &mut Stylesheet, media_ctx: &[String]) {
        loop {
            self.skip_ws();
            let Some(c) = self.peek() else { break };
            if c == '}' {
                self.pos += 1;
                break;
            }
            if c == '@' {
                self.pos += 1;
                let mut name = String::new();
                while let Some(c) = self.peek() {
                    if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                        name.push(c.to_ascii_lowercase());
                        self.pos += 1;
                    } else { break; }
                }
                self.skip_ws();
                let prelude = self.read_until(&['{', ';']);
                match self.peek() {
                    Some(';') => { self.pos += 1; continue; }
                    Some('{') => {
                        self.pos += 1;
                        if name == "media" {
                            let mut media = media_ctx.to_vec();
                            media.push(prelude.trim().to_string());
                            self.parse_rules(sheet, &media);
                        } else if name == "supports" {
                            // Evaluate trivial `@supports (display: grid)` etc.
                            let lower = prelude.to_ascii_lowercase();
                            let supported = lower.contains("display:") || lower.contains("color:") || lower.contains("--");
                            if supported {
                                self.parse_rules(sheet, media_ctx);
                            } else {
                                self.skip_block();
                            }
                        } else if name == "layer" || name == "container" {
                            // Unknown grouping at-rule: treat contents as normal rules.
                            self.parse_rules(sheet, media_ctx);
                        } else {
                            // @font-face, @keyframes, @page, ...: skip the block.
                            self.skip_block();
                        }
                    }
                    None => break,
                    _ => { self.pos += 1; }
                }
                continue;
            }
            // Style rule
            let prelude = self.read_until(&['{']);
            if self.peek() != Some('{') {
                break;
            }
            self.pos += 1;
            let body = self.read_block_body();
            let selectors = parse_selector_list(&prelude);
            if selectors.is_empty() {
                continue;
            }
            let declarations = parse_declarations(&body);
            if declarations.is_empty() {
                continue;
            }
            sheet.rules.push(Rule { selectors, declarations, media: media_ctx.to_vec() });
        }
    }
    fn read_block_body(&mut self) -> String {
        let mut out = String::new();
        let mut quote: Option<char> = None;
        let mut paren = 0i32;
        let mut block = 0i32;
        while let Some(c) = self.peek() {
            if let Some(q) = quote {
                out.push(c);
                self.pos += 1;
                if c == '\\' {
                    if let Some(n) = self.peek() { out.push(n); self.pos += 1; }
                    continue;
                }
                if c == q { quote = None; }
                continue;
            }
            match c {
                '"' | '\'' => { quote = Some(c); out.push(c); self.pos += 1; }
                '(' => { paren += 1; out.push(c); self.pos += 1; }
                ')' => { paren -= 1; out.push(c); self.pos += 1; }
                '{' => { block += 1; out.push(c); self.pos += 1; }
                '}' => {
                    if block == 0 {
                        self.pos += 1;
                        break;
                    }
                    block -= 1;
                    out.push(c);
                    self.pos += 1;
                }
                _ => { out.push(c); self.pos += 1; }
            }
        }
        out
    }
    fn skip_block(&mut self) {
        let mut depth = 1i32;
        let mut quote: Option<char> = None;
        while let Some(c) = self.peek() {
            self.pos += 1;
            if let Some(q) = quote {
                if c == '\\' { if self.peek().is_some() { self.pos += 1; } continue; }
                if c == q { quote = None; }
                continue;
            }
            match c {
                '"' | '\'' => quote = Some(c),
                '{' => depth += 1,
                '}' => { depth -= 1; if depth == 0 { break; } }
                _ => {}
            }
        }
    }
}

pub fn parse_stylesheet(css: &str) -> Stylesheet {
    let mut sheet = Stylesheet::default();
    let mut p = CssParser::new(css);
    p.parse_rules(&mut sheet, &[]);
    sheet
}

// ---------------------------------------------------------------------------
// Media query evaluation
// ---------------------------------------------------------------------------

fn media_matches(query: &str, ctx: &MediaContext) -> bool {
    for part in split_media_list(query) {
        if eval_media_part(part.trim(), ctx) {
            return true;
        }
    }
    false
}

fn split_media_list(q: &str) -> Vec<String> {
    // Media query lists are comma-separated at top level.
    split_top_level(q, ',').into_iter().collect()
}

fn eval_media_part(part: &str, ctx: &MediaContext) -> bool {
    let lower = part.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return true;
    }
    if let Some(rest) = lower.strip_prefix("not ") {
        return !eval_media_part(rest, ctx);
    }
    let rest = lower.strip_prefix("only ").unwrap_or(&lower);
    // Split `and`-joined conditions while preserving parenthesized feature expressions.
    let mut conditions: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut depth = 0i32;
    let chars: Vec<char> = rest.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if c == '(' { depth += 1; cur.push(c); i += 1; continue; }
        if c == ')' { depth -= 1; cur.push(c); i += 1; continue; }
        if depth == 0 && rest[i..].starts_with("and") {
            let after = rest[i + 3..].chars().next();
            let before_ok = i == 0 || rest[..i].chars().last().map(|c| c.is_whitespace()).unwrap_or(true);
            if before_ok && after.map(|c| c.is_whitespace()).unwrap_or(true) {
                conditions.push(cur.trim().to_string());
                cur.clear();
                i += 3;
                continue;
            }
        }
        cur.push(c);
        i += 1;
    }
    if !cur.trim().is_empty() { conditions.push(cur.trim().to_string()); }
    for cond in conditions {
        let cond = cond.trim();
        if cond.is_empty() { continue; }
        if let Some(inner) = cond.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
            if !eval_feature(inner, ctx) {
                return false;
            }
        } else {
            match cond {
                "all" | "screen" => {}
                "print" | "speech" | "tty" | "tv" | "projection" | "handheld" | "braille" | "embossed" | "aural" => return false,
                _ => {}
            }
        }
    }
    true
}

fn eval_feature(inner: &str, ctx: &MediaContext) -> bool {
    let lower = inner.trim().to_ascii_lowercase();
    if let Some((name, value)) = lower.split_once(':') {
        let name = name.trim();
        let value = value.trim();
        match name {
            "prefers-color-scheme" => {
                return match value {
                    "dark" => ctx.dark,
                    "light" => !ctx.dark,
                    _ => true,
                };
            }
            "max-width" => {
                if let Some(px) = parse_media_px(value) { return ctx.width <= px; }
                return true;
            }
            "min-width" => {
                if let Some(px) = parse_media_px(value) { return ctx.width >= px; }
                return true;
            }
            "max-height" => {
                if let Some(px) = parse_media_px(value) { return ctx.height <= px; }
                return true;
            }
            "min-height" => {
                if let Some(px) = parse_media_px(value) { return ctx.height >= px; }
                return true;
            }
            "orientation" => {
                if value == "portrait" { return ctx.height >= ctx.width; }
                if value == "landscape" { return ctx.width >= ctx.height; }
                return true;
            }
            "prefers-contrast" | "prefers-reduced-motion" | "prefers-reduced-data" => return false,
            "color-scheme" => return match value {
                "dark" => ctx.dark,
                "light" => !ctx.dark,
                _ => true,
            },
            _ => return true,
        }
    }
    match lower.as_str() {
        "prefers-color-scheme: dark" => ctx.dark,
        "prefers-color-scheme: light" => !ctx.dark,
        "hover" | "pointer" | "any-hover" | "any-pointer" => false,
        "prefers-reduced-motion: reduce" => false,
        _ => true,
    }
}

fn parse_media_px(value: &str) -> Option<f32> {
    let v = value.trim();
    if let Some(px) = v.strip_suffix("px") {
        return px.trim().parse().ok();
    }
    if let Some(em) = v.strip_suffix("em").or_else(|| v.strip_suffix("rem")) {
        return em.trim().parse::<f32>().ok().map(|x| x * 16.0);
    }
    v.parse().ok()
}

// ---------------------------------------------------------------------------
// Selector matching
// ---------------------------------------------------------------------------

fn element_children(dom: &Dom, id: usize) -> Vec<usize> {
    dom.nodes[id]
        .children
        .iter()
        .copied()
        .filter(|&c| matches!(dom.nodes[c].kind, NodeKind::Element(_)))
        .collect()
}

fn previous_element_sibling(dom: &Dom, id: usize) -> Option<usize> {
    let parent = dom.nodes.get(id)?.parent?;
    let sibs = element_children(dom, parent);
    let pos = sibs.iter().position(|&s| s == id)?;
    if pos > 0 { Some(sibs[pos - 1]) } else { None }
}

fn next_element_sibling(dom: &Dom, id: usize) -> Option<usize> {
    let parent = dom.nodes.get(id)?.parent?;
    let sibs = element_children(dom, parent);
    let pos = sibs.iter().position(|&s| s == id)?;
    if pos + 1 < sibs.len() { Some(sibs[pos + 1]) } else { None }
}

fn attr_sel_matches(sel: &AttrSel, dom: &Dom, id: usize) -> bool {
    let Some(el) = dom.element(id) else { return false };
    let Some(v) = el.attr(&sel.name) else { return false };
    let Some(target) = sel.value.as_deref() else {
        return matches!(sel.op, AttrOp::Exists);
    };
    let (v_cmp, t_cmp) = if sel.case_insensitive {
        (v.to_ascii_lowercase(), target.to_ascii_lowercase())
    } else {
        (v.to_string(), target.to_string())
    };
    match sel.op {
        AttrOp::Exists => true,
        AttrOp::Equals => v_cmp == t_cmp,
        AttrOp::Includes => t_cmp.split_whitespace().next().map(|t| v_cmp.split_whitespace().any(|w| w == t)).unwrap_or(false),
        AttrOp::Dash => v_cmp == t_cmp || v_cmp.starts_with(&format!("{t_cmp}-")),
        AttrOp::Prefix => v_cmp.starts_with(&t_cmp),
        AttrOp::Suffix => v_cmp.ends_with(&t_cmp),
        AttrOp::Substring => v_cmp.contains(&t_cmp),
    }
}

fn pseudo_matches(p: &Pseudo, dom: &Dom, id: usize) -> bool {
    let siblings = dom.nodes.get(id).and_then(|n| n.parent).map(|p| element_children(dom, p)).unwrap_or_default();
    let pos = siblings.iter().position(|&s| s == id).unwrap_or(0) + 1;
    match p {
        Pseudo::Root => dom.html == Some(id) || dom.nodes.get(id).and_then(|n| n.parent).is_none(),
        Pseudo::FirstChild => pos == 1,
        Pseudo::LastChild => pos == siblings.len(),
        Pseudo::OnlyChild => siblings.len() == 1,
        Pseudo::Empty => {
            let node = &dom.nodes[id];
            node.children.iter().all(|&c| match &dom.nodes[c].kind {
                NodeKind::Element(_) => false,
                NodeKind::Text(t) => t.is_empty(),
                _ => true,
            })
        }
        Pseudo::Link => dom.tag(id) == Some("a") && dom.element(id).and_then(|e| e.attr("href")).is_some(),
        Pseudo::Hover | Pseudo::Active | Pseudo::Focus | Pseudo::Visited => false,
        Pseudo::Disabled => dom.element(id).and_then(|e| e.attr("disabled")).is_some(),
        Pseudo::Enabled => dom.element(id).and_then(|e| e.attr("disabled")).is_none(),
        Pseudo::Checked => dom.element(id).and_then(|e| e.attr("checked")).is_some(),
        Pseudo::FirstOfType => {
            let tag = dom.tag(id);
            siblings.iter().take(pos - 1).all(|&s| dom.tag(s) != tag)
        }
        Pseudo::LastOfType => {
            let tag = dom.tag(id);
            siblings.iter().skip(pos).all(|&s| dom.tag(s) != tag)
        }
        Pseudo::OnlyOfType => {
            let tag = dom.tag(id);
            siblings.iter().filter(|&&s| dom.tag(s) == tag).count() == 1
        }
        Pseudo::NthChild(a, b) => nth_match(*a, *b, pos as i32),
        Pseudo::NthLastChild(a, b) => nth_match(*a, *b, (siblings.len() as i32) - pos as i32 + 1),
        Pseudo::NthOfType(a, b) => {
            let tag = dom.tag(id);
            let idx = siblings.iter().take(pos).filter(|&&s| dom.tag(s) == tag).count() as i32;
            nth_match(*a, *b, idx)
        }
        Pseudo::NthLastOfType(a, b) => {
            let tag = dom.tag(id);
            let total = siblings.iter().filter(|&&s| dom.tag(s) == tag).count() as i32;
            let idx = siblings.iter().take(pos).filter(|&&s| dom.tag(s) == tag).count() as i32;
            nth_match(*a, *b, total - idx + 1)
        }
        Pseudo::Not(inner) => !inner.iter().any(|s| selector_matches(s, dom, id)),
        Pseudo::Is(inner) | Pseudo::Where(inner) => inner.iter().any(|s| selector_matches(s, dom, id)),
        Pseudo::Lang(lang) => {
            let mut cur = Some(id);
            while let Some(n) = cur {
                if let Some(el) = dom.element(n) {
                    if let Some(l) = el.attr("lang") {
                        let l = l.trim().to_ascii_lowercase();
                        if l == *lang || l.starts_with(&format!("{}-", lang)) {
                            return true;
                        }
                    }
                }
                cur = dom.parent_element(n);
            }
            false
        }
        Pseudo::AlwaysTrue => true,
        Pseudo::Never => false,
    }
}

fn nth_match(a: i32, b: i32, index: i32) -> bool {
    if a == 0 {
        return index == b;
    }
    let diff = index - b;
    diff % a == 0 && diff / a >= 0
}

fn compound_matches(comp: &Compound, dom: &Dom, id: usize) -> bool {
    let Some(el) = dom.element(id) else { return false };
    if let Some(tag) = &comp.tag {
        if tag != "*" && !tag.eq_ignore_ascii_case(&el.tag) {
            return false;
        }
    }
    if let Some(required) = &comp.id {
        if el.id.as_deref() != Some(required.as_str()) {
            return false;
        }
    }
    for cls in &comp.classes {
        if !el.classes.iter().any(|c| c == cls) {
            return false;
        }
    }
    for a in &comp.attrs {
        if !attr_sel_matches(a, dom, id) { return false; }
    }
    for p in &comp.pseudos {
        if !pseudo_matches(p, dom, id) { return false; }
    }
    true
}

fn selector_part_matches(selector: &Selector, idx: usize, dom: &Dom, id: usize) -> bool {
    if !compound_matches(&selector.parts[idx].compound, dom, id) {
        return false;
    }
    if idx == 0 {
        return true;
    }
    match selector.parts[idx].combinator {
        Combinator::Child => {
            let Some(parent) = dom.parent_element(id) else { return false };
            selector_part_matches(selector, idx - 1, dom, parent)
        }
        Combinator::Descendant => {
            let mut cur = dom.parent_element(id);
            while let Some(anc) = cur {
                if selector_part_matches(selector, idx - 1, dom, anc) {
                    return true;
                }
                cur = dom.parent_element(anc);
            }
            false
        }
        Combinator::Adjacent => {
            let Some(prev) = previous_element_sibling(dom, id) else { return false };
            selector_part_matches(selector, idx - 1, dom, prev)
        }
        Combinator::General => {
            let mut cur = previous_element_sibling(dom, id);
            while let Some(prev) = cur {
                if selector_part_matches(selector, idx - 1, dom, prev) {
                    return true;
                }
                cur = previous_element_sibling(dom, prev);
            }
            false
        }
    }
}

pub fn selector_matches(selector: &Selector, dom: &Dom, id: usize) -> bool {
    if selector.parts.is_empty() { return false; }
    selector_part_matches(selector, selector.parts.len() - 1, dom, id)
}

// ---------------------------------------------------------------------------
// Shorthand expansion
// ---------------------------------------------------------------------------

fn split_space_top(value: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut paren = 0i32;
    let mut quote: Option<char> = None;
    for c in value.chars() {
        if let Some(q) = quote {
            cur.push(c);
            if c == q { quote = None; }
            continue;
        }
        match c {
            '"' | '\'' => { quote = Some(c); cur.push(c); }
            '(' => { paren += 1; cur.push(c); }
            ')' => { paren -= 1; cur.push(c); }
            _ if c.is_whitespace() && paren == 0 => {
                if !cur.is_empty() { out.push(cur.clone()); cur.clear(); }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() { out.push(cur); }
    out
}

fn box_edges(value: &str) -> Option<[String; 4]> {
    let parts = split_space_top(value);
    match parts.len() {
        1 => Some([parts[0].clone(), parts[0].clone(), parts[0].clone(), parts[0].clone()]),
        2 => Some([parts[0].clone(), parts[1].clone(), parts[0].clone(), parts[1].clone()]),
        3 => Some([parts[0].clone(), parts[1].clone(), parts[2].clone(), parts[1].clone()]),
        4 => Some([parts[0].clone(), parts[1].clone(), parts[2].clone(), parts[3].clone()]),
        _ => None,
    }
}

fn is_border_style_token(s: &str) -> bool {
    matches!(s.to_ascii_lowercase().as_str(),
        "none" | "hidden" | "solid" | "dashed" | "dotted" | "double" | "groove" | "ridge" | "inset" | "outset")
}

fn is_border_width_token(s: &str) -> bool {
    let l = s.to_ascii_lowercase();
    if matches!(l.as_str(), "thin" | "medium" | "thick") { return true; }
    parse_length_token(s, 16.0, 16.0, None).is_some() && !s.trim().ends_with('%')
}

fn parse_border_side_shorthand(value: &str) -> (String, String, String) {
    let mut width: Option<String> = None;
    let mut style: Option<String> = None;
    let mut color: Option<String> = None;
    for tok in split_space_top(value) {
        if style.is_none() && is_border_style_token(&tok) {
            style = Some(tok);
        } else if width.is_none() && is_border_width_token(&tok) {
            width = Some(tok);
        } else if color.is_none() && (parse_color(&tok).is_some() || tok.eq_ignore_ascii_case("currentcolor")) {
            color = Some(tok);
        }
    }
    (
        width.unwrap_or_else(|| "medium".to_string()),
        style.unwrap_or_else(|| "none".to_string()),
        color.unwrap_or_else(|| "currentcolor".to_string()),
    )
}

fn expand_border_side(prop_prefix: &str, value: &str, out: &mut Vec<(String, String)>) {
    let (w, s, c) = parse_border_side_shorthand(value);
    if prop_prefix == "border" {
        for side in ["top", "right", "bottom", "left"] {
            out.push((format!("border-{side}-width"), w.clone()));
            out.push((format!("border-{side}-style"), s.clone()));
            out.push((format!("border-{side}-color"), c.clone()));
        }
    } else {
        out.push((format!("{prop_prefix}-width"), w));
        out.push((format!("{prop_prefix}-style"), s));
        out.push((format!("{prop_prefix}-color"), c));
    }
}

fn expand_background(value: &str, out: &mut Vec<(String, String)>) {
    let tokens = split_space_top(value);
    let mut color: Option<String> = None;
    let mut image: Option<String> = None;
    let mut repeat: Vec<String> = Vec::new();
    let mut position: Vec<String> = Vec::new();
    let mut size: Vec<String> = Vec::new();
    let mut after_slash = false;
    for raw in tokens {
        let tok = raw.trim().trim_end_matches(',').trim();
        if tok.is_empty() { continue; }
        let lower = tok.to_ascii_lowercase();
        if !lower.starts_with("url(") && !lower.contains("gradient(") && tok != "/" {
            if let Some((left, right)) = tok.split_once('/') {
                let l = left.trim();
                if !l.is_empty() { position.push(l.to_ascii_lowercase()); }
                let r = right.trim();
                if !r.is_empty() { size.push(r.to_ascii_lowercase()); }
                after_slash = true;
                continue;
            }
        }
        if lower == "/" {
            after_slash = true;
            continue;
        }
        if lower.starts_with("url(") {
            image = Some(tok.to_string());
        } else if lower.starts_with("linear-gradient(") || lower.starts_with("radial-gradient(")
            || lower.starts_with("repeating-linear-gradient(") || lower.starts_with("repeating-radial-gradient(")
        {
            image = Some(tok.to_string());
        } else if lower == "none" {
            if image.is_none() { image = Some("none".into()); }
        } else if matches!(lower.as_str(), "repeat" | "repeat-x" | "repeat-y" | "no-repeat" | "space" | "round") {
            repeat.push(lower);
        } else if matches!(lower.as_str(), "left" | "right" | "top" | "bottom" | "center") {
            if after_slash { size.push(lower); } else { position.push(lower); }
        } else if matches!(lower.as_str(), "cover" | "contain") {
            size.push(lower);
        } else if after_slash {
            size.push(lower);
        } else if parse_color(tok).is_some() || lower == "currentcolor" {
            color = Some(tok.to_string());
        } else if lower.ends_with('%') || lower.ends_with("px") || lower.ends_with("em") || lower.ends_with("rem")
            || lower.ends_with("pt") || lower == "0"
        {
            position.push(lower);
        }
    }
    out.push(("background-color".into(), color.unwrap_or_else(|| "transparent".into())));
    out.push(("background-image".into(), image.unwrap_or_else(|| "none".into())));
    out.push(("background-repeat".into(), if repeat.is_empty() { "repeat repeat".into() } else { repeat.join(" ") }));
    out.push(("background-position".into(), if position.is_empty() { "0% 0%".into() } else { position.join(" ") }));
    out.push(("background-size".into(), if size.is_empty() { "auto auto".into() } else { size.join(" ") }));
}

fn parse_font_size_token(tok: &str) -> Option<f32> {
    let l = tok.trim().to_ascii_lowercase();
    match l.as_str() {
        "xx-small" => Some(9.0),
        "x-small" => Some(10.0),
        "small" => Some(13.0),
        "medium" => Some(16.0),
        "large" => Some(18.0),
        "x-large" => Some(24.0),
        "xx-large" => Some(32.0),
        "xxx-large" => Some(48.0),
        _ => parse_length_token(&l, 16.0, 16.0, None).filter(|_| !l.ends_with('%')),
    }
}

fn expand_font(value: &str, out: &mut Vec<(String, String)>) -> Option<()> {
    let tokens = split_space_top(value);
    let mut idx_size = None;
    for (i, t) in tokens.iter().enumerate() {
        let first = t.split('/').next().unwrap_or(t);
        if parse_font_size_token(first).is_some() {
            idx_size = Some(i);
            break;
        }
    }
    let size_idx = idx_size?;
    let mut font_style = "normal".to_string();
    let mut font_weight = "normal".to_string();
    for t in &tokens[..size_idx] {
        let l = t.to_ascii_lowercase();
        if matches!(l.as_str(), "italic" | "oblique") { font_style = l; }
        else if l == "bold" || l == "bolder" || l == "lighter" || l.parse::<u16>().is_ok() { font_weight = l; }
        else if l == "normal" { /* default */ }
        else if l == "small-caps" { /* ignore */ }
    }
    let size_tok = &tokens[size_idx];
    let (f_size, line_h) = if let Some((s, lh)) = size_tok.split_once('/') {
        (s.to_string(), Some(lh.to_string()))
    } else {
        (size_tok.clone(), None)
    };
    let family = tokens[size_idx + 1..].join(" ");
    if family.trim().is_empty() { return None; }
    out.push(("font-style".into(), font_style));
    out.push(("font-weight".into(), font_weight));
    out.push(("font-size".into(), f_size));
    out.push(("line-height".into(), line_h.unwrap_or_else(|| "normal".into())));
    out.push(("font-family".into(), family));
    Some(())
}

fn expand_flex(value: &str, out: &mut Vec<(String, String)>) {
    let tokens = split_space_top(value);
    let l = tokens.iter().map(|s| s.to_ascii_lowercase()).collect::<Vec<_>>();
    let (grow, shrink, basis) = match tokens.len() {
        0 => ("0".into(), "1".into(), "auto".into()),
        1 => match l[0].as_str() {
            "none" => ("0".into(), "0".into(), "auto".into()),
            "auto" => ("1".into(), "1".into(), "auto".into()),
            "initial" => ("0".into(), "1".into(), "auto".into()),
            _ => {
                if l[0].parse::<f32>().is_ok() {
                    (tokens[0].clone(), "1".into(), "0%".into())
                } else {
                    ("1".into(), "1".into(), tokens[0].clone())
                }
            }
        },
        2 => {
            if l[0].parse::<f32>().is_ok() && l[1].parse::<f32>().is_ok() {
                (tokens[0].clone(), tokens[1].clone(), "0%".into())
            } else if l[0].parse::<f32>().is_ok() {
                (tokens[0].clone(), "1".into(), tokens[1].clone())
            } else {
                ("1".into(), tokens[0].clone(), tokens[1].clone())
            }
        }
        _ => (tokens[0].clone(), tokens[1].clone(), tokens[2].clone()),
    };
    out.push(("flex-grow".into(), grow));
    out.push(("flex-shrink".into(), shrink));
    out.push(("flex-basis".into(), basis));
}

fn expand_list_style(value: &str, out: &mut Vec<(String, String)>) {
    let mut ty = None;
    let mut pos = None;
    for tok in split_space_top(value) {
        let l = tok.to_ascii_lowercase();
        if l == "inside" || l == "outside" {
            pos = Some(l);
        } else if l.starts_with("url(") {
            // list-style-image ignored
        } else if l == "none" {
            if ty.is_none() { ty = Some("none".into()); }
        } else if matches!(l.as_str(), "disc" | "circle" | "square" | "decimal" | "decimal-leading-zero"
            | "lower-alpha" | "upper-alpha" | "lower-latin" | "upper-latin" | "lower-roman" | "upper-roman") {
            ty = Some(l);
        }
    }
    out.push(("list-style-type".into(), ty.unwrap_or_else(|| "disc".into())));
    out.push(("list-style-position".into(), pos.unwrap_or_else(|| "outside".into())));
}

fn expand_declaration(prop: &str, value: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let p = prop.to_ascii_lowercase();
    match p.as_str() {
        "margin" | "padding" => {
            if let Some(edges) = box_edges(value) {
                for (i, key) in ["top", "right", "bottom", "left"].iter().enumerate() {
                    out.push((format!("{p}-{key}"), edges[i].clone()));
                }
            }
        }
        "border" => expand_border_side("border", value, &mut out),
        "border-top" | "border-right" | "border-bottom" | "border-left" => {
            expand_border_side(&p, value, &mut out);
        }
        "border-width" | "border-style" | "border-color" => {
            let suffix = p.strip_prefix("border-").unwrap();
            if let Some(edges) = box_edges(value) {
                for (i, key) in ["top", "right", "bottom", "left"].iter().enumerate() {
                    out.push((format!("border-{key}-{suffix}"), edges[i].clone()));
                }
            }
        }
        "background" => expand_background(value, &mut out),
        "font" => {
            if expand_font(value, &mut out).is_none() {
                // invalid font shorthand ignored entirely
            }
        }
        "flex" => expand_flex(value, &mut out),
        "flex-flow" => {
            let mut dir = None;
            let mut wrap = None;
            for t in split_space_top(value) {
                let l = t.to_ascii_lowercase();
                if matches!(l.as_str(), "nowrap" | "wrap" | "wrap-reverse") { wrap = Some(l.clone()); }
                if matches!(l.as_str(), "row" | "row-reverse" | "column" | "column-reverse") { dir = Some(l); }
            }
            out.push(("flex-direction".into(), dir.unwrap_or_else(|| "row".into())));
            out.push(("flex-wrap".into(), wrap.unwrap_or_else(|| "nowrap".into())));
        }
        "gap" => {
            let parts = split_space_top(value);
            match parts.len() {
                1 => {
                    out.push(("row-gap".into(), parts[0].clone()));
                    out.push(("column-gap".into(), parts[0].clone()));
                }
                2 => {
                    out.push(("row-gap".into(), parts[0].clone()));
                    out.push(("column-gap".into(), parts[1].clone()));
                }
                _ => {}
            }
        }
        "inset" => {
            if let Some(edges) = box_edges(value) {
                for (i, key) in ["top", "right", "bottom", "left"].iter().enumerate() {
                    out.push((key.to_string(), edges[i].clone()));
                }
            }
        }
        "grid-column" | "grid-row" | "place-items" | "place-content" | "place-self" => {
            if p == "place-items" {
                let parts = split_space_top(value);
                out.push(("align-items".into(), parts.first().cloned().unwrap_or_else(|| "normal".into())));
                out.push(("justify-items".into(), parts.get(1).cloned().unwrap_or_else(|| parts.first().cloned().unwrap_or_else(|| "normal".into()))));
            } else if p == "place-content" {
                let parts = split_space_top(value);
                out.push(("align-content".into(), parts.first().cloned().unwrap_or_else(|| "normal".into())));
                out.push(("justify-content".into(), parts.get(1).cloned().unwrap_or_else(|| parts.first().cloned().unwrap_or_else(|| "normal".into()))));
            } else if p == "place-self" {
                let parts = split_space_top(value);
                out.push(("align-self".into(), parts.first().cloned().unwrap_or_else(|| "auto".into())));
                out.push(("justify-self".into(), parts.get(1).cloned().unwrap_or_else(|| parts.first().cloned().unwrap_or_else(|| "auto".into()))));
            } else {
                out.push((p, value.to_string()));
            }
        }
        "list-style" => expand_list_style(value, &mut out),
        "text-decoration" => {
            // text-decoration shorthand: line keywords + optional style/color
            let mut lines: Vec<String> = Vec::new();
            let mut color: Option<String> = None;
            for t in split_space_top(value) {
                let l = t.to_ascii_lowercase();
                if matches!(l.as_str(), "none" | "underline" | "overline" | "line-through") {
                    lines.push(l);
                } else if matches!(l.as_str(), "solid" | "double" | "dotted" | "dashed" | "wavy") {
                    // style ignored
                } else if parse_color(&t).is_some() {
                    color = Some(t);
                }
            }
            if lines.is_empty() { lines.push("none".into()); }
            out.push(("text-decoration-line".into(), lines.join(" ")));
            if let Some(c) = color { out.push(("text-decoration-color".into(), c)); }
        }
        "overflow" => {
            let parts = split_space_top(value);
            let x = parts.first().cloned().unwrap_or_else(|| "visible".into());
            let y = parts.get(1).cloned().unwrap_or_else(|| x.clone());
            out.push(("overflow-x".into(), x));
            out.push(("overflow-y".into(), y));
        }
        "border-radius" => {
            // Slash syntax (elliptical radii) is reduced to the horizontal radii.
            let horizontal = value.split('/').next().unwrap_or(value).trim();
            if let Some(edges) = box_edges(horizontal) {
                for (i, key) in ["top-left", "top-right", "bottom-right", "bottom-left"].iter().enumerate() {
                    out.push((format!("border-{key}-radius"), edges[i].clone()));
                }
            }
        }
        "font-weight" | "line-height" | "font-size" | "font-family" | "font-style" => {
            out.push((p, value.to_string()));
        }
        _ => out.push((p, value.to_string())),
    }
    out
}

// ---------------------------------------------------------------------------
// Length parsing
// ---------------------------------------------------------------------------

fn parse_length_token(value: &str, font_size: f32, root_font_size: f32, viewport: Option<(f32, f32)>) -> Option<f32> {
    let v = value.trim().to_ascii_lowercase();
    if v == "0" { return Some(0.0); }
    // calc() linear combination of px + pct is handled by parse_size; here
    // only absolute lengths.
    if v.starts_with("calc(") {
        let inner = v.strip_prefix("calc(")?.strip_suffix(')')?;
        let (px, pct) = parse_calc_linear(inner, font_size, root_font_size, viewport)?;
        if pct != 0.0 { return None; }
        return Some(px);
    }
    let (num_str, unit) = split_number_unit(&v)?;
    let num: f32 = num_str.parse().ok()?;
    let factor = match unit.as_str() {
        "" => if num == 0.0 { 1.0 } else { return None; },
        "px" => 1.0,
        "pt" => 96.0 / 72.0,
        "pc" => 16.0,
        "in" => 96.0,
        "cm" => 96.0 / 2.54,
        "mm" => 96.0 / 25.4,
        "q" => 96.0 / 101.6,
        "em" => font_size,
        "rem" => root_font_size,
        "vw" => viewport.map(|(w, _)| w / 100.0).unwrap_or(8.0),
        "vh" => viewport.map(|(_, h)| h / 100.0).unwrap_or(6.0),
        "vmin" => viewport.map(|(w, h)| w.min(h) / 100.0).unwrap_or(6.0),
        "vmax" => viewport.map(|(w, h)| w.max(h) / 100.0).unwrap_or(8.0),
        "ex" | "ch" => font_size * 0.5,
        _ => return None,
    };
    Some(num * factor)
}

fn split_number_unit(s: &str) -> Option<(String, String)> {
    let mut num = String::new();
    let mut unit = String::new();
    for c in s.chars() {
        if unit.is_empty() && (c.is_ascii_digit() || c == '.' || ((c == '+' || c == '-') && num.is_empty())) {
            num.push(c);
        } else if c.is_ascii_alphabetic() || c == '%' {
            unit.push(c);
        } else if c == '/' || c.is_whitespace() {
            // ignored / token boundary
        } else {
            return None;
        }
    }
    if num.is_empty() || num == "." || num == "+" || num == "-" { return None; }
    Some((num, unit))
}

fn parse_calc_linear(inner: &str, font_size: f32, root_font_size: f32, viewport: Option<(f32, f32)>) -> Option<(f32, f32)> {
    // Simplify nested parentheses and linearly combine px and % terms.
    let mut px = 0.0f32;
    let mut pct = 0.0f32;
    let mut sign = 1.0f32;
    let mut cur = String::new();
    let mut depth = 0i32;
    let mut terms: Vec<(f32, String)> = Vec::new();
    for c in inner.chars() {
        match c {
            '(' => { depth += 1; cur.push(c); }
            ')' => { depth -= 1; cur.push(c); }
            '+' | '-' if depth == 0 => {
                if !cur.trim().is_empty() {
                    terms.push((sign, cur.trim().to_string()));
                    cur.clear();
                }
                sign = if c == '-' { -1.0 } else { 1.0 };
            }
            _ => cur.push(c),
        }
    }
    if !cur.trim().is_empty() { terms.push((sign, cur.trim().to_string())); }
    for (sgn, term) in terms {
        // Support `number * length` / `length * number`.
        let t = if let Some((a, b)) = term.split_once('*') {
            let a = a.trim();
            let b = b.trim();
            if let Ok(n) = a.parse::<f32>() { format!("{}", n * parse_calc_term(b, font_size, root_font_size, viewport)? / 1.0) } else { b.to_string() }
        } else { term };
        let mul = if let Some((a, b)) = t.split_once('*') {
            let a = a.trim();
            let b = b.trim();
            if let Ok(n) = a.parse::<f32>() { parse_calc_term(b, font_size, root_font_size, viewport)? * n }
            else if let Ok(n) = b.parse::<f32>() { parse_calc_term(a, font_size, root_font_size, viewport)? * n }
            else { return None; }
        } else if let Some((a, b)) = t.split_once('/') {
            let a = a.trim();
            let b = b.trim();
            let n = b.parse::<f32>().ok()?;
            parse_calc_term(a, font_size, root_font_size, viewport)? / n
        } else {
            parse_calc_term(&t, font_size, root_font_size, viewport)?
        };
        // Determine whether the term was percentage-based (rough check).
        if t.trim().ends_with('%') || t.contains("%*") || t.contains("% ") {
            pct += sgn * mul;
        } else {
            px += sgn * mul;
        }
    }
    Some((px, pct))
}

fn parse_calc_term(term: &str, font_size: f32, root_font_size: f32, viewport: Option<(f32, f32)>) -> Option<f32> {
    let t = term.trim();
    if let Some(inner) = t.strip_prefix('(').and_then(|s| s.strip_suffix(')')) {
        return parse_length_token(inner, font_size, root_font_size, viewport);
    }
    if let Some(p) = t.strip_suffix('%') {
        return p.trim().parse::<f32>().ok();
    }
    parse_length_token(t, font_size, root_font_size, viewport)
}

fn parse_size(value: &str, font_size: f32, root_font_size: f32, ctx: &MediaContext, allow_auto: bool) -> Option<Size> {
    let v = value.trim().to_ascii_lowercase();
    if v == "auto" {
        return if allow_auto { Some(Size::Auto) } else { None };
    }
    // Ignore CSS keywords we do not support.
    if matches!(v.as_str(), "none" | "fit-content" | "min-content" | "max-content" | "initial" | "unset") {
        return None;
    }
    if let Some(inner) = v.strip_prefix("calc(").and_then(|s| s.strip_suffix(')')) {
        let (px, pct) = parse_calc_linear(inner, font_size, root_font_size, Some((ctx.width, ctx.height)))?;
        if pct != 0.0 {
            return Some(Size::Calc { px, pct });
        }
        return Some(Size::Px(px));
    }
    if let Some(p) = v.strip_suffix('%') {
        if let Ok(n) = p.trim().parse::<f32>() {
            return Some(Size::Pct(n));
        }
        return None;
    }
    let chars: Vec<char> = v.chars().collect();
    // vw/vh/vmin/vmax percent-like units resolve to px here.
    if v.ends_with("vw") || v.ends_with("vh") || v.ends_with("vmin") || v.ends_with("vmax") {
        return parse_length_token(&v, font_size, root_font_size, Some((ctx.width, ctx.height))).map(Size::Px);
    }
    let _ = chars;
    parse_length_token(&v, font_size, root_font_size, Some((ctx.width, ctx.height))).map(Size::Px)
}

fn parse_line_height_value(value: &str, font_size: f32, root_font_size: f32) -> Option<LineHeight> {
    let v = value.trim().to_ascii_lowercase();
    if v == "normal" {
        return Some(LineHeight::Normal);
    }
    if let Ok(n) = v.parse::<f32>() {
        return Some(LineHeight::Factor(n));
    }
    if let Some(p) = v.strip_suffix('%') {
        if let Ok(n) = p.trim().parse::<f32>() {
            return Some(LineHeight::Px(font_size * n / 100.0));
        }
        return None;
    }
    parse_length_token(&v, font_size, root_font_size, None).map(LineHeight::Px)
}

fn parse_font_size_value(value: &str, parent_fs: f32, root_fs: f32, ctx: &MediaContext) -> Option<f32> {
    let v = value.trim().to_ascii_lowercase();
    match v.as_str() {
        "xx-small" => return Some(9.0),
        "x-small" => return Some(10.0),
        "small" => return Some(13.0),
        "medium" => return Some(16.0),
        "large" => return Some(18.0),
        "x-large" => return Some(24.0),
        "xx-large" => return Some(32.0),
        "xxx-large" => return Some(48.0),
        "smaller" => return Some(parent_fs * 0.8333),
        "larger" => return Some(parent_fs * 1.2),
        "inherit" => return Some(parent_fs),
        _ => {}
    }
    if v.starts_with("calc(") {
        if let Some(p) = v.strip_prefix("calc(").and_then(|s| s.strip_suffix(')')) {
            let (px, pct) = parse_calc_linear(p, parent_fs, root_fs, Some((ctx.width, ctx.height)))?;
            return Some(px + parent_fs * pct / 100.0);
        }
    }
    if let Some(p) = v.strip_suffix('%') {
        return p.trim().parse::<f32>().ok().map(|n| parent_fs * n / 100.0);
    }
    let (num, unit) = split_number_unit(&v)?;
    let num: f32 = num.parse().ok()?;
    let px = match unit.as_str() {
        "px" => num,
        "pt" => num * 96.0 / 72.0,
        "pc" => num * 16.0,
        "in" => num * 96.0,
        "cm" => num * 96.0 / 2.54,
        "mm" => num * 96.0 / 25.4,
        "em" => num * parent_fs,
        "rem" => num * root_fs,
        "vw" => num * ctx.width / 100.0,
        "vh" => num * ctx.height / 100.0,
        "ex" | "ch" => num * parent_fs * 0.5,
        _ => return None,
    };
    Some(px)
}

fn parse_border_width_token(value: &str, font_size: f32, root_fs: f32, ctx: &MediaContext) -> Option<f32> {
    match value.trim().to_ascii_lowercase().as_str() {
        "thin" => return Some(1.0),
        "medium" => return Some(3.0),
        "thick" => return Some(5.0),
        _ => {}
    }
    parse_length_token(value, font_size, root_fs, Some((ctx.width, ctx.height)))
}

fn parse_border_style(value: &str) -> BorderStyle {
    match value.trim().to_ascii_lowercase().as_str() {
        "solid" => BorderStyle::Solid,
        "dashed" => BorderStyle::Dashed,
        "dotted" => BorderStyle::Dotted,
        "double" => BorderStyle::Double,
        "groove" => BorderStyle::Groove,
        "ridge" => BorderStyle::Ridge,
        "inset" => BorderStyle::Inset,
        "outset" => BorderStyle::Outset,
        _ => BorderStyle::None,
    }
}

// ---------------------------------------------------------------------------
// Variables and apply
// ---------------------------------------------------------------------------

fn resolve_vars(value: &str, vars: &HashMap<String, String>, depth: usize) -> String {
    if depth > 12 || !value.to_ascii_lowercase().contains("var(") {
        return value.to_string();
    }
    let chars: Vec<char> = value.chars().collect();
    let mut out = String::new();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if (c == 'v' || c == 'V') && chars[i..].len() >= 4 {
            let maybe: String = chars[i..i + 4].iter().collect();
            if maybe.eq_ignore_ascii_case("var(") {
                let start = i + 4;
                let mut j = start;
                let mut depth_p = 1i32;
                while j < chars.len() {
                    if chars[j] == '(' { depth_p += 1; }
                    if chars[j] == ')' { depth_p -= 1; if depth_p == 0 { break; } }
                    j += 1;
                }
                let inner: String = chars[start..j.min(chars.len())].iter().collect();
                let (name, fallback) = if let Some(comma) = split_top_level(&inner, ',').first() {
                    let _ = comma;
                    let parts = split_top_level(&inner, ',');
                    (parts.first().cloned().unwrap_or_default().trim().to_string(),
                     parts.get(1).map(|s| s.trim().to_string()))
                } else {
                    (inner.trim().to_string(), None)
                };
                let resolved = if let Some(v) = vars.get(&name) {
                    resolve_vars(v, vars, depth + 1)
                } else if let Some(fb) = fallback {
                    resolve_vars(&fb, vars, depth + 1)
                } else {
                    String::new()
                };
                out.push_str(&resolved);
                i = j + 1;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

fn parse_grid_align(value: &str) -> AlignSelf {
    match value.trim().to_ascii_lowercase().as_str() {
        "stretch" | "normal" => AlignSelf::Stretch,
        "start" | "flex-start" | "left" => AlignSelf::FlexStart,
        "end" | "flex-end" | "right" => AlignSelf::FlexEnd,
        "center" => AlignSelf::Center,
        "baseline" => AlignSelf::Baseline,
        _ => AlignSelf::Auto,
    }
}

#[derive(Clone, Copy)]
enum GridLineTok { Auto, Line(i32), Span(i32) }

fn parse_grid_line_tok(value: &str) -> GridLineTok {
    let v = value.trim().to_ascii_lowercase();
    if v.is_empty() || v == "auto" { return GridLineTok::Auto; }
    if let Some(rest) = v.strip_prefix("span") {
        let n = rest.trim().parse::<i32>().unwrap_or(1).max(1);
        return GridLineTok::Span(n);
    }
    if let Ok(n) = v.parse::<i32>() { return GridLineTok::Line(n); }
    GridLineTok::Auto
}

fn parse_grid_line_pair(start_raw: &str, end_raw: &str, _current: GridLinePlacement) -> GridLinePlacement {
    let s = parse_grid_line_tok(start_raw);
    let e = parse_grid_line_tok(end_raw);
    match (s, e) {
        (GridLineTok::Line(a), GridLineTok::Line(b)) => GridLinePlacement { start: Some(a), span: (b - a).abs().max(1) },
        (GridLineTok::Line(a), GridLineTok::Span(k)) => GridLinePlacement { start: Some(a), span: k.max(1) },
        (GridLineTok::Span(k), _) => GridLinePlacement { start: None, span: k.max(1) },
        (GridLineTok::Auto, GridLineTok::Span(k)) => GridLinePlacement { start: None, span: k.max(1) },
        (GridLineTok::Auto, GridLineTok::Line(b)) => GridLinePlacement { start: Some(b), span: 1 },
        (GridLineTok::Line(a), GridLineTok::Auto) => GridLinePlacement { start: Some(a), span: 1 },
        _ => GridLinePlacement::span1(),
    }
}

fn parse_grid_line_longhand(prop: &str, value: &str, mut current: GridLinePlacement) -> GridLinePlacement {
    let tok = parse_grid_line_tok(value);
    if prop.ends_with("-start") {
        match tok {
            GridLineTok::Line(a) => current.start = Some(a),
            GridLineTok::Span(k) => { current.span = k.max(1); current.start = None; }
            GridLineTok::Auto => current.start = None,
        }
    } else {
        match tok {
            GridLineTok::Line(b) => {
                if let Some(a) = current.start {
                    current.span = (b - a).abs().max(1);
                } else {
                    current.start = Some(b);
                    current.span = current.span.max(1);
                }
            }
            GridLineTok::Span(k) => current.span = k.max(1),
            GridLineTok::Auto => {}
        }
    }
    current
}

fn parse_gradient(value: &str) -> Option<Gradient> {
    let v = value.trim();
    let lower = v.to_ascii_lowercase();
    let kind = if lower.starts_with("linear-gradient(") || lower.starts_with("repeating-linear-gradient(") {
        GradientKind::Linear
    } else if lower.starts_with("radial-gradient(") || lower.starts_with("repeating-radial-gradient(") {
        GradientKind::Radial
    } else {
        return None;
    };
    // Parse from the original string using balanced parenthesis extraction so
    // colors with nested rgb()/rgba()/var() parens survive intact.
    let Some(open) = v.find('(') else { return None };
    let Some(close) = v.rfind(')') else { return None };
    let args_text = &v[open + 1..close];
    let args = split_top_level(args_text, ',');
    if args.is_empty() { return None; }
    let mut angle = 180.0f32;
    let mut stops: Vec<GradientStop> = Vec::new();
    let mut radial_shape: Option<String> = None;
    let mut radial_position = [BackgroundPosition::Pct(50.0), BackgroundPosition::Pct(50.0)];
    let mut start = 0usize;
    if kind == GradientKind::Linear {
        let first = args[0].trim().to_ascii_lowercase();
        if let Some(a) = parse_css_angle(&first) {
            angle = a;
            start = 1;
        } else if first.starts_with("to ") {
            let words: Vec<&str> = first[3..].split_whitespace().collect();
            let mut dx = 0.0f32;
            let mut dy = 0.0f32;
            for w in words {
                match w {
                    "left" => dx = -1.0,
                    "right" => dx = 1.0,
                    "top" => dy = -1.0,
                    "bottom" => dy = 1.0,
                    _ => {}
                }
            }
            if dx != 0.0 || dy != 0.0 {
                // CSS angle: 0 = up, clockwise. atan2(dx, -dy)
                angle = (dx.atan2(-dy).to_degrees() + 360.0) % 360.0;
            }
            start = 1;
        }
    } else {
        let first = args[0].trim();
        if parse_color(first).is_none() {
            let lower_first = first.to_ascii_lowercase();
            // Shape/size/position prefix before the first color stop.
            let mut prefix = first;
            let mut pos_text = "";
            if let Some(at_pos) = lower_first.find(" at ") {
                radial_shape = Some(first[..at_pos].trim().to_ascii_lowercase());
                pos_text = first[at_pos + 4..].trim();
            } else if !lower_first.contains('(') && !lower_first.contains('#')
                && !matches!(lower_first.as_str(), "transparent")
                && !named_color(&lower_first).is_some()
            {
                radial_shape = Some(lower_first.clone());
            }
            if !pos_text.is_empty() {
                let p = parse_bg_position(pos_text, 16.0, 16.0);
                radial_position = p;
            }
            let _ = &mut prefix;
            start = 1;
        }
    }
    for arg in &args[start.min(args.len())..] {
        let raw = arg.trim();
        if raw.is_empty() { continue; }
        let mut color_text = String::new();
        let mut rest = String::new();
        if parse_color(raw).is_some() {
            color_text = raw.to_string();
        } else if raw.starts_with("rgb(") || raw.starts_with("rgba(") || raw.starts_with("hsl(") || raw.starts_with("hsla(") || raw.starts_with("var(") {
            if let Some(close) = raw.find(')') {
                color_text = raw[..=close].to_string();
                rest = raw[close + 1..].trim().to_string();
            }
        } else {
            let mut parts = raw.splitn(2, char::is_whitespace);
            color_text = parts.next().unwrap_or("").to_string();
            rest = parts.next().unwrap_or("").trim().to_string();
        }
        let Some(color) = parse_color(&color_text) else { continue };
        let mut positions: Vec<f32> = Vec::new();
        for tok in rest.split_whitespace() {
            if let Some(p) = tok.strip_suffix('%').and_then(|x| x.parse::<f32>().ok()) {
                positions.push((p / 100.0).clamp(0.0, 1.0));
            } else if tok == "0" {
                positions.push(0.0);
            }
        }
        if positions.is_empty() {
            stops.push(GradientStop { color, pos: None });
        } else {
            for p in positions {
                stops.push(GradientStop { color, pos: Some(p) });
            }
        }
    }
    if stops.is_empty() { return None; }
    // Normalize implicit stop positions to evenly spaced values between any
    // explicit neighbours.
    let n = stops.len();
    if n == 1 {
        stops[0].pos = Some(0.0);
    } else if n > 1 {
        if stops[0].pos.is_none() { stops[0].pos = Some(0.0); }
        if stops[n - 1].pos.is_none() { stops[n - 1].pos = Some(1.0); }
        let mut i = 0usize;
        while i < n {
            if stops[i].pos.is_none() {
                let start = i;
                while i < n && stops[i].pos.is_none() { i += 1; }
                let prev_pos = stops[start - 1].pos.unwrap_or(0.0);
                let next_pos = if i < n { stops[i].pos.unwrap_or(1.0) } else { 1.0 };
                let run_len = i - start;
                for k in 0..run_len {
                    let t = (k + 1) as f32 / (run_len + 1) as f32;
                    stops[start + k].pos = Some(prev_pos + (next_pos - prev_pos) * t);
                }
            } else {
                i += 1;
            }
        }
        let mut last = 0.0f32;
        for s in stops.iter_mut() {
            let p = s.pos.unwrap_or(last).max(last);
            s.pos = Some(p);
            last = p;
        }
    }
    Some(Gradient { kind, angle, stops, radial_shape, radial_position })
}

fn parse_css_angle(value: &str) -> Option<f32> {
    let v = value.trim().to_ascii_lowercase();
    if let Some(n) = v.strip_suffix("deg") {
        return n.trim().parse::<f32>().ok();
    }
    if let Some(n) = v.strip_suffix("turn") {
        return n.trim().parse::<f32>().ok().map(|x| x * 360.0);
    }
    if let Some(n) = v.strip_suffix("grad") {
        return n.trim().parse::<f32>().ok().map(|x| x * 0.9);
    }
    if let Some(n) = v.strip_suffix("rad") {
        return n.trim().parse::<f32>().ok().map(|x| x.to_degrees());
    }
    None
}

fn parse_grid_track_token(tok: &str, fs: f32, root: f32, ctx: &MediaContext) -> Option<GridTrack> {
    let t = tok.trim();
    let lower = t.to_ascii_lowercase();
    if lower.is_empty() { return None; }
    if lower == "auto" || lower == "min-content" || lower == "max-content" {
        return Some(GridTrack::Auto);
    }
    if lower.starts_with("fit-content(") {
        return Some(GridTrack::Auto);
    }
    if let Some(rest) = lower.strip_prefix("minmax(") {
        let inner = rest.strip_suffix(')')?;
        let parts = split_top_level(inner, ',');
        if parts.len() != 2 { return None; }
        let min = parse_grid_track_token(&parts[0], fs, root, ctx)?;
        let max = parse_grid_track_token(&parts[1], fs, root, ctx)?;
        return Some(GridTrack::MinMax(Box::new(min), Box::new(max)));
    }
    if let Some(n) = lower.strip_suffix("fr") {
        return n.trim().parse::<f32>().ok().filter(|x| *x >= 0.0).map(GridTrack::Fr);
    }
    if let Some(p) = lower.strip_suffix('%') {
        return p.trim().parse::<f32>().ok().map(GridTrack::Pct);
    }
    if let Some(px) = parse_length_token(t, fs, root, Some((ctx.width, ctx.height))) {
        return Some(GridTrack::Px(px.max(0.0)));
    }
    None
}

fn parse_grid_tracks(value: &str, fs: f32, root: f32, ctx: &MediaContext) -> Option<Vec<GridTrack>> {
    let v = value.trim();
    let lower = v.to_ascii_lowercase();
    if lower == "none" || lower.is_empty() { return Some(Vec::new()); }
    let tokens = split_space_top(v);
    let mut out: Vec<GridTrack> = Vec::new();
    for raw in tokens {
        let tok = raw.trim();
        if tok.is_empty() { continue; }
        if tok.starts_with('[') && tok.ends_with(']') { continue; }
        let lower = tok.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("repeat(") {
            let inner = rest.strip_suffix(')')?;
            let parts = split_top_level(inner, ',');
            if parts.len() != 2 { return None; }
            let count_part = parts[0].trim().to_ascii_lowercase();
            let mut pattern: Vec<GridTrack> = Vec::new();
            for ptok in split_space_top(&parts[1]) {
                if let Some(tr) = parse_grid_track_token(&ptok, fs, root, ctx) { pattern.push(tr); }
            }
            if pattern.is_empty() { return None; }
            if let Ok(n) = count_part.parse::<usize>() {
                for _ in 0..n { out.extend(pattern.iter().cloned()); }
            } else if count_part == "auto-fill" || count_part == "auto-fit" {
                out.push(GridTrack::AutoRepeat { fit: count_part == "auto-fit", tracks: pattern });
            }
        } else if let Some(tr) = parse_grid_track_token(tok, fs, root, ctx) {
            out.push(tr);
        }
    }
    Some(out)
}

fn parse_bg_size(value: &str, fs: f32, root: f32, ctx: &MediaContext) -> Option<BackgroundSize> {
    let v = value.trim().to_ascii_lowercase();
    if v == "auto" || v == "auto auto" { return Some(BackgroundSize::Auto); }
    if v == "cover" { return Some(BackgroundSize::Cover); }
    if v == "contain" { return Some(BackgroundSize::Contain); }
    let tokens = split_space_top(&v);
    if tokens.is_empty() { return None; }
    let w = parse_size(&tokens[0], fs, root, ctx, true)?;
    let h = if tokens.len() >= 2 { parse_size(&tokens[1], fs, root, ctx, true)? } else { Size::Auto };
    Some(BackgroundSize::Explicit { w, h })
}

fn parse_bg_repeat_token(tok: &str) -> Option<BgRepeat> {
    match tok.trim().to_ascii_lowercase().as_str() {
        "repeat" | "repeat-x" => Some(BgRepeat::Repeat),
        "no-repeat" => Some(BgRepeat::NoRepeat),
        "repeat-y" => Some(BgRepeat::Repeat),
        "space" => Some(BgRepeat::Space),
        "round" => Some(BgRepeat::Round),
        _ => None,
    }
}

fn parse_bg_repeat(value: &str) -> Option<[BgRepeat; 2]> {
    let tokens = split_space_top(value);
    if tokens.is_empty() { return None; }
    let first_lower = tokens[0].to_ascii_lowercase();
    if tokens.len() == 1 {
        return Some(match first_lower.as_str() {
            "repeat-x" => [BgRepeat::Repeat, BgRepeat::NoRepeat],
            "repeat-y" => [BgRepeat::NoRepeat, BgRepeat::Repeat],
            other => {
                let r = parse_bg_repeat_token(other)?;
                [r, r]
            }
        });
    }
    let x = parse_bg_repeat_token(&tokens[0])?;
    let y_lower = tokens[1].to_ascii_lowercase();
    let y = match y_lower.as_str() {
        "repeat-x" => BgRepeat::NoRepeat,
        "repeat-y" => BgRepeat::Repeat,
        other => parse_bg_repeat_token(other)?,
    };
    Some([x, y])
}

fn parse_bg_position_component(tok: &str, fs: f32, root: f32) -> Option<BackgroundPosition> {
    let t = tok.trim().to_ascii_lowercase();
    match t.as_str() {
        "left" | "top" => Some(BackgroundPosition::Pct(0.0)),
        "center" => Some(BackgroundPosition::Pct(50.0)),
        "right" | "bottom" => Some(BackgroundPosition::Pct(100.0)),
        _ => {
            if let Some(p) = t.strip_suffix('%') {
                p.trim().parse::<f32>().ok().map(BackgroundPosition::Pct)
            } else if let Some(px) = parse_length_token(&t, fs, root, None) {
                Some(BackgroundPosition::Px(px))
            } else { None }
        }
    }
}

fn parse_bg_position(value: &str, fs: f32, root: f32) -> [BackgroundPosition; 2] {
    let tokens = split_space_top(value);
    if tokens.is_empty() {
        return [BackgroundPosition::Pct(0.0), BackgroundPosition::Pct(0.0)];
    }
    if tokens.len() == 1 {
        let l = tokens[0].trim().to_ascii_lowercase();
        if l == "top" || l == "bottom" {
            return [BackgroundPosition::Pct(50.0), BackgroundPosition::Pct(if l == "top" { 0.0 } else { 100.0 })];
        }
        if let Some(c) = parse_bg_position_component(&tokens[0], fs, root) {
            return [c, BackgroundPosition::Pct(50.0)];
        }
        return [BackgroundPosition::Pct(0.0), BackgroundPosition::Pct(0.0)];
    }
    let l0 = tokens[0].trim().to_ascii_lowercase();
    let l1 = tokens[1].trim().to_ascii_lowercase();
    let first_is_vertical = matches!(l0.as_str(), "top" | "bottom");
    let second_is_horizontal = matches!(l1.as_str(), "left" | "right");
    let (x_tok, y_tok) = if first_is_vertical || second_is_horizontal {
        (&tokens[1], &tokens[0])
    } else {
        (&tokens[0], &tokens[1])
    };
    let x = parse_bg_position_component(x_tok, fs, root).unwrap_or(BackgroundPosition::Pct(0.0));
    let y = parse_bg_position_component(y_tok, fs, root).unwrap_or(BackgroundPosition::Pct(0.0));
    [x, y]
}

fn parse_transform(value: &str, fs: f32, root: f32, ctx: &MediaContext) -> Vec<TransformOp> {
    let mut ops = Vec::new();
    for raw in split_space_top(value) {
        let tok = raw.trim();
        let lower = tok.to_ascii_lowercase();
        if lower == "none" { return Vec::new(); }
        if let Some(inner_start) = lower.find('(') {
            let Some(inner_end) = lower.rfind(')') else { continue };
            let name = lower[..inner_start].trim();
            let inner = lower[inner_start + 1..inner_end].trim();
            let args = if inner.contains(',') { split_top_level(inner, ',') } else { split_space_top(inner) };
            match name {
                "translate" | "translatex" | "translatey" => {
                    let parse_len = |s: &str| parse_size(s, fs, root, ctx, false).unwrap_or(Size::Px(0.0));
                    if name == "translate" {
                        let x = args.first().map(|s| parse_len(s)).unwrap_or(Size::Px(0.0));
                        let y = args.get(1).map(|s| parse_len(s)).unwrap_or(Size::Px(0.0));
                        ops.push(TransformOp::Translate(x, y));
                    } else if name == "translatex" {
                        ops.push(TransformOp::Translate(args.first().map(|s| parse_len(s)).unwrap_or(Size::Px(0.0)), Size::Px(0.0)));
                    } else {
                        ops.push(TransformOp::Translate(Size::Px(0.0), args.first().map(|s| parse_len(s)).unwrap_or(Size::Px(0.0))));
                    }
                }
                "scale" | "scalex" | "scaley" => {
                    let nums: Vec<f32> = args.iter().filter_map(|s| s.trim().trim_end_matches('%').parse::<f32>().ok().map(|v| if s.trim().ends_with('%') { v / 100.0 } else { v })).collect();
                    if name == "scale" {
                        let x = nums.first().copied().unwrap_or(1.0);
                        let y = nums.get(1).copied().unwrap_or(x);
                        ops.push(TransformOp::Scale(x, y));
                    } else if name == "scalex" {
                        ops.push(TransformOp::Scale(nums.first().copied().unwrap_or(1.0), 1.0));
                    } else {
                        ops.push(TransformOp::Scale(1.0, nums.first().copied().unwrap_or(1.0)));
                    }
                }
                _ => {}
            }
        }
    }
    ops
}

fn parse_clip_size(tok: &str, fs: f32, root: f32) -> Option<Size> {
    let t = tok.trim().to_ascii_lowercase();
    if t == "auto" { return Some(Size::Auto); }
    if let Some(p) = t.strip_suffix('%') {
        return p.trim().parse::<f32>().ok().map(Size::Pct);
    }
    parse_length_token(&t, fs, root, None).map(Size::Px)
}

fn parse_clip_path(value: &str, fs: f32, root: f32) -> Option<ClipPath> {
    let v = value.trim();
    let lower = v.to_ascii_lowercase();
    if lower == "none" { return None; }
    let open = lower.find('(')?;
    let close = lower.rfind(')')?;
    let name = lower[..open].trim();
    let inner = v[open + 1..close].trim();
    let tokens = split_space_top(inner);
    let to_pct_pair = |t: &str| -> Option<(f32, f32)> {
        let s = t.trim();
        if let Some(p) = s.strip_suffix('%') {
            let val = p.trim().parse::<f32>().ok()? / 100.0;
            Some((val, val))
        } else if let Ok(val) = s.parse::<f32>() {
            Some((val, val))
        } else {
            None
        }
    };
    match name {
        "inset" => {
            let vals: Vec<String> = tokens.iter().take_while(|t| !t.eq_ignore_ascii_case("round")).cloned().collect();
            let parse_edges = |toks: &[String]| -> Option<[Size; 4]> {
                let parts: Vec<Size> = toks.iter().filter_map(|t| parse_clip_size(t, fs, root)).collect();
                match parts.len() {
                    1 => Some([parts[0], parts[0], parts[0], parts[0]]),
                    2 => Some([parts[0], parts[1], parts[0], parts[1]]),
                    3 => Some([parts[0], parts[1], parts[2], parts[1]]),
                    4 => Some([parts[0], parts[1], parts[2], parts[3]]),
                    _ => None,
                }
            };
            let e = parse_edges(&vals)?;
            Some(ClipPath::Inset { top: e[0], right: e[1], bottom: e[2], left: e[3] })
        }
        "rect" => {
            let vals = split_top_level(inner, ',');
            let vals: Vec<String> = if vals.len() >= 4 { vals } else { tokens };
            let parts: Vec<Size> = vals.iter().filter_map(|t| parse_clip_size(t, fs, root)).collect();
            if parts.len() == 4 {
                Some(ClipPath::Rect { top: parts[0], right: parts[1], bottom: parts[2], left: parts[3] })
            } else { None }
        }
        "circle" | "ellipse" => {
            let at_pos = lower_inner_find_at(inner);
            let (first_part, pos_part) = match at_pos {
                Some(i) => (&inner[..i], inner[i + 4..].trim()),
                None => (inner, ""),
            };
            let first_tokens = split_space_top(first_part);
            let radius_tokens: Vec<String> = if name == "circle" {
                first_tokens.iter().filter(|t| !t.eq_ignore_ascii_case("at") && !matches!(t.to_ascii_lowercase().as_str(), "closest-side" | "farthest-side")).cloned().collect()
            } else {
                first_tokens.clone()
            };
            let pos = if pos_part.is_empty() { [BackgroundPosition::Pct(50.0), BackgroundPosition::Pct(50.0)] } else { parse_bg_position(pos_part, fs, root) };
            let pos_to_size = |p: BackgroundPosition| match p { BackgroundPosition::Pct(v) => Size::Pct(v), BackgroundPosition::Px(v) => Size::Px(v) };
            let cx = pos_to_size(pos[0]);
            let cy = pos_to_size(pos[1]);
            if name == "circle" {
                let r = radius_tokens.first().and_then(|t| parse_clip_size(t, fs, root)).unwrap_or(Size::Pct(50.0));
                Some(ClipPath::Circle { radius: r, cx, cy })
            } else {
                let rx = radius_tokens.first().and_then(|t| parse_clip_size(t, fs, root)).unwrap_or(Size::Pct(50.0));
                let ry = radius_tokens.get(1).and_then(|t| parse_clip_size(t, fs, root)).unwrap_or_else(|| if radius_tokens.len() == 1 { rx } else { Size::Pct(50.0) });
                Some(ClipPath::Ellipse { rx, ry, cx, cy })
            }
        }
        "polygon" => {
            let mut pts: Vec<(f32, f32)> = Vec::new();
            let mut start_idx = 0;
            if tokens.first().map(|t| matches!(t.to_ascii_lowercase().as_str(), "evenodd" | "nonzero")).unwrap_or(false) {
                start_idx = 1;
            }
            let rest: Vec<String> = tokens[start_idx..].iter().flat_map(|t| t.split(',').map(|x| x.trim().to_string())).filter(|x| !x.is_empty()).collect();
            let mut i = 0usize;
            while i + 1 < rest.len() {
                if let (Some((x, _)), Some((_, y))) = (to_pct_pair(&rest[i]), to_pct_pair(&rest[i + 1])) {
                    pts.push((x, y));
                }
                i += 2;
            }
            if pts.is_empty() { None } else { Some(ClipPath::Polygon(pts)) }
        }
        _ => None,
    }
}

fn lower_inner_find_at(s: &str) -> Option<usize> {
    let lower = s.to_ascii_lowercase();
    let idx = lower.find(" at ")?;
    Some(idx)
}

fn apply_property(style: &mut ComputedStyle, prop: &str, value: &str, parent: &ComputedStyle, ctx: &MediaContext) {
    let v = value.trim();
    let lower = v.to_ascii_lowercase();
    if lower == "initial" {
        // Reset to the property's initial value by applying from the initial style.
        let initial = ComputedStyle::initial();
        if prop != "font-size" {
            // Delegate with the initial style's value for common typed props.
            apply_property(style, prop, &initial_value_string(prop, &initial), parent, ctx);
        } else {
            style.font_size = ctx.root_font_size;
        }
        return;
    }
    if lower == "unset" {
        let inherited = is_inherited_property(prop);
        if inherited {
            apply_inherit(style, prop, parent);
        } else {
            let initial = ComputedStyle::initial();
            apply_property(style, prop, &initial_value_string(prop, &initial), parent, ctx);
        }
        return;
    }
    if lower == "inherit" {
        apply_inherit(style, prop, parent);
        return;
    }
    let fs = style.font_size;
    let root = ctx.root_font_size;
    match prop {
        "display" => {
            style.display = match lower.as_str() {
                "none" => Display::None,
                "block" => Display::Block,
                "inline" => Display::Inline,
                "inline-block" => Display::InlineBlock,
                "flex" => Display::Flex,
                "inline-flex" => Display::InlineFlex,
                "grid" => Display::Grid,
                "inline-grid" => Display::InlineGrid,
                "table" => Display::Table,
                "inline-table" => Display::InlineTable,
                "table-row" => Display::TableRow,
                "table-cell" => Display::TableCell,
                "table-row-group" => Display::TableRowGroup,
                "table-header-group" => Display::TableHeaderGroup,
                "table-footer-group" => Display::TableFooterGroup,
                "table-column" => Display::TableColumn,
                "table-column-group" => Display::TableColumnGroup,
                "table-caption" => Display::TableCaption,
                "list-item" => Display::ListItem,
                "flow-root" | "table-row" => Display::Block,
                _ => style.display,
            };
        }
        "position" => {
            style.position = match lower.as_str() {
                "relative" => Position::Relative,
                "absolute" => Position::Absolute,
                "fixed" => Position::Fixed,
                "sticky" => Position::Relative,
                _ => Position::Static,
            };
        }
        "float" => {
            style.float = match lower.as_str() {
                "left" => FloatSide::Left,
                "right" => FloatSide::Right,
                _ => FloatSide::None,
            };
        }
        "clear" => {
            style.clear = match lower.as_str() {
                "left" => Some(FloatSide::Left),
                "right" => Some(FloatSide::Right),
                "both" => Some(FloatSide::Right),
                _ => None,
            };
        }
        "color" => {
            if lower == "currentcolor" {
                // stays inherited/current
            } else if let Some(c) = parse_color(v) {
                style.color = c;
            }
        }
        "background-color" => {
            if lower == "transparent" || lower == "none" {
                style.background_color = None;
            } else if let Some(c) = parse_color(v) {
                style.background_color = if c.a == 0 { None } else { Some(c) };
            }
        }
        "background-image" => {
            let mut layers = split_top_level(v, ',');
            let first = layers.drain(..).next().unwrap_or_default();
            let fv = first.trim();
            let fl = fv.to_ascii_lowercase();
            if fl == "none" || fl.is_empty() {
                style.background_image = None;
                style.background_gradient = None;
            } else if fl.contains("gradient(") {
                style.background_image = None;
                if let Some(g) = parse_gradient(fv) {
                    style.background_gradient = Some(g);
                }
            } else if let Some(inner) = fv.strip_prefix("url(").or_else(|| fv.strip_prefix("URL(")) {
                let inner = inner.trim_end_matches(')').trim();
                let inner = inner.trim_matches(|c| c == '"' || c == '\'').trim();
                style.background_gradient = None;
                style.background_image = if inner.is_empty() { None } else { Some(inner.to_string()) };
            } else {
                style.background_image = None;
                style.background_gradient = None;
            }
        }
        "background-size" => {
            if let Some(bs) = parse_bg_size(v, fs, root, ctx) { style.background_size = bs; }
        }
        "background-repeat" => {
            if let Some(r) = parse_bg_repeat(v) { style.background_repeat = r; }
        }
        "background-position" | "background-position-x" | "background-position-y" => {
            if prop == "background-position" {
                style.background_position = parse_bg_position(v, fs, root);
            } else {
                let idx = if prop == "background-position-x" { 0 } else { 1 };
                if let Some(p) = parse_bg_position_component(v, fs, root) { style.background_position[idx] = p; }
            }
        }
        "font-family" => {
            let first = split_top_level(v, ',').into_iter().next().unwrap_or_default();
            let name = first.trim().trim_matches(|c| c == '"' || c == '\'').trim().to_string();
            let lower_name = name.to_ascii_lowercase();
            let mapped = match lower_name.as_str() {
                "serif" => "Times New Roman",
                "sans-serif" => "Arial",
                "monospace" => "Consolas",
                "cursive" => "Comic Sans MS",
                "fantasy" => "Impact",
                "system-ui" | "ui-sans-serif" => "Segoe UI",
                "ui-serif" => "Times New Roman",
                "ui-monospace" => "Consolas",
                "" => style.font_family.as_str(),
                _ => name.as_str(),
            };
            style.font_family = mapped.to_string();
        }
        "font-weight" => {
            let w = match lower.as_str() {
                "normal" => Some(400u16),
                "bold" => Some(700),
                "bolder" => {
                    let p = parent.font_weight;
                    Some(if p < 350 { 400 } else if p < 550 { 700 } else { 900 })
                }
                "lighter" => {
                    let p = parent.font_weight;
                    Some(if p > 750 { 700 } else if p > 550 { 400 } else { 100 })
                }
                _ => lower.parse::<u16>().ok(),
            };
            if let Some(w) = w {
                style.font_weight = w.clamp(1, 1000);
            }
        }
        "font-style" => {
            style.font_style = match lower.as_str() {
                "italic" | "oblique" => FontStyleKind::Italic,
                _ => FontStyleKind::Normal,
            };
        }
        "line-height" => {
            if let Some(lh) = parse_line_height_value(v, fs, root) {
                style.line_height = lh;
            }
        }
        "letter-spacing" => {
            if lower == "normal" { style.letter_spacing = 0.0; }
            else if let Some(px) = parse_length_token(v, fs, root, None) { style.letter_spacing = px; }
        }
        "word-spacing" => {
            if lower == "normal" { style.word_spacing = 0.0; }
            else if let Some(px) = parse_length_token(v, fs, root, None) { style.word_spacing = px; }
        }
        "text-align" => {
            style.text_align = match lower.as_str() {
                "center" => TextAlign::Center,
                "right" | "end" => TextAlign::Right,
                "justify" => TextAlign::Justify,
                _ => TextAlign::Left,
            };
        }
        "text-decoration" | "text-decoration-line" => {
            let mut d = TextDecoration::default();
            let mut any = false;
            for t in split_space_top(&lower) {
                match t.as_str() {
                    "underline" => { d.underline = true; any = true; }
                    "line-through" => { d.line_through = true; any = true; }
                    "overline" => { d.overline = true; any = true; }
                    "none" => { any = true; }
                    _ => {}
                }
            }
            if any { style.text_decoration = d; }
        }
        "text-transform" => {
            style.text_transform = match lower.as_str() {
                "uppercase" => TextTransform::Uppercase,
                "lowercase" => TextTransform::Lowercase,
                "capitalize" => TextTransform::Capitalize,
                _ => TextTransform::None,
            };
        }
        "white-space" => {
            style.white_space = match lower.as_str() {
                "nowrap" => WhiteSpace::Nowrap,
                "pre" => WhiteSpace::Pre,
                "pre-wrap" | "break-spaces" => WhiteSpace::PreWrap,
                "pre-line" => WhiteSpace::PreLine,
                _ => WhiteSpace::Normal,
            };
        }
        "vertical-align" => {
            style.vertical_align = match lower.as_str() {
                "top" | "text-top" => VerticalAlign::Top,
                "middle" => VerticalAlign::Middle,
                "bottom" | "text-bottom" => VerticalAlign::Bottom,
                "sub" => VerticalAlign::Sub,
                "super" => VerticalAlign::Super,
                "baseline" => VerticalAlign::Baseline,
                _ => parse_length_token(&lower, fs, root, None)
                    .map(VerticalAlign::Length)
                    .unwrap_or(VerticalAlign::Baseline),
            };
        }
        "direction" => {
            style.direction = if lower == "rtl" { Direction::Rtl } else { Direction::Ltr };
        }
        "width" => {
            if let Some(s) = parse_size(v, fs, root, ctx, true) { style.width = s; }
        }
        "height" => {
            if let Some(s) = parse_size(v, fs, root, ctx, true) { style.height = s; }
        }
        "min-width" => {
            if let Some(s) = parse_size(v, fs, root, ctx, false) { style.min_width = s; }
        }
        "max-width" => {
            if let Some(s) = parse_size(v, fs, root, ctx, false) { style.max_width = s; }
        }
        "min-height" => {
            if let Some(s) = parse_size(v, fs, root, ctx, false) { style.min_height = s; }
        }
        "max-height" => {
            if let Some(s) = parse_size(v, fs, root, ctx, false) { style.max_height = s; }
        }
        "margin-top" => { if let Some(s) = parse_size(v, fs, root, ctx, true) { style.margin[0] = s; } }
        "margin-right" => { if let Some(s) = parse_size(v, fs, root, ctx, true) { style.margin[1] = s; } }
        "margin-bottom" => { if let Some(s) = parse_size(v, fs, root, ctx, true) { style.margin[2] = s; } }
        "margin-left" => { if let Some(s) = parse_size(v, fs, root, ctx, true) { style.margin[3] = s; } }
        "padding-top" => { if let Some(s) = parse_size(v, fs, root, ctx, false) { style.padding[0] = s; } }
        "padding-right" => { if let Some(s) = parse_size(v, fs, root, ctx, false) { style.padding[1] = s; } }
        "padding-bottom" => { if let Some(s) = parse_size(v, fs, root, ctx, false) { style.padding[2] = s; } }
        "padding-left" => { if let Some(s) = parse_size(v, fs, root, ctx, false) { style.padding[3] = s; } }
        "top" => { if let Some(s) = parse_size(v, fs, root, ctx, true) { style.top = s; } }
        "right" => { if let Some(s) = parse_size(v, fs, root, ctx, true) { style.right = s; } }
        "bottom" => { if let Some(s) = parse_size(v, fs, root, ctx, true) { style.bottom = s; } }
        "left" => { if let Some(s) = parse_size(v, fs, root, ctx, true) { style.left = s; } }
        "border-top-width" | "border-right-width" | "border-bottom-width" | "border-left-width" => {
            let idx = border_index(prop);
            if let Some(w) = parse_border_width_token(v, fs, root, ctx) {
                style.border[idx].width = w.max(0.0);
            }
        }
        "border-top-style" | "border-right-style" | "border-bottom-style" | "border-left-style" => {
            let idx = border_index(prop);
            style.border[idx].style = parse_border_style(v);
        }
        "border-top-color" | "border-right-color" | "border-bottom-color" | "border-left-color" => {
            let idx = border_index(prop);
            if lower == "currentcolor" || lower == "inherit" {
                style.border[idx].color = None;
            } else if let Some(c) = parse_color(v) {
                style.border[idx].color = Some(c);
            }
        }
        "border-top-left-radius" | "border-top-right-radius" | "border-bottom-right-radius" | "border-bottom-left-radius" => {
            let idx = match prop {
                "border-top-left-radius" => 0,
                "border-top-right-radius" => 1,
                "border-bottom-right-radius" => 2,
                _ => 3,
            };
            if let Some(p) = lower.strip_suffix('%') {
                if let Ok(n) = p.trim().parse::<f32>() {
                    style.border_radius_pct[idx] = n;
                    style.border_radius[idx] = 0.0;
                }
            } else if let Some(px) = parse_length_token(v, fs, root, None) {
                style.border_radius[idx] = px.max(0.0);
                style.border_radius_pct[idx] = 0.0;
            }
        }
        "box-sizing" => {
            style.box_sizing = if lower == "border-box" { BoxSizing::BorderBox } else { BoxSizing::ContentBox };
        }
        "overflow" | "overflow-x" | "overflow-y" => {
            let clipped = matches!(lower.as_str(), "hidden" | "clip" | "scroll" | "auto");
            if clipped { style.overflow_hidden = true; }
            else if lower == "visible" { style.overflow_hidden = false; }
        }
        "opacity" => {
            if let Ok(n) = lower.trim_end_matches('%').parse::<f32>() {
                let val = if lower.ends_with('%') { n / 100.0 } else { n };
                style.opacity = val.clamp(0.0, 1.0);
            }
        }
        "visibility" => {
            style.visibility = match lower.as_str() {
                "hidden" => Visibility::Hidden,
                "collapse" => Visibility::Collapse,
                _ => Visibility::Visible,
            };
        }
        "flex-direction" => {
            style.flex_direction = match lower.as_str() {
                "row-reverse" => FlexDirection::RowReverse,
                "column" => FlexDirection::Column,
                "column-reverse" => FlexDirection::ColumnReverse,
                _ => FlexDirection::Row,
            };
        }
        "flex-wrap" => {
            style.flex_wrap = match lower.as_str() {
                "wrap" => FlexWrap::Wrap,
                "wrap-reverse" => FlexWrap::WrapReverse,
                _ => FlexWrap::NoWrap,
            };
        }
        "justify-content" => {
            style.justify_content = match lower.as_str() {
                "flex-end" | "end" | "right" => JustifyContent::FlexEnd,
                "center" => JustifyContent::Center,
                "space-between" => JustifyContent::SpaceBetween,
                "space-around" => JustifyContent::SpaceAround,
                "space-evenly" => JustifyContent::SpaceEvenly,
                _ => JustifyContent::FlexStart,
            };
        }
        "align-items" => {
            style.align_items = match lower.as_str() {
                "flex-start" | "start" => AlignItems::FlexStart,
                "flex-end" | "end" => AlignItems::FlexEnd,
                "center" => AlignItems::Center,
                "baseline" => AlignItems::Baseline,
                _ => AlignItems::Stretch,
            };
        }
        "align-self" => {
            style.align_self = match lower.as_str() {
                "stretch" => AlignSelf::Stretch,
                "flex-start" | "start" => AlignSelf::FlexStart,
                "flex-end" | "end" => AlignSelf::FlexEnd,
                "center" => AlignSelf::Center,
                "baseline" => AlignSelf::Baseline,
                _ => AlignSelf::Auto,
            };
        }
        "align-content" => {
            style.align_content = match lower.as_str() {
                "flex-start" | "start" => AlignContent::FlexStart,
                "flex-end" | "end" => AlignContent::FlexEnd,
                "center" => AlignContent::Center,
                "space-between" => AlignContent::SpaceBetween,
                "space-around" => AlignContent::SpaceAround,
                "space-evenly" => AlignContent::SpaceEvenly,
                _ => AlignContent::Stretch,
            };
        }
        "flex-grow" => {
            if let Ok(n) = lower.parse::<f32>() { style.flex_grow = n.max(0.0); }
        }
        "flex-shrink" => {
            if let Ok(n) = lower.parse::<f32>() { style.flex_shrink = n.max(0.0); }
        }
        "flex-basis" => {
            if let Some(s) = parse_size(v, fs, root, ctx, true) { style.flex_basis = s; }
        }
        "order" => {
            if let Ok(n) = lower.parse::<i32>() { style.order = n; }
        }
        "row-gap" | "grid-row-gap" => {
            if let Some(px) = parse_length_token(v, fs, root, Some((ctx.width, ctx.height))) { style.row_gap = px.max(0.0); }
            else if lower == "normal" { style.row_gap = 0.0; }
        }
        "column-gap" | "grid-column-gap" => {
            if let Some(px) = parse_length_token(v, fs, root, Some((ctx.width, ctx.height))) { style.column_gap = px.max(0.0); }
            else if lower == "normal" { style.column_gap = 0.0; }
        }
        "grid-template-columns" => {
            if let Some(t) = parse_grid_tracks(v, fs, root, ctx) { style.grid_template_columns = t; }
        }
        "grid-template-rows" => {
            if let Some(t) = parse_grid_tracks(v, fs, root, ctx) { style.grid_template_rows = t; }
        }
        "grid-auto-columns" => {
            if let Some(t) = parse_grid_tracks(v, fs, root, ctx) { style.grid_auto_columns = t; }
        }
        "grid-auto-rows" => {
            if let Some(t) = parse_grid_tracks(v, fs, root, ctx) { style.grid_auto_rows = t; }
        }
        "grid-auto-flow" => {
            let tokens: Vec<String> = split_space_top(&lower).into_iter().map(|t| t.to_ascii_lowercase()).collect();
            let dense = tokens.iter().any(|t| t == "dense");
            let column = tokens.iter().any(|t| t == "column");
            style.grid_auto_flow = match (column, dense) {
                (false, false) => GridAutoFlow::Row,
                (true, false) => GridAutoFlow::Column,
                (false, true) => GridAutoFlow::RowDense,
                (true, true) => GridAutoFlow::ColumnDense,
            };
        }
        "grid-column" | "grid-row" => {
            let parts = split_top_level(v, '/');
            let start_raw = parts.first().cloned().unwrap_or_else(|| "auto".into());
            let end_raw = parts.get(1).cloned().unwrap_or_default();
            let placement = parse_grid_line_pair(&start_raw, &end_raw, if prop == "grid-column" { style.grid_column } else { style.grid_row });
            if prop == "grid-column" { style.grid_column = placement; } else { style.grid_row = placement; }
        }
        "grid-column-start" | "grid-column-end" | "grid-row-start" | "grid-row-end" => {
            let current = if prop.starts_with("grid-column") { style.grid_column } else { style.grid_row };
            let newp = parse_grid_line_longhand(prop, v, current);
            if prop.starts_with("grid-column") { style.grid_column = newp; } else { style.grid_row = newp; }
        }
        "justify-items" => {
            style.justify_items = parse_grid_align(v);
        }
        "justify-self" => {
            style.justify_self = parse_grid_align(v);
        }
        "transform" => {
            style.transform_ops = parse_transform(v, fs, root, ctx);
        }
        "transform-origin" => {
            let pos = parse_bg_position(v, fs, root);
            let to_size = |p: BackgroundPosition| match p { BackgroundPosition::Pct(v) => Size::Pct(v), BackgroundPosition::Px(v) => Size::Px(v) };
            let parts = split_space_top(v);
            if parts.len() == 1 {
                let l = parts[0].to_ascii_lowercase();
                if l == "top" || l == "bottom" {
                    style.transform_origin = [Size::Pct(50.0), to_size(pos[1])];
                } else {
                    style.transform_origin = [to_size(pos[0]), Size::Pct(50.0)];
                }
            } else {
                style.transform_origin = [to_size(pos[0]), to_size(pos[1])];
            }
        }
        "clip-path" => {
            style.clip_path = parse_clip_path(v, fs, root);
        }
        "list-style-type" => {
            style.list_style_type = match lower.as_str() {
                "circle" => ListStyleType::Circle,
                "square" => ListStyleType::Square,
                "decimal" => ListStyleType::Decimal,
                "decimal-leading-zero" => ListStyleType::DecimalLeadingZero,
                "lower-alpha" | "lower-latin" => ListStyleType::LowerAlpha,
                "upper-alpha" | "upper-latin" => ListStyleType::UpperAlpha,
                "lower-roman" => ListStyleType::LowerRoman,
                "upper-roman" => ListStyleType::UpperRoman,
                "none" => ListStyleType::None,
                _ => ListStyleType::Disc,
            };
        }
        "list-style-position" => {
            style.list_style_position = if lower == "inside" { ListStylePosition::Inside } else { ListStylePosition::Outside };
        }
        "border-collapse" => {
            style.border_collapse = if lower == "collapse" { BorderCollapse::Collapse } else { BorderCollapse::Separate };
        }
        "border-spacing" => {
            let parts = split_space_top(v);
            let a = parts.first().and_then(|p| parse_length_token(p, fs, root, None)).unwrap_or(2.0);
            let b = parts.get(1).and_then(|p| parse_length_token(p, fs, root, None)).unwrap_or(a);
            style.border_spacing = [a.max(0.0), b.max(0.0)];
        }
        "overflow-wrap" | "word-wrap" | "word-break" => {
            style.word_wrap = matches!(lower.as_str(), "break-word" | "break-all" | "anywhere");
        }
        "z-index" => {
            if let Ok(n) = lower.parse::<i32>() { style.z_index = n; }
        }
        _ => {}
    }
}

fn border_index(prop: &str) -> usize {
    if prop.contains("-top-") { 0 }
    else if prop.contains("-right-") { 1 }
    else if prop.contains("-bottom-") { 2 }
    else { 3 }
}

fn is_inherited_property(prop: &str) -> bool {
    matches!(prop,
        "color" | "font-family" | "font-size" | "font-weight" | "font-style" | "line-height"
        | "letter-spacing" | "word-spacing" | "text-align" | "text-transform" | "white-space"
        | "direction" | "list-style-type" | "list-style-position" | "visibility"
        | "border-collapse" | "border-spacing")
}

fn apply_inherit(style: &mut ComputedStyle, prop: &str, parent: &ComputedStyle) {
    match prop {
        "color" => style.color = parent.color,
        "font-family" => style.font_family = parent.font_family.clone(),
        "font-size" => style.font_size = parent.font_size,
        "font-weight" => style.font_weight = parent.font_weight,
        "font-style" => style.font_style = parent.font_style,
        "line-height" => style.line_height = parent.line_height,
        "letter-spacing" => style.letter_spacing = parent.letter_spacing,
        "word-spacing" => style.word_spacing = parent.word_spacing,
        "text-align" => style.text_align = parent.text_align,
        "text-transform" => style.text_transform = parent.text_transform,
        "white-space" => style.white_space = parent.white_space,
        "direction" => style.direction = parent.direction,
        "visibility" => style.visibility = parent.visibility,
        "list-style-type" => style.list_style_type = parent.list_style_type,
        "list-style-position" => style.list_style_position = parent.list_style_position,
        "border-collapse" => style.border_collapse = parent.border_collapse,
        "border-spacing" => style.border_spacing = parent.border_spacing,
        _ => {}
    }
}

fn initial_value_string(prop: &str, initial: &ComputedStyle) -> String {
    match prop {
        "display" => "inline".into(),
        "position" => "static".into(),
        "float" => "none".into(),
        "color" => "black".into(),
        "background-color" => "transparent".into(),
        "background-image" => "none".into(),
        "background-size" => "auto".into(),
        "background-repeat" => "repeat".into(),
        "background-position" => "0% 0%".into(),
        "grid-template-columns" | "grid-template-rows" | "grid-auto-columns" | "grid-auto-rows" => "none".into(),
        "grid-auto-flow" => "row".into(),
        "grid-column" | "grid-row" | "grid-column-start" | "grid-column-end" | "grid-row-start" | "grid-row-end" => "auto".into(),
        "justify-items" | "justify-self" => "stretch".into(),
        "transform" => "none".into(),
        "transform-origin" => "50% 50%".into(),
        "clip-path" => "none".into(),
        "font-family" => initial.font_family.clone(),
        "font-size" => "medium".into(),
        "font-weight" => "normal".into(),
        "font-style" => "normal".into(),
        "line-height" => "normal".into(),
        "letter-spacing" | "word-spacing" => "normal".into(),
        "text-align" => "left".into(),
        "text-decoration" | "text-decoration-line" => "none".into(),
        "text-transform" => "none".into(),
        "white-space" => "normal".into(),
        "vertical-align" => "baseline".into(),
        "direction" => "ltr".into(),
        "width" | "height" | "min-width" | "max-width" | "min-height" | "max-height" => "auto".into(),
        "margin-top" | "margin-right" | "margin-bottom" | "margin-left" => "0".into(),
        "padding-top" | "padding-right" | "padding-bottom" | "padding-left" => "0".into(),
        "top" | "right" | "bottom" | "left" => "auto".into(),
        p if p.starts_with("border-") && p.ends_with("-width") => "medium".into(),
        p if p.starts_with("border-") && p.ends_with("-style") => "none".into(),
        p if p.starts_with("border-") && p.ends_with("-color") => "currentcolor".into(),
        p if p.starts_with("border-") && p.ends_with("-radius") => "0".into(),
        "box-sizing" => "content-box".into(),
        "overflow" | "overflow-x" | "overflow-y" => "visible".into(),
        "opacity" => "1".into(),
        "visibility" => "visible".into(),
        "flex-direction" => "row".into(),
        "flex-wrap" => "nowrap".into(),
        "justify-content" => "flex-start".into(),
        "align-items" => "stretch".into(),
        "align-self" => "auto".into(),
        "align-content" => "stretch".into(),
        "flex-grow" => "0".into(),
        "flex-shrink" => "1".into(),
        "flex-basis" => "auto".into(),
        "order" => "0".into(),
        "row-gap" | "column-gap" => "0".into(),
        "list-style-type" => "disc".into(),
        "list-style-position" => "outside".into(),
        "border-collapse" => "separate".into(),
        "border-spacing" => "2px".into(),
        "overflow-wrap" | "word-wrap" | "word-break" => "normal".into(),
        "z-index" => "auto".into(),
        _ => String::new(),
    }
}

// CSS `:lang()` placeholder: our Pseudo enum has no Lang variant; treat it as
// never matching through `Never` during parsing. (The AlwaysTrue variant is
// used by a few benign pseudo-classes that cannot be evaluated statically.)

// ---------------------------------------------------------------------------
// UA stylesheet and presentational hints
// ---------------------------------------------------------------------------

fn ua_declarations(dom: &Dom, id: usize) -> Vec<(String, String)> {
    let Some(el) = dom.element(id) else { return Vec::new() };
    let tag = el.tag.as_str();
    let mut out: Vec<(String, String)> = Vec::new();
    let push = |out: &mut Vec<(String, String)>, k: &str, v: &str| out.push((k.to_string(), v.to_string()));
    let block_tags = matches!(tag,
        "html" | "body" | "address" | "article" | "aside" | "div" | "dl" | "dt" | "dd"
        | "fieldset" | "figcaption" | "figure" | "footer" | "form" | "h1" | "h2" | "h3" | "h4"
        | "h5" | "h6" | "header" | "hgroup" | "hr" | "main" | "menu" | "nav" | "ol" | "p"
        | "pre" | "section" | "ul" | "blockquote" | "center");
    if block_tags { push(&mut out, "display", "block"); }
    if matches!(tag, "head" | "title" | "meta" | "style" | "script" | "link" | "base" | "noscript" | "template") {
        push(&mut out, "display", "none");
    }
    if el.attr("hidden").is_some() {
        push(&mut out, "display", "none");
    }
    match tag {
        "body" => { push(&mut out, "margin", "8px"); }
        "h1" => { push(&mut out, "font-size", "2em"); push(&mut out, "font-weight", "bold"); push(&mut out, "margin", "0.67em 0"); }
        "h2" => { push(&mut out, "font-size", "1.5em"); push(&mut out, "font-weight", "bold"); push(&mut out, "margin", "0.83em 0"); }
        "h3" => { push(&mut out, "font-size", "1.17em"); push(&mut out, "font-weight", "bold"); push(&mut out, "margin", "1em 0"); }
        "h4" => { push(&mut out, "font-size", "1em"); push(&mut out, "font-weight", "bold"); push(&mut out, "margin", "1.33em 0"); }
        "h5" => { push(&mut out, "font-size", "0.83em"); push(&mut out, "font-weight", "bold"); push(&mut out, "margin", "1.67em 0"); }
        "h6" => { push(&mut out, "font-size", "0.67em"); push(&mut out, "font-weight", "bold"); push(&mut out, "margin", "2.33em 0"); }
        "p" => { push(&mut out, "margin", "1em 0"); }
        "blockquote" => { push(&mut out, "margin", "1em 40px"); }
        "figure" => { push(&mut out, "margin", "1em 40px"); }
        "pre" => { push(&mut out, "font-family", "monospace"); push(&mut out, "font-size", "13px"); push(&mut out, "white-space", "pre"); push(&mut out, "margin", "1em 0"); }
        "code" | "kbd" | "samp" | "tt" => { push(&mut out, "font-family", "monospace"); }
        "b" | "strong" => { push(&mut out, "font-weight", "bold"); }
        "i" | "em" | "cite" | "dfn" | "var" => { push(&mut out, "font-style", "italic"); }
        "u" | "ins" => { push(&mut out, "text-decoration", "underline"); }
        "s" | "strike" | "del" => { push(&mut out, "text-decoration", "line-through"); }
        "small" => { push(&mut out, "font-size", "smaller"); }
        "big" => { push(&mut out, "font-size", "larger"); }
        "sub" => { push(&mut out, "vertical-align", "sub"); push(&mut out, "font-size", "smaller"); }
        "sup" => { push(&mut out, "vertical-align", "super"); push(&mut out, "font-size", "smaller"); }
        "a" => { push(&mut out, "color", "#0000ee"); push(&mut out, "text-decoration", "underline"); }
        "ul" | "menu" => { push(&mut out, "margin", "1em 0"); push(&mut out, "padding-left", "40px"); push(&mut out, "list-style-type", "disc"); }
        "ol" => { push(&mut out, "margin", "1em 0"); push(&mut out, "padding-left", "40px"); push(&mut out, "list-style-type", "decimal"); }
        "li" => { push(&mut out, "display", "list-item"); }
        "dd" => { push(&mut out, "margin-left", "40px"); }
        "dl" => { push(&mut out, "margin", "1em 0"); }
        "hr" => {
            push(&mut out, "margin", "0.5em auto");
            push(&mut out, "border-top-width", "1px");
            push(&mut out, "border-top-style", "solid");
            push(&mut out, "border-top-color", "gray");
            push(&mut out, "height", "0");
            push(&mut out, "overflow", "hidden");
        }
        "table" => {
            push(&mut out, "display", "table");
            push(&mut out, "border-collapse", "separate");
            push(&mut out, "border-spacing", "2px");
        }
        "thead" => { push(&mut out, "display", "table-header-group"); }
        "tbody" => { push(&mut out, "display", "table-row-group"); }
        "tfoot" => { push(&mut out, "display", "table-footer-group"); }
        "tr" => { push(&mut out, "display", "table-row"); }
        "td" => { push(&mut out, "display", "table-cell"); push(&mut out, "padding", "1px"); }
        "th" => { push(&mut out, "display", "table-cell"); push(&mut out, "padding", "1px"); push(&mut out, "font-weight", "bold"); push(&mut out, "text-align", "center"); }
        "caption" => { push(&mut out, "display", "table-caption"); push(&mut out, "text-align", "center"); }
        "col" => { push(&mut out, "display", "table-column"); }
        "colgroup" => { push(&mut out, "display", "table-column-group"); }
        "center" => { push(&mut out, "text-align", "center"); }
        "img" => { push(&mut out, "display", "inline"); }
        "input" | "button" | "select" | "textarea" => { push(&mut out, "display", "inline-block"); }
        "font" => { /* handled through attributes below */ }
        _ => {}
    }

    // Presentational HTML attributes (low specificity hints).
    if let Some(v) = el.attr("bgcolor") {
        if !v.trim().is_empty() {
            push(&mut out, "background-color", v);
        }
    }
    if tag == "body" {
        if let Some(v) = el.attr("text") { push(&mut out, "color", v); }
        if let Some(v) = el.attr("link") { /* default link color, per-anchor a rules still apply */ }
        if let Some(v) = el.attr("background") { push(&mut out, "background-image", &format!("url({v})")); }
    }
    if let Some(v) = el.attr("align") {
        let l = v.trim().to_ascii_lowercase();
        if matches!(l.as_str(), "left" | "center" | "right") {
            match tag {
                "img" => {
                    if l == "left" { push(&mut out, "float", "left"); }
                    else if l == "right" { push(&mut out, "float", "right"); }
                    else { /* align center on img is not text-align */ }
                }
                "table" => {
                    // Table align controls table position; approximate with margin auto.
                    if l == "center" { push(&mut out, "margin-left", "auto"); push(&mut out, "margin-right", "auto"); }
                    else if l == "left" { push(&mut out, "float", "left"); }
                    else if l == "right" { push(&mut out, "float", "right"); }
                }
                _ => {
                    push(&mut out, "text-align", &l);
                }
            }
        }
    }
    if let Some(v) = el.attr("valign") {
        let l = v.trim().to_ascii_lowercase();
        if matches!(l.as_str(), "top" | "middle" | "bottom" | "baseline") {
            let mapped = if l == "middle" { "middle" } else { &l };
            push(&mut out, "vertical-align", mapped);
        }
    }
    if matches!(tag, "table" | "td" | "th" | "tr" | "img" | "hr" | "col" | "colgroup") {
        if let Some(w) = el.attr("width") {
            let w = w.trim();
            if !w.is_empty() {
                if let Ok(n) = w.parse::<f32>() {
                    push(&mut out, "width", &format!("{n}px"));
                } else if w.ends_with('%') || w.to_ascii_lowercase().ends_with("px") {
                    push(&mut out, "width", w);
                }
            }
        }
        if let Some(h) = el.attr("height") {
            let h = h.trim();
            if !h.is_empty() {
                if let Ok(n) = h.parse::<f32>() {
                    push(&mut out, "height", &format!("{n}px"));
                } else if h.ends_with('%') || h.to_ascii_lowercase().ends_with("px") {
                    push(&mut out, "height", h);
                }
            }
        }
    }
    if tag == "table" || tag == "td" || tag == "th" || tag == "img" {
        if let Some(b) = el.attr("border") {
            let b = b.trim();
            if !b.is_empty() && b != "0" {
                let n: f32 = b.parse().unwrap_or(1.0);
                for side in ["top", "right", "bottom", "left"] {
                    push(&mut out, &format!("border-{side}-width"), &format!("{}px", n.max(1.0)));
                    push(&mut out, &format!("border-{side}-style"), "solid");
                    push(&mut out, &format!("border-{side}-color"), "#808080");
                }
            }
        }
    }
    if matches!(tag, "td" | "th") {
        if el.attr("nowrap").is_some() {
            push(&mut out, "white-space", "nowrap");
        }
        if let Some(bg) = el.attr("background") {
            push(&mut out, "background-image", &format!("url({bg})"));
        }
    }
    if tag == "font" {
        if let Some(c) = el.attr("color") { push(&mut out, "color", c); }
        if let Some(f) = el.attr("face") { push(&mut out, "font-family", f); }
        if let Some(sz) = el.attr("size") {
            let size = sz.trim();
            let px = match size {
                "1" => Some(10.0), "2" => Some(13.0), "3" => Some(16.0), "4" => Some(18.0),
                "5" => Some(24.0), "6" => Some(32.0), "7" => Some(48.0),
                _ => None,
            };
            if let Some(px) = px { push(&mut out, "font-size", &format!("{px}px")); }
        }
    }
    if tag == "ol" {
        if let Some(t) = el.attr("type") {
            let ty = match t.trim() {
                "a" => "lower-alpha", "A" => "upper-alpha", "i" => "lower-roman", "I" => "upper-roman",
                _ => "decimal",
            };
            push(&mut out, "list-style-type", ty);
        }
    }
    if tag == "ul" {
        if let Some(t) = el.attr("type") {
            let ty = match t.trim() {
                "circle" => "circle", "square" => "square", _ => "disc",
            };
            push(&mut out, "list-style-type", ty);
        }
    }
    if matches!(tag, "td" | "th" | "table") {
        if let Some(w) = el.attr("width") {
            // width handled above
            let _ = w;
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Computed style resolution
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Candidate {
    important: bool,
    origin: u8, // 0 = UA/presentational, 1 = author rule, 2 = inline style
    specificity: u32,
    order: u32,
    prop: String,
    value: String,
}

fn specificity_key(spec: (u16, u16, u16)) -> u32 {
    ((spec.0 as u32) << 20) | ((spec.1 as u32) << 10) | (spec.2 as u32)
}

fn compute_one(
    dom: &Dom,
    id: usize,
    parent_style: &ComputedStyle,
    sheet: &Stylesheet,
    media: &MediaContext,
    rule_counter: &mut u32,
) -> ComputedStyle {
    let mut candidates: Vec<Candidate> = Vec::new();
    // UA and presentational hints.
    for (prop, value) in ua_declarations(dom, id) {
        candidates.push(Candidate {
            important: false,
            origin: 0,
            specificity: 0,
            order: 0,
            prop,
            value,
        });
    }
    // Author stylesheet rules.
    for rule in &sheet.rules {
        if !rule.media.iter().all(|m| media_matches(m, media)) {
            continue;
        }
        let mut matched_spec: Option<(u16, u16, u16)> = None;
        for sel in &rule.selectors {
            if selector_matches(sel, dom, id) {
                matched_spec = Some(match matched_spec {
                    Some(cur) if cur.0 * 1000 + cur.1 * 100 + cur.2 >= sel.specificity.0 * 1000 + sel.specificity.1 * 100 + sel.specificity.2 => cur,
                    _ => sel.specificity,
                });
            }
        }
        if let Some(spec) = matched_spec {
            let spec_key = specificity_key(spec);
            for decl in &rule.declarations {
                candidates.push(Candidate {
                    important: decl.important,
                    origin: 1,
                    specificity: spec_key,
                    order: *rule_counter,
                    prop: decl.prop.clone(),
                    value: decl.value.clone(),
                });
                *rule_counter += 1;
            }
        }
    }
    // Inline style attribute.
    if let Some(el) = dom.element(id) {
        if let Some(style_attr) = el.attr("style") {
            let decls = parse_declarations(style_attr);
            for decl in decls {
                candidates.push(Candidate {
                    important: decl.important,
                    origin: 2,
                    specificity: 0,
                    order: *rule_counter,
                    prop: decl.prop,
                    value: decl.value,
                });
                *rule_counter += 1;
            }
        }
    }

    // Sort ascending so later candidates overwrite earlier ones.
    candidates.sort_by_key(|c| (c.important as u8, c.origin, c.specificity, c.order));

    // Custom properties (cascade + inheritance).
    let mut vars = parent_style.vars.clone();
    for c in &candidates {
        if c.prop.starts_with("--") {
            vars.insert(c.prop.clone(), c.value.clone());
        }
    }
    // Resolve var() references inside custom properties themselves.
    let mut resolved_vars = HashMap::new();
    for (k, v) in &vars {
        resolved_vars.insert(k.clone(), resolve_vars(v, &vars, 0));
    }

    // Build specified longhand map.
    let mut declared: HashMap<String, String> = HashMap::new();
    for c in &candidates {
        let resolved = resolve_vars(&c.value, &resolved_vars, 0);
        for (prop, value) in expand_declaration(&c.prop, &resolved) {
            declared.insert(prop, value);
        }
    }

    let mut style = ComputedStyle::inherited_from(parent_style);
    style.vars = resolved_vars;

    // Resolve font-size first (em/% in other properties depend on it).
    let parent_fs = parent_style.font_size;
    let root_fs = media.root_font_size;
    if let Some(fs_val) = declared.get("font-size") {
        if let Some(fs) = parse_font_size_value(fs_val, parent_fs, root_fs, media) {
            style.font_size = fs.max(0.0);
        }
    } else {
        style.font_size = parent_fs;
    }
    // Apply every longhand property. Skip font-size (already handled).
    for (prop, value) in &declared {
        if prop == "font-size" { continue; }
        apply_property(&mut style, prop, value, parent_style, media);
    }
    // A font shorthand's `line-height` value is applied by apply_property with
    // the updated font size. Good.

    // CSS text-decoration propagates from ancestor elements to inline content
    // in browsers; layout handles that using the ancestor style's decoration.
    style
}

pub fn compute_all_styles(dom: &Dom, sheet: &Stylesheet, media: &MediaContext) -> HashMap<usize, ComputedStyle> {
    let mut out: HashMap<usize, ComputedStyle> = HashMap::new();
    let initial = ComputedStyle::initial();
    let mut rule_counter: u32 = 0;
    fn walk(
        dom: &Dom,
        id: usize,
        parent_style: &ComputedStyle,
        root_fs: f32,
        sheet: &Stylesheet,
        media: &MediaContext,
        out: &mut HashMap<usize, ComputedStyle>,
        rule_counter: &mut u32,
    ) {
        if let NodeKind::Element(el) = &dom.nodes[id].kind {
            let eff_media = MediaContext { root_font_size: root_fs, ..media.clone() };
            let style = compute_one(dom, id, parent_style, sheet, &eff_media, rule_counter);
            let child_root = if el.tag == "html" { style.font_size } else { root_fs };
            out.insert(id, style.clone());
            for &c in &dom.nodes[id].children {
                walk(dom, c, &style, child_root, sheet, media, out, rule_counter);
            }
        } else {
            for &c in &dom.nodes[id].children {
                walk(dom, c, parent_style, root_fs, sheet, media, out, rule_counter);
            }
        }
    }
    walk(dom, dom.document, &initial, media.root_font_size, sheet, media, &mut out, &mut rule_counter);
    out
}
