#!/usr/bin/env python3
"""SignalR JSON/WebSocket notification parity against smtp4dev 3.21.0."""
import base64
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
RS = "\x1e"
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


def open_websocket(port):
    sock = socket.create_connection(("127.0.0.1", port), timeout=10)
    sock.settimeout(10)
    key = base64.b64encode(os.urandom(16)).decode("ascii")
    request = (
        "GET /hubs/notifications HTTP/1.1\r\n"
        f"Host: 127.0.0.1:{port}\r\n"
        "Upgrade: websocket\r\n"
        "Connection: Upgrade\r\n"
        f"Sec-WebSocket-Key: {key}\r\n"
        "Sec-WebSocket-Version: 13\r\n\r\n"
    )
    sock.sendall(request.encode("ascii"))
    response = bytearray()
    while not response.endswith(b"\r\n\r\n"):
        chunk = sock.recv(1)
        if not chunk:
            raise ConnectionError("WebSocket peer closed before HTTP upgrade response")
        response.extend(chunk)
    first_line = bytes(response).split(b"\r\n", 1)[0]
    if b" 101 " not in first_line:
        raise ConnectionError(f"WebSocket upgrade rejected: {first_line.decode(errors='replace')}")
    return SignalRSocket(sock)


def _read_exact(sock, count):
    data = bytearray()
    while len(data) < count:
        chunk = sock.recv(count - len(data))
        if not chunk:
            raise EOFError("WebSocket closed")
        data.extend(chunk)
    return bytes(data)


def _send_masked_text(sock, text):
    payload = text.encode("utf-8")
    size = len(payload)
    if size < 126:
        header = bytes((0x81, 0x80 | size))
    elif size < 65536:
        header = bytes((0x81, 0x80 | 126)) + size.to_bytes(2, "big")
    else:
        header = bytes((0x81, 0x80 | 127)) + size.to_bytes(8, "big")
    mask = os.urandom(4)
    masked = bytes(byte ^ mask[index % 4] for index, byte in enumerate(payload))
    sock.sendall(header + mask + masked)


class SignalRSocket:
    def __init__(self, sock):
        self.sock = sock
        self.records = []

    def send_text(self, text):
        _send_masked_text(self.sock, text)

    def _read_frame(self):
        first, second = _read_exact(self.sock, 2)
        opcode = first & 0x0F
        length = second & 0x7F
        if length == 126:
            length = int.from_bytes(_read_exact(self.sock, 2), "big")
        elif length == 127:
            length = int.from_bytes(_read_exact(self.sock, 8), "big")
        mask = _read_exact(self.sock, 4) if second & 0x80 else None
        payload = _read_exact(self.sock, length)
        if mask:
            payload = bytes(byte ^ mask[index % 4] for index, byte in enumerate(payload))
        return opcode, payload

    def next_record(self, timeout=10):
        deadline = time.time() + timeout
        while not self.records:
            remaining = deadline - time.time()
            if remaining <= 0:
                raise TimeoutError("no SignalR record received before timeout")
            self.sock.settimeout(remaining)
            opcode, payload = self._read_frame()
            if opcode == 8:
                raise EOFError("SignalR WebSocket closed")
            if opcode == 9:
                self.sock.sendall(bytes((0x8A, len(payload))) + payload)
                continue
            if opcode != 1:
                continue
            text = payload.decode("utf-8")
            self.records.extend(frame for frame in text.split(RS) if frame)
        return json.loads(self.records.pop(0))

    def close(self):
        try:
            self.sock.close()
        except OSError:
            pass


def negotiate(url):
    request = urllib.request.Request(url + "/hubs/notifications/negotiate?negotiateVersion=1", data=b"", method="POST")
    with urllib.request.urlopen(request, timeout=10) as response:
        body = json.loads(response.read().decode("utf-8"))
        transports = {item["transport"] for item in body.get("availableTransports", [])}
        return response.status == 200 and body.get("negotiateVersion") == 1 and "WebSockets" in transports


def collect_delivery_events(ws, timeout=15):
    records = []
    deadline = time.time() + timeout
    while time.time() < deadline:
        event = ws.next_record(deadline - time.time())
        if event.get("type") == 1:
            records.append(event)
            if event.get("target", "").lower() == "sessionschanged":
                return records
    raise TimeoutError("no sessionschanged event received after SMTP delivery")


UUID_RE = re.compile(r"[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}", re.I)
DURATION_RE = re.compile(r"Duration: [0-9.]+ms")
FORMATTED_PREFIX_RE = re.compile(r"^\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}\.\d{3} [+-]\d{2}:\d{2} \[[A-Z]{3}\] ")
REFERENCE_TIMESTAMP_RE = re.compile(r"^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,7})?$")


def normalize_log_entry(entry):
    def norm(text):
        text = UUID_RE.sub("<UUID>", text)
        text = DURATION_RE.sub("Duration: <ms>", text)
        return text
    return {
        "level": entry.get("level"),
        "message": norm(entry.get("message", "")),
        "exception": entry.get("exception"),
        "source": entry.get("source"),
        "formattedMessage": FORMATTED_PREFIX_RE.sub("<PREFIX>", norm(entry.get("formattedMessage", ""))),
        "timestampFormatValid": bool(REFERENCE_TIMESTAMP_RE.match(entry.get("timestamp", ""))),
    }


def main():
    if not REF_EXE.is_file():
        raise FileNotFoundError(f"reference binary not found: {REF_EXE}")
    if not RUST_EXE.is_file():
        raise FileNotFoundError(f"Rust binary not found: {RUST_EXE}")

    with tempfile.TemporaryDirectory(prefix="smtp4dev-ws-parity-") as temp:
        temp = Path(temp)
        servers = []
        sockets = []
        try:
            endpoints = {}
            for label, exe, cwd in (("ref", REF_EXE, REF_CWD), ("rust", RUST_EXE, RUST_CWD)):
                web, smtp, imap, pop3 = (free_port() for _ in range(4))
                data_dir = temp / f"data-{label}"
                data_dir.mkdir()
                log_path = temp / f"{label}.log"
                log = log_path.open("wb")
                args = [
                    str(exe), "--baseappdatapath", str(data_dir),
                    f"--urls=http://127.0.0.1:{web}",
                    f"--smtpport={smtp}", f"--imapport={imap}", f"--pop3port={pop3}",
                ]
                process = subprocess.Popen(args, cwd=str(cwd), stdout=log, stderr=subprocess.STDOUT)
                servers.append((process, log, log_path))
                endpoints[label] = {"url": f"http://127.0.0.1:{web}", "smtp": smtp, "web": web}

            for label, (process, _, log_path) in zip(("ref", "rust"), servers):
                wait_ready(endpoints[label]["url"], process, log_path)

            for label in ("ref", "rust"):
                check(f"{label}: negotiate advertises WebSockets", negotiate(endpoints[label]["url"]))
                ws = open_websocket(endpoints[label]["web"])
                sockets.append(ws)
                ws.send_text(json.dumps({"protocol": "json", "version": 1}) + RS)
                check(f"{label}: SignalR JSON handshake", ws.next_record() == {})
                ws.send_text(json.dumps({"type": 6}) + RS)
                try:
                    ws.next_record(timeout=0.5)
                    ping_ignored = False
                except TimeoutError:
                    ping_ignored = True
                check(f"{label}: SignalR keepalive ping has no reply", ping_ignored)

            delivery = {}
            for label in ("ref", "rust"):
                msg = EmailMessage()
                msg["From"] = "websocket-check@example.test"
                msg["To"] = "capture@example.test"
                msg["Subject"] = "SignalR WebSocket regression"
                msg.set_content("Verifies same-session notifications.")
                with smtplib.SMTP("127.0.0.1", endpoints[label]["smtp"], timeout=10) as smtp:
                    smtp.send_message(msg)
                records = collect_delivery_events(sockets[0 if label == "ref" else 1])
                delivery[label] = records
                targets = [record.get("target", "").lower() for record in records]
                messages_changed = next((r for r in records if r.get("target", "").lower() == "messageschanged"), None)
                check(
                    f"{label}: message delivery emits messageschanged",
                    messages_changed is not None and messages_changed.get("arguments") == ["Default"],
                    str(messages_changed),
                )
                expected_targets = [
                    "serverlogreceived", "sessionupdated", "serverlogreceived",
                    "serverlogreceived", "messageschanged", "serverlogreceived",
                    "serverlogreceived", "sessionupdated", "sessionschanged",
                ]
                check(f"{label}: delivery event order matches the reference", targets == expected_targets, str(targets))

            logs = {
                label: [normalize_log_entry(r["arguments"][0]) for r in records
                        if r.get("target", "").lower() == "serverlogreceived" and r.get("arguments")]
                for label, records in delivery.items()
            }
            check(
                "Reference and Rust serverlogreceived payloads match (normalized IDs/durations/timestamps)",
                logs["ref"] == logs["rust"],
                f"ref={logs['ref']} rust={logs['rust']}",
            )
            check(
                "Reference and Rust WebSocket event sequence matches",
                [r.get("target", "").lower() for r in delivery["ref"]] == [r.get("target", "").lower() for r in delivery["rust"]],
                f"ref={delivery['ref']} rust={delivery['rust']}",
            )
        finally:
            for ws in sockets:
                ws.close()
            for process, log, _ in servers:
                if process.poll() is None:
                    process.terminate()
                    try:
                        process.wait(timeout=5)
                    except subprocess.TimeoutExpired:
                        process.kill()
                        process.wait(timeout=5)
                log.close()

    print("\nRESULT:", "ALL PASS" if not failures else f"{len(failures)} FAILURE(S): {failures}")
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
