# SH-OWNSEC-PARTIAL-DROP-18 — Evidence

## Changed paths
- `wtd/tests/arena_nll_partial_drop_coverage.rs` — added 4 regression tests:
  - `maybeinit_branch_causes_controlled_failure`: branch-dependent partial move → MaybeInit diagnostic → exit 1
  - `loop_partial_move_causes_controlled_failure`: loop-dependent partial move → MaybeInit diagnostic → exit 1
  - `reinit_partial_move_still_accepts`: field reinitialization after partial move → Accept
  - `fully_initialized_aggregate_drops_all_fields`: fully initialized aggregate → Accept, 1 drop site, zero violations

## Commands and exit codes
- `cargo test --test arena_nll_partial_drop_coverage` → 4 passed, exit 0.
- `cargo test --test cli_drop_partial_move_multi_field` → 5 passed, exit 0.
- `cargo test --test cli_ownership_loop_cells` → 5 passed, exit 0.
- `cargo test --test cli_drop_loss_injection` → 2 passed, exit 0.
- `cargo test --test b6_arena_gate_report` → 3 passed, exit 0.
- `cargo test --test d1_unused_borrow_lifetime` → 2 passed, exit 0.
- `cargo test --test arena_nll_borrow_conflict` → 2 passed, exit 0.
- `cargo test --test arena_projected_borrow_provenance` → 1 passed, exit 0.
- `cargo test --test arena_projected_borrow_boundary` → 2 passed, exit 0.
- `cargo test --test d2_projected_operand_backend` → 2 passed, exit 0.
- `cargo test --test arena_nll_original_mir_immutability` → 2 passed, exit 0.

## Test evidence
- `maybeinit_branch_causes_controlled_failure`: branch-dependent partial move (field 0 moved on one branch) → MaybeInit diagnostic fires → exit 1. Proves controlled rejection.
- `loop_partial_move_causes_controlled_failure`: loop-dependent partial move → MaybeInit diagnostic fires → exit 1. Proves controlled rejection.
- `reinit_partial_move_still_accepts`: field reinitialized after partial move → Accept. Proves existing behavior preserved.
- `fully_initialized_aggregate_drops_all_fields`: fully initialized aggregate (no partial move) → Accept, 1 drop site, zero violations. Proves Init fields are dropped.

## CFG/state coverage
- Branch-dependent partial move: MaybeInit arises at shared drop point → diagnostic fires → exit 1.
- Loop-dependent partial move: MaybeInit arises at loop exit drop point → diagnostic fires → exit 1.
- Reinit: field reinitialized → Accept.
- Fully initialized: all fields dropped (1 whole-struct drop site).

## Limitations
- No test for missing point state at cleanup blocks (requires instrumentation).
- No test for nested projected borrow.
- No test for unknown-type projected borrow.
- No runtime safety established.

## Classification
FIX VERIFIED (MaybeInit rejection proven by real CLI tests for both branch and loop cases; single-path, reinit, and fully-initialized behavior preserved; all 11 test suites pass)
