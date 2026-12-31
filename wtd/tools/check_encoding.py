#!/usr/bin/env python3
"""Check actual encoding state of lib.rs - are ?s real or display artifact?"""
with open("src/lib.rs", "rb") as f:
    raw = f.read()

# Count 0x3F bytes
qm_positions = [i for i, b in enumerate(raw) if b == 0x3F]
print(f"Total 0x3F bytes: {len(qm_positions)} out of {len(raw)} ({len(qm_positions)/len(raw)*100:.2f}%)")

# Check regions: first 500 bytes, line 1 area
print(f"\nFirst 100 bytes hex: {raw[:100].hex()}")
print(f"First 100 bytes ascii-safe: {''.join(chr(b) if 32 <= b < 127 else '.' for b in raw[:100])}")

# Check specific locations
# Line 1: look for the first newline
first_nl = raw.find(b"\n")
print(f"\nFirst line ({first_nl} bytes):")
line1 = raw[:first_nl]
print(f"  hex: {line1.hex()}")
print(f"  ascii: {''.join(chr(b) if 32 <= b < 127 else '.' for b in line1)}")
print(f"  has 0x3F: {0x3F in line1}")
qm_in_line1 = [i for i, b in enumerate(line1) if b == 0x3F]
print(f"  0x3F positions in line 1: {qm_in_line1}")

# Check line 226 (test_null_expression)
lines = raw.split(b"\n")
print(f"\nLine 226 ({len(lines[225])} bytes):")
print(f"  hex: {lines[225].hex()}")
print(f"  has 0x3F: {0x3F in lines[225]}")

# Check the current read behavior
with open("src/lib.rs", "r", encoding="utf-8") as f:
    text = f.read()
lines_text = text.split("\n")
print(f"\nLine 1 via Python: {repr(lines_text[0])}")
print(f"Line 226 via Python: {repr(lines_text[225])}")

# Where ARE the ? bytes?
qm_regions = []
i = 0
while i < len(raw):
    if raw[i] == 0x3F:
        start = i
        while i < len(raw) and raw[i] == 0x3F:
            i += 1
        length = i - start
        qm_regions.append((start, length, raw[max(0,start-20):min(len(raw),start+length+20)]))
    else:
        i += 1

print(f"\nNumber of 0x3F runs: {len(qm_regions)}")
print(f"\nFirst 10 0x3F runs:")
for idx, (pos, length, context) in enumerate(qm_regions[:10]):
    ascii_context = ''.join(chr(b) if 32 <= b < 127 else '.' for b in context)
    print(f"  Run {idx}: pos={pos}, len={length}")
    print(f"    context: {ascii_context}")

# Check if lib.rs has UTF-8 BOM
has_bom = raw[:3] == b"\xef\xbb\xbf"
print(f"\nHas BOM: {has_bom}")
