#!/usr/bin/env python3
"""Find lines where ? actually represents corrupted Arabic (not Rust operators)."""
with open("src/lib.rs", "rb") as f:
    raw = f.read()

# Check the test compile situation: do tests have Arabic preserved?
# Let's just check bytes for a few test functions
lines = raw.split(b"\n")

# Check if test functions actually have corrupted Arabic or intact Arabic
# Look for fn test_ patterns
test_count = 0
test_with_arabic = 0
test_with_qm_in_string = 0

for i, line in enumerate(lines):
    stripped = line.strip()
    if stripped.startswith(b"fn test_") and stripped.endswith(b"() {"):
        test_count += 1
        # Find the test body
        brace_count = 0
        found_open = False
        test_lines = []
        for k in range(i, min(i + 200, len(lines))):
            test_lines.append(lines[k])
            brace_count += lines[k].count(b"{")
            brace_count -= lines[k].count(b"}")
            if brace_count > 0:
                found_open = True
            if found_open and brace_count == 0:
                break
        
        # Check if any Arabic bytes in this test (D8-DA range)
        has_arabic = False
        has_qm_in_string = False
        for tl in test_lines:
            for j in range(len(tl)):
                if 0xD8 <= tl[j] <= 0xDA:
                    has_arabic = True
                # Check for 0x3F NOT in {:?} context
                if tl[j] == 0x3F:
                    # Check context - is it {:?} or ? operator?
                    before_is_format = (j >= 2 and tl[j-2:j] == b"{:")
                    after_is_brace = (j+1 < len(tl) and tl[j+1] == ord("}"))
                    after_is_semi = (j+1 < len(tl) and tl[j+1] == ord(";"))
                    after_is_paren = (j+1 < len(tl) and tl[j+1] == ord(")"))
                    after_is_comma = (j+1 < len(tl) and tl[j+1] == ord(","))
                    
                    if not (before_is_format or after_is_brace or after_is_semi or after_is_paren or after_is_comma):
                        # This ? might be corrupted Arabic
                        # Check if it's inside a string (between quotes)
                        has_qm_in_string = True
        
        has_qm_in_string_any = "YES" if has_qm_in_string else "no"
        has_arabic_any = "YES" if has_arabic else "no"
        fn_name = stripped[3:].split(b"(")[0].decode("ascii")
        
        if has_qm_in_string or not has_arabic:
            print(f"  Test {test_count}: L{i+1} '{fn_name}' Arabic={has_arabic_any} QM_in_str={has_qm_in_string_any}")

print(f"\nTotal test functions: {test_count}")
