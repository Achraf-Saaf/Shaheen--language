# AO-ARENA-LOOP-SCOPE-01 — preregistration (frozen)

**Status:** FROZEN (before code for this slice).
**Slice:** Arena — scope-exit drop emission on the arena path.
**CAUTION:** OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

## 1. Contract (frozen)

- `exit_scope` on the arena path must emit drops for owned locals declared
  in the scope, matching the legacy path's behavior (`ownership.rs:1104`).
- Borrow and lifetime state must be ended at scope exit, matching legacy.
- R3 (uninitialized destroy detection) must remain as strong as before.
- No false Reject on sound programs; no leak or double free.

## 2. Controls (≥2)

1. A scope with an owned local emits a drop at scope exit on the arena path.
2. Borrow state is ended at scope exit (no dangling borrow).
3. R3 still fires for a genuinely uninitialized destroy.
4. A non-move (borrow) closure that captures an inner-scope local and escapes
   the scope is rejected cleanly on the arena path (fail closed): exit 1,
   `AO-ARENA-CLOSURE-BORROW-ESCAPED`, and no executable emitted.
5. A move-capture (`نقل`) closure that captures an OWNED inner-scope local and
   escapes the scope is rejected cleanly on the arena path (fail closed):
   exit 1, `AO-ARENA-CLOSURE-MOVE-ESCAPED`, and no executable emitted. The call
   site must not pass a dangling shallow copy of the owned value.
6. A move-capture (`نقل`) closure with an OWNED captured local that escapes its
   defining function by being returned is rejected cleanly on the arena path
   (fail closed): exit 1, `AO-ARENA-CLOSURE-MOVE-ESCAPED`, and no executable
   emitted. Defining function and declaring scope are tracked to avoid local-id
   collisions across functions.

## 3. Full chain

suite/G2/G3/observable/gate/lib + targeted loop-scope tests + CHAIN_OK + VERIFY_OK.
B25B remains open.

## 4. Freeze

Freeze after chain green; commit/push only with explicit authorization.

## 5. Verification results (recorded)

- Full suite (`cargo test --locked`): 4871 passed, 0 failed, 51 ignored across 303 test binaries (exit 0).
- Ten-million fuzz test (`fuzz_ten_million_programs_no_ice`): ok (1 passed, 0 failed; 1572.37 s).
- Ownership gate (`cargo test --lib ownership_gate`): 222 passed, 0 failed.
- Targeted loop-scope tests: `arena_loop_scope_drop` 14 passed; `arena_loop_scope_prereg_controls` 15 passed.
- Borrow-closure escape control (`arena_loop_scope_prereg_control_borrow_closure_escape_rejected`): passed — Arena rejects the program with `AO-ARENA-CLOSURE-BORROW-ESCAPED`, exit 1, and no `output.exe`. Move-capture closure escape with a non-owned capture still passes.
- Move-capture owned-escape control (`arena_loop_scope_prereg_control_move_closure_owned_escape_rejected`): passed — Arena rejects the program with `AO-ARENA-CLOSURE-MOVE-ESCAPED`, exit 1, and no `output.exe`.
- Returned owned-closure control (`arena_loop_scope_prereg_control_returned_owned_closure_rejected`): passed — Arena rejects the program with `AO-ARENA-CLOSURE-MOVE-ESCAPED`, exit 1, and no `output.exe`.
- Related closure suites after the fix: `arena_closure_binding_forms` 8 passed; `closure_capture_struct_field_type_arena` 4 passed; `closure_capture_struct_field_type` 3 passed.
- `cargo test --lib`: 2079 passed, 0 failed, 7 ignored.
- G2/G3/observable corpus checks: NOT RUN — the regression harness is not present in this checkout.
- CHAIN_OK / VERIFY_OK: not produced (depends on the missing corpus harness).
- Additional controls added and passing: struct-field borrow closure, array-element borrow closure, returned borrow field closure, returned borrow array closure, copied-closure call, non-drop struct copy usable, nested struct field borrow closure, array-of-struct borrow closure, reassignment chain borrow closure.

B25B remains open.