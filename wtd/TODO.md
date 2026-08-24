# TODO — Ownership Specification Freeze: Ownership Guard 22/22

> **Contract:** spec/04_ownership.md v1.0.0 — enforced by `src/ownership_guard.rs` (22 tests).
> **Guiding order:** SPEC → Tests → Implementation (never the reverse).
> **Phase rule:** each phase ends with green tests before moving to the next.

---

## Phase 0 — Baseline
- [x] Read `src/ownership_guard.rs`, `src/ownership_pass.rs`, `src/ownership_context.rs`, `src/ownership.rs`, `src/type_properties.rs`
- [ ] Run baseline: `cargo test --lib ownership_guard -- --test-threads=1` → record current pass/fail

## Phase 1 — Fix False Positives (most safe; does not change ownership philosophy)
- [ ] `visit_call_expression`: don't move Copy args; don't process args twice; closure capture = borrow, not move
- [ ] Fix contradictory `inv_mem_05` test AFTER verifying SPEC (Copy types → don't move → the `assert_invalid` on int-Copy is the wrong assertion)
- [ ] Verify: `cargo test --lib ownership_guard` — failures drop from 12 (≈8-9)

## Phase 2 — Implement Move Rules
- [ ] `visit_let_statement`: use `move_variable()` (not use) for non-Copy values → enables move-while-borrowed + use-after-move detection
- [ ] Verify: `cargo test --lib ownership_guard` green

## Phase 3 — Mutation Rules
- [ ] `visit_infix_expression`: call `can_mutate_variable()` before any assignment (mutation-while-borrowed)
- [ ] Re-initialize moved var on assignment (`declare_variable` / reinit helper) → reinitialize-after-move valid
- [ ] Add missing `OwnershipContext` methods (`can_mutate`, `reinitialize`) wrapping existing engine primitives
- [ ] Verify: `cargo test --lib ownership_guard` green

## Phase 4 — Lifetime / Dangling / Partial Move
- [ ] Scope-exit dangling detection (`check_dangling_reference`)
- [ ] Use-after-scope detection
- [ ] Partial move tracking (field access via `register_partial_move`)
- [ ] NLL last-use handling (`end_borrows_at_last_use`)
- [ ] Verify: **22/22 `cargo test --lib ownership_guard`**

## Phase 5 — Certification & No Regression
- [ ] Full suite: `cargo test --lib` — ensure 889+ baseline, 0 regressions
- [ ] `cargo xtask certify --release` — Ownership Guard 22/22 PASS in certificate
- [ ] Update docs: ownership freeze status / ADR / certificate states "Ownership Contract: Verified"

---

*"المحرك موجود — المشكلة في الـ Pass الذي لا يستعمله بصورة صحيحة."*
