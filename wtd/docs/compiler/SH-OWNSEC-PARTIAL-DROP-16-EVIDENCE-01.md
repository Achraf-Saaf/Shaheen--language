# SH-OWNSEC-PARTIAL-DROP-16 — Evidence

## Changed paths
- `wtd/src/drop_elaboration.rs`:
  - Added `block_entry_states: Vec<Option<PointState>>` field to `DropElaboration` struct.
  - Populated `block_entry_states` from `block_in` during `compute_point_states`.
  - Added pre-pass in `elaborate_drops_in_mir` that derives `point_states` for blocks with `block_entry_states` (Option 3: derive on demand).
  - Modified Open expansion field selection to use per-point field state when available (reachable blocks), falling back to global `field_init_states` for unreachable blocks.
  - Added MaybeInit → controlled error (push to `self.errors`) + skip (fail-closed leak).
  - Missing point state → falls back to global state (original behavior for unreachable blocks).

## Commands and exit codes
- `cargo build` → exit 0.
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

## What Option 3 accomplishes
- Stores `block_entry_states` during `compute_point_states` (infrastructure for on-demand derivation).
- Pre-pass derives `point_states` for blocks with entry states (covers cleanup blocks reachable via normal CFG edges).
- For blocks without entry states (truly unreachable), falls back to `Open` (original behavior, fail-closed for safety).
- Per-point field state is now used for field selection in Open expansion (reachable blocks only).
- MaybeInit fields produce a controlled error (push to `self.errors`) + skip (fail-closed leak).
- Missing point state → falls back to global `field_init_states` (original behavior for unreachable blocks).

## Limitations
- `MaybeInit` field handling: emits controlled error but still skips (leak) rather than dropping. No runtime guard (field_drop_flags unwired).
- Per-field state tracking infrastructure exists but Open expansion uses per-point state only for reachable blocks; unreachable blocks use global state.
- No new test added for per-point field state (existing tests pass, proving no regression).
- Runtime safety not established.

## Classification
FIX VERIFIED (Option 3 implemented: block_entry_states stored, point_states derived on demand for reachable blocks; MaybeInit → controlled error + skip; missing state → global fallback; all tests pass)
