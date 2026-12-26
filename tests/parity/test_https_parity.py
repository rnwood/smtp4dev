#!/usr/bin/env python3
"""HTTPS web listener parity test against the .NET reference.

Covers Kestrel-compatible certificate configuration used by smtp4dev:
  * Kestrel:Certificates:Default with a PFX file (appsettings.json) combined
    with both https:// and http:// in --urls
  * Kestrel:Certificates:Default from the Windows CurrentUser\\My certificate
    store via environment variables
  * Kestrel:Endpoints with an endpoint-specific PFX certificate and empty
    ServerOptions:Urls

Both servers are started with generated certificates and queried over TLS.
The TLS connection verifies the served certificate chain against the test CA
(using Python's ssl module with cafile), proving the private key was loaded.

Usage: python tests/parity/test_https_parity.py
"""
import http.client
import json
import os
import shutil
import ssl
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
REF_CWD = Path(os.environ.get("REF_CWD", str(Path(tempfile.gettempdir()) / "smtp4dev-3.21.0-release")))
REF_EXE = Path(os.environ.get("REF_EXE", str(REF_CWD / "smtp4dev.exe")))
RUST_EXE = Path(os.environ.get("RUST_EXE", str(Path(tempfile.gettempdir()) / "smtp4dev-target" / "debug" / "smtp4dev.exe")))
RUST_CWD = Path(os.environ.get("RUST_CWD", str(ROOT)))
OPENSSL = Path(os.environ.get("OPENSSL", r"C:\Program Files\Git\usr\bin\openssl.exe"))

# Reference / Rust web ports per scenario (https, optional http, store, endpoint).
REF_PORTS = [(5331, 5332), (5333, None), (5334, None)]
RUST_PORTS = [(5341, 5342), (5343, None), (5344, None)]

failures = []


def check(name, cond, detail=""):
    print(("PASS " if cond else "FAIL ") + name + (f" :: {detail}" if detail else ""), flush=True)
    if not cond:
        failures.append(name)


def make_certificates(tmp: Path):
    key = tmp / "key.pem"
    cert = tmp / "cert.pem"
    ca_key = tmp / "ca-key.pem"
    ca_cert = tmp / "ca-cert.pem"
    csr = tmp / "leaf.csr"
    ext = tmp / "leaf.ext"
    subprocess.run([str(OPENSSL), "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", str(ca_key), "-out", str(ca_cert), "-days", "2",
                    "-subj", "/CN=Smtp4dev HTTPS Test Root CA", "-addext", "basicConstraints=critical,CA:TRUE", "-addext", "keyUsage=critical,keyCertSign,cRLSign"],
                   capture_output=True, check=True)
    subprocess.run([str(OPENSSL), "req", "-newkey", "rsa:2048", "-nodes", "-keyout", str(key), "-out", str(csr), "-subj", "/CN=127.0.0.1"],
                   capture_output=True, check=True)
    ext.write_text("basicConstraints=CA:FALSE\nkeyUsage=digitalSignature,keyEncipherment\nextendedKeyUsage=serverAuth\nsubjectAltName=IP:127.0.0.1,DNS:localhost\n", encoding="utf-8")
    subprocess.run([str(OPENSSL), "x509", "-req", "-in", str(csr), "-CA", str(ca_cert), "-CAkey", str(ca_key), "-CAcreateserial", "-out", str(cert), "-days", "2", "-extfile", str(ext)],
                   capture_output=True, check=True)
    pfx = tmp / "cert.pfx"
    subprocess.run([str(OPENSSL), "pkcs12", "-export", "-out", str(pfx), "-inkey", str(key), "-in", str(cert), "-certfile", str(ca_cert), "-passout", "pass:change-me"],
                   capture_output=True, check=True)
    store_pfx = tmp / "store.pfx"
    subprocess.run([str(OPENSSL), "pkcs12", "-export", "-out", str(store_pfx), "-inkey", str(key), "-in", str(cert), "-passout", "pass:change-me"],
                   capture_output=True, check=True)
    return ca_cert, cert, key, pfx, store_pfx


def tls_get(port, path, ca_cert, timeout=5):
    ctx = ssl.create_default_context(cafile=str(ca_cert))
    conn = http.client.HTTPSConnection("127.0.0.1", port, timeout=timeout, context=ctx)
    try:
        conn.request("GET", path)
        r = conn.getresponse()
        body = r.read()
        return r.status, {k.lower(): v for k, v in r.getheaders()}, body
    finally:
        conn.close()


def http_get(port, path, timeout=5):
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=timeout)
    try:
        conn.request("GET", path)
        r = conn.getresponse()
        body = r.read()
        return r.status, {k.lower(): v for k, v in r.getheaders()}, body
    finally:
        conn.close()


def wait_https_ready(port, ca_cert, proc, log_path, timeout=120):
    deadline = time.time() + timeout
    last_err = None
    while time.time() < deadline:
        if proc.poll() is not None:
            raise RuntimeError(f"process exited {proc.returncode}: {Path(log_path).read_text(errors='replace')[-2500:]}")
        try:
            status, _, body = tls_get(port, "/api/Version", ca_cert, timeout=2)
            if status == 200:
                return
            last_err = f"status {status}: {body[:200]!r}"
        except Exception as e:
            last_err = repr(e)
        time.sleep(0.4)
    raise TimeoutError(f"{last_err}; log: {Path(log_path).read_text(errors='replace')[-2500:]}")


def start_server(exe, cwd, data_dir, args, env_extra, log_path):
    env = os.environ.copy()
    env.update(env_extra)
    log = open(log_path, "wb")
    proc = subprocess.Popen([str(exe)] + args, cwd=str(cwd), env=env, stdout=log, stderr=subprocess.STDOUT)
    return proc, log


def stop_process(proc, log):
    if proc.poll() is None:
        proc.terminate()
        try:
            proc.wait(timeout=10)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(timeout=10)
    try:
        log.close()
    except Exception:
        pass


def proto_ports(idx, rust):
    base = (2640 if rust else 2630) + idx
    return [f"--smtpport={base}", f"--imapport={base + 100}", f"--pop3port={base + 200}"]


def common_args(data_dir, extra):
    return ["--baseappdatapath", str(data_dir)] + extra


def verify_endpoint(label, port, ca_cert, http_port=None, http_port2=None):
    """Compares https API/index responses between the two running servers."""
    # handled by caller through a shared dict
    raise NotImplementedError


def scenario_default_pfx(tmp, ca_cert, pfx, ref_results, rust_results):
    for idx, (is_rust, ports, exe, cwd) in enumerate([
        (False, REF_PORTS[0], REF_EXE, REF_CWD),
        (True, RUST_PORTS[0], RUST_EXE, RUST_CWD),
    ]):
        https_port, http_port = ports
        data_dir = tmp / ("default-pfx-" + ("rust" if is_rust else "ref"))
        data_dir.mkdir()
        config = {
            "ServerOptions": {
                "Urls": f"https://127.0.0.1:{https_port};http://127.0.0.1:{http_port}",
            },
            "Kestrel": {
                "Certificates": {
                    "Default": {"Path": str(pfx), "Password": "change-me"}
                }
            },
        }
        (data_dir / "appsettings.json").write_text(json.dumps(config), encoding="utf-8")
        args = ["--baseappdatapath", str(data_dir)] + proto_ports(0, is_rust)
        log_path = tmp / ("default-pfx-" + ("rust" if is_rust else "ref") + ".log")
        proc, log = start_server(exe, cwd, data_dir, args, {}, log_path)
        try:
            wait_https_ready(https_port, ca_cert, proc, log_path)
            status, headers, body = tls_get(https_port, "/api/Version", ca_cert)
            idx_status, _, idx_body = tls_get(https_port, "/", ca_cert)
            http_status, _, http_body = http_get(http_port, "/api/Version")
            out = {
                "api_status": status,
                "api_body": body,
                "api_ct": headers.get("content-type", ""),
                "index_status": idx_status,
                "index_has_smtp4dev": b"smtp4dev" in idx_body.lower(),
                "http_status": http_status,
                "http_body": http_body,
            }
            ref_results.append(out) if not is_rust else rust_results.append(out)
        finally:
            stop_process(proc, log)


def scenario_store_cert(tmp, ca_cert, store_pfx, ref_results, rust_results, thumbprint):
    for is_rust, ports, exe, cwd in [
        (False, REF_PORTS[1], REF_EXE, REF_CWD),
        (True, RUST_PORTS[1], RUST_EXE, RUST_CWD),
    ]:
        https_port, _ = ports
        data_dir = tmp / ("store-cert-" + ("rust" if is_rust else "ref"))
        data_dir.mkdir()
        env = {
            "ServerOptions__Urls": f"https://127.0.0.1:{https_port}",
            "Kestrel__Certificates__Default__Location": "CurrentUser",
            "Kestrel__Certificates__Default__Store": "My",
            "Kestrel__Certificates__Default__Subject": "127.0.0.1",
            "Kestrel__Certificates__Default__AllowInvalid": "true",
        }
        log_path = tmp / ("store-cert-" + ("rust" if is_rust else "ref") + ".log")
        proc, log = start_server(exe, cwd, data_dir, ["--baseappdatapath", str(data_dir)] + proto_ports(1, is_rust), env, log_path)
        try:
            wait_https_ready(https_port, ca_cert, proc, log_path)
            status, headers, body = tls_get(https_port, "/api/Version", ca_cert)
            out = {"api_status": status, "api_body": body, "api_ct": headers.get("content-type", "")}
            ref_results.append(out) if not is_rust else rust_results.append(out)
        finally:
            stop_process(proc, log)


def scenario_endpoint_pfx(tmp, ca_cert, pfx, ref_results, rust_results):
    for is_rust, ports, exe, cwd in [
        (False, REF_PORTS[2], REF_EXE, REF_CWD),
        (True, RUST_PORTS[2], RUST_EXE, RUST_CWD),
    ]:
        https_port, _ = ports
        data_dir = tmp / ("endpoint-pfx-" + ("rust" if is_rust else "ref"))
        data_dir.mkdir()
        config = {
            "ServerOptions": {"Urls": ""},
            "Kestrel": {
                "Endpoints": {
                    "Https": {
                        "Url": f"https://127.0.0.1:{https_port}",
                        "Certificate": {"Path": str(pfx), "Password": "change-me"},
                    }
                }
            },
        }
        (data_dir / "appsettings.json").write_text(json.dumps(config), encoding="utf-8")
        log_path = tmp / ("endpoint-pfx-" + ("rust" if is_rust else "ref") + ".log")
        proc, log = start_server(exe, cwd, data_dir, ["--baseappdatapath", str(data_dir)] + proto_ports(2, is_rust), {}, log_path)
        try:
            wait_https_ready(https_port, ca_cert, proc, log_path)
            status, headers, body = tls_get(https_port, "/api/Version", ca_cert)
            out = {"api_status": status, "api_body": body, "api_ct": headers.get("content-type", "")}
            ref_results.append(out) if not is_rust else rust_results.append(out)
        finally:
            stop_process(proc, log)


def main():
    tmp = Path(tempfile.mkdtemp(prefix="smtp4dev-https-"))
    print(f"temp dir: {tmp}", flush=True)
    ca_cert, cert, key, pfx, store_pfx = make_certificates(tmp)
    # Trust the CA in CurrentUser Root only for importing/checking via Windows, if needed.
    # Import leaf+key into CurrentUser\My for the Kestrel store scenario.
    ps = (
        "$flags=[System.Security.Cryptography.X509Certificates.X509KeyStorageFlags]::UserKeySet -bor "
        "[System.Security.Cryptography.X509Certificates.X509KeyStorageFlags]::Exportable -bor "
        "[System.Security.Cryptography.X509Certificates.X509KeyStorageFlags]::PersistKeySet; "
        f"$c=New-Object System.Security.Cryptography.X509Certificates.X509Certificate2('{store_pfx}','change-me',$flags); "
        "$s=New-Object System.Security.Cryptography.X509Certificates.X509Store('My','CurrentUser'); "
        "$s.Open([System.Security.Cryptography.X509Certificates.OpenFlags]::ReadWrite); $s.Add($c); $s.Close(); "
        "Write-Output $c.Thumbprint"
    )
    r = subprocess.run(["powershell.exe", "-NoProfile", "-Command", ps], capture_output=True, text=True, timeout=60)
    if r.returncode != 0 or not r.stdout.strip():
        print("POWERSHELL IMPORT FAILED:", r.stdout, r.stderr)
        sys.exit(1)
    thumbprint = r.stdout.strip().splitlines()[-1].strip()
    print(f"imported store certificate thumbprint {thumbprint}", flush=True)
    try:
        default_ref, default_rust = [], []
        scenario_default_pfx(tmp, ca_cert, pfx, default_ref, default_rust)
        both = len(default_ref) == 1 and len(default_rust) == 1
        check("HTTPS (PFX default cert) + HTTP listeners start on both servers", both, f"ref={len(default_ref)} rust={len(default_rust)}")
        if both:
            a, b = default_ref[0], default_rust[0]
            check("HTTPS /api/Version status 200 on both", a["api_status"] == 200 and b["api_status"] == 200, f"ref={a['api_status']} rust={b['api_status']}")
            check("HTTPS /api/Version body identical", a["api_body"] == b["api_body"], f"ref={a['api_body']!r} rust={b['api_body']!r}")
            check("HTTPS /api/Version content-type parity", a["api_ct"].split(";")[0] == b["api_ct"].split(";")[0], f"ref={a['api_ct']} rust={b['api_ct']}")
            check("HTTPS index page status 200 + smtp4dev content on both", a["index_status"] == 200 and b["index_status"] == 200 and a["index_has_smtp4dev"] and b["index_has_smtp4dev"], f"ref={a['index_status']}/{a['index_has_smtp4dev']} rust={b['index_status']}/{b['index_has_smtp4dev']}")
            check("HTTP side-by-side listener /api/Version identical", a["http_status"] == 200 and b["http_status"] == 200 and a["http_body"] == b["http_body"], f"ref={a['http_status']} rust={b['http_status']}")

        store_ref, store_rust = [], []
        scenario_store_cert(tmp, ca_cert, store_pfx, store_ref, store_rust, thumbprint)
        both = len(store_ref) == 1 and len(store_rust) == 1
        check("HTTPS certificate store (CurrentUser\\My, Subject=127.0.0.1, env vars) works on both", both, f"ref={len(store_ref)} rust={len(store_rust)}")
        if both:
            a, b = store_ref[0], store_rust[0]
            check("Store certificate HTTPS /api/Version status 200 on both", a["api_status"] == 200 and b["api_status"] == 200, f"ref={a['api_status']} rust={b['api_status']}")
            check("Store certificate HTTPS /api/Version body identical", a["api_body"] == b["api_body"], f"ref={a['api_body']!r} rust={b['api_body']!r}")

        ep_ref, ep_rust = [], []
        scenario_endpoint_pfx(tmp, ca_cert, pfx, ep_ref, ep_rust)
        both = len(ep_ref) == 1 and len(ep_rust) == 1
        check("Kestrel:Endpoints HTTPS listener with endpoint PFX works on both", both, f"ref={len(ep_ref)} rust={len(ep_rust)}")
        if both:
            a, b = ep_ref[0], ep_rust[0]
            check("Endpoint certificate HTTPS /api/Version status 200 on both", a["api_status"] == 200 and b["api_status"] == 200, f"ref={a['api_status']} rust={b['api_status']}")
            check("Endpoint certificate HTTPS /api/Version body identical", a["api_body"] == b["api_body"], f"ref={a['api_body']!r} rust={b['api_body']!r}")
    finally:
        # Remove imported certificate(s) from CurrentUser\My.
        ps_clean = (
            "$s=New-Object System.Security.Cryptography.X509Certificates.X509Store('My','CurrentUser'); "
            "$s.Open([System.Security.Cryptography.X509Certificates.OpenFlags]::ReadWrite); "
            f"$found=$s.Certificates.Find('FindByThumbprint','{thumbprint}',$false); "
            "foreach($c in $found){$s.Remove($c)}; $s.Close()"
        )
        subprocess.run(["powershell.exe", "-NoProfile", "-Command", ps_clean], capture_output=True, text=True, timeout=60)

    if failures:
        print(f"\nRESULT: {len(failures)} FAILURE(S): {failures}")
        sys.exit(1)
    print("\nRESULT: ALL PASS")


if __name__ == "__main__":
    main()
