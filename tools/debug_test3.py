#!/usr/bin/env python3
"""Check actual bytes of the corrupted text."""
with open("src/lib.rs", "rb") as f:
    raw = f.read()

# Find line 226 (the test_null_expression line)
lines_raw = raw.split(b"\n")

# Line 226 (0-indexed: line 225)
line = lines_raw[225]  # 0-indexed
print(f"Line 226 raw: {repr(line)}")
print(f"Line 226 bytes: {list(line)}")

# Check what characters are in the string content
text = line.decode("utf-8", errors="replace")
print(f"Line 226 text: {repr(text)}")

# Extract the string content between quotes
import re
m = re.search(b'"(.*?)"', line)
if m:
    str_content_bytes = m.group(1)
    print(f"String bytes: {list(str_content_bytes)}")
    print(f"String hex: {str_content_bytes.hex()}")
    str_content_text = str_content_bytes.decode("utf-8", errors="replace")
    print(f"String text: {repr(str_content_text)}")
    
    # Check which bytes are ?
    for i, b in enumerate(str_content_bytes):
        is_qm = b == 0x3F
        print(f"  pos {i}: byte=0x{b:02X} char={repr(chr(b))} is_qm={is_qm}")
