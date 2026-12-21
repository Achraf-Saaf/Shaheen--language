# Evidence-Drift Acceptance List

This list records programs where the `--compare` verdict axis agrees but the AST, MIR, or LLVM IR evidence differs by design during migration.

## Acceptance rule

A case is accepted as evidence drift only when all of these hold:

- Outcome is `EVIDENCE-DRIFT`.
- Terminal stage is `ok/ok`.
- Semantic result is `valid=true` on both routes.
- Ownership axis is `RUN`.
- No verdict disagreement is present (`VERDICT-DIFF` remains 0).

These cases are not compiler defects. They are expected text-level representation differences between the legacy and arena routes.

## Root causes

- AST representation differences, such as different node vocabularies and counts.
- MIR lowering shape differences, such as block and instruction scheduling.
- LLVM IR textual differences that follow from the AST and MIR differences.

## Observed count

Current curated run: 113 `EVIDENCE-DRIFT` cases out of 122 programs with a parameterless `دالة رئيسية()` entry.
All 113 cases have the same drift label: `AST,MIR,LLVM IR`.

## Sample case

`./tests/ao_mir_shared_arg_then_read.sha` is one accepted case. Its verdict axis agrees (`ok/ok`, `valid=true` on both routes, ownership `RUN`). Its drift is limited to AST, MIR, and LLVM IR representation. This is expected during migration and does not indicate a compiler defect.

## Accepted cases

- `./tests/ao_mir_shared_arg_then_read.sha`
- `./tests/ao_mir_temp_borrow_move.sha`
- `./tests/ao_projected_copy_field.sha`
- `./tests/ao_ref_annot_field.sha`
- `./tests/ao_ref_annot_forward.sha`
- `./tests/ao_ref_annot_mut_arg.sha`
- `./tests/ao_ret_cast_int.sha`
- `./tests/ast_100/test_001.sha`
- `./tests/ast_100/test_002.sha`
- `./tests/ast_100/test_003.sha`
- `./tests/ast_100/test_004.sha`
- `./tests/ast_100/test_005.sha`
- `./tests/ast_100/test_006.sha`
- `./tests/ast_100/test_007.sha`
- `./tests/ast_100/test_008.sha`
- `./tests/ast_100/test_009.sha`
- `./tests/ast_100/test_010.sha`
- `./tests/ast_100/test_011.sha`
- `./tests/ast_100/test_012.sha`
- `./tests/ast_100/test_013.sha`
- `./tests/ast_100/test_014.sha`
- `./tests/ast_100/test_015.sha`
- `./tests/ast_100/test_016.sha`
- `./tests/ast_100/test_017.sha`
- `./tests/ast_100/test_018.sha`
- `./tests/ast_100/test_019.sha`
- `./tests/ast_100/test_020.sha`
- `./tests/ast_100/test_021.sha`
- `./tests/ast_100/test_022.sha`
- `./tests/ast_100/test_023.sha`
- `./tests/ast_100/test_024.sha`
- `./tests/ast_100/test_025.sha`
- `./tests/ast_100/test_026.sha`
- `./tests/ast_100/test_027.sha`
- `./tests/ast_100/test_028.sha`
- `./tests/ast_100/test_029.sha`
- `./tests/ast_100/test_030.sha`
- `./tests/ast_100/test_031.sha`
- `./tests/ast_100/test_032.sha`
- `./tests/ast_100/test_033.sha`
- `./tests/ast_100/test_034.sha`
- `./tests/ast_100/test_035.sha`
- `./tests/ast_100/test_036.sha`
- `./tests/ast_100/test_037.sha`
- `./tests/ast_100/test_038.sha`
- `./tests/ast_100/test_039.sha`
- `./tests/ast_100/test_040.sha`
- `./tests/ast_100/test_041.sha`
- `./tests/ast_100/test_042.sha`
- `./tests/ast_100/test_043.sha`
- `./tests/ast_100/test_044.sha`
- `./tests/ast_100/test_045.sha`
- `./tests/ast_100/test_046.sha`
- `./tests/ast_100/test_047.sha`
- `./tests/ast_100/test_048.sha`
- `./tests/ast_100/test_049.sha`
- `./tests/ast_100/test_050.sha`
- `./tests/ast_100/test_051.sha`
- `./tests/ast_100/test_052.sha`
- `./tests/ast_100/test_053.sha`
- `./tests/ast_100/test_054.sha`
- `./tests/ast_100/test_055.sha`
- `./tests/ast_100/test_056.sha`
- `./tests/ast_100/test_057.sha`
- `./tests/ast_100/test_058.sha`
- `./tests/ast_100/test_059.sha`
- `./tests/ast_100/test_060.sha`
- `./tests/ast_100/test_061.sha`
- `./tests/ast_100/test_062.sha`
- `./tests/ast_100/test_063.sha`
- `./tests/ast_100/test_064.sha`
- `./tests/ast_100/test_065.sha`
- `./tests/ast_100/test_066.sha`
- `./tests/ast_100/test_067.sha`
- `./tests/ast_100/test_068.sha`
- `./tests/ast_100/test_069.sha`
- `./tests/ast_100/test_070.sha`
- `./tests/ast_100/test_071.sha`
- `./tests/ast_100/test_072.sha`
- `./tests/ast_100/test_073.sha`
- `./tests/ast_100/test_074.sha`
- `./tests/ast_100/test_075.sha`
- `./tests/ast_100/test_076.sha`
- `./tests/ast_100/test_077.sha`
- `./tests/ast_100/test_078.sha`
- `./tests/ast_100/test_079.sha`
- `./tests/ast_100/test_080.sha`
- `./tests/ast_100/test_081.sha`
- `./tests/ast_100/test_082.sha`
- `./tests/ast_100/test_083.sha`
- `./tests/ast_100/test_084.sha`
- `./tests/ast_100/test_085.sha`
- `./tests/ast_100/test_086.sha`
- `./tests/ast_100/test_087.sha`
- `./tests/ast_100/test_088.sha`
- `./tests/ast_100/test_089.sha`
- `./tests/ast_100/test_090.sha`
- `./tests/ast_100/test_091.sha`
- `./tests/ast_100/test_092.sha`
- `./tests/ast_100/test_093.sha`
- `./tests/ast_100/test_094.sha`
- `./tests/ast_100/test_095.sha`
- `./tests/ast_100/test_096.sha`
- `./tests/ast_100/test_097.sha`
- `./tests/ast_100/test_098.sha`
- `./tests/ast_100/test_099.sha`
- `./tests/ast_100/test_100.sha`
- `./tests/f_proj_def1_field_store.sha`
- `./tests/f_write1_loop_accumulator.sha`
- `./tests/features/test_auto_deref.sha`
- `./tests/features/test_string_drop.sha`
- `./tests/phase4/fixtures/01_valid.sha`
- `./tests/test_matrix.sha`
