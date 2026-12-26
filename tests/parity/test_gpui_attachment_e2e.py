#!/usr/bin/env python3
"""Headless Edge E2E for GPUI browser attachment selection and relay output.

Requires Microsoft Edge, the Python `websocket-client` package, the GPUI WASM
bundle, and the pinned smtp4dev 3.21.0 reference archive.
"""
import email.policy
import base64
import json
import os
import queue
import smtplib
import socket
import socketserver
import subprocess
import tempfile
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
from email.parser import BytesParser
from email.message import EmailMessage
from pathlib import Path

import websocket

ROOT = Path(__file__).resolve().parents[2]
REF_CWD = Path(os.environ.get("REF_CWD", str(Path(tempfile.gettempdir()) / "smtp4dev-3.21.0-release")))
REF_EXE = Path(os.environ.get("REF_EXE", str(REF_CWD / "smtp4dev.exe")))
RUST_EXE = Path(os.environ.get("RUST_EXE", str(Path(tempfile.gettempdir()) / "smtp4dev-target" / "debug" / "smtp4dev.exe")))
RUST_CWD = Path(os.environ.get("RUST_CWD", str(ROOT)))
EDGE_EXE = Path(os.environ.get(
    "EDGE_EXE",
    str(Path(os.environ.get("PROGRAMFILES(X86)", r"C:\Program Files (x86)")) / "Microsoft" / "Edge" / "Application" / "msedge.exe"),
))

failures = []


def check(name, passed, detail=""):
    print(("PASS " if passed else "FAIL ") + name + (f" :: {detail}" if detail and not passed else ""), flush=True)
    if not passed:
        failures.append(name)


def free_port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


class RelayHandler(socketserver.StreamRequestHandler):
    def send(self, line):
        self.wfile.write(line.encode("ascii") + b"\r\n")
        self.wfile.flush()

    def handle(self):
        self.send("220 local attachment-capture SMTP")
        while True:
            try:
                line = self.rfile.readline()
            except OSError:
                return
            if not line:
                return
            command = line.partition(b" ")[0].strip().upper()
            if command in (b"EHLO", b"HELO"):
                self.send("250-localhost")
                self.send("250-8BITMIME")
                self.send("250 SIZE 10485760")
            elif command in (b"MAIL", b"RCPT", b"RSET", b"NOOP"):
                self.send("250 OK")
            elif command == b"DATA":
                self.send("354 End data with <CR><LF>.<CR><LF>")
                chunks = []
                while True:
                    data_line = self.rfile.readline()
                    if not data_line or data_line in (b".\r\n", b".\n"):
                        break
                    if data_line.startswith(b".."):
                        data_line = data_line[1:]
                    chunks.append(data_line)
                self.server.messages.put(b"".join(chunks))
                self.send("250 queued")
            elif command == b"QUIT":
                self.send("221 Bye")
                return
            else:
                self.send("250 OK")


class CaptureSMTPServer(socketserver.ThreadingMixIn, socketserver.TCPServer):
    allow_reuse_address = True
    daemon_threads = True

    def __init__(self, address):
        super().__init__(address, RelayHandler)
        self.messages = queue.Queue()


class Cdp:
    def __init__(self, url, debug_port):
        self.ws = websocket.create_connection(url, timeout=10, origin=f"http://127.0.0.1:{debug_port}")
        self.next_id = 0
        self.events = []

    def _receive(self, timeout):
        self.ws.settimeout(timeout)
        try:
            return json.loads(self.ws.recv())
        except websocket.WebSocketTimeoutException as error:
            raise TimeoutError("timed out waiting for a DevTools event") from error

    def call(self, method, params=None, timeout=30):
        self.next_id += 1
        call_id = self.next_id
        self.ws.send(json.dumps({"id": call_id, "method": method, "params": params or {}}))
        deadline = time.time() + timeout
        while time.time() < deadline:
            message = self._receive(max(0.1, deadline - time.time()))
            if message.get("id") == call_id:
                if "error" in message:
                    raise RuntimeError(f"CDP {method} failed: {message['error']}")
                return message.get("result", {})
            self.events.append(message)
        raise TimeoutError(f"CDP command {method} timed out")

    def wait_event(self, method, timeout=10):
        deadline = time.time() + timeout
        while time.time() < deadline:
            for index, event in enumerate(self.events):
                if event.get("method") == method:
                    return self.events.pop(index).get("params", {})
            message = self._receive(max(0.1, deadline - time.time()))
            if message.get("method") == method:
                return message.get("params", {})
            self.events.append(message)
        raise TimeoutError(f"CDP event {method} did not arrive")

    def evaluate(self, expression, await_promise=False):
        result = self.call("Runtime.evaluate", {
            "expression": expression,
            "returnByValue": True,
            "awaitPromise": await_promise,
        })
        if "exceptionDetails" in result:
            raise RuntimeError(f"Browser evaluation failed: {result['exceptionDetails']}")
        return result.get("result", {}).get("value")

    def key(self, key, code, virtual_key, modifiers=0):
        base = {
            "key": key, "code": code,
            "windowsVirtualKeyCode": virtual_key, "nativeVirtualKeyCode": virtual_key,
            "modifiers": modifiers,
        }
        self.call("Input.dispatchKeyEvent", {**base, "type": "keyDown"})
        if key == "Enter":
            self.call("Input.dispatchKeyEvent", {**base, "type": "char", "text": "\r", "unmodifiedText": "\r"})
        self.call("Input.dispatchKeyEvent", {**base, "type": "keyUp"})

    def type_text(self, text):
        for char in text:
            if char.isalpha() and char.isascii():
                key = char
                code = f"Key{char.upper()}"
                virtual_key = ord(char.upper())
                modifiers = 8 if char.isupper() else 0
                unmodified = char.lower()
            elif char.isdigit():
                key = char
                code = f"Digit{char}"
                virtual_key = ord(char)
                modifiers = 0
                unmodified = char
            elif char == " ":
                key, code, virtual_key, modifiers, unmodified = " ", "Space", 32, 0, " "
            elif char == ".":
                key, code, virtual_key, modifiers, unmodified = ".", "Period", 190, 0, "."
            elif char == "@":
                key, code, virtual_key, modifiers, unmodified = "@", "Digit2", 50, 8, "2"
            elif char == "-":
                key, code, virtual_key, modifiers, unmodified = "-", "Minus", 189, 0, "-"
            elif char == "*":
                key, code, virtual_key, modifiers, unmodified = "*", "Digit8", 56, 8, "8"
            else:
                raise ValueError(f"CDP test key encoder does not handle {char!r}")
            base = {
                "key": key, "code": code,
                "windowsVirtualKeyCode": virtual_key,
                "nativeVirtualKeyCode": virtual_key,
                "text": char, "unmodifiedText": unmodified,
                "modifiers": modifiers,
            }
            self.call("Input.dispatchKeyEvent", {**base, "type": "keyDown"})
            self.call("Input.dispatchKeyEvent", {**base, "type": "keyUp"})

    def click(self, x, y):
        base = {"x": x, "y": y, "button": "left", "clickCount": 1}
        self.call("Input.dispatchMouseEvent", {**base, "type": "mouseMoved", "buttons": 0})
        self.call("Input.dispatchMouseEvent", {**base, "buttons": 1, "type": "mousePressed"})
        self.call("Input.dispatchMouseEvent", {**base, "buttons": 0, "type": "mouseReleased"})

    def close(self):
        try:
            self.ws.close()
        except Exception:
            pass


def wait_http(url, proc, log_path, timeout=240):
    deadline = time.time() + timeout
    while time.time() < deadline:
        if proc.poll() is not None:
            raise RuntimeError(f"server exited ({proc.returncode}): {Path(log_path).read_text(errors='replace')[-3000:]}")
        try:
            with urllib.request.urlopen(url + "/api/Version", timeout=2) as response:
                if response.status == 200:
                    return
        except Exception:
            time.sleep(0.25)
    raise TimeoutError(f"server not ready: {Path(log_path).read_text(errors='replace')[-3000:]}")


def get_server_settings(url):
    with urllib.request.urlopen(url + "/api/Server", timeout=10) as response:
        return json.loads(response.read().decode("utf-8"))


def start_server(exe, cwd, label, temp, relay_port, web_port=None):
    restart = web_port is not None
    web_port = web_port or free_port()
    data_dir = temp / f"data-{label}"
    data_dir.mkdir(exist_ok=restart)
    log_path = temp / f"{label}.log"
    log = log_path.open("ab" if restart else "wb")
    args = [
        str(exe), "--baseappdatapath", str(data_dir),
        f"--urls=http://127.0.0.1:{web_port}",
        "--smtpport=0", "--imapport=0", "--pop3port=0",
        "--relaysmtpserver=127.0.0.1", f"--relaysmtpport={relay_port}", "--relaytlsmode=None",
    ]
    env = os.environ.copy()
    if label == "rust":
        appdata = temp / "appdata-rust"
        appdata.mkdir(exist_ok=True)
        env["APPDATA"] = str(appdata)
    process = subprocess.Popen(args, cwd=str(cwd), stdout=log, stderr=subprocess.STDOUT, env=env)
    wait_http(f"http://127.0.0.1:{web_port}", process, log_path)
    return process, log, f"http://127.0.0.1:{web_port}", log_path


def start_edge(debug_port, profile):
    args = [
        str(EDGE_EXE), "--headless=new", "--enable-unsafe-webgpu", "--ignore-gpu-blocklist",
        "--disable-gpu-sandbox", "--no-first-run", "--no-default-browser-check",
        "--remote-allow-origins=*", f"--remote-debugging-port={debug_port}",
        f"--user-data-dir={profile}", "about:blank",
    ]
    proc = subprocess.Popen(args, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    deadline = time.time() + 30
    while time.time() < deadline:
        if proc.poll() is not None:
            raise RuntimeError("Edge exited before its DevTools endpoint became available")
        try:
            with urllib.request.urlopen(f"http://127.0.0.1:{debug_port}/json/version", timeout=1):
                return proc
        except Exception:
            time.sleep(0.25)
    proc.terminate()
    raise TimeoutError("Edge DevTools endpoint did not start")


def open_edge_target(cdp, url):
    request = urllib.request.Request(
        f"http://127.0.0.1:{cdp}/json/new?{urllib.parse.quote(url, safe=':/?=&')}",
        method="PUT",
    )
    with urllib.request.urlopen(request, timeout=10) as response:
        target = json.loads(response.read().decode("utf-8"))
    page = Cdp(target["webSocketDebuggerUrl"], cdp)
    page.call("Page.enable")
    page.call("Runtime.enable")
    page.call("DOM.enable")
    page.call("Page.bringToFront")
    page.call("Page.setInterceptFileChooserDialog", {"enabled": True})
    page.call("Network.enable")
    page.call("Log.enable")
    page.call("Emulation.setDeviceMetricsOverride", {
        "width": 1200, "height": 900, "deviceScaleFactor": 1, "mobile": False,
    })
    return page


def wait_gpui(page, timeout=90):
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
    page.wait_event("Network.webSocketCreated", timeout=max(1, deadline - time.time()))


def select_files_through_gpui(page, file_paths):
    # GPUI renders its controls into a canvas. Open Compose from the message
    # toolbar and click the fields directly so the test is independent of tab order.
    page.click(280, 72)
    time.sleep(0.5)
    page.click(500, 223)  # From
    page.type_text("sender@example.test")
    page.click(500, 291)  # To
    page.type_text("recipient@example.test")
    page.click(500, 427)  # Subject
    page.type_text("GPUI browser attachment E2E")
    page.click(315, 467)  # Add attachments
    try:
        chooser = page.wait_event("Page.fileChooserOpened", timeout=10)
        node = {"backendNodeId": chooser["backendNodeId"]}
    except Exception:
        # Headless Edge may suppress the native chooser event, but the GPUI
        # button still creates its real file input. Resolve that element via
        # CDP and set the file directly on the browser input.
        document = page.call("DOM.getDocument", {"depth": 1})
        node_id = page.call("DOM.querySelector", {
            "nodeId": document["root"]["nodeId"],
            "selector": "input[type=file]",
        }).get("nodeId", 0)
        if not node_id:
            screenshot = page.call("Page.captureScreenshot", {"format": "png"})["data"]
            debug_png = Path(tempfile.gettempdir()) / "gpui-file-picker-failure.png"
            debug_png.write_bytes(base64.b64decode(screenshot))
            state = page.evaluate("({title:document.title, fileInputs:document.querySelectorAll('input[type=file]').length, text:document.body.innerText, events:window.__gpuiE2EEvents||[]})")
            raise RuntimeError(f"GPUI did not open a file input: {state}; screenshot={debug_png}")
        node = {"nodeId": node_id}
    page.call("DOM.setFileInputFiles", {**node, "files": [str(path) for path in file_paths]})
    time.sleep(0.5)
    page.click(315, 467)  # open a second picker and cancel it
    page.wait_event("Page.fileChooserOpened", timeout=10)
    page.evaluate("document.querySelector('input[type=file]').dispatchEvent(new Event('cancel'))")
    deadline = time.time() + 5
    while time.time() < deadline:
        if page.evaluate("document.querySelectorAll('input[type=file]').length") == 0:
            break
        time.sleep(0.1)
    check(
        "Cancelling a second browser file picker removes its temporary input",
        page.evaluate("document.querySelectorAll('input[type=file]').length") == 0,
    )
    # Focus the body field by its stable location in the 1200x900 test viewport.
    page.click(400, 530)
    page.type_text("Selected from browser file picker attachment.")
    page.click(900, 770)
    page.key("Enter", "Enter", 13)


def screenshot_dark_pixels(page, x, y, width, height):
    """Count dark pixels in a screenshot region using the browser's own PNG decoder."""
    data = page.call("Page.captureScreenshot", {"format": "png"})["data"]
    expression = f"""
        (async () => {{
            const img = new Image();
            img.src = 'data:image/png;base64,' + {json.dumps(data)};
            await img.decode();
            const canvas = document.createElement('canvas');
            canvas.width = img.width;
            canvas.height = img.height;
            const ctx = canvas.getContext('2d');
            ctx.drawImage(img, 0, 0);
            const pixels = ctx.getImageData({x}, {y}, {width}, {height}).data;
            let dark = 0;
            for (let i = 0; i < pixels.length; i += 4) {{
                if (pixels[i] < 128 && pixels[i + 1] < 128 && pixels[i + 2] < 128) dark++;
            }}
            return dark;
        }})()
    """
    return page.evaluate(expression, await_promise=True)


def capture_fields(raw):
    message = BytesParser(policy=email.policy.default).parsebytes(raw)
    attachments = [part for part in message.iter_attachments() if part.get_filename()]
    if not attachments:
        raise AssertionError("relayed message did not contain a file attachment")
    body = message.get_body(preferencelist=("html",))
    return {
        "from": str(message["From"]),
        "to": str(message["To"]),
        "subject": str(message["Subject"]),
        "html": body.get_content() if body else "",
        "attachments": sorted(
            [
                (part.get_filename(), part.get_content_type(), part.get_payload(decode=True))
                for part in attachments
            ],
            key=lambda attachment: attachment[0],
        ),
    }


def multipart_payload(attachments, body_html):
    boundary = "----smtp4dev-e2e-attachment-boundary"
    body = bytearray()
    body.extend(f"--{boundary}\r\nContent-Disposition: form-data; name=\"bodyHtml\"\r\n\r\n{body_html}\r\n".encode())
    for filename, content_type, file_bytes in attachments:
        body.extend(f"--{boundary}\r\nContent-Disposition: form-data; name=\"attachments\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n".encode())
        body.extend(file_bytes)
        body.extend(b"\r\n")
    body.extend(f"--{boundary}--\r\n".encode())
    return f"multipart/form-data; boundary={boundary}", bytes(body)


def main():
    failures.clear()
    if not REF_EXE.is_file():
        raise FileNotFoundError(f"pinned 3.21.0 reference is missing: {REF_EXE}")
    if not RUST_EXE.is_file():
        raise FileNotFoundError(f"Rust server is missing: {RUST_EXE}")
    if not EDGE_EXE.is_file():
        raise FileNotFoundError(f"Edge not found; set EDGE_EXE: {EDGE_EXE}")

    relay = CaptureSMTPServer(("127.0.0.1", 0))
    relay_thread = threading.Thread(target=relay.serve_forever, daemon=True)
    relay_thread.start()
    processes = []
    logs = []
    pages = []
    edge = None

    with tempfile.TemporaryDirectory(prefix="smtp4dev-gpui-attachment-") as temp_name:
        temp = Path(temp_name)
        try:
            rust_proc, rust_log, rust_url, rust_log_path = start_server(RUST_EXE, RUST_CWD, "rust", temp, relay.server_address[1])
            processes.append(rust_proc); logs.append(rust_log)
            ref_proc, ref_log, ref_url, ref_log_path = start_server(REF_EXE, REF_CWD, "ref", temp, relay.server_address[1])
            processes.append(ref_proc); logs.append(ref_log)

            root_page = urllib.request.urlopen(rust_url + "/", timeout=10).read().decode("utf-8")
            check("Rust root serves the GPUI WASM shell", "./assets/gpui-web/smtp4dev_gpui_web.js" in root_page)
            try:
                urllib.request.urlopen(rust_url + "/gpui", timeout=10)
                gpui_status = 200
            except urllib.error.HTTPError as error:
                gpui_status = error.code
            check("Temporary /gpui route is removed (404 parity with reference)", gpui_status == 404, f"status={gpui_status}")

            # Create one SMTP session so the fresh-install getting started
            # dialog is not shown for this established server.
            rust_settings = get_server_settings(rust_url)
            with smtplib.SMTP("127.0.0.1", int(rust_settings["port"]), timeout=10) as smtp:
                smtp.quit()

            debug_port = free_port()
            edge = start_edge(debug_port, temp / "edge-profile")
            page = open_edge_target(debug_port, rust_url + "/")
            pages.append(page)
            wait_gpui(page)
            time.sleep(0.75)
            check("GPUI WASM canvas starts in headless Edge", True)

            selected_attachments = [
                ("browser-e2e.bin", "application/octet-stream", b"\x00GPUI attachment\xff\r\n"),
                ("notes.txt", "text/plain", b"Second selected file.\r\n"),
            ]
            file_paths = []
            for name, _, data in selected_attachments:
                path = temp / name
                path.write_bytes(data)
                file_paths.append(path)
            select_files_through_gpui(page, file_paths)
            try:
                rust_raw = relay.messages.get(timeout=30)
            except queue.Empty:
                state = page.evaluate("({title:document.title, fileInputs:document.querySelectorAll('input[type=file]').length, resources:performance.getEntriesByType('resource').map(e=>e.name)})")
                screenshot = page.call("Page.captureScreenshot", {"format": "png"})["data"]
                debug_png = Path(tempfile.gettempdir()) / "gpui-attachment-e2e-failure.png"
                debug_png.write_bytes(base64.b64decode(screenshot))
                print("GPUI browser diagnostics:", state, flush=True)
                print("Rust server log tail:", rust_log_path.read_text(errors="replace")[-4000:], flush=True)
                print("Debug screenshot:", debug_png, flush=True)
                raise
            rust_fields = capture_fields(rust_raw)
            check("GPUI browser selection relays both files", len(rust_fields["attachments"]) == 2, repr(rust_fields["attachments"]))
            check("GPUI browser selection preserves filenames, MIME types and exact bytes", rust_fields["attachments"] == selected_attachments, repr(rust_fields["attachments"]))
            check("GPUI browser selection preserves the sender and recipient", rust_fields["from"] == "sender@example.test" and rust_fields["to"] == "recipient@example.test")
            check(
                "GPUI browser selection preserves the body",
                "Selected from browser file picker attachment." in rust_fields["html"],
                repr(rust_fields["html"]),
            )

            body_html = "Selected from browser file picker attachment."
            mime_type, form = multipart_payload(selected_attachments, body_html)
            query = urllib.parse.urlencode({
                "to": "recipient@example.test", "cc": "", "bcc": "",
                "from": "sender@example.test", "deliverToAll": "false",
                "subject": "GPUI browser attachment E2E",
            })
            request = urllib.request.Request(
                ref_url + "/api/Messages/send?" + query,
                data=form,
                headers={"Content-Type": mime_type},
                method="POST",
            )
            with urllib.request.urlopen(request, timeout=20) as response:
                check("3.21.0 reference accepts equivalent multipart attachment", response.status == 200)
            ref_raw = relay.messages.get(timeout=30)
            ref_fields = capture_fields(ref_raw)
            for key in ("attachments", "html"):
                check(f"GPUI attachment output matches 3.21.0 API for {key}", rust_fields[key] == ref_fields[key])

            expected_host = "gpui-settings-test"
            ref_settings = get_server_settings(ref_url)
            check(
                "3.21.0 Server DTO exposes hostName",
                isinstance(ref_settings.get("hostName"), str),
            )
            page.click(90, 338)
            time.sleep(0.25)
            page.click(90, 338)
            time.sleep(0.5)
            page.click(950, 205)  # Host name in the General settings tab.
            page.key("a", "KeyA", 65, modifiers=2)  # Ctrl+A
            page.type_text(expected_host)
            page.click(1128, 84)  # Save settings
            deadline = time.time() + 15
            rust_updated = {}
            while time.time() < deadline:
                try:
                    rust_updated = get_server_settings(rust_url)
                    if rust_updated.get("hostName") == expected_host:
                        break
                except Exception:
                    pass
                time.sleep(0.25)
            check(
                "GPUI settings save persists the host name to the running server",
                rust_updated.get("hostName") == expected_host,
                str(rust_updated.get("hostName")),
            )
            saved_settings = temp / "appdata-rust" / "smtp4dev" / "appsettings.json"
            check(
                "GPUI settings save writes the reference-compatible appdata settings path",
                saved_settings.is_file() and expected_host in saved_settings.read_text(encoding="utf-8"),
                str(saved_settings),
            )
            page.click(1144, 835)  # Dismiss the settings toast before the detail-flow test.
            time.sleep(0.25)

            detail_subject = "GPUI browser detail E2E"
            detail_message = EmailMessage()
            detail_message["From"] = "detail-sender@example.test"
            detail_message["To"] = "detail-recipient@example.test"
            detail_message["Subject"] = detail_subject
            detail_message.set_content("The plain text message detail.")
            detail_message.add_alternative("<p>The HTML message detail.</p>", subtype="html")
            with smtplib.SMTP("127.0.0.1", int(rust_updated["port"]), timeout=10) as smtp:
                smtp.send_message(detail_message)

            list_query = urllib.parse.urlencode({
                "page": 1, "pageSize": 10, "mailboxName": "Default",
                "folderName": "INBOX", "sortColumn": "subject",
                "sortIsDescending": "false",
            })
            detail_summary = None
            deadline = time.time() + 15
            while time.time() < deadline:
                with urllib.request.urlopen(rust_url + "/api/Messages?" + list_query, timeout=5) as response:
                    summaries = json.loads(response.read().decode("utf-8"))
                detail_summary = next(
                    (item for item in summaries.get("results", []) if item.get("subject") == detail_subject),
                    None,
                )
                if detail_summary:
                    break
                time.sleep(0.25)
            check("Local SMTP message appears in the browser's message list", detail_summary is not None)
            def inbox_unread_count():
                with urllib.request.urlopen(rust_url + "/api/Messages?" + list_query, timeout=10) as response:
                    payload = json.loads(response.read().decode("utf-8"))
                return sum(1 for item in payload.get("results", []) if item.get("isUnread"))

            unread_before = inbox_unread_count()
            check(
                "Message list reports the unread folder message",
                unread_before == 1,
                repr(unread_before),
            )

            page.click(90, 137)
            time.sleep(0.25)
            page.click(90, 137)
            time.sleep(0.75)
            if detail_summary:
                page.click(450, 204)  # first message row below the grid headers
                deadline = time.time() + 15
                message_path = f"/api/Messages/{detail_summary['id']}"
                expected_detail_paths = {
                    message_path,
                    f"{message_path}/html",
                    f"{message_path}/plaintext",
                    f"{message_path}/source",
                    f"{message_path}/analysis",
                    f"{message_path}/markRead",
                }
                detail_request_ids = {}
                while time.time() < deadline and set(detail_request_ids) != expected_detail_paths:
                    event = page.wait_event("Network.requestWillBeSent", timeout=deadline - time.time())
                    request_path = urllib.parse.urlparse(event.get("request", {}).get("url", "")).path
                    if request_path in expected_detail_paths:
                        detail_request_ids[request_path] = event["requestId"]
                response_statuses = {}
                while time.time() < deadline and set(response_statuses) != set(detail_request_ids.values()):
                    event = page.wait_event("Network.responseReceived", timeout=deadline - time.time())
                    request_id = event.get("requestId")
                    if request_id in detail_request_ids.values():
                        response_statuses[request_id] = event.get("response", {}).get("status")
                finished_requests = set()
                while time.time() < deadline and finished_requests != set(detail_request_ids.values()):
                    event = page.wait_event("Network.loadingFinished", timeout=deadline - time.time())
                    request_id = event.get("requestId")
                    if request_id in detail_request_ids.values():
                        finished_requests.add(request_id)
                detail_response = page.call(
                    "Network.getResponseBody",
                    {"requestId": detail_request_ids.get(message_path, "")},
                )
                detail_body = detail_response.get("body", "")
                if detail_response.get("base64Encoded"):
                    detail_body = base64.b64decode(detail_body).decode("utf-8", errors="replace")
                detail_dto = json.loads(detail_body) if detail_body else {}
                check(
                    "Activating a browser message row loads its detail, body, source and analysis",
                    set(detail_request_ids) == expected_detail_paths
                    and finished_requests == set(detail_request_ids.values())
                    and all(status == 200 for status in response_statuses.values()),
                    f"paths={sorted(detail_request_ids)}, statuses={response_statuses}",
                )
                check(
                    "GPUI message detail shows the selected message DTO",
                    detail_dto.get("subject") == detail_subject,
                    repr(detail_dto.get("subject")),
                )
                unread_after = None
                unread_deadline = time.time() + 10
                while time.time() < unread_deadline:
                    try:
                        unread_after = inbox_unread_count()
                        if unread_after == 0:
                            break
                    except Exception:
                        pass
                    time.sleep(0.2)
                check(
                    "Opening a message clears its folder unread count",
                    unread_after == 0,
                    repr(unread_after),
                )
                plain_response = page.call(
                    "Network.getResponseBody",
                    {"requestId": detail_request_ids[f"{message_path}/plaintext"]},
                )
                plain_body = plain_response.get("body", "")
                if plain_response.get("base64Encoded"):
                    plain_body = base64.b64decode(plain_body).decode("utf-8", errors="replace")
                check(
                    "GPUI detail plain-text body matches the captured message",
                    "The plain text message detail." in plain_body,
                    plain_body,
                )
                time.sleep(2)
                page.evaluate("new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)))", await_promise=True)
                (Path(tempfile.gettempdir()) / "gpui-message-detail-html.png").write_bytes(
                    base64.b64decode(page.call("Page.captureScreenshot", {"format": "png"})["data"])
                )
                html_dark = screenshot_dark_pixels(page, 640, 380, 300, 60)
                check(
                    "GPUI HTML preview renders the message body",
                    html_dark > 20,
                    f"dark_pixels={html_dark}",
                )
                page.click(782, 300)  # Plain text preview tab
                time.sleep(2)
                page.evaluate("new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)))", await_promise=True)
                (Path(tempfile.gettempdir()) / "gpui-message-detail.png").write_bytes(
                    base64.b64decode(page.call("Page.captureScreenshot", {"format": "png"})["data"])
                )
                plain_dark = screenshot_dark_pixels(page, 640, 320, 300, 60)
                check(
                    "GPUI plain-text preview renders the message body",
                    plain_dark > 20,
                    f"dark_pixels={plain_dark}",
                )
                page.click(823, 260)  # Parts detail tab
                time.sleep(0.5)
                page.click(750, 380)  # First text/plain part row
                time.sleep(0.8)
                part_resources = page.evaluate(
                    "performance.getEntriesByType('resource').map(e=>e.name).filter(u=>u.includes('/part/1/'))"
                ) or []
                check(
                    "GPUI parts selection loads part source and encoded source",
                    any(r.endswith("/part/1/source") for r in part_resources)
                    and any(r.endswith("/part/1/raw") for r in part_resources),
                    repr(part_resources),
                )
                (Path(tempfile.gettempdir()) / "gpui-message-part-selected.png").write_bytes(
                    base64.b64decode(page.call("Page.captureScreenshot", {"format": "png"})["data"])
                )
                render_errors = [
                    event for event in page.events
                    if event.get("method") == "Runtime.exceptionThrown"
                    or (
                        event.get("method") == "Runtime.consoleAPICalled"
                        and event.get("params", {}).get("type") == "error"
                    )
                    or (
                        event.get("method") == "Log.entryAdded"
                        and event.get("params", {}).get("entry", {}).get("level") == "error"
                    )
                ]
                render_error_text = json.dumps(render_errors)
                check(
                    "GPUI detail rendering avoids App-borrow and font-resolution panics",
                    "RefCell already borrowed" not in render_error_text
                    and "failed to resolve font" not in render_error_text
                    and "panicked at" not in render_error_text,
                    render_error_text[-1200:],
                )
                if render_errors:
                    print("GPUI browser console errors:", repr(render_errors[-8:]), flush=True)

            # User Settings tab: local client preferences persisted like the
            # reference ClientSettingsManager localStorage key.
            page.click(90, 338)
            time.sleep(0.25)
            page.click(90, 338)
            time.sleep(0.5)
            page.click(355, 143)  # User Settings tab
            time.sleep(0.5)
            page.click(1028, 204)  # Page size
            page.key("a", "KeyA", 65, modifiers=2)
            page.type_text("7")
            page.click(1142, 258)  # Auto view new messages
            page.click(1080, 307)  # Dark mode select
            time.sleep(0.4)
            page.click(997, 364)  # Dark
            time.sleep(0.4)
            page.click(1146, 84)  # Save
            time.sleep(0.7)
            client_prefs_raw = page.evaluate("localStorage.getItem('smtp4dev-client-settings')")
            try:
                client_prefs = json.loads(client_prefs_raw or "{}")
            except Exception:
                client_prefs = {}
            check(
                "GPUI User Settings save persists the reference-compatible client settings",
                client_prefs.get("pageSize") == 7
                and client_prefs.get("autoViewNewMessages") is True
                and client_prefs.get("darkMode") == "dark",
                repr(client_prefs),
            )
            dark_theme_pixels = screenshot_dark_pixels(page, 300, 80, 800, 700)
            check(
                "GPUI User Settings dark mode applies the Fluent dark appearance",
                dark_theme_pixels > 1000,
                f"dark_pixels={dark_theme_pixels}",
            )
            message_requests = page.evaluate(
                "performance.getEntriesByType('resource').map(e=>e.name).filter(u=>u.includes('/api/Messages?'))"
            ) or []
            check(
                "GPUI User Settings save applies the page size to the message list",
                any("pageSize=7" in request for request in message_requests),
                repr(message_requests[-4:]),
            )
            page.click(1144, 835)  # Dismiss the User Settings toast.
            time.sleep(0.25)

            # Users tab: add a structured user row and persist it through the API.
            page.click(832, 143)
            time.sleep(0.4)
            page.click(300, 234)  # New User
            time.sleep(0.5)
            (Path(tempfile.gettempdir()) / "gpui-settings-users-e2e.png").write_bytes(
                base64.b64decode(page.call("Page.captureScreenshot", {"format": "png"})["data"])
            )
            page.click(480, 274)  # Username
            page.type_text("alice")
            page.click(930, 274)  # Password
            page.type_text("secret")
            page.click(1146, 84)  # Save
            deadline = time.time() + 15
            saved_users = []
            while time.time() < deadline:
                try:
                    saved_users = get_server_settings(rust_url).get("users") or []
                    if any(u.get("username") == "alice" for u in saved_users):
                        break
                except Exception:
                    pass
                time.sleep(0.25)
            alice = next((u for u in saved_users if u.get("username") == "alice"), None)
            check(
                "GPUI Users tab saves the structured user row",
                alice is not None
                and alice.get("password") == "secret"
                and alice.get("defaultMailbox") == "Default",
                repr(alice),
            )
            check(
                "GPUI saved user is written to the reference-compatible appsettings file",
                saved_settings.is_file() and "alice" in saved_settings.read_text(encoding="utf-8"),
                str(saved_settings),
            )
            page.click(1144, 835)
            time.sleep(0.25)

            # Mailboxes tab: validation blocks an incomplete mailbox, then a
            # completed structured mailbox including filters persists.
            page.click(894, 143)
            time.sleep(0.4)
            page.click(300, 298)  # New Mailbox
            time.sleep(0.5)
            page.click(1146, 84)  # Save with empty required fields
            time.sleep(0.5)
            try:
                rejected_mailboxes = get_server_settings(rust_url).get("mailboxes") or []
            except Exception:
                rejected_mailboxes = []
            check(
                "GPUI Mailboxes tab validation rejects an incomplete mailbox",
                len(rejected_mailboxes) == 0,
                repr(rejected_mailboxes),
            )
            page.click(264, 195)  # Switch tabs to clear the validation banner.
            time.sleep(0.4)
            page.click(894, 143)  # Mailboxes
            time.sleep(0.4)
            page.click(666, 372)  # Mailbox Name
            page.type_text("Support")
            page.click(668, 435)  # Recipients
            page.type_text("*@support.test")
            page.click(666, 524)  # Add Header (full-width button)
            time.sleep(0.4)
            page.click(455, 557)  # Header filter Header field
            page.type_text("X-Support")
            page.click(866, 557)  # Header filter Pattern field
            page.type_text("*ticket*")
            (Path(tempfile.gettempdir()) / "gpui-settings-mailboxes-e2e.png").write_bytes(
                base64.b64decode(page.call("Page.captureScreenshot", {"format": "png"})["data"])
            )
            page.click(1146, 84)  # Save
            deadline = time.time() + 15
            saved_mailboxes = []
            while time.time() < deadline:
                try:
                    saved_mailboxes = get_server_settings(rust_url).get("mailboxes") or []
                    if any(m.get("name") == "Support" for m in saved_mailboxes):
                        break
                except Exception:
                    pass
                time.sleep(0.25)
            support = next((m for m in saved_mailboxes if m.get("name") == "Support"), None)
            check(
                "GPUI Mailboxes tab saves mailbox fields and header filters",
                support is not None
                and support.get("recipients") == "*@support.test"
                and support.get("headerFilters") == [{"header": "X-Support", "pattern": "*ticket*"}],
                repr(support),
            )

            rust_web_port = urllib.parse.urlparse(rust_url).port
            rust_proc.terminate()
            rust_proc.wait(timeout=10)
            rust_log.close()
            try:
                page.wait_event("Network.webSocketClosed", timeout=15)
                socket_closed = True
            except TimeoutError:
                socket_closed = False
            check("GPUI detects the dropped SignalR socket", socket_closed)

            restarted_proc, restarted_log, _, _ = start_server(
                RUST_EXE, RUST_CWD, "rust", temp, relay.server_address[1], rust_web_port,
            )
            processes.append(restarted_proc)
            logs.append(restarted_log)
            try:
                reconnected = page.wait_event("Network.webSocketCreated", timeout=30)
                check("GPUI reconnects its SignalR socket after server restart", bool(reconnected.get("requestId")))
            except TimeoutError:
                check("GPUI reconnects its SignalR socket after server restart", False)
        finally:
            for page in pages:
                page.close()
            if edge and edge.poll() is None:
                edge.terminate()
                try:
                    edge.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    edge.kill()
                    edge.wait(timeout=5)
            for process in processes:
                if process.poll() is None:
                    process.terminate()
                    try:
                        process.wait(timeout=5)
                    except subprocess.TimeoutExpired:
                        process.kill()
                        process.wait(timeout=5)
            for log in logs:
                log.close()
    relay.shutdown()
    relay.server_close()
    relay_thread.join(timeout=3)
    print("\nRESULT:", "ALL PASS" if not failures else f"{len(failures)} FAILURE(S): {failures}")
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
