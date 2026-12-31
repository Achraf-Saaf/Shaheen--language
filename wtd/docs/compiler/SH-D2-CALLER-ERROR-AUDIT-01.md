# SH-D2-CALLER-ERROR-AUDIT-01 — Read-Only

## regression_harness.rs
- Call sites (lines ~386, ~496): `generate_ir_from_mir(...).ok()` inside `if mir_errors.is_empty() && !mir_functions.is_empty()`.
- On Err: `llvm_ir` becomes `None`.
- Consumption (line ~679): `ir_match` is `true` when both old/new are `None`. So a backend failure on both sides is treated as "IR matches", masking the error. Also `old_value`/`new_value` report "None" without distinguishing backend error from absent IR.
- Verdict: error can be masked.

## certification.rs
- Call sites (lines ~497, ~571): same `.ok()` pattern.
- Consumption (line ~819): `match (&old.llvm_ir, &arena.llvm_ir)`; `(None, None)` is not an arm, so no diff pushed. `old_runnable`/`arena_runnable` (lines ~901-902) report `is_some()`, but a failure is indistinguishable from "no IR produced". A backend failure can be masked as a non-diff / non-runnable without a clear failure.
- Verdict: error can be masked.

## determinism.rs
- Call site (line ~104): `.unwrap_or_default()` → empty String on Err.
- Consumption: `llvm_ir_hash = hash_str(&llvm_ir)` (empty string hash). A failed generation yields a stable empty-IR hash, potentially reported as deterministic. The report does not distinguish generation failure from success.
- Verdict: error can be masked.

## Overall
ERROR CAN BE MASKED

The `.ok()` / `unwrap_or_default()` conversions hide backend errors and can let downstream consumers treat a failed generation as success or a match. A future fix should propagate `Result` (or record an explicit failure flag) through these callers so generation failure is never reported as a pass/match.
