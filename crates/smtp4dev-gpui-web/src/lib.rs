//! Browser/WASM launcher for the shared GPUI Fluent smtp4dev frontend.
//!
//! Build for `wasm32-unknown-unknown` and run through `wasm-bindgen` with
//! `--target web`. It attaches to the smtp4dev REST API at `window.location`,
//! so the same frontend views can run in the native desktop host and browser.

/// Start the shared GPUI application in GPUI's single-threaded Web platform.
/// The application view connects to the REST API on the same origin.
#[cfg(target_arch = "wasm32")]
use gpui_fluent_ui::AppContext as _;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    gpui_platform::web_init();
    let (origin, path) = web_sys::window()
        .and_then(|window| {
            let location = window.location();
            Some((location.origin().ok()?, location.pathname().ok()?))
        })
        .unwrap_or_default();
    let base_path = api_base_path(&path);
    let api_base = format!("{origin}{base_path}");

    gpui_platform::single_threaded_web()
        .with_assets(smtp4dev_desktop::AppAssets)
        .run(move |cx| {
            if let Err(error) = gpui_fluent_ui::init(cx) {
                web_sys::console::error_1(&format!("Fluent initialization failed: {error:#}").into());
                return;
            }
            let options = gpui_fluent_ui::WindowOptions {
                window_min_size: Some(gpui_fluent_ui::size(gpui_fluent_ui::px(900.0), gpui_fluent_ui::px(620.0))),
                ..Default::default()
            };
            let api_base = api_base.clone();
            let opening = gpui_fluent_ui::open_window(options, cx, move |window, cx| {
                cx.new(|cx| smtp4dev_desktop::app::DesktopApp::new(api_base.clone(), window, cx))
            });
            cx.spawn(async move |_| {
                if let Err(error) = opening.await {
                    web_sys::console::error_1(&format!("Could not open GPUI browser window: {error:#}").into());
                }
            }).detach();
        });
}

/// Derive the virtual-directory API base from the browser page pathname.
/// Works for `/`, `/index.html`, `/gpui`, `/gpui.html`, `/smtp4dev/`,
/// `/smtp4dev/index.html`, `/smtp4dev/gpui` and `/smtp4dev/gpui.html`.
pub fn api_base_path(path: &str) -> &str {
    path.strip_suffix("/index.html")
        .or_else(|| path.strip_suffix("/gpui.html"))
        .or_else(|| path.strip_suffix("/gpui"))
        .unwrap_or(path)
        .trim_end_matches('/')
}

#[cfg(not(target_arch = "wasm32"))]
pub fn start() {
    panic!("smtp4dev-gpui-web is a wasm32-unknown-unknown frontend crate");
}

#[cfg(test)]
mod tests {
    use super::api_base_path;

    #[test]
    fn api_base_path_handles_root_and_virtual_directory_routes() {
        assert_eq!(api_base_path("/"), "");
        assert_eq!(api_base_path("/index.html"), "");
        assert_eq!(api_base_path("/gpui"), "");
        assert_eq!(api_base_path("/gpui.html"), "");
        assert_eq!(api_base_path("/smtp4dev/"), "/smtp4dev");
        assert_eq!(api_base_path("/smtp4dev"), "/smtp4dev");
        assert_eq!(api_base_path("/smtp4dev/index.html"), "/smtp4dev");
        assert_eq!(api_base_path("/smtp4dev/gpui"), "/smtp4dev");
        assert_eq!(api_base_path("/smtp4dev/gpui.html"), "/smtp4dev");
    }
}
