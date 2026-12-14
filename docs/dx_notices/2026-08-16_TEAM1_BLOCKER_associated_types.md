# [TEAM-1 BLOCKER] associated_types break after Constraint refactor

- Date: 2026-08-16
- Severity: BUILD-BLOCKING
- Owner: Team 1 / type_inference + associated_types
- DX impact: DX-5 verification blocked at full-crate integration
- Status: OPEN (Team-1 workstream frozen per lead decision; build remains blocked until reconciled)
- Tracked-by: DX stream (this file is the single source of truth for this blocker)

## Observed

- `Constraint` was renamed to `TypeConstraint` in `src/type_inference/error.rs:19`
- `Constraint::TraitBound` was removed; remaining variants are `Equality` / `Trait`
- `src/associated_types/bounds.rs:8` still imports `Constraint`
- `src/associated_types/bounds.rs:129` still constructs:
  ```rust
  Constraint::TraitBound { type_var, trait_name }
  ```

## Current result

- Full crate build fails.
- DX-5 itself passes 17/17 and its source changes are isolated.
- DX team did not modify Team-1 files.

## Required

- Reconcile `associated_types` with the new `type_inference` constraint model.
- Restore a clean full-crate build.
- Re-run the affected Team-1 invariants/tests.
- Remove the stray `DEBUG_SHL eprintln!` from `convert.rs` if it is confirmed as temporary debug code.

## DX-5 status note

DX-5 remains functionally GREEN; integration gate is BLOCKED by Team-1.

## Design direction (lead-mandated, do not merely "make the build pass")

Do not restore `TraitBound` just to pass compilation — follow the new model end to end:

```
Constraint
   ↓
TypeConstraint
   ↓
TypeVarKind
   +
ConstraintOrigin
   ↓
associated_types
```

Reintroducing `TraitBound` as a variant may hide a deeper design flaw in the refactor.
