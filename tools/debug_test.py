#!/usr/bin/env python3
"""Debug the test analysis - output to file to avoid console encoding issues."""
import sys
import importlib.util
import os

spec = importlib.util.spec_from_file_location("restore_arabic", "tools/restore_arabic.py")
ra = importlib.util.module_from_spec(spec)
spec.loader.exec_module(ra)

with open("src/lib.rs", "r", encoding="utf-8") as f:
    text = f.read()
lines = text.split("\n")

target = sys.argv[1] if len(sys.argv) > 1 else "test_null_expression"

out_lines = []
for i, line in enumerate(lines):
    if f"fn {target}" in line:
        test_start = i
        for j in range(i-5, i):
            if lines[j].strip().startswith("#[test]"):
                test_start = j
                break
        brace_count = 0
        found_open = False
        for k in range(i, len(lines)):
            brace_count += lines[k].count("{")
            brace_count -= lines[k].count("}")
            if brace_count > 0:
                found_open = True
            if found_open and brace_count == 0:
                test_end = k
                break
        
        test_code = "\n".join(lines[test_start:test_end+1])
        out_lines.append(f"Test: {target}")
        out_lines.append(f"Line offset: {test_start}")
        out_lines.append(f"Code length: {len(test_code)} chars")
        out_lines.append("")
        out_lines.append("Test code:")
        for j, l in enumerate(lines[test_start:test_end+1]):
            out_lines.append(f"  idx={j}: {repr(l)}")
        
        out_lines.append("")
        out_lines.append("--- Analysis ---")
        runs = ra.analyze_test(target, test_code, test_start)
        out_lines.append(f"Found {len(runs)} runs:")
        for run in runs:
            out_lines.append(f"  L{run['line']} ({run['length']}q): before={repr(run['context_before'][-20:])} after={repr(run['context_after'][:20])}")
            for c in run["candidates"][:2]:
                out_lines.append(f"    [{c['score']}] word={repr(c['word'])} reasons={c.get('reasons', [])[:2]}")
        break

with open("debug_output.txt", "w", encoding="utf-8") as f:
    f.write("\n".join(out_lines))
print(f"Wrote debug output to debug_output.txt ({len(out_lines)} lines)")
