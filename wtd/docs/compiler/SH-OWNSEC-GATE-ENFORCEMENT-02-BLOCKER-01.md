# SH-OWNSEC-GATE-ENFORCEMENT-02 — Blocker Report

## Blocker
No suitable fixture reaches the Ownership Gate on BOTH the default and Arena paths and is rejected there, after the recent fixes:

- Default path: borrow conflicts / use-after-move are caught by `borrow_check` during MIR construction (semantic diagnostics) before the gate; programs that reach the gate have already passed borrow_check.
- Arena path: projected moves are rejected at `arena_to_mir` lowering (B-2) before the gate; projected borrows were the only gate-level reject on arena and are now Satisfied (SH-OWNSEC-BORROW-PROVENANCE-02). Double-mutable borrow is caught by NLL before the gate.
- The only remaining gate-level rejects (OGA-DROP/OGA-DBLFREE, partial-move per-point) are not expressed by a simple source that reaches the gate on both paths.

Thus a test asserting "reaches gate on both paths and rejected" cannot be written without either (a) weakening to accept an earlier-phase failure (prohibited) or (b) inventing a new rejection reason.

## What exists
- `cli_1b_f_move2_drop_insertion.rs`: proves E40001 before gate → no GATE-REPORT (default path, real CLI).
- `arena_nll_borrow_conflict.rs`: proves NLL rejection on arena → exit 1, no gate/backend (real CLI).
- `cli_partial_move_verdict_cells.rs`: Cell I reaches gate on default path and Rejects (real CLI, default only).

## Limitation
Backend-entry observation mechanism: the gate Reject/Unavailable paths call `std::process::exit(1/2)` before `generate_ir_from_mir`, so backend entry is never reached. This is provable by source (exit before backend call) but no test asserts backend non-entry via a sentinel marker; absence of LLVM output is the observable proxy.

## Classification
BLOCKED (no fixture reaches the gate on both paths and is rejected there post-fix).

No test added. No production changes.
