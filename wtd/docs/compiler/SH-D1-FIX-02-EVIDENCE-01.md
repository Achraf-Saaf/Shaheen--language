# SH-D1-FIX-02 — Live-Borrow Preservation Check (Evidence)

## Result
- Unused-borrow regressions: `cargo test --test d1_unused_borrow_lifetime` → 2 passed, 0 failed, exit 0. (Unchanged.)
- Live-borrow rejection test: **not added.** The language's automatic-drop placement puts the borrowed value's `Drop` in a separate (later) basic block, and `validate_borrows`'s drop-while-borrowed check only flags drops in the same-or-earlier block relative to `borrow_end`. Constructing a same-block drop-before-borrow-end scenario requires either explicit drop syntax (not available) or control-flow that the frontend does not express reliably. No test was invented to avoid false claims.

## Preservation by construction
- The fix only changes the `ref_holder`-unused branch (now `borrow.location`). The used-borrow branch (`last_use.get(&holder_local)` Some) is byte-identical to before, so borrow-end computation for genuinely used borrows is unchanged, and conflict detection for them is preserved.

## Classification
FIX PARTIALLY VERIFIED — unused-borrow self-conflicts resolved and verified; live-borrow rejection preserved by construction but not exercised by an automated test due to the above limitation.
