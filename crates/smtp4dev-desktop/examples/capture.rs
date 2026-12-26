//! Headless Direct3D capture tool: renders the real Fluent desktop view
//! offscreen to PNG files without requiring a visible desktop session.
//!
//! Usage: cargo run -p smtp4dev-desktop --example capture -- <base-url> <screenshots-dir>

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context as _, Result, ensure};
use gpui_d3d11::{D3D11Renderer, D3D11Session, FontRenderingParams};
use smtp4dev_desktop::AppAssets as Assets;
use gpui_fluent_ui::base::Root;
use gpui_fluent_ui::component::TitleBar;
use gpui_fluent_ui::*;
use image::RgbaImage;
use smtp4dev_desktop::app::DesktopApp;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_PIXEL_GEOMETRY_BGR, DWriteCreateFactory, IDWriteFactory,
    IDWriteRenderingParams1,
};
use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_EX_TOOLWINDOW, WS_POPUP};
use windows::core::{Interface as _, w};

struct Idle;
impl Render for Idle {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

struct HiddenWindow(HWND);
impl HiddenWindow {
    fn new() -> Result<Self> {
        let window = unsafe {
            CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), None, WS_POPUP, 0, 0, 1, 1, None, None, None, None)
        }
        .context("creating the hidden renderer window")?;
        Ok(Self(window))
    }
}
impl Drop for HiddenWindow {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

struct OffscreenRenderer {
    renderer: D3D11Renderer,
    _window: HiddenWindow,
    _session: D3D11Session,
}
impl OffscreenRenderer {
    fn new() -> Result<Self> {
        let session = D3D11Session::new(true).context("starting Direct3D")?;
        let window = HiddenWindow::new()?;
        let renderer = session
            .create_renderer(window.0, font_rendering_params()?)
            .context("creating the Direct3D renderer")?;
        Ok(Self { renderer, _window: window, _session: session })
    }
}
impl PlatformHeadlessRenderer for OffscreenRenderer {
    fn render_scene_to_image(&mut self, scene: &Scene, size: Size<DevicePixels>) -> Result<RgbaImage> {
        self.renderer.resize(size);
        let image = self.renderer.render_to_image(scene, WindowBackgroundAppearance::Opaque)?;
        ensure!(
            image.width() as i32 == size.width.0.max(1) && image.height() as i32 == size.height.0.max(1),
            "render target is {}x{}, expected {}x{}",
            image.width(),
            image.height(),
            size.width.0,
            size.height.0
        );
        Ok(image)
    }
    fn render_scene(&mut self, scene: &Scene, size: Size<DevicePixels>) -> Result<()> {
        self.render_scene_to_image(scene, size).map(|_| ())
    }
    fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
        self.renderer.sprite_atlas()
    }
}

fn font_rendering_params() -> Result<FontRenderingParams> {
    unsafe {
        let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).context("starting DirectWrite")?;
        let params: IDWriteRenderingParams1 = factory.CreateRenderingParams().context("reading DirectWrite parameters")?.cast().context("DirectWrite params")?;
        Ok(FontRenderingParams {
            gamma_ratios: get_gamma_correction_ratios(params.GetGamma()),
            grayscale_enhanced_contrast: params.GetGrayscaleEnhancedContrast(),
            subpixel_enhanced_contrast: params.GetEnhancedContrast(),
            is_bgr: params.GetPixelGeometry() == DWRITE_PIXEL_GEOMETRY_BGR,
        })
    }
}

fn settle(cx: &mut HeadlessAppContext, rounds: usize, ms: u64) {
    for _ in 0..rounds {
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(ms));
    }
    cx.run_until_parked();
}

fn save(cx: &mut HeadlessAppContext, window: AnyWindowHandle, path: &std::path::Path) -> Result<()> {
    cx.run_until_parked();
    let image = cx.capture_screenshot(window)?;
    image.save(path).with_context(|| format!("saving {}", path.display()))?;
    println!("captured {} ({}x{})", path.display(), image.width(), image.height());
    Ok(())
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let base_url = args.next().unwrap_or_else(|| "http://localhost:5000".into());
    let out_dir = std::path::PathBuf::from(args.next().unwrap_or_else(|| "screenshots".into()));
    std::fs::create_dir_all(&out_dir)?;

    let text_system = gpui_fluent_ui::platform::current_platform(false).text_system();
    let mut cx = HeadlessAppContext::with_platform(text_system, Arc::new(Assets), || {
        OffscreenRenderer::new().map(|r| Some(Box::new(r) as Box<dyn PlatformHeadlessRenderer>))
    });
    cx.update(|cx| {
        gpui_fluent_ui::init(cx).expect("initialise Fluent theme");
    });

    let window_view = cx.open_window(size(px(1440.), px(1120.)), |_, cx| cx.new(|_| Idle))?;
    let window: AnyWindowHandle = window_view.into();
    let url = base_url.clone();
    let view: Entity<DesktopApp> = cx.update_window(window, move |_, window, cx| {
        let view = cx.new(|cx| DesktopApp::new(url.clone(), window, cx));
        let root_view = view.clone();
        window.replace_root(cx, |window, cx| Root::new(root_view, window, cx));
        view
    })?;

    // Load initial data (server, mailboxes, messages, client settings).
    settle(&mut cx, 18, 180);

    // Open the first message and wait for detail + analysis.
    let first_id = cx.update(|cx| view.read(cx).messages.results.first().map(|m| m.id.clone()));
    if let Some(id) = first_id {
        cx.update(|cx| {
            view.update(cx, |app, cx| app.debug_open_message(id, cx));
        });
        settle(&mut cx, 14, 200);
        save(&mut cx, window, &out_dir.join("fluent-messages.png"))?;
        // Analysis may still be pending; give the worker a few more rounds.
        cx.update(|cx| {
            view.update(cx, |app, cx| app.debug_detail_tab("analysis", cx));
        });
        settle(&mut cx, 16, 250);
        save(&mut cx, window, &out_dir.join("fluent-analysis.png"))?;

        // Grammar tab
        cx.update(|cx| view.update(cx, |app, cx| app.debug_analysis_tab("grammar", cx)));
        settle(&mut cx, 4, 150);
        save(&mut cx, window, &out_dir.join("fluent-analysis-grammar.png"))?;

        // HTML compatibility and validation tabs
        cx.update(|cx| view.update(cx, |app, cx| app.debug_analysis_tab("compat", cx)));
        settle(&mut cx, 4, 150);
        save(&mut cx, window, &out_dir.join("fluent-analysis-compatibility.png"))?;
        cx.update(|cx| view.update(cx, |app, cx| app.debug_analysis_tab("validation", cx)));
        settle(&mut cx, 4, 150);
        save(&mut cx, window, &out_dir.join("fluent-analysis-validation.png"))?;

        // Message source and MIME parts tabs
        cx.update(|cx| view.update(cx, |app, cx| app.debug_detail_tab("source", cx)));
        settle(&mut cx, 3, 150);
        save(&mut cx, window, &out_dir.join("fluent-message-source.png"))?;
        cx.update(|cx| view.update(cx, |app, cx| app.debug_detail_tab("parts", cx)));
        settle(&mut cx, 3, 150);
        save(&mut cx, window, &out_dir.join("fluent-mime-parts.png"))?;

        // Back to the view tab for the HTML preview
        cx.update(|cx| view.update(cx, |app, cx| app.debug_detail_tab("view", cx)));
        settle(&mut cx, 3, 150);
        save(&mut cx, window, &out_dir.join("fluent-message-view.png"))?;

        // Preview toolbar states: device viewport with rotate, zoom, and
        // dark-mode-forced inversion.
        cx.update(|cx| view.update(cx, |app, cx| app.debug_set_preview_toolbar("iphone15", "100%", "auto", false, cx)));
        settle(&mut cx, 3, 150);
        save(&mut cx, window, &out_dir.join("fluent-preview-mobile.png"))?;
        cx.update(|cx| view.update(cx, |app, cx| app.debug_set_preview_toolbar("normal", "50%", "auto", false, cx)));
        settle(&mut cx, 3, 150);
        save(&mut cx, window, &out_dir.join("fluent-preview-zoom50.png"))?;
        cx.update(|cx| view.update(cx, |app, cx| app.debug_set_preview_toolbar("normal", "100%", "dark", false, cx)));
        settle(&mut cx, 3, 150);
        save(&mut cx, window, &out_dir.join("fluent-preview-dark-force.png"))?;
        cx.update(|cx| view.update(cx, |app, cx| app.debug_set_preview_toolbar("normal", "100%", "auto", false, cx)));
        settle(&mut cx, 2, 120);
    }

    // Sessions
    cx.update(|cx| view.update(cx, |app, cx| app.debug_go("sessions", cx)));
    settle(&mut cx, 8, 160);
    if let Some(id) = cx.update(|cx| view.read(cx).sessions.results.first().map(|s| s.id.clone())) {
        cx.update(|cx| view.update(cx, |app, cx| app.debug_open_session(id, cx)));
        settle(&mut cx, 5, 160);
    }
    save(&mut cx, window, &out_dir.join("fluent-sessions.png"))?;

    // Server log
    cx.update(|cx| view.update(cx, |app, cx| app.debug_go("log", cx)));
    settle(&mut cx, 8, 160);
    save(&mut cx, window, &out_dir.join("fluent-serverlog.png"))?;

    // Settings
    cx.update(|cx| view.update(cx, |app, cx| app.debug_go("settings", cx)));
    settle(&mut cx, 8, 160);
    save(&mut cx, window, &out_dir.join("fluent-settings.png"))?;
    cx.update(|cx| view.update(cx, |app, cx| app.settings_tab = "smtp".into()));
    settle(&mut cx, 4, 150);
    save(&mut cx, window, &out_dir.join("fluent-settings-smtp.png"))?;
    cx.update(|cx| view.update(cx, |app, cx| app.settings_tab = "user".into()));
    settle(&mut cx, 4, 150);
    save(&mut cx, window, &out_dir.join("fluent-settings-user.png"))?;
    cx.update(|cx| view.update(cx, |app, cx| app.settings_tab = "users".into()));
    settle(&mut cx, 4, 150);
    save(&mut cx, window, &out_dir.join("fluent-settings-users.png"))?;
    cx.update(|cx| view.update(cx, |app, cx| app.settings_tab = "mailboxes".into()));
    settle(&mut cx, 4, 150);
    save(&mut cx, window, &out_dir.join("fluent-settings-mailboxes.png"))?;

    // Compose dialog
    cx.update(|cx| view.update(cx, |app, cx| app.debug_go("messages", cx)));
    settle(&mut cx, 6, 160);
    cx.update_window(window, |_, window, cx| {
        let _ = view.update(cx, |app, cx| app.debug_open_compose(window, cx));
    })?;
    settle(&mut cx, 4, 150);
    save(&mut cx, window, &out_dir.join("fluent-compose.png"))?;

    let _ = TitleBar::new;
    Ok(())
}
