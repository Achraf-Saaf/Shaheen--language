# Compiler Status

## P1

- Targeted P1 controls passed in debug and release on both routes.
- Full suite result recorded on 2026-12-21: 306 targets, 4911 passed, 0 failed, 46 ignored.
- No compiler behavior changed in the documentation pass.

## P5

- Fast certification passed on 2026-12-21 (Level 3 — Security Certified).
- Release certification passed on 2026-12-21 (Level 6 — Production Grade).
- Invariant audit passed.

## CAUTION

Decision: `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force.

Certification is strong, but blockers remain:
- Accepted evidence-drift cases are not fixed.
- Repository cleanup is not complete.
- No explicit approval to lift CAUTION has been recorded.

CAUTION is not lifted. Certification results stay intact.

## Closure Registries

The remaining string-keyed closure registries in `src/arena_to_mir.rs` are justified.
Their keys are compiler-generated closure names. They are unique identities, not user-facing names.
See `src/arena_to_mir.rs` for the affected registries.

## Evidence Drift

Accepted evidence-drift cases remain documented, not fixed. Most are labeled `AST,MIR,LLVM IR`.

Narrower labels in the current set:
- `MIR,LLVM IR`: `tests/ao_ret_cast_int.sha`, `tests/f_write1_loop_accumulator.sha`, `tests/simple_test.sha`, `tests/test_matrix.sha`
- `AST,LLVM IR`: `tests/b23_probe_ambig.sha`
- `AST,MIR,LLVM IR`: `tests/phase4/fixtures/01_valid.sha`, `tests/ao_mir_temp_borrow_move.sha`, and the other accepted cases

For `01_valid.sha`, the raw AST differs at 9 vs 11 nodes. The compare harness normalizes structural body blocks, so its AST line reads 9 vs 9. The drift record keeps `AST`, `MIR`, and `LLVM IR`.

Six structural-body wrappers (`if`, `while`, `for`, `loop`, conditional, and function body) are normalized out of the AST evidence count. Their `BlockStatement` wrapper differences are accepted drift. They are not fixed because the legacy and arena ASTs still use different node counts for those bodies by design.

## Both-Failed Cases

Both-failed cases are real shared failures. They are pinned by `all_nine_both_failed_cases_stay_both_failed` in `tests/phase4_compare_truthfulness.rs`.

No compiler behavior changed.
