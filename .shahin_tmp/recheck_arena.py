# -*- coding: utf-8 -*-
"""Re-check DEBT-E2E-04 across the three built compiler binaries.

The register entry was written against the 10:48 debug build. The ownership team
rebuilt target/debug/shahin.exe at 13:22, and a later matrix run printed the
literal correctly, so the reproduction status on the current build is unmeasured.
This runs the exact failing program on each binary, on both paths, and prints
only what the program itself printed. No cargo, no target/ lock, scratch CWD.
"""
import io, os, shutil, subprocess

LLVM_BIN = r"A:\wtd\wtd\clang+llvm-18.1.0-x86_64-pc-windows-msvc\clang+llvm-18.1.0-x86_64-pc-windows-msvc\bin"
MINGW = r"A:\wtd\wtd\w64devkit\bin"
SCRATCH = r"A:\wtd\.shahin_tmp\recheck2"
DELIM = "=" * 18

BUILDS = [
    ("dbg-1322", r"A:\wtd\wtd\target\debug\shahin.exe"),
    ("gnu-0933", r"A:\wtd\wtd\target\x86_64-pc-windows-gnu\debug\shahin.exe"),
    ("rel-1021", r"A:\wtd\wtd\target\release\shahin.exe"),
]

C = chr(0x627) + chr(0x637) + chr(0x628) + chr(0x639)   # generic display keyword
FN = (chr(0x62f) + chr(0x627) + chr(0x644) + chr(0x629) + " " +
      chr(0x627) + chr(0x644) + chr(0x631) + chr(0x626) + chr(0x64a) +
      chr(0x633) + chr(0x64a) + "() {\n")
END = "    " + chr(0x0623) + chr(0x631) + chr(0x62c) + chr(0x639) + " 0\n}\n"

# The program the IDE live test used, verbatim apart from the keyword spelling.
SRC = FN + "    " + C + '("IDE-LIVE-OK")\n' + END

env = dict(os.environ)
env["PATH"] = LLVM_BIN + os.pathsep + MINGW + os.pathsep + env["PATH"]
env["SHAHIN_LLVM_PREFIX"] = os.path.dirname(LLVM_BIN)

rows = []
for bname, exe in BUILDS:
    for path_flag, extra in (("legacy", []), ("arena", ["--arena"])):
        cell = os.path.join(SCRATCH, bname + "_" + path_flag)
        shutil.rmtree(cell, ignore_errors=True)
        os.makedirs(cell)
        env["TEMP"] = cell
        env["TMP"] = cell
        io.open(os.path.join(cell, "p.sha"), "w", encoding="utf-8",
                newline="").write(SRC)
        try:
            p = subprocess.run([exe, "p.sha"] + extra, cwd=cell, env=env,
                               capture_output=True, timeout=300)
        except Exception as e:
            rows.append("%-9s %-7s EXC %s" % (bname, path_flag, repr(e)[:90]))
            continue
        text = p.stdout.decode("utf-8", "replace").replace("\r\n", "\n")
        lines = text.split("\n")
        marks = [i for i, l in enumerate(lines) if l == DELIM]
        if len(marks) >= 2:
            sec = "\n".join(lines[marks[0] + 1:marks[1]]).strip()
        elif len(marks) == 1:
            sec = "<UNTERMINATED>"
        else:
            sec = "<NO-DELIM> " + " | ".join(
                l for l in (x.strip() for x in lines) if l)[-3:]
        has_exe = os.path.exists(os.path.join(cell, "output.exe"))
        note = ""
        if p.returncode != 0:
            note = " stderr=" + " | ".join(
                l.strip() for l in p.stderr.decode("utf-8", "replace").split("\n")
                if l.strip())[:160]
        rows.append("%-9s %-7s exit=%s exe=%s out=%s%s" % (
            bname, path_flag, p.returncode, has_exe,
            sec.encode("unicode_escape").decode("ascii")[:60], note))

out = "\n".join(rows)
io.open(os.path.join(SCRATCH, "results.txt"), "w", encoding="utf-8",
        newline="").write(out + "\n")
print(out)
