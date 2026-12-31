# SH-D2-PANIC-REVIEW-01 — Read-Only Review

## 1. Location of the panic
- File: `wtd/src/mir_to_ir.rs`
- Function: `operand_to_string` (method on `MirToIr`), inside the `Operand::Copy(_, place) | Operand::Move(_, place)` arm.
- Trigger: `place.projection()` is non-empty, but either not all `Projection::Field`, or `emit_field_address(place)` returns `None` (base local's Shahin type not a struct / field index unresolvable).
- Exact lines: ~7425–7445.

## 2. Caller chain (MIR generation → backend)
- `main.rs` calls `generate_ir_from_mir(...)` (lines ~1951, ~2586) during the LLVM/backend phase, after semantic analysis, MIR construction (ast_to_mir or arena_to_mir), and ownership-gate evaluation.
- `generate_ir_from_mir` constructs `MirToIr` and calls `converter.generate_ir(functions)`, which iterates functions/blocks and calls `operand_to_string` for `Copy`/`Move` operands (including return values and sret paths).
- `operand_to_string` is the only site that panics for projected operands.

## 3. Existing controlled-error mechanism in backend?
- None. `MirToIr` has no `errors` field. `generate_ir_from_mir` returns `String` (not `Result`). `operand_to_string` returns `String`. There is no diagnostic channel from mir_to_ir to main. The only error signaling available in this module is `panic!` (and `std::process::exit`, not used here).
- Therefore, currently there is NO controlled compilation-error path; the panic escapes.

## 4. Can unsupported projections reach this branch from current MIR sources?
- Projected operands (Copy/Move with a non-empty place projection) reaching mir_to_ir originate only from `ast_to_mir::lower_consuming_expression` for projected moves (fact-gated `Operand::Move(field_ty, Place{base, [Field]})`), typically as a function return value. These are the supported `Field`-on-struct case and resolve successfully.
- All other projected places in MIR (field stores, deref stores) are destinations handled by `generate_field_store_ir` / the deref branch, not operands, and do not call this panic.
- Arena path never produces projected-move operands (rejected earlier at `arena_to_mir::consuming_transfer`).
- MIR optimizer does not introduce new projected operands (no `Projection::Field` construction in mir_optimize for operands).
- Conclusion (from source trace): the panic branch is effectively defensive/unreachable from current source-level MIR; it guards against MIR with unresolvable types or non-Field projections, which the current frontend does not emit. This is proven from source inspection, not from an executed test.

## 5. Does the compiler handle the panic?
- No. There is no `catch_unwind` in `main.rs` around `generate_ir_from_mir`. The panic propagates, prints a backtrace, and terminates the process with exit code 101. It is NOT converted to a diagnostic. Classification: `PANIC CAN ESCAPE`.

## 6. Can behavior become a controlled error within a limited change?
- Yes, without changing ownership/move/drop/projection semantics: change `generate_ir_from_mir` to return `Result<String, String>` (or add an error out-parameter), update the two call sites in `main.rs` to print the error and exit with a controlled code, and have `operand_to_string` (or a wrapper) propagate the error instead of panicking. This is a backend-error-handling change only; no semantic changes. It is outside the allowed scope of this review task but feasible as a future, separately authorized fix.

## Proven vs untested
- Proven from source: location, caller chain, absence of error channel, absence of catch_unwind, reachability analysis of projected operands.
- Not executed: no test was run (per task prohibition); the panic's actual runtime behavior (exit code 101) is inferred from standard Rust semantics, not observed here.

## Conclusion
PANIC CAN ESCAPE
