# SH-OWNSEC-NLL-ARENA-04 — Attribution and Fail-Closed Verification (Read-Only)

## 1. Baseline
- Branch: `milestone/i9.3`, HEAD `df1efa2` (plus pre-existing modifications; no Git operations).
- Implementation present in `src/main.rs` (arena path): clone MIR → `insert_automatic_drops` → `nll::validate_nll` → fatal on non-empty errors → gate → backend.

## 2. NLL result propagation (proven by source)
- For each `MirFunction` in `mir_functions`: `adapted = func.clone()`; `insert_automatic_drops(&mut adapted, &sema)`; `errs = validate_nll(&adapted, &sema)`; errors extended into `nll_errors`.
- If `!nll_errors.is_empty()`: `eprintln!` each, `std::process::exit(1)` before the gate block. So any NLL diagnostic prevents gate and backend. Fail-closed for diagnostics.
- Preparation (insert_automatic_drops) is infallible (no Result); a panic there would abort the process (not a controlled diagnostic). This is a residual gap.

## 3. b23_probe_field_borrow.sha analysis
- The fixture creates an unused projected borrow `ر = &ن.حقل` (now, after D1, treated as ending at creation).
- NLL validation on the clone: `ن`'s last use = borrow creation (the borrow expression uses `ن`); `insert_automatic_drops` inserts `Drop(ن)` after it. borrow_end = borrow location (D1). Drop location > borrow_end → not still alive → no `validate_borrows` conflict. Polonius may or may not flag; no diagnostic observed. So NLL passes (no "NLL validation failed" message).
- The path then reaches the gate, which Rejects due to `OGA-BORROW` Unavailable (projected borrow has no `BorrowFact`) and `OGA-PROV` Failed. This is a provenance gap, NOT a borrow-conflict. The gate Reject must not be interpreted as NLL success or failure; NLL simply did not produce a diagnostic.
- Conclusion: this fixture does not exercise NLL rejection; it exercises the gate's provenance check. (PROVEN BY SOURCE + observed run.)

## 4. Real Arena NLL regression case
- No source-level case could be found that triggers an NLL diagnostic on the arena path:
  - A borrow conflict requires a `Drop` of the borrowed base before the borrow's last use. But liveness makes the base live as long as the borrow is live (the borrow instruction uses the base), so the automatic drop is placed at/after the borrow's last use, never before. Thus `validate_borrows` cannot fire for a used borrow.
  - The only case that fired was the unused-borrow self-conflict, fixed in D1.
  - Polonius (in `validate_nll_with_db`) could in principle catch conflicts, but no source-level input reaching arena MIR was found to trigger it; the arena path's borrow facts and MIR structure differ from the unit-level e2 harness.
- Root cause: representation/liveness model, not a parser gap. The borrow keeps the base live, so no drop precedes the borrow's end. (INFERRED from source; no executable proof.)

## 5. Clone independence
- `MirFunction` derives `Clone` (src/mir.rs:747). `insert_automatic_drops` mutates `adapted.blocks`/`instructions` and reads `adapted.locals`/`semantic`. The original `func` is not referenced after cloning. No shared mutable state between clone and original. (PROVEN BY SOURCE.)
- Residual: `semantic` is shared by reference (read-only in insert_automatic_drops and validate_nll); no mutation. Safe.

## 6. Decision
TEST BLOCKED BY REPRESENTATION GAP

The NLL validation is wired and fail-closed, but no source-level Arena case exercises an NLL rejection; the liveness model prevents a drop from preceding a live borrow's end, so `validate_borrows` cannot fire, and polonius was not triggered by any available input.
