# SH-OWNSEC-BORROW-PROVENANCE-02 — Evidence

## Changed paths
- `wtd/src/semantic_arena.rs` — relaxed guard in `visit_reference_expression` to record `BorrowFact` for projected borrows (`&x.f`) where `x` is a bound identifier, mirroring Path B. Type resolution reused (`node_types`/`intern_type`); fail-closed if type unknown.

## Commands and exit codes
- `cargo build` → exit 0.
- `cargo test --test arena_projected_borrow_provenance` → 1 passed, exit 0.
- `cargo test --test arena_nll_borrow_conflict` → 2 passed, exit 0.
- `cargo test --test d2_projected_operand_backend` → 2 passed, exit 0.
- `cargo test --test cli_partial_move_verdict_cells` → 3 passed, exit 0.
- `cargo test --test b6_arena_gate_report` → 3 passed, exit 0.
- `cargo test --test d1_unused_borrow_lifetime` → 2 passed, exit 0.

## Behavioral evidence
- `tests/b23_probe_field_borrow.sha` on arena with `--dump-gate-report`: gate verdict changed from Reject (OGA-BORROW Unavailable) to Accept (OGA-BORROW Satisfied). NLL validation passes.

## Classification
FIX VERIFIED
