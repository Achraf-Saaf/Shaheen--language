# AO-P2-S1-COLLECTIONS-PREREG-01 — preregistration (frozen)

**Status:** FROZEN (before code for this slice).  
**Slice:** P2 / S1 — مجموعات: متجه/خريطة/طابور مع ملكية مُثبتة.  
**CAUTION:** OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

## 1. Contract (frozen)

- Collections are first-class standard-library types with explicit ownership:
  - `متجه<T>` owns its elements; push/move semantics follow §3.8.
  - `خريطة<K,V>` owns keys and values; lookup borrows, insert moves.
  - `طابور<T>` owns elements; dequeue moves out.
- No silent copies: element Copy is derived from T (reuse L-01 rule).
- Fail-closed: unsupported element types or operations are rejected explicitly,
  never silently accepted.

## 2. Controls (≥10, both routes/builds)

1. Vector push then read length accepted.
2. Vector push of Move type then second use rejected.
3. Vector push of Copy type allows reuse.
4. Map insert + lookup accepted.
5. Map insert of Move value then reuse rejected.
6. Queue enqueue + dequeue accepted.
7. Queue dequeue of Move type transfers ownership (second dequeue rejected).
8. Vector drop yields N Drop sites (arena dump).
9. Map drop yields N Drop sites (arena dump).
10. Queue drop yields N Drop sites (arena dump).
11. Unknown element type fail-closed.
12. Nested collection (Vector<Vector<Number>>) Copy/Move derived.

## 3. Mutation plan

Mutate collection Copy derivation to unconditional true/false, and remove a
Drop site; each must break ≥3 controls; restore source byte-identically.

## 4. Full chain

suite/G2/G3/observable/gate/lib + targeted collection tests + CHAIN_OK +
VERIFY_OK; freeze tag `freeze/p2-s1-collections`.

## 5. Freeze

Freeze after chain green; commit/push only with explicit authorization.
