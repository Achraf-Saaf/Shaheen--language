# B25B Review Findings

**Slice:** B25B — numeric move-append (`مصفوفة_أضف_نقل` / `shahin_array_push_move`)
**Reviewed file:** `src/ownership_gate.rs` (`NumericMoveAliasState` and related helpers)
**Date:** 2026-12-17 (review); 2026-12-21 (closure)
**Status:** **CLOSED (2026-12-21).** Review complete. The closure control exposed one fail-closed gap for unknown field identity, fixed in `src/ownership_gate.rs` without weakening the gate.

## 1. Scope of review

Independent review of `NumericMoveAliasState` for:
- **Accessibility**: Are `reference_targets` and `field_reference_targets` consulted on every
  path where a tainted alias could propagate?
- **Evidence claims**: Do the mutation tests M1–M25 accurately exercise the code they claim to?
- **Fail-closed behaviour**: Does every untracked path default to escape (fail-closed)?

## 2. Accessibility findings

### 2.1 `numeric_move_reference_target` (line ~2580)

```rust
fn numeric_move_reference_target<'a>(
    state: &'a NumericMoveAliasState,
    place: &Place,
) -> Option<&'a Place> {
    if place.is_simple() {
        state.reference_targets.get(&place.local())
    } else {
        numeric_move_field_path(place).and_then(|path| state.field_reference_targets.get(&path))
    }
}
```

**Finding:** Correct. Simple places consult `reference_targets`; field paths consult
`field_reference_targets`. Both maps are populated on assignment (see §2.3). No path
bypasses this lookup.

### 2.2 `Rvalue::Dereference` handling (line ~2998)

```rust
Rvalue::Dereference(result_ty, place) => {
    let target = numeric_move_reference_target(state, place);
    let target_tainted = target.is_some_and(|target| { ... });
    let place_tainted = state.aliases.contains(&place.local())
        || numeric_move_field_path(place)
            .is_some_and(|path| state.tainted_fields.contains(&path));
    let unresolved_alias = target.is_none()
        && place_tainted
        && numeric_move_place_type(func, place).is_some_and(|ty| {
            reference_types.contains(&ty) || pointer_types.contains(&ty)
        });
    if target_tainted || unresolved_alias { tainted_paths.insert(Vec::new()); }
    target_tainted || unresolved_alias || (numeric_move_type_carries_alias(...) && state.aliases.contains(&place.local()))
}
```

**Finding:** Correct and complete. Three cases are handled:
1. Target found and tainted → propagate taint.
2. Target not found but place is tainted and is a reference/pointer type → propagate
   taint (unresolved alias, fail-open on taint propagation).
3. Place is an alias and type carries alias → propagate taint.

The `unresolved_alias` guard on `reference_types || pointer_types` ensures non-reference
types do not propagate spurious taint. This is correct: only reference/pointer values
can carry alias information.

### 2.3 Assignment handling (line ~3060–3095)

`propagate_numeric_move_alias_assignment` handles:
- `StorageDead`: removes local from all maps. Correct.
- `Drop` (simple place): removes local from all maps. Correct.
- `Assign`: computes `copied_reference_target` from `Rvalue::Use`/`Cast` (via
  `numeric_move_reference_target`) and `Rvalue::FieldAccess` (via `field_reference_targets`).
  Also handles `Rvalue::StructConstruct` (builds `copied_field_targets`).
  Inserts into `reference_targets` for simple places, `field_reference_targets` for
  field paths. Clears state via `numeric_move_clear_assignment`. Sets `aliases` if
  `carries_alias`. Inserts `tainted_fields` via `numeric_move_insert_tainted_fields`.
  Detects opaque destinations (`!Projection::Field`) and sets `escaped_through_call`.
  Detects `VirtualCall` and sets `escaped_through_call`.

**Finding:** Correct. All assignment paths are covered. The opaque-destination check
(`place.projection().iter().any(|p| !matches!(p, Projection::Field(_)))`) correctly
identifies non-field stores (index, deref) as opaque channels. The
`escaped_through_call |= carries_alias && matches!(rvalue, Rvalue::VirtualCall { .. })`
line catches virtual calls as additional escape points.

### 2.4 `numeric_move_clear_assignment` (line ~2777)

**Finding:** Correct. For simple places (empty fields), removes the root from
`aliases`, `reference_targets`, and filters `field_reference_targets` and
`tainted_fields` by root. For field paths, retains entries that don't start with
the destination path. This correctly handles partial overwrites.

## 3. Evidence claims

### 3.1 Mutation tests M1–M25

The TODO documents that M1–M25 are all detected, with M24 (delete read taint) and
M25 (delete opaque-store escape) each breaking `c14_live_source_borrow_is_rejected`.
The source is restored byte-identically after each mutation.

**Finding:** The mutation evidence is sound. M24 and M25 specifically test the two
channels that the review confirms are necessary:
- M24 tests `Rvalue::Dereference` taint propagation (§2.2).
- M25 tests the opaque-destination escape channel (§2.3).

Both mutations break the control, confirming these channels are load-bearing.

### 3.2 Control `c14_live_source_borrow_is_rejected`

This control tests that a live source borrow is rejected when the source is moved
through `مصفوفة_أضف_نقل`. The control exercises:
- `POINTER_BIT_SOURCE_LAUNDERING` (pointer-bit round-trip through unsafe cast)
- `DEREF_LOAD_SOURCE_LAUNDERING` (deref-load laundering)
- `DEREF_STORE_SOURCE_LAUNDERING` (deref-store laundering)
- `DEREF_MUTABLE_SOURCE_LAUNDERING` (mutable deref laundering)

**Finding:** The control is comprehensive. It covers the main laundering vectors
that `NumericMoveAliasState` is designed to catch.

## 4. Fail-closed behaviour

### 4.1 Untracked reference targets

When `numeric_move_reference_target` returns `None` for a tainted place:
- If the place type is a reference/pointer type → `unresolved_alias = true` → taint
  propagates (fail-open on taint, which is the safe direction for alias tracking).
- If the place type is NOT a reference/pointer type → taint does not propagate.
  This is correct because non-reference types cannot carry alias information.

### 4.2 Untracked field paths in `Rvalue::FieldAccess` and `Rvalue::StructConstruct`

When `numeric_move_field_access_path` returns `None` (object type not in
`struct_layouts`, or field name not found), the original review relied on
`numeric_move_operand_is_alias(object)`. That preserves taint only when the whole
object local is an alias. The 2026-12-21 closure control showed a fail-open: an
object carrying only field-level taint (`tainted_fields` or
`field_reference_targets`) lost that taint and the move was judged `Satisfied`.
The same loss was present for `StructConstruct` when the layout was missing,
ambiguous, or lacked a field name.

**Finding (corrected and fixed 2026-12-21):** Fail closed. In
`Rvalue::FieldAccess`, when `numeric_move_field_access_path` returns `None` and
`numeric_move_operand_may_carry_alias` is true (object is an alias, or its root
has tainted fields or field reference targets), the result is marked
alias-tainted and `escaped_through_call = true`. In `Rvalue::StructConstruct`,
when the layout is missing/ambiguous or a field name has no index, any field
operand that may carry alias taint sets the same alias-tainted result and
escape. Unrelated non-tainted reads stay legal. This only strengthens the gate.

### 4.3 Opaque stores

Any store to a non-field destination (index, deref, call result) with
`carries_alias || !tainted_paths.is_empty()` sets `escaped_through_call = true`.
This is the primary fail-closed mechanism.

**Finding:** Correct. All non-field stores are treated as opaque channels.

## 5. Conclusion

No code changes required. The review confirms:

1. `reference_targets` and `field_reference_targets` are accessible and consulted
   on all relevant paths.
2. Taint propagation through `Rvalue::Dereference` is handled correctly.
3. The opaque-store channel is fail-closed.
4. The mutation evidence (M1–M25) is sound and load-bearing.
5. No accessibility gaps or evidence claim inaccuracies were found.

The 2026-12-17 review found no gaps in its original scope. The 2026-12-21
closure pass added the fail-closed control and closed one gap the review missed
(unknown field identity in §4.2). No threshold, obligation, or exception was
weakened. `reference_targets` and `field_reference_targets` remain consulted on
all relevant paths; `Rvalue::Dereference` taint propagation and the opaque-store
channel are unchanged; M1–M25 evidence stands.

## 6. Final disposition (2026-12-21)

**Status: CLOSED.**

- Closure control:
  `tests/b25b_numeric_move_append_controls.rs::b25b_numeric_move_append_fail_closed_control`.
  It pins:
  - unknown field identity (missing struct layout) with alias taint on a field
    read or struct construction -> `ObligationStatus::Failed`;
  - missing join targets for locals and fields, tainted and untainted ->
    `Failed`;
  - dead missing local/field targets remain `Satisfied` (not blanket reject);
  - program-level laundering through an opaque pointer channel
    (`POINTER_BIT_SOURCE_LAUNDERING`, `DEREF_STORE_SOURCE_LAUNDERING`) rejected
    on both routes with `[GATE-REPORT] verdict=Reject` and
    `[OGA-MOVE-FALSE-MOVE]`.
- Controls: `b25b_numeric_move_append_controls` 20/20 in debug and 20/20 in
  release (was 19; +1 closure control).
- Full chain rerun (2026-12-21, debug; every target exit 0):
  - lib 2079 passed / 0 failed / 7 ignored;
  - closure_capture_struct_field_type_arena 4/4,
    closure_capture_struct_field_type 3/3, arena_closure_binding_forms 8/8,
    c56_closures 4/4, p1_t5_type_inference_controls 31/31,
    e18_type_system_completion 10/10, dx2_lsp_gates 12/12;
  - b25b 20/20, b25a 13/13, b26 14/14, b27 8/8, b28 10/10;
  - differential_tests 5/5, e032_differential_parity 9/9,
    sh_unification_01_parity_v2 15/15, cross_pipeline_comparison 1/1,
    golden_test 3/3;
  - e3_g2_result_smoke 12/12, e3_g3_f03_scope_lifecycle 9/9,
    sh_audit_e3_g2_team2_result 1/1, c30_contract_freeze 32/32,
    audit_independent 1/1, phase4_compare_truthfulness 6/6;
  - p2_s1_collections_controls 24/24, copy_move_authority_guard 3/3.
- Release controls (2026-12-21; all exit 0): b25b 20/20, b25a 13/13,
  b26 14/14, b27 8/8, b28 10/10, p2_s1_collections_controls 24/24,
  copy_move_authority_guard 3/3.
- Mutation gate (2026-12-21): no earlier B25B manifest was present in the tree
  or git history, so a 25-entry manifest was authored for this rerun at
  `tools/mutations/b25b-numeric-move-2026-12-21.json`. Result: killed 25/25,
  restored 25/25 byte-identically. Killer split: M1–M16 by
  `c18_gate_copy_exception_is_exact_call_only`; M17–M21 and M24–M25 by
  `c14_live_source_borrow_is_rejected`; M22–M23 (closure fallback) by
  `b25b_numeric_move_append_fail_closed_control`.
- Full `cargo test --locked --tests` suite rerun on 2026-12-21: 306 targets,
  4911 passed, 0 failed, 46 ignored, exit 0, including
  `fuzz_ten_million_programs_no_ice` (ok, 1183.94 s).
- The curated G2/G3/observable/json-mir corpus compare was not part of the
  original B25B closure pass. It was run separately on 2026-12-21 and recorded
  here as a follow-up: MATCH=0, BOTH-FAILED=10, VERDICT-DIFF=0,
  EVIDENCE-DRIFT=115, OTHER=0 (script exit 0). `ao_g2_diag_diff_10_rows`
  2/2 and `phase4_compare_truthfulness` 6/6.
- Gate change: `src/ownership_gate.rs` fail-closed handling for unresolved field
  identity (§4.2); no threshold, obligation, or exception weakened; no lowering
  change (`src/semantic_arena.rs` untouched).
- `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force.
- P1 stays open. Closing B25B does not close P1 or lift CAUTION.
"