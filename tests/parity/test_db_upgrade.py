#!/usr/bin/env python3
"""Database upgrade compatibility tests between .NET smtp4dev and smtp4dev-rust.

Usage (from the smtp4dev-rust repository root):
    python tests/parity/test_db_upgrade.py

Environment overrides:
    REF_EXE, REF_CWD, RUST_EXE, RUST_CWD, APPDATA_DB

The default 3.20.1 upgrade fixture is synthetic and contains no user data. Set
APPDATA_DB to exercise a particular existing database; the script only copies
that source database before starting either server.
"""
import json
import os
import re
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
REF_CWD = Path(os.environ.get("REF_CWD", str(Path(tempfile.gettempdir()) / "smtp4dev-3.21.0-release")))
REF_EXE = Path(os.environ.get("REF_EXE", str(REF_CWD / "smtp4dev.exe")))
RUST_EXE = Path(os.environ.get("RUST_EXE", str(Path(tempfile.gettempdir()) / "smtp4dev-target" / "debug" / "smtp4dev.exe")))
RUST_CWD = Path(os.environ.get("RUST_CWD", str(ROOT)))
APPDATA_DB = Path(os.environ.get(
    "APPDATA_DB",
    str(ROOT / "tests" / "parity" / "fixtures" / "smtp4dev-3.20.1-upgrade.db"),
))

failures = []


def check(name, cond, detail=""):
    print(("PASS " if cond else "FAIL ") + name + (f" :: {detail}" if detail else ""))
    if not cond:
        failures.append(name)


def get_json(url, timeout=5):
    with urllib.request.urlopen(url, timeout=timeout) as r:
        return r.status, json.loads(r.read().decode("utf-8"))


def wait_ready(base, proc, log_path, timeout=120):
    deadline = time.time() + timeout
    while time.time() < deadline:
        if proc.poll() is not None:
            raise RuntimeError(f"process exited {proc.returncode}; log tail:\n{Path(log_path).read_text(errors='replace')[-2000:]}")
        try:
            return get_json(base + "/api/Version", timeout=2)
        except Exception:
            time.sleep(0.5)
    raise TimeoutError(f"server did not start; log tail:\n{Path(log_path).read_text(errors='replace')[-2000:]}")


def start_server(exe, cwd, data_dir, web_port, smtp_port, imap_port, pop3_port, log_path):
    args = [str(exe), "--baseappdatapath", str(data_dir), f"--urls=http://127.0.0.1:{web_port}",
            f"--smtpport={smtp_port}", f"--imapport={imap_port}", f"--pop3port={pop3_port}"]
    log = open(log_path, "wb")
    proc = subprocess.Popen(args, cwd=str(cwd), stdout=log, stderr=subprocess.STDOUT)
    return proc, log


def stop_server(proc, log):
    try:
        if proc.poll() is None:
            subprocess.run(["taskkill", "/PID", str(proc.pid), "/T", "/F"], capture_output=True)
    finally:
        try:
            log.close()
        except Exception:
            pass


def schema(path):
    con = sqlite3.connect(str(path))
    tables = {r[0]: (r[1] or "") for r in con.execute("select name, sql from sqlite_master where type='table' and name not like 'sqlite_%'")}
    migrations = [r[0] for r in con.execute("select MigrationId from __EFMigrationsHistory order by MigrationId")]
    con.close()
    normalized = {}
    for k, v in tables.items():
        s = " ".join(v.replace("\r\n", "\n").split())
        s = re.sub(r"\s+([,)])", r"\1", s)
        normalized[k] = s
    return normalized, migrations


def table_shape(path, table):
    con = sqlite3.connect(str(path))
    cols = [(r[1], r[2], r[3], r[4], r[5]) for r in con.execute(f'pragma table_info("{table}")')]
    fks = sorted(tuple(r[2:7]) for r in con.execute(f'pragma foreign_key_list("{table}")'))
    idx = sorted((r[1], r[2], r[3]) for r in con.execute(f'pragma index_list("{table}")'))
    con.close()
    return cols, fks, idx


def main():
    tmp = Path(tempfile.mkdtemp(prefix="smtp4dev-upgrade-"))
    print("temp:", tmp)
    check("Legacy 3.20.1 upgrade database exists", APPDATA_DB.exists(), str(APPDATA_DB))

    # 1) Existing older .NET DB (22 migrations, 2 messages, 3 sessions) opened by Rust.
    data_a = tmp / "appdata-db-opened-by-rust"
    data_a.mkdir()
    shutil.copy2(APPDATA_DB, data_a / "database.db")
    before_schema, before_migs = schema(data_a / "database.db")
    proc, log = start_server(RUST_EXE, RUST_CWD, data_a, 5311, 2611, 1211, 1111, tmp / "rust-on-appdata.log")
    try:
        st, ver = wait_ready("http://127.0.0.1:5311", proc, tmp / "rust-on-appdata.log", timeout=120)
        check("Rust starts on an older .NET database", st == 200, str(ver))
        st, msgs = get_json("http://127.0.0.1:5311/api/Messages?page=1&pageSize=30&mailboxName=Default&folderName=INBOX")
        check("Rust preserves existing messages after migrating old DB", msgs["rowCount"] == 2, f"rowCount={msgs['rowCount']}")
        st, sessions = get_json("http://127.0.0.1:5311/api/Sessions?page=1&pageSize=30")
        check("Rust preserves existing sessions after migrating old DB", sessions["rowCount"] == 3, f"rowCount={sessions['rowCount']}")
        if msgs["results"]:
            m = msgs["results"][0]
            check("Migrated message has parsable detail", get_json(f"http://127.0.0.1:5311/api/Messages/{m['id']}")[0] == 200)
        after_schema, after_migs = schema(data_a / "database.db")
        check("Rust migrates old DB to all 26 EF migrations", len(after_migs) == 26 and len(before_migs) == 22, f"{len(before_migs)} -> {len(after_migs)}")
        check("Rust-added tables/columns match current schema", set(after_schema) == set(before_schema), f"tables={sorted(after_schema)}")
    finally:
        stop_server(proc, log)

    # 2) Rust-migrated DB opened by the current .NET binary (in-place round trip).
    data_b = tmp / "appdata-db-rust-migrated-opened-by-dotnet"
    data_b.mkdir()
    shutil.copy2(data_a / "database.db", data_b / "database.db")
    proc, log = start_server(REF_EXE, REF_CWD, data_b, 5312, 2612, 1212, 1112, tmp / "ref-on-rustdb.log")
    try:
        st, ver = wait_ready("http://127.0.0.1:5312", proc, tmp / "ref-on-rustdb.log", timeout=60)
        check(".NET starts on the Rust-migrated database", st == 200, str(ver))
        st, msgs = get_json("http://127.0.0.1:5312/api/Messages?page=1&pageSize=30&mailboxName=Default&folderName=INBOX")
        check(".NET reads messages from Rust-migrated DB", msgs["rowCount"] == 2, f"rowCount={msgs['rowCount']}")
        st, sessions = get_json("http://127.0.0.1:5312/api/Sessions?page=1&pageSize=30")
        check(".NET reads sessions from Rust-migrated DB", sessions["rowCount"] >= 3, f"rowCount={sessions['rowCount']}")
    finally:
        stop_server(proc, log)

    # 3) Fresh DBs created by each implementation have identical tables/SQL/migrations.
    data_ref = tmp / "fresh-ref"
    data_rust = tmp / "fresh-rust"
    data_ref.mkdir(); data_rust.mkdir()
    for label, exe, cwd, data, ports in [
        ("ref", REF_EXE, REF_CWD, data_ref, (5313, 2613, 1213, 1113)),
        ("rust", RUST_EXE, RUST_CWD, data_rust, (5314, 2614, 1214, 1114)),
    ]:
        proc, log = start_server(exe, cwd, data, *ports, tmp / f"fresh-{label}.log")
        try:
            wait_ready(f"http://127.0.0.1:{ports[0]}", proc, tmp / f"fresh-{label}.log", timeout=120 if label == "rust" else 60)
        finally:
            stop_server(proc, log)
    rs, rm = schema(data_ref / "database.db")
    ss, sm = schema(data_rust / "database.db")
    check("Fresh .NET and Rust DBs have identical table sets", set(rs) == set(ss), f"only_ref={sorted(set(rs)-set(ss))} only_rust={sorted(set(ss)-set(rs))}")
    check("Fresh .NET and Rust DBs have identical migrations", rm == sm, f"ref={len(rm)} rust={len(sm)}")
    diffs = [t for t in sorted(set(rs) & set(ss)) if rs[t] != ss[t]]
    check("Fresh .NET and Rust DBs have identical CREATE TABLE SQL (normalized whitespace)", not diffs, f"diffs={diffs}")

    # 4) Table structure (columns, types/nullability/defaults, FKs, indexes) after Rust
    # migrates the old APPDATA DB matches a fresh current reference DB. SQLite keeps
    # the historical CREATE TABLE text for ALTER TABLE-added columns, so compare PRAGMAs.
    shape_bad = []
    for t in sorted(set(after_schema) & set(rs)):
        if table_shape(data_a / "database.db", t) != table_shape(data_ref / "database.db", t):
            shape_bad.append(t)
    check("Upgraded old DB table structures match fresh current .NET schema", not shape_bad and set(after_schema) == set(rs), f"diffs={shape_bad}")

    print("\nRESULT:", "ALL PASS" if not failures else f"{len(failures)} FAILURE(S): {failures}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
