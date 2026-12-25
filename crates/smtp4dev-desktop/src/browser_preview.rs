//! Real browser surface for the HTML message preview.
//!
//! The native desktop build embeds a platform webview (`wry`: WebView2 on
//! Windows, WKWebView on macOS, WebKitGTK on Linux) as a child window over the
//! GPUI preview pane. The browser/WASM build overlays a real browser `<iframe>`
//! (`srcdoc`) over the GPUI canvas. Both share the same prepared document from
//! `html_preview::HtmlDocument::to_preview_html`.

use gpui_fluent_ui::{App, Bounds, Pixels, Window};
use std::cell::Cell;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

#[derive(Clone)]
pub struct PreviewSpec {
    pub html: Arc<str>,
    pub content_key: u64,
    pub zoom: f32,
    pub forced_dark: bool,
}

impl PreviewSpec {
    pub fn new(html: Arc<str>, zoom: f32, forced_dark: bool) -> Self {
        let mut hasher = DefaultHasher::new();
        html.hash(&mut hasher);
        let content_key = hasher.finish();
        Self {
            html,
            content_key,
            zoom: zoom.clamp(0.25, 4.0),
            forced_dark,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectF {
    fn from_bounds(bounds: Bounds<Pixels>) -> Self {
        Self {
            x: f32::from(bounds.origin.x),
            y: f32::from(bounds.origin.y),
            w: f32::from(bounds.size.width),
            h: f32::from(bounds.size.height),
        }
    }

    pub(crate) fn intersect(self, other: Self) -> Self {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = (self.x + self.w).min(other.x + other.w);
        let y1 = (self.y + self.h).min(other.y + other.h);
        Self {
            x: x0,
            y: y0,
            w: (x1 - x0).max(0.0),
            h: (y1 - y0).max(0.0),
        }
    }

    pub(crate) fn is_visible(self) -> bool {
        self.w > 0.5 && self.h > 0.5
    }
}

thread_local! {
    static CLIP: Cell<Option<RectF>> = const { Cell::new(None) };
}

/// Record the visible bounds of the scrollable detail pane. The browser
/// surface is clipped to this rectangle (the native webview is hidden when it
/// scrolls out of view).
pub fn set_clip_bounds(bounds: Bounds<Pixels>) {
    CLIP.with(|clip| clip.set(Some(RectF::from_bounds(bounds))));
}

/// True when a real browser surface can be used for this window. Headless
/// GPUI windows (the native screenshot/capture harness) have no native window
/// handle, so HTML preview is unavailable there (there is no canvas fallback).
pub fn available(window: &Window) -> bool {
    platform::available(window)
}

/// Update or create the browser surface at the given logical preview bounds.
/// Called from GPUI's prepaint callback so the measured location includes
/// scrolling and clipping.
pub fn sync_surface(
    spec: Arc<PreviewSpec>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let inner = RectF::from_bounds(bounds);
    if !inner.is_visible() {
        hide();
        return;
    }
    let visible = CLIP.with(|clip| match clip.get() {
        Some(clip) => inner.intersect(clip),
        None => inner,
    });
    if !visible.is_visible() {
        hide();
        return;
    }
    platform::sync(spec, inner, visible, window, cx);
}

/// Hide the browser surface without destroying it, so returning to the same
/// message/tab is instantaneous.
pub fn hide() {
    platform::hide();
}

#[cfg(target_arch = "wasm32")]
mod platform {
    use super::*;
    use std::cell::RefCell;
    use wasm_bindgen::JsCast as _;
    use web_sys::{Document, HtmlElement, HtmlIFrameElement};

    struct WebSurface {
        container: HtmlElement,
        frame_wrap: HtmlElement,
        iframe: HtmlIFrameElement,
        content_key: u64,
        forced_dark: bool,
    }

    thread_local! {
        static SURFACE: RefCell<Option<WebSurface>> = const { RefCell::new(None) };
    }

    pub(super) fn available(_window: &Window) -> bool {
        true
    }

    fn set_style(el: &HtmlElement, name: &str, value: &str) {
        let _ = el.style().set_property(name, value);
    }

    fn create_surface(document: &Document, body: &HtmlElement) -> Option<WebSurface> {
        let container = document.create_element("div").ok()?.dyn_into::<HtmlElement>().ok()?;
        container.set_id("smtp4dev-browser-preview");
        let frame_wrap = document.create_element("div").ok()?.dyn_into::<HtmlElement>().ok()?;
        let iframe = document.create_element("iframe").ok()?.dyn_into::<HtmlIFrameElement>().ok()?;
        iframe.set_attribute("title", "Email HTML preview").ok()?;
        iframe.set_attribute("frameborder", "0").ok()?;
        set_style(
            &container,
            "position",
            "fixed",
        );
        set_style(&container, "overflow", "hidden");
        set_style(&container, "z-index", "2147483000");
        set_style(&container, "pointer-events", "auto");
        set_style(&container, "background", "transparent");
        set_style(&container, "box-sizing", "border-box");
        set_style(&frame_wrap, "position", "absolute");
        set_style(&frame_wrap, "overflow", "hidden");
        set_style(&frame_wrap, "display", "block");
        set_style(&iframe, "position", "absolute");
        set_style(&iframe, "left", "0");
        set_style(&iframe, "top", "0");
        set_style(&iframe, "border", "0");
        set_style(&iframe, "display", "block");
        set_style(&iframe, "background", "#ffffff");
        set_style(&iframe, "transform-origin", "top left");
        container.append_child(&frame_wrap).ok()?;
        frame_wrap.append_child(&iframe).ok()?;
        body.append_child(&container).ok()?;
        Some(WebSurface {
            container,
            frame_wrap,
            iframe,
            content_key: 0,
            forced_dark: false,
        })
    }

    pub(super) fn sync(spec: Arc<PreviewSpec>, inner: RectF, visible: RectF, _window: &mut Window, _cx: &mut App) {
        let Some(window) = web_sys::window() else { return };
        let Some(document) = window.document() else { return };
        let Some(body) = document.body() else { return };
        SURFACE.with(|slot| {
            let mut slot = slot.borrow_mut();
            if slot.is_none() {
                *slot = create_surface(&document, &body);
            }
            let Some(surface) = slot.as_mut() else { return };
            set_style(&surface.container, "display", "block");
            set_style(&surface.container, "left", &format!("{}px", visible.x));
            set_style(&surface.container, "top", &format!("{}px", visible.y));
            set_style(&surface.container, "width", &format!("{}px", visible.w));
            set_style(&surface.container, "height", &format!("{}px", visible.h));
            set_style(&surface.frame_wrap, "left", &format!("{}px", inner.x - visible.x));
            set_style(&surface.frame_wrap, "top", &format!("{}px", inner.y - visible.y));
            set_style(&surface.frame_wrap, "width", &format!("{}px", inner.w));
            set_style(&surface.frame_wrap, "height", &format!("{}px", inner.h));
            let zoom = spec.zoom.max(0.05);
            set_style(&surface.iframe, "width", &format!("{}px", inner.w / zoom));
            set_style(&surface.iframe, "height", &format!("{}px", inner.h / zoom));
            set_style(&surface.iframe, "transform", &format!("scale({zoom})"));
            if surface.forced_dark != spec.forced_dark {
                surface.forced_dark = spec.forced_dark;
                set_style(
                    &surface.iframe,
                    "filter",
                    if spec.forced_dark { "invert(1)" } else { "none" },
                );
            }
            if surface.content_key != spec.content_key {
                surface.content_key = spec.content_key;
                let _ = surface.iframe.set_attribute("srcdoc", &spec.html);
            }
        });
    }

    pub(super) fn hide() {
        SURFACE.with(|slot| {
            if let Some(surface) = slot.borrow().as_ref() {
                set_style(&surface.container, "display", "none");
            }
        });
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod platform {
    use super::*;
    use std::cell::RefCell;
    use wry::dpi::{PhysicalPosition, PhysicalSize};
    use wry::{NewWindowResponse, Rect, WebView, WebViewBuilder};

    pub(super) fn available(window: &Window) -> bool {
        use raw_window_handle::HasWindowHandle;
        if failed() {
            return false;
        }
        // Headless/test GPUI windows report `NotSupported`; only create a
        // child webview when there is a real native window to parent it to.
        HasWindowHandle::window_handle(window).is_ok()
    }

    fn failed() -> bool {
        STATE.with(|state| state.borrow().failed)
    }

    struct NativeSurface {
        webview: WebView,
        content_key: u64,
        zoom: f32,
        bounds: Option<(i32, i32, i32, i32)>,
        visible: bool,
    }

    struct NativeState {
        surface: Option<NativeSurface>,
        failed: bool,
    }

    thread_local! {
        static STATE: RefCell<NativeState> = const {
            RefCell::new(NativeState { surface: None, failed: false })
        };
    }

    fn physical_rect(rect: RectF, scale: f32) -> Rect {
        let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
        let x = (rect.x * scale).round() as i32;
        let y = (rect.y * scale).round() as i32;
        let w = ((rect.w * scale).round() as i32).max(1);
        let h = ((rect.h * scale).round() as i32).max(1);
        Rect {
            position: PhysicalPosition::new(x, y).into(),
            size: PhysicalSize::new(w as u32, h as u32).into(),
        }
    }

    fn physical_tuple(rect: RectF, scale: f32) -> (i32, i32, i32, i32) {
        let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
        (
            (rect.x * scale).round() as i32,
            (rect.y * scale).round() as i32,
            ((rect.w * scale).round() as i32).max(1),
            ((rect.h * scale).round() as i32).max(1),
        )
    }

    pub(super) fn sync(
        spec: Arc<PreviewSpec>,
        inner: RectF,
        visible: RectF,
        window: &mut Window,
        _cx: &mut App,
    ) {
        // A native child HWND cannot be clipped to an arbitrary sub-rectangle
        // of the GPUI canvas. Keep it fully visible or hide it while it is
        // scrolled out of the detail viewport, rather than reflowing its
        // viewport to the clipped size.
        let fully_visible = (visible.x - inner.x).abs() < 0.5
            && (visible.y - inner.y).abs() < 0.5
            && (visible.w - inner.w).abs() < 0.5
            && (visible.h - inner.h).abs() < 0.5;
        if !fully_visible {
            hide();
            return;
        }
        let scale = window.scale_factor();
        let rect = physical_rect(inner, scale);
        let tuple = physical_tuple(inner, scale);
        STATE.with(|slot| {
            let mut state = slot.borrow_mut();
            if state.failed {
                return;
            }
            if state.surface.is_none() {
                let initial_html = spec.html.to_string();
                let zoom = spec.zoom;
                let builder = WebViewBuilder::new()
                    .with_html(initial_html)
                    .with_bounds(rect)
                    .with_visible(false)
                    .with_hotkeys_zoom(false)
                    .with_devtools(cfg!(debug_assertions))
                    .with_navigation_handler(|url| {
                        let lower = url.to_ascii_lowercase();
                        if lower == "about:blank"
                            || lower.starts_with("about:")
                            || lower.starts_with("data:")
                            || lower.starts_with("blob:")
                        {
                            true
                        } else {
                            if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:") {
                                open_external(&url);
                            }
                            false
                        }
                    })
                    .with_new_window_req_handler(|url, _features| {
                        open_external(&url);
                        NewWindowResponse::Deny
                    });
                match builder.build_as_child(window) {
                    Ok(webview) => {
                        let _ = webview.zoom(zoom as f64);
                        let _ = webview.set_bounds(rect);
                        let _ = webview.set_visible(true);
                        state.surface = Some(NativeSurface {
                            webview,
                            content_key: spec.content_key,
                            zoom,
                            bounds: Some(tuple),
                            visible: true,
                        });
                    }
                    Err(error) => {
                        state.failed = true;
                        eprintln!("[ui] Real browser HTML preview unavailable, using fallback renderer: {error}");
                        window.refresh();
                    }
                }
                return;
            }
            let surface = state.surface.as_mut().expect("surface exists");
            if surface.content_key != spec.content_key {
                surface.content_key = spec.content_key;
                let _ = surface.webview.load_html(&spec.html);
            }
            if (surface.zoom - spec.zoom).abs() > 0.001 {
                surface.zoom = spec.zoom;
                let _ = surface.webview.zoom(spec.zoom as f64);
            }
            if surface.bounds != Some(tuple) {
                surface.bounds = Some(tuple);
                let _ = surface.webview.set_bounds(rect);
            }
            if !surface.visible {
                surface.visible = true;
                let _ = surface.webview.set_visible(true);
            }
        });
    }

    pub(super) fn hide() {
        STATE.with(|slot| {
            if let Some(surface) = slot.borrow_mut().surface.as_mut() {
                if surface.visible {
                    surface.visible = false;
                    let _ = surface.webview.set_visible(false);
                }
            }
        });
    }

    fn open_external(url: &str) {
        let lower = url.to_ascii_lowercase();
        if !(lower.starts_with("http://")
            || lower.starts_with("https://")
            || lower.starts_with("mailto:"))
        {
            return;
        }
        #[cfg(windows)]
        {
            use windows_sys::Win32::UI::Shell::ShellExecuteW;
            use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
            let op: Vec<u16> = "open".encode_utf16().chain(std::iter::once(0)).collect();
            let target: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
            unsafe {
                ShellExecuteW(
                    std::ptr::null_mut(),
                    op.as_ptr(),
                    target.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    SW_SHOWNORMAL,
                );
            }
        }
        #[cfg(target_os = "macos")]
        {
            let _ = std::process::Command::new("open").arg(url).spawn();
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let _ = std::process::Command::new("xdg-open").arg(url).spawn();
        }
    }
}
