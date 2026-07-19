#!/usr/bin/env python3
"""Classify all 64 test failures by layer and produce D1 report."""
import re

# Full list of failing tests from test output
failing_tests = [
    "parser::tests::test_self_host_trace",
    "test_break_in_for",
    "test_break_in_while",
    "test_compiler_lexer_sha",
    "test_compiler_lexer_sha_mir",
    "test_continue_in_for",
    "test_continue_in_while",
    "test_enum_variants_debug",
    "test_signature_validator_catches_missing_signature",
    "test_signature_validator_passes_for_normal_program",
    "test_switch_basic",
    "test_switch_no_default",
    "test_switch_with_break_in_loop",
    "tests::test_array_extern_declarations_check",
    "tests::test_array_for_loop",
    "tests::test_array_full_pipeline",
    "tests::test_array_full_pipeline_multi_use",
    "tests::test_array_get_operations",
    "tests::test_array_length",
    "tests::test_array_multiple_arrays",
    "tests::test_array_set_get_operations",
    "tests::test_array_with_loop",
    "tests::test_c_for_break_continue",
    "tests::test_c_for_loop_full_pipeline",
    "tests::test_c_for_no_init",
    "tests::test_calculator_basic_check",
    "tests::test_calculator_complex_expressions",
    "tests::test_calculator_full_pipeline",
    "tests::test_calculator_function_chaining",
    "tests::test_calculator_multiple_calls",
    "tests::test_calculator_nested_functions",
    "tests::test_calculator_structs",
    "tests::test_calculator_with_control_flow",
    "tests::test_closure_with_function_calls",
    "tests::test_comprehensive_full_pipeline",
    "tests::test_comprehensive_self_hosting_readiness",
    "tests::test_end_to_end_closure_as_function_arg",
    "tests::test_end_to_end_closure_call_struct_field_access",
    "tests::test_end_to_end_closure_call_with_capture",
    "tests::test_end_to_end_closure_capture_borrow",
    "tests::test_end_to_end_closure_capture_move",
    "tests::test_end_to_end_closure_capture_mut_borrow",
    "tests::test_end_to_end_closure_field_access_capture",
    "tests::test_end_to_end_closure_move_ir_generation",
    "tests::test_end_to_end_closure_mut_borrow_ir_generation",
    "tests::test_end_to_end_closure_no_capture_ir_generation",
    "tests::test_end_to_end_closure_with_params_and_capture",
    "tests::test_end_to_end_move_closure_call_with_capture",
    "tests::test_end_to_end_nested_closures",
    "tests::test_end_to_end_struct_literal_capture",
    "tests::test_for_loop_full_pipeline",
    "tests::test_for_loop_nested",
    "tests::test_match_default_arm_full_pipeline",
    "tests::test_match_fat_arrow_full_pipeline",
    "tests::test_match_pipe_syntax_full_pipeline",
    "tests::test_null_expression",
    "tests::test_text_processor_basic_strings",
    "tests::test_text_processor_count_loop",
    "tests::test_text_processor_for_range_loop",
    "tests::test_text_processor_full_pipeline",
    "tests::test_text_processor_if_string",
    "tests::test_text_processor_nested_funcs_with_strings",
    "tests::test_text_processor_string_functions",
    "tests::test_text_processor_string_while",
]

# Read test output to classify
with open("src/lib.rs", "r", encoding="utf-8") as f:
    text = f.read()

# Known pre-existing failures (from before this session)
KNOWN_FAILURES = {
    "parser::tests::test_self_host_trace": ("Pre-existing: Self-host trace not implemented", "SelfHost"),
}

def classify_from_bytes(test_name):
    """Classify a test based on byte-level analysis."""
    # Find the test in lib.rs
    lines = text.split("\n")
    test_start = None
    test_end = None
    for i, line in enumerate(lines):
        if f"fn {test_name.split('::')[-1]}" in line:
            for j in range(i-5, i):
                if lines[j].strip().startswith("#[test]"):
                    test_start = j
                    break
            # Find end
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
            break
    
    if test_start is None:
        return ("Test not found in lib.rs", "External")
    
    # Check for 0x3F bytes in test code
    test_code = "\n".join(lines[test_start:test_end+1])
    test_bytes = test_code.encode("utf-8")
    
    qm_positions = [j for j, b in enumerate(test_bytes) if b == 0x3F]
    
    if not qm_positions:
        # No ? bytes at all - failure must be semantic
        return ("No encoding corruption in source (semantic failure)", "Semantic")
    
    # Check if the ? bytes are in string literals or actual code
    in_str = False
    qm_in_string = 0
    qm_in_code = 0
    for j, b in enumerate(test_bytes):
        if b == ord('"') and (j == 0 or test_bytes[j-1] != ord('\\')):
            in_str = not in_str
        if b == 0x3F:
            if in_str:
                qm_in_string += 1
            else:
                qm_in_code += 1
    
    if qm_in_string > 0:
        return (f"Encoding corruption: {qm_in_string} ?(0x3F) bytes in string literals (Arabic lost)", "Encoding")
    if qm_in_code > 0:
        return (f"Encoding corruption: {qm_in_code} ?(0x3F) bytes in code", "Encoding")
    
    return ("No ? but test failed", "Unknown")


# Check tests that load .sha files (external dependency)
EXTERNAL_TESTS = {
    "test_compiler_lexer_sha",
    "test_compiler_lexer_sha_mir",
}

# Build classification table
results = []
for test in failing_tests:
    short = test.split("::")[-1]
    
    if test in KNOWN_FAILURES:
        reason, layer = KNOWN_FAILURES[test]
        results.append((test, reason, layer))
        continue
    
    if short in EXTERNAL_TESTS:
        results.append((test, "External .sha file dependency", "External"))
        continue
    
    reason, layer = classify_from_bytes(test)
    results.append((test, reason, layer))

# Print summary
from collections import Counter
layers = Counter(r[2] for r in results)
print("=" * 80)
print("PHASE D1: FAILURE CLASSIFICATION REPORT")
print("=" * 80)
print(f"\nTotal failures: {len(results)}")
print(f"\nLayer distribution:")
for layer, count in sorted(layers.items(), key=lambda x: -x[1]):
    pct = count / len(results) * 100
    print(f"  {layer}: {count} ({pct:.1f}%)")

print(f"\nFull table:")
print(f"{'Test':<55} {'Layer':<15} {'Reason'}")
print("-" * 95)
for test, reason, layer in sorted(results, key=lambda x: (x[2], x[0])):
    short = test[-50:] if len(test) > 50 else test
    print(f"{short:<55} {layer:<15} {reason[:60]}")

# Show only encoding tests
encoding_tests = [r for r in results if r[2] == "Encoding"]
print(f"\n\n=== ENCODING FAILURES ({len(encoding_tests)} tests) ===")
for test, reason, layer in encoding_tests:
    print(f"  {test}")
