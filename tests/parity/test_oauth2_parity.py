#!/usr/bin/env python3
"""OAuth2 / XOAUTH2 token validation parity test against the .NET reference.

Starts a local mock OpenID Connect provider (discovery document + RSA JWKS),
starts both smtp4dev binaries with OAuth2 settings and one configured user,
then runs XOAUTH2 AUTH exchanges over SMTP with valid and invalid tokens.

Usage: python tests/parity/test_oauth2_parity.py
"""
import base64
import ctypes
from ctypes import wintypes
import json
import os
import shutil
import hashlib
import socket
import ssl
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
REF_CWD = Path(os.environ.get("REF_CWD", str(Path(tempfile.gettempdir()) / "smtp4dev-3.21.0-release")))
REF_EXE = Path(os.environ.get("REF_EXE", str(REF_CWD / "smtp4dev.exe")))
RUST_EXE = Path(os.environ.get("RUST_EXE", str(Path(tempfile.gettempdir()) / "smtp4dev-target" / "debug" / "smtp4dev.exe")))
RUST_CWD = Path(os.environ.get("RUST_CWD", str(ROOT)))
OPENSSL = Path(os.environ.get("OPENSSL", r"C:\Program Files\Git\usr\bin\openssl.exe"))
IDP_PORT = 5410
REF_WEB, RUST_WEB = 5321, 5322
REF_SMTP, RUST_SMTP = 2621, 2622

failures = []


def check(name, cond, detail=""):
    print(("PASS " if cond else "FAIL ") + name + (f" :: {detail}" if detail else ""), flush=True)
    if not cond:
        failures.append(name)



def _click_yes_on_process_dialogs(pid, timeout=15.0):
    """Clicks Yes on the Windows certificate store confirmation dialog owned by pid."""
    user32 = ctypes.windll.user32
    EnumWindows = user32.EnumWindows
    EnumChildWindows = user32.EnumChildWindows
    GetWindowTextW = user32.GetWindowTextW
    GetClassNameW = user32.GetClassNameW
    GetWindowThreadProcessId = user32.GetWindowThreadProcessId
    BM_CLICK = 0x00F5
    deadline = time.time() + timeout
    clicked = False
    while time.time() < deadline:
        tops = []

        def top_cb(h, l):
            p = wintypes.DWORD()
            GetWindowThreadProcessId(h, ctypes.byref(p))
            if p.value == pid:
                cls = ctypes.create_unicode_buffer(64)
                GetClassNameW(h, cls, 64)
                if cls.value == "#32770":
                    tops.append(h)
            return True

        EnumWindows(ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)(top_cb), 0)
        for top in tops:
            buttons = []

            def child_cb(h, l):
                cls = ctypes.create_unicode_buffer(64)
                GetClassNameW(h, cls, 64)
                if cls.value == "Button":
                    text = ctypes.create_unicode_buffer(64)
                    GetWindowTextW(h, text, 64)
                    buttons.append((h, text.value))
                return True

            EnumChildWindows(top, ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)(child_cb), 0)
            for h, text in buttons:
                if text.replace("&", "").strip().lower() == "yes":
                    user32.PostMessageW(h, BM_CLICK, 0, 0)
                    clicked = True
                    break
            if clicked:
                break
        time.sleep(0.2)
    return clicked


def run_powershell_confirming_store(ps_code, timeout=20):
    proc = subprocess.Popen(["powershell.exe", "-NoProfile", "-Command", ps_code], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    deadline = time.time() + timeout
    while time.time() < deadline:
        if proc.poll() is not None:
            break
        _click_yes_on_process_dialogs(proc.pid, timeout=0.3)
        time.sleep(0.1)
    out, err = proc.communicate(timeout=5)
    if proc.returncode != 0:
        raise RuntimeError(f"powershell certificate store operation failed: {err.decode(errors='replace')}")
    return out.decode(errors="replace")


def b64u(data: bytes) -> str:
    return base64.urlsafe_b64encode(data).decode().rstrip("=")


def make_jwt(header, payload, key_path, alg="sha256"):
    signing_input = b64u(json.dumps(header, separators=(",", ":")).encode()) + "." + b64u(json.dumps(payload, separators=(",", ":")).encode())
    sig = subprocess.run([str(OPENSSL), "dgst", f"-{alg}", "-sign", str(key_path)], input=signing_input.encode(), capture_output=True, check=True).stdout
    return signing_input + "." + b64u(sig)


def smtp_xoauth2(port, sasl_text):
    s = socket.create_connection(("127.0.0.1", port), timeout=10)
    f = s.makefile("rwb", buffering=0)

    def read_resp():
        lines = []
        while True:
            line = f.readline().decode("utf-8", "replace").rstrip("\r\n")
            lines.append(line)
            if len(line) < 4 or line[3] != "-":
                break
        return lines

    banner = read_resp()
    f.write(b"EHLO oauth2.test\r\n")
    ehlo = read_resp()
    f.write(b"AUTH XOAUTH2 " + base64.b64encode(sasl_text.encode()).decode().encode() + b"\r\n")
    responses = []
    for _ in range(3):
        resp = read_resp()
        responses.append(resp[0])
        code = resp[0][:3]
        if code in ("235", "535"):
            break
        if code == "334":
            f.write(b"\r\n")
        else:
            break
    f.write(b"QUIT\r\n")
    try:
        read_resp()
    except Exception:
        pass
    s.close()
    return banner, ehlo, responses


def wait_ready(url, proc, log_path, timeout=120):
    deadline = time.time() + timeout
    while time.time() < deadline:
        if proc.poll() is not None:
            raise RuntimeError(f"process exited {proc.returncode}: {Path(log_path).read_text(errors='replace')[-1500:]}")
        try:
            with urllib.request.urlopen(url + "/api/Version", timeout=2) as r:
                r.read()
            return
        except Exception:
            time.sleep(0.5)
    raise TimeoutError(Path(log_path).read_text(errors='replace')[-1500:])


def main():
    tmp = Path(tempfile.mkdtemp(prefix="smtp4dev-oauth2-"))
    key = tmp / "idp-key.pem"
    cert = tmp / "idp-cert.pem"
    ca_key = tmp / "ca-key.pem"
    ca_cert = tmp / "ca-cert.pem"
    cert_der = tmp / "ca-cert.cer"
    csr = tmp / "idp.csr"
    ext = tmp / "leaf.ext"
    # A proper CA + leaf chain: Rustls (unlike Windows/.NET) rejects CA:TRUE certs used as end-entity certs.
    subprocess.run([str(OPENSSL), "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", str(ca_key), "-out", str(ca_cert), "-days", "2",
                    "-subj", "/CN=Smtp4dev Test Root CA", "-addext", "basicConstraints=critical,CA:TRUE", "-addext", "keyUsage=critical,keyCertSign,cRLSign"],
                   capture_output=True, check=True)
    subprocess.run([str(OPENSSL), "req", "-newkey", "rsa:2048", "-nodes", "-keyout", str(key), "-out", str(csr), "-subj", "/CN=127.0.0.1"],
                   capture_output=True, check=True)
    ext.write_text("basicConstraints=CA:FALSE\nkeyUsage=digitalSignature,keyEncipherment\nextendedKeyUsage=serverAuth\nsubjectAltName=IP:127.0.0.1\n", encoding="utf-8")
    subprocess.run([str(OPENSSL), "x509", "-req", "-in", str(csr), "-CA", str(ca_cert), "-CAkey", str(ca_key), "-CAcreateserial", "-out", str(cert), "-days", "2", "-extfile", str(ext)],
                   capture_output=True, check=True)
    subprocess.run([str(OPENSSL), "x509", "-in", str(ca_cert), "-outform", "DER", "-out", str(cert_der)], capture_output=True, check=True)
    thumbprint = hashlib.sha1(cert_der.read_bytes()).hexdigest().upper()
    # Trust the local test CA for the current user so the .NET HttpClient accepts the local HTTPS IDP.
    # Use the .NET X509Store API (silent); certutil shows an interactive Security Warning dialog.
    add_ps = (f"$c=New-Object System.Security.Cryptography.X509Certificates.X509Certificate2('{cert_der}'); "
              "$s=New-Object System.Security.Cryptography.X509Certificates.X509Store('Root','CurrentUser'); "
              "$s.Open([System.Security.Cryptography.X509Certificates.OpenFlags]::ReadWrite); $s.Add($c); $s.Close()")
    run_powershell_confirming_store(add_ps)
    modulus_line = subprocess.run([str(OPENSSL), "rsa", "-in", str(key), "-noout", "-modulus"], capture_output=True, text=True, check=True).stdout.strip()
    modulus = bytes.fromhex(modulus_line.split("=")[1])
    n = b64u(modulus)
    issuer = f"https://127.0.0.1:{IDP_PORT}"
    audience = "https://smtp4dev.test/api"
    jwks = {"keys": [{"kty": "RSA", "use": "sig", "kid": "test-key", "alg": "RS256", "n": n, "e": "AQAB"}]}
    metadata = {"issuer": issuer, "jwks_uri": f"{issuer}/jwks", "authorization_endpoint": f"{issuer}/authorize", "token_endpoint": f"{issuer}/token"}

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def do_GET(self):
            data = metadata if self.path.rstrip("/") == "/.well-known/openid-configuration" else (jwks if self.path == "/jwks" else None)
            if data is None:
                self.send_response(404); self.end_headers(); return
            body = json.dumps(data).encode()
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)

    server = ThreadingHTTPServer(("127.0.0.1", IDP_PORT), Handler)
    ssl_ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    ssl_ctx.load_cert_chain(certfile=str(cert), keyfile=str(key))
    server.socket = ssl_ctx.wrap_socket(server.socket, server_side=True)
    threading.Thread(target=server.serve_forever, daemon=True).start()

    def start_server(exe, cwd, label, web_port, smtp_port, env_extra=None):
        data = tmp / f"data-{label}"
        data.mkdir()
        log_path = tmp / f"{label}.log"
        log = open(log_path, "wb")
        args = [
            str(exe), "--baseappdatapath", str(data), f"--urls=http://127.0.0.1:{web_port}",
            f"--smtpport={smtp_port}", "--imapport=", "--pop3port=",
            "--smtpallowanycredentials-", "--authenticationrequired",
            "--user=alice@example.com=secret",
            f"--oauth2authority={issuer}", f"--oauth2audience={audience}", f"--oauth2issuer={issuer}",
        ]
        env = dict(os.environ)
        if env_extra:
            env.update(env_extra)
        return subprocess.Popen(args, cwd=str(cwd), stdout=log, stderr=subprocess.STDOUT, env=env), log, log_path

    ref, ref_log, ref_log_path = start_server(REF_EXE, REF_CWD, "ref", REF_WEB, REF_SMTP)
    rust, rust_log, rust_log_path = start_server(RUST_EXE, RUST_CWD, "rust", RUST_WEB, RUST_SMTP, {"SSL_CERT_FILE": str(ca_cert)})
    try:
        wait_ready(f"http://127.0.0.1:{REF_WEB}", ref, ref_log_path, timeout=60)
        wait_ready(f"http://127.0.0.1:{RUST_WEB}", rust, rust_log_path, timeout=150)
        check("Both servers started with OAuth2 configuration", True)

        now = int(time.time())
        base = {"iss": issuer, "aud": audience, "sub": "alice@example.com", "exp": now + 3600, "nbf": now - 10, "iat": now}
        def token(payload, kid="test-key", alg="RS256", key_file=key, hash_alg="sha256"):
            return make_jwt({"alg": alg, "typ": "JWT", "kid": kid}, payload, key_file, hash_alg)

        valid = token(base)
        cases = [
            ("valid token with matching subject and configured user", valid, "235"),
            ("subject mismatch (token subject is another user)", token({**base, "sub": "bob@example.com"}), "535"),
            ("username not in configured users list", token({**base, "sub": "carol@example.com"}), "535"),
            ("wrong audience", token({**base, "aud": "https://other.test"}), "535"),
            ("wrong issuer", token({**base, "iss": "http://evil.test"}), "535"),
            ("expired token beyond 5 minute skew", token({**base, "exp": now - 400}), "535"),
            ("expired within 5 minute skew is accepted", token({**base, "exp": now - 60, "nbf": now - 120}), "235"),
            ("token without subject claims", token({k: v for k, v in base.items() if k != "sub"}), "535"),
            ("token without exp", token({k: v for k, v in base.items() if k != "exp"}), "535"),
            ("preferred_username claim is used before sub (matches)", token({**base, "preferred_username": "alice@example.com", "sub": "other"}), "235"),
            ("unknown kid still tries all configured signing keys", token(base, kid="other-key"), "235"),
        ]
        tampered = valid[:-4] + ("AAAA" if valid[-4:] != "AAAA" else "BBBB")
        cases.append(("invalid RSA signature", tampered, "535"))

        for label, tok, expected_final in cases:
            sasl = f"user=alice@example.com\x01auth=Bearer {tok}\x01\x01"
            rb, re, rr = smtp_xoauth2(REF_SMTP, sasl)
            sb, se, sr = smtp_xoauth2(RUST_SMTP, sasl)
            ref_final = rr[-1][:3] if rr else "none"
            rust_final = sr[-1][:3] if sr else "none"
            check(f"XOAUTH2 {label}", ref_final == rust_final == expected_final,
                  f"ref={rr} rust={sr}")
            check(f"XOAUTH2 response sequence parity: {label}", rr == sr, f"ref={rr} rust={sr}")
    finally:
        for proc, log in ((ref, ref_log), (rust, rust_log)):
            try:
                if proc.poll() is None:
                    subprocess.run(["taskkill", "/PID", str(proc.pid), "/T", "/F"], capture_output=True)
            finally:
                try:
                    log.close()
                except Exception:
                    pass
        server.shutdown()
        del_ps = (f"$s=New-Object System.Security.Cryptography.X509Certificates.X509Store('Root','CurrentUser'); "
                  "$s.Open([System.Security.Cryptography.X509Certificates.OpenFlags]::ReadWrite); "
                  f"$found=$s.Certificates.Find('FindByThumbprint','{thumbprint}',$false); "
                  "foreach($c in $found){$s.Remove($c)}; $s.Close()")
        try:
            run_powershell_confirming_store(del_ps)
        except Exception as e:
            print("warning: could not remove test root certificate:", e)

    print("\nRESULT:", "ALL PASS" if not failures else f"{len(failures)} FAILURE(S): {failures}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
