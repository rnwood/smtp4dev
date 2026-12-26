#!/usr/bin/env python3
"""API operations parity test against the .NET reference.

Exercises message list/new/ETag, search/sort/paging, part content/source/raw,
mark-read/delete/import, send/reply/relay through a local SMTP capture server,
sessions detail/log/delete, server log filtering/clear and analysis queueing.
"""
import email
import email.policy
import json
import os
import queue
import re
import shutil
import socket
import socketserver
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")

ROOT = Path(__file__).resolve().parents[2]
REF_CWD = Path(os.environ.get("REF_CWD", str(Path(tempfile.gettempdir()) / "smtp4dev-3.21.0-release")))
REF_EXE = Path(os.environ.get("REF_EXE", str(REF_CWD / "smtp4dev.exe")))
RUST_EXE = Path(os.environ.get("RUST_EXE", str(Path(tempfile.gettempdir()) / "smtp4dev-target" / "debug" / "smtp4dev.exe")))
RUST_CWD = Path(os.environ.get("RUST_CWD", str(ROOT)))

failures = []


def check(name, cond, detail=""):
    print(("PASS " if cond else "FAIL ") + name + (f" :: {detail}" if detail and not cond else ""), flush=True)
    if not cond:
        failures.append(name)


def wait_up(base_url, timeout=80):
    end = time.time() + timeout
    while time.time() < end:
        try:
            urllib.request.urlopen(base_url + "/api/Version", timeout=1).read()
            return True
        except Exception:
            time.sleep(0.25)
    return False


def http_req(base, path, headers=None, method=None, data=None):
    req = urllib.request.Request(base + path, headers=headers or {}, method=method, data=data)
    try:
        with urllib.request.urlopen(req, timeout=60) as resp:
            return resp.status, {k.lower(): v for k, v in resp.headers.items()}, resp.read()
    except urllib.error.HTTPError as e:
        return e.code, {k.lower(): v for k, v in e.headers.items()}, e.read()


def http_json(base, path, **kwargs):
    st, h, b = http_req(base, path, **kwargs)
    return st, h, json.loads(b.decode("utf-8")) if b else None


def recv_reply(sock, wait=0.8):
    sock.settimeout(wait)
    try:
        chunk = sock.recv(65536)
    except socket.timeout:
        return ""
    except OSError:
        return "<EOF>"
    if not chunk:
        return "<EOF>"
    data = bytearray(chunk)
    sock.settimeout(0.08)
    while True:
        try:
            more = sock.recv(65536)
            if not more:
                data.extend(b"<EOF>")
                break
            data.extend(more)
        except socket.timeout:
            break
        except OSError:
            break
    return data.decode("utf-8", "replace")


def smtp_session(port, steps, wait=0.8):
    s = socket.create_connection(("127.0.0.1", port), timeout=5)
    out = [recv_reply(s, 1.5)]
    for st in steps:
        if "<EOF>" in out[-1]:
            out.append("<CLOSED>")
            continue
        try:
            if isinstance(st, tuple):
                line, payload = st
                s.sendall((line + "\r\n").encode())
                r = recv_reply(s, wait)
                out.append(r)
                if payload is not None and (r.startswith("+") or r.startswith("354")):
                    s.sendall(payload)
                    out.append(recv_reply(s, wait))
            else:
                s.sendall((st + "\r\n").encode())
                out.append(recv_reply(s, wait))
        except OSError:
            out.append("<CLOSED>")
    try:
        s.close()
    except OSError:
        pass
    return out


def crlf(text):
    return text.replace("\r\n", "\n").replace("\n", "\r\n")


UUID_RE = re.compile(r"[0-9a-f]{8}-?[0-9a-f]{4}-?[0-9a-f]{4}-?[0-9a-f]{4}-?[0-9a-f]{12}", re.I)


def norm_ids(value, mapping):
    if isinstance(value, str):
        for old, new in mapping.items():
            if old and old in value:
                value = value.replace(old, new)
        return UUID_RE.sub("<UUID>", value)
    if isinstance(value, list):
        return [norm_ids(v, mapping) for v in value]
    if isinstance(value, dict):
        return {k: norm_ids(v, mapping) for k, v in value.items()}
    return value


class RelayHandler(socketserver.StreamRequestHandler):
    def send(self, line):
        self.wfile.write(line.encode("ascii") + b"\r\n")
        self.wfile.flush()

    def handle(self):
        self.send("220 local api-ops-capture SMTP")
        mail_from = None
        rcpts = []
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
            elif command == b"MAIL":
                mail_from = line.decode("utf-8", "replace").strip()
                rcpts = []
                self.send("250 OK")
            elif command == b"RCPT":
                rcpts.append(line.decode("utf-8", "replace").strip())
                self.send("250 OK")
            elif command == b"RSET":
                mail_from = None
                rcpts = []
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
                self.server.messages.put({"mail_from": mail_from, "rcpts": rcpts, "data": b"".join(chunks)})
                self.send("250 queued")
            elif command == b"NOOP":
                self.send("250 OK")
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


MSG1_TEXT = """From: Alice <alice@example.com>
To: bob@example.com, carol@example.com
Cc: dave@example.com
Bcc: eve@example.com
Subject: API ops alpha
Date: Tue, 01 Dec 2026 10:00:00 +0000
Message-ID: <apiops1@example.test>
MIME-Version: 1.0
Content-Type: multipart/related; boundary="apiops-boundary"

--apiops-boundary
Content-Type: multipart/alternative; boundary="apiops-alt"

--apiops-alt
Content-Type: text/plain; charset=utf-8

API ops plain body for alpha.
Line two.

--apiops-alt
Content-Type: text/html; charset=utf-8

<html><body><p>API ops <b>HTML</b> alpha.</p></body></html>

--apiops-alt--
--apiops-boundary
Content-Type: image/png; name="pixel.png"
Content-Transfer-Encoding: base64
Content-ID: <apiopsimg>
Content-Disposition: inline; filename="pixel.png"

iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==
--apiops-boundary--
"""

MSG2_TEXT = """From: Bob <bob@example.com>
To: carol@example.com
Subject: API ops beta
Date: Wed, 02 Dec 2026 11:00:00 +0000
Message-ID: <apiops2@example.test>
MIME-Version: 1.0
Content-Type: text/plain; charset=utf-8
Content-Transfer-Encoding: 8bit

Second API ops message with UTF-8: Héllo beta.
"""

IMPORT_EML = crlf("""From: Importer <importer@example.test>
To: imported@example.test, second@example.test
Cc: copied@example.test
Subject: API ops imported
Date: Thu, 03 Dec 2026 12:00:00 +0000
Message-ID: <imported@example.test>
MIME-Version: 1.0
Content-Type: text/plain; charset=utf-8

Imported EML body.
""").encode("utf-8")


def seed_smtp(port, raw_text):
    steps = [
        "EHLO apiops.local",
        "MAIL FROM:<seed@example.com>",
        "RCPT TO:<seed@example.com>",
        ("DATA", crlf(raw_text).encode("utf-8") + b".\r\n"),
        "QUIT",
    ]
    out = smtp_session(port, steps, wait=0.6)
    if not any("250" in x and "Mail accepted" in x for x in out):
        raise RuntimeError(f"seed SMTP failed: {out}")


class Pair:
    def __init__(self, label, ref_ports, rust_ports, ref_extra, rust_extra):
        self.label = label
        self.ref_ports = ref_ports
        self.rust_ports = rust_ports
        self.ref_extra = ref_extra
        self.rust_extra = rust_extra
        self.tmp_ref = Path(tempfile.gettempdir()) / f"apiops-ref-{label}"
        self.tmp_rust = Path(tempfile.gettempdir()) / f"apiops-rust-{label}"
        self.procs = []
        self.ref_relay = CaptureSMTPServer(("127.0.0.1", 0))
        self.rust_relay = CaptureSMTPServer(("127.0.0.1", 0))
        self.relay_threads = []

    @property
    def ref_url(self):
        return f"http://127.0.0.1:{self.ref_ports['web']}"

    @property
    def rust_url(self):
        return f"http://127.0.0.1:{self.rust_ports['web']}"

    def __enter__(self):
        for d in (self.tmp_ref, self.tmp_rust):
            shutil.rmtree(d, ignore_errors=True)
            os.makedirs(d)
        for server in (self.ref_relay, self.rust_relay):
            th = threading.Thread(target=server.serve_forever, daemon=True)
            th.start()
            self.relay_threads.append(th)
        env = os.environ.copy()
        ref_args = [
            str(REF_EXE), "--baseappdatapath", str(self.tmp_ref),
            "--urls=" + self.ref_url,
            f"--smtpport={self.ref_ports['smtp']}",
            f"--imapport={self.ref_ports['imap']}",
            f"--pop3port={self.ref_ports['pop3']}",
            "--relaysmtpserver=127.0.0.1",
            f"--relaysmtpport={self.ref_relay.server_address[1]}",
            "--relaytlsmode=None",
        ] + self.ref_extra
        rust_args = [
            str(RUST_EXE), "--baseappdatapath", str(self.tmp_rust),
            "--urls=" + self.rust_url,
            f"--smtpport={self.rust_ports['smtp']}",
            f"--imapport={self.rust_ports['imap']}",
            f"--pop3port={self.rust_ports['pop3']}",
            "--relaysmtpserver=127.0.0.1",
            f"--relaysmtpport={self.rust_relay.server_address[1]}",
            "--relaytlsmode=None",
        ] + self.rust_extra
        rp = subprocess.Popen(ref_args, cwd=str(REF_CWD), env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        sp = subprocess.Popen(rust_args, cwd=str(RUST_CWD), env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        self.procs = [rp, sp]
        check(f"{self.label}: reference server starts", wait_up(self.ref_url))
        check(f"{self.label}: Rust server starts", wait_up(self.rust_url))
        time.sleep(0.8)
        return self

    def __exit__(self, *exc):
        for p in self.procs:
            p.terminate()
            try:
                p.wait(timeout=5)
            except Exception:
                p.kill()
        for server in (self.ref_relay, self.rust_relay):
            server.shutdown()
            server.server_close()
        for th in self.relay_threads:
            th.join(timeout=3)
        shutil.rmtree(self.tmp_ref, ignore_errors=True)
        shutil.rmtree(self.tmp_rust, ignore_errors=True)


def list_messages(base, query=""):
    st, _, j = http_json(base, "/api/Messages?" + query)
    return st, j


def message_by_subject(base, subject):
    _, j = list_messages(base, "page=1&pageSize=100&mailboxName=Default&folderName=INBOX&sortColumn=receivedDate&sortIsDescending=false")
    for m in j["results"]:
        if m.get("subject") == subject:
            return m
    return None


def parse_mail(raw):
    msg = email.message_from_bytes(raw, policy=email.policy.default)
    html_parts = []
    text_parts = []
    for part in msg.walk():
        if part.is_multipart():
            continue
        ct = part.get_content_type()
        if ct == "text/html":
            html_parts.append(part.get_content())
        elif ct == "text/plain":
            text_parts.append(part.get_content())
    return {
        "from": str(msg.get("From", "")),
        "to": str(msg.get("To", "")),
        "cc": str(msg.get("Cc", "")),
        "subject": str(msg.get("Subject", "")),
        "in_reply_to": str(msg.get("In-Reply-To", "")),
        "references": str(msg.get("References", "")),
        "message_id": str(msg.get("Message-ID", "")),
        "text": "\n".join(text_parts),
        "html": "\n".join(html_parts),
    }


def flatten_parts(parts):
    out = []
    for p in parts:
        out.append(p)
        out.extend(flatten_parts(p.get("childParts") or []))
    return out


def run_operations():
    ref_ports = {"web": 5491, "smtp": 2791, "imap": 1291, "pop3": 1191}
    rust_ports = {"web": 5492, "smtp": 2792, "imap": 1292, "pop3": 1192}
    with Pair("ops", ref_ports, rust_ports, [], []) as pair:
        seed_smtp(ref_ports["smtp"], MSG1_TEXT)
        seed_smtp(rust_ports["smtp"], MSG1_TEXT)
        seed_smtp(ref_ports["smtp"], MSG2_TEXT)
        seed_smtp(rust_ports["smtp"], MSG2_TEXT)
        time.sleep(0.8)

        # /api/Messages/new with pagination/ETag/lastSeenMessageId.
        for params in (
            "mailboxName=Default&pageSize=10",
            "mailboxName=Default&pageSize=1",
        ):
            ra = http_req(pair.ref_url, "/api/Messages/new?" + params)
            rb = http_req(pair.rust_url, "/api/Messages/new?" + params)
            ja = json.loads(ra[2]) if ra[2] else None
            jb = json.loads(rb[2]) if rb[2] else None
            check(
                f"/api/Messages/new status/subjects/ETag-shape [{params}]",
                ra[0] == rb[0] == 200
                and [m["subject"] for m in ja] == [m["subject"] for m in jb]
                and (bool(ra[1].get("etag")) == bool(rb[1].get("etag")))
                and ra[1].get("cache-control") == rb[1].get("cache-control"),
                f"status {ra[0]}/{rb[0]} subjects {ja}/{jb} headers {ra[1]}/{rb[1]}",
            )
            if ra[0] == 200 and rb[0] == 200 and ra[1].get("etag") and rb[1].get("etag"):
                cond_a = http_req(pair.ref_url, "/api/Messages/new?" + params, headers={"If-None-Match": ra[1]["etag"]})
                cond_b = http_req(pair.rust_url, "/api/Messages/new?" + params, headers={"If-None-Match": rb[1]["etag"]})
                check(f"/api/Messages/new 304 revalidation [{params}]", cond_a[0] == cond_b[0] == 304 and cond_a[2] == cond_b[2] == b"")

        ref_alpha = message_by_subject(pair.ref_url, "API ops alpha")
        rust_alpha = message_by_subject(pair.rust_url, "API ops alpha")
        ref_beta = message_by_subject(pair.ref_url, "API ops beta")
        rust_beta = message_by_subject(pair.rust_url, "API ops beta")
        check("Seeded messages visible through list", all(x is not None for x in (ref_alpha, rust_alpha, ref_beta, rust_beta)))
        if not all(x is not None for x in (ref_alpha, rust_alpha, ref_beta, rust_beta)):
            return
        mapping = {ref_alpha["id"]: rust_alpha["id"], ref_beta["id"]: rust_beta["id"]}
        ra = http_req(pair.ref_url, "/api/Messages/new?mailboxName=Default&pageSize=10&lastSeenMessageId=" + ref_alpha["id"])
        rb = http_req(pair.rust_url, "/api/Messages/new?mailboxName=Default&pageSize=10&lastSeenMessageId=" + rust_alpha["id"])
        check(
            "/api/Messages/new lastSeenMessageId stops at seen message",
            ra[0] == rb[0] == 200
            and [m["subject"] for m in json.loads(ra[2])] == [m["subject"] for m in json.loads(rb[2])] == ["API ops beta"],
            f"{ra[2]!r} vs {rb[2]!r}",
        )

        # Search/sort/page over /api/Messages.
        for query in (
            "mailboxName=Default&folderName=INBOX&page=1&pageSize=10&sortColumn=subject&sortIsDescending=false",
            "mailboxName=Default&folderName=INBOX&page=1&pageSize=10&sortColumn=subject&sortIsDescending=true",
            "mailboxName=Default&folderName=INBOX&page=1&pageSize=1&sortColumn=receivedDate&sortIsDescending=false",
            "mailboxName=Default&folderName=INBOX&page=2&pageSize=1&sortColumn=receivedDate&sortIsDescending=false",
            "mailboxName=Default&folderName=INBOX&page=1&pageSize=10&sortColumn=from&sortIsDescending=false&searchTerms=beta",
        ):
            sa, ja = list_messages(pair.ref_url, query)
            sb, jb = list_messages(pair.rust_url, query)
            ja2 = norm_ids(ja, mapping)
            jb2 = norm_ids(jb, mapping)
            for x in (ja2, jb2):
                for m in x["results"]:
                    m.pop("id", None)
                    m.pop("receivedDate", None)
            check(f"/api/Messages search/sort/page [{query.split('&page=')[0]}&{query.split('&page=')[-1]}]",
                  sa == sb == 200 and ja2 == jb2,
                  f"ref={json.dumps(ja2, default=str)[:400]} rust={json.dumps(jb2, default=str)[:400]}")

        # Message detail and part endpoints.
        for label, ref_m, rust_m in (("alpha", ref_alpha, rust_alpha), ("beta", ref_beta, rust_beta)):
            ra = http_req(pair.ref_url, f"/api/Messages/{ref_m['id']}")
            rb = http_req(pair.rust_url, f"/api/Messages/{rust_m['id']}")
            da = json.loads(ra[2])
            db = json.loads(rb[2])
            parts_a = flatten_parts(da.get("parts", []))
            parts_b = flatten_parts(db.get("parts", []))
            check(
                f"Part tree ids/kinds match for {label}",
                [p.get("id") for p in parts_a] == [p.get("id") for p in parts_b]
                and [p.get("isAttachment") for p in parts_a] == [p.get("isAttachment") for p in parts_b]
                and [p.get("contentType") for p in parts_a] == [p.get("contentType") for p in parts_b],
                f"ref={[(p.get('id'), p.get('contentType')) for p in parts_a]} rust={[(p.get('id'), p.get('contentType')) for p in parts_b]}",
            )
            for p in parts_a:
                pid = p.get("id")
                if not pid:
                    continue
                for suffix, params in (("content", "?download=false"), ("content", "?download=true"), ("source", ""), ("raw", "")):
                    pa = http_req(pair.ref_url, f"/api/Messages/{ref_m['id']}/part/{urllib.parse.quote(pid)}/{suffix}{params}")
                    pb = http_req(pair.rust_url, f"/api/Messages/{rust_m['id']}/part/{urllib.parse.quote(pid)}/{suffix}{params}")
                    if suffix == "content" and params == "":
                        continue
                    body_a = norm_ids(pa[2].decode("utf-8", "replace"), mapping)
                    body_b = pb[2].decode("utf-8", "replace")
                    check(
                        f"Part {label}/{pid}/{suffix}{params} status/type/cache/body",
                        pa[0] == pb[0] and pa[1].get("content-type") == pb[1].get("content-type")
                        and pa[1].get("cache-control") == pb[1].get("cache-control")
                        and pa[1].get("content-disposition") == pb[1].get("content-disposition")
                        and body_a == body_b,
                        f"status {pa[0]}/{pb[0]} ct {pa[1].get('content-type')}/{pb[1].get('content-type')} disp {pa[1].get('content-disposition')}/{pb[1].get('content-disposition')} lens {len(body_a)}/{len(body_b)} body {body_a[:100]!r}/{body_b[:100]!r}",
                    )

        # markRead / markAllRead.
        for label, base, m in (("ref", pair.ref_url, ref_alpha), ("rust", pair.rust_url, rust_alpha)):
            st, h, b = http_req(base, f"/api/Messages/{m['id']}/markRead", method="POST")
            if label == "ref":
                ref_st_mark = (st, h.get("content-type"), b)
            else:
                check("markRead response parity", ref_st_mark == (st, h.get("content-type"), b), f"{ref_st_mark} vs {(st, h.get('content-type'), b)}")
        for base in (pair.ref_url, pair.rust_url):
            summary = message_by_subject(base, "API ops alpha")
            check("markRead clears isUnread", summary is not None and summary.get("isUnread") is False, repr(summary))
        for label, base, mid in (("ref", pair.ref_url, ref_alpha["id"]), ("rust", pair.rust_url, rust_alpha["id"])):
            st, _, b = http_req(base, f"/api/Messages/{mid}/markRead", method="POST")
            check(f"markRead idempotent on {label}", st == 200)
        ra = http_req(pair.ref_url, "/api/Messages/markAllRead?mailboxName=Default", method="POST")
        rb = http_req(pair.rust_url, "/api/Messages/markAllRead?mailboxName=Default", method="POST")
        check("markAllRead response parity", (ra[0], ra[1].get("content-type"), ra[2]) == (rb[0], rb[1].get("content-type"), rb[2]))
        for label, base in (("ref", pair.ref_url), ("rust", pair.rust_url)):
            st, j = list_messages(base, "page=1&pageSize=100&mailboxName=Default&folderName=INBOX")
            check(
                f"markAllRead leaves no unread messages on {label}",
                st == 200 and bool(j["results"]) and all(not m.get("isUnread") for m in j["results"]),
                repr(j),
            )
        ra = http_req(pair.ref_url, "/api/Messages/unreadCounts?mailboxName=Default")
        rb = http_req(pair.rust_url, "/api/Messages/unreadCounts?mailboxName=Default")
        ja = json.loads(ra[2]) if ra[2] else None
        jb = json.loads(rb[2]) if rb[2] else None
        if isinstance(ja, dict):
            ja.pop("traceId", None)
        if isinstance(jb, dict):
            jb.pop("traceId", None)
        check(
            "/api/Messages/unreadCounts route parity (no custom endpoint)",
            ra[0] == rb[0] == 400 and ra[1].get("content-type") == rb[1].get("content-type") and ja == jb,
            f"ref={(ra[0], ra[1].get('content-type'), ja)} rust={(rb[0], rb[1].get('content-type'), jb)}",
        )

        # PUT /api/Messages EML import.
        ra = http_req(pair.ref_url, "/api/Messages?mailboxName=Default&folderName=INBOX",
                      headers={"Content-Type": "message/rfc822"}, method="PUT", data=IMPORT_EML)
        rb = http_req(pair.rust_url, "/api/Messages?mailboxName=Default&folderName=INBOX",
                      headers={"Content-Type": "message/rfc822"}, method="PUT", data=IMPORT_EML)
        check(
            "PUT EML import status/content-type/UUID body",
            ra[0] == rb[0] == 200 and ra[1].get("content-type") == rb[1].get("content-type")
            and UUID_RE.fullmatch((json.loads(ra[2]) if ra[2] else "") or "") is not None
            and UUID_RE.fullmatch((json.loads(rb[2]) if rb[2] else "") or "") is not None,
            f"status {ra[0]}/{rb[0]} ct {ra[1].get('content-type')}/{rb[1].get('content-type')} bodies {ra[2]!r}/{rb[2]!r}",
        )
        ref_imported = message_by_subject(pair.ref_url, "API ops imported")
        rust_imported = message_by_subject(pair.rust_url, "API ops imported")
        check("Imported message appears in INBOX", ref_imported is not None and rust_imported is not None)
        if ref_imported and rust_imported:
            mapping[ref_imported["id"]] = rust_imported["id"]
            a = norm_ids({k: v for k, v in ref_imported.items() if k not in ("id", "receivedDate")}, mapping)
            b = {k: v for k, v in rust_imported.items() if k not in ("id", "receivedDate")}
            check("Imported summary fields match", a == b, f"ref={a} rust={b}")
            ra = http_req(pair.ref_url, f"/api/Messages/{ref_imported['id']}/raw")
            rb = http_req(pair.rust_url, f"/api/Messages/{rust_imported['id']}/raw")
            check("Imported raw body matches", ra[0] == rb[0] == 200 and ra[2] == rb[2])
        for label, base in (("ref", pair.ref_url), ("rust", pair.rust_url)):
            st, h, b = http_req(base, "/api/Messages?mailboxName=Default", headers={"Content-Type": "text/plain"}, method="PUT", data=b"x")
            if label == "ref":
                ref_bad = (st, h.get("content-type"), b)
            else:
                check("PUT import invalid content-type error parity", ref_bad == (st, h.get("content-type"), b), f"{ref_bad} vs {(st, h.get('content-type'), b)}")
            st, h, b = http_req(base, "/api/Messages?mailboxName=Default", headers={"Content-Type": "message/rfc822"}, method="PUT", data=b"")
            if label == "ref":
                ref_empty = (st, h.get("content-type"), b)
            else:
                check("PUT import empty body error parity", ref_empty == (st, h.get("content-type"), b), f"{ref_empty} vs {(st, h.get('content-type'), b)}")

        # Analysis queue POST.
        for label, base, m in (("ref", pair.ref_url, ref_alpha), ("rust", pair.rust_url, rust_alpha)):
            st, h, b = http_req(base, f"/api/Messages/{m['id']}/analysis", method="POST")
            if label == "ref":
                ref_an = (st, h.get("content-type"), json.loads(b).get("status") if b else None, json.loads(b).get("messageId") if b else None)
            else:
                jb = json.loads(b) if b else None
                cur = (st, h.get("content-type"), jb.get("status") if jb else None, jb.get("messageId") if jb else None)
                check("POST analysis status/content-type/status field",
                      ref_an[:3] == cur[:3] and ref_an[3] == ref_alpha["id"] and cur[3] == rust_alpha["id"],
                      f"ref={ref_an} rust={cur}")

        # Send / reply / relay through capture relay servers.
        send_query = urllib.parse.urlencode({
            "to": "sendto@example.test,second@example.test", "cc": "sendcc@example.test", "bcc": "sendbcc@example.test",
            "from": "sender@example.test", "deliverToAll": "true", "subject": "API ops sent",
        })
        send_body = b"<html><body><p>Sent <b>html</b> body.</p></body></html>"
        ra = http_req(pair.ref_url, "/api/Messages/send?" + send_query, headers={"Content-Type": "text/html"}, method="POST", data=send_body)
        rb = http_req(pair.rust_url, "/api/Messages/send?" + send_query, headers={"Content-Type": "text/html"}, method="POST", data=send_body)
        check("POST /api/Messages/send response parity", (ra[0], ra[1].get("content-type"), ra[2]) == (rb[0], rb[1].get("content-type"), rb[2]))
        try:
            ref_sent = pair.ref_relay.messages.get(timeout=15)
            rust_sent = pair.rust_relay.messages.get(timeout=15)
            fa, fb = parse_mail(ref_sent["data"]), parse_mail(rust_sent["data"])
            for key in ("from", "to", "cc", "subject", "html"):
                check(f"send captured {key} matches", fa[key] == fb[key], f"ref={fa[key]!r} rust={fb[key]!r}")
            check("send envelope recipients match",
                  [re.sub(r"^RCPT TO:<(.*)>$", r"\1", x, flags=re.I) for x in ref_sent["rcpts"]] == [re.sub(r"^RCPT TO:<(.*)>$", r"\1", x, flags=re.I) for x in rust_sent["rcpts"]],
                  f"ref={ref_sent['rcpts']} rust={rust_sent['rcpts']}")
        except queue.Empty:
            check("send captured messages received", False)

        reply_query = urllib.parse.urlencode({
            "to": "replyto@example.test", "cc": "", "bcc": "", "from": "replier@example.test",
            "deliverToAll": "false", "subject": "Re: API ops alpha",
        })
        reply_body = b"<html><body><p>Reply body.</p></body></html>"
        ra = http_req(pair.ref_url, f"/api/Messages/{ref_alpha['id']}/reply?{reply_query}", headers={"Content-Type": "text/html"}, method="POST", data=reply_body)
        rb = http_req(pair.rust_url, f"/api/Messages/{rust_alpha['id']}/reply?{reply_query}", headers={"Content-Type": "text/html"}, method="POST", data=reply_body)
        check("POST reply response parity", (ra[0], ra[1].get("content-type"), ra[2]) == (rb[0], rb[1].get("content-type"), rb[2]))
        try:
            ref_reply = pair.ref_relay.messages.get(timeout=15)
            rust_reply = pair.rust_relay.messages.get(timeout=15)
            fa, fb = parse_mail(ref_reply["data"]), parse_mail(rust_reply["data"])
            for key in ("from", "to", "subject", "in_reply_to", "references", "html"):
                check(f"reply captured {key} matches", fa[key] == fb[key], f"ref={fa[key]!r} rust={fb[key]!r}")
        except queue.Empty:
            check("reply captured messages received", False)

        relay_body = json.dumps({"overrideRecipientAddresses": ["override@example.test", "second-override@example.test"]}).encode()
        ra = http_req(pair.ref_url, f"/api/Messages/{ref_beta['id']}/relay", headers={"Content-Type": "application/json"}, method="POST", data=relay_body)
        rb = http_req(pair.rust_url, f"/api/Messages/{rust_beta['id']}/relay", headers={"Content-Type": "application/json"}, method="POST", data=relay_body)
        check("POST relay response parity", (ra[0], ra[1].get("content-type"), ra[2]) == (rb[0], rb[1].get("content-type"), rb[2]),
              f"{(ra[0], ra[1], ra[2][:100])} vs {(rb[0], rb[1], rb[2][:100])}")
        try:
            ref_relayed = pair.ref_relay.messages.get(timeout=15)
            rust_relayed = pair.rust_relay.messages.get(timeout=15)
            fa, fb = parse_mail(ref_relayed["data"]), parse_mail(rust_relayed["data"])
            for key in ("from", "to", "subject", "text", "message_id"):
                check(f"relay captured {key} matches", fa[key] == fb[key], f"ref={fa[key]!r} rust={fb[key]!r}")
            check("relay envelope override recipients match",
                  [re.sub(r"^RCPT TO:<(.*)>$", r"\1", x, flags=re.I) for x in ref_relayed["rcpts"]] == [re.sub(r"^RCPT TO:<(.*)>$", r"\1", x, flags=re.I) for x in rust_relayed["rcpts"]],
                  f"ref={ref_relayed['rcpts']} rust={rust_relayed['rcpts']}")
        except queue.Empty:
            check("relay captured messages received", False)

        # Sessions detail/log/delete and delete-all.
        sa = http_json(pair.ref_url, "/api/Sessions?page=1&pageSize=20")[2]
        sb = http_json(pair.rust_url, "/api/Sessions?page=1&pageSize=20")[2]
        check("Sessions list counts/keys match", sa["rowCount"] == sb["rowCount"] and set(sa["results"][0]) == set(sb["results"][0]))
        if sa["results"] and sb["results"]:
            rid, sid = sa["results"][0]["id"], sb["results"][0]["id"]
            da = http_json(pair.ref_url, f"/api/Sessions/{rid}")[2]
            db = http_json(pair.rust_url, f"/api/Sessions/{sid}")[2]
            check("Session detail keys match", set(da) == set(db), f"{sorted(da)} vs {sorted(db)}")
            for key in ("clientAddress", "clientName", "errorType", "error", "warnings"):
                if key == "clientAddress":
                    continue
                check(f"Session detail {key} matches", da.get(key) == db.get(key), f"ref={da.get(key)!r} rust={db.get(key)!r}")
            la = http_req(pair.ref_url, f"/api/Sessions/{rid}/log")
            lb = http_req(pair.rust_url, f"/api/Sessions/{sid}/log")
            check("Session log status/content-type/nonempty",
                  la[0] == lb[0] == 200 and la[1].get("content-type") == lb[1].get("content-type") and bool(la[2]) == bool(lb[2]),
                  f"{la[0]}/{lb[0]} {la[1].get('content-type')}/{lb[1].get('content-type')} lens {len(la[2])}/{len(lb[2])}")
            da_del = http_req(pair.ref_url, f"/api/Sessions/{rid}", method="DELETE")
            db_del = http_req(pair.rust_url, f"/api/Sessions/{sid}", method="DELETE")
            check("DELETE session response parity", (da_del[0], da_del[2]) == (db_del[0], db_del[2]))
            for label, base, sid_x in (("ref", pair.ref_url, rid), ("rust", pair.rust_url, sid)):
                st, h, b = http_req(base, f"/api/Sessions/{sid_x}")
                check(f"Deleted session detail 404 on {label}", st == 404, f"status={st} body={b[:80]!r}")

        ra = http_req(pair.ref_url, "/api/Sessions/*", method="DELETE")
        rb = http_req(pair.rust_url, "/api/Sessions/*", method="DELETE")
        check("DELETE all sessions response parity", (ra[0], ra[1].get("content-type"), ra[2]) == (rb[0], rb[1].get("content-type"), rb[2]), f"{ra[:3]} vs {rb[:3]}")
        for label, base in (("ref", pair.ref_url), ("rust", pair.rust_url)):
            st, _, j = http_json(base, "/api/Sessions?page=1&pageSize=20")
            check(f"Sessions empty after delete-all on {label}", st == 200 and j["rowCount"] == 0)

        # ServerLog endpoints and clear.
        for path in ("/api/ServerLog/entries", "/api/ServerLog/entries?level=Error", "/api/ServerLog/entries?search=API", "/api/ServerLog/sources", "/api/ServerLog/levels"):
            ra = http_json(pair.ref_url, path)
            rb = http_json(pair.rust_url, path)
            check(f"ServerLog endpoint {path} status/content-type/JSON type",
                  ra[0] == rb[0] == 200 and ra[1].get("content-type") == rb[1].get("content-type")
                  and type(ra[2]) is type(rb[2]),
                  f"ref={ra[:2]} rust={rb[:2]}")
        ra = http_req(pair.ref_url, "/api/ServerLog")
        rb = http_req(pair.rust_url, "/api/ServerLog")
        check("ServerLog text status/content-type/nonempty",
              ra[0] == rb[0] == 200 and ra[1].get("content-type") == rb[1].get("content-type") and bool(ra[2]) == bool(rb[2]))
        ra = http_req(pair.ref_url, "/api/ServerLog", method="DELETE")
        rb = http_req(pair.rust_url, "/api/ServerLog", method="DELETE")
        check("DELETE ServerLog response parity", (ra[0], ra[1].get("content-type"), ra[2]) == (rb[0], rb[1].get("content-type"), rb[2]))
        for label, base in (("ref", pair.ref_url), ("rust", pair.rust_url)):
            st, _, entries = http_json(base, "/api/ServerLog/entries")
            st2, _, text = http_req(base, "/api/ServerLog")[0], None, http_req(base, "/api/ServerLog")[2]
            check(f"ServerLog cleared on {label}", st == 200 and entries == [] and text == b"")

        # Delete message and delete-all.
        ra = http_req(pair.ref_url, f"/api/Messages/{ref_beta['id']}", method="DELETE")
        rb = http_req(pair.rust_url, f"/api/Messages/{rust_beta['id']}", method="DELETE")
        check("DELETE message response parity", (ra[0], ra[1].get("content-type"), ra[2]) == (rb[0], rb[1].get("content-type"), rb[2]))
        ra = http_req(pair.ref_url, f"/api/Messages/{ref_beta['id']}")
        rb = http_req(pair.rust_url, f"/api/Messages/{rust_beta['id']}")
        check("Deleted message 404 parity",
              ra[0] == rb[0] == 404 and norm_ids(ra[2].decode("utf-8", "replace"), mapping) == norm_ids(rb[2].decode("utf-8", "replace"), mapping),
              f"ref={ra[0]} {ra[2][:120]!r} rust={rb[0]} {rb[2][:120]!r}")
        ra = http_req(pair.ref_url, "/api/Messages/?mailboxName=Default", method="DELETE")
        rb = http_req(pair.rust_url, "/api/Messages/?mailboxName=Default", method="DELETE")
        check("DELETE /api/Messages/ trailing-slash response parity", (ra[0], ra[1].get("content-type"), ra[2]) == (rb[0], rb[1].get("content-type"), rb[2]),
              f"{ra[:3]} vs {rb[:3]}")
        ra = http_req(pair.ref_url, "/api/Messages/*?mailboxName=Default", method="DELETE")
        rb = http_req(pair.rust_url, "/api/Messages/*?mailboxName=Default", method="DELETE")
        check("DELETE all messages response parity", (ra[0], ra[1].get("content-type"), ra[2]) == (rb[0], rb[1].get("content-type"), rb[2]),
              f"{ra[:3]} vs {rb[:3]}")
        for label, base in (("ref", pair.ref_url), ("rust", pair.rust_url)):
            st, j = list_messages(base, "page=1&pageSize=10&mailboxName=Default&folderName=INBOX")
            check(f"Messages empty after delete-all on {label}", st == 200 and j["rowCount"] == 0, f"st={st} j={j}")

        # Server POST locked-property rejection. (A successful reference update with
        # --baseappdatapath writes to %APPDATA% due to upstream's helper behavior,
        # so avoid mutating the real user settings file in this isolated test.)
        dto_a = http_json(pair.ref_url, "/api/Server")[2]
        dto_b = http_json(pair.rust_url, "/api/Server")[2]
        dto_a["port"] = int(dto_a["port"]) + 1
        dto_b["port"] = int(dto_b["port"]) + 1
        pa = http_req(pair.ref_url, "/api/Server", headers={"Content-Type": "application/json"}, method="POST", data=json.dumps(dto_a).encode())
        pb = http_req(pair.rust_url, "/api/Server", headers={"Content-Type": "application/json"}, method="POST", data=json.dumps(dto_b).encode())
        check("POST /api/Server locked property status/content-type/body parity",
              (pa[0], pa[1].get("content-type"), pa[2]) == (pb[0], pb[1].get("content-type"), pb[2]),
              f"{(pa[0], pa[1].get('content-type'), pa[2][:200])} vs {(pb[0], pb[1].get('content-type'), pb[2][:200])}")


def main():
    if not REF_EXE.is_file():
        raise SystemExit(f"Reference binary not found: {REF_EXE}")
    if not RUST_EXE.is_file():
        raise SystemExit(f"Rust binary not found: {RUST_EXE}")
    run_operations()
    print("\nRESULT:", "ALL PASS" if not failures else f"{len(failures)} FAILURE(S): {failures}")
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
