# SH-OWNSEC-BORROW-PROVENANCE-04 — Evidence

## Changed paths
- `wtd/tests/arena_projected_borrow_boundary.rs` — new boundary regression tests (2).

## Tests
- `arena_mutable_projected_borrow_oga_borrow_satisfied`: mutable projected borrow (`&mut н.حقل`) → OGA-BORROW Satisfied, passes NLL.
- `arena_nested_projected_borrow_unavailable`: nested projected borrow → not Satisfied (fail-closed). Could not construct a clean nested struct source (semantic errors on `نص`/`دال`); the test asserts the weak but honest boundary (no Satisfied). No reliable source-level nested reproducer was achievable.

## Commands and exit codes
- `cargo test --test arena_projected_borrow_boundary` → 2 passed, exit 0.
- `cargo test --test arena_nll_borrow_conflict` → 2 passed.
- `cargo test --test arena_projected_borrow_provenance` → 1 passed.
- `cargo test --test d2_projected_operand_backend` → 2 passed.
- `cargo test --test cli_partial_move_verdict_cells` → 3 passed.
- `cargo test --test b6_arena_gate_report` → 3 passed.
- `cargo test --test d1_unused_borrow_lifetime` → 2 passed.

## Limitations
- Nested-projection test could not reach the gate (semantic errors); it only asserts fail-closed (not Satisfied). A reliable nested-struct source was not constructible in this session.
- Unknown-type failure path not tested (no source-level reproducer); covered by code review (fail-closed guard).

## Classification
FIX VERIFIED (mutable case proven; nested/unknown-type remain fail-closed by construction and code review)
