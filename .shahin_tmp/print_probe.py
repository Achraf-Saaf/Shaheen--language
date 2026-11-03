import io, os, subprocess, shutil, sys

COMPILER = r"A:\wtd\wtd\target\debug\shahin.exe"
LLVM_BIN = r"A:\wtd\wtd\clang+llvm-18.1.0-x86_64-pc-windows-msvc\clang+llvm-18.1.0-x86_64-pc-windows-msvc\bin"
LLVM_ROOT = os.path.dirname(LLVM_BIN)
MINGW_BIN = r"A:\wtd\wtd\w64devkit\bin"
SCRATCH = r"A:\wtd\.shahin_tmp\print_probe"
DELIM = "=" * 18

env = dict(os.environ)
env["PATH"] = LLVM_BIN + os.pathsep + MINGW_BIN + os.pathsep + env["PATH"]
env["SHAHIN_LLVM_PREFIX"] = LLVM_ROOT
env["TEMP"] = SCRATCH
env["TMP"] = SCRATCH

CASES = {
    "ascii":   'دالة الرئيسي() {\n    اطبع("IDE-LIVE-OK")\n    أرجع 0\n}\n',
    "arabic":  'دالة الرئيسي() {\n    اطبع("مرحبا بالشاهين")\n    أرجع 0\n}\n',
    "mixed":   'دالة الرئيسي() {\n    اطبع("IDE-مرحبا")\n    أرجع 0\n}\n',
    "var":     'دالة الرئيسي() {\n    س رسالة = "ASCII-IN-VAR"\n    اطبع(رسالة)\n    أرجع 0\n}\n',
}

os.makedirs(SCRATCH, exist_ok=True)
out_lines = []
for name, src in CASES.items():
    cell = os.path.join(SCRATCH, name)
    if os.path.isdir(cell):
        shutil.rmtree(cell)
    os.makedirs(cell)
    io.open(os.path.join(cell, "p.sha"), "w", encoding="utf-8", newline="").write(src)
    try:
        p = subprocess.run([COMPILER, "p.sha", "--arena"], cwd=cell, env=env,
                           capture_output=True, timeout=300)
    except subprocess.TimeoutExpired:
        out_lines.append("%-7s TIMEOUT" % name)
        continue
    text = p.stdout.decode("utf-8", "replace").replace("\r\n", "\n")
    lines = text.split("\n")
    marks = [i for i, l in enumerate(lines) if l == DELIM]
    if len(marks) >= 2:
        section = "\n".join(lines[marks[0] + 1:marks[1]])
    elif len(marks) == 1:
        section = "<<UNTERMINATED>> " + "\n".join(lines[marks[0] + 1:])[:200]
    else:
        section = "<<NO-DELIMITER>> exit=%s" % p.returncode
    out_lines.append("%-7s exit=%s marks=%s program_section=%r" %
                      (name, p.returncode, marks, section[:120]))

io.open(os.path.join(SCRATCH, "results.txt"), "w", encoding="utf-8", newline="").write(
    "\n".join(out_lines) + "\n")
# console-safe: never print Arabic through a cp1252 console
print("\n".join(l.encode("utf-8", "backslashreplace").decode("ascii") for l in out_lines))
