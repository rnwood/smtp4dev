#!/usr/bin/env python3
"""Native HTML preview regression test.

Starts the Rust smtp4dev server, seeds a MIME message containing CSS layout,
tables, flexbox, a cid inline image, a data-URL inline image and a CSS
background image, then runs the headless GPUI `capture` example and verifies
the rendered HTML preview pane pixels.

Requires the debug binaries built with:
    cargo build -p smtp4dev-cli --bin smtp4dev
    cargo build -p smtp4dev-desktop --example capture

Usage:
    python tests/parity/test_native_preview.py
"""
import base64
import os
import shutil
import smtplib
import struct
import subprocess
import sys
import time
import urllib.request
import zlib

TEMP = os.environ.get("TEMP") or os.environ.get("TMP") or "."
RUST_EXE = os.environ.get("RUST_EXE", os.path.join(TEMP, "smtp4dev-target", "debug", "smtp4dev.exe"))
CAPTURE_EXE = os.environ.get("CAPTURE_EXE", os.path.join(TEMP, "smtp4dev-target", "debug", "examples", "capture.exe"))
URL = "http://127.0.0.1:5399"

failures = []


def check(name, cond, detail=""):
    print(("PASS " if cond else "FAIL ") + name + (f" :: {detail}" if detail and not cond else ""))
    if not cond:
        failures.append(name)


def make_png(w, h, rgb):
    raw = b"".join(b"\x00" + bytes(rgb) * w for _ in range(h))

    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw))
        + chunk(b"IEND", b"")
    )


def read_png(path):
    """Minimal PNG reader for 8-bit RGB/RGBA non-interlaced screenshots."""
    data = open(path, "rb").read()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("not a PNG")
    pos = 8
    w = h = bpp = None
    idat = bytearray()
    while pos < len(data):
        (length,) = struct.unpack(">I", data[pos:pos + 4])
        tag = data[pos + 4:pos + 8]
        payload = data[pos + 8:pos + 8 + length]
        pos += 12 + length
        if tag == b"IHDR":
            w, h, depth, ctype, comp, filt, interlace = struct.unpack(">IIBBBBB", payload)
            if depth != 8 or ctype not in (2, 6) or interlace != 0:
                raise ValueError(f"unsupported PNG format depth={depth} ctype={ctype} interlace={interlace}")
            bpp = 3 if ctype == 2 else 4
        elif tag == b"IDAT":
            idat.extend(payload)
        elif tag == b"IEND":
            break
    raw = zlib.decompress(bytes(idat))
    stride = w * bpp
    rows = []
    prev = bytearray(stride)
    p = 0

    def paeth(a, b, c):
        pp = a + b - c
        pa, pb, pc = abs(pp - a), abs(pp - b), abs(pp - c)
        return a if pa <= pb and pa <= pc else (b if pb <= pc else c)

    for _ in range(h):
        ft = raw[p]
        p += 1
        line = bytearray(raw[p:p + stride])
        p += stride
        if ft == 1:
            for i in range(bpp, stride):
                line[i] = (line[i] + line[i - bpp]) & 0xFF
        elif ft == 2:
            for i in range(stride):
                line[i] = (line[i] + prev[i]) & 0xFF
        elif ft == 3:
            for i in range(stride):
                a = line[i - bpp] if i >= bpp else 0
                line[i] = (line[i] + ((a + prev[i]) >> 1)) & 0xFF
        elif ft == 4:
            for i in range(stride):
                a = line[i - bpp] if i >= bpp else 0
                b = prev[i]
                c = prev[i - bpp] if i >= bpp else 0
                line[i] = (line[i] + paeth(a, b, c)) & 0xFF
        elif ft != 0:
            raise ValueError(f"unknown PNG filter {ft}")
        rows.append(line)
        prev = line
    return w, h, bpp, rows


def color_bbox(png, target, region, tol=4, step=2):
    w, h, bpp, rows = png
    x0, y0, x1, y1 = region
    x1 = min(x1, w)
    y1 = min(y1, h)
    tr, tg, tb = target
    minx = miny = 10**9
    maxx = maxy = -1
    count = 0
    for y in range(max(0, y0), y1, step):
        row = rows[y]
        for x in range(max(0, x0), x1, step):
            o = x * bpp
            r, g, b = row[o], row[o + 1], row[o + 2]
            if abs(r - tr) <= tol and abs(g - tg) <= tol and abs(b - tb) <= tol:
                count += 1
                if x < minx: minx = x
                if x > maxx: maxx = x
                if y < miny: miny = y
                if y > maxy: maxy = y
    if count == 0:
        return None
    return (minx, miny, maxx, maxy, maxx - minx + step, maxy - miny + step, count)


def build_message():
    logo_png = make_png(40, 20, (200, 40, 40))
    dot_png = make_png(10, 10, (190, 30, 190))
    bg_png = make_png(120, 40, (34, 170, 136))
    tile_png = make_png(16, 16, (170, 120, 30))
    dot_url = "data:image/png;base64," + base64.b64encode(dot_png).decode()
    bg_url = "data:image/png;base64," + base64.b64encode(bg_png).decode()
    tile_url = "data:image/png;base64," + base64.b64encode(tile_png).decode()
    html = f'''<html><head><style>
body {{ font-family: Arial, sans-serif; background:#f4f4f4; }}
.card {{ width: 90%; max-width: 360px; margin: 0 auto; padding: 16px; border: 2px solid #3366cc; border-radius: 8px; background: #ffffff; }}
h1 {{ color: #cc0000; font-size: 22px; margin: 0 0 8px 0; }}
table.layout {{ width:100%; border-collapse: collapse; }}
td.left {{ width:50%; background:#e8f0ff; padding:8px; }}
.bar {{ display:flex; gap:8px; margin-top:10px; }}
.bar div {{ flex:1; padding:6px; color:white; text-align:center; }}
.one {{ background:#009933; }} .two {{ background:#ff9900; }}
.bg {{ width:120px; height:40px; margin-top:10px; background-image:url("{bg_url}"); }}
.grid {{ display:grid; grid-template-columns:1fr 1fr; gap:8px; margin-top:10px; }}
.g1 {{ background:#5511aa; padding:4px; color:white; }}
.g2 {{ background:#11aa55; padding:4px; color:white; }}
.grad {{ width:120px; height:20px; margin-top:10px; background:linear-gradient(to right,#ff00ff,#00ffff); }}
.tile {{ width:100px; height:32px; margin-top:10px; background-image:url("{tile_url}"); background-size:20px 20px; background-repeat:no-repeat; background-position:right bottom; }}
.clip {{ width:60px; height:24px; margin-top:10px; background:#ab12cd; clip-path:inset(4px 8px 2px 6px); }}
.poly {{ width:60px; height:40px; margin-top:10px; background:#e64920; clip-path:polygon(50% 0,100% 100%,0 100%); }}
</style></head><body>
<div class="card"><h1>Native Preview</h1>
<p>Hello <b>world</b> <a href="https://example.com">link</a>.</p>
<img src="cid:logo" alt="logo" width="40" height="20">
<img src="{dot_url}" alt="dot" width="10" height="10">
<table class="layout"><tr><td class="left">Left cell</td><td>Right cell</td></tr></table>
<div class="bar"><div class="one">One</div><div class="two">Two</div></div>
<div class="bg"></div>
<div class="grid"><div class="g1">Grid A</div><div class="g2">Grid B</div></div>
<div class="grad"></div>
<div class="tile"></div>
<div class="clip"></div>
<div class="poly"></div>
</div></body></html>'''
    rel = "===============NATIVE0001=="
    raw = (
        "From: Alice <alice@example.com>\r\n"
        "To: bob@example.com\r\n"
        "Subject: Native HTML preview\r\n"
        "MIME-Version: 1.0\r\n"
        f'Content-Type: multipart/related; boundary="{rel}"\r\n\r\n'
        f"--{rel}\r\nContent-Type: text/html; charset=\"utf-8\"\r\n\r\n{html}\r\n"
        f"--{rel}\r\nContent-Type: image/png; name=\"logo.png\"\r\n"
        "Content-Transfer-Encoding: base64\r\nContent-ID: <logo>\r\n\r\n"
        f"{base64.b64encode(logo_png).decode()}\r\n"
        f"--{rel}--\r\n"
    )
    return raw.encode("utf-8")


def main():
    if not os.path.exists(RUST_EXE):
        print(f"Rust server binary not found: {RUST_EXE}")
        sys.exit(2)
    if not os.path.exists(CAPTURE_EXE):
        print(f"Capture example not built: {CAPTURE_EXE}")
        print("Build it with: cargo build -p smtp4dev-desktop --example capture")
        sys.exit(2)
    base = os.path.join(TEMP, "native-preview-data")
    shots = os.path.join(TEMP, "native-preview-shots-run")
    shutil.rmtree(base, ignore_errors=True)
    shutil.rmtree(shots, ignore_errors=True)
    os.makedirs(base)
    os.makedirs(shots)
    env = os.environ.copy()
    proc = subprocess.Popen(
        [
            RUST_EXE,
            "--baseappdatapath", base,
            "--urls=" + URL,
            "--smtpport=2599", "--imapport=1299", "--pop3port=1199",
        ],
        cwd=os.getcwd(),
        env=env,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    try:
        up = False
        for _ in range(240):
            try:
                urllib.request.urlopen(URL + "/api/Version", timeout=1).read()
                up = True
                break
            except Exception:
                time.sleep(0.25)
        check("Rust server starts for native preview capture", up)
        if not up:
            return
        time.sleep(0.8)
        s = smtplib.SMTP("127.0.0.1", 2599, timeout=20)
        s.sendmail("alice@example.com", ["bob@example.com"], build_message())
        s.quit()
        time.sleep(1.5)
        r = subprocess.run(
            [CAPTURE_EXE, URL, shots],
            cwd=os.getcwd(),
            env=env,
            capture_output=True,
            text=True,
            timeout=240,
        )
        check("Headless capture completes", r.returncode == 0, r.stderr[-600:])
        view = os.path.join(shots, "fluent-message-view.png")
        check("Message detail screenshot captured", os.path.exists(view))
        if not os.path.exists(view):
            return
        png = read_png(view)
        region = (1200, 620, png[0], png[1])
        card = color_bbox(png, (51, 102, 204), region)
        check("CSS card border (#3366cc) painted with parsed dimensions",
              card is not None and 600 <= card[4] <= 820 and 330 <= card[5] <= 1100,
              f"bbox={card}")
        light = color_bbox(png, (232, 240, 255), region)
        check("HTML table left cell background (#e8f0ff) painted",
              light is not None and 250 <= light[4] <= 390 and 40 <= light[5] <= 110,
              f"bbox={light}")
        green = color_bbox(png, (0, 153, 51), region)
        orange = color_bbox(png, (255, 153, 0), region)
        check("Flexbox children painted side by side with equal width",
              green is not None and orange is not None
              and 250 <= green[4] <= 380 and 250 <= orange[4] <= 380
              and orange[0] > green[0] + green[4] - 4
              and abs(green[1] - orange[1]) <= 4,
              f"green={green} orange={orange}")
        if green and orange and light:
            check("Flexbox sits below the HTML table cell",
                  green[1] > light[1] + light[5],
                  f"green={green} light={light}")
        logo = color_bbox(png, (200, 40, 40), region)
        check("cid: inline image decoded and painted at its CSS/attribute size",
              logo is not None and 66 <= logo[4] <= 92 and 30 <= logo[5] <= 50,
              f"bbox={logo}")
        dot = color_bbox(png, (190, 30, 190), region, tol=5)
        check("data: URL inline image decoded and painted",
              dot is not None and 16 <= dot[4] <= 24 and 16 <= dot[5] <= 24,
              f"bbox={dot}")
        bg = color_bbox(png, (34, 170, 136), region)
        check("CSS background-image painted in its box",
              bg is not None and 210 <= bg[4] <= 270 and 60 <= bg[5] <= 100,
              f"bbox={bg}")
        if card and logo and light:
            check("Preview layout order: card border, inline image, table cell",
                  card[1] <= logo[1] < light[1],
                  f"card_y={card[1]} logo_y={logo[1]} table_y={light[1]}")
        purple = color_bbox(png, (85, 17, 170), region)
        teal = color_bbox(png, (17, 170, 85), region)
        check("CSS grid paints two equal side-by-side columns with gap",
              purple is not None and teal is not None
              and 280 <= purple[4] <= 340 and 280 <= teal[4] <= 340
              and abs(purple[4] - teal[4]) <= 4
              and abs(purple[1] - teal[1]) <= 4
              and teal[0] > purple[0] + purple[4],
              f"purple={purple} teal={teal}")
        mag = color_bbox(png, (255, 0, 255), region, tol=10)
        cyan = color_bbox(png, (0, 255, 255), region, tol=10)
        check("CSS linear-gradient painted from magenta to cyan",
              mag is not None and cyan is not None
              and 2 <= mag[4] <= 40 and 2 <= cyan[4] <= 40
              and cyan[0] > mag[0] + 180 and abs(mag[1] - cyan[1]) <= 8,
              f"magenta={mag} cyan={cyan}")
        tile_col = color_bbox(png, (170, 120, 30), region)
        check("CSS background-size + no-repeat + right/bottom position",
              tile_col is not None and 32 <= tile_col[4] <= 46 and 32 <= tile_col[5] <= 46,
              f"bbox={tile_col}")
        clip_col = color_bbox(png, (171, 18, 205), region)
        check("CSS clip-path inset clips the painted box",
              clip_col is not None and 82 <= clip_col[4] <= 100 and 28 <= clip_col[5] <= 42,
              f"bbox={clip_col}")
        poly_col = color_bbox(png, (230, 73, 32), region)
        check("CSS clip-path polygon paints a triangle rather than its bounding rectangle",
              poly_col is not None and 90 <= poly_col[4] <= 150 and 50 <= poly_col[5] <= 100
              and poly_col[6] < poly_col[4] * poly_col[5] * 0.78,
              f"bbox={poly_col}")
        # Toolbar states captured by the capture example.
        mobile_path = os.path.join(shots, "fluent-preview-mobile.png")
        zoom50_path = os.path.join(shots, "fluent-preview-zoom50.png")
        dark_path = os.path.join(shots, "fluent-preview-dark-force.png")
        check("Toolbar variant screenshots captured",
              os.path.exists(mobile_path) and os.path.exists(zoom50_path) and os.path.exists(dark_path))
        if os.path.exists(mobile_path):
            mpng = read_png(mobile_path)
            mregion = (1200, 620, mpng[0], mpng[1])
            black = color_bbox(mpng, (0, 0, 0), mregion, tol=2)
            check("Device viewport applies the 5px black frame at 393 CSS px width",
                  black is not None and 760 <= black[4] <= 850,
                  f"bbox={black}")
        if os.path.exists(zoom50_path):
            zpng = read_png(zoom50_path)
            zregion = (1200, 620, zpng[0], zpng[1])
            zcard = color_bbox(zpng, (51, 102, 204), zregion)
            check("Zoom 50% scales the preview card to half size",
                  zcard is not None and 280 <= zcard[4] <= 440,
                  f"bbox={zcard}")
        if os.path.exists(dark_path):
            dpng = read_png(dark_path)
            dregion = (1200, 620, dpng[0], dpng[1])
            inv_border = color_bbox(dpng, (204, 153, 51), dregion)
            dark_bg = color_bbox(dpng, (11, 11, 11), dregion, tol=2)
            normal_border = color_bbox(dpng, (51, 102, 204), dregion)
            check("Dark (force) inverts a light-only message and shows forced indicator",
                  inv_border is not None and 600 <= inv_border[4] <= 820
                  and dark_bg is not None and dark_bg[6] > 1000
                  and normal_border is None,
                  f"inverted={inv_border} dark_bg={dark_bg} normal={normal_border}")
        print(f"RESULT: {'ALL PASS' if not failures else 'FAILURES: ' + ', '.join(failures)}")
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except Exception:
            proc.kill()
        shutil.rmtree(base, ignore_errors=True)
        shutil.rmtree(shots, ignore_errors=True)
    if failures:
        sys.exit(1)


if __name__ == "__main__":
    main()
