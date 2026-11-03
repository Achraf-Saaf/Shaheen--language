# -*- coding: utf-8 -*-
"""Does the legacy path's '--> file:line:col' track the real position?

If it always says 1:1 the IDE cannot use it, and a fixed 1:1 is a default value
standing in for a position the compiler never recorded.
"""
import io, os, re, subprocess

LLVM_BIN = r"A:\wtd\wtd\clang+llvm-18.1.0-x86_64-pc-windows-msvc\clang+llvm-18.1.0-x86_64-pc-windows-msvc\bin"
MINGW = r"A:\wtd\wtd\w64devkit\bin"
cell = r"A:\wtd\.shahin_tmp\diag2"
exe = r"A:\wtd\wtd\target\debug\shahin.exe"
os.makedirs(cell, exist_ok=True)

env = dict(os.environ)
env["PATH"] = LLVM_BIN + os.pathsep + MINGW + os.pathsep + env["PATH"]
env["TEMP"] = cell
env["TMP"] = cell

A = chr(0x62F) + chr(0x627) + chr(0x644) + chr(0x629)
R = chr(0x627) + chr(0x644) + chr(0x631) + chr(0x626) + chr(0x64A) + chr(0x633) + chr(0x64A)
P = chr(0x627) + chr(0x637) + chr(0x628) + chr(0x639)
G = chr(0x623) + chr(0x631) + chr(0x62C) + chr(0x639)

CASES = {}

# undefined name on line 6, deep column
NAME = chr(0x643) + chr(0x644) + chr(0x628)  # "كلب" - an unknown word
CASES["late_line"] = (A + " " + R + "() {\n" + "    " + G + " 1\n}\n" +
                      A + " " + chr(0x645) + chr(0x633) + chr(0x627) + chr(0x639) + "() {\n" +
                      "    " + P + "(" + G + ")\n" + "    " + G + " 0\n}\n")

# second undefined use, on a later line than the first
CASES["two_errors"] = (A + " " + R + "() {\n" + "    " + P + "(" + NAME + ")\n" +
                       "    " + P + "(" + NAME + "2)\n" + "    " + G + " 0\n}\n")

# syntax error rather than semantic
CASES["syntax"] = (A + " " + R + "() {\n" + "    " + G + " 1\n" + "    " + G + " 2\n}\n")

COORD = re.compile(r"-->\s*\S+?:(\d+):(\d+)")
CODE = re.compile(r"\[(error|warn)[^\]]*\]")

rows = []
for name, src in sorted(CASES.items()):
    for tag, extra in (("legacy", []), ("arena", ["--arena"])):
        io.open(os.path.join(cell, "p.sha"), "w", encoding="utf-8", newline="").write(src)
        p = subprocess.run([exe, "p.sha"] + extra, cwd=cell, capture_output=True,
                           env=env, timeout=300)
        text = (p.stdout or b"").decode("utf-8", "replace")
        coords = COORD.findall(text)
        codes = CODE.findall(text)
        bullets = [l.strip() for l in text.split("\n")
                   if l.strip().startswith("- ") and NAME in l or "غير معر" in l]
        rows.append("%-11s %-7s exit=%s coords=%s codes=%s bullets=%d" % (
            name, tag, p.returncode, coords, codes, len(bullets)))

io.open(os.path.join(cell, "out.txt"), "w", encoding="utf-8", newline="\n").write(
    "\n".join(rows) + "\n")
print("\n".join(rows))
