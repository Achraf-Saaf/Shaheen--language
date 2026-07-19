#!/usr/bin/env python3
"""Verify restoration quality by examining specific tests."""
import json
import sys

def safe(s, maxlen=200):
    """Return ASCII-safe representation, using escape sequences for non-ASCII."""
    if not isinstance(s, str):
        s = str(s)
    result = s.encode("ascii", errors="replace").decode("ascii")
    if len(result) > maxlen:
        result = result[:maxlen-3] + "..."
    return result

# Read lib.rs
with open("src/lib.rs", "r", encoding="utf-8") as f:
    lib_text = f.read()
lib_lines = lib_text.split("\n")

# Read report
with open("restore_report.json", "r", encoding="utf-8") as f:
    report = json.load(f)

target = sys.argv[1] if len(sys.argv) > 1 else "test_null_expression"

# Find test in lib.rs
test_start = None
test_end = None
for i, line in enumerate(lib_lines):
    if f"fn {target}" in line:
        test_start = i
        for j in range(i-5, i):
            if lib_lines[j].strip().startswith("#[test]"):
                test_start = j
                break
        brace_count = 0
        found_open = False
        for k in range(i, len(lib_lines)):
            brace_count += lib_lines[k].count("{")
            brace_count -= lib_lines[k].count("}")
            if brace_count > 0:
                found_open = True
            if found_open and brace_count == 0:
                test_end = k
                break
        break

print(f"=== Test: {target} ===")
if test_start is not None and test_end is not None:
    print(f"Lines {test_start+1}-{test_end+1}:")
    for j in range(test_start, test_end+1):
        safe_line = safe(lib_lines[j])
        print(f"  {j+1}: {safe_line}")
else:
    print("NOT FOUND in lib.rs!")

# Find in report
for ta in report["test_analyses"]:
    if ta["name"] == target:
        print(f"\n=== Tool Analysis ===")
        print(f"Overall confidence: {ta['overall_confidence']}")
        for run in ta["runs"]:
            print(f"\n  L{run['line']} ({run['length']}q):")
            print(f"  Before: '{safe(run['context_before'])}'")
            print(f"  After: '{safe(run['context_after'])}'")
            print(f"  Best: '{safe(run['best_word'])}' ({run['confidence']})")
            for c in run["candidates"][:3]:
                print(f"    Score={c['score']}: '{safe(c['word'])}'")
                for r in c.get("reasons", []):
                    print(f"      -> {safe(r)}")
        break
