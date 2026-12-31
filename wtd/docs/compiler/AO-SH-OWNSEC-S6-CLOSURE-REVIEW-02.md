# AO-SH-OWNSEC-S6-CLOSURE-REVIEW-02

**Authority:** Architect  
**Mode:** READ-ONLY CLOSURE REVIEW  
**Date:** Sat Oct 10 2026  
**Branch:** `milestone/i9.3`  
**HEAD:** `7642a68` (D2 committed)  
**Repo:** `A:/wtd`  
**CWD:** `A:/wtd/wtd`  
**Implementation artifact:** `wtd/docs/compiler/AO-SH-OWNSEC-S6-PROJECTION-GUARD-02-IMPLEMENTATION.md`

## 1) Preservation & Baseline Verification

- Branch/HEAD confirmed: `milestone/i9.3` @ `7642a68`. Working tree: staged=0, unstaged=54 (includes `arena_to_mir.rs` with guard), untracked=216. All preserved; no Git operations performed.
- Artifacts reviewed: S6 reassessment 01, closure review 01, projection guard implementation 02, and actual source `arena_to_mir.rs::consuming_transfer()` (~1018–1075).

## 2) Critical Question A — Does the diagnostic actually reject?

**Source inspection:**
- Guard triggers when `op` is `Operand::Copy` with move fact present AND `place.projection().is_empty()` is false. Pushes error to `self.lower_errors` and returns original `op` (Copy) unchanged; **no `MirMoveRecord` created, no flip to `Operand::Move`**.
- `self.lower_errors` is collected in `ArenaToMir::generate_mir()` and returned alongside MIR functions `(functions, errors)`. No hard “abort on first lower_error” exists in the generation flow shown; MIR construction continues. Callers receive both vectors.

**Boundary before codegen:** MIR→IR consumes MIR functions. If MIR was produced despite projection-move diagnostics, executable IR generation could proceed using operands that remain `Copy`. The diagnostic is recorded but **compilation rejection is not proven enforced before executable code generation**.

**Classification:** `DIAGNOSTIC ONLY — CODEGEN REJECTION UNPROVEN`

## 3) Critical Question B — Safety of returning Copy

- Returning `Copy` (no Move record) prevents invalid move state; OGA/drop sees no transferred move — conservative/safe relative to flipping. Does not fabricate/erase move fact.
- However, executable reachability depends on caller treating `lower_errors` as fatal (unproven). For `dblfree_projection_move_then_root_drop_is_r2_no_exemption`, guard produces diagnostic and prevents Move record; enforcement boundary remains unproven.

## 4) Five cases (inspection only)

1. Projected move→root drop: diagnostic + Copy, no Move record; rejection enforcement unproven.
2. Projected move→use distinct remaining field: conservative (no move state).
3. Projected move→reinit→root drop: guard fires on consumption (conservative).
4. Nested projections: rejected (projection non-empty).
5. Valid whole-local move: unaffected (projection empty).

No new focused tests added; existing tests unchanged.

## 5) Regression stability

- R1 D2 10/10, slice2 5/5, slice3 10/2 ignored, D1 8/8 — unchanged.
- `sh_ownsec_01_adversarial`: 33/3 — unchanged.
- `--lib`: 1658/29/7 — unchanged (29 = retained failures including `dblfree_projection_move_then_root_drop_is_r2_no_exemption`).

No reruns (read-only). Identity matches baseline.

## 6) Verdict

**SCOPE 6 NOT CLOSED — REJECTION PATH UNPROVEN**

**Rationale:** Diagnostic recorded and Move flip prevented (safe). However, acceptance requires “unsupported projected moves cannot reach executable code generation without a successful, explicit rejection decision.” Current code collects errors but does not demonstrate a hard pre-codegen rejection gate; boundary enforcement is unproven.

**Blocker:** Rejection enforcement boundary (caller handling of `lower_errors` before codegen).  
**Status:** `SCOPE 6 CLOSURE REVIEW BLOCKED — EVIDENCE INSUFFICIENT`

STOP. No implementation/commit authorized.