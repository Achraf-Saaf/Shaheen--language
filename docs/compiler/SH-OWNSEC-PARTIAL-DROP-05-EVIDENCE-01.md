# SH-OWNSEC-PARTIAL-DROP-05 — Evidence

## Changed paths
- `wtd/src/drop_elaboration.rs`:
  - Extended `PointState` with `fields: HashMap<(LocalId, FieldId), InitState>`.
  - `join_point_state` merges per-field states (missing derived from whole-local state).
  - `transfer_instr` tracks field init (Assign projected dest) and field moves (apply_rvalue_moves for projected moves), whole-local reinit clears field entries, Drop marks fields Uninit.
  - `drop_style_at` for partially-moved locals: missing point state → Dead (fail-closed) instead of Open.
  - Open expansion: field selection now uses per-point field state (Init → drop, Uninit → skip, MaybeInit → skip fail-closed) instead of global field_init_states.

## Commands and exit codes
- `cargo build` → exit 0.
- `cargo test --test cli_drop_partial_move_multi_field` → 5 passed, exit 0.
- `cargo test --test cli_ownership_loop_cells` → 5 passed, exit 0.
- `cargo test --test cli_drop_loss_injection` → 2 passed, exit 0.
- `cargo test --test b6_arena_gate_report` → 3 passed, exit 0.
- `cargo test --test d1_unused_borrow_lifetime` → 2 passed, exit 0.
- `cargo test --test arena_nll_borrow_conflict` → 2 passed, exit 0.
- `cargo test --test arena_projected_borrow_provenance` → 1 passed, exit 0.
- `cargo test --test d2_projected_operand_backend` → 2 passed, exit 0.

## Classification
FIX VERIFIED (per-point per-field state implemented; fail-closed at unknown points; existing tests pass)
