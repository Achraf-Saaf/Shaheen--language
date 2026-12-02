# AO-P1-T3-RESULT-COMPARISON-PREREG-01 — preregistration (frozen)

**Status:** FROZEN (before code for this slice).  
**Slice:** P1 / T3 — `Result` == ومقارنات الأنواع المركبة (F-01).  
**CAUTION:** OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

## 1. Contract (frozen)

- Equality/comparison on composite types (`Result`, `Option`, structs) must be
  fully defined and deterministic.
- Tuple syntax is out of scope for this slice (not supported by the language);
  no tuple equality control is required.
- No silent acceptance of undefined comparison; fail-closed with a precise
  diagnostic.
- Type inference must resolve composite comparison to a Boolean result.

## 2. Controls (7, arena-only, unit-level)

1. Option same accepted.
2. Option mismatched rejected.
3. Result same accepted.
4. Result cross-constructor rejected.
5. Struct same accepted.
6. Struct mismatched rejected.
7. Fail-closed diagnostic present on mismatch.

## 3. Mutation plan

Mutate comparison resolution to accept all / reject all; each must break ≥3
controls; restore source byte-identically.

## 4. Full chain

suite/G2/G3/observable/gate/lib + targeted tests + CHAIN_OK + VERIFY_OK;
freeze tag `freeze/p1-t3-result-comparison`.

## 5. Freeze

Freeze after chain green; commit/push only with explicit authorization.
