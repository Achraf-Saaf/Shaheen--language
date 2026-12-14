#!/usr/bin/env python3
"""Print a console-safe summary of the restoration report."""
import json
from collections import Counter

def safe(s, maxlen=40):
    """Make string ASCII-safe for console output."""
    if not isinstance(s, str):
        s = str(s)
    # Replace non-ASCII with .
    result = "".join(c if ord(c) < 128 else "." for c in s)
    if len(result) > maxlen:
        result = result[:maxlen-3] + "..."
    return result

with open("restore_report.json", "r", encoding="utf-8") as f:
    r = json.load(f)

total_qm = sum(len(ta["runs"]) for ta in r["test_analyses"])
print("Test analyses:", len(r["test_analyses"]))
print("Total ?-runs in tests:", total_qm)
print("Total ?-runs in file:", len(r["all_qm_runs"]))

# Count unique ?-run lengths
lengths = Counter()
for ta in r["test_analyses"]:
    for run in ta["runs"]:
        lengths[run["length"]] += 1
print("\n?-run length distribution:")
for l in sorted(lengths.keys()):
    print(f"  {l} chars: {lengths[l]} occurrences")

# Runs with at least one candidate
with_candidates = 0
for ta in r["test_analyses"]:
    for run in ta["runs"]:
        if run.get("candidates"):
            with_candidates += 1
print(f"\nRuns with candidates: {with_candidates} / {total_qm}")

# Sample test cases
print("\nSample test cases:")
sample_count = 0
for ta in r["test_analyses"]:
    if sample_count >= 5:
        break
    if any(run.get("candidates") for run in ta["runs"]):
        print(f"\n  [{ta['name']}] (lines {ta['start_line']}-{ta['end_line']})")
        for run in ta["runs"][:5]:
            ctx_b = safe(run["context_before"][-30:])
            ctx_a = safe(run["context_after"][:30])
            print(f"    L{run['line']}: [{run['length']}q] ...{ctx_b} | {ctx_a}")
        sample_count += 1

# Count runs by confidence level
hc = sum(1 for ta in r["test_analyses"] for run in ta["runs"] if run.get("confidence") == "high")
mc = sum(1 for ta in r["test_analyses"] for run in ta["runs"] if run.get("confidence") == "medium")
lc = sum(1 for ta in r["test_analyses"] for run in ta["runs"] if run.get("confidence") == "low")
print(f"\nHigh confidence: {hc}, Medium: {mc}, Low: {lc}")

# Show top candidates for problematic runs
print("\nSample candidate analysis (first 10 runs with candidates):")
shown = 0
for ta in r["test_analyses"]:
    for run in ta["runs"]:
        if shown >= 10:
            break
        if run.get("candidates"):
            cands = run["candidates"]
            print(f"\n  [{ta['name']} L{run['line']}] ({run['length']}q):")
            safe_before = safe(run["context_before"][-25:], 25)
            safe_after = safe(run["context_after"][:25], 25)
            print(f"    Context: ...{safe_before} | {safe_after}")
            for i, c in enumerate(cands[:5]):
                print(f"    [{i+1}] word='{safe(c['word'], 15)}' canonical='{safe(c['canonical'], 15)}' score={c['score']}")
                for reason in c.get("reasons", []):
                    print(f"         -> {safe(reason, 60)}")
            shown += 1
    if shown >= 10:
        break

# Show tests with NO candidates found
print("\nTests with NO candidates for some runs:")
for ta in r["test_analyses"]:
    no_cand = [run for run in ta["runs"] if not run.get("candidates")]
    if no_cand:
        print(f"  [{ta['name']}] - {len(no_cand)} runs without candidates:")
        for run in no_cand[:3]:
            safe_before = safe(run["context_before"][-20:], 20)
            safe_after = safe(run["context_after"][:20], 20)
            print(f"    L{run['line']}: [{run['length']}q] ...{safe_before} | {safe_after}")
