"""Base-path hosting parity against smtp4dev 3.21.0.

Starts both binaries with ``--basepath=/smtp4dev`` (the IIS virtual-directory
scenario) and compares redirects/status codes for the UI root, index and API.
"""
import json
import os
import subprocess
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
REF_EXE = Path(os.environ.get("REF_EXE", str(Path(tempfile.gettempdir()) / "smtp4dev-3.21.0-release" / "smtp4dev.exe")))
RUST_EXE = Path(os.environ.get("RUST_EXE", str(Path(tempfile.gettempdir()) / "smtp4dev-target" / "release" / "smtp4dev.exe")))
RUST_CWD = Path(os.environ.get("RUST_CWD", str(ROOT)))
BASE = "/smtp4dev"

failures = []


def check(name, condition, detail=""):
    if condition:
        print(f"PASS {name}")
    else:
        print(f"FAIL {name} :: {detail}")
        failures.append(name)


def free_port():
    import socket
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


opener = urllib.request.build_opener(NoRedirect)


def request(port, path):
    try:
        resp = opener.open(f"http://127.0.0.1:{port}{path}", timeout=10)
        body = resp.read()
        return resp.status, resp.headers.get("Location"), resp.headers.get("Content-Type", ""), body
    except urllib.error.HTTPError as exc:
        return exc.code, exc.headers.get("Location"), exc.headers.get("Content-Type", ""), exc.read()


def start(exe, cwd, label, port):
    temp = Path(tempfile.mkdtemp(prefix=f"basepath-{label}-"))
    env = os.environ.copy()
    appdata = temp / "appdata"
    appdata.mkdir()
    env["APPDATA"] = str(appdata)
    args = [
        str(exe), f"--baseappdatapath={temp / 'data'}", f"--urls=http://127.0.0.1:{port}",
        f"--basepath={BASE}", "--smtpport=0", "--imapport=0", "--pop3port=0",
    ]
    log_path = temp / "server.log"
    log = log_path.open("wb")
    process = subprocess.Popen(args, cwd=str(cwd), stdout=log, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL, env=env)
    deadline = time.time() + 120
    while time.time() < deadline:
        try:
            if request(port, f"{BASE}/api/Version")[0] == 200:
                return process, log, temp
        except Exception:
            pass
        if process.poll() is not None:
            break
        time.sleep(0.2)
    log.close()
    raise RuntimeError(f"{label} did not become ready:\n{log_path.read_text(errors='replace')}")


if not REF_EXE.is_file():
    raise SystemExit(f"Reference binary not found: {REF_EXE}")
if not RUST_EXE.is_file():
    raise SystemExit(f"Rust binary not found: {RUST_EXE}")

ref_port, rust_port = free_port(), free_port()
ref = start(REF_EXE, REF_EXE.parent, "ref", ref_port)
rust = start(RUST_EXE, RUST_CWD, "rust", rust_port)
try:
    for path in ("/", BASE):
        r_status, r_loc, _, _ = request(ref_port, path)
        s_status, s_loc, _, _ = request(rust_port, path)
        check(f"GET {path} redirect matches", (r_status, r_loc) == (s_status, s_loc), f"ref=({r_status},{r_loc}) rust=({s_status},{s_loc})")
        check(f"GET {path} redirects to {BASE}/", s_status == 301 and s_loc == f"{BASE}/", f"rust=({s_status},{s_loc})")

    for path in (f"{BASE}/", f"{BASE}/index.html"):
        r_status, _, r_ct, _ = request(ref_port, path)
        s_status, _, s_ct, body = request(rust_port, path)
        check(f"GET {path} status matches", (r_status, s_status) == (200, 200), f"ref={r_status} rust={s_status}")
        check(f"GET {path} is HTML", "text/html" in r_ct and "text/html" in s_ct, f"ref={r_ct!r} rust={s_ct!r}")
        check(f"GET {path} serves GPUI UI", b"smtp4dev_gpui_web.js" in body, "missing GPUI bundle reference")

    r_status, _, r_ct, r_body = request(ref_port, f"{BASE}/api/Version")
    s_status, _, s_ct, s_body = request(rust_port, f"{BASE}/api/Version")
    check(f"GET {BASE}/api/Version matches", r_status == s_status == 200 and json.loads(r_body) == json.loads(s_body), f"ref={r_body!r} rust={s_body!r}")

    for path in (f"{BASE}/does-not-exist", f"{BASE}/gpui", f"{BASE}/gpui.html", "/assets/gpui-web/smtp4dev_gpui_web.js"):
        r_status, _, _, _ = request(ref_port, path)
        s_status, _, _, _ = request(rust_port, path)
        check(f"GET {path} 404 matches", r_status == s_status == 404, f"ref={r_status} rust={s_status}")

    js_path = f"{BASE}/assets/gpui-web/smtp4dev_gpui_web.js"
    s_status, _, _, js_body = request(rust_port, js_path)
    check(f"GET {js_path} serves WASM JS bundle", s_status == 200 and len(js_body) > 1000, f"status={s_status} len={len(js_body)}")
    wasm_path = f"{BASE}/assets/gpui-web/smtp4dev_gpui_web_bg.wasm"
    s_status, _, _, wasm_body = request(rust_port, wasm_path)
    check(f"GET {wasm_path} serves WASM bundle", s_status == 200 and len(wasm_body) > 1_000_000, f"status={s_status} len={len(wasm_body)}")
finally:
    for process, log, _ in (ref, rust):
        try:
            process.kill()
        except Exception:
            pass
        try:
            log.close()
        except Exception:
            pass

if failures:
    print(f"\nRESULT: {len(failures)} FAILURE(S): {failures}")
    raise SystemExit(1)
print("\nRESULT: ALL PASS")
