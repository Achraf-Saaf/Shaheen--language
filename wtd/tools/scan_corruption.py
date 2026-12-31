#!/usr/bin/env python3
"""Scan lib.rs to find ALL lines that actually have 0x3F bytes."""
with open("src/lib.rs", "rb") as f:
    raw = f.read()

lines = raw.split(b"\n")

corrupted_sections = {
    "top_comment": True,       # First ~100 lines (comments)
    "module_decls": True,      # Module declarations
    "test_functions": False,   # #[test] functions
    "helper_code": False,      # Helper functions
    "error_formats": False,    # Error message strings
}

lines_with_qm = []  # (line_num, content_preview)
for i, line in enumerate(lines):
    qm_count = line.count(b"\x3F")
    if qm_count > 0:
        preview = "".join(chr(b) if 32 <= b < 127 else "." for b in line[:80])
        lines_with_qm.append((i+1, qm_count, preview))

print(f"Total lines with 0x3F: {len(lines_with_qm)} out of {len(lines)}")

# Find test functions and check if they have QM
test_fn_lines = set()
for i, line in enumerate(lines):
    stripped = line.strip()
    if stripped.startswith(b"fn test_") and stripped.endswith(b"()"):
        # Find the full test block
        brace_count = 0
        found_open = False
        for k in range(i, min(i + 200, len(lines))):
            brace_count += lines[k].count(b"{")
            brace_count -= lines[k].count(b"}")
            if brace_count > 0:
                found_open = True
            if found_open and brace_count == 0:
                # Check if any line in this block has 0x3F
                has_qm = False
                for j in range(i, k+1):
                    if b"\x3F" in lines[j]:
                        has_qm = True
                        break
                test_fn_lines.add((i+1, k+1, stripped.decode("ascii", errors="replace"), has_qm))
                break

print(f"\nTest functions: {len(test_fn_lines)}")
tests_with_qm = [t for t in test_fn_lines if t[3]]
tests_clean = [t for t in test_fn_lines if not t[3]]
print(f"With 0x3F: {len(tests_with_qm)}")
print(f"Clean (no 0x3F): {len(tests_clean)}")

if tests_with_qm:
    print(f"\nFirst 5 test functions WITH 0x3F:")
    for t in tests_with_qm[:5]:
        print(f"  L{t[0]}-L{t[2]}: {t[2]}")

if tests_clean:
    print(f"\nFirst 5 CLEAN test functions:")
    for t in tests_clean[:5]:
        print(f"  L{t[0]}-L{t[2]}: {t[2]}")

# Find the last corrupted line (transition from corrupted to clean)
print(f"\nTransition analysis:")
prev_corrupted = False
transition_line = 0
for ln, qc, preview in lines_with_qm:
    if not prev_corrupted:
        transition_line = ln
    prev_corrupted = True

print(f"Last line with 0x3F: L{lines_with_qm[-1][0]}")
print(f"Total lines with 0x3F: {len(lines_with_qm)}")

# Check if any test function has 0x3F in a STRING LITERAL context
# (as opposed to in Rust code like {:?})
print(f"\nSample corrupted lines (first 20):")
for ln, qc, preview in lines_with_qm[:20]:
    print(f"  L{ln} ({qc} qm): {preview}")
