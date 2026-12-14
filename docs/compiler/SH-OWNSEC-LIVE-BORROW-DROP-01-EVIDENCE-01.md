# SH-OWNSEC-LIVE-BORROW-DROP-01 — Read-Only Evidence Audit

## 1. Baseline
- Branch: `milestone/i9.3`, HEAD `df1efa2` (pre-existing modifications preserved; no Git operations; no builds/tests run in this audit).

## 2. Execution-order trace (Arena path)
`src/main.rs` arena block:
1. `arena_to_mir::generate_mir` → `mir_functions`, `mir_errors` (fatal on non-empty).
2. **NLL adapter (SH-OWNSEC-NLL-ARENA-03):** for each func, clone; `nll::insert_automatic_drops(&mut clone, &sema)`; `nll::validate_nll(&clone, &sema)`; fatal (exit 1) on non-empty errors.
3. Ownership Gate `evaluate(&mir_functions)`; Reject → exit 1.
4. Backend `generate_ir_from_mir` (Result); Err → exit 1.
5. `llc` compilation.

Original MIR is never mutated by the adapter (clone only). PROVEN BY SOURCE (derive Clone on MirFunction) + TESTED (arena_nll_original_mir_immutability, 2 pass).

## 3. Borrow/drop logic
- `src/nll.rs::compute_borrow_ends_from_uses`: borrow_end = last use of reference holder (or borrow.location if unused, per D1). For a used borrow, the base is considered live through the borrow's use (the borrow instruction uses the base in `collect_rvalue_uses`), so `insert_automatic_drops` places the base's `Drop` after the borrow's last use. Thus a drop never precedes a live borrow's end. (INFERRED from source; not tested by a dedicated live-borrow-drop case.)
- `validate_borrows` (E40001) only fires when a `Drop(local)` occurs at a location <= borrow_end. Given the above, it cannot fire for a used borrow; D1 removed the unused case. So E40001 is effectively vestigial for borrow-conflict detection; real detection relies on Polonius (`validate_nll_with_db`) and `validate_nll_for_ownership` (mutation-while-borrowed).

## 4. Existing test coverage
- `tests/cli_1b_f_move2_drop_insertion.rs`: covers automatic-drop coordinate insertion (two moves in one block) — end-to-end, proves drops don't land on live moves. Does not cover borrow-during-drop.
- `tests/arena_nll_borrow_conflict.rs`: proves Polonius rejects a double mutable borrow on arena (NLL validation failed). Does not cover drop interaction.
- `tests/arena_nll_original_mir_immutability.rs`: proves adapter doesn't mutate original MIR.
- No test demonstrates a borrow remaining live across an automatic drop point on the arena path. (UNTESTED.)

## 5. Minimal candidate reproducer (not added, not run)
A function that borrows `&x`, then lets `x` go out of scope while the borrow is still used:
```
دالة foo() {
    متغير ن = "ق"
    متغير ر = &ن
    اطبع_نص(ر)   // use r after n's scope ends
}
```
But because liveness keeps `ن` live through `ر`'s use, the automatic drop is placed after the print, so no conflict arises. A genuine conflict would require an explicit drop of `ن` before `ر`'s last use, which Shahin does not express via source (no explicit drop statement in the fixture language beyond what the parser supports). Thus the scenario cannot be represented without inventing syntax. (INFERRED.)

## 6. Confirmed vs inferred vs untested
- CONFIRMED: adapter runs on a clone; original MIR unchanged (tested).
- CONFIRMED: Polonius rejects double mutable borrow on arena (tested).
- INFERRED: automatic drops do not invalidate live borrows because liveness keeps the base live (source-derived).
- UNTESTED: any scenario combining a live borrow with an automatic drop of its base (not expressible in source).

## 7. Classification
PARTIALLY VERIFIED

The adapter and NLL validation are wired and fail-closed; Polonius detects borrow conflicts; automatic-drop coordinates are tested. But no test demonstrates the live-borrow-through-drop invariant, and the source language cannot express an explicit drop that would exercise it. The invariant holds by construction of the liveness model, not by executable evidence.
