#!/usr/bin/env python3
"""API parity test: compares a running .NET reference smtp4dev and smtp4dev-rust.

Both servers must have been started with the same CLI options (except ports) and
must contain the same 3 seeded parity messages. See tests/parity/README.md.

Usage:
    REF_URL=http://127.0.0.1:5301 RUST_URL=http://127.0.0.1:5302 python tests/parity/test_api_parity.py
"""
import json
import os
import sys
import time
import urllib.error
import urllib.request

REF = os.environ.get("REF_URL", "http://127.0.0.1:5301").rstrip("/")
RUST = os.environ.get("RUST_URL", "http://127.0.0.1:5302").rstrip("/")
TIMEOUT = float(os.environ.get("PARITY_WAIT", "240"))

failures = []


def check(name, cond, detail=""):
    print(("PASS " if cond else "FAIL ") + name + (f" :: {detail}" if detail and not cond else ""))
    if not cond:
        failures.append(name)


def req(base, path, headers=None, method=None, data=None):
    r = urllib.request.Request(base + path, headers=headers or {}, method=method, data=data)
    try:
        with urllib.request.urlopen(r, timeout=60) as resp:
            return resp.status, {k.lower(): v for k, v in resp.headers.items()}, resp.read()
    except urllib.error.HTTPError as e:
        return e.code, {k.lower(): v for k, v in e.headers.items()}, e.read()


def jget(base, path):
    st, h, b = req(base, path)
    return st, h, json.loads(b.decode("utf-8")) if b else None


def normalize_ids(value, mapping):
    if isinstance(value, str):
        for old, new in mapping.items():
            if old and old in value:
                value = value.replace(old, new)
        return value
    if isinstance(value, list):
        return [normalize_ids(v, mapping) for v in value]
    if isinstance(value, dict):
        return {k: normalize_ids(v, mapping) for k, v in value.items()}
    return value


def summary_map(base):
    st, _, j = jget(base, "/api/Messages?page=1&pageSize=30&mailboxName=Default&folderName=INBOX&sortColumn=subject&sortIsDescending=false")
    return {m["subject"]: m for m in j["results"]}


def main():
    print(f"REF={REF} RUST={RUST}")
    # Version / client settings / server DTO
    _, _, rv = jget(REF, "/api/Version")
    _, _, sv = jget(RUST, "/api/Version")
    check("Version is identical", rv == sv, f"ref={rv} rust={sv}")
    _, _, rcs = jget(REF, "/api/ClientSettings")
    _, _, scs = jget(RUST, "/api/ClientSettings")
    check("ClientSettings identical", rcs == scs, f"ref={rcs} rust={scs}")

    _, _, rserver = jget(REF, "/api/Server")
    _, _, sserver = jget(RUST, "/api/Server")
    for k in ("port", "imapPort", "pop3Port"):
        rserver.pop(k, None); sserver.pop(k, None)
    check("/api/Server identical apart from bound ports", rserver == sserver,
          f"diff keys={[k for k in set(rserver)|set(sserver) if rserver.get(k)!=sserver.get(k)]}")

    _, _, rmb = jget(REF, "/api/Mailboxes")
    _, _, smb = jget(RUST, "/api/Mailboxes")
    check("Mailboxes identical apart from generated ids", [m["name"] for m in rmb] == [m["name"] for m in smb] and [set(m.keys()) for m in rmb] == [set(m.keys()) for m in smb])
    rf = jget(REF, "/api/Messages/folders?mailboxName=Default")[2]
    sf = jget(RUST, "/api/Messages/folders?mailboxName=Default")[2]
    check("Mailbox folders identical", rf == sf, f"ref={rf} rust={sf}")

    # Wait until both have completed analysis for all messages.
    deadline = time.time() + TIMEOUT
    rm = summary_map(REF); sm = summary_map(RUST)
    while time.time() < deadline:
        rm = summary_map(REF); sm = summary_map(RUST)
        if all(m["analysisStatus"] == "complete" for m in rm.values()) and all(m["analysisStatus"] == "complete" for m in sm.values()):
            break
        time.sleep(2)
    check("Both servers contain the same 3 seeded subjects", sorted(rm) == sorted(sm) and len(rm) == 3, f"ref={sorted(rm)} rust={sorted(sm)}")
    check("All messages analyzed on both servers", all(m["analysisStatus"] == "complete" for m in rm.values()) and all(m["analysisStatus"] == "complete" for m in sm.values()),
          f"ref={[m['analysisStatus'] for m in rm.values()]} rust={[m['analysisStatus'] for m in sm.values()]}")

    id_map = {}
    for subj in sorted(set(rm) & set(sm)):
        id_map[rm[subj]["id"]] = sm[subj]["id"]
        a = {k: v for k, v in rm[subj].items() if k not in ("id", "receivedDate")}
        b = {k: v for k, v in sm[subj].items() if k not in ("id", "receivedDate")}
        a = normalize_ids(a, id_map); b = normalize_ids(b, id_map)
        # int vs float comparison (2.5 vs 2.50, 1 vs 1.0) is equal in Python; dict key order irrelevant.
        check(f"Summary identical for '{subj}'", a == b, json.dumps({"ref": a, "rust": b}, default=str)[:600])

    for subj in sorted(set(rm) & set(sm)):
        rid = rm[subj]["id"]; sid = sm[subj]["id"]
        mapping = {rid: sid}
        # Detail
        ra = req(REF, f"/api/Messages/{rid}"); rb = req(RUST, f"/api/Messages/{sid}")
        check(f"Detail status/ETag behavior for '{subj}'", ra[0] == rb[0] == 200 and bool(ra[1].get("etag")) == bool(rb[1].get("etag")))
        if ra[0] == 200 and rb[0] == 200:
            ja = normalize_ids(json.loads(ra[2]), mapping); jb = json.loads(rb[2])
            for k in ("id", "receivedDate"):
                ja.pop(k, None); jb.pop(k, None)
            # part.messageId is the current message id on each server
            for p in jb.get("parts", []):
                if p.get("messageId") == sid: p["messageId"] = sid
            if ja != jb:
                diff = [k for k in set(ja) | set(jb) if ja.get(k) != jb.get(k)]
                check(f"Detail DTO identical for '{subj}'", False, f"diff keys={diff} first={[(k, str(ja.get(k))[:100], str(jb.get(k))[:100]) for k in diff[:3]]}")
            else:
                check(f"Detail DTO identical for '{subj}'", True)
            # conditional GET
            et = ra[1].get("etag")
            if et:
                st, _, b = req(REF, f"/api/Messages/{rid}", headers={"If-None-Match": et})
                st2, _, b2 = req(RUST, f"/api/Messages/{sid}", headers={"If-None-Match": et if False else rb[1].get("etag")})
                check(f"ETag 304 revalidation for '{subj}'", st == 304 and st2 == 304, f"ref={st} rust={st2}")

        # Text endpoints
        for suffix in ("html", "plaintext", "source", "raw", "download"):
            a = req(REF, f"/api/Messages/{rid}/{suffix}")
            b = req(RUST, f"/api/Messages/{sid}/{suffix}")
            body_a = normalize_ids(a[2].decode("utf-8", "replace"), mapping)
            body_b = b[2].decode("utf-8", "replace")
            check(f"/{suffix} status/content-type/body for '{subj}'",
                  a[0] == b[0] and a[1].get("content-type") == b[1].get("content-type") and body_a == body_b,
                  f"status {a[0]}/{b[0]} ct {a[1].get('content-type')}/{b[1].get('content-type')} lens {len(body_a)}/{len(body_b)}")
            if suffix in ("html", "plaintext", "source", "raw", "download") and a[0] == 200:
                check(f"/{suffix} cache header for '{subj}'", a[1].get("cache-control") == b[1].get("cache-control"), f"{a[1].get('cache-control')} vs {b[1].get('cache-control')}")

        # Analysis sub-endpoints
        for suffix in ("grammar", "html-compatibility", "html-validation"):
            a = jget(REF, f"/api/Messages/{rid}/{suffix}")
            b = jget(RUST, f"/api/Messages/{sid}/{suffix}")
            check(f"/{suffix} JSON identical for '{subj}'", a[0] == b[0] and a[2] == b[2],
                  f"ref={str(a[2])[:250]} rust={str(b[2])[:250]}")
        a = jget(REF, f"/api/Messages/{rid}/analysis"); b = jget(RUST, f"/api/Messages/{sid}/analysis")
        ja = normalize_ids(a[2], mapping); jb = normalize_ids(b[2], mapping)
        if isinstance(ja, dict): ja.pop("messageId", None)
        if isinstance(jb, dict): jb.pop("messageId", None)
        check(f"Unified analysis JSON identical for '{subj}'", a[0] == b[0] and ja == jb,
              f"analysis diff keys={[k for k in set(ja or {})|set(jb or {}) if (ja or {}).get(k)!=(jb or {}).get(k)] if isinstance(ja,dict) and isinstance(jb,dict) else ''}")

    # Error shapes
    for rel, expect in (("/api/Messages/not-a-guid", 400), ("/api/Sessions/not-a-guid", 400), ("/api/does-not-exist", 404)):
        a = req(REF, rel); b = req(RUST, rel)
        check(f"Error status {rel}", a[0] == b[0] == expect, f"ref={a[0]} rust={b[0]}")
        if expect == 400:
            ja = json.loads(a[2]); jb = json.loads(b[2]); ja.pop("traceId", None); jb.pop("traceId", None)
            check(f"ProblemDetails shape {rel}", ja == jb and a[1].get("content-type") == b[1].get("content-type"), f"ref={ja} rust={jb}")

    if len(rm) >= 1:
        subj = sorted(rm)[0]
        rid = rm[subj]["id"]; sid = sm[subj]["id"]
        for rel, args in (("plaintext", None),):
            pass
        # 404 UUID: message not found
        import uuid
        missing = str(uuid.uuid4())
        a = req(REF, f"/api/Messages/{missing}"); b = req(RUST, f"/api/Messages/{missing}")
        check("Message-not-found 404 status/body", a[0] == b[0] == 404 and a[2].decode() == b[2].decode(), f"{a[0]}/{b[0]} {a[2][:80]!r}/{b[2][:80]!r}")
        # Part not found
        a = req(REF, f"/api/Messages/{rid}/part/nope/content"); b = req(RUST, f"/api/Messages/{sid}/part/nope/content")
        check("Part-not-found 404 status", a[0] == b[0] == 404)
        # HTML-only plaintext 404
        html_only = [k for k in rm if "EML" in k]
        if html_only:
            a = req(REF, f"/api/Messages/{rm[html_only[0]]['id']}/plaintext")
            b = req(RUST, f"/api/Messages/{sm[html_only[0]]['id']}/plaintext")
            check("Missing plaintext 404 status/content-type/body", a[0] == b[0] == 404 and a[1].get("content-type") == b[1].get("content-type") and a[2] == b[2],
                  f"{a[0]}/{b[0]} {a[1].get('content-type')}/{b[1].get('content-type')} {a[2]!r}/{b[2]!r}")

    # Sessions parity (shape and counts)
    ra = jget(REF, "/api/Sessions?page=1&pageSize=30")[2]; rb = jget(RUST, "/api/Sessions?page=1&pageSize=30")[2]
    check("Sessions rowCount identical", ra["rowCount"] == rb["rowCount"], f"{ra['rowCount']} vs {rb['rowCount']}")
    if ra["results"] and rb["results"]:
        check("Session keys identical", set(ra["results"][0]) == set(rb["results"][0]), f"{sorted(ra['results'][0])} vs {sorted(rb['results'][0])}")
        norm = lambda s: {k: v for k, v in s.items() if k not in ("id", "startDate", "endDate")}
        check("Session values identical apart from ids/dates", [norm(s) for s in ra["results"]] == [norm(s) for s in rb["results"]],
              f"{[norm(s) for s in ra['results']][:1]} vs {[norm(s) for s in rb['results']][:1]}")

    print("\nRESULT:", "ALL PASS" if not failures else f"{len(failures)} FAILURE(S): {failures}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
