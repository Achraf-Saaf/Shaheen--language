#!/usr/bin/env python3
"""
D3.1: Fix ONLY high-confidence (>=95%) corrupted runs.
Replaces 0x3F runs with suggested Arabic words from the forensic report.
Processes from end of file backward to preserve offsets.
"""

import json
import sys
from pathlib import Path

sys.stdout.reconfigure(encoding='utf-8', errors='replace')


def load_forensic_report(path: str) -> list:
    with open(path, "r", encoding="utf-8") as f:
        return json.load(f)


def find_runs_to_fix(report: list) -> list:
    """Extract all runs with confidence >= 95%."""
    fixes = []
    for r in report:
        if r["status"] != "ANALYZED":
            continue
        for run in r.get("runs", []):
            if run["confidence"] >= 95.0 and run.get("suggested_word") and run["corruption_type"] == "E1":
                fixes.append({
                    "test_name": r["test_name"],
                    "absolute_offset": run["offset"],
                    "length": run["length"],
                    "suggested_word": run["suggested_word"],
                    "confidence": run["confidence"],
                    "line": run["line"],
                })
    return fixes


def apply_fixes(raw: bytes, fixes: list) -> tuple[bytes, int, list]:
    """
    Apply fixes from end to start.
    Each ? run of length N is replaced with the Arabic word (which has N characters,
    each 2 bytes in UTF-8 = 2N bytes).
    """
    # Sort by offset descending
    sorted_fixes = sorted(fixes, key=lambda f: -f["absolute_offset"])
    
    result = bytearray(raw)
    total_replaced = 0
    applied_fixes = []
    
    for fix in sorted_fixes:
        offset = fix["absolute_offset"]
        length = fix["length"]
        word = fix["suggested_word"]
        word_bytes = word.encode("utf-8")
        
        # Verify the bytes at this offset are all 0x3F
        actual_bytes = result[offset:offset + length]
        if not all(b == 0x3F for b in actual_bytes):
            print(f"  SKIP offset={offset}: bytes at position are {list(actual_bytes)[:5]}... not all 0x3F (offset may have shifted)")
            continue
        
        # Replace: remove N bytes of 0x3F, insert 2N bytes of UTF-8 Arabic
        result[offset:offset + length] = word_bytes
        total_replaced += 1
        applied_fixes.append(fix)
    
    return bytes(result), total_replaced, applied_fixes


def main():
    base_dir = Path(__file__).parent.parent
    
    # Load forensic report
    report_path = base_dir / "docs" / "forensics" / "forensic_report.json"
    if not report_path.exists():
        print(f"ERROR: Forensic report not found at {report_path}")
        sys.exit(1)
    
    report = load_forensic_report(str(report_path))
    
    # Find high-confidence runs
    fixes = find_runs_to_fix(report)
    print(f"High-confidence runs to fix: {len(fixes)}")
    
    if not fixes:
        print("Nothing to fix.")
        return
    
    # Verify all suggested words have the right character count
    mismatches = []
    for fix in fixes:
        word_len = len(fix["suggested_word"])
        qm_len = fix["length"]
        if word_len != qm_len:
            mismatches.append((fix, word_len, qm_len))
    
    if mismatches:
        print(f"\nWARNING: {len(mismatches)} runs have character count mismatch:")
        for fix, wl, ql in mismatches[:10]:
            print(f"  {fix['test_name']} offset={fix['absolute_offset']}: word '{fix['suggested_word']}' has {wl} chars, but ? run has {ql} bytes")
        print("These will be skipped (word length != ? run length is unsafe)")
        fixes = [f for f in fixes if len(f["suggested_word"]) == f["length"]]
        print(f"Fixes after filtering: {len(fixes)}")
    
    # Group by line for display
    by_line = {}
    for fix in fixes:
        line = fix["line"]
        if line not in by_line:
            by_line[line] = []
        by_line[line].append(fix)
    
    print(f"\nFixes by line:")
    for line in sorted(by_line.keys()):
        names = [f"{f['suggested_word']} (conf={f['confidence']}%)" for f in by_line[line]]
        print(f"  line {line}: {len(by_line[line])} fixes: {', '.join(names[:5])}{'...' if len(names) > 5 else ''}")
    
    # Read lib.rs
    lib_path = base_dir / "src" / "lib.rs"
    raw = open(lib_path, "rb").read()
    original_size = len(raw)
    print(f"\nOriginal file size: {original_size} bytes")
    
    # Apply fixes
    fixed_bytes, count, applied = apply_fixes(raw, fixes)
    new_size = len(fixed_bytes)
    
    print(f"Applied fixes: {count}")
    print(f"New file size: {new_size} bytes (+{new_size - original_size})")
    
    # Verify no new 0x3F runs of 3+ were introduced
    qm_count = 0
    i = 0
    while i < len(fixed_bytes):
        if fixed_bytes[i] == 0x3F:
            run_len = 0
            while i < len(fixed_bytes) and fixed_bytes[i] == 0x3F:
                run_len += 1
                i += 1
            if run_len >= 3:
                qm_count += 1
        else:
            i += 1
    print(f"Remaining 3+ 0x3F runs after fix: {qm_count}")
    
    # Write back
    with open(lib_path, "wb") as f:
        f.write(fixed_bytes)
    print(f"\nlib.rs updated: {lib_path}")
    
    # Save fix log
    fix_log_path = base_dir / "docs" / "forensics" / "d3_fix_log.json"
    with open(fix_log_path, "w", encoding="utf-8") as f:
        json.dump(applied, f, ensure_ascii=False, indent=2)
    print(f"Fix log saved: {fix_log_path}")
    
    print(f"\n=== D3.1 COMPLETE ===")
    print(f"Applied: {count} high-confidence fixes")
    print(f"Next: run 'cargo test'")


if __name__ == "__main__":
    main()
