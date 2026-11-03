# -*- coding: ascii -*-
"""Measure whether the compiler CLI reports a position for a semantic error.

Read-only probe of the prebuilt binary; no build, scratch CWD, console stays ASCII.
"""
import io, os, subprocess

cell = r"A:\wtd\.shahin_tmp\diag"
exe = r"A:\wtd\wtd\target\debug\shahin.exe"


def W(*cps):
    return "".join(chr(c) for c in cps)


A = chr(0x62F) + chr(0x627) + chr(0x644) + chr(0x629)          # "function" keyword
R = chr(0x627) + chr(0x644) + chr(0x631) + chr(0x626) + chr(0x64A) + chr(0x633) + chr(0x64A)
P = chr(0x627) + chr(0x637) + chr(0x628) + chr(0x639)          # display keyword
G = chr(0x623) + chr(0x631) + chr(0x62C) + chr(0x639)          # return keyword
UNK = W(0x63A0, 0x64A, 0x631, 0x5F, 0x645, 0x639, 0x631, 0x651, 0x641, 0x5F, 0x647, 0x646, 0x627)

SRC = A + " " + R + "() {\n    " + P + "(" + UNK + ")\n    " + G + " 0\n}\n"
io.open(os.path.join(cell, "p.sha"), "w", encoding="utf-8", newline="").write(SRC)

for flag in (["--arena"], []):
    p = subprocess.run([exe, "p.sha"] + flag, cwd=cell, capture_output=True, timeout=300)
    tag = "arena" if flag else "legacy"
    print("=== %s exit=%d exe=%s" % (tag, p.returncode,
                                     os.path.exists(os.path.join(cell, "output.exe"))))
    for stream, data in (("stdout", p.stdout), ("stderr", p.stderr)):
        text = data.decode("utf-8", "replace").replace("\r\n", "\n")
        keep = [l for l in text.split("\n") if l.strip()]
        print("--- %s (%d non-empty lines)" % (stream, len(keep)))
        for l in keep[:12]:
            print("   " + l.encode("unicode_escape").decode("ascii")[:150])
        if len(keep) > 12:
            print("   ... %d more" % (len(keep) - 12))
