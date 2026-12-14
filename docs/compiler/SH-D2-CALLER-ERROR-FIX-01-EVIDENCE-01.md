# SH-D2-CALLER-ERROR-FIX-01 — Evidence

## Changed paths
- `wtd/src/regression_harness.rs` — replaced `.ok()` with explicit `match` on `generate_ir_from_mir`; added `llvm_ir_error: Option<String>` to `PipelineSnapshot`; IR comparison returns false if either side has a backend error.
- `wtd/src/certification.rs` — replaced `.ok()` with explicit match; added `llvm_ir_error` to both pipeline output structs; `compare_llvm` returns non-matching StageResult on backend error.
- `wtd/src/determinism.rs` — replaced `unwrap_or_default()` with explicit match; added `llvm_ir_error: Option<String>` to `DeterminismReport`; `assert_reports_equal` panics if either report has a backend error.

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
