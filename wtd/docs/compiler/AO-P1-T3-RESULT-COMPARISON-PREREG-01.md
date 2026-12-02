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

## 2. Controls (≥10, both routes/builds)

1. `Option<Number>` equality accepted.
2. `Result<Number,Number>` equality accepted.
3. Struct equality with marker accepted.
5. Struct equality without marker rejected.
6. Mismatched composite types rejected.
7. Nested composite equality accepted.
8. Comparison result type is Boolean.
9. Unknown payload comparison fail-closed.
10. No silent acceptance (diagnostic present on reject).

## 3. Mutation plan

Mutate comparison resolution to accept all / reject all; each must break ≥3
controls; restore source byte-identically.

## 4. Full chain

suite/G2/G3/observable/gate/lib + targeted tests + CHAIN_OK + VERIFY_OK;
freeze tag `freeze/p1-t3-result-comparison`.

## 5. Freeze

Freeze after chain green; commit/push only with explicit authorization.
