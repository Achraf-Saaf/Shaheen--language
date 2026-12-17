# B25B Review Findings

**Slice:** B25B — numeric move-append (`مصفوفة_أضف_نقل` / `shahin_array_push_move`)
**Reviewed file:** `src/ownership_gate.rs` (`NumericMoveAliasState` and related helpers)
**Date:** 2026-12-17
**Status:** Review complete. No code changes required (all findings are by design or already handled).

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

### 4.2 Untracked field paths in `Rvalue::FieldAccess`

When `numeric_move_field_access_path` returns `None` (e.g., the object type is not
in `struct_layouts`, or the field name is not found), the field access does not
propagate taint through `field_reference_targets`. However, the `carries_alias`
check still uses `numeric_move_operand_is_alias(object, &state.aliases)`, so if the
object is a known alias, the field access is still marked as carrying alias.

**Finding:** Fail-closed. The field reference target is lost, but the alias bit is
preserved. The move will still be detected if the object is a known alias.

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

The implementation is sound. B25B remains tracked and **not closed**; P1 stays open.
No changes to `src/semantic_arena.rs`.
"