# SH-D2-DETERMINISM-ERROR-FIX-01 — Evidence

## Changed paths
- `wtd/src/determinism.rs` — on backend error, `llvm_ir_hash` is no longer computed from empty string (`String::new()`); `llvm_ir_error` retained; `assert_reports_equal` panics if either report has an error.
- `wtd/src/bin/xtask.rs` — determinism audit checks `llvm_ir_error` first; prints backend error and sets `all_ok=false` without reporting a hash; skips cross-invocation comparison on failure.

## Commands and exit codes
- `cargo build` → exit 0.
- `cargo test --test d2_projected_operand_backend` → 2 passed, exit 0.
- `cargo test --test cli_partial_move_verdict_cells` → 3 passed, exit 0.
- `cargo test --test b6_arena_gate_report` → 3 passed, exit 0.
- `cargo test --test d1_unused_borrow_lifetime` → 2 passed, exit 0.
- Supported case `tests/b23_probe_move.sha` → exit 0.

## Arena boundary
Unchanged.

## Classification
FIX VERIFIED
