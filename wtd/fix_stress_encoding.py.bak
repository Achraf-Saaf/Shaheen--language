#!/usr/bin/env python3
"""إصلاح ترميز ملفات اختبارات الإجهاد (Mojibake -> UTF-8 عربي سليم)
Stress test files were corrupted: UTF-8 Arabic bytes were decoded as cp1252
then re-encoded as UTF-8. This reverses that to restore proper Arabic.
"""
import os

STRESS_DIR = "tests/stress_tests"
FILES = [
    "stress_deep_recursion.sha",
    "stress_nested_expressions.sha",
    "stress_deep_if_chain.sha",
    "stress_closures.sha",
    "stress_closures_capture.sha",
    "stress_generics_complex.sha",
    "stress_generics_methods.sha",
    "stress_ownership_complex.sha",
    "stress_structs_nested.sha",
    "stress_enums_methods.sha",
]

def fix_mojibake(data: bytes) -> bytes:
    """Reverse the cp1252 mojibake corruption."""
    try:
        # Step 1: decode the mojibake text as UTF-8 (it's valid UTF-8)
        mojibake_text = data.decode("utf-8")
        # Step 2: encode that text back to bytes using cp1252 (original raw bytes)
        raw_bytes = mojibake_text.encode("cp1252")
        # Step 3: decode raw bytes as UTF-8 to get original Arabic
        return raw_bytes.decode("utf-8").encode("utf-8")
    except (UnicodeDecodeError, UnicodeEncodeError) as e:
        return None

def main():
    fixed_count = 0
    for fname in FILES:
        path = os.path.join(STRESS_DIR, fname)
        if not os.path.exists(path):
            print(f"SKIP (missing): {fname}")
            continue
        with open(path, "rb") as f:
            data = f.read()
        fixed = fix_mojibake(data)
        if fixed is None:
            print(f"SKIP (cannot fix): {fname}")
            continue
        # Verify the fix produced valid Arabic (contains Arabic range chars)
        try:
            fixed_text = fixed.decode("utf-8")
            has_arabic = any('\u0600' <= ch <= '\u06FF' for ch in fixed_text)
        except UnicodeDecodeError:
            has_arabic = False
        if not has_arabic:
            print(f"SKIP (not Arabic after fix): {fname}")
            continue
        # Write back as UTF-8
        with open(path, "wb") as f:
            f.write(fixed)
        fixed_count += 1
        # Show first line as verification
        first_line = fixed.decode("utf-8").split("\n")[0]
        print(f"FIXED: {fname} -> {first_line}")
    print(f"\nFixed {fixed_count} files.")

if __name__ == "__main__":
    main()
