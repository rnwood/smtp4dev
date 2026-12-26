#!/usr/bin/env python3
"""TUI parity test against the .NET Terminal.Gui reference.

Spawns the reference and Rust binaries in their own Windows consoles, drives
both through the documented TUI keyboard shortcuts and mouse interactions,
and compares visible screens plus side effects (deleted messages, relayed
compose mail, and the appsettings.json written by the settings/users/mailboxes
dialogs).

Usage: python tests/parity/test_tui_parity.py
"""
import ctypes
from ctypes import wintypes
import json
import os
import socket
import socketserver
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")

ROOT = Path(__file__).resolve().parents[2]
REF_CWD = Path(os.environ.get("REF_CWD", str(Path(tempfile.gettempdir()) / "smtp4dev-3.21.0-release")))
REF_EXE = Path(os.environ.get("REF_EXE", str(REF_CWD / "smtp4dev.exe")))
RUST_EXE = Path(os.environ.get("RUST_EXE", str(Path(tempfile.gettempdir()) / "smtp4dev-target" / "debug" / "smtp4dev.exe")))
RUST_CWD = Path(os.environ.get("RUST_CWD", str(ROOT)))

CREATE_NEW_CONSOLE = 0x00000010
GENERIC_READ = 0x80000000
GENERIC_WRITE = 0x40000000
FILE_SHARE_READ = 1
FILE_SHARE_WRITE = 2
OPEN_EXISTING = 3
FROM_LEFT_1ST_BUTTON_PRESSED = 1
MOUSE_EVENT = 2
KEY_EVENT = 1
SHIFT_PRESSED = 0x0010

WEB_PORT = 5360
SMTP_PORT = 2660
IMAP_PORT = 1260
POP3_PORT = 1160
RELAY_PORT = 2661

failures = []


def check(name, cond, detail=""):
    print(("PASS " if cond else "FAIL ") + name + (f" :: {detail}" if detail else ""), flush=True)
    if not cond:
        failures.append(name)


k32 = ctypes.windll.kernel32


class COORD(ctypes.Structure):
    _fields_ = [("X", ctypes.c_short), ("Y", ctypes.c_short)]


class SMALL_RECT(ctypes.Structure):
    _fields_ = [("Left", ctypes.c_short), ("Top", ctypes.c_short), ("Right", ctypes.c_short), ("Bottom", ctypes.c_short)]


class CONSOLE_SCREEN_BUFFER_INFO(ctypes.Structure):
    _fields_ = [
        ("dwSize", COORD),
        ("dwCursorPosition", COORD),
        ("wAttributes", wintypes.WORD),
        ("srWindow", SMALL_RECT),
        ("dwMaximumWindowSize", COORD),
    ]


class KEY_EVENT_RECORD(ctypes.Structure):
    _fields_ = [
        ("bKeyDown", wintypes.BOOL),
        ("wRepeatCount", wintypes.WORD),
        ("wVirtualKeyCode", wintypes.WORD),
        ("wVirtualScanCode", wintypes.WORD),
        ("uChar", wintypes.WCHAR),
        ("dwControlKeyState", wintypes.DWORD),
    ]


class MOUSE_EVENT_RECORD(ctypes.Structure):
    _fields_ = [
        ("dwMousePosition", COORD),
        ("dwButtonState", wintypes.DWORD),
        ("dwControlKeyState", wintypes.DWORD),
        ("dwEventFlags", wintypes.DWORD),
    ]


class INPUT_RECORD_0(ctypes.Union):
    _fields_ = [("KeyEvent", KEY_EVENT_RECORD), ("MouseEvent", MOUSE_EVENT_RECORD)]


class INPUT_RECORD(ctypes.Structure):
    _fields_ = [("EventType", wintypes.WORD), ("Event", INPUT_RECORD_0)]


class CONSOLE_FONT_INFOEX(ctypes.Structure):
    _fields_ = [
        ("cbSize", wintypes.ULONG),
        ("nFont", wintypes.DWORD),
        ("dwFontSize", COORD),
        ("FontFamily", wintypes.UINT),
        ("FontWeight", wintypes.UINT),
        ("FaceName", wintypes.WCHAR * 32),
    ]


k32.CreateFileW.restype = wintypes.HANDLE
k32.CreateFileW.argtypes = [wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD, ctypes.c_void_p, wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE]
k32.FreeConsole.restype = wintypes.BOOL
k32.AttachConsole.restype = wintypes.BOOL
k32.AttachConsole.argtypes = [wintypes.DWORD]
k32.GetConsoleScreenBufferInfo.argtypes = [wintypes.HANDLE, ctypes.POINTER(CONSOLE_SCREEN_BUFFER_INFO)]
k32.ReadConsoleOutputCharacterW.argtypes = [wintypes.HANDLE, wintypes.LPWSTR, wintypes.DWORD, COORD, ctypes.POINTER(wintypes.DWORD)]
k32.WriteConsoleInputW.argtypes = [wintypes.HANDLE, ctypes.POINTER(INPUT_RECORD), wintypes.DWORD, ctypes.POINTER(wintypes.DWORD)]
k32.SetConsoleScreenBufferSize.argtypes = [wintypes.HANDLE, COORD]
k32.SetConsoleWindowInfo.argtypes = [wintypes.HANDLE, wintypes.BOOL, ctypes.POINTER(SMALL_RECT)]
k32.SetCurrentConsoleFontEx.argtypes = [wintypes.HANDLE, wintypes.BOOL, ctypes.POINTER(CONSOLE_FONT_INFOEX)]
k32.CloseHandle.argtypes = [wintypes.HANDLE]


def _open_conout():
    h = k32.CreateFileW("CONOUT$", GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, 0, None)
    if h in (0, -1, None):
        raise RuntimeError("could not open CONOUT$")
    return h


class ConsoleSession:
    def __init__(self, proc, width=130, height=46):
        self.proc = proc
        k32.FreeConsole()
        for _ in range(100):
            if k32.AttachConsole(proc.pid):
                break
            time.sleep(0.05)
        else:
            raise RuntimeError(f"could not attach to console of pid {proc.pid}")
        self.in_h = k32.CreateFileW("CONIN$", GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, 0, None)

    def resize(self, width, height):
        """Resizes the currently active console screen buffer (call after TUI init)."""
        out = _open_conout()
        # Use the small raster font so the console can be taller than 30 rows.
        font = CONSOLE_FONT_INFOEX()
        font.cbSize = ctypes.sizeof(font)
        font.nFont = 0
        font.dwFontSize = COORD(0, 8)
        font.FontFamily = 0x30
        font.FontWeight = 400
        font.FaceName = "Terminal"
        k32.SetCurrentConsoleFontEx(out, False, ctypes.byref(font))
        k32.SetConsoleScreenBufferSize(out, COORD(width, height))
        rect = SMALL_RECT(0, 0, width - 1, height - 1)
        k32.SetConsoleWindowInfo(out, True, ctypes.byref(rect))
        k32.CloseHandle(out)
        self.width = width
        self.height = height

    def read(self):
        h = _open_conout()
        try:
            info = CONSOLE_SCREEN_BUFFER_INFO()
            k32.GetConsoleScreenBufferInfo(h, ctypes.byref(info))
            w = info.srWindow.Right - info.srWindow.Left + 1
            lines = []
            for y in range(info.srWindow.Top, info.srWindow.Bottom + 1):
                buf = ctypes.create_unicode_buffer(w + 1)
                n = wintypes.DWORD(0)
                k32.ReadConsoleOutputCharacterW(h, buf, w, COORD(info.srWindow.Left, y), ctypes.byref(n))
                lines.append(buf.value.rstrip())
            return "\n".join(lines)
        finally:
            k32.CloseHandle(h)

    def write_record(self, rec):
        n = wintypes.DWORD(0)
        k32.WriteConsoleInputW(self.in_h, ctypes.byref(rec), 1, ctypes.byref(n))

    def send_key(self, vk, ch="\0", ctrl=0, shift=False):
        for down in (1, 0):
            rec = INPUT_RECORD()
            rec.EventType = KEY_EVENT
            rec.Event.KeyEvent.bKeyDown = down
            rec.Event.KeyEvent.wRepeatCount = 1
            rec.Event.KeyEvent.wVirtualKeyCode = vk
            rec.Event.KeyEvent.wVirtualScanCode = 0
            rec.Event.KeyEvent.uChar = ch
            rec.Event.KeyEvent.dwControlKeyState = ctrl | (SHIFT_PRESSED if shift else 0)
            self.write_record(rec)
        time.sleep(0.05)

    def send_char(self, ch):
        vk, shift = char_to_vk(ch)
        self.send_key(vk, ch, shift=shift)

    def send_text(self, text):
        for ch in text:
            self.send_char(ch)
        time.sleep(0.1)

    def click(self, col, row):
        for state in (FROM_LEFT_1ST_BUTTON_PRESSED, 0):
            rec = INPUT_RECORD()
            rec.EventType = MOUSE_EVENT
            rec.Event.MouseEvent.dwMousePosition = COORD(col, row)
            rec.Event.MouseEvent.dwButtonState = state
            rec.Event.MouseEvent.dwControlKeyState = 0
            rec.Event.MouseEvent.dwEventFlags = 0
            self.write_record(rec)
        time.sleep(0.15)

    def close(self):
        try:
            k32.CloseHandle(self.in_h)
        except Exception:
            pass
        k32.FreeConsole()


SYMBOL_KEYS = {
    " ": (0x20, False),
    "@": (0x32, True),
    ".": (0xBE, False),
    "-": (0xBD, False),
    "_": (0xBD, True),
    ":": (0xBA, True),
    ";": (0xBA, False),
    "/": (0xBF, False),
    ",": (0xBC, False),
    "!": (0x31, True),
    "?": (0xBF, True),
    "+": (0xBB, True),
}


def char_to_vk(ch):
    if "a" <= ch <= "z":
        return ord(ch.upper()), False
    if "A" <= ch <= "Z":
        return ord(ch), True
    if "0" <= ch <= "9":
        return ord(ch), False
    return SYMBOL_KEYS.get(ch, (0, False))


VK = {
    "enter": 0x0D, "esc": 0x1B, "tab": 0x09, "back": 0x08, "delete": 0x2E,
    "up": 0x26, "down": 0x28, "left": 0x25, "right": 0x27,
    "home": 0x24, "end": 0x23, "pgup": 0x21, "pgdn": 0x22,
    "f1": 0x70, "f5": 0x74, "f9": 0x78, "f10": 0x79,
}


def find_text(screen, text, occurrence=0, max_row=None, last=False):
    lines = screen.splitlines()
    if max_row is not None:
        lines = lines[: max_row + 1]
    if last:
        for r in range(len(lines) - 1, -1, -1):
            c = lines[r].rfind(text)
            if c >= 0:
                return c, r
        return None
    count = 0
    for r, line in enumerate(lines):
        start = 0
        while True:
            c = line.find(text, start)
            if c < 0:
                break
            if count == occurrence:
                return c, r
            count += 1
            start = c + 1
    return None


def wait_for(cs, proc, text, timeout=120, absent=False):
    deadline = time.time() + timeout
    screen = ""
    while time.time() < deadline:
        if proc.poll() is not None:
            raise RuntimeError(f"process exited {proc.returncode}; last screen:\n{screen}")
        try:
            screen = cs.read()
        except Exception:
            screen = ""
        present = text in screen
        if (not present) if absent else present:
            return screen
        time.sleep(0.25)
    raise TimeoutError(f"timed out waiting for {'absence of ' if absent else ''}{text!r}; screen:\n{screen}")


def click_text(cs, screen, text, occurrence=0, max_row=None, offset_x=0, offset=None, last=False):
    if offset is not None:
        offset_x = offset
    pos = find_text(screen, text, occurrence=occurrence, max_row=max_row, last=last)
    if pos is None:
        raise AssertionError(f"text {text!r} not found on screen:\n{screen}")
    col, row = pos
    col += max(0, (len(text) // 2) if offset_x == 0 else offset_x)
    cs.click(col, row)
    time.sleep(0.25)
    return col, row


def field_click(cs, screen, label, offset=30, occurrence=0, last=False):
    pos = find_text(screen, label, occurrence=occurrence, last=last)
    if pos is None:
        raise AssertionError(f"label {label!r} not found on screen:\n{screen}")
    col, row = pos
    cs.click(col + offset, row)
    time.sleep(0.15)


# ---------------------------------------------------------------------------
# SMTP helpers
# ---------------------------------------------------------------------------

def smtp_read(f):
    lines = []
    while True:
        line = f.readline().decode("utf-8", "replace").rstrip("\r\n")
        lines.append(line)
        if len(line) < 4 or line[3] != "-":
            return lines


def send_test_message(port, sender, recipient, subject, body):
    s = socket.create_connection(("127.0.0.1", port), timeout=10)
    f = s.makefile("rwb", buffering=0)
    smtp_read(f)
    msg = (
        f"From: {sender}\r\n"
        f"To: {recipient}\r\n"
        f"Subject: {subject}\r\n"
        "Date: Fri, 25 Dec 2026 12:00:00 +0000\r\n"
        f"Message-ID: <{abs(hash(subject))}@example.com>\r\n"
        "MIME-Version: 1.0\r\n"
        "Content-Type: text/plain; charset=utf-8\r\n"
        "\r\n"
        f"{body}\r\n"
    )
    f.write(b"EHLO tui.test\r\n")
    smtp_read(f)
    f.write(f"MAIL FROM:<{sender}>\r\n".encode())
    smtp_read(f)
    f.write(f"RCPT TO:<{recipient}>\r\n".encode())
    smtp_read(f)
    f.write(b"DATA\r\n")
    smtp_read(f)
    f.write(msg.encode() + b".\r\n")
    smtp_read(f)
    f.write(b"QUIT\r\n")
    try:
        smtp_read(f)
    except Exception:
        pass
    f.close()
    s.close()


RELAY_RECEIVED = []
RELAY_LOCK = threading.Lock()


class RelayHandler(socketserver.StreamRequestHandler):
    def handle(self):
        try:
            self._handle()
        except (ConnectionResetError, BrokenPipeError, OSError):
            pass

    def _handle(self):
        self.wfile.write(b"220 localhost ESMTP mock\r\n")
        while True:
            line = self.rfile.readline()
            if not line:
                break
            text = line.decode("utf-8", "replace").rstrip("\r\n")
            upper = text.upper()
            if upper.startswith("EHLO") or upper.startswith("HELO"):
                self.wfile.write(b"250-localhost\r\n250 SIZE 10485760\r\n")
            elif upper.startswith("MAIL FROM:"):
                self.sender = text[10:].strip()
                self.wfile.write(b"250 OK\r\n")
            elif upper.startswith("RCPT TO:"):
                if not hasattr(self, "rcpts"):
                    self.rcpts = []
                self.rcpts.append(text[8:].strip())
                self.wfile.write(b"250 OK\r\n")
            elif upper == "DATA":
                self.wfile.write(b"354 End data with <CR><LF>.<CR><LF>\r\n")
                chunks = []
                while True:
                    dl = self.rfile.readline()
                    if not dl or dl in (b".\r\n", b".\n"):
                        break
                    chunks.append(dl)
                with RELAY_LOCK:
                    RELAY_RECEIVED.append({"sender": getattr(self, "sender", ""), "rcpts": getattr(self, "rcpts", [])[:], "data": b"".join(chunks)})
                self.wfile.write(b"250 OK\r\n")
            elif upper == "RSET":
                self.sender = ""
                self.rcpts = []
                self.wfile.write(b"250 OK\r\n")
            elif upper == "QUIT":
                self.wfile.write(b"221 Bye\r\n")
                break
            else:
                self.wfile.write(b"250 OK\r\n")


class RelayServer(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True

def launch_tui(exe, cwd, data_dir):
    args = [
        str(exe),
        "--tui",
        "--baseappdatapath", str(data_dir),
        f"--urls=http://127.0.0.1:{WEB_PORT}",
        f"--smtpport={SMTP_PORT}",
        f"--imapport={IMAP_PORT}",
        f"--pop3port={POP3_PORT}",
        "--relaysmtpserver=127.0.0.1",
        f"--relaysmtpport={RELAY_PORT}",
        "--relaytlsmode=None",
    ]
    # Do not redirect stdout/stderr: both Terminal.Gui and the Rust TUI require a real console.
    proc = subprocess.Popen(args, cwd=str(cwd), creationflags=CREATE_NEW_CONSOLE)
    cs = ConsoleSession(proc)
    return proc, cs


def prepare_tui(proc, cs, timeout=120):
    screen = wait_for(cs, proc, "F10 Quit", timeout=timeout)
    cs.resize(130, 46)
    time.sleep(0.6)
    cs.send_key(VK["f5"])
    time.sleep(0.5)
    screen = wait_for(cs, proc, "Messages:", timeout=20)
    return screen


def terminate_tui(proc, cs):
    try:
        if cs:
            cs.close()
    except Exception:
        pass
    if proc.poll() is None:
        try:
            proc.terminate()
            proc.wait(timeout=3)
        except Exception:
            try:
                proc.kill()
            except Exception:
                pass


def read_saved_json(data_dir):
    path = Path(data_dir) / "appsettings.json"
    if not path.is_file():
        return None
    try:
        return json.loads(path.read_text(encoding="utf-8-sig"))
    except Exception:
        return None


def wait_saved(data_dir, predicate, timeout=12):
    deadline = time.time() + timeout
    last = None
    while time.time() < deadline:
        last = read_saved_json(data_dir)
        if isinstance(last, dict) and predicate(last):
            return last
        time.sleep(0.25)
    return last


def toggle_errors_only(cs, screen, label):
    pos = find_text(screen, "Errors Only")
    if pos is not None:
        cs.click(pos[0] + 2, pos[1])
        return
    # Terminal.Gui draws the checkbox starting at searchField right + 2; on wider
    # consoles its label is partially clipped by the details panel. Click the visible
    # checkbox cells just left of the details panel edge.
    sp = find_text(screen, "Search:")
    if sp is None:
        raise AssertionError("Search label missing")
    line_width = max(len(l) for l in screen.splitlines()) if screen else 130
    content_w = line_width - 2
    x = sp[0] + 8 + int(content_w * 0.30) + 4
    detail_x = sp[0] + int(content_w * 0.40) + 1
    if x >= detail_x:
        x = detail_x - 2
    cs.click(x, sp[1])


def read_file_tail(data_dir):
    return ""


# ---------------------------------------------------------------------------
# Scenario
# ---------------------------------------------------------------------------

def run_scenario(label, exe, cwd, tmp_root, mode="full"):
    data_dir = tmp_root / f"tui-{label}"
    data_dir.mkdir(parents=True, exist_ok=True)
    proc, cs = launch_tui(exe, cwd, data_dir)
    result = {"screens": {}, "errors": [], "saved_json": None}
    try:
        screen = prepare_tui(proc, cs)
        result["screens"]["main_initial"] = screen
        expected_main = ["Messages", "Sessions", "Messages: 0/0", "Search:", "Delete", "Compose", "Subject", "Message", "Headers", "Parts", "Attachments", "Raw Source", "F1 Help", "F5 Refresh", "F9 Settings", "F10 Quit", "smtp4dev 3.3.0-dev"]
        check(f"[{label}] TUI main screen renders tabs/status/list/details", all(t in screen for t in expected_main), screen[:500])

        # F1 help dialog
        cs.send_key(VK["f1"])
        screen = wait_for(cs, proc, "Keyboard Shortcuts:", timeout=10)
        result["screens"]["help"] = screen
        check(f"[{label}] F1 help contains shortcut list", all(t in screen for t in ["Show this help", "Refresh current tab", "Open settings", "Quit application", "Enter - View details"]))
        cs.send_key(VK["enter"])
        wait_for(cs, proc, "Keyboard Shortcuts:", timeout=10, absent=True)

        # Receive two messages while TUI runs, then refresh with F5.
        send_test_message(SMTP_PORT, "alice@example.com", "bob@example.com", "Hello TUI", "Hello body text")
        time.sleep(0.25)
        send_test_message(SMTP_PORT, "carol@example.com", "dave@example.com", "Second Message", "Second body")
        time.sleep(0.5)
        cs.send_key(VK["f5"])
        screen = wait_for(cs, proc, "Messages: 2/2", timeout=15)
        result["screens"]["messages_two"] = screen
        check(f"[{label}] F5 shows received messages with From/Subject", all(t in screen for t in ["alice@example.com", "carol@example.com", "Messages: 2/2"]), screen[:700])

        # Select Hello TUI row by clicking it, verify overview/body details.
        click_text(cs, screen, "alice@example.com")
        screen = wait_for(cs, proc, "Subject: Hello TUI", timeout=10)
        result["screens"]["message_detail"] = screen
        check(f"[{label}] message detail overview shows From/To/Date/Size/body", all(t in screen for t in ["From: alice@example.com", "To: bob@example.com", "Subject: Hello TUI", "Hello body text", "Unread:"]), screen[:600])

        # Search filters live and restores when cleared.
        field_click(cs, screen, "Search:", offset=12)
        cs.send_text("Second")
        screen = wait_for(cs, proc, "Messages: 1/2", timeout=10)
        check(f"[{label}] message search filters list", "carol@example.com" in screen and "Messages: 1/2" in screen)
        for _ in range(6):
            cs.send_key(VK["back"])
        screen = wait_for(cs, proc, "Messages: 2/2", timeout=10)
        check(f"[{label}] clearing message search restores list", "alice@example.com" in screen and "carol@example.com" in screen)

        # Select Hello TUI again after filtering and walk detail tabs by clicking tab headers.
        click_text(cs, screen, "alice@example.com")
        screen = wait_for(cs, proc, "Subject: Hello TUI", timeout=10)
        for tab, expect in [
            ("Headers", ["Header", "Subject", "Hello TUI", "From", "alice@example.com"]),
            ("Parts", ["Message structure (from headers):", "Content-Type: text/plain; charset=utf-8"]),
            ("Attachments", ["No attachments"]),
            ("Raw Source", ["Subject: Hello TUI", "MIME-Version: 1.0"]),
            ("Message", ["From: alice@example.com", "Hello body text"]),
        ]:
            pos = find_text(screen, tab)
            if pos is None:
                result["errors"].append(f"tab label {tab} missing")
                break
            cs.click(pos[0] + 1, pos[1])
            time.sleep(0.35)
            screen = cs.read()
            result["screens"][f"detail_{tab}"] = screen
            ok_tab = all(t in screen for t in expect)
            check(f"[{label}] Message detail tab {tab}", ok_tab, "" if ok_tab else screen)

        # Compose via relay.
        with RELAY_LOCK:
            RELAY_RECEIVED.clear()
        click_text(cs, screen, "Compose", offset=2)
        screen = wait_for(cs, proc, "Compose Message", timeout=10)
        result["screens"]["compose"] = screen
        check(f"[{label}] Compose dialog shows From default and fields", all(t in screen for t in ["Compose Message", "From:", "To:", "Subject", "Body:", "test@example.com", "Send", "Cancel"]))
        field_click(cs, screen, "To:", offset=10, last=True)
        cs.send_text("dest@example.com")
        field_click(cs, screen, "Subject", offset=12, last=True)
        cs.send_text("TUI Compose")
        field_click(cs, screen, "Body:", offset=10, last=True)
        cs.send_text("compose body")
        screen = cs.read()
        click_text(cs, screen, "Send", offset=1)
        screen = wait_for(cs, proc, "Message sent successfully!", timeout=20)
        result["screens"]["compose_success"] = screen
        check(f"[{label}] Compose success message shown", "Message sent successfully!" in screen or "Success" in screen)
        time.sleep(0.3)
        with RELAY_LOCK:
            got = list(RELAY_RECEIVED)
        ok_relay = any(
            ("dest@example.com" in " ".join(m["rcpts"]) or "dest@example.com" in m["sender"])
            and b"TUI Compose" in m["data"]
            for m in got
        )
        check(f"[{label}] Compose delivered through relay SMTP server", ok_relay, f"received={len(got)}")
        check(f"[{label}] Compose does not add message to captured list", "Messages: 2/2" in screen)
        cs.send_key(VK["enter"])
        wait_for(cs, proc, "Message sent successfully!", timeout=10, absent=True)
        screen = cs.read()

        # Delete selected message using the Delete button + confirmation dialog.
        click_text(cs, screen, "alice@example.com")
        wait_for(cs, proc, "Subject: Hello TUI", timeout=10)
        screen = cs.read()
        click_text(cs, screen, "Delete", offset=2)
        screen = wait_for(cs, proc, "Delete Message", timeout=10)
        result["screens"]["delete_confirm"] = screen
        check(f"[{label}] Delete confirmation names message", "Delete message 'Hello TUI'?" in screen)
        click_text(cs, screen, "Yes", offset=0)
        screen = wait_for(cs, proc, "Messages: 1/1", timeout=10)
        result["screens"]["after_delete"] = screen
        check(f"[{label}] Delete removes message and refreshes list", "alice@example.com" not in screen and "carol@example.com" in screen, screen[:700])

        # Sessions tab via clicking the tab header.
        pos = find_text(screen, "Sessions", max_row=2)
        if pos is None:
            result["errors"].append("Sessions tab not found")
        else:
            cs.click(pos[0] + 2, pos[1])
        time.sleep(0.4)
        cs.send_key(VK["f5"])
        screen = wait_for(cs, proc, "Sessions: 2/2", timeout=10)
        result["screens"]["sessions"] = screen
        check(f"[{label}] Sessions tab shows session list and details/log", all(t in screen for t in ["Sessions: 2/2", "Session Details:", "Client:", "Start:", "Session Log:", "Messages:"]), screen[:1000])

        # Errors Only filter toggles (reference layout clips the label at this width).
        toggle_errors_only(cs, screen, label)
        screen = wait_for(cs, proc, "Sessions: 0/2", timeout=10)
        check(f"[{label}] Errors Only filters out successful sessions", "Sessions: 0/2" in screen)
        toggle_errors_only(cs, screen, label)
        screen = wait_for(cs, proc, "Sessions: 2/2", timeout=10)
        check(f"[{label}] Errors Only toggle restores sessions", "Sessions: 2/2" in screen)

        # Session search filters live.
        field_click(cs, screen, "Search:", offset=12)
        cs.send_text("nomatch")
        screen = wait_for(cs, proc, "Sessions: 0/2", timeout=10)
        check(f"[{label}] session search filters", "Sessions: 0/2" in screen)
        for _ in range(7):
            cs.send_key(VK["back"])
        screen = wait_for(cs, proc, "Sessions: 2/2", timeout=10)

        # Settings dialog.
        cs.send_key(VK["f9"])
        screen = wait_for(cs, proc, "SMTP Server Settings", timeout=10)
        result["screens"]["settings"] = screen
        initial_sections = ["Settings", "SMTP Server Settings", "IMAP/POP3 Settings", "TLS/Security Settings", "Authentication Settings", "Storage Settings", "Message Processing Settings", "Manage Users", "Manage Mailboxes", "Save", "Cancel"]
        check(f"[{label}] Settings dialog exposes sections and buttons", all(t in screen for t in initial_sections), screen[:1200])
        field_click(cs, screen, "Hostname:", offset=30)
        cs.send_key(VK["end"])
        cs.send_text("-tui")
        time.sleep(0.2)
        screen = cs.read()
        check(f"[{label}] Settings hostname field accepts typing", "-tui" in screen)

        # Manage Users -> Add User -> validation.
        click_text(cs, screen, "Manage Users", offset=2)
        screen = wait_for(cs, proc, "Add User", timeout=10)
        result["screens"]["users"] = screen
        check(f"[{label}] Manage Users dialog opens", "Manage Users" in screen and "Close" in screen)
        pos = find_text(screen, "Add User")
        cs.click(pos[0] + 2, pos[1])
        screen = wait_for(cs, proc, "Username:", timeout=10)
        result["screens"]["add_user"] = screen
        check(f"[{label}] Add User dialog fields visible", "Password:" in screen and "OK" in screen and "Cancel" in screen)
        click_text(cs, screen, "OK", offset=1)
        screen = wait_for(cs, proc, "Username and password are required", timeout=10)
        check(f"[{label}] Add User validates required fields", "Username and password are required" in screen)
        cs.send_key(VK["enter"])
        screen = wait_for(cs, proc, "Username and password are required", timeout=10, absent=True)
        if mode == "ui":
            # Cancel the Add User dialog without saving (reference UI stays responsive).
            pos = find_text(screen, "Cancel", occurrence=0)
            cs.click(pos[0] + 1, pos[1])
            screen = wait_for(cs, proc, "Username:", timeout=10, absent=True)
            check(f"[{label}] Add User Cancel closes the dialog", "Username:" not in screen and "Manage Users" in screen)
            pos = find_text(screen, "Close")
            cs.click(pos[0] + 1, pos[1])
            screen = wait_for(cs, proc, "Close", timeout=10, absent=True)
            screen = wait_for(cs, proc, "SMTP Server Settings", timeout=10)
            check(f"[{label}] Users dialog closes back to Settings", "SMTP Server Settings" in screen)
        else:
            click_text(cs, screen, "Username:", offset=18, last=True)
            cs.send_text("tuiuser")
            click_text(cs, screen, "Password:", offset=18, last=True)
            cs.send_text("tuipass")
            screen = cs.read()
            click_text(cs, screen, "OK", offset=1)
            screen = wait_for(cs, proc, "tuiuser", timeout=10)
            screen = wait_for(cs, proc, "Username:", timeout=10, absent=True)
            result["screens"]["users_after_add"] = screen
            check(f"[{label}] Added user appears in Users list", "tuiuser" in screen)
            pos = find_text(screen, "Close")
            cs.click(pos[0] + 1, pos[1])
            screen = wait_for(cs, proc, "Close", timeout=10, absent=True)
            screen = wait_for(cs, proc, "SMTP Server Settings", timeout=10)
            check(f"[{label}] Users dialog closes back to Settings", "SMTP Server Settings" in screen)

        # Manage Mailboxes -> Add Mailbox -> validation.
        click_text(cs, screen, "Manage Mailboxes", offset=2)
        screen = wait_for(cs, proc, "Add Mailbox", timeout=10)
        pos = find_text(screen, "Add Mailbox")
        cs.click(pos[0] + 2, pos[1])
        screen = wait_for(cs, proc, "Mailbox Name:", timeout=10)
        result["screens"]["add_mailbox"] = screen
        check(f"[{label}] Add Mailbox dialog fields visible", "Recipient Pattern:" in screen and "OK" in screen and "Cancel" in screen)
        click_text(cs, screen, "OK", offset=1)
        screen = wait_for(cs, proc, "Name and pattern are required", timeout=10)
        check(f"[{label}] Add Mailbox validates required fields", "Name and pattern are required" in screen)
        cs.send_key(VK["enter"])
        screen = wait_for(cs, proc, "Name and pattern are required", timeout=10, absent=True)
        if mode == "ui":
            pos = find_text(screen, "Cancel", occurrence=0)
            cs.click(pos[0] + 1, pos[1])
            screen = wait_for(cs, proc, "Mailbox Name:", timeout=10, absent=True)
            check(f"[{label}] Add Mailbox Cancel closes the dialog", "Mailbox Name:" not in screen and "Manage Mailboxes" in screen)
            pos = find_text(screen, "Close")
            cs.click(pos[0] + 1, pos[1])
            screen = wait_for(cs, proc, "Close", timeout=10, absent=True)
            screen = wait_for(cs, proc, "SMTP Server Settings", timeout=10)
            click_text(cs, screen, "Cancel", offset=1)
            screen = wait_for(cs, proc, "SMTP Server Settings", timeout=10, absent=True)
            check(f"[{label}] Settings Cancel closes the dialog", "SMTP Server Settings" not in screen)
            cs.send_key(VK["f10"])
            try:
                proc.wait(timeout=8)
                exited = True
            except subprocess.TimeoutExpired:
                exited = False
                proc.terminate()
            check(f"[{label}] F10 quits the TUI process", exited, f"code={proc.returncode}")
            return result
        else:
            click_text(cs, screen, "Mailbox Name:", offset=24, last=True)
            cs.send_text("TuiBox")
            click_text(cs, screen, "Recipient Pattern:", offset=24, last=True)
            cs.send_text("tui@example.com")
            screen = cs.read()
            click_text(cs, screen, "OK", offset=1)
            screen = wait_for(cs, proc, "TuiBox", timeout=10)
            screen = wait_for(cs, proc, "Mailbox Name:", timeout=10, absent=True)
            result["screens"]["mailboxes_after_add"] = screen
            check(f"[{label}] Added mailbox appears in Mailboxes list", "TuiBox (tui@example.com)" in screen)
            pos = find_text(screen, "Close")
            cs.click(pos[0] + 1, pos[1])
            screen = wait_for(cs, proc, "Close", timeout=10, absent=True)
            screen = wait_for(cs, proc, "SMTP Server Settings", timeout=10)

        # Save settings and verify saved JSON.
        click_text(cs, screen, "Save", offset=1)
        screen = wait_for(cs, proc, "Settings have been saved successfully.", timeout=10)
        result["screens"]["settings_saved"] = screen
        check(f"[{label}] Save shows confirmation with restart note", "Note: Server restart required for changes to take effect." in screen)
        cs.send_key(VK["enter"])
        screen = wait_for(cs, proc, "SMTP Server Settings", timeout=10, absent=True)
        screen = cs.read()
        saved = read_saved_json(data_dir)
        result["saved_json"] = saved
        check(f"[{label}] TUI settings save writes only ServerOptions and RelayOptions to appsettings.json", isinstance(saved, dict) and set(saved.keys()) == {"ServerOptions", "RelayOptions"}, str(sorted(saved.keys())) if isinstance(saved, dict) else "missing")
        if isinstance(saved, dict):
            so = saved.get("ServerOptions", {})
            ro = saved.get("RelayOptions", {})
            check(f"[{label}] saved settings contain edited hostname", str(so.get("HostName", "")).endswith("-tui"), str(so.get("HostName")))
            users = so.get("Users") or []
            check(f"[{label}] saved settings contain added user with DefaultMailbox", any(u.get("Username") == "tuiuser" and u.get("Password") == "tuipass" and u.get("DefaultMailbox") == "Default" for u in users), str(users))
            mbs = so.get("Mailboxes") or []
            check(f"[{label}] saved settings contain added mailbox", any(m.get("Name") == "TuiBox" and m.get("Recipients") == "tui@example.com" for m in mbs), str(mbs))
            check(f"[{label}] saved relay settings match CLI options", ro.get("SmtpServer") == "127.0.0.1" and ro.get("SmtpPort") == RELAY_PORT and ro.get("TlsMode") == 0, str(ro))
            check(f"[{label}] saved TLS enums are numeric and SMTP port from CLI is preserved", so.get("Port") == SMTP_PORT and so.get("TlsMode") == 1, f"Port={so.get('Port')} TlsMode={so.get('TlsMode')}")

        # Quit with F10.
        cs.send_key(VK["f10"])
        try:
            proc.wait(timeout=8)
            exited = True
        except subprocess.TimeoutExpired:
            exited = False
            proc.terminate()
        check(f"[{label}] F10 quits the TUI process", exited, f"code={proc.returncode}")
    except Exception as e:
        result["errors"].append(f"{type(e).__name__}: {e}")
        try:
            result["screens"]["failure"] = cs.read()
        except Exception:
            pass
        raise
    finally:
        terminate_tui(proc, cs)
    return result


def run_ref_persist(tmp_root):
    """Builds the same persisted settings state as the Rust full scenario.

    The reference TUI freezes after SaveSettings(...).Wait() on the UI thread
    (async File.WriteAllTextAsync continuation), although the file has already
    been written. Each step therefore restarts the reference process from the
    data directory with the freshly saved appsettings.json.
    """
    data_dir = tmp_root / "tui-ref-persist"
    data_dir.mkdir(parents=True, exist_ok=True)
    label = "ref-persist"

    # Step 1: add a user via Manage Users -> Add User -> OK (saves immediately).
    proc, cs = launch_tui(REF_EXE, REF_CWD, data_dir)
    try:
        screen = prepare_tui(proc, cs)
        cs.send_key(VK["f9"])
        screen = wait_for(cs, proc, "SMTP Server Settings", timeout=10)
        click_text(cs, screen, "Manage Users", offset=2)
        screen = wait_for(cs, proc, "Add User", timeout=10)
        pos = find_text(screen, "Add User")
        cs.click(pos[0] + 2, pos[1])
        screen = wait_for(cs, proc, "Username:", timeout=10)
        click_text(cs, screen, "Username:", offset=18, last=True)
        cs.send_text("tuiuser")
        click_text(cs, screen, "Password:", offset=18, last=True)
        cs.send_text("tuipass")
        screen = cs.read()
        click_text(cs, screen, "OK", offset=1)
        saved = wait_saved(data_dir, lambda j: any(u.get("Username") == "tuiuser" for u in (j.get("ServerOptions", {}).get("Users") or [])))
        ok = isinstance(saved, dict) and any(u.get("Username") == "tuiuser" and u.get("Password") == "tuipass" and u.get("DefaultMailbox") == "Default" for u in (saved.get("ServerOptions", {}).get("Users") or []))
        check(f"[{label}] Add User OK writes appsettings.json with user and DefaultMailbox", ok, str(saved.get("ServerOptions", {}).get("Users") if isinstance(saved, dict) else saved))
    finally:
        terminate_tui(proc, cs)

    # Step 2: edit Hostname and Save in Settings.
    proc, cs = launch_tui(REF_EXE, REF_CWD, data_dir)
    try:
        screen = prepare_tui(proc, cs)
        cs.send_key(VK["f9"])
        screen = wait_for(cs, proc, "SMTP Server Settings", timeout=10)
        field_click(cs, screen, "Hostname:", offset=30)
        cs.send_key(VK["end"])
        cs.send_text("-tui")
        time.sleep(0.2)
        screen = cs.read()
        click_text(cs, screen, "Save", offset=1)
        saved = wait_saved(data_dir, lambda j: str(j.get("ServerOptions", {}).get("HostName", "")).endswith("-tui"))
        ok = isinstance(saved, dict) and str(saved.get("ServerOptions", {}).get("HostName", "")).endswith("-tui")
        check(f"[{label}] Settings Save writes edited HostName", ok, str(saved.get("ServerOptions", {}).get("HostName") if isinstance(saved, dict) else saved))
    finally:
        terminate_tui(proc, cs)

    # Step 3: add a mailbox via Manage Mailboxes -> Add Mailbox -> OK.
    proc, cs = launch_tui(REF_EXE, REF_CWD, data_dir)
    try:
        screen = prepare_tui(proc, cs)
        cs.send_key(VK["f9"])
        screen = wait_for(cs, proc, "SMTP Server Settings", timeout=10)
        click_text(cs, screen, "Manage Mailboxes", offset=2)
        screen = wait_for(cs, proc, "Add Mailbox", timeout=10)
        pos = find_text(screen, "Add Mailbox")
        cs.click(pos[0] + 2, pos[1])
        screen = wait_for(cs, proc, "Mailbox Name:", timeout=10)
        click_text(cs, screen, "Mailbox Name:", offset=24, last=True)
        cs.send_text("TuiBox")
        click_text(cs, screen, "Recipient Pattern:", offset=24, last=True)
        cs.send_text("tui@example.com")
        screen = cs.read()
        click_text(cs, screen, "OK", offset=1)
        saved = wait_saved(data_dir, lambda j: any(m.get("Name") == "TuiBox" for m in (j.get("ServerOptions", {}).get("Mailboxes") or [])))
        ok = isinstance(saved, dict) and any(m.get("Name") == "TuiBox" and m.get("Recipients") == "tui@example.com" for m in (saved.get("ServerOptions", {}).get("Mailboxes") or []))
        check(f"[{label}] Add Mailbox OK writes appsettings.json with mailbox", ok, str(saved.get("ServerOptions", {}).get("Mailboxes") if isinstance(saved, dict) else saved))
    finally:
        terminate_tui(proc, cs)

    final = read_saved_json(data_dir)
    check(f"[{label}] final appsettings.json has only ServerOptions and RelayOptions", isinstance(final, dict) and set(final.keys()) == {"ServerOptions", "RelayOptions"}, str(sorted(final.keys())) if isinstance(final, dict) else "missing")
    return final

def main():
    tmp_root = Path(tempfile.mkdtemp(prefix="smtp4dev-tui-"))
    print(f"temp dir: {tmp_root}", flush=True)
    server = RelayServer(("127.0.0.1", RELAY_PORT), RelayHandler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    ref_result = None
    ref_persist = None
    rust_result = None
    try:
        print("=== reference UI scenario ===", flush=True)
        try:
            ref_result = run_scenario("ref-ui", REF_EXE, REF_CWD, tmp_root, mode="ui")
        except Exception as e:
            print("REFERENCE UI SCENARIO ABORTED:", e, flush=True)
            failures.append("reference UI scenario aborted")
        print("=== reference persistence steps ===", flush=True)
        try:
            ref_persist = run_ref_persist(tmp_root)
        except Exception as e:
            print("REFERENCE PERSIST SCENARIO ABORTED:", e, flush=True)
            failures.append("reference persist scenario aborted")
        print("=== rust full scenario ===", flush=True)
        try:
            rust_result = run_scenario("rust", RUST_EXE, RUST_CWD, tmp_root, mode="full")
        except Exception as e:
            print("RUST SCENARIO ABORTED:", e, flush=True)
            failures.append("rust scenario aborted")
    finally:
        server.shutdown()
        server.server_close()

    if ref_persist and rust_result and isinstance(rust_result.get("saved_json"), dict):
        a, b = ref_persist, rust_result.get("saved_json")
        if isinstance(a, dict) and isinstance(b, dict):
            diffs = []
            for section in sorted(set(a.keys()) | set(b.keys())):
                sa, sb = a.get(section), b.get(section)
                if isinstance(sa, dict) and isinstance(sb, dict):
                    for k in sorted(set(sa.keys()) | set(sb.keys())):
                        if sa.get(k) != sb.get(k):
                            diffs.append(f"{section}.{k}: ref={sa.get(k)!r} rust={sb.get(k)!r}")
                elif sa != sb:
                    diffs.append(f"{section}: ref={sa!r} rust={sb!r}")
            check("TUI-written appsettings.json semantically identical between reference and Rust", not diffs, "; ".join(diffs[:18]))

    if failures:
        print(f"\nRESULT: {len(failures)} FAILURE(S): {failures}")
        sys.exit(1)
    print("\nRESULT: ALL PASS")


if __name__ == "__main__":
    main()
