#!/usr/bin/env python3
"""Check the restoration report."""
import json

with open("restore_report.json", "r", encoding="utf-8") as f:
    r = json.load(f)

print("Total ? runs in file:", len(r["all_qm_runs"]))
print("Tests with corruption:", len(r["test_analyses"]))
print()

total_runs = 0
for ta in r["test_analyses"]:
    total_runs += len(ta["runs"])
print("Total runs across all test analyses:", total_runs)
print()

# Show first 10 test analyses
for ta in r["test_analyses"][:10]:
    print(f"[{ta['name']}] (lines {ta['start_line']}-{ta['end_line']})")
    print(f"  Runs: {len(ta['runs'])}")
    for run in ta["runs"][:3]:
        cands = run.get("candidates", [])
        top = cands[0] if cands else None
        print(f"  Line {run['line']} ({run['length']}x?): ctx='{run['context_before']}' | '{run['context_after']}'")
        if top:
            print(f"    -> '{top['word']}' (score={top['score']}, conf={run['confidence']})")
        else:
            print(f"    -> NO CANDIDATE")
    print()
