# AO-ARENA-TRAIT-PRINT-01 — preregistration (frozen)

**Status:** FROZEN (before code for this slice).
**Slice:** Arena — trait print parity (اطبع on a struct with قابل_للطباعة impl).
**CAUTION:** OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

## 1. Contract (frozen)

- `اطبع(ن)` where `ن` is a struct with a `قابل_للطباعة` impl must compile
  and run correctly on the arena path, matching the default path.
- The arena lowering must resolve the trait method call to the concrete impl
  method instead of reporting "No generic template found for: اطبع".
- No silent fallback: if no impl exists, the error must be explicit.

## 2. Controls (≥2)

1. A struct with `قابل_للطبaceous` impl printed via `اطبع(ن)` compiles on arena.
2. The same source compiles on the default path (parity).
3. A struct without the impl still produces an explicit error.

## 3. Full chain

suite/G2/G3/observable/gate/lib + targeted trait-print tests + CHAIN_OK + VERIFY_OK.
B25B remains open.

## 4. Freeze

Freeze after chain green; commit/push only with explicit authorization.
EOF