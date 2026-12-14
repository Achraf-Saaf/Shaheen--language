# SH-D1 Closure Record — Partial Verification

**Decision:** `FIX PARTIALLY VERIFIED`

## Evidence recorded
1. Both unused-borrow regression tests pass (`cargo test --test d1_unused_borrow_lifetime` → 2 passed, 0 failed, exit 0).
2. The targeted default-path fixture `tests/b23_probe_field_borrow.sha` no longer emits E40001 after the fix (exit 0; before: exit 1 with E40001).
3. The used-borrow branch in `compute_borrow_ends_from_uses` (`if let Some(last_use) = self.last_use.get(&holder_local)`) is unchanged according to the reviewed diff; only the unused-holder fallback changed.
4. No automated live-borrow preservation test was added: the frontend's automatic-drop placement and basic-block structure did not yield a reliable same-block drop-before-borrow-end reproducer without inventing syntax/semantics.

## Limitations
- Live-borrow rejection is preserved by construction only; not behaviorally verified by an automated test.
- Live-borrow rejection must not be described as behaviorally verified.
- The pre-existing `e2_c8_move_field_a_read_field_b` failure (arena projected-move lowering, D-2) remains a separate follow-up; not fixed under D1.

## Git state
No commits, staging, cleanup, or unrelated changes performed.
