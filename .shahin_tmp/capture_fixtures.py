# -*- coding: utf-8 -*-
"""Capture the real diagnostic logs the IDE's problems parser will be tested on.

Fixtures go to shahin_ide/src-tauri/tests/fixtures/ as raw bytes of what the
binary printed. The arena file is the real contiguous tail of one log (the
error block), because the 500 preceding library-noise lines carry no information
the parser uses.
"""
import io, os, shutil, subprocess

LLVM_BIN = r"A:\wtd\wtd\clang+llvm-18.1.0-x86_64-pc-windows-msvc\clang+llvm-18.1.0-x86_64-pc-windows-msvc\bin"
MINGW = r"A:\wtd\wtd\w64devkit\bin"
STDLIB = r"A:\wtd\wtd\src\stdlib"
FIXDIR = r"A:\wtd\wtd\shahin_ide\src-tauri\tests\fixtures"
exe = r"A:\wtd\wtd\target\debug\shahin.exe"
cell = r"A:\wtd\.shahin_tmp\fixtures"

env = dict(os.environ)
env["PATH"] = LLVM_BIN + os.pathsep + MINGW + os.pathsep + env["PATH"]
env["TEMP"] = cell
env["TMP"] = cell

A = chr(0x62F) + chr(0x627) + chr(0x644) + chr(0x629)
R = chr(0x627) + chr(0x644) + chr(0x631) + chr(0x626) + chr(0x64A) + chr(0x633) + chr(0x64A)
P = chr(0x627) + chr(0x637) + chr(0x628) + chr(0x639)
G = chr(0x623) + chr(0x631) + chr(0x62C) + chr(0x639)
UNK = chr(0x643) + chr(0x644) + chr(0x628)

SRC = A + " " + R + "() {\n    " + P + "(" + UNK + ")\n    " + G + " 0\n}\n"

shutil.rmtree(cell, ignore_errors=True)
os.makedirs(cell)


def run(extra):
    d = os.path.join(cell, "arena" if extra else "legacy")
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(d)
    shutil.copytree(STDLIB, os.path.join(d, "stdlib"))
    io.open(os.path.join(d, "p.sha"), "w", encoding="utf-8", newline="").write(SRC)
    p = subprocess.run([exe, "p.sha"] + extra, cwd=d, capture_output=True, env=env, timeout=300)
    return p.returncode, p.stdout, p.stderr, d


rc, out, err, d = run([])
io.open(os.path.join(FIXDIR, "legacy_e20001.log"), "wb").write(out + err)
print("legacy rc=%s bytes=%d" % (rc, len(out + err)))

rc, out, err, d = run(["--arena"])
lines = out.decode("utf-8", "replace").split("\n")
banner = chr(0x2550)
last = max([i for i, l in enumerate(lines)
            if l.strip() and set(l.strip()) == {banner}], default=None)
tail = "\n".join(lines[last:]) if last is not None else "\n".join(lines[-8:])
io.open(os.path.join(FIXDIR, "arena_error_block.log"), "wb").write(tail.encode("utf-8"))
print("arena rc=%s tail_bytes=%d lines=%d" % (rc, len(tail.encode("utf-8")), tail.count(chr(10))))
io.open(os.path.join(cell, "arena_full.log"), "wb").write(out)
