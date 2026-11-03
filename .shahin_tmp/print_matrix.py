# -*- coding: utf-8 -*-
"""Measure what the generic display keyword prints for each argument kind.

Runs the prebuilt compiler directly (no cargo, no target/ lock) on small
programs, once per path, and reports the bytes the program itself printed.
Console output stays ASCII: this machine's console re-encodes Arabic.
"""
import io, os, shutil, subprocess, sys

LLVM_BIN = r"A:\wtd\wtd\clang+llvm-18.1.0-x86_64-pc-windows-msvc\clang+llvm-18.1.0-x86_64-pc-windows-msvc\bin"
MINGW = r"A:\wtd\wtd\w64devkit\bin"
COMPILER = r"A:\wtd\wtd\target\debug\shahin.exe"
SCRATCH = r"A:\wtd\.shahin_tmp\print_matrix"
DELIM = "=" * 18

env = dict(os.environ)
env["PATH"] = LLVM_BIN + os.pathsep + MINGW + os.pathsep + env["PATH"]
env["SHAHIN_LLVM_PREFIX"] = os.path.dirname(LLVM_BIN)

C = chr(0x627) + chr(0x637) + chr(0x628) + chr(0x639)          # generic display keyword
CS = C + "_" + chr(0x646) + chr(0x635)                          # text display keyword
FN = (chr(0x62f) + chr(0x627) + chr(0x644) + chr(0x629) + " " +
      chr(0x627) + chr(0x644) + chr(0x631) + chr(0x626) + chr(0x64a) +
      chr(0x633) + chr(0x64a) + "() {\n")
END = "    " + chr(0x0623) + chr(0x631) + chr(0x62c) + chr(0x639) + " 0\n}\n"
VAR = chr(0x645) + chr(0x62a) + chr(0x63a) + chr(0x64a) + chr(0x631)  # "mut variable"


def body(call_arg):
    return "d:" + FN + "    " + C + "(" + call_arg + ")\n" + END


CASES = {
    "number":  body("42"),
    "float":   body("3.5"),
    "bool":    body("true"),
    "str_lit": body('"TEXT-LIT"'),
    "str_var": ("d:" + FN + "    " + VAR + " x = \"TEXT-VAR\"\n    " + C + "(x)\n" + END),
    "num_var": ("d:" + FN + "    " + VAR + " n = 7\n    " + C + "(n)\n" + END),
    "txt_str": ("d:" + FN + "    " + CS + "(\"TEXT-CALL\")\n" + END),
}

rows = []
for path_flag in ("legacy", "arena"):
    args = [] if path_flag == "legacy" else ["--arena"]
    for name, src in sorted(CASES.items()):
        cell = os.path.join(SCRATCH, path_flag + "_" + name)
        if os.path.isdir(cell):
            shutil.rmtree(cell)
        os.makedirs(cell)
        env["TEMP"] = cell
        env["TMP"] = cell
        # strip the "d:" marker: it only kept this file ASCII-readable
        io.open(os.path.join(cell, "p.sha"), "w", encoding="utf-8", newline="").write(
            src.replace("d:", "", 1))
        try:
            p = subprocess.run([COMPILER, "p.sha"] + args, cwd=cell, env=env,
                               capture_output=True, timeout=300)
        except subprocess.TimeoutExpired:
            rows.append("%-7s %-8s TIMEOUT" % (path_flag, name))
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
                l for l in (x.strip() for x in lines) if l)[-4:]
        rows.append("%-7s %-8s exit=%s out=%s" %
                    (path_flag, name, p.returncode,
                     sec.encode("unicode_escape").decode("ascii")[:70]))

io.open(os.path.join(SCRATCH, "results.txt"), "w", encoding="utf-8", newline="").write(
    "\n".join(rows) + "\n")
print("\n".join(rows))
