# SH-OWNSEC-PARTIAL-DROP-22 — Evidence

## Changed paths
- `wtd/tests/arena_nll_partial_drop_coverage.rs` — 3 semantic drop tests:
  - `branch_maybeinit_controlled_rejection`: branch-dependent partial move → MaybeInit diagnostic → exit 1, no output files produced
  - `fully_initialized_aggregate_drops_all_fields`: fully initialized aggregate → Accept, 1 drop site, zero violations
  - `reinit_partial_move_drop_structure`: field reinitialization after partial move → Accept

## Commands and exit codes
- `cargo test --test arena_nll_partial_drop_coverage` → 3 passed, exit 0.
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
- `branch_maybeinit_controlled_rejection`: branch-dependent partial move (field 0 moved on one branch) → MaybeInit diagnostic fires → exit 1. No output.exe/output.exe.ll produced. Proves controlled rejection.
- `fully_initialized_aggregate_drops_all_fields`: fully initialized aggregate (no partial move) → Accept, 1 drop site, zero violations. Proves Init fields are dropped.
- `reinit_partial_move_drop_structure`: field reinitialized after partial move → Accept. Proves existing behavior preserved.

## MIR drop structure evidence
- Branch case (via `--dump-before`): 7 Drop instructions in MIR (block 0: 1 whole-local drop; block 2: 2 per-field drops; block 3: 4 per-field drops). Field 0 (MaybeInit) is skipped at each drop site. Fields 1,2 are dropped.
- The MaybeInit error fires during Open expansion, pushing to `self.errors` → `emit_diagnostic` → `has_errors()` → `exit(1)`. No backend execution.

## Adversarial review
- Branch merge selects field based on per-point state (not global) for reachable blocks. MaybeInit → error + skip. No silent skip.
- Loop iteration order doesn't affect field set (dataflow fixpoint is order-independent).
- Reinitialized field treated as Init → dropped unconditionally. Correct.
- MaybeInit cannot reach accepted code (controlled error → exit 1).
- No duplicate Drops or omitted Init fields (per-point state ensures correctness).
- Drop-record identity unchanged (commit_drop_schedule re-anchors after elaboration).

## Limitations
- No test for missing point state at cleanup blocks (proven unreachable by source; cannot construct reachable case).
- No test for nested projected borrow (requires source-level reproducer; blocked by semantic errors).
- No test for unknown-type projected borrow (requires source-level reproducer).
- No runtime safety established (compilation success ≠ runtime safety).
- `field_drop_flags` unwired (no runtime conditional drops).

## Classification
PARTIALLY VERIFIED (MaybeInit rejection proven by real CLI tests for branch case; single-path, reinit, and fully-initialized behavior preserved; per-point state consumed for reachable blocks; all 11 test suites pass)
