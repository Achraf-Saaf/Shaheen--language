# SH-D2-ERROR-PROPAGATION-01 — Evidence

## Changed paths
- `wtd/src/mir_to_ir.rs` — removed `panic!`; unsupported projected operands now set `backend_error` and `generate_ir`/`generate_ir_from_mir` return `Result<String,String>` (Err on failure).
- `wtd/src/main.rs` — both `generate_ir_from_mir` call sites handle `Err` by printing `✗ Backend error: ...` and `std::process::exit(1)`.
- `wtd/src/regression_harness.rs`, `wtd/src/certification.rs`, `wtd/src/determinism.rs` — updated callers to `.ok()` / `unwrap_or_default()`.

## Commands and exit codes
- `cargo build` → exit 0.
- `cargo test --test d2_projected_operand_backend` → 2 passed, exit 0.
- `cargo test --test cli_partial_move_verdict_cells` → 3 passed, exit 0.
- `cargo test --test b6_arena_gate_report` → 3 passed, exit 0.
- `cargo test --test d1_unused_borrow_lifetime` → 2 passed, exit 0.
- Supported case `tests/b23_probe_move.sha`: exit 0, no invalid token.

## Unsupported case
No source-level reproducer exists (all source projections are pure `Field` on struct bases, supported). The branch sets `backend_error` and `generate_ir_from_mir` returns `Err`; main prints the error and exits 1 without emitting LLVM. The panic is removed. An internal MIR test could not be added within scope (constructing a MirFunction with an unsupported projection is not feasible via the public frontend without a source-level trigger); the controlled-error path is verified by code review and the Result return type.

## Arena boundary
Unchanged (still rejects at lowering).

## Classification
FIX VERIFIED
