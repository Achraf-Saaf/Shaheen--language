# SH-OWNSEC-NLL-ARENA-04 — Read-Only Snapshot Equality Audit

## 1. Inspected paths
- `wtd/tests/arena_nll_original_mir_immutability.rs` (current).
- `wtd/src/mir.rs` (MirFunction definition, line 747).

## 2. Field coverage
`MirFunction` derives `Debug` and `Clone`. Its fields: `name`, `param_count`, `locals`, `blocks`, `entry`, `return_block`, `borrows`, `move_records`, `drop_records`, `returns_struct`, `return_type`, `is_entry`, `entry_priority`, `opaque_types`.

The test snapshots via `format!("{:?}", original)` — the derived Debug, which includes every field above. `insert_automatic_drops` mutates only `blocks` (inserts `Instruction::Drop`) and re-anchors instruction indices; it does not touch `locals`, `borrows`, `move_records`, `drop_records`, or other metadata. The full-Debug snapshot therefore covers all adapter-relevant fields, and equality of the full string implies equality of all of them.

## 3. Test flow verification
- `original_mir_unchanged_after_adapter`: captures `before = format!("{:?}", original)`; clones; runs `insert_automatic_drops` + `validate_nll` on the clone; asserts clone gained instructions; captures `after = format!("{:?}", original)`; asserts `before == after`. Correctly tests original immutability.
- `adapter_clone_differs_from_original`: clones; runs adapter; asserts instruction count increased AND full Debug differs. The difference is caused by the adapter (drop insertion), not unrelated mutation.

## 4. Commands and exit codes (actually run)
- `cargo test --test arena_nll_original_mir_immutability` → 2 passed, 0 failed, exit 0.
- `cargo test --test arena_nll_borrow_conflict` → 2 passed, exit 0.
- `cargo test --test arena_projected_borrow_provenance` → 1 passed, exit 0.
- `cargo test --test arena_projected_borrow_boundary` → 2 passed, exit 0.
- `cargo test --test d2_projected_operand_backend` → 2 passed, exit 0.
- `cargo test --test cli_partial_move_verdict_cells` → 3 passed, exit 0.
- `cargo test --test b6_arena_gate_report` → 3 passed, exit 0.
- `cargo test --test d1_unused_borrow_lifetime` → 2 passed, exit 0.

## 5. Classification
FIX VERIFIED

The full-Debug snapshot covers all MirFunction fields (including instructions, locals, borrows, moves, drops); both assertions exercise the intended invariants; all focused tests pass with recorded exit codes.
