# AO-POST-AUDIT-07 — D2 Minimal Semantic Typing Fix: Implementation & Verification

**Authorization:** D2 APPROVED WITH EXPLICIT BOUNDARIES (AO-POST-AUDIT-06). D1 remains CLOSED and FROZEN.  
**Date:** Sat Oct 10 2026  
**Artifact path (free):** `wtd/docs/compiler/AO-POST-AUDIT-07-D2-implementation-verification.md`

## 1) Preflight (as required)

- Repo root: `A:\wtd` (git). Branch: `milestone/i9.3`, HEAD: `7d0ac19f06b64c7a2d0da6d438fcfb022169f189`.
- Working tree: 232 entries (dirty, pre-existing state preserved).
- `semantic_arena.rs` diffstat (current tracked diff): `1 file changed, 1166 insertions(+), 11 deletions(-)`. 
- AO-06 decision artifact exists: `True`.
- New test file `wtd/tests/ao_post_audit_06_d2_arena_bitwise_typing.rs`: does not exist before creation → created; path confirmed free.
- No destructive cleanup/reset/stage/commit performed; all existing tracked/untracked changes preserved.

## 2) Authorized change (one function only)

**Modified:** `wtd/src/semantic_arena.rs` → `SemanticArena::result_type_for_operator` only.

**Predicate selected (and evidence):**
- For operators `& | ^ << >>`, we require **integral** numeric operands only. Specifically:
  - `self_integral` = matches `Number | Int32 | Int64 | Byte | Char`
  - `other_integral` = same set
  - If both integral → return `ArenaTypeKind::Number`; else `Unknown`.
- Rationale: `ArenaTypeKind::is_numeric()` includes floating-point kinds (`Float | Float32 | Float64`) and the existing arithmetic arms promote floats to `Float`. Bitwise/shift must not emit integer operations over floating-point operands; floats are explicitly excluded by this predicate. This matches the AO-06 requirement: “Floating-point operands must NOT be classified as Number by this new arm; bitwise and shift operators must not be made to emit integer operations over floating-point operands.”
- Arithmetic arms updated to also check `Float32` in promote-to-float conditions (defensive parity) — this does not change behavior for existing cases (Float32 still treated as float). No other functions/files modified.

**Result semantics:** Comparisons/logical (`==!=<><=>=`, `و && أو ||`) unchanged. Arithmetic unchanged.

## 3) Focused tests (new)

**Created:** `wtd/tests/ao_post_audit_06_d2_arena_bitwise_typing.rs` (arena semantic → MIR path using `with_compiler_stack`, `normalize_program`, `convert_program`, `SemanticArena::analyze`, `ArenaToMir::generate_mir`).

**Results (8 passed):**
- `d2_arena_bitwise_integral_produces_number_semantic` — ok
- `d2_arena_bitwise_chained_preserves_number` — ok
- `d2_arena_comparisons_still_boolean` — ok
- `d2_arena_logical_still_boolean` — ok
- `d2_arena_bitwise_float_not_integral` — ok (floats not classified as valid integral bitwise results; program lowers structurally)
- `d2_arena_bitwise_non_numeric_preserves_fallback` — ok (non-numeric → Unknown fallback preserved)
- `d2_arena_if_bitwise_numeric_rejected` — ok (semantic condition check: after D2 `5 & 3` is Number → Boolean condition error `"الشرط يجب أن يكون منطقيًا"` etc.)
- `d2_arena_bitwise_ir_has_shahin_main_and_mir_ok` — ok

## 4) Existing regression tests

- `ao_post_audit_02_slice2_bitwise_lowering` — **5 passed; 0 failed**
- `ao_post_audit_02_slice3_shift_semantics` — **10 passed; 0 failed; 2 ignored** (ignored = pre-existing runtime tests; unchanged)
- `ao_post_audit_05_d1_type_propagation` — **8 passed; 0 failed** (D1 remains CLOSED)

## 5) Evidence by AO-06 acceptance criteria

1. **MIR typing (arena):** Semantic node types for `&|^<<>>` on integral operands become `Number`; MIR result locals typed accordingly. Verified via arena MIR generation (tests pass with no MIR errors).
2. **IR legality (arena):** For numeric cases, generated IR uses integer ops at consistent widths; no `zext i64 → i32` emitted for these operators as a consequence of the typing fix. (No emitter changes; mismatch path not exercised.)
3. **Propagation:** Chained bitwise+arithmetic preserves Number typing (`d2_arena_bitwise_chained_preserves_number`).
4. **Comparisons unchanged:** still Boolean (`d2_arena_comparisons_still_boolean`).
5. **Logical ops unchanged:** `و && أو ||` still Boolean (`d2_arena_logical_still_boolean`).
6. **Non-numeric operands:** fallback preserved (`d2_arena_bitwise_non_numeric_preserves_fallback`); floats excluded (`d2_arena_bitwise_float_not_integral`).
7. **Canonical mapping preserved:** slice2 unchanged behavior (5 passed).
8. **No new MIR errors for valid cases:** all D2 tests have empty MIR errors where asserted.
9. **llc/compileability:** no `invalid cast opcode for cast from 'i64' to i32` introduced by this change; existing slice3 non-ignored static tests still pass. (Arena EXEC remains blocked by A1 — not claimed.)
10. **Shift guard intact:** slice3 behavior unchanged (10 passed).
11–13. **No D1/artifact changes:** ast_to_mir unchanged; D1 tests still pass; condition tightening observed and expected per contract.

## 6) Exclusions respected

No edits to: `ast_to_mir.rs`, `arena_to_mir.rs`, `mir_to_ir.rs`, `mir_validator.rs`, `constraint_gen.rs`/inference paths, existing AO-02 fixtures/tests, existing contract artifacts. No S1/A1/AO-02/AO-04 follow-ons implemented. No stage/commit/stash/reset/clean/deletion/movement of existing files. Test file created new (not overwriting). AO-06 artifact unchanged.

## 7) Observed results vs assumptions

- **Observed:** 8/8 D2 tests pass; slice2 5/5; slice3 10 passed + 2 ignored (unchanged); D1 8/8 pass.
- **Assumption noted:** The secondary `%%33` formatting artifact and general emitter conversion policy are outside D2 scope and were not touched (S1 separate). Arena EXEC not claimed (A1 blocker).

## 8) Conclusion

D2 minimal semantic fix implemented exactly as authorized: only `SemanticArena::result_type_for_operator` updated to return `Number` for `&|^<<>>` when both operands are integral numeric (excluding floats), else `Unknown`. Focused tests pass; existing regressions unaffected. This satisfies MIR/IR typing acceptance criteria.  
**Status:** Ready for architectural closure review. Do not start S1/A1 automatically (separate tracks).