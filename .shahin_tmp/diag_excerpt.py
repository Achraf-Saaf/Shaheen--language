# -*- coding: utf-8 -*-
import io, os

cell = r"A:\wtd\.shahin_tmp\diag"
out = []
for tag in ("legacy", "arena"):
    data = io.open(os.path.join(cell, tag + ".stdout"), "rb").read()
    err = io.open(os.path.join(cell, tag + ".stderr"), "rb").read()
    text = data.decode("utf-8", "replace")
    lines = [l for l in text.split("\n")]
    kept = []
    for i, l in enumerate(lines):
        s = l.strip()
        if not s:
            continue
        if ("-->".in_s if False else "-->" in s) or "خطأ" in s or "error" in s.lower() \
           or "صف" in s or "موضع" in s or s.startswith("[") or "غير" in s:
            kept.append("%4d| %s" % (i, s))
    out.append("==== %s (%d lines, %d kept)" % (tag, len(lines), len(kept)))
    out.extend(kept[:60])
    if err.strip():
        out.append("---- stderr:")
        out.extend("     " + l for l in err.decode("utf-8", "replace").split("\n") if l.strip())
io.open(os.path.join(cell, "excerpt.txt"), "w", encoding="utf-8", newline="\n").write("\n".join(out) + "\n")
print("wrote", len(out), "lines")
