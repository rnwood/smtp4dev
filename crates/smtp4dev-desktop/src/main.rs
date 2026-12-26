//! smtp4dev Desktop - native cross-platform application built with gpui-fluent-ui.
//!
//! Runs the complete smtp4dev Rust backend (SMTP, IMAP, POP3, REST API,
//! analysis workers and settings) in-process on an ephemeral loopback URL and
//! presents a native Fluent 2 interface. The browser UI remains available at
//! the same URL for browser-based use.

use gpui_fluent_ui::component::TitleBar;
use smtp4dev_desktop::app;
use gpui_fluent_ui::*;
use smtp4dev_cli::{start_app, stop_app, StartArgs};

fn main() {
    #[cfg(windows)]
    if std::env::var("SMTP4DEV_SHOW_CONSOLE").ok().as_deref() != Some("1") {
        hide_console();
    }

    let args: Vec<String> = std::env::args().skip(1).collect();
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("tokio runtime");
    let running = match rt.block_on(start_app(StartArgs {
        is_desktop: true,
        fixed_urls: Some("http://127.0.0.1:0".into()),
        args,
    })) {
        Ok(app) => app,
        Err(e) => {
            let msg = e.to_string();
            if let Some(rest) = msg.strip_prefix("__HELP__:") {
                show_message("smtp4dev - Command Line Help", rest);
            } else if let Some(rest) = msg.strip_prefix("__CLI_ERROR__:") {
                show_message("smtp4dev - Command Line Error", rest);
                std::process::exit(1);
            } else {
                show_message("smtp4dev - Fatal Error", &msg);
                std::process::exit(1);
            }
            return;
        }
    };

    let base_url = running.base_url.clone();
    gpui_fluent_ui::application()
        .with_assets(smtp4dev_desktop::AppAssets)
        .run(move |cx| {
            if let Err(e) = gpui_fluent_ui::init(cx) {
                show_message("smtp4dev - Fatal Error", &format!("Could not initialise the Fluent theme: {e:#}"));
                cx.quit();
                return;
            }
            cx.set_app_identity("Rnwood.Smtp4dev", "smtp4dev");
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1440.), px(920.)), cx))),
                window_min_size: Some(size(px(900.), px(620.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("smtp4dev".into()),
                    ..TitleBar::title_bar_options()
                }),
                ..TitleBar::window_options()
            };
            let url = base_url.clone();
            let opening = gpui_fluent_ui::open_window(options, cx, move |window, cx| {
                cx.new(|cx| app::DesktopApp::new(url.clone(), window, cx))
            });
            cx.spawn(async move |_| {
                match opening.await {
                    Ok(_) => eprintln!("[ui] Fluent window opened"),
                    Err(error) => eprintln!("[ui] Could not open Fluent window: {error:#}"),
                }
            })
            .detach();
        });

    let _ = rt.block_on(stop_app(running));
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn show_message(title: &str, message: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
    let t = wide(title);
    let m = wide(message);
    unsafe {
        MessageBoxW(std::ptr::null_mut(), m.as_ptr(), t.as_ptr(), MB_OK | MB_ICONERROR);
    }
}

#[cfg(not(windows))]
fn show_message(title: &str, message: &str) {
    if title.ends_with("Command Line Help") {
        println!("{message}");
    } else {
        eprintln!("{title}\n\n{message}");
    }
}

#[cfg(windows)]
fn hide_console() {
    use windows_sys::Win32::System::Console::GetConsoleWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
    unsafe {
        let hwnd = GetConsoleWindow();
        if !hwnd.is_null() {
            ShowWindow(hwnd, SW_HIDE);
        }
    }
}
