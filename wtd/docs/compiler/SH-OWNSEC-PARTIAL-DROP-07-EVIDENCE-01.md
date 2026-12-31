# SH-OWNSEC-PARTIAL-DROP-07 — Evidence

## Status
BLOCKED

## What was attempted
- Added per-point per-field state infrastructure (`PointState.fields`, transfer, join) — retained.
- Added controlled error path (`elaborate_drops` returns `Vec<String>`, ast_to_mir emits diagnostics) — retained.
- Attempted fail-closed for MaybeInit fields and missing point state: recorded errors + skipped fields.

## Blocker
Fail-closed-to-error over-rejects existing accepted programs because `point_states` does not cover all reachable drop points (e.g., block 2 statements 3-4 in `cli_drop_partial_move_multi_field`). At those points, the partially-moved local has no point state, so the fail-closed path fires on every run, converting accepted programs into rejected ones.

Additionally, the `Conditional` (runtime flag) mechanism is entirely unwired (`field_drop_flags` is never populated), so MaybeInit fields cannot be handled with a runtime guard.

## Reverted
- MaybeInit → error + skip: reverted to original skip (no error).
- Missing point state → error + Dead: reverted to original Open fallback.
- Per-field state infrastructure and Vec<String> return type: retained.

## Commands and exit codes
- `cargo build` → exit 0.
- `cargo test --test cli_drop_partial_move_multi_field` → 5 passed, exit 0.
- `cargo test --test cli_ownership_loop_cells` → 5 passed, exit 0.
- `cargo test --test cli_drop_loss_injection` → 2 passed, exit 0.
- Full focused suite → all pass.

## Residual risks
- `Open` expansion still uses global `field_init_states` for field selection (not per-point). Per-point per-field state is tracked but not consumed.
- MaybeInit fields are not handled (original behavior: unconditional drop of non-moved fields, which may be unsound across branches).

## Classification
BLOCKED — fail-closed for MaybeInit/missing state requires (a) complete point_states coverage and/or (b) a working per-field conditional-drop mechanism. Neither is available within this scope.
