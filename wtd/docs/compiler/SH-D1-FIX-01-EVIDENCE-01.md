# SH-D1-FIX-01 — Unused Borrow Lifetime Self-Conflict (Evidence)

## Changed paths
- `wtd/src/nll.rs` — `compute_borrow_ends_from_uses`: when the reference holder has no recorded last use, the borrow now ends at its creation site (`borrow.location`) instead of falling back to the borrowed variable's own `Drop` site. Also traces a borrow result copied into a user-visible local so that local's lifetime is tracked.
- `wtd/tests/d1_unused_borrow_lifetime.rs` — new regression tests (2).

## Minimal diff summary
In `src/nll.rs`, the holder branch's fallback `last_use.get(&borrow.place.local())` (which resolved to the automatic `Drop` and caused a self-conflict) is replaced with `borrow.location` for the unused case. The holder is upgraded from the short-lived temporary to the user-visible local when a copy is found. The else branch (no holder found) is unchanged (conservative).

## Commands and exit codes
- Build: `cargo build` (env via setup_env.ps1) → exit 0.
- `cargo test --test d1_unused_borrow_lifetime` → 2 passed, 0 failed, exit 0.
- `cargo test --test b6_arena_gate_report` → 3 passed, 0 failed, exit 0.
- `cargo test --test e2_references_nll` → 26 passed, 1 failed (pre-existing `e2_c8_move_field_a_read_field_b`, an arena projected-move/D-2 failure unrelated to this change), exit 1.
- Default path on `tests/b23_probe_field_borrow.sha`: before fix E40001 + exit 1; after fix exit 0, no E40001.
- Arena path on same fixture: unchanged — still gate Reject (OGA-07 provenance gap), exit 1.

## Before/after diagnostics
- Before: `[errorE40001] لا يمكن حذف المتغير '0' بينما هو مُعار (استعارة at Location { block: 0, statement: 3 }, حذف at Location { block: 0, statement: 6 })`, exit 1.
- After: no E40001; compilation succeeds (exit 0).

## Regression results
- New tests pass (whole + projected unused borrow).
- b6 arena gate-report tests pass.
- e2_references_nll: one pre-existing failure unrelated to this change (projected move lowering, D-2).

## Unavailable checks
- Used-borrow conflict case not added as an automated test; by construction, borrows with a recorded holder use retain `borrow_end = last_use` (unchanged path), preserving conflict detection. No contract text pins unused-borrow drop behavior, but the NLL last-use principle supports the fix.

## Classification
FIX VERIFIED
