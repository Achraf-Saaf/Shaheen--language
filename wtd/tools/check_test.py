#!/usr/bin/env python3
"""Check a specific test in the restoration report."""
import json
import sys

with open("restore_report.json", "r", encoding="utf-8") as f:
    r = json.load(f)

target = sys.argv[1] if len(sys.argv) > 1 else "test_null_expression"

for ta in r["test_analyses"]:
    if ta["name"] == target:
        print(f"Test: {ta['name']}")
        print(f"Confidence: {ta['overall_confidence']}")
        for run in ta["runs"]:
            print(f"\n  Line {run['line']} ({run['length']}q):")
            print(f"  Before: {repr(run['context_before'])}")
            print(f"  After: {repr(run['context_after'])}")
            for c in run["candidates"][:3]:
                reasons = "; ".join(c["reasons"])
                print(f"    [{c['score']}] '{c['word']}' reasons: {reasons}")
        break
else:
    print(f"Test '{target}' not found")
