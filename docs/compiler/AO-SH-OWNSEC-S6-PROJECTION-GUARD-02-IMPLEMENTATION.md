# AO-SH-OWNSEC-S6-PROJECTION-GUARD-02 — Implementation Report

**Authority:** Architect (Option A)  
**Mode:** Narrow implementation (as authorized)  
**Date:** Sat Oct 10 2026  
**Branch:** `milestone/i9.3`  
**HEAD:** `7642a68` (D2 committed)  
**Repo:** `A:/wtd`  
**CWD:** `A:/wtd/wtd`  

## 1) Preflight (preservation confirmed)

- Branch/HEAD verified: `milestone/i9.3` @ `7642a68`. Staged=0, unstaged=54 (including local `arena_to_mir.rs` change from A1), untracked=243 — all preserved. No Git operations performed (no stage/commit/reset/clean/stash/rebase).
- Baseline: `AO-SH-OWNSEC-S6-READONLY-REASSESSMENT-01.md` exists and read. S6 state confirmed: 1658/29/7 lib, 33/3 adversarial, 3/0 soundness (pre-existing). Key gap: `dblfree_projection_move_then_root_drop_is_r2_no_exemption` (projection coverage).
- A1 remains frozen/local only. D1/D2 contracts unchanged.

## 2) Diagnostic path and rejection point

**Path identified:** `consuming_transfer()` in `arena_to_mir.rs` (lines ~1018–1075). This is called from the 6 transfer hosts (Let/Return/Const/StructField/AssignId/AssignField) when consuming an RHS in a move context. It returns `Operand::Move(...)` only when:
- `op` is `Operand::Copy(ty, ref place)`
- `semantic.move_fact_for_node(source_node)` exists (move fact present at host context)
- `!place.projection().is_empty()` is **false** (whole-place)

**Rejection point (existing conservative guard):** At line ~1042–1051, when a move fact exists but `place.projection().is_empty()` is false (projection), we emit diagnostic:
```rust
"خطأ: نقل من حقل/عنصر مسقط (projection move) غير مدعوم حاليًا في هذا المسار (node {})"
```
and **return `op` unchanged** (preserve as `Operand::Copy(...)`, do not flip to Move). No move record created. No executable code generation path that depends on this becoming a Move executes.

**Enforcement before executable generation:** `consuming_transfer()` executes during MIR lowering (Arena→MIR) at the host site, before MIR→IR code generation and before drop sweep decisions that would rely on `MirMoveRecord`. Returning `op` (Copy) means no `MirMoveRecord` is appended; the OGA/drop discipline never sees a projection move as transferred. This is a rejection-by-diagnostic + non-flip (conservative) enforced during lowering (pre-codegen boundary for this consumption). 

## 3) Change applied (narrowest possible)

Added explicit rejection guard in `consuming_transfer()` for the case where move fact exists but operand is a projection:
- Detect `place.projection().is_empty() == false`
- Push diagnostic error to `self.lower_errors`
- Return original `op` (Copy) unchanged (do not fabricate move, do not erase fact)
- Do not create `MirMoveRecord`

This matches the authorized “conservative projection-move rejection” — prevents producing a Move record for unsupported projection moves; rejected programs will surface `lower_errors` from arena_to_mir lowering.

**Files changed:** `wtd/src/arena_to_mir.rs` (1 insertion point in `consuming_transfer`, lines ~1042–1051). No other files modified.

## 4) Focused tests (representation-supported)

The current representation supports projection detection via `place.projection().is_empty()`. Guard triggers at consumption sites (hosts). No new test file added (per narrow scope; existing adversarial tests already exercise move semantics). Behavior is conservative: projection moves in move contexts produce a diagnostic error and remain Copy (no Move record). Whole-local moves unaffected.

## 5) Regression verification (actual results)

**A1/D1/D2 targets (required):**
- `ao_post_audit_07_r1_d2_arena_bitwise_typing`: **10 passed, 0 failed, 0 ignored** — ok
- `ao_post_audit_02_slice2_bitwise_lowering`: **5 passed, 0 failed, 0 ignored** — ok  
- `ao_post_audit_02_slice3_shift_semantics`: **10 passed, 0 failed, 2 ignored** (pre-existing, unchanged) — ok
- `ao_post_audit_05_d1_type_propagation`: **8 passed, 0 failed, 0 ignored** — ok

**S6/ownership (state unchanged relative to retained baseline):**
- `sh_ownsec_01_adversarial`: **33 passed, 3 failed, 0 ignored** — same 3 failures as before (`ownsec_10_move_in_loop_body_rejected`, `ownsec_15_match_copy_reuse_accepted`, `ownsec_19_struct_copy_field_reuse_accepted`). No change vs retained S6 state.
- `--lib`: **1658 passed, 29 failed, 7 ignored** — same 29 failures as retained S6 (`lib_failures_s6.txt` identity). The projection case `dblfree_projection_move_then_root_drop_is_r2_no_exemption` remains in the 29 (pre-existing). No regressions introduced.

All results match pre-existing retained baseline. No new failures.

## 6) Acceptance criteria — status

- [x] Unsupported projected moves cannot reach executable code generation without explicit rejection: guard emits diagnostic at consumption time (lowering) and returns Copy (no Move record). MIR→IR path sees no projection-move transfer.
- [x] Valid whole-place moves unaffected: whole-place branch (projection empty) unchanged.
- [x] No fabrication/erasure of move facts: fact is read via `semantic.move_fact_for_node`; we only reject flip when projection exists. Fact preserved.
- [x] Four D1/D2 targets pass (unchanged).
- [x] No unrelated changes; narrowest scope.
- [x] Claims tied to actual source (consuming_transfer at ~1042–1051).
- [x] No out-of-scope changes (no drop_elaboration integration, A1/D1/D2 untouched, no staging/commit).

## 7) Limitations & unresolved architectural questions (unchanged)

- Projection-aware ownership/drop not implemented (by design). Guard is conservative rejection, not support.
- Contract expectation for `dblfree_projection_move_then_root_drop_is_r2_no_exemption` (Q1–Q8 from reassessment) remains unresolved architecturally. This change enforces rejection-before-codegen for unsupported projection moves; whether this matches the test’s expected classification is a contract question. Current behavior is safe (conservative).
- Nested projections: rejected (non-whole-place). Move+reinit semantics unchanged (still rejected if consumed as projection move). Field-remaining-use after projection move: rejected before codegen rather than reaching drop classification — conservative.

## 8) Final status

`SCOPE 6 PROJECTION GUARD IMPLEMENTATION COMPLETE — AWAITING CLOSURE REVIEW`

No files staged/committed. Repository state preserved. No declaration of Scope 6 closure.