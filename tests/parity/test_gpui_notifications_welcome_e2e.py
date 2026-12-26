#!/usr/bin/env python3
"""Headless Edge E2E for the first-run getting started dialog and browser notifications."""
import base64
import json
import os
import smtplib
import subprocess
import sys
import tempfile
import time
import urllib.parse
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import test_gpui_html_preview_e2e as preview
from test_gpui_attachment_e2e import Cdp, EDGE_EXE, check, failures, free_port, start_edge, wait_gpui, get_server_settings

ROOT = Path(__file__).resolve().parents[2]
RUST_EXE = Path(os.environ.get("RUST_EXE", str(Path(tempfile.gettempdir()) / "smtp4dev-target-lock" / "debug" / "smtp4dev.exe")))
RUST_CWD = Path(os.environ.get("RUST_CWD", str(ROOT)))

MOCK_NOTIFICATION = r"""
window.__notifications = [];
window.__notificationRequests = 0;
window.__permission = 'default';
class MockNotification {
  static get permission() { return window.__permission; }
  static requestPermission() {
    window.__notificationRequests++;
    window.__permission = 'granted';
    return Promise.resolve('granted');
  }
  constructor(title, options = {}) {
    this.title = title;
    this.options = options;
    this.onclick = null;
    this.onclose = null;
    window.__notifications.push(this);
    window.__lastNotification = this;
  }
  close() {
    window.__closedNotifications = (window.__closedNotifications || 0) + 1;
    if (this.onclose) this.onclose(new Event('close'));
  }
}
window.Notification = MockNotification;
"""


def open_cdp_blank(debug_port):
    request = urllib.request.Request(
        f"http://127.0.0.1:{debug_port}/json/new?" + urllib.parse.quote("about:blank", safe=":/?=&"),
        method="PUT",
    )
    with urllib.request.urlopen(request, timeout=10) as response:
        target = json.loads(response.read().decode("utf-8"))
    page = Cdp(target["webSocketDebuggerUrl"], debug_port)
    page.call("Page.enable")
    page.call("Runtime.enable")
    page.call("Page.bringToFront")
    page.call("Network.enable")
    page.call("Emulation.setDeviceMetricsOverride", {"width": 1200, "height": 900, "deviceScaleFactor": 1, "mobile": False})
    return page


def main():
    failures.clear()
    if not RUST_EXE.is_file():
        raise FileNotFoundError(f"Rust server is missing: {RUST_EXE}")
    if not EDGE_EXE.is_file():
        raise FileNotFoundError(f"Edge not found: {EDGE_EXE}")

    temp = Path(tempfile.mkdtemp(prefix="gpui-notifications-e2e-"))
    data_dir = temp / "data"
    data_dir.mkdir()
    appdata = temp / "appdata"
    appdata.mkdir()
    web_port = free_port()
    smtp_port = free_port()
    log_path = temp / "rust.log"
    log = log_path.open("wb")
    env = os.environ.copy()
    env["APPDATA"] = str(appdata)
    proc = subprocess.Popen(
        [str(RUST_EXE), "--baseappdatapath", str(data_dir), f"--urls=http://127.0.0.1:{web_port}",
         f"--smtpport={smtp_port}", "--imapport=0", "--pop3port=0", "--allowremoteconnections-"],
        cwd=str(RUST_CWD), stdout=log, stderr=subprocess.STDOUT, env=env,
    )
    edge = None
    page = None
    try:
        base = f"http://127.0.0.1:{web_port}"
        preview.wait_server(base, proc, log_path)
        debug_port = free_port()
        edge = start_edge(debug_port, temp / "edge-profile")
        page = open_cdp_blank(debug_port)
        page.call("Page.addScriptToEvaluateOnNewDocument", {"source": MOCK_NOTIFICATION})
        page.call("Page.navigate", {"url": base + "/"})
        wait_gpui(page)
        deadline = time.time() + 10
        while time.time() < deadline and not page.evaluate("window.__notificationRequests > 0"):
            time.sleep(0.2)
        check("First-run page requests browser notification permission", page.evaluate("window.__notificationRequests") >= 1,
              repr(page.evaluate("window.__notificationRequests")))
        check("First-run dialog has not been marked seen before any session", page.evaluate("localStorage.getItem('getting-started-seen')") is None,
              repr(page.evaluate("localStorage.getItem('getting-started-seen')")))

        with smtplib.SMTP("127.0.0.1", smtp_port, timeout=20) as smtp:
            smtp.sendmail("alice@example.com", ["bob@example.com"], preview.build_message())
        deadline = time.time() + 15
        while time.time() < deadline and not page.evaluate("window.__notifications.length > 0"):
            time.sleep(0.2)
        notifications = json.loads(page.evaluate("JSON.stringify(window.__notifications.map(n=>({title:n.title, options:n.options, click: typeof n.onclick === 'function', close: typeof n.onclose === 'function'})))"))
        check("New message creates a browser notification", len(notifications) == 1, repr(notifications))
        if notifications:
            n = notifications[0]
            check("Browser notification has the expected title", n["title"] == "smtp4dev: 1 new message(s) received.", repr(n["title"]))
            check("Browser notification body lists the sender and subject", "From: alice@example.com - Real browser HTML preview E2E" in n["options"].get("body", ""), repr(n["options"]))
            check("Browser notification uses the reference tag and handlers", n["options"].get("tag") == "newmessages" and n["options"].get("silent") is False and n["click"] and n["close"], repr(n))
        check("Getting started dialog is marked seen when the session starts", page.evaluate("localStorage.getItem('getting-started-seen')") == "1",
              repr(page.evaluate("localStorage.getItem('getting-started-seen')")))
        # The modal dialog must be gone after the session starts; select the row beneath it.
        time.sleep(1.0)
        page.evaluate("window.__lastNotification.onclick(new Event('click'))")
        deadline = time.time() + 15
        clicked_open = False
        while time.time() < deadline:
            clicked_open = bool(page.evaluate("performance.getEntriesByType('resource').some(e=>e.name.includes('/api/Messages/')&&e.name.includes('/markRead'))"))
            if clicked_open:
                break
            time.sleep(0.2)
        check("Clicking the browser notification opens the new message", clicked_open)
    finally:
        try:
            if page:
                page.close()
        except Exception:
            pass
        if edge is not None and edge.poll() is None:
            edge.terminate()
            edge.wait(timeout=10)
        if proc.poll() is None:
            proc.terminate()
            proc.wait(timeout=5)
        log.close()
    if failures:
        print(f"\nRESULT: {len(failures)} FAILURE(S): {failures}")
        sys.exit(1)
    print("\nRESULT: ALL PASS")


if __name__ == "__main__":
    main()
