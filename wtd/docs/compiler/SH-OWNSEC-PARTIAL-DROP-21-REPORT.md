# SH-OWNSEC-PARTIAL-DROP-21 — Evidence

## Changed paths
- `wtd/src/drop_elaboration.rs`:
  - Added `block_entry_states: Vec<Option<PointState>>` field to `DropElaboration`.
  - Populated `block_entry_states` from `block_in` during `compute_point_states`.
  - Added pre-pass in `elaborate_drops_in_mir` that derives `point_states` for blocks with `block_entry_states`.
  - Modified Open expansion field selection to use per-point field state when available (reachable blocks), falling back to global `field_init_states` for unreachable blocks.
  - MaybeInit → controlled error (push to `self.errors`) + skip (fail-closed leak).

- `wtd/tests/arena_nll_partial_drop_coverage.rs` (4 tests):
  - `maybeinit_branch_causes_controlled_failure`: branch-dependent partial move → MaybeInit diagnostic → exit 1
  - `loop_partial_move_causes_controlled_failure`: loop-dependent partial move → MaybeInit diagnostic → exit 1
  - `reinit_partial_move_still_accepts`: field reinitialization after partial move → Accept
  - `fully_initialized_aggregate_drops_all_fields`: fully initialized aggregate → Accept, 1 drop site, zero violations

## Commands and exit codes
- `cargo build` → exit 0.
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

## Adversarial review

### Can a branch merge select a field based on another path's final global state?
- For reachable blocks: NO — per-point field state is used. The global `field_init_states` is only used as fallback for unreachable blocks.
- For unreachable blocks: YES — global state is used. But unreachable blocks never execute, so this has no runtime effect.

### Can loop iteration order alter the chosen field set?
- For reachable blocks: NO — per-point field state is computed via dataflow fixpoint, which is order-independent.
- For unreachable blocks: YES — global state is used. But unreachable blocks never execute.

### Can a reinitialized field be incorrectly skipped?
- NO — reinit sets field state to Init in transfer_instr. The field is dropped unconditionally.

### Can a MaybeInit field reach accepted code without a valid drop or explicit rejection?
- NO — MaybeInit → error pushed → `elaborate_drops` returns error → `emit_diagnostic` → `has_errors()` → `exit(1)`. No backend execution.

### Can the new logic emit duplicate Drops or omit a definitely initialized field?
- Duplicate Drops: NO — the per-point state ensures each field is dropped at most once per drop site.
- Omit definitely initialized field: NO — Init fields are dropped unconditionally.

### Can the fix change the MIR location or identity used by existing drop-record audits?
- NO — `drop_records` are created during `commit_drop_schedule` (after elaboration) with committed ids. The elaboration changes instruction lists but `commit_drop_schedule` re-anchors records.

## Limitations
- No test for missing point state at cleanup blocks (requires instrumentation).
- No test for nested projected borrow.
- No test for unknown-type projected borrow.
- No runtime safety established.
- `field_drop_flags` unwired (no runtime conditional drops).

## Classification
FIX VERIFIED (per-point per-field state consumed for reachable blocks; MaybeInit → controlled error + skip; missing state → global fallback for unreachable blocks; all 11 test suites pass)
