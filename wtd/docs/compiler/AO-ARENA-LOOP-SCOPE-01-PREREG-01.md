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

## 3. Full chain

suite/G2/G3/observable/gate/lib + targeted loop-scope tests + CHAIN_OK + VERIFY_OK.
B25B remains open.

## 4. Freeze

Freeze after chain green; commit/push only with explicit authorization.
EOF