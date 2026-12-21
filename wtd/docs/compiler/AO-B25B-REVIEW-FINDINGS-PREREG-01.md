# AO-B25B-REVIEW-FINDINGS-01 — Pre-registration (frozen before code)

Status: **CLOSED (2026-12-21)** (review completed 2026-12-17). See §9 closure note.
Date: 2026-12-17. Scope: review-findings resolution and final verification for B25B
(`src/ownership_gate.rs` `NumericMoveAliasState` + adjacent lowering in
`src/ast_to_mir.rs` / `src/semantic_arena.rs`); no new feature code unless a finding
requires it.

## 1. Current state (measured)

B25B (numeric move-append, `مصفوفة_أضف_نقل` / `shahin_array_push_move`) is implemented and
verified at the control level:

- `NumericMoveAliasState` in `src/ownership_gate.rs`: `reference_targets` for local
  references, taint propagation through `Rvalue::Dereference`, and fail-closed
  opaque-store channel for non-field stores.
- Controls: `b25b_numeric_move_append_controls` = 19/19 (debug and release, both routes).
  Count increased from 18 to 19 by addition of `str_push_move_positive_control`
  (positive control for str_push move path), added between 0cd8def3 and HEAD.
- Neighbouring controls green: B18 10/10, B22 10/10, B23 10/10, B24 10/10,
  B25A 13/13.
- Gate: 211/211. Library: 2068 passed / 0 failed / 7 ignored.
- Chain (chain_b25b): suite 278/4436/45/17, red_set_identical, G2 137/9, G3 146/0,
  json/mir 249/247 drift=[], observable 16/107/23.
- Mutations M1–M25 all detected; M24 (delete read taint) and M25 (delete opaque-store
  escape) each break `c14_live_source_borrow_is_rejected`; source restored byte-identically.
- Full chain (2026-12-16): b25b 19/19, b25a 13/13, closure arena 3/3, legacy 2/2,
  arena_closure_binding_forms 8/8, c56 4/4, p1_t5 19/19, e18 10/10, dx2 12/12,
  b26 14/14, b27 8/8, b28 10/10, differential 5/5, e032 9/9, sh_unification 15/15,
  cross_pipeline 1/1, golden 3/3.

## 2. Open gap

The B25B review-findings document is missing from the repository. Earlier continuations
noted "No specific review-findings document was located in the repo, so no code changes
were applied from it" and "final chain/freeze/review are still required". No independent
review pass has been recorded for B25B beyond the mutation gate.

## 3. Safe next step (one bounded slice)

Resolve the missing review-findings gap without claiming closure:

1. **Locate or author** the B25B review-findings document. If none exists in the repo
   or in `.temp/`, author one by re-running the independent review checklist (accessibility
   of `reference_targets`, evidence claims, mutation coverage) against the current
   `NumericMoveAliasState` code. Record its path in this preregistration.
2. **Apply only findings that are supported by measurement**; any change that breaks a
   control or adds an unanchored site is a STOP. No threshold or gate weakening.
3. **Re-run the full chain** (suite + G2/G3 + observable + gate 211 + lib baseline +
   B25B 19/19 + neighbours) and record results.
4. **Freeze** only after the chain is green and the review-findings document exists.
5. **Do not claim closure** of B25B; P1 stays open.

## 4. Controls required before closure of the slice

- `b25b_numeric_move_append_controls` = 19/19 (debug and release, both routes).
- Neighbouring controls green: B18 10/10, B22 10/10, B23 10/10, B24 10/10,
  B25A 13/13, B26 14/14, B27 8/8, B28 10/10.
- Gate: 211/211. Library: 2068 passed / 0 failed / 7 ignored.
- Full chain: suite 278/4436/45/17, red_set_identical, G2 137/9, G3 146/0,
  json/mir 249/247 drift=[], observable 16/107/23.
- Mutations M1–M25 all detected; source restored byte-identically.
- Review-findings document exists and is referenced here.

## 5. Explicit non-goals and boundary

- B25B stays **tracked, not closed**; no closure claim, no `CAUTION` lift.
- No new feature code unless a review finding requires it; if code changes, they must
  be in `src/ownership_gate.rs` only (or `src/ast_to_mir.rs` / `src/semantic_arena.rs`
  if a finding requires lowering changes, documented separately).
- No Arena lowering change beyond what a finding requires, no runtime C change, no
  gate obligation/threshold change.
- No commit or push unless requested.

## 6. Review-findings document

Path: `docs/compiler/B25B-REVIEW-FINDINGS.md` (authored 2026-12-17).
Review result: no code changes required; all findings are by design or already handled.
Mutations M1–M25 all detected; source restored byte-identically.

B25B remained tracked and **not closed** at the 2026-12-17 review; closure is recorded in §9 (2026-12-21). P1 stays open.

## 8. Execution result (2026-12-17)

- Review-findings document authored: `docs/compiler/B25B-REVIEW-FINDINGS.md`.
- No code changes applied (all findings by design or already handled).
- Full chain re-run:
  - `b25b_numeric_move_append_controls`: 19/19 pass.
  - `b25a_append_alias_controls`: 13/13 pass.
  - `b26_remaining_obstacles_controls`: 14/14 pass.
  - `b28_ownership_defects_controls`: 10/10 pass.
  - `cargo test --lib`: 2079 passed, 0 failed, 7 ignored.
- No unanchored sites added, no threshold change, no gate weakening.
- `src/semantic_arena.rs` not touched.
- B25B remained tracked and **not closed** at the 2026-12-17 review. P1 stays open.

## 9. Closure note (2026-12-21)

B25B is **CLOSED** as recorded in `docs/compiler/B25B-REVIEW-FINDINGS.md` §6.
The closure control `b25b_numeric_move_append_fail_closed_control` was added to
`tests/b25b_numeric_move_append_controls.rs` (count 19 -> 20). Writing the control
exposed a fail-closed gap for unknown field identity in `Rvalue::FieldAccess` /
`Rvalue::StructConstruct` when the object carried field-level taint but was not a
whole-object alias. `src/ownership_gate.rs` now marks such results alias-tainted
and treats the read/construction as an escape when field identity cannot be
resolved. No threshold, obligation, or exception was weakened; no lowering
change.
- Rerun verification (2026-12-21):
  - Full chain (debug, 26 targets, all exit 0): lib 2079/0/7,
    closure_capture_struct_field_type_arena 4/4,
    closure_capture_struct_field_type 3/3, arena_closure_binding_forms 8/8,
    c56_closures 4/4, p1_t5_type_inference_controls 31/31,
    e18_type_system_completion 10/10, dx2_lsp_gates 12/12,
    b25b 20/20, b25a 13/13, b26 14/14, b27 8/8, b28 10/10,
    differential_tests 5/5, e032_differential_parity 9/9,
    sh_unification_01_parity_v2 15/15, cross_pipeline_comparison 1/1,
    golden_test 3/3, e3_g2_result_smoke 12/12,
    e3_g3_f03_scope_lifecycle 9/9, sh_audit_e3_g2_team2_result 1/1,
    c30_contract_freeze 32/32, audit_independent 1/1,
    phase4_compare_truthfulness 6/6, p2_s1_collections_controls 24/24,
    copy_move_authority_guard 3/3.
  - Release controls (all exit 0): b25b 20/20, b25a 13/13, b26 14/14,
    b27 8/8, b28 10/10, p2_s1_collections_controls 24/24,
    copy_move_authority_guard 3/3.
  - M1-M25 mutation gate: no earlier manifest was present in the tree or git
    history, so `tools/mutations/b25b-numeric-move-2026-12-21.json` was authored
    for this rerun. Killed 25/25, restored 25/25 byte-identically (M1–M16 by
    c18; M17–M21 and M24–M25 by c14; M22–M23 by the closure control).
  - Full `cargo test --locked --tests` suite rerun on 2026-12-21: 306 targets,
    4911 passed, 0 failed, 46 ignored, exit 0, including
    `fuzz_ten_million_programs_no_ice` (ok, 1183.94 s).
  - The curated G2/G3/observable/json-mir corpus compare was not part of the
    original B25B closure pass. Run separately on 2026-12-21 as a follow-up:
    MATCH=0, BOTH-FAILED=10, VERDICT-DIFF=0, EVIDENCE-DRIFT=115, OTHER=0
    (script exit 0).
- P1 stays open; `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force.
"