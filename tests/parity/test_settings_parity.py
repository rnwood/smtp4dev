#!/usr/bin/env python3
"""Settings API edge-case parity against smtp4dev 3.21.0."""
import json
import os
import socket
import subprocess
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
REF_CWD = Path(os.environ.get("REF_CWD", str(Path(tempfile.gettempdir()) / "smtp4dev-3.21.0-release")))
REF_EXE = Path(os.environ.get("REF_EXE", str(REF_CWD / "smtp4dev.exe")))
RUST_EXE = Path(os.environ.get("RUST_EXE", str(Path(tempfile.gettempdir()) / "smtp4dev-target" / "debug" / "smtp4dev.exe")))
RUST_CWD = Path(os.environ.get("RUST_CWD", str(ROOT)))
failures = []


def check(name, passed, detail=""):
    print(("PASS " if passed else "FAIL ") + name + (f" :: {detail}" if detail and not passed else ""), flush=True)
    if not passed:
        failures.append(name)


def free_port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def wait_ready(url, process, log_path, timeout=180):
    deadline = time.time() + timeout
    while time.time() < deadline:
        if process.poll() is not None:
            raise RuntimeError(f"server exited ({process.returncode}): {Path(log_path).read_text(errors='replace')[-2000:]}")
        try:
            with urllib.request.urlopen(url + "/api/Version", timeout=2) as response:
                if response.status == 200:
                    return
        except Exception:
            time.sleep(0.25)
    raise TimeoutError(f"server did not start: {Path(log_path).read_text(errors='replace')[-2000:]}")


def get_server(url):
    with urllib.request.urlopen(url + "/api/Server", timeout=10) as response:
        return json.loads(response.read().decode("utf-8"))


def post_server(url, settings):
    request = urllib.request.Request(
        url + "/api/Server",
        data=json.dumps(settings).encode("utf-8"),
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    try:
        with urllib.request.urlopen(request, timeout=10) as response:
            return response.status, response.read().decode("utf-8", errors="replace")
    except urllib.error.HTTPError as error:
        return error.code, error.read().decode("utf-8", errors="replace")


def start_server(exe, cwd, label, temp, extra_args):
    data_dir = temp / f"data-{label}"
    data_dir.mkdir()
    web_port = free_port()
    log_path = temp / f"{label}.log"
    log = log_path.open("wb")
    args = [
        str(exe), "--baseappdatapath", str(data_dir),
        f"--urls=http://127.0.0.1:{web_port}",
        "--smtpport=0", "--imapport=0", "--pop3port=0",
    ] + extra_args
    env = os.environ.copy()
    # Isolate user appdata for both binaries: the reference writes POST
    # /api/Server settings to %APPDATA%\smtp4dev\appsettings.json even when
    # --baseappdatapath is supplied.
    appdata = temp / f"appdata-{label}"
    appdata.mkdir(exist_ok=True)
    env["APPDATA"] = str(appdata)
    process = subprocess.Popen(args, cwd=str(cwd), stdout=log, stderr=subprocess.STDOUT, env=env)
    url = f"http://127.0.0.1:{web_port}"
    wait_ready(url, process, log_path)
    return process, log, url


def stop(process, log):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait(timeout=5)
    log.close()


def main():
    if not REF_EXE.is_file():
        raise FileNotFoundError(f"reference binary not found: {REF_EXE}")
    if not RUST_EXE.is_file():
        raise FileNotFoundError(f"Rust binary not found: {RUST_EXE}")

    scenarios = [
        ("default", []),
        ("nousersettings", ["--nousersettings"]),
        ("locksettings", ["--locksettings"]),
        ("nousersettings+locksettings", ["--nousersettings", "--locksettings"]),
        ("relaypassword", ["--relaypassword=secret"]),
    ]

    for name, extra in scenarios:
        with tempfile.TemporaryDirectory(prefix=f"smtp4dev-settings-{name}-") as temp_name:
            temp = Path(temp_name)
            processes = []
            try:
                ref_proc, ref_log, ref_url = start_server(REF_EXE, REF_CWD, "ref", temp, extra)
                processes.append((ref_proc, ref_log))
                rust_proc, rust_log, rust_url = start_server(RUST_EXE, RUST_CWD, "rust", temp, extra)
                processes.append((rust_proc, rust_log))

                ref = get_server(ref_url)
                rust = get_server(rust_url)
                check(
                    f"[{name}] settingsAreEditable matches 3.21.0",
                    ref.get("settingsAreEditable") == rust.get("settingsAreEditable"),
                    f"ref={ref.get('settingsAreEditable')} rust={rust.get('settingsAreEditable')}",
                )
                ref_locked = ref.get("lockedSettings") or {}
                rust_locked = rust.get("lockedSettings") or {}
                check(
                    f"[{name}] lockedSettings keys match 3.21.0",
                    set(ref_locked) == set(rust_locked),
                    f"ref_only={sorted(set(ref_locked) - set(rust_locked))} rust_only={sorted(set(rust_locked) - set(ref_locked))}",
                )
                check(
                    f"[{name}] relayPassword visibility matches 3.21.0",
                    ref.get("relayPassword") == rust.get("relayPassword"),
                    f"ref={ref.get('relayPassword')!r} rust={rust.get('relayPassword')!r}",
                )

                if name in ("locksettings", "nousersettings+locksettings"):
                    ref_status, ref_body = post_server(ref_url, ref)
                    rust_status, rust_body = post_server(rust_url, rust)
                    check(
                        f"[{name}] locked settings POST status matches 3.21.0",
                        ref_status == rust_status,
                        f"ref={ref_status} rust={rust_status}",
                    )
                    check(
                        f"[{name}] locked settings POST body matches 3.21.0",
                        ref_body == rust_body,
                        f"ref={ref_body!r} rust={rust_body!r}",
                    )
                if name in ("default", "relaypassword"):
                    ref_changed = dict(ref)
                    rust_changed = dict(rust)
                    if name == "default":
                        ref_changed["port"] = int(ref.get("port") or 0) + 1
                        rust_changed["port"] = int(rust.get("port") or 0) + 1
                    else:
                        ref_changed["relayPassword"] = "different-secret"
                        rust_changed["relayPassword"] = "different-secret"
                    ref_status, ref_body = post_server(ref_url, ref_changed)
                    rust_status, rust_body = post_server(rust_url, rust_changed)
                    check(
                        f"[{name}] locked CLI property POST status matches 3.21.0",
                        ref_status == rust_status,
                        f"ref={ref_status} rust={rust_status}",
                    )
                    check(
                        f"[{name}] locked CLI property POST body matches 3.21.0",
                        ref_body == rust_body,
                        f"ref={ref_body!r} rust={rust_body!r}",
                    )
            finally:
                for process, log in processes:
                    stop(process, log)

    print("\nRESULT:", "ALL PASS" if not failures else f"{len(failures)} FAILURE(S): {failures}")
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
