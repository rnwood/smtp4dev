//! Windows system tray integration matching the .NET desktop app:
//! * the icon is visible while "Minimise to tray icon" is enabled;
//! * left click toggles the main window;
//! * the context menu offers Hide/Show, Show/Hide console and Exit;
//! * minimising the window hides it to the tray when the option is enabled.
#![cfg(windows)]

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Console::GetConsoleWindow;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const WM_TRAY: u32 = WM_APP + 1;
const TRAY_ID: u32 = 1;
const CMD_TOGGLE: u32 = 1;
const CMD_CONSOLE: u32 = 2;
const CMD_EXIT: u32 = 3;

static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
static TRAY_HWND: AtomicIsize = AtomicIsize::new(0);
static MINIMISE_TO_TRAY: AtomicBool = AtomicBool::new(true);
static WINDOW_HIDDEN: AtomicBool = AtomicBool::new(false);
static CONSOLE_VISIBLE: AtomicBool = AtomicBool::new(false);
static ICON_VISIBLE: AtomicBool = AtomicBool::new(false);
static SEEN_VISIBLE: AtomicBool = AtomicBool::new(false);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub fn start(main_hwnd: isize, minimise_to_tray: bool) {
    MAIN_HWND.store(main_hwnd, Ordering::SeqCst);
    MINIMISE_TO_TRAY.store(minimise_to_tray, Ordering::SeqCst);
    std::thread::Builder::new()
        .name("smtp4dev-tray".into())
        .spawn(tray_thread)
        .ok();
}

pub fn set_minimise_to_tray(value: bool) {
    MINIMISE_TO_TRAY.store(value, Ordering::SeqCst);
}

unsafe fn main_hwnd() -> HWND {
    MAIN_HWND.load(Ordering::SeqCst) as HWND
}

unsafe fn load_tray_icon() -> HICON {
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("assets").join("icon.ico"));
            candidates.push(dir.join("app").join("icon.ico"));
            candidates.push(dir.join("icon.ico"));
        }
    }
    candidates.push(std::path::PathBuf::from("assets").join("icon.ico"));
    for p in candidates {
        if p.exists() {
            let w = wide(&p.to_string_lossy());
            let h = LoadImageW(std::ptr::null_mut(), w.as_ptr(), IMAGE_ICON, 32, 32, LR_LOADFROMFILE);
            if !h.is_null() {
                return h as HICON;
            }
        }
    }
    LoadIconW(std::ptr::null_mut(), IDI_APPLICATION)
}

unsafe fn add_icon() {
    if ICON_VISIBLE.load(Ordering::SeqCst) {
        return;
    }
    let hwnd = TRAY_HWND.load(Ordering::SeqCst) as HWND;
    if hwnd.is_null() {
        return;
    }
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = TRAY_ID;
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY;
    nid.hIcon = load_tray_icon();
    let tip = wide("smtp4dev");
    for (i, c) in tip.iter().take(nid.szTip.len() - 1).enumerate() {
        nid.szTip[i] = *c;
    }
    if Shell_NotifyIconW(NIM_ADD, &nid) != 0 {
        ICON_VISIBLE.store(true, Ordering::SeqCst);
    }
}

unsafe fn remove_icon() {
    if !ICON_VISIBLE.load(Ordering::SeqCst) {
        return;
    }
    let hwnd = TRAY_HWND.load(Ordering::SeqCst) as HWND;
    if !hwnd.is_null() {
        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = hwnd;
        nid.uID = TRAY_ID;
        let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
    }
    ICON_VISIBLE.store(false, Ordering::SeqCst);
}

unsafe fn show_main_window() {
    let hwnd = main_hwnd();
    if hwnd.is_null() {
        return;
    }
    if IsZoomed(hwnd) != 0 {
        ShowWindow(hwnd, SW_SHOWMAXIMIZED);
    } else {
        ShowWindow(hwnd, SW_SHOW);
        ShowWindow(hwnd, SW_RESTORE);
    }
    SetForegroundWindow(hwnd);
    WINDOW_HIDDEN.store(false, Ordering::SeqCst);
}

unsafe fn hide_main_window() {
    let hwnd = main_hwnd();
    if hwnd.is_null() {
        return;
    }
    ShowWindow(hwnd, SW_HIDE);
    WINDOW_HIDDEN.store(true, Ordering::SeqCst);
}

unsafe fn toggle_main_window() {
    if WINDOW_HIDDEN.load(Ordering::SeqCst) {
        show_main_window();
    } else {
        hide_main_window();
    }
}

unsafe fn toggle_console() {
    let hwnd = GetConsoleWindow();
    if hwnd.is_null() {
        return;
    }
    let next = !CONSOLE_VISIBLE.load(Ordering::SeqCst);
    ShowWindow(hwnd, if next { SW_SHOW } else { SW_HIDE });
    CONSOLE_VISIBLE.store(next, Ordering::SeqCst);
}

unsafe fn show_context_menu(hwnd: HWND) {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    let toggle_label = if WINDOW_HIDDEN.load(Ordering::SeqCst) { "Show" } else { "Hide" };
    let console_label = if CONSOLE_VISIBLE.load(Ordering::SeqCst) { "Hide console" } else { "Show console" };
    let t1 = wide(toggle_label);
    let t2 = wide(console_label);
    let t3 = wide("Exit");
    AppendMenuW(menu, MF_STRING, CMD_TOGGLE as usize, t1.as_ptr());
    AppendMenuW(menu, MF_STRING, CMD_CONSOLE as usize, t2.as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    AppendMenuW(menu, MF_STRING, CMD_EXIT as usize, t3.as_ptr());
    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, std::ptr::null()) as u32;
    DestroyMenu(menu);
    PostMessageW(hwnd, WM_NULL, 0, 0);
    match cmd {
        CMD_TOGGLE => toggle_main_window(),
        CMD_CONSOLE => toggle_console(),
        CMD_EXIT => {
            let main = main_hwnd();
            if !main.is_null() {
                PostMessageW(main, WM_CLOSE, 0, 0);
            }
        }
        _ => {}
    }
}

unsafe extern "system" fn tray_wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TRAY => {
            let event = lparam as u32;
            if wparam as u32 == TRAY_ID {
                match event {
                    WM_LBUTTONUP | WM_LBUTTONDBLCLK => toggle_main_window(),
                    WM_RBUTTONUP | WM_CONTEXTMENU => show_context_menu(hwnd),
                    _ => {}
                }
            }
            0
        }
        WM_DESTROY => {
            remove_icon();
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn tray_thread() {
    unsafe {
        let hinstance = GetModuleHandleW(std::ptr::null());
        let class_name = wide("Smtp4devTrayWindow");
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(tray_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: class_name.as_ptr(),
        };
        RegisterClassW(&wc);
        let title = wide("smtp4dev tray");
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            std::ptr::null_mut(),
            hinstance,
            std::ptr::null(),
        );
        if hwnd.is_null() {
            return;
        }
        TRAY_HWND.store(hwnd as isize, Ordering::SeqCst);

        let mut applied: Option<bool> = None;
        let mut msg: MSG = std::mem::zeroed();
        loop {
            while PeekMessageW(&mut msg, hwnd, 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    return;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            let want = MINIMISE_TO_TRAY.load(Ordering::SeqCst);
            if applied != Some(want) {
                applied = Some(want);
                if want {
                    add_icon();
                } else {
                    remove_icon();
                    if WINDOW_HIDDEN.load(Ordering::SeqCst) {
                        show_main_window();
                    }
                }
            }
            // Minimise to tray when the option is enabled (only after the
            // window has been visible once, so startup creation is untouched).
            let main = main_hwnd();
            if !main.is_null() && IsWindowVisible(main) != 0 {
                SEEN_VISIBLE.store(true, Ordering::SeqCst);
            }
            if want && !main.is_null() && SEEN_VISIBLE.load(Ordering::SeqCst) && IsIconic(main) != 0 && !WINDOW_HIDDEN.load(Ordering::SeqCst) {
                hide_main_window();
            }
            std::thread::sleep(std::time::Duration::from_millis(120));
        }
    }
}
