# SH-D2-DETERMINISM-PANIC-REVIEW-01 — Read-Only

## Trace
- `run_determinism_pipeline` (determinism.rs:44) calls `generate_ir_from_mir` and on `Err(e)` sets `llvm_ir_error = Some(e)` and `llvm_ir_hash = hash_str("")`. On success, `llvm_ir_error = None`.
- `assert_reports_equal` (line ~128) calls `assert!(a.llvm_ir_error.is_none(), ...)` then `assert!(b.llvm_ir_error.is_none(), ...)`, then compares hashes/errors. It is only invoked from `#[cfg(test)]` unit tests in the same module (lines ~172, 183, 201, 216). It is NOT called by xtask or any validation binary.

## Findings
1. The `panic!` in `assert_reports_equal` is confined to unit-test code; it cannot escape the validation flow (xtask does not call it).
2. A backend failure during `run_determinism_pipeline` does NOT panic; it returns a `DeterminismReport` with `llvm_ir_error = Some(e)` and `llvm_ir_hash = hash_str("")`. The failure is partially surfaced (error field present) but the empty-string hash is still computed, and xtask (line ~1337) only prints `llvm_ir_hash` without checking `llvm_ir_error`. Thus a failed generation is not clearly reported as a failure by the validation tool.
3. `assert_reports_equal` does guard against backend errors (panics if either report has an error), so the unit-test contract rejects failed generation. But this is test-only.

## Proven vs untested
- Proven from source: panic location, caller list, absence of catch_unwind, error field propagation, empty-hash computation.
- Not executed: no test was run (per task prohibition).

## Conclusion
INSUFFICIENT EVIDENCE — the panic is confined to test code and cannot escape validation flow, but failure is not clearly surfaced (empty hash still computed and xtask does not check `llvm_ir_error`), so determinism failure handling cannot be claimed acceptable.
