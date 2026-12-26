#!/usr/bin/env python3
"""Scripting-hook parity test against the .NET reference.

Covers command/recipient/message/credentials validation expressions:
  * number/string/false/true/custom error()/runtime error/disconnect()
  * case-insensitive injected properties (both .NET PascalCase and camelCase)
  * disconnects close silently (no SMTP response) like the reference
  * invalid syntax disables hooks at settings load
  * CRAM-MD5/XOAUTH2 credential object fields

Usage:
    python tests/parity/test_scripting_parity.py
"""
import base64
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time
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


def wait_up(base_url, timeout=90):
    end = time.time() + timeout
    while time.time() < end:
        try:
            urllib.request.urlopen(base_url + "/api/Version", timeout=1).read()
            return True
        except Exception:
            time.sleep(0.25)
    return False


def recv_reply(sock, wait=0.45):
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
    sock.settimeout(0.06)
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


def session(port, steps, wait=0.45):
    s = socket.create_connection(("127.0.0.1", port), timeout=5)
    out = [recv_reply(s, 0.3)]
    closed = "<EOF>" in out[0]
    for st in steps:
        if closed:
            out.append("<CLOSED>")
            continue
        try:
            s.sendall((st + "\r\n").encode())
            r = recv_reply(s, wait)
            out.append(r)
            if "<EOF>" in r:
                closed = True
        except OSError:
            out.append("<CLOSED>")
            closed = True
    try:
        s.close()
    except OSError:
        pass
    return out


def normalize_cram(out):
    return [("334 <CHALLENGE>\r\n" if x.startswith("334 ") else x) for x in out]


def smtp_data_case(port, subject, body="hello", from_header=None):
    s = socket.create_connection(("127.0.0.1", port), timeout=5)
    out = [recv_reply(s, 0.3)]
    script = [("EHLO t", 0), ("MAIL FROM:<a@b.test>", 0), ("RCPT TO:<c@d.test>", 0), ("DATA", 0)]
    closed = False
    for line, _ in script:
        if closed:
            out.append("<CLOSED>")
            continue
        s.sendall((line + "\r\n").encode())
        r = recv_reply(s, 0.45)
        out.append(r)
        if "<EOF>" in r:
            closed = True
    if not closed:
        header = (f"From: {from_header}\r\n" if from_header else "")
        s.sendall((f"{header}Subject: {subject}\r\n\r\n{body}\r\n.\r\n").encode())
        r = recv_reply(s, 0.5)
        out.append(r)
        if "<EOF>" in r:
            closed = True
    if not closed:
        s.sendall(b"QUIT\r\n")
        out.append(recv_reply(s, 0.4))
    try:
        s.close()
    except OSError:
        pass
    return out


class Pair:
    def __init__(self, label, ref_ports, rust_ports, server_options):
        self.label = label
        self.ref_ports = ref_ports
        self.rust_ports = rust_ports
        self.server_options = server_options
        self.tmp_ref = Path(tempfile.gettempdir()) / f"script-ref-{label}"
        self.tmp_rust = Path(tempfile.gettempdir()) / f"script-rust-{label}"
        self.procs = []

    def __enter__(self):
        for d in (self.tmp_ref, self.tmp_rust):
            shutil.rmtree(d, ignore_errors=True)
            os.makedirs(d)
            (d / "appsettings.json").write_text(json.dumps({"ServerOptions": self.server_options}), encoding="utf-8")
        env = os.environ.copy()
        ref_url = f"http://127.0.0.1:{self.ref_ports['web']}"
        rust_url = f"http://127.0.0.1:{self.rust_ports['web']}"
        ref_args = [str(REF_EXE), "--baseappdatapath", str(self.tmp_ref), "--urls=" + ref_url,
                    f"--smtpport={self.ref_ports['smtp']}", f"--imapport={self.ref_ports['imap']}", f"--pop3port={self.ref_ports['pop3']}"]
        rust_args = [str(RUST_EXE), "--baseappdatapath", str(self.tmp_rust), "--urls=" + rust_url,
                     f"--smtpport={self.rust_ports['smtp']}", f"--imapport={self.rust_ports['imap']}", f"--pop3port={self.rust_ports['pop3']}"]
        self.procs = [
            subprocess.Popen(ref_args, cwd=str(REF_CWD), env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL),
            subprocess.Popen(rust_args, cwd=str(RUST_CWD), env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL),
        ]
        check(f"{self.label}: reference server starts", wait_up(ref_url))
        check(f"{self.label}: Rust server starts", wait_up(rust_url))
        time.sleep(0.8)
        return self

    def __exit__(self, *exc):
        for p in self.procs:
            p.terminate()
            try:
                p.wait(timeout=5)
            except Exception:
                p.kill()
        shutil.rmtree(self.tmp_ref, ignore_errors=True)
        shutil.rmtree(self.tmp_rust, ignore_errors=True)

    def both_session(self, steps, wait=0.45):
        return session(self.ref_ports["smtp"], steps, wait), session(self.rust_ports["smtp"], steps, wait)

    def both_connect(self, fn):
        return fn(self.ref_ports["smtp"]), fn(self.rust_ports["smtp"])


def run_hooks():
    cmd_expr = (
        "command.Verb == 'NOOP' && command.ArgumentsText == 'num' ? 441 : "
        "command.Verb == 'NOOP' && command.ArgumentsText == 'str' ? 'custom command reject' : "
        "command.Verb == 'NOOP' && command.ArgumentsText == 'false' ? false : "
        "command.Verb == 'NOOP' && command.ArgumentsText == 'err' ? error(451, 'custom command error!') : "
        "command.Verb == 'NOOP' && command.ArgumentsText == 'run' ? missingGlobal.foo : "
        "command.Verb == 'NOOP' && command.ArgumentsText == 'disconnect' ? disconnect() : "
        "command.Verb == 'NOOP' && command.ArgumentsText == 'props' ? error(555, [command.Verb, command.argumentsText, command.Text, command.IsValid, command.IsEmpty, command.isEmpty, String(session.Id).length > 0, session.ClientAddress.includes('127.0.0.1'), session.clientAddress.includes('127.0.0.1')].join('|')) : "
        "null"
    )
    rcpt_expr = (
        "recipient == 'bad@x.test' ? false : "
        "recipient == 'err@x.test' ? error(452, 'custom recipient error!') : "
        "recipient == 'disconnect@x.test' ? disconnect() : "
        "recipient == 'run@x.test' ? missingGlobal.foo : "
        "recipient == 'props@x.test' ? error(555, [recipient, String(session.Id).length > 0, session.ClientAddress.includes('127.0.0.1')].join('|')) : "
        "true"
    )
    msg_expr = (
        "message.Subject == 'num' ? 442 : "
        "message.Subject == 'str' ? 'custom message reject' : "
        "message.Subject == 'false' ? false : "
        "message.Subject == 'err' ? error(453, 'custom message error!') : "
        "message.Subject == 'run' ? missingGlobal.foo : "
        "message.Subject == 'disc' ? disconnect() : "
        "message.Subject == 'props' ? error(555, [message.subject, message.Subject, message.From.includes('a@b.test'), message.from.includes('a@b.test'), String(message.Id).length > 0, String(session.Id).length > 0, session.ClientAddress.includes('127.0.0.1')].join('|')) : "
        "true"
    )
    opts = {
        "CommandValidationExpression": cmd_expr,
        "RecipientValidationExpression": rcpt_expr,
        "MessageValidationExpression": msg_expr,
    }
    with Pair("hooks", {"web": 6011, "smtp": 6012, "imap": 6013, "pop3": 6014},
              {"web": 6021, "smtp": 6022, "imap": 6023, "pop3": 6024}, opts) as pair:
        a, b = pair.both_session(["EHLO t", "NOOP num", "NOOP str", "NOOP false", "NOOP err", "NOOP run", "NOOP props", "NOOP disconnect"])
        check("Command hook response variants match reference", a == b, f"ref={a!r} rust={b!r}")
        check("Command hook numeric/string/false/error/runtime responses present",
              any(x.startswith("441 Command rejected by CommandValidationExpression") for x in a)
              and any("554 custom command reject" in x for x in a)
              and any("554 Message rejected by CommandValidationExpression" in x for x in a)
              and any("451 custom command error!" in x for x in a)
              and any("554 CommandValidationExpression failed" in x for x in a),
              f"ref={a!r}")
        check("Command hook PascalCase/camelCase + extra fields expose reference values",
              any("555 NOOP|props|NOOP props|true|true|true|true|true|true" in x.strip() for x in a), f"ref={a!r}")
        check("Command hook disconnect closes connection without response", a[-1].strip() == "<EOF>", f"ref={a!r}")

        for label, rcpt, expect in [
            ("valid", "ok@x.test", "250 Recipient accepted"),
            ("false", "bad@x.test", "550 Recipient rejected"),
            ("error", "err@x.test", "452 custom recipient error!"),
            ("runtime", "run@x.test", "550 Recipient rejected"),
            ("props", "props@x.test", "555 props@x.test|true|true"),
            ("disconnect", "disconnect@x.test", "<EOF>"),
        ]:
            steps = ["EHLO t", "MAIL FROM:<a@b>", f"RCPT TO:<{rcpt}>"]
            a, b = pair.both_session(steps)
            check(f"Recipient hook {label} matches reference", a == b, f"ref={a!r} rust={b!r}")
            check(f"Recipient hook {label} yields {expect}", a[-1].strip() == expect, f"ref={a!r}")

        for subj, expect in [
            ("ok", "250 Mail accepted"),
            ("num", "442 Message rejected by MessageValidationExpression"),
            ("str", "554 custom message reject"),
            ("false", "554 Message rejected by MessageValidationExpression"),
            ("err", "453 custom message error!"),
            ("run", "554 MessageValidationExpression failed"),
            ("props", "555 props|props|true|true|true|true|true"),
            ("disc", "<EOF>"),
        ]:
            header = "a@b.test" if subj == "props" else None
            a, b = pair.both_connect(lambda port, s=subj, h=header: smtp_data_case(port, s, from_header=h))
            check(f"Message hook {subj} matches reference", a == b, f"ref={a!r} rust={b!r}")
            check(f"Message hook {subj} yields {expect}", a[5].strip() == expect, f"ref={a!r}")


def run_credentials():
    cred_expr = (
        "credentials.Type == 'USERNAME_PASSWORD' && credentials.Username == 'ok' ? true : "
        "credentials.Username == 'bad' ? false : "
        "credentials.Username == 'err' ? error(454, 'custom credential error!') : "
        "credentials.Username == 'disc' ? disconnect() : "
        "credentials.Username == 'run' ? missingGlobal.foo : "
        "credentials.Username == 'props' ? error(555, [credentials.Username, credentials.username, credentials.Password, credentials.Type, String(session.Id).length > 0, session.ClientAddress.includes('127.0.0.1')].join('|')) : "
        "credentials.Type == 'CRAMMD5' ? error(555, [credentials.Username, credentials.Challenge.length > 0, credentials.ChallengeResponse.length > 0].join('|')) : "
        "credentials.Type == 'USERNAME_ACESSTOKEN' ? error(555, [credentials.Username, credentials.AccessToken, credentials.accessToken].join('|')) : "
        "false"
    )
    opts = {"AuthenticationRequired": True, "CredentialsValidationExpression": cred_expr}
    with Pair("credentials", {"web": 6031, "smtp": 6032, "imap": 6033, "pop3": 6034},
              {"web": 6041, "smtp": 6042, "imap": 6043, "pop3": 6044}, opts) as pair:
        def plain(user):
            token = base64.b64encode(b"\x00" + user.encode() + b"\x00pass").decode()
            return ["EHLO t", "AUTH PLAIN " + token]
        for label, user, expect in [
            ("true", "ok", "235 Authenticated OK"),
            ("false", "bad", "535 Authentication failure"),
            ("error", "err", "454 custom credential error!"),
            ("runtime", "run", "535 Authentication failure"),
            ("props", "props", "555 props|props|pass|USERNAME_PASSWORD|true|true"),
            ("disconnect", "disc", "<EOF>"),
        ]:
            a, b = pair.both_session(plain(user))
            check(f"Credentials hook {label} matches reference", a == b, f"ref={a!r} rust={b!r}")
            check(f"Credentials hook {label} yields {expect}", a[-1].strip() == expect, f"ref={a!r}")

        # CRAM-MD5 exposes Challenge/ChallengeResponse/Username and Type=CRAMMD5.
        cram_resp = base64.b64encode(b"cramuser 00112233445566778899aabbccddeeff").decode()
        a, b = pair.both_session(["EHLO t", "AUTH CRAM-MD5", cram_resp])
        check("Credentials hook CRAM-MD5 object properties match reference", normalize_cram(a) == normalize_cram(b), f"ref={a!r} rust={b!r}")
        check("Credentials hook CRAM-MD5 sees CRAMMD5 type and challenge fields",
              a[-1].strip() == "555 cramuser|true|true", f"ref={a!r}")

        # XOAUTH2 exposes Username/AccessToken and Type=USERNAME_ACESSTOKEN.
        xo = base64.b64encode(b"user=xuser\x01auth=Bearer tok123\x01\x01").decode()
        a, b = pair.both_session(["EHLO t", "AUTH XOAUTH2 " + xo])
        check("Credentials hook XOAUTH2 object properties match reference", a == b, f"ref={a!r} rust={b!r}")
        check("Credentials hook XOAUTH2 sees token credential type/fields",
              a[-1].strip() == "555 xuser|tok123|tok123", f"ref={a!r}")


def run_invalid_scripts():
    opts = {
        "AuthenticationRequired": True,
        "SmtpAllowAnyCredentials": True,
        "CommandValidationExpression": "command.Verb === ",
        "RecipientValidationExpression": "recipient.includes(",
        "MessageValidationExpression": "message.subject.endsWith(",
        "CredentialsValidationExpression": "credentials.Username === ",
    }
    tmp_ref = Path(tempfile.gettempdir()) / "script-ref-invalid"
    tmp_rust = Path(tempfile.gettempdir()) / "script-rust-invalid"
    for d in (tmp_ref, tmp_rust):
        shutil.rmtree(d, ignore_errors=True)
        os.makedirs(d)
        (d / "appsettings.json").write_text(json.dumps({"ServerOptions": opts}), encoding="utf-8")
    env = os.environ.copy()
    logs = []
    procs = []
    for label, exe, cwd, d, web, smtp in [
        ("invalid-ref", REF_EXE, REF_CWD, tmp_ref, 6051, 6052),
        ("invalid-rust", RUST_EXE, RUST_CWD, tmp_rust, 6061, 6062),
    ]:
        log_path = d / "startup.log"
        log = open(log_path, "wb")
        p = subprocess.Popen([str(exe), "--baseappdatapath", str(d), "--urls=f" + "http://127.0.0.1:%d" % web,
                              f"--smtpport={smtp}", "--imapport=0", "--pop3port=0"],
                             cwd=str(cwd), env=env, stdout=log, stderr=subprocess.STDOUT)
        procs.append(p); logs.append((label, log, log_path))
    codes = {}
    for (label, log, log_path), p in zip(logs, procs):
        try:
            codes[label] = p.wait(timeout=25)
        except subprocess.TimeoutExpired:
            codes[label] = None
            p.kill()
            p.wait()
        log.close()
    check("Malformed hook expressions fail startup like reference",
          codes.get("invalid-ref") not in (None, 0) and codes.get("invalid-rust") not in (None, 0),
          f"codes={codes}")
    ref_text = logs[0][2].read_text(encoding="utf-8", errors="replace")
    rust_text = logs[1][2].read_text(encoding="utf-8", errors="replace")
    check("Malformed hook startup logs 'Hosting failed to start' on both",
          "Hosting failed to start" in ref_text and "Hosting failed to start" in rust_text,
          f"ref_has={('Hosting failed to start' in ref_text)} rust_has={('Hosting failed to start' in rust_text)}")
    shutil.rmtree(tmp_ref, ignore_errors=True)
    shutil.rmtree(tmp_rust, ignore_errors=True)

def main():
    run_hooks()
    run_credentials()
    run_invalid_scripts()
    print("RESULT: ALL PASS" if not failures else f"RESULT: {len(failures)} FAILURES")
    return 0 if not failures else 1


if __name__ == "__main__":
    sys.exit(main())
