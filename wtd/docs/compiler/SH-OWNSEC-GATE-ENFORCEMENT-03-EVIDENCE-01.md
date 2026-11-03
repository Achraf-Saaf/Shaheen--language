# SH-OWNSEC-GATE-ENFORCEMENT-03 — Split-Path Gate Barrier Evidence

## Track A — Default path
- Inspected `tests/cli_partial_move_verdict_cells.rs` Cell I (`wpd2_move_field_then_read_whole_rejects`).
- Actual rejection phase: **semantic analysis (E40001 use-after-move)**, NOT the Ownership Gate. The fixture's whole-struct read after a field move is caught during MIR construction via `borrow_check`/`emit_diagnostic`, before `gate.evaluate`. The test asserts `out.contains("[errorE40001]")`, not a gate verdict.
- Therefore Cell I cannot serve as a "reaches the gate and is rejected there" test. An earlier attempt (`tests/gate_enforcement_default_backend_reachability.rs`) was created and then removed because it asserted a gate Reject that never occurs.
- Backend non-entry: source-proven (E40001 path exits before backend), but no reliable backend-entry sentinel exists; absence of LLVM output is the observable proxy only.
- Changed paths: none (incorrect test file removed).

## Track B — Arena path (read-only)
- Searched existing Arena fixtures and gate-level rejects:
  - `tests/b23_probe_field_borrow.sha`: NLL passes (post-fix), gate now Accepts (OGA-BORROW Satisfied). No reject.
  - `tests/b23_probe_move.sha`: rejected at `arena_to_mir` lowering (projected move, B-2), before the gate.
  - Double-mutable borrow (`arena_nll_borrow_conflict`): rejected by NLL before the gate.
- No genuine gate-level rejection fixture exists on the Arena path post-fix. The only remaining gate-reject candidates (OGA-DROP/OGA-DBLFREE, partial-move per-point) are not expressed by a simple source.
- No test-only backend-entry sentinel is available without production changes.

## Exact test results
- `cargo test --test cli_partial_move_verdict_cells` → 3 passed, exit 0 (existing, unchanged).
- No new tests added.

## Remaining limitations
- No end-to-end test proves "gate rejection → backend not reached" on either path, because no fixture reaches the gate and is rejected there post-fix.
- Backend non-entry is source-proven (gate Reject/Unavailable and NLL failure call `process::exit` before `generate_ir_from_mir`), not behaviorally tested.

## Classification
BLOCKED (no fixture reaches the Ownership Gate on both paths and is rejected there post-fix; Cell I fails earlier at semantic analysis).
