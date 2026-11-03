# -*- coding: utf-8 -*-
"""Collect the diagnostic shapes the two paths actually produce.

Six broken programs, both paths, one file each. The point is what a problems
panel can parse: bracket tokens, coordinate lines, bullet lines, banners.
"""
import io, os, re, subprocess

LLVM_BIN = r"A:\wtd\wtd\clang+llvm-18.1.0-x86_64-pc-windows-msvc\clang+llvm-18.1.0-x86_64-pc-windows-msvc\bin"
MINGW = r"A:\wtd\wtd\w64devkit\bin"
cell = r"A:\wtd\.shahin_tmp\shapes"
exe = r"A:\wtd\wtd\target\debug\shahin.exe"
stdlib = r"A:\wtd\wtd\src\stdlib"
os.makedirs(cell, exist_ok=True)

env = dict(os.environ)
env["PATH"] = LLVM_BIN + os.pathsep + MINGW + os.pathsep + env["PATH"]
env["TEMP"] = cell
env["TMP"] = cell

# The IDE stages the stdlib next to the source; do the same so these shapes are
# the ones the IDE actually sees rather than the no-stdlib flood.
import shutil
if os.path.isdir(os.path.join(cell, "stdlib")):
    shutil.rmtree(os.path.join(cell, "stdlib"))
shutil.copytree(stdlib, os.path.join(cell, "stdlib"))

A = chr(0x62F) + chr(0x627) + chr(0x644) + chr(0x629)
R = chr(0x627) + chr(0x644) + chr(0x631) + chr(0x626) + chr(0x64A) + chr(0x633) + chr(0x64A)
P = chr(0x627) + chr(0x637) + chr(0x628) + chr(0x639)
G = chr(0x623) + chr(0x631) + chr(0x62C) + chr(0x639)
NUM = chr(0x639) + chr(0x62f) + chr(0x62f)      # a number type word
TXT = chr(0x646) + chr(0x635)                   # text type word

CASES = {
    "undefined_var": A + " " + R + "() {\n    " + P + "(" + chr(0x643) + chr(0x644) + ")\n    " + G + " 0\n}\n",
    "undefined_fn": A + " " + R + "() {\n    " + chr(0x645) + chr(0x627) + chr(0x645) + chr(0x644) + chr(0x62d) + "_\u0627_\u0644\u0627_\u0648\u062c\u0648\u062f(1)\n    " + G + " 0\n}\n",
    "unclosed_string": A + " " + R + "() {\n    " + P + '("بلا إغلاق\n    ' + G + ' 0\n}\n"',
    "type_mismatch": A + " " + R + "() -> " + NUM + " {\n    " + G + ' "نص"\n}\n',
    "unclosed_brace": A + " " + R + "() {\n    " + G + " 0\n",
    "empty": "",
}

BT = re.compile(r"\[([^\]]{1,80})\]")
COORD = re.compile(r"-->\s*([^:\n]+):(\d+):(\d+)")

summary = []
for name, src in sorted(CASES.items()):
    io.open(os.path.join(cell, "p.sha"), "w", encoding="utf-8", newline="").write(src)
    for tag, extra in (("legacy", []), ("arena", ["--arena"])):
        p = subprocess.run([exe, "p.sha"] + extra, cwd=cell, capture_output=True,
                           env=env, timeout=300)
        text = (p.stdout or b"").decode("utf-8", "replace")
        toks = [t for t in BT.findall(text) if not t.startswith("UNSUPPORTED")]
        coords = COORD.findall(text)
        bullets = [l.strip() for l in text.split("\n") if l.strip().startswith("- ")]
        summary.append("=== %-15s %-7s exit=%s exe=%s toks=%s coords=%s bullets=%d" % (
            name, tag, p.returncode, os.path.exists(os.path.join(cell, "output.exe")),
            sorted(set(toks))[:6], coords[:4], len(bullets)))
        for b in bullets[:4]:
            summary.append("      - " + b[:110])

io.open(os.path.join(cell, "shapes.txt"), "w", encoding="utf-8", newline="\n").write(
    "\n".join(summary) + "\n")
print("wrote %d lines" % len(summary))
