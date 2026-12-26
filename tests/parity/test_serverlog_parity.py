#!/usr/bin/env python3
"""Server log API parity against smtp4dev 3.21.0.

Compares startup log entries, filter option endpoints and entries emitted by
an SMTP delivery (normalizing only dynamic timestamps, UUIDs, durations,
runtime description, install/data paths and bound ports).
"""
import json
import os
import re
import smtplib
import socket
import subprocess
import tempfile
import time
import urllib.request
from email.message import EmailMessage
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
REF_CWD = Path(os.environ.get("REF_CWD", str(Path(tempfile.gettempdir()) / "smtp4dev-3.21.0-release")))
REF_EXE = Path(os.environ.get("REF_EXE", str(REF_CWD / "smtp4dev.exe")))
RUST_EXE = Path(os.environ.get("RUST_EXE", str(Path(tempfile.gettempdir()) / "smtp4dev-target" / "debug" / "smtp4dev.exe")))
RUST_CWD = Path(os.environ.get("RUST_CWD", str(ROOT)))
failures = []

UUID_RE = re.compile(r"[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}", re.I)
DURATION_RE = re.compile(r"Duration: [0-9.]+ms")
PREFIX_RE = re.compile(r"^\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}\.\d{3} [+-]\d{2}:\d{2} \[[A-Z]{3}\] ")
TS_RE = re.compile(r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,7})?$")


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


def get_json(url, path):
    with urllib.request.urlopen(url + path, timeout=10) as response:
        return json.loads(response.read().decode("utf-8"))


def start_server(exe, cwd, label, temp):
    data_dir = temp / f"data-{label}"
    data_dir.mkdir()
    web, smtp, imap, pop3 = (free_port() for _ in range(4))
    log_path = temp / f"{label}.log"
    log = log_path.open("wb")
    args = [
        str(exe), "--baseappdatapath", str(data_dir),
        f"--urls=http://127.0.0.1:{web}",
        f"--smtpport={smtp}", f"--imapport={imap}", f"--pop3port={pop3}",
    ]
    env = os.environ.copy()
    if label == "rust":
        appdata = temp / "appdata-rust"
        appdata.mkdir(exist_ok=True)
        env["APPDATA"] = str(appdata)
    process = subprocess.Popen(args, cwd=str(cwd), stdout=log, stderr=subprocess.STDOUT, env=env)
    url = f"http://127.0.0.1:{web}"
    wait_ready(url, process, log_path)
    return process, log, {
        "url": url, "smtp": smtp, "imap": imap, "pop3": pop3,
        "web": web, "cwd": str(cwd), "data": str(data_dir),
        "data_parent": str(temp),
    }


def normalize_text(text, endpoint, label):
    text = text.replace(endpoint["cwd"], "<CWD>")
    text = text.replace(endpoint["data"], "<DATA>")
    text = text.replace(str(Path(endpoint["data"]).parent), "<TMP>")
    # Only replace whole numeric tokens: random high ports can otherwise occur
    # inside timestamps (for example EF migration names) and corrupt them.
    text = re.sub(rf"(?<!\d){endpoint['imap']}(?!\d)", "<IMAP>", text)
    text = re.sub(rf"(?<!\d){endpoint['pop3']}(?!\d)", "<POP3>", text)
    text = re.sub(rf"(?<!\d){endpoint['smtp']}(?!\d)", "<SMTP>", text)
    text = re.sub(rf"(?<!\d){endpoint['web']}(?!\d)", "<WEB>", text)
    text = re.sub(r"^(\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}\.\d{3} [+-]\d{2}:\d{2} \[[A-Z]{3}\] )?(?:\.NET Core runtime version|Rust runtime version): .*$", lambda m: (m.group(1) or "") + "<RUNTIME>", text, flags=re.M)
    text = re.sub(r"ServerOptions?.*", lambda m: m.group(0), text)
    text = UUID_RE.sub("<UUID>", text)
    text = DURATION_RE.sub("Duration: <ms>", text)
    text = re.sub(PREFIX_RE.pattern, "<PREFIX> ", text, flags=re.M)
    text = text.replace("\n", "\r\n") if "\r\n" not in text else text
    return text


def normalize_entry(entry, endpoint, label):
    message = normalize_text(entry.get("message", ""), endpoint, label)
    message = message.strip()
    formatted = normalize_text(entry.get("formattedMessage", ""), endpoint, label)
    return {
        "level": entry.get("level"),
        "message": message,
        "exception": entry.get("exception", "").strip(),
        "source": entry.get("source", ""),
        "formattedMessage": formatted.strip(),
        "timestampFormatValid": bool(TS_RE.match(entry.get("timestamp", ""))),
    }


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

    with tempfile.TemporaryDirectory(prefix="smtp4dev-serverlog-parity-") as temp_name:
        temp = Path(temp_name)
        processes = []
        try:
            ref_proc, ref_log, ref = start_server(REF_EXE, REF_CWD, "ref", temp)
            rust_proc, rust_log, rust = start_server(RUST_EXE, RUST_CWD, "rust", temp)
            processes = [(ref_proc, ref_log), (rust_proc, rust_log)]

            ref_before = get_json(ref["url"], "/api/ServerLog/entries")
            rust_before = get_json(rust["url"], "/api/ServerLog/entries")
            check(
                "Fresh startup server log entry count matches 3.21.0",
                len(ref_before) == len(rust_before),
                f"ref={len(ref_before)} rust={len(rust_before)}",
            )
            ref_norm = [normalize_entry(e, ref, "ref") for e in ref_before]
            rust_norm = [normalize_entry(e, rust, "rust") for e in rust_before]
            if ref_norm != rust_norm:
                first = next((i for i, (a, b) in enumerate(zip(ref_norm, rust_norm)) if a != b), len(ref_norm))
                detail = f"first diff index={first} ref={ref_norm[first] if first < len(ref_norm) else None!r} rust={rust_norm[first] if first < len(rust_norm) else None!r}"
            else:
                detail = ""
            check("Fresh startup server log entries match 3.21.0 (normalized paths/runtime)", ref_norm == rust_norm, detail)

            for path in ("/api/ServerLog/sources", "/api/ServerLog/levels"):
                ref_values = get_json(ref["url"], path)
                rust_values = get_json(rust["url"], path)
                check(f"{path} matches 3.21.0", ref_values == rust_values, f"ref={ref_values!r} rust={rust_values!r}")

            for label, endpoint, process in (("ref", ref, ref_proc), ("rust", rust, rust_proc)):
                msg = EmailMessage()
                msg["From"] = "log-check@example.test"
                msg["To"] = "capture@example.test"
                msg["Subject"] = "Server log parity"
                msg.set_content("Exercises the reference server log output.")
                with smtplib.SMTP("127.0.0.1", endpoint["smtp"], timeout=10) as smtp:
                    smtp.send_message(msg)
            time.sleep(0.8)

            ref_after = get_json(ref["url"], "/api/ServerLog/entries")[len(ref_before):]
            rust_after = get_json(rust["url"], "/api/ServerLog/entries")[len(rust_before):]
            check(
                "SMTP delivery server log entry count matches 3.21.0",
                len(ref_after) == len(rust_after),
                f"ref={len(ref_after)} rust={len(rust_after)}",
            )
            ref_after_norm = [normalize_entry(e, ref, "ref") for e in ref_after]
            rust_after_norm = [normalize_entry(e, rust, "rust") for e in rust_after]
            check(
                "SMTP delivery server log entries match 3.21.0 (normalized IDs/durations/timestamps)",
                ref_after_norm == rust_after_norm,
                f"ref={ref_after_norm!r} rust={rust_after_norm!r}",
            )

            ref_text = normalize_text(urllib.request.urlopen(ref["url"] + "/api/ServerLog", timeout=10).read().decode("utf-8"), ref, "ref")
            rust_text = normalize_text(urllib.request.urlopen(rust["url"] + "/api/ServerLog", timeout=10).read().decode("utf-8"), rust, "rust")
            check(
                "GET /api/ServerLog text matches 3.21.0 (normalized)",
                ref_text == rust_text,
                f"ref={ref_text[:500]!r} rust={rust_text[:500]!r}",
            )
        finally:
            for process, log in processes:
                stop(process, log)

    print("\nRESULT:", "ALL PASS" if not failures else f"{len(failures)} FAILURE(S): {failures}")
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
