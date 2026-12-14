#!/usr/bin/env python3
"""
D3.5: Encoding Guard — CI hook to detect corrupted Arabic text.

Scans source files for runs of 3+ consecutive 0x3F ('?') bytes
that indicate corrupted Arabic UTF-8 characters.

Usage:
    python tools/encoding_guard.py                        # scan all tracked files
    python tools/encoding_guard.py --path src/lib.rs       # scan specific file
    python tools/encoding_guard.py --ci                    # exit code 1 on failure

If any file has 3+ consecutive '?' bytes (possible encoding corruption),
the script prints the file, line, and context, and exits with code 1.
"""

import argparse
import glob
import os
import sys
import io
from pathlib import Path

sys.stdout = io.TextIOWrapper(sys.stdout.buffer, encoding='utf-8', errors='replace')

# Directories to scan (relative to repo root)
SCAN_DIRS = [
    "src",
    "tests",
    "stdlib",
]

FILE_PATTERNS = ["*.rs", "*.sh"]


def find_3plus_question_runs(filepath: str) -> list:
    """
    Scan a file for runs of 3+ consecutive '?' (0x3F) bytes.
    Returns list of (line_number, context, column, run_length).
    """
    results = []
    try:
        with open(filepath, "rb") as f:
            data = f.read()
    except (IOError, PermissionError) as e:
        print(f"  ERROR reading {filepath}: {e}")
        return results

    # Skip binary files
    if b"\x00" in data[:1024]:
        return results

    # Find all runs of 3+ consecutive 0x3F
    i = 0
    while i < len(data):
        if data[i] == 0x3F and i + 2 < len(data) and data[i+1] == 0x3F and data[i+2] == 0x3F:
            run_start = i
            run_len = 0
            while i < len(data) and data[i] == 0x3F:
                run_len += 1
                i += 1
            
            # Get line number
            line_no = data[:run_start].count(b"\n") + 1
            
            # Get context
            ctx_start = max(0, run_start - 20)
            ctx_end = min(len(data), run_start + run_len + 20)
            context = data[ctx_start:ctx_end].decode("utf-8", errors="replace")
            
            results.append({
                "line": line_no,
                "column": run_start - data.rfind(b"\n", 0, run_start),
                "length": run_len,
                "context": f"...{context.strip()}...",
            })
        else:
            i += 1

    return results


def scan_directory(path: str, recursive: bool = True) -> list:
    """Scan a directory for files with encoding corruption."""
    all_issues = []
    path = Path(path)
    
    for pattern in FILE_PATTERNS:
        if recursive:
            files = path.rglob(pattern)
        else:
            files = path.glob(pattern)
        
        for filepath in files:
            issues = find_3plus_question_runs(str(filepath))
            if issues:
                all_issues.append({
                    "file": str(filepath),
                    "issues": issues,
                })
    
    return all_issues


def main():
    parser = argparse.ArgumentParser(description="Encoding Guard - detect corrupted Arabic UTF-8")
    parser.add_argument("--path", help="Scan a specific file instead of directories")
    parser.add_argument("--ci", action="store_true", help="CI mode: exit with code 1 on failure")
    parser.add_argument("--verbose", "-v", action="store_true", help="Show all issues")
    args = parser.parse_args()

    repo_root = Path(__file__).parent.parent
    os.chdir(str(repo_root))

    all_issues = []

    if args.path:
        # Scan single file
        issues = find_3plus_question_runs(args.path)
        if issues:
            all_issues.append({
                "file": args.path,
                "issues": issues,
            })
    else:
        # Scan directories
        for scan_dir in SCAN_DIRS:
            dir_path = Path(scan_dir)
            if dir_path.exists():
                all_issues.extend(scan_directory(str(dir_path)))

    if not all_issues:
        print("Encoding Guard: PASS - No encoding corruption detected.")
        sys.exit(0)

    print("Encoding Guard: FAIL - Encoding corruption detected!")
    print()
    print("=" * 70)
    print("  POSSIBLE ENCODING CORRUPTION DETECTED")
    print("  UTF-8 EXPECTED. BUILD ABORTED.")
    print("=" * 70)
    print()

    total_issues = 0
    for item in all_issues:
        print(f"  File: {item['file']}")
        for issue in item["issues"]:
            total_issues += 1
            if args.verbose or True:
                print(f"    Line {issue['line']}, col {issue['column']}: "
                      f"{issue['length']} consecutive 0x3F bytes")
                print(f"    Context: {issue['context']}")
                print()
    
    print(f"  Total: {len(all_issues)} files, {total_issues} corrupted runs")
    print()

    if args.ci:
        sys.exit(1)
    else:
        print("Run with --ci to make this check fail the build.")
        sys.exit(1)


if __name__ == "__main__":
    main()
