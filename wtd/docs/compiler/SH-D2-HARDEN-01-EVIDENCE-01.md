# SH-D2-HARDEN-01 — Evidence

## Changed paths
- `wtd/src/mir_to_ir.rs` — removed silent fallback to debug-formatted projection in `operand_to_string`; unsupported/unresolvable projected operands now panic with an explicit message instead of emitting `%N.[Field(K)]`.
- `wtd/tests/d2_projected_operand_backend.rs` — unchanged (supported + arena boundary tests).

## Git status (before/after)
Working tree remains modified; no staging/clean/reset performed. Diff limited to the two authorized paths (plus prior untracked test/report files).

## Commands and exit codes
- `cargo build` → exit 0.
- `cargo test --test d2_projected_operand_backend` → 2 passed, 0 failed, exit 0.
- `cargo test --test cli_partial_move_verdict_cells` → 3 passed, exit 0.
- `cargo test --test b6_arena_gate_report` → 3 passed, exit 0.
- `cargo test --test d1_unused_borrow_lifetime` → 2 passed, exit 0.

## Supported case evidence
- `tests/b23_probe_move.sha` (default path): exit 0, no `%N.[Field(K)]` token. Generated IR contains:
  ```
  %7 = getelementptr { i8*, i8* }, { i8*, i8* }* %0, i32 0, i32 0
  %8 = load i8*, i8** %7
  ret i8* %8
  ```
- `llc` succeeds (exit 0, full compile).

## Unsupported case evidence
- No source-level reproducer exists: all source-level field projections are pure `Field` on struct-typed bases, which are supported and resolvable. The unsupported branch (non-Field projection or unresolvable type) is reached only through MIR constructed with such projections, which the current frontend does not produce.
- The branch now panics with message `unsupported projected operand: cannot materialize projection ... on local ...` instead of emitting invalid IR. This is the explicit error path; it cannot be exercised end-to-end without hand-constructed MIR, which is outside this scope.

## Arena boundary
- Arena still rejects projected moves at `arena_to_mir` lowering (exit 1, projection-move message). Unchanged.

## Remaining limitations
- Unsupported-branch test not added (no reliable source-level reproducer); covered by code review and the supported-case regression.
- Runtime safety not established by compilation alone.

## Classification
FIX VERIFIED
