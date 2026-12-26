//! Interactive smoke example for the native `wry` HTML preview surface.
//! Opens a real GPUI window with a standalone browser preview stage (no
//! backend/SMTP servers) and loads a self-contained HTML document.

use gpui_fluent_ui::*;
use smtp4dev_desktop::browser_preview::{self, PreviewSpec};
use smtp4dev_desktop::AppAssets;
use std::sync::Arc;

const HTML: &str = r#"<!DOCTYPE html><html><head><style>
html,body{margin:0;padding:0;background:#eef4ff;font-family:Arial,sans-serif}
.card{width:600px;margin:24px auto;padding:20px;border:3px solid #3366cc;border-radius:10px;background:#ffffff}
h1{margin:0 0 12px;color:#cc0000;font-size:28px}
.bar{display:flex;gap:12px;margin-top:16px}
.one,.two{flex:1;padding:20px;color:#fff;text-align:center;font-weight:bold}
.one{background:#009933}.two{background:#ff9900}
.grad{height:32px;margin-top:16px;background:linear-gradient(to right,#ff00ff,#00ffff)}
</style></head><body>
<div class="card"><h1>Real Browser Preview</h1>
<p>Rendered by the embedded Edge WebView2 browser engine.</p>
<div class="bar"><div class="one">Flex One</div><div class="two">Flex Two</div></div>
<div class="grad"></div>
</div></body></html>"#;

struct Smoke;

impl Render for Smoke {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let spec = Arc::new(PreviewSpec::new(Arc::from(HTML), 1.0, false));
        div()
            .relative()
            .size_full()
            .bg(rgb(0x202020))
            .child(
                div()
                    .absolute()
                    .left(px(100.))
                    .top(px(100.))
                    .w(px(800.))
                    .h(px(560.))
                    .on_children_prepainted(move |bounds, window, cx| {
                        if let Some(inner) = bounds.first().copied() {
                            browser_preview::sync_surface(spec.clone(), inner, window, cx);
                        }
                    })
                    .child(div().w_full().h_full().bg(rgb(0xffffffff))),
            )
    }
}

fn main() {
    #[cfg(not(windows))]
    {
        eprintln!("native_webview_smoke is a Windows example");
        return;
    }
    gpui_fluent_ui::application()
        .with_assets(AppAssets)
        .run(|cx| {
            if let Err(error) = gpui_fluent_ui::init(cx) {
                eprintln!("init failed: {error:#}");
                cx.quit();
                return;
            }
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1200.), px(800.)),
                    cx,
                ))),
                ..Default::default()
            };
            let _ = gpui_fluent_ui::open_window(options, cx, move |_window, cx| {
                cx.new(|_| Smoke)
            });
        });
}
