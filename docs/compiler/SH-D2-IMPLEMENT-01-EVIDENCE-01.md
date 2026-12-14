# SH-D2-IMPLEMENT-01 — Evidence

## Changed paths
- `wtd/src/mir_to_ir.rs`:
  - `operand_to_string`: materializes pure-`Field` projected places via `emit_field_address` + `load` instead of debug-formatting.
  - `operand_to_type`: resolves the projected field's actual LLVM type from the base local's struct type.
  - `emit_field_address`: return type changed from `Option<String>` to `Option<(String, String)>` (address + field ir type); single caller updated.
  - Added `resolve_projected_field_ir_type` helper.
- `wtd/tests/d2_projected_operand_backend.rs` — new regression tests (2).

## Commands and exit codes
- Build: `cargo build` → exit 0.
- `cargo test --test d2_projected_operand_backend` → 2 passed, 0 failed, exit 0.
- `cargo test --test cli_partial_move_verdict_cells` → 3 passed, exit 0.
- `cargo test --test b6_arena_gate_report` → 3 passed, exit 0.
- `cargo test --test d1_unused_borrow_lifetime` → 2 passed, exit 0.
- Default path on `tests/b23_probe_move.sha`: before fix failed at llc (`bitcast ... [Field(0)]`); after fix exit 0, no invalid token, IR contains `getelementptr ... i32 0, i32 0` + `load i8*, i8**`.
- Arena path on same fixture: still rejects at lowering boundary (exit 1), unchanged.

## IR evidence
Generated `output.exe.ll` contains:
```
%7 = getelementptr { i8*, i8* }, { i8*, i8* }* %0, i32 0, i32 0
%8 = load i8*, i8** %7
ret i8* %8
```
No `%N.[Field(K)]` token.

## Partial-move / drop
- `cli_partial_move_verdict_cells`: 3/3 pass (verdict cells intact).
- Drop schedule untouched; moved field not re-dropped (existing tests).

## Arena boundary
- Still rejects at `arena_to_mir` lowering with projection-move message (exit 1). Unchanged.

## Limitations
- Only pure `Field` projections on struct-typed base locals are supported; nested/other projections fall back to prior behavior (may be invalid) rather than guessing.
- Copy vs Move distinction preserved in MIR; backend treats both as a load (move's ownership already handled by MIR move record/drop schedule).
- Runtime safety not established by compilation alone.

## Classification
FIX VERIFIED
