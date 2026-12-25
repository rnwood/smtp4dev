#!/usr/bin/env python3
"""CLI / environment / failure-path parity test against the .NET reference.

Covers:
  * help output (`--help`, `-h`, `-?`) including exact Mono.Options wrapping
  * unknown arguments, positional arguments, missing option values and help+bad-arg
  * configuration conversion failures (invalid Int32/Int64/Boolean/enum values from
    CLI options and from environment variables), including the .NET exception text
    and stack shape
  * environment-variable binding for ServerOptions / RelayOptions / DesktopOptions
    (scalars, booleans, nested arrays such as Users/Mailboxes/AutomaticEmails),
    single-underscore variables ignored like .NET, and CLI precedence over env
    verified through `/api/Server`, `/api/Mailboxes` and `/api/Version`.

Reference .NET stack trace source locations (`in ...Program.cs:line N`) and runtime
description lines are normalized because the Rust port intentionally reports its own
runtime; every other output line is compared exactly.

Usage: python tests/parity/test_cli_parity.py
"""
import json
import os
import re
import shutil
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

ENV_WEB_PORT = 5371
ENV_SMTP_PORT = 2761
ENV_IMAP_PORT = 1361
ENV_POP3_PORT = 1161

failures = []


def check(name, cond, detail=""):
    print(("PASS " if cond else "FAIL ") + name + (f" :: {detail}" if detail else ""), flush=True)
    if not cond:
        failures.append(name)


def normalize_output(text, data_dir=None):
    text = text.replace("\r\n", "\n")
    ref_cwd_s = str(REF_CWD)
    rust_cwd_s = str(RUST_CWD)
    text = text.replace(ref_cwd_s, "<CWD>").replace(rust_cwd_s, "<CWD>")
    if data_dir:
        text = text.replace(str(data_dir), "<DATA>")
    # Rust port reports its own runtime implementation/version.
    text = re.sub(r"^\|\s+smtp4dev\s+/\s+.*$", "|  smtp4dev    /  <RUNTIME>", text, flags=re.M)
    text = re.sub(r"^\[INF\] (?:\.NET Core runtime version|Rust runtime version): .*$", "[INF] <RUNTIME_LOG>", text, flags=re.M)
    # The .NET reference includes original source file paths/line numbers in stacks.
    text = re.sub(r" in .*?Program\.cs:line \d+$", "", text, flags=re.M)
    return text.splitlines()


def run_case(exe, cwd, args, env_extra=None, data_dir=None, timeout=30):
    env = os.environ.copy()
    for k in list(env.keys()):
        if k.startswith("ServerOptions") or k.startswith("RelayOptions") or k.startswith("DesktopOptions") or k.startswith("ClientOptions") or k.startswith("Kestrel"):
            env.pop(k, None)
    if env_extra:
        env.update(env_extra)
    full_args = [str(exe)] + args
    if data_dir is not None:
        full_args = [str(exe), "--baseappdatapath", str(data_dir)] + args
    r = subprocess.run(full_args, cwd=str(cwd), env=env, capture_output=True, timeout=timeout)
    out = r.stdout.decode("utf-8", "replace")
    err = r.stderr.decode("utf-8", "replace")
    return r.returncode, out, err


def compare_exact_case(name, args, env_extra=None, use_data=False, expect_rc=None):
    ref_dir = None
    rust_dir = None
    if use_data:
        base = Path(tempfile.mkdtemp(prefix="smtp4dev-cli-"))
        ref_dir = base / "ref"
        rust_dir = base / "rust"
        ref_dir.mkdir()
        rust_dir.mkdir()
    try:
        rc_ref, out_ref, err_ref = run_case(REF_EXE, REF_CWD, args, env_extra, ref_dir)
        rc_rust, out_rust, err_rust = run_case(RUST_EXE, RUST_CWD, args, env_extra, rust_dir)
        n_ref = normalize_output(out_ref, ref_dir)
        n_rust = normalize_output(out_rust, rust_dir)
        n_err_ref = normalize_output(err_ref, ref_dir)
        n_err_rust = normalize_output(err_rust, rust_dir)
        # Paths inside DataDir lines should compare structurally (<DATA> replaced above).
        ok = (rc_ref == rc_rust) and (n_ref == n_rust) and (n_err_ref == n_err_rust)
        if expect_rc is not None:
            ok = ok and rc_rust == expect_rc
        detail = ""
        if not ok:
            import difflib
            diff = list(difflib.unified_diff(n_ref, n_rust, fromfile="ref", tofile="rust", lineterm=""))
            detail = f"rc ref={rc_ref} rust={rc_rust}; " + " | ".join(diff[:16])
        check(name, ok, detail[:1500])
    finally:
        if use_data:
            shutil.rmtree(base, ignore_errors=True)


def wait_api(base_url, proc, timeout=120):
    deadline = time.time() + timeout
    while time.time() < deadline:
        if proc.poll() is not None:
            raise RuntimeError(f"server exited {proc.returncode}")
        try:
            with urllib.request.urlopen(base_url + "/api/Version", timeout=2) as r:
                if r.status == 200:
                    r.read()
                    return
        except Exception:
            time.sleep(0.4)
    raise TimeoutError(f"server at {base_url} did not become ready")


def get_json(url):
    with urllib.request.urlopen(url, timeout=10) as r:
        return r.status, json.loads(r.read().decode("utf-8"))


def start_env_server(label, exe, cwd, data_dir, env_extra, extra_args):
    env = os.environ.copy()
    for k in list(env.keys()):
        if k.startswith("ServerOptions") or k.startswith("RelayOptions") or k.startswith("DesktopOptions") or k.startswith("ClientOptions") or k.startswith("Kestrel"):
            env.pop(k, None)
    env.update(env_extra)
    log_path = data_dir.parent / f"{label}.log"
    log = open(log_path, "wb")
    proc = subprocess.Popen([str(exe), "--baseappdatapath", str(data_dir)] + extra_args,
                           cwd=str(cwd), env=env, stdout=log, stderr=subprocess.STDOUT)
    return proc, log


def run_env_case():
    base = Path(tempfile.mkdtemp(prefix="smtp4dev-cli-env-"))
    env = {
        "ServerOptions__Urls": f"http://127.0.0.1:{ENV_WEB_PORT}",
        "ServerOptions__Port": str(ENV_SMTP_PORT),
        "ServerOptions__HostName": "env-host.test",
        "ServerOptions__AllowRemoteConnections": "false",
        "ServerOptions__NumberOfMessagesToKeep": "42",
        "ServerOptions__NumberOfSessionsToKeep": "43",
        "ServerOptions__DisableIPv6": "true",
        "ServerOptions__AuthenticationRequired": "true",
        "ServerOptions__Pop3SecureConnectionRequired": "true",
        "ServerOptions__ImapPort": str(ENV_IMAP_PORT),
        "ServerOptions__Pop3Port": str(ENV_POP3_PORT),
        "ServerOptions__Users__0__Username": "envuser",
        "ServerOptions__Users__0__Password": "envpass",
        "ServerOptions__Users__0__DefaultMailbox": "EnvBox",
        "ServerOptions__Mailboxes__0__Name": "EnvMailbox",
        "ServerOptions__Mailboxes__0__Recipients": "env@example.com",
        "RelayOptions__SmtpServer": "relay.env.test",
        "RelayOptions__SmtpPort": "2525",
        "RelayOptions__TlsMode": "SslOnConnect",
        "RelayOptions__Login": "relayuser",
        "RelayOptions__Password": "relaypass",
        "RelayOptions__SenderAddress": "relay@env.test",
        "RelayOptions__AutomaticEmails__0": "auto1@env.test",
        "RelayOptions__AutomaticEmails__1": "auto2@env.test",
        "DesktopOptions__MinimiseToTrayIcon": "false",
        # Single-underscore .NET environment variables are top-level keys and must be ignored.
        "ServerOptions_Port": "9999",
        "ServerOptions_HostName": "single-underscore-ignored",
    }
    # CLI --sessionstokeep overrides the env value of 43.
    cli_args = ["--sessionstokeep=44"]
    results = {}
    try:
        for label, exe, cwd in [("ref", REF_EXE, REF_CWD), ("rust", RUST_EXE, RUST_CWD)]:
            data_dir = base / f"data-{label}"
            data_dir.mkdir()
            proc, log = start_env_server(label, exe, cwd, data_dir, env, cli_args)
            try:
                wait_api(f"http://127.0.0.1:{ENV_WEB_PORT}", proc, timeout=120)
                st, server = get_json(f"http://127.0.0.1:{ENV_WEB_PORT}/api/Server")
                # The reference seeds Default and configured mailboxes from a
                # hosted service that can still be running right after Kestrel
                # starts, and its insertion order is racy (both orders observed).
                # Wait for the configured set, then compare names/shapes without
                # assuming a specific order.
                mailboxes = []
                for _ in range(50):
                    st2, mailboxes = get_json(f"http://127.0.0.1:{ENV_WEB_PORT}/api/Mailboxes")
                    if {m.get("name") for m in mailboxes} == {"Default", "EnvMailbox"}:
                        break
                    time.sleep(0.2)
                st3, version = get_json(f"http://127.0.0.1:{ENV_WEB_PORT}/api/Version")
            finally:
                if proc.poll() is None:
                    proc.terminate()
                    try:
                        proc.wait(timeout=5)
                    except Exception:
                        proc.kill()
                log.close()
            results[label] = {"server": server, "mailboxes": mailboxes, "version": version}
        ref, rust = results["ref"], results["rust"]
        server_ok = ref["server"] == rust["server"]
        detail = ""
        if not server_ok:
            diffs = []
            for k in sorted(set(ref["server"].keys()) | set(rust["server"].keys())):
                if ref["server"].get(k) != rust["server"].get(k):
                    diffs.append(f"{k}: ref={ref['server'].get(k)!r} rust={rust['server'].get(k)!r}")
            detail = "; ".join(diffs[:14])
        check("Environment-bound /api/Server DTO identical to reference", server_ok, detail[:1500])
        ref_shapes = {m["name"]: set(m.keys()) for m in ref["mailboxes"]}
        rust_shapes = {m["name"]: set(m.keys()) for m in rust["mailboxes"]}
        mb_ok = ref_shapes == rust_shapes
        check("Environment-bound /api/Mailboxes name set/shape identical to reference", mb_ok, f"ref={[m['name'] for m in ref['mailboxes']]} rust={[m['name'] for m in rust['mailboxes']]}")
        check("Environment-bound /api/Version identical to reference", ref["version"] == rust["version"])
        s = rust["server"]
        check("Env mapping values observed in Rust server DTO",
              s.get("port") == ENV_SMTP_PORT and s.get("hostName") == "env-host.test" and s.get("numberOfMessagesToKeep") == 42
              and s.get("numberOfSessionsToKeep") == 44 and s.get("disableIPv6") is True
              and s.get("authenticationRequired") is True and s.get("relaySmtpServer") == "relay.env.test"
              and s.get("relaySmtpPort") == 2525 and s.get("relayTlsMode") == "SslOnConnect"
              and s.get("relayLogin") == "relayuser" and s.get("relaySenderAddress") == "relay@env.test"
              and s.get("desktopMinimiseToTrayIcon") is False
              and any(u.get("username") == "envuser" and u.get("defaultMailbox") == "EnvBox" for u in (s.get("users") or []))
              and s.get("relayAutomaticEmails") == ["auto1@env.test", "auto2@env.test"],
              json.dumps({k: s.get(k) for k in ["port", "hostName", "numberOfMessagesToKeep", "numberOfSessionsToKeep", "relaySmtpServer", "relayTlsMode", "relayAutomaticEmails", "users", "desktopMinimiseToTrayIcon"]})[:900])
    finally:
        shutil.rmtree(base, ignore_errors=True)


def main():
    print(f"reference: {REF_EXE}")
    print(f"rust: {RUST_EXE}", flush=True)

    # Help output: exact Mono.Options wrapping/line count and body equality.
    for label, args in [("--help", ["--help"]), ("-h", ["-h"]), ("-?", ["-?"])]:
        rc_ref, out_ref, _ = run_case(REF_EXE, REF_CWD, args)
        rc_rust, out_rust, _ = run_case(RUST_EXE, RUST_CWD, args)
        lines_ref = normalize_output(out_ref)
        lines_rust = normalize_output(out_rust)
        body_ref = lines_ref[next((i for i, l in enumerate(lines_ref) if "For information about default values" in l), 0):]
        body_rust = lines_rust[next((i for i, l in enumerate(lines_rust) if "For information about default values" in l), 0):]
        check(f"CLI help {label} full output parity", rc_ref == rc_rust == 0 and lines_ref == lines_rust, f"ref_lines={len(out_ref.splitlines())} rust_lines={len(out_rust.splitlines())}")
        check(f"CLI help {label} option-description body parity", body_ref == body_rust, f"ref={len(body_ref)} rust={len(body_rust)}")
        if label == "--help":
            check("CLI --help total line count matches reference (191)", len(out_ref.splitlines()) == 191 and len(out_rust.splitlines()) == 191, f"ref={len(out_ref.splitlines())} rust={len(out_rust.splitlines())}")

    compare_exact_case("Unknown argument output parity", ["--doesnotexist"], expect_rc=1)
    compare_exact_case("Positional argument rejection parity", ["unexpected"], expect_rc=1)
    compare_exact_case("Unknown argument + --help parity", ["--doesnotexist", "--help"], expect_rc=0)
    compare_exact_case("Missing required option value parity", ["--smtpport"], expect_rc=1)
    compare_exact_case("Missing --user value parity", ["--user"], expect_rc=1)

    # Configuration conversion failures (CLI values bind before Install location logs).
    compare_exact_case("Invalid CLI Int32 conversion exception parity (--smtpport=abc)", ["--smtpport=abc"], expect_rc=1)
    compare_exact_case("Invalid CLI Int32 relay conversion parity (--relaysmtpport=abc)", ["--relaysmtpport=abc"], expect_rc=1)
    compare_exact_case("Invalid CLI Int32 IMAP conversion parity (--imapport=abc)", ["--imapport=abc"], expect_rc=1)
    compare_exact_case("Invalid CLI Int64 conversion parity (--maxmessagesize=abc)", ["--maxmessagesize=abc"], expect_rc=1)
    compare_exact_case("Invalid CLI enum conversion parity (--tlsmode=Bogus)", ["--tlsmode=Bogus"], expect_rc=1)
    compare_exact_case("Invalid CLI relay enum conversion parity (--relaytlsmode=Bogus)", ["--relaytlsmode=Bogus"], expect_rc=1)
    compare_exact_case("Invalid CLI empty Int32 conversion parity (--smtpport=)", ["--smtpport="], use_data=True, expect_rc=1)

    # Environment-bound configuration conversion failures bind after the path logs.
    compare_exact_case("Invalid env Boolean conversion parity", [], env_extra={"ServerOptions__AuthenticationRequired": "abc"}, use_data=True, expect_rc=1)
    compare_exact_case("Invalid env enum conversion parity", [], env_extra={"ServerOptions__TlsMode": "Bogus"}, use_data=True, expect_rc=1)
    compare_exact_case("Invalid env Int32 conversion parity", [], env_extra={"ServerOptions__Port": "abc"}, use_data=True, expect_rc=1)
    # RelayOptions binding happens lazily inside hosted-service startup, so the reference
    # logs a host error before the fatal handler (with a deeper hosting stack after Bind).
    env_relay = {"RelayOptions__TlsMode": "Bogus"}
    d_ref = Path(tempfile.mkdtemp(prefix="smtp4dev-cli-relayref-"))
    d_rust = Path(tempfile.mkdtemp(prefix="smtp4dev-cli-relayrust-"))
    try:
        rc_r, out_r, err_r = run_case(REF_EXE, REF_CWD, [], env_relay, d_ref)
        rc_s, out_s, err_s = run_case(RUST_EXE, RUST_CWD, [], env_relay, d_rust)
        nr = normalize_output(out_r, d_ref)
        ns = normalize_output(out_s, d_rust)
        exc = "System.InvalidOperationException: Failed to convert configuration value 'Bogus' at 'RelayOptions:TlsMode' to type 'MailKit.Security.SecureSocketOptions'."
        inner1 = " ---> System.FormatException: Bogus is not a valid value for SecureSocketOptions."
        inner2 = " ---> System.ArgumentException: Requested value 'Bogus' was not found."
        def prefix_ok(lines):
            try:
                e = lines.index("[ERR] Hosting failed to start")
                f = lines.index("[FTL] A unhandled exception occurred.")
                return (f > e and lines[e + 1] == exc and lines[e + 2] == inner1 and lines[e + 3] == inner2
                        and lines[f + 1] == exc and lines[f + 2] == inner1 and lines[f + 3] == inner2)
            except (ValueError, IndexError):
                return False
        boot_ok = nr[:nr.index("[ERR] Hosting failed to start")] == ns[:ns.index("[ERR] Hosting failed to start")] if "[ERR] Hosting failed to start" in nr and "[ERR] Hosting failed to start" in ns else False
        check("Invalid env RelayOptions enum conversion parity (host error + fatal exception)", rc_r == rc_s == 1 and boot_ok and prefix_ok(nr) and prefix_ok(ns),
              f"rc ref={rc_r} rust={rc_s}; ref_has={prefix_ok(nr)} rust_has={prefix_ok(ns)}")
    finally:
        shutil.rmtree(d_ref, ignore_errors=True)
        shutil.rmtree(d_rust, ignore_errors=True)

    run_env_case()

    if failures:
        print(f"\nRESULT: {len(failures)} FAILURE(S): {failures}")
        sys.exit(1)
    print("\nRESULT: ALL PASS")


if __name__ == "__main__":
    main()
