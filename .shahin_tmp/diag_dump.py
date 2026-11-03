# -*- coding: utf-8 -*-
"""Dump the compiler's own failure text to files, then look for position info.

The point is whether anything in the CLI output can be mapped to an editor range.
"""
import io, os, re, subprocess

cell = r"A:\wtd\.shahin_tmp\diag"
exe = r"A:\wtd\wtd\target\debug\shahin.exe"

for tag, flag in (("arena", ["--arena"]), ("legacy", [])):
    p = subprocess.run([exe, "p.sha"] + flag, cwd=cell, capture_output=True, timeout=300)
    io.open(os.path.join(cell, tag + ".stdout"), "wb").write(p.stdout or b"")
    io.open(os.path.join(cell, tag + ".stderr"), "wb").write(p.stderr or b"")
    print(tag, "exit=", p.returncode, "bytes=", len(p.stdout or b""), len(p.stderr or b""))

# Now search both dumps for anything that looks like a position.
pat = re.compile(
    rb"(?i)(line|\xe0\xb8\xa2\xb8?)|"  # placeholder, replaced below
)
POSITIONISH = [
    b"line", b"Line", b"LINE",
    "سطر".encode("utf-8"), "السطر".encode("utf-8"), "صف".encode("utf-8"),
    "سطر".encode("utf-8"), "الصف".encode("utf-8"),
    b"char", b"col", b"offset", b"position", "موضع".encode("utf-8"),
    "الموضع".encode("utf-8"), "مكان".encode("utf-8"), "الخطأ".encode("utf-8"),
    b"[PARSE]", b"[SEMANT", b"[LSP]", b"code=", b"E-",
]
for tag in ("arena", "legacy"):
    data = io.open(os.path.join(cell, tag + ".stdout"), "rb").read()
    data += b"\n" + io.open(os.path.join(cell, tag + ".stderr"), "rb").read()
    hits = {}
    for needle in POSITIONISH:
        if needle in data:
            hits[needle] = data.count(needle)
    print("== %s positionish tokens: %s" % (tag, {
        n.decode("utf-8", "replace").encode("unicode_escape").decode("ascii"): c
        for n, c in hits.items()}))
    # show every line that contains a digit inside brackets or after a colon
    for raw in data.split(b"\n"):
        s = raw.strip()
        if not s:
            continue
        if re.search(rb"(\d+):\s*\d+|L\d+|\(\d+\s*,\s*\d+\)|\brow\b", s):
            print("   COORD: " + s.decode("utf-8", "replace").encode("unicode_escape").decode("ascii")[:160])
