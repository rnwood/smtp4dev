//! Async HTTP transport for the shared GPUI frontend. Native calls use ureq
//! from GPUI's background executor; the WebAssembly target uses browser fetch.
use serde::de::DeserializeOwned;
use serde_json::Value;

#[derive(Clone)]
pub struct Api {
    base: String,
    #[cfg(not(target_arch = "wasm32"))]
    agent: ureq::Agent,
}

pub type ApiResult<T> = Result<T, String>;

#[cfg(not(target_arch = "wasm32"))]
fn err_text(e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(code, resp) => {
            let text = resp.into_string().unwrap_or_default();
            format!("HTTP {code}: {text}")
        }
        ureq::Error::Transport(t) => t.to_string(),
    }
}

impl Api {
    pub fn new(base: impl Into<String>) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(5))
            .timeout(std::time::Duration::from_secs(60))
            .build();
        Self {
            base: base.into().trim_end_matches('/').to_string(),
            #[cfg(not(target_arch = "wasm32"))]
            agent,
        }
    }

    fn url(&self, path: &str) -> String {
        if path.starts_with("http://") || path.starts_with("https://") {
            path.to_string()
        } else {
            format!("{}/{}", self.base, path.trim_start_matches('/'))
        }
    }

    pub async fn get_json<T: DeserializeOwned>(&self, path: &str) -> ApiResult<T> {
        let bytes = self.request_bytes("GET", path, None, None).await?;
        serde_json::from_slice(&bytes).map_err(|e| e.to_string())
    }

    pub async fn get_value(&self, path: &str) -> ApiResult<Value> {
        self.get_json::<Value>(path)
            .await
    }

    pub async fn get_text(&self, path: &str) -> ApiResult<String> {
        let bytes = self.request_bytes("GET", path, None, None).await?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    pub async fn post_json(&self, path: &str, body: &Value) -> ApiResult<String> {
        let bytes = serde_json::to_vec(body).map_err(|e| e.to_string())?;
        self.post_bytes(path, "application/json", &bytes).await
    }

    pub async fn post_text(&self, path: &str, content_type: &str, body: &str) -> ApiResult<String> {
        self.post_bytes(path, content_type, body.as_bytes()).await
    }

    pub async fn post_bytes(&self, path: &str, content_type: &str, body: &[u8]) -> ApiResult<String> {
        let bytes = self.request_bytes("POST", path, Some(content_type), Some(body)).await?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    pub async fn put_bytes(&self, path: &str, content_type: &str, body: &[u8]) -> ApiResult<String> {
        let bytes = self.request_bytes("PUT", path, Some(content_type), Some(body)).await?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    pub async fn delete(&self, path: &str) -> ApiResult<String> {
        let bytes = self.request_bytes("DELETE", path, None, None).await?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    pub async fn post_empty(&self, path: &str) -> ApiResult<String> {
        let bytes = self.request_bytes("POST", path, None, None).await?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    pub async fn get_bytes(&self, path: &str) -> ApiResult<Vec<u8>> {
        self.request_bytes("GET", path, None, None).await
    }

    async fn request_bytes(
        &self,
        method: &str,
        path: &str,
        content_type: Option<&str>,
        body: Option<&[u8]>,
    ) -> ApiResult<Vec<u8>> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            use std::io::Read as _;
            let mut request = self.agent.request(method, &self.url(path));
            if let Some(content_type) = content_type {
                request = request.set("Content-Type", content_type);
            }
            let response = match body {
                Some(bytes) => request.send_bytes(bytes),
                None => request.call(),
            }
            .map_err(err_text)?;
            let mut bytes = Vec::new();
            response
                .into_reader()
                .take(32 * 1024 * 1024)
                .read_to_end(&mut bytes)
                .map_err(|e| e.to_string())?;
            Ok(bytes)
        }
        #[cfg(target_arch = "wasm32")]
        {
            use js_sys::Uint8Array;
            use wasm_bindgen::{JsCast as _, JsValue};
            use wasm_bindgen_futures::JsFuture;
            use web_sys::{Request, RequestInit};

            let window = web_sys::window().ok_or_else(|| "Browser window is unavailable".to_string())?;
            let init = RequestInit::new();
            init.set_method(method);
            if let Some(bytes) = body {
                let array = Uint8Array::from(bytes);
                init.set_body(array.as_ref());
            }
            let url = self.url(path);
            let request = Request::new_with_str_and_init(&url, &init)
                .map_err(|e| format!("Could not construct browser request: {}", js_error_text(e)))?;
            if let Some(content_type) = content_type {
                request.headers().set("Content-Type", content_type)
                    .map_err(|e| format!("Could not set request content type: {}", js_error_text(e)))?;
            }
            let response_value = JsFuture::from(window.fetch_with_request(&request))
                .await
                .map_err(|e| format!("Browser fetch failed: {}", js_error_text(e)))?;
            let response: web_sys::Response = response_value
                .dyn_into()
                .map_err(|e: JsValue| format!("Fetch did not return a Response: {}", js_error_text(e)))?;
            let buffer = JsFuture::from(
                response.array_buffer().map_err(|e| format!("Could not read response body: {}", js_error_text(e)))?
            )
            .await
            .map_err(|e| format!("Could not read response body: {}", js_error_text(e)))?;
            let bytes = Uint8Array::new(&buffer).to_vec();
            if !response.ok() {
                let text = String::from_utf8_lossy(&bytes);
                return Err(format!("HTTP {}: {text}", response.status()));
            }
            Ok(bytes)
        }
    }

    pub fn base_url(&self) -> &str {
        &self.base
    }
}

#[cfg(target_arch = "wasm32")]
fn js_error_text(value: wasm_bindgen::JsValue) -> String {
    value.as_string().unwrap_or_else(|| format!("{value:?}"))
}

/// Turn a MIME HTML body into readable native text. This is the fallback for
/// the native rich preview on systems where no embedded browser is available.
pub fn html_to_text(html: &str) -> String {
    let mut s = html.to_string();
    // Drop script/style/head contents.
    for tag in ["script", "style", "head"] {
        loop {
            let lower = s.to_ascii_lowercase();
            let Some(start) = lower.find(&format!("<{tag}")) else { break };
            let Some(rel_end) = lower[start..].find(&format!("</{tag}>")) else { break };
            let end = start + rel_end + tag.len() + 3;
            s.replace_range(start..end, "");
        }
    }
    let bytes = s.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    let mut in_tag = false;
    let mut tag = String::new();
    while i < bytes.len() {
        let c = bytes[i] as char;
        if c == '<' {
            in_tag = true;
            tag.clear();
        } else if c == '>' && in_tag {
            in_tag = false;
            let t = tag.trim().to_ascii_lowercase();
            let name = t.split(|ch: char| ch.is_whitespace() || ch == '/').next().unwrap_or("");
            if matches!(name, "br" | "p" | "div" | "li" | "tr" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "table" | "ul" | "ol" | "blockquote" | "hr") {
                if !out.ends_with('\n') { out.push('\n'); }
                if name == "p" || name.starts_with('h') || name == "tr" || name == "li" { out.push('\n'); }
            } else if name == "td" || name == "th" {
                out.push_str("  ");
            }
        } else if in_tag {
            tag.push(c);
        } else {
            out.push(c);
        }
        i += 1;
    }
    let decoded = decode_entities(&out);
    let mut lines: Vec<String> = decoded.lines().map(|l| l.trim().to_string()).collect();
    let mut collapsed: Vec<String> = Vec::new();
    let mut blank = 0;
    for l in lines.drain(..) {
        if l.is_empty() {
            blank += 1;
            if blank <= 1 { collapsed.push(String::new()); }
        } else {
            blank = 0;
            collapsed.push(l);
        }
    }
    collapsed.join("\n").trim().to_string()
}

pub fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '&' {
            out.push(c);
            continue;
        }
        let mut ent = String::new();
        let mut closed = false;
        while let Some(&n) = chars.peek() {
            if n == ';' {
                chars.next();
                closed = true;
                break;
            }
            if ent.len() > 12 || n == '&' || n.is_whitespace() { break; }
            ent.push(n);
            chars.next();
        }
        if closed {
            let replacement = match ent.as_str() {
                "nbsp" => Some(" "),
                "amp" => Some("&"),
                "lt" => Some("<"),
                "gt" => Some(">"),
                "quot" => Some("\""),
                "apos" | "#39" => Some("'"),
                "copy" => Some("©"),
                "reg" => Some("®"),
                "trade" => Some("™"),
                "hellip" => Some("…"),
                "mdash" => Some("—"),
                "ndash" => Some("–"),
                "rsquo" => Some("’"),
                "lsquo" => Some("‘"),
                "ldquo" => Some("“"),
                "rdquo" => Some("”"),
                "euro" => Some("€"),
                other => {
                    if let Some(num) = other.strip_prefix("#x").or_else(|| other.strip_prefix("#X")) {
                        u32::from_str_radix(num, 16).ok().and_then(char::from_u32).map(|c| Box::leak(c.to_string().into_boxed_str()) as &str)
                    } else if let Some(num) = other.strip_prefix('#') {
                        num.parse::<u32>().ok().and_then(char::from_u32).map(|c| Box::leak(c.to_string().into_boxed_str()) as &str)
                    } else { None }
                }
            };
            if let Some(r) = replacement { out.push_str(r); } else { out.push('&'); out.push_str(&ent); if closed { out.push(';'); } }
        } else {
            out.push('&');
            out.push_str(&ent);
        }
    }
    out
}

pub fn encode(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}
