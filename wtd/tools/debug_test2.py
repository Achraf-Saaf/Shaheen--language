#!/usr/bin/env python3
"""Minimal debug - trace string literal extraction."""
with open("src/lib.rs", "r", encoding="utf-8") as f:
    text = f.read()
lines = text.split("\n")

# Find test and extract code
target = "test_null_expression"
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
        break

test_lines = test_code.split("\n")

# Manually trace the string extraction for each line
output = []
for line_idx, line in enumerate(test_lines):
    output.append(f"\n--- idx={line_idx} (abs line {test_start+line_idx+1}) ---")
    output.append(f"  line: {repr(line)}")
    
    in_str = False
    str_start = 0
    i = 0
    strings_found = []
    while i < len(line):
        if line[i] == '"' and (i == 0 or line[i-1] != '\\'):
            if not in_str:
                in_str = True
                str_start = i
                output.append(f"  String starts at pos {i}")
            else:
                str_content = line[str_start+1:i]
                strings_found.append(str_content)
                output.append(f"  String ends at pos {i}")
                output.append(f"  Content: {repr(str_content)}")
                
                # Now scan for ? runs
                j = 0
                qm_runs_in_string = 0
                while j < len(str_content):
                    if str_content[j] == "?":
                        qm_start = j
                        while j < len(str_content) and str_content[j] == "?":
                            j += 1
                        qm_length = j - qm_start
                        # Check {:?} skip
                        skip = False
                        if qm_length == 1 and j+2 < len(str_content):
                            if str_content[qm_start:qm_start+2] == "?}":
                                skip = True
                                output.append(f"    qm run at {qm_start}: len={qm_length} -> SKIPPED ({{:?}} pattern)")
                        if not skip:
                            qm_runs_in_string += 1
                            before_qm = str_content[max(0, qm_start-15):qm_start]
                            after_qm = str_content[j:min(len(str_content), j+15)]
                            output.append(f"    qm run at {qm_start}: len={qm_length} before={repr(before_qm[-10:])} after={repr(after_qm[:10])}")
                    else:
                        j += 1
                if qm_runs_in_string == 0:
                    output.append(f"    No ? runs found in this string")
                else:
                    output.append(f"    Total ? runs: {qm_runs_in_string}")
                
                in_str = False
        i += 1
    
    if not strings_found:
        output.append(f"  No strings found on this line")

with open("debug_output2.txt", "w", encoding="utf-8") as f:
    f.write("\n".join(output))
print(f"Output: {len(output)} lines")
