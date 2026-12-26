//! Inline `style` attribute parsing/normalisation matching sanitize-html's
//! `parseStyleAttributes` behavior.

#[derive(Clone, Debug)]
pub struct Declaration {
    pub prop: String,
    pub value: String,
    pub important: bool,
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
        let prop = if prop_raw.starts_with("--") {
            prop_raw.to_string()
        } else {
            if !prop_raw.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
                return Err(());
            }
            // postcss/sanitize-html preserves the original property casing.
            prop_raw.to_string()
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
