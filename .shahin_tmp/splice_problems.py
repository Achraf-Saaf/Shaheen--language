# -*- coding: utf-8 -*-
"""Splice the diagnostics extractor into the IDE backend.

ASCII anchors only, with a count assertion on each: this file's Arabic comments
make line-number surgery unsafe.
"""
import io

P = r"A:\wtd\wtd\shahin_ide\src-tauri\src\lib.rs"
NEW = r"A:\wtd\.shahin_tmp\problems_code.rs"

text = io.open(P, encoding="utf-8").read()
block = io.open(NEW, encoding="utf-8").read().rstrip("\n")

# 1. The new code goes just before the test module.
anchor = "#[cfg(test)]\nmod run_tests {"
assert text.count(anchor) == 1, text.count(anchor)
text = text.replace(anchor, block + "\n\n" + anchor, 1)

# 2. RunReport carries the extraction.
f_anchor = "    arena: bool,\n}\n"
assert text.count(f_anchor) == 1, text.count(f_anchor)
text = text.replace(
    f_anchor,
    "    arena: bool,\n    /// What the log said about the program, read out of the log.\n"
    "    diagnostics: Diagnostics,\n}\n",
    1,
)

# 3. Compute it from the merged compiler log, then move it into the report.
c_anchor = "    Ok(RunReport {\n        ok,"
assert text.count(c_anchor) == 1, text.count(c_anchor)
text = text.replace(
    c_anchor,
    "    // Read the diagnostics out of the log the user is about to be shown, so\n"
    "    // the list and the text can never disagree about what the compiler said.\n"
    "    let diagnostics = extract_problems(&compiler_output);\n\n"
    + c_anchor,
    1,
)
p_anchor = "        arena: use_arena,\n    })"
assert text.count(p_anchor) == 1, text.count(p_anchor)
text = text.replace(p_anchor, "        arena: use_arena,\n        diagnostics,\n    })", 1)

io.open(P, "w", encoding="utf-8", newline="\n").write(text)
print("spliced ok; lib.rs lines:", text.count("\n") + 1)
