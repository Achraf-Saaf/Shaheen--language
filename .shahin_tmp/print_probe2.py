import io, os, subprocess, shutil, sys

LLVM_BIN = r"A:\wtd\wtd\clang+llvm-18.1.0-x86_64-pc-windows-msvc\clang+llvm-18.1.0-x86_64-pc-windows-msvc\bin"
LLVM_ROOT = os.path.dirname(LLVM_BIN)
MINGW_BIN = r"A:\wtd\wtd\w64devkit\bin"
SCRATCH = r"A:\wtd\.shahin_tmp\print_probe2"
DELIM = "=" * 18

COMPILERS = [
    ("release-1021", r"A:\wtd\wtd\target\release\shahin.exe"),
    ("msvc-debug-1048", r"A:\wtd\wtd\target\debug\shahin.exe"),
    ("gnu-debug-0933", r"A:\wtd\wtd\target\x86_64-pc-windows-gnu\debug\shahin.exe"),
]

# \u2768 what the language is *documented* to do, taken from examples/:
#   `اطبع` is the generic print, `اطبع_نص` prints a string variable.
CASES = {
    "tabeq-ascii": 'دالة الرئيسي() {\n    اطبع("IDE-LIVE-OK")\n    أرجع 0\n}\n',
    "tabeq-arabic": 'دالة الرئيسي() {\n    اطبع("مرحبا بالشاهين")\n    أرجع 0\n}\n',
    "tabeq_nsp-var": 'دالة الرئيسي() -> فارغ {\n    متغير نص1 = "ASCII-IN-VAR"\n    اطبع_نص(نص1)\n}\n',
    "tabeq_nsp-lit": 'دالة الرئيسي() -> فارغ {\n    اطبع_نص("ASCII-LITERAL")\n}\n',
}

env = dict(os.environ)
env["PATH"] = LLVM_BIN + os.pathsep + MINGW_BIN + os.pathsep + env["PATH"]
env["SHAHIN_LLVM_PREFIX"] = LLVM_ROOT


def esc(text):
    return text.encode("unicode_escape").decode("ascii")


os.makedirs(SCRATCH, exist_ok=True)
rows = []
for cname, cpath in COMPILERS:
    if not os.path.isfile(cpath):
        rows.append("%-18s MISSING %s" % (cname, cpath))
        continue
    for kname, src in CASES.items():
        cell = os.path.join(SCRATCH, cname + "__" + kname)
        if os.path.isdir(cell):
            shutil.rmtree(cell)
        os.makedirs(cell)
        env["TEMP"] = cell
        env["TMP"] = cell
        io.open(os.path.join(cell, "p.sha"), "w", encoding="utf-8", newline="").write(src)
        try:
            p = subprocess.run([cpath, "p.sha", "--arena"], cwd=cell, env=env,
                               capture_output=True, timeout=300)
        except subprocess.TimeoutExpired:
            rows.append("%-18s %-14s TIMEOUT" % (cname, kname))
            continue
        text = p.stdout.decode("utf-8", "replace").replace("\r\n", "\n")
        lines = text.split("\n")
        marks = [i for i, l in enumerate(lines) if l == DELIM]
        if len(marks) >= 2:
            section = "\n".join(lines[marks[0] + 1:marks[1]])
        elif len(marks) == 1:
            section = "<UNTERMINATED> " + "\n".join(lines[marks[0] + 1:marks[0] + 6])
        else:
            section = "<NO-DELIM> " + "\n".join(
                [l for l in lines if l.strip()][-6:])
        rows.append("%-18s %-14s exit=%s sec=%s" %
                    (cname, kname, p.returncode, esc(section[:150])))
        io.open(os.path.join(SCRATCH, "%s__%s.log" % (cname, kname)), "w",
                encoding="utf-8", newline="").write(text)

io.open(os.path.join(SCRATCH, "results.txt"), "w", encoding="utf-8", newline="").write(
    "\n".join(rows) + "\n")
print("\n".join(rows))
