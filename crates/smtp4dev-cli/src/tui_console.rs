//! Minimal Windows console backend for the TUI (no external terminal crates).
use anyhow::{bail, Result};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedSender;
use unicode_width::UnicodeWidthChar;

pub const ATTR_NORMAL: u16 = 0x07; // white on black
pub const ATTR_DIM: u16 = 0x08; // dark gray on black
pub const ATTR_FOCUS: u16 = 0xB0; // black on bright cyan
pub const ATTR_HOT: u16 = 0x0B; // bright cyan on black
pub const ATTR_HOT_FOCUS: u16 = 0xBE; // bright yellow on bright cyan
pub const ATTR_BORDER: u16 = 0x07;
pub const ATTR_STATUS: u16 = 0x70; // black on white
pub const ATTR_STATUS_KEY: u16 = 0x7F; // bright white on white (unused)
pub const ATTR_DIALOG: u16 = 0x07;
pub const ATTR_TAB_SELECTED: u16 = 0x70;
pub const ATTR_TABLE_HEADER: u16 = 0x0F; // bright white on black
pub const ATTR_SELECTED: u16 = 0xB0; // black on bright cyan

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub attr: u16,
}

impl Default for Cell {
    fn default() -> Self {
        Self { ch: ' ', attr: ATTR_NORMAL }
    }
}

#[derive(Clone)]
pub struct Canvas {
    pub width: i32,
    pub height: i32,
    pub cells: Vec<Cell>,
}

impl Canvas {
    pub fn new(width: i32, height: i32) -> Self {
        let w = width.max(1);
        let h = height.max(1);
        Self { width: w, height: h, cells: vec![Cell::default(); (w * h) as usize] }
    }

    pub fn clear(&mut self, attr: u16) {
        for c in &mut self.cells {
            *c = Cell { ch: ' ', attr };
        }
    }

    pub fn set(&mut self, x: i32, y: i32, ch: char, attr: u16) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return;
        }
        let idx = (y * self.width + x) as usize;
        self.cells[idx] = Cell { ch, attr };
    }

    pub fn put(&mut self, x: i32, y: i32, text: &str, attr: u16) {
        self.put_max(x, y, text, attr, i32::MAX);
    }

    /// Writes text clipped to `max_width` display cells.
    pub fn put_max(&mut self, x: i32, y: i32, text: &str, attr: u16, max_width: i32) {
        if y < 0 || y >= self.height || max_width <= 0 {
            return;
        }
        let mut cx = x;
        let end_x = x.saturating_add(max_width);
        for ch in text.chars() {
            if ch == '\n' || ch == '\r' {
                continue;
            }
            if ch == '\t' {
                for _ in 0..4 {
                    if cx >= end_x || cx >= self.width {
                        return;
                    }
                    self.set(cx, y, ' ', attr);
                    cx += 1;
                }
                continue;
            }
            let w = UnicodeWidthChar::width(ch).unwrap_or(1).max(1) as i32;
            if cx + w > end_x || cx < 0 {
                if cx >= end_x {
                    return;
                }
                cx += w;
                continue;
            }
            self.set(cx, y, ch, attr);
            for k in 1..w {
                self.set(cx + k, y, '\0', attr);
            }
            cx += w;
            if cx >= self.width {
                return;
            }
        }
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, ch: char, attr: u16) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.set(xx, yy, ch, attr);
            }
        }
    }

    pub fn hline(&mut self, x: i32, y: i32, w: i32, ch: char, attr: u16) {
        for xx in x..x + w {
            self.set(xx, y, ch, attr);
        }
    }

    pub fn vline(&mut self, x: i32, y: i32, h: i32, ch: char, attr: u16) {
        for yy in y..y + h {
            self.set(x, yy, ch, attr);
        }
    }

    /// Draws a single-line box and returns the inner rectangle (x, y, w, h).
    pub fn draw_box(&mut self, x: i32, y: i32, w: i32, h: i32, title: Option<&str>, attr: u16) -> (i32, i32, i32, i32) {
        if w < 2 || h < 2 {
            return (x, y, w.max(0), h.max(0));
        }
        self.hline(x + 1, y, w - 2, '─', attr);
        self.hline(x + 1, y + h - 1, w - 2, '─', attr);
        self.vline(x, y + 1, h - 2, '│', attr);
        self.vline(x + w - 1, y + 1, h - 2, '│', attr);
        self.set(x, y, '┌', attr);
        self.set(x + w - 1, y, '┐', attr);
        self.set(x, y + h - 1, '└', attr);
        self.set(x + w - 1, y + h - 1, '┘', attr);
        if let Some(t) = title {
            if !t.is_empty() && w > 4 {
                let label = format!(" {t} ");
                self.put_max(x + 2, y, &label, attr, (w - 4).max(0));
            }
        }
        (x + 1, y + 1, w - 2, h - 2)
    }
}

#[derive(Clone, Debug)]
pub enum KeyEvent {
    F(u8),
    Char(char),
    Enter,
    Esc,
    Tab,
    BackTab,
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
    Backspace,
    Delete,
    CtrlTab { shift: bool },
    Resize,
    MouseClick { x: i32, y: i32 },
    MouseScroll { x: i32, y: i32, delta: i32 },
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::ffi::c_void;
    use windows_sys::core::BOOL;
    use windows_sys::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Console::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;

    pub struct Console {
        stdin: HANDLE,
        stdout: HANDLE,
        orig_in_mode: u32,
        orig_out_mode: u32,
        orig_cursor: CONSOLE_CURSOR_INFO,
    }

    // Console handles are process-wide console resources; drawing is only done on the main thread.
    unsafe impl Send for Console {}

    impl Console {
        pub fn open() -> Result<Self> {
            unsafe {
                let stdin = GetStdHandle(STD_INPUT_HANDLE);
                let stdout = GetStdHandle(STD_OUTPUT_HANDLE);
                if stdin.is_null() || stdin == INVALID_HANDLE_VALUE || stdout.is_null() || stdout == INVALID_HANDLE_VALUE {
                    bail!("TUI requires an interactive console (standard input/output are not console handles)");
                }
                let mut in_mode: u32 = 0;
                let mut out_mode: u32 = 0;
                if GetConsoleMode(stdin, &mut in_mode) == 0 || GetConsoleMode(stdout, &mut out_mode) == 0 {
                    bail!("TUI requires an interactive terminal (not piped or redirected)");
                }
                let mut cursor = CONSOLE_CURSOR_INFO { dwSize: 100, bVisible: 0 };
                GetConsoleCursorInfo(stdout, &mut cursor);
                let orig_cursor = cursor;
                let new_in = (in_mode
                    & !(ENABLE_LINE_INPUT | ENABLE_ECHO_INPUT | ENABLE_PROCESSED_INPUT | ENABLE_QUICK_EDIT_MODE))
                    | ENABLE_EXTENDED_FLAGS
                    | ENABLE_WINDOW_INPUT
                    | ENABLE_MOUSE_INPUT;
                SetConsoleMode(stdin, new_in);
                SetConsoleMode(stdout, out_mode | ENABLE_PROCESSED_OUTPUT);
                cursor.bVisible = 0;
                SetConsoleCursorInfo(stdout, &cursor);
                Ok(Self { stdin, stdout, orig_in_mode: in_mode, orig_out_mode: out_mode, orig_cursor })
            }
        }

        pub fn size(&self) -> (i32, i32) {
            unsafe {
                let mut info: CONSOLE_SCREEN_BUFFER_INFO = std::mem::zeroed();
                if GetConsoleScreenBufferInfo(self.stdout, &mut info) != 0 {
                    let w = (info.srWindow.Right - info.srWindow.Left + 1).max(1) as i32;
                    let h = (info.srWindow.Bottom - info.srWindow.Top + 1).max(1) as i32;
                    (w, h)
                } else {
                    (80, 24)
                }
            }
        }

        fn origin(&self) -> (i16, i16) {
            unsafe {
                let mut info: CONSOLE_SCREEN_BUFFER_INFO = std::mem::zeroed();
                if GetConsoleScreenBufferInfo(self.stdout, &mut info) != 0 {
                    (info.srWindow.Left, info.srWindow.Top)
                } else {
                    (0, 0)
                }
            }
        }

        pub fn draw(&self, canvas: &Canvas) {
            unsafe {
                let (ox, oy) = self.origin();
                let width = canvas.width.min(canvas.width);
                for y in 0..canvas.height {
                    let mut x = 0i32;
                    while x < width {
                        let idx = (y * canvas.width + x) as usize;
                        let first = canvas.cells[idx];
                        let mut units: Vec<u16> = Vec::new();
                        let run_start = x;
                        let attr = first.attr;
                        while x < width {
                            let idx = (y * canvas.width + x) as usize;
                            let cell = canvas.cells[idx];
                            if cell.attr != attr {
                                break;
                            }
                            if cell.ch != '\0' {
                                let mut buf = [0u16; 2];
                                let s = cell.ch.encode_utf16(&mut buf);
                                units.extend_from_slice(s);
                            }
                            x += 1;
                        }
                        let coord = COORD { X: ox + run_start as i16, Y: oy + y as i16 };
                        SetConsoleCursorPosition(self.stdout, coord);
                        SetConsoleTextAttribute(self.stdout, attr);
                        let mut written: u32 = 0;
                        WriteConsoleW(self.stdout, units.as_ptr(), units.len() as u32, &mut written, std::ptr::null());
                    }
                }
                SetConsoleTextAttribute(self.stdout, ATTR_NORMAL);
            }
        }

        pub fn clear_screen(&self) {
            unsafe {
                let mut info: CONSOLE_SCREEN_BUFFER_INFO = std::mem::zeroed();
                if GetConsoleScreenBufferInfo(self.stdout, &mut info) != 0 {
                    let cells = (info.dwSize.X as u32).saturating_mul(info.dwSize.Y as u32);
                    let origin = COORD { X: 0, Y: 0 };
                    let mut written: u32 = 0;
                    SetConsoleTextAttribute(self.stdout, ATTR_NORMAL);
                    FillConsoleOutputCharacterW(self.stdout, ' ' as u16, cells, origin, &mut written);
                    FillConsoleOutputAttribute(self.stdout, ATTR_NORMAL, cells, origin, &mut written);
                    SetConsoleCursorPosition(self.stdout, origin);
                }
            }
        }
    }

    impl Drop for Console {
        fn drop(&mut self) {
            unsafe {
                SetConsoleCursorInfo(self.stdout, &self.orig_cursor);
                let _ = SetConsoleMode(self.stdin, self.orig_in_mode);
                let _ = SetConsoleMode(self.stdout, self.orig_out_mode);
                SetConsoleTextAttribute(self.stdout, ATTR_NORMAL);
                self.clear_screen();
            }
        }
    }

    fn push_key(tx: &UnboundedSender<KeyEvent>, ev: &KEY_EVENT_RECORD, ctrl: bool, shift: bool) {
        let vk = ev.wVirtualKeyCode;
        let ch = unsafe { char::from_u32(ev.uChar.UnicodeChar as u32) }.unwrap_or('\0');
        let key = if vk == VK_TAB && ctrl {
            KeyEvent::CtrlTab { shift }
        } else {
            match vk {
                VK_RETURN => KeyEvent::Enter,
                VK_ESCAPE => KeyEvent::Esc,
                VK_TAB => if shift { KeyEvent::BackTab } else { KeyEvent::Tab },
                VK_UP => KeyEvent::Up,
                VK_DOWN => KeyEvent::Down,
                VK_LEFT => KeyEvent::Left,
                VK_RIGHT => KeyEvent::Right,
                VK_PRIOR => KeyEvent::PageUp,
                VK_NEXT => KeyEvent::PageDown,
                VK_HOME => KeyEvent::Home,
                VK_END => KeyEvent::End,
                VK_BACK => KeyEvent::Backspace,
                VK_DELETE => KeyEvent::Delete,
                v if (VK_F1..=VK_F12).contains(&v) => KeyEvent::F((v - VK_F1 + 1) as u8),
                _ => {
                    if !ctrl && ch >= ' ' && ch != '\u{7f}' {
                        KeyEvent::Char(ch)
                    } else {
                        return;
                    }
                }
            }
        };
        let _ = tx.send(key);
    }

    pub fn spawn_input(stdout: HANDLE, tx: UnboundedSender<KeyEvent>, stop: Arc<AtomicBool>) {
        let stdout = stdout as usize;
        std::thread::spawn(move || unsafe {
            let stdout = stdout as HANDLE;
            let stdin = GetStdHandle(STD_INPUT_HANDLE);
            let mut mouse_down = false;
            let mut last_size = (0i16, 0i16);
            while !stop.load(Ordering::SeqCst) {
                let mut pending: u32 = 0;
                if GetNumberOfConsoleInputEvents(stdin, &mut pending) == 0 {
                    break;
                }
                if pending == 0 {
                    // Detect terminal resize even when no input events arrive.
                    let mut info: CONSOLE_SCREEN_BUFFER_INFO = std::mem::zeroed();
                    if GetConsoleScreenBufferInfo(stdout, &mut info) != 0 {
                        let sz = (info.srWindow.Right - info.srWindow.Left, info.srWindow.Bottom - info.srWindow.Top);
                        if last_size != (0, 0) && sz != last_size {
                            let _ = tx.send(KeyEvent::Resize);
                        }
                        last_size = sz;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(15));
                    continue;
                }
                let mut records = [INPUT_RECORD::default(); 64];
                let mut read: u32 = 0;
                if ReadConsoleInputW(stdin, records.as_mut_ptr(), records.len() as u32, &mut read) == 0 {
                    break;
                }
                for rec in records.iter().take(read as usize) {
                    match rec.EventType as u32 {
                        KEY_EVENT => {
                            let ev = rec.Event.KeyEvent;
                            if ev.bKeyDown == 0 {
                                continue;
                            }
                            let ctrl = (ev.dwControlKeyState & (LEFT_CTRL_PRESSED | RIGHT_CTRL_PRESSED)) != 0;
                            let shift = (ev.dwControlKeyState & SHIFT_PRESSED) != 0;
                            let alt = (ev.dwControlKeyState & (LEFT_ALT_PRESSED | RIGHT_ALT_PRESSED)) != 0;
                            if alt {
                                continue;
                            }
                            let repeats = ev.wRepeatCount.max(1).min(16);
                            for _ in 0..repeats {
                                push_key(&tx, &ev, ctrl, shift);
                            }
                        }
                        MOUSE_EVENT => {
                            let ev = rec.Event.MouseEvent;
                            let left = (ev.dwButtonState & FROM_LEFT_1ST_BUTTON_PRESSED) != 0;
                            let flags = ev.dwEventFlags;
                            let mut origin = (0i16, 0i16);
                            let mut info: CONSOLE_SCREEN_BUFFER_INFO = std::mem::zeroed();
                            if GetConsoleScreenBufferInfo(stdout, &mut info) != 0 {
                                origin = (info.srWindow.Left, info.srWindow.Top);
                            }
                            if flags == MOUSE_WHEELED {
                                let delta = ((ev.dwButtonState >> 16) as i16) as i32;
                                let mx = ev.dwMousePosition.X as i32 - origin.0 as i32;
                                let my = ev.dwMousePosition.Y as i32 - origin.1 as i32;
                                let _ = tx.send(KeyEvent::MouseScroll { x: mx, y: my, delta: if delta > 0 { 1 } else { -1 } });
                            } else if left && !mouse_down && flags == 0 {
                                mouse_down = true;
                                let _ = tx.send(KeyEvent::MouseClick {
                                    x: ev.dwMousePosition.X as i32 - origin.0 as i32,
                                    y: ev.dwMousePosition.Y as i32 - origin.1 as i32,
                                });
                            } else if !left {
                                mouse_down = false;
                            }
                        }
                        WINDOW_BUFFER_SIZE_EVENT => {
                            let _ = tx.send(KeyEvent::Resize);
                        }
                        _ => {}
                    }
                }
            }
        });
    }

    pub fn platform_size_and_origin(stdout: HANDLE) -> (i16, i16, i16, i16) {
        unsafe {
            let mut info: CONSOLE_SCREEN_BUFFER_INFO = std::mem::zeroed();
            if GetConsoleScreenBufferInfo(stdout, &mut info) != 0 {
                (info.srWindow.Left, info.srWindow.Top, info.srWindow.Right, info.srWindow.Bottom)
            } else {
                (0, 0, 79, 23)
            }
        }
    }

    pub fn _unused(_: *const c_void, _: BOOL) {}
}

#[cfg(windows)]
pub use platform::Console;

#[cfg(not(windows))]
mod platform_unix {
    use super::*;
    use crossterm::event::{
        self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent as CtKeyEvent,
        KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
    };
    use crossterm::terminal::{self, EnterAlternateScreen, LeaveAlternateScreen};
    use crossterm::{cursor, execute};
    use std::io::{self, IsTerminal, Write};

    pub struct Console;

    fn color_sgr(nibble: u8, background: bool) -> u8 {
        let base = nibble & 7;
        let bright = nibble & 8 != 0;
        if background {
            if bright { 100 + base } else { 40 + base }
        } else if bright {
            90 + base
        } else {
            30 + base
        }
    }

    fn append_attr(buf: &mut String, attr: u16) {
        let fg = color_sgr((attr & 0x0f) as u8, false);
        let bg = color_sgr(((attr >> 4) & 0x0f) as u8, true);
        buf.push_str(&format!("\x1b[0;{fg};{bg}m"));
    }

    impl Console {
        pub fn open() -> Result<Self> {
            if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
                bail!("TUI requires an interactive terminal (not piped or redirected)");
            }
            terminal::enable_raw_mode()?;
            let mut out = io::stdout();
            execute!(out, EnterAlternateScreen, cursor::Hide, EnableMouseCapture)?;
            Ok(Self)
        }

        pub fn size(&self) -> (i32, i32) {
            terminal::size().map(|(w, h)| (w.max(1) as i32, h.max(1) as i32)).unwrap_or((80, 24))
        }

        pub fn draw(&self, canvas: &Canvas) -> Result<()> {
            let mut out = io::stdout().lock();
            let mut buf = String::with_capacity(canvas.cells.len() * 3 + canvas.height as usize * 12);
            let mut last_attr = u16::MAX;
            for y in 0..canvas.height {
                if y < 0 || y as usize >= canvas.cells.len() / canvas.width.max(1) as usize {
                    break;
                }
                buf.push_str(&format!("\x1b[{};1H", y + 1));
                last_attr = u16::MAX;
                for x in 0..canvas.width {
                    let cell = canvas.cells[(y * canvas.width + x) as usize];
                    if cell.ch == '\0' {
                        continue;
                    }
                    if cell.attr != last_attr {
                        append_attr(&mut buf, cell.attr);
                        last_attr = cell.attr;
                    }
                    buf.push(cell.ch);
                }
            }
            buf.push_str("\x1b[0m");
            out.write_all(buf.as_bytes())?;
            out.flush()?;
            Ok(())
        }

        pub fn clear_screen(&self) {
            let mut out = io::stdout().lock();
            let _ = out.write_all(b"\x1b[2J\x1b[H\x1b[0m");
            let _ = out.flush();
        }
    }

    impl Drop for Console {
        fn drop(&mut self) {
            let mut out = io::stdout();
            let _ = execute!(out, DisableMouseCapture, LeaveAlternateScreen, cursor::Show);
            let _ = terminal::disable_raw_mode();
        }
    }

    fn push_key(tx: &UnboundedSender<KeyEvent>, key: CtKeyEvent) {
        if key.kind == KeyEventKind::Release {
            return;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        if alt {
            return;
        }
        let mapped = match key.code {
            KeyCode::F(n) => KeyEvent::F(n),
            KeyCode::Enter => KeyEvent::Enter,
            KeyCode::Esc => KeyEvent::Esc,
            KeyCode::Tab if ctrl => KeyEvent::CtrlTab { shift },
            KeyCode::Tab if shift => KeyEvent::BackTab,
            KeyCode::Tab => KeyEvent::Tab,
            KeyCode::BackTab => KeyEvent::BackTab,
            KeyCode::Up => KeyEvent::Up,
            KeyCode::Down => KeyEvent::Down,
            KeyCode::Left => KeyEvent::Left,
            KeyCode::Right => KeyEvent::Right,
            KeyCode::PageUp => KeyEvent::PageUp,
            KeyCode::PageDown => KeyEvent::PageDown,
            KeyCode::Home => KeyEvent::Home,
            KeyCode::End => KeyEvent::End,
            KeyCode::Backspace => KeyEvent::Backspace,
            KeyCode::Delete => KeyEvent::Delete,
            KeyCode::Char(ch) if !ctrl && ch >= ' ' && ch != '\u{7f}' => KeyEvent::Char(ch),
            _ => return,
        };
        let _ = tx.send(mapped);
    }

    pub fn spawn_input(tx: UnboundedSender<KeyEvent>, stop: Arc<AtomicBool>) {
        std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                match event::poll(std::time::Duration::from_millis(15)) {
                    Ok(true) => match event::read() {
                        Ok(Event::Key(key)) => push_key(&tx, key),
                        Ok(Event::Resize(_, _)) => { let _ = tx.send(KeyEvent::Resize); }
                        Ok(Event::Mouse(mouse)) => match mouse.kind {
                            MouseEventKind::Down(MouseButton::Left) => {
                                let _ = tx.send(KeyEvent::MouseClick { x: mouse.column as i32, y: mouse.row as i32 });
                            }
                            MouseEventKind::ScrollUp => {
                                let _ = tx.send(KeyEvent::MouseScroll { x: mouse.column as i32, y: mouse.row as i32, delta: 1 });
                            }
                            MouseEventKind::ScrollDown => {
                                let _ = tx.send(KeyEvent::MouseScroll { x: mouse.column as i32, y: mouse.row as i32, delta: -1 });
                            }
                            _ => {}
                        },
                        Ok(_) => {}
                        Err(_) => break,
                    },
                    Ok(false) => {}
                    Err(_) => break,
                }
            }
        });
    }
}

#[cfg(not(windows))]
pub use platform_unix::Console;

#[cfg(windows)]
pub fn spawn_input(console: &Console, tx: UnboundedSender<KeyEvent>, stop: Arc<AtomicBool>) {
    // SAFETY: Console::open verifies stdout is a console handle; stored handle remains valid for process lifetime.
    let stdout = unsafe { windows_sys::Win32::System::Console::GetStdHandle(windows_sys::Win32::System::Console::STD_OUTPUT_HANDLE) };
    let _ = console;
    platform::spawn_input(stdout, tx, stop);
}

#[cfg(not(windows))]
pub fn spawn_input(_console: &Console, tx: UnboundedSender<KeyEvent>, stop: Arc<AtomicBool>) {
    platform_unix::spawn_input(tx, stop);
}
