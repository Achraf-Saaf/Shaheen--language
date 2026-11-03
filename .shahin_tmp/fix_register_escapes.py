# -*- coding: utf-8 -*-
import io

P = r"A:\wtd\wtd\docs\compiler\AO-E2E-SWEEP-01.md"
t = io.open(P, encoding="utf-8").read()

# 1. The escape sequences were interpreted as bytes when the block was spliced.
bad1 = t[t.find("A byte scan for the re-encoding signature ("):t.find(": UTF-8 Arabic encoded a second time)")]
assert len(bad1) < 80, len(bad1)
t = t.replace(bad1, r"A byte scan for the re-encoding signature (`\xc3\x98\xc2…`", 1)

bad2 = t[t.find("the `--force` hint, and both reach the compiler pane as ") +
         len("the `--force` hint, and both reach the compiler pane as "):
         t.find("` instead of Arabic.")]
assert 5 < len(bad2) < 60, repr(bad2)
t = t.replace("pane as " + bad2 + "` instead", "pane as " + r"`â\x9d\x9c Ø£Ø·Ø§Ø¡…`" + " instead", 1)

# 2. Collapse the double blank line left before DEBT-E2E-05.
t = t.replace("\n\n\n**DEBT-E2E-05", "\n\n**DEBT-E2E-05", 1)

io.open(P, "w", encoding="utf-8", newline="\n").write(t)
print("fixed", repr(bad1[:40]), repr(bad2[:30]))
