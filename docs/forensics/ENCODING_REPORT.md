# Encoding Analysis Report

## Summary

Total 0x3F bytes in file: 8541 (in failing tests only)
Total runs of 3+ consecutive 0x3F: 1634

### Classification by Corruption Type

| Type | Count | Description |
|------|-------|-------------|
| E1 | 1634 | ASCII 0x3F replacement |
| E2 | 0 | Mojibake |
| E3 | 0 | Mixed |
| E4 | 0 | Normalization |
| E5 | 0 | Unknown |

### Classification by Repairability

| Category | Runs | Tests |
|----------|------|-------|
| Automatic | 247 | 1 |
| Semi Automatic | 578 | 0 |
| Manual Required | 809 | 56 |

### Distribution by Location

- `string_literal`: 1331 runs
- `comment`: 264 runs
- `other`: 33 runs
- `block_comment`: 6 runs

## Per-Test Breakdown

| Test | Line | Bytes | Runs | High | Med | Low | Repairability |
|------|------|-------|------|------|-----|-----|---------------|
| test_end_to_end_closure_mut_borrow_ir_generation | 493 | 89 | 17 | 7 | 7 | 3 | Manual Required |
| test_end_to_end_closure_move_ir_generation | 537 | 27 | 5 | 1 | 0 | 4 | Manual Required |
| test_end_to_end_closure_no_capture_ir_generation | 573 | 42 | 7 | 0 | 0 | 7 | Manual Required |
| test_end_to_end_closure_as_function_arg | 609 | 51 | 11 | 11 | 0 | 0 | Automatic |
| test_end_to_end_nested_closures | 645 | 191 | 39 | 9 | 15 | 15 | Manual Required |
| test_end_to_end_struct_literal_capture | 696 | 171 | 33 | 9 | 7 | 17 | Manual Required |
| test_end_to_end_closure_field_access_capture | 735 | 85 | 18 | 5 | 4 | 9 | Manual Required |
| test_end_to_end_closure_call_struct_field_access | 773 | 121 | 25 | 10 | 11 | 4 | Manual Required |
| test_end_to_end_closure_call_with_capture | 813 | 239 | 43 | 11 | 4 | 28 | Manual Required |
| test_end_to_end_move_closure_call_with_capture | 868 | 80 | 16 | 6 | 0 | 10 | Manual Required |
| test_end_to_end_closure_with_params_and_capture | 909 | 119 | 23 | 5 | 4 | 14 | Manual Required |
| test_comprehensive_self_hosting_readiness | 951 | 930 | 169 | 11 | 56 | 102 | Manual Required |
| test_for_loop_full_pipeline | 1094 | 88 | 17 | 5 | 5 | 7 | Manual Required |
| test_c_for_loop_full_pipeline | 1135 | 90 | 16 | 5 | 3 | 8 | Manual Required |
| test_c_for_break_continue | 1176 | 75 | 13 | 0 | 5 | 8 | Manual Required |
| test_c_for_no_init | 1213 | 53 | 8 | 0 | 0 | 8 | Manual Required |
| test_comprehensive_full_pipeline | 1236 | 400 | 72 | 9 | 17 | 46 | Manual Required |
| test_calculator_basic_check | 1356 | 277 | 52 | 2 | 40 | 10 | Manual Required |
| test_calculator_with_control_flow | 1395 | 173 | 33 | 1 | 17 | 15 | Manual Required |
| test_calculator_complex_expressions | 1425 | 158 | 30 | 1 | 21 | 8 | Manual Required |
| test_calculator_structs | 1450 | 169 | 32 | 2 | 22 | 8 | Manual Required |
| test_calculator_nested_functions | 1471 | 112 | 20 | 16 | 0 | 4 | Manual Required |
| test_calculator_multiple_calls | 1485 | 110 | 21 | 1 | 10 | 10 | Manual Required |
| test_calculator_function_chaining | 1500 | 97 | 19 | 14 | 0 | 5 | Manual Required |
| test_calculator_full_pipeline | 1517 | 168 | 33 | 5 | 16 | 12 | Manual Required |
| test_for_loop_nested | 1562 | 95 | 17 | 3 | 6 | 8 | Manual Required |
| test_closure_with_function_calls | 1581 | 90 | 16 | 11 | 0 | 5 | Manual Required |
| test_text_processor_basic_strings | 1601 | 126 | 23 | 0 | 7 | 16 | Manual Required |
| test_text_processor_string_functions | 1616 | 110 | 23 | 19 | 0 | 4 | Manual Required |
| test_text_processor_count_loop | 1632 | 122 | 24 | 1 | 10 | 13 | Manual Required |
| test_text_processor_string_while | 1649 | 80 | 14 | 1 | 5 | 8 | Manual Required |
| test_text_processor_if_string | 1666 | 111 | 20 | 1 | 5 | 14 | Manual Required |
| test_text_processor_nested_funcs_with_strings | 1684 | 88 | 13 | 4 | 7 | 2 | Manual Required |
| test_text_processor_for_range_loop | 1698 | 110 | 20 | 1 | 7 | 12 | Manual Required |
| test_text_processor_full_pipeline | 1720 | 177 | 35 | 8 | 21 | 6 | Manual Required |
| test_array_extern_declarations_check | 1765 | 247 | 49 | 3 | 20 | 26 | Manual Required |
| test_array_set_get_operations | 1784 | 296 | 58 | 3 | 15 | 40 | Manual Required |
| test_array_get_operations | 1806 | 164 | 32 | 2 | 7 | 23 | Manual Required |
| test_array_with_loop | 1822 | 258 | 47 | 3 | 20 | 24 | Manual Required |
| test_array_for_loop | 1845 | 281 | 58 | 4 | 25 | 29 | Manual Required |
| test_array_length | 1870 | 155 | 31 | 2 | 8 | 21 | Manual Required |
| test_array_multiple_arrays | 1887 | 195 | 36 | 2 | 10 | 24 | Manual Required |
| test_array_full_pipeline | 1905 | 397 | 80 | 3 | 30 | 47 | Manual Required |
| test_array_full_pipeline_multi_use | 1905 | 397 | 80 | 3 | 30 | 47 | Manual Required |
| test_match_pipe_syntax_full_pipeline | 2004 | 119 | 25 | 2 | 7 | 16 | Manual Required |
| test_match_fat_arrow_full_pipeline | 2047 | 119 | 25 | 2 | 7 | 16 | Manual Required |
| test_match_default_arm_full_pipeline | 2090 | 89 | 18 | 2 | 7 | 9 | Manual Required |
| test_break_in_while | 2138 | 44 | 8 | 1 | 5 | 2 | Manual Required |
| test_continue_in_while | 2156 | 44 | 8 | 1 | 5 | 2 | Manual Required |
| test_break_in_for | 2174 | 47 | 9 | 1 | 6 | 2 | Manual Required |
| test_continue_in_for | 2192 | 39 | 8 | 1 | 6 | 1 | Manual Required |
| test_switch_basic | 2230 | 79 | 17 | 3 | 12 | 2 | Manual Required |
| test_switch_no_default | 2287 | 66 | 14 | 4 | 7 | 3 | Manual Required |
| test_switch_with_break_in_loop | 2306 | 65 | 12 | 4 | 4 | 4 | Manual Required |
| test_signature_validator_passes_for_normal_program | 2455 | 43 | 8 | 3 | 2 | 3 | Manual Required |
| test_signature_validator_catches_missing_signature | 2466 | 98 | 18 | 3 | 4 | 11 | Manual Required |
| test_enum_variants_debug | 2497 | 70 | 16 | 0 | 9 | 7 | Manual Required |
