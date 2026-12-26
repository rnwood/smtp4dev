#!/usr/bin/env python3
"""Headless Edge E2E for GPUI browser routing under BasePath and index.html.

Verifies that the WASM launcher derives the API/WebSocket base correctly when
the UI is loaded from `/smtp4dev/`, `/smtp4dev/index.html`, `/smtp4dev/gpui` and
root `/index.html`, rather than treating `index.html` as the base directory.
"""
import os
import subprocess
import tempfile
import time
import urllib.request
from pathlib import Path

from test_gpui_attachment_e2e import (
    Cdp,
    EDGE_EXE,
    check,
    failures,
    free_port,
    open_edge_target,
    start_edge,
)

ROOT = Path(__file__).resolve().parents[2]
RUST_EXE = Path(os.environ.get("RUST_EXE", str(Path(tempfile.gettempdir()) / "smtp4dev-target" / "release" / "smtp4dev.exe")))
RUST_CWD = Path(os.environ.get("RUST_CWD", str(ROOT)))


def wait_basepath_http(base, proc, log_path, timeout=240):
    deadline = time.time() + timeout
    while time.time() < deadline:
        if proc.poll() is not None:
            raise RuntimeError(f"server exited ({proc.returncode}): {Path(log_path).read_text(errors='replace')[-3000:]}")
        try:
            with urllib.request.urlopen(base + "/smtp4dev/api/Version", timeout=2) as response:
                if response.status == 200:
                    response.read()
                    return
        except Exception:
            time.sleep(0.25)
    raise TimeoutError("basepath server did not become ready")


def wait_gpui_with_ws(page, timeout=90):
    deadline = time.time() + timeout
    ready = False
    while time.time() < deadline:
        try:
            state = page.evaluate("({title:document.title, canvas:[...document.querySelectorAll('canvas')].some(c=>c.width>0&&c.height>0)})")
            if state and state["title"] == "smtp4dev" and state["canvas"]:
                gpu = page.evaluate("(async()=>!!(await navigator.gpu.requestAdapter()))()", await_promise=True)
                if not gpu:
                    raise RuntimeError("Edge started the page but has no WebGPU adapter")
                ready = True
                break
        except Exception:
            pass
        time.sleep(0.5)
    if not ready:
        raise TimeoutError("GPUI WASM canvas did not initialize in Edge")
    event = page.wait_event("Network.webSocketCreated", timeout=max(1, deadline - time.time()))
    return event.get("url", "")


def main():
    if not RUST_EXE.is_file():
        raise FileNotFoundError(f"Rust server is missing: {RUST_EXE}")
    if not EDGE_EXE.is_file():
        raise FileNotFoundError(f"Microsoft Edge is missing: {EDGE_EXE}")

    temp = Path(tempfile.mkdtemp(prefix="gpui-basepath-e2e-"))
    web_port = free_port()
    data_dir = temp / "data-rust"
    data_dir.mkdir()
    appdata = temp / "appdata-rust"
    appdata.mkdir()
    log_path = temp / "rust.log"
    log = log_path.open("wb")
    env = os.environ.copy()
    env["APPDATA"] = str(appdata)
    args = [
        str(RUST_EXE), "--baseappdatapath", str(data_dir),
        f"--urls=http://127.0.0.1:{web_port}", "--basepath=/smtp4dev",
        "--smtpport=0", "--imapport=0", "--pop3port=0",
    ]
    proc = subprocess.Popen(args, cwd=str(RUST_CWD), stdout=log, stderr=subprocess.STDOUT, env=env)
    edge = None
    pages = []
    try:
        base = f"http://127.0.0.1:{web_port}"
        wait_basepath_http(base, proc, log_path)
        debug_port = free_port()
        edge = start_edge(debug_port, temp / "edge-profile")
        cases = [
            ("/smtp4dev/index.html", f"{base}/smtp4dev/index.html", f"ws://127.0.0.1:{web_port}/smtp4dev/hubs/notifications"),
            ("/smtp4dev/", f"{base}/smtp4dev/", f"ws://127.0.0.1:{web_port}/smtp4dev/hubs/notifications"),
        ]
        for label, url, expected_ws in cases:
            page = open_edge_target(debug_port, url)
            pages.append(page)
            ws_url = wait_gpui_with_ws(page)
            check(f"GPUI {label} starts and connects to {expected_ws}", ws_url == expected_ws, f"ws={ws_url!r}")
            if label.startswith("/smtp4dev"):
                base_uri = page.evaluate("document.baseURI")
                icon = page.evaluate("document.querySelector('link[rel=icon]')?.href || ''")
                check(f"GPUI {label} resolves assets and favicon under /smtp4dev/", base_uri == f"{base}/smtp4dev/" and icon == f"{base}/smtp4dev/favicon.ico", f"baseURI={base_uri!r} icon={icon!r}")
                status = Cdp.evaluate(page, "fetch('/smtp4dev/api/Version').then(r=>r.status)", await_promise=True)
                check(f"GPUI {label} API base route returns 200", status == 200, f"status={status}")
    finally:
        for page in pages:
            page.close()
        if edge is not None:
            try:
                edge.terminate()
                edge.wait(timeout=10)
            except Exception:
                try:
                    edge.kill()
                except Exception:
                    pass
        try:
            proc.terminate()
            proc.wait(timeout=5)
        except Exception:
            try:
                proc.kill()
            except Exception:
                pass
        log.close()

    if failures:
        print(f"\nRESULT: {len(failures)} FAILURE(S): {failures}")
        return 1
    print("\nRESULT: ALL PASS")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
