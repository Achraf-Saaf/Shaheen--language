# AO-P1-T4-UNICODE-FOLD-PREREG-01 — preregistration (frozen)

**Status:** FROZEN (before code for this slice).  
**Slice:** P1 / T4 — Unicode fold في أسماء الدوال (F-02).  
**CAUTION:** OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

## 1. Contract (frozen)

- Function names differing only by Unicode case/fold (e.g. Arabic/ASCII
  case variants) must resolve to a single canonical definition or be rejected
  with a precise diagnostic (no silent collision, no false ambiguity).
- Fold rules must be deterministic and documented (NFC + case-fold).
- No new ambiguity: two distinct source spellings may not silently map to
  different symbols.

## 2. Controls (≥10, both routes/builds)

1. ASCII case variant resolves to same function.
2. Arabic hamza/alef fold variant resolves.
3. Mixed-script fold rejected (ambiguous).
4. Duplicate definitions after fold rejected.
5. Call site fold matches definition.
6. Cross-module fold consistency.
7. Diagnostic on collision.
8. No silent rename.
9. Deterministic across runs.
10. Legacy/Arena parity on fold decisions.

## 3. Mutation plan

Mutate fold to identity (no fold) and to over-aggressive fold; each must
break ≥3 controls; restore source byte-identically.

## 4. Full chain

suite/G2/G3/observable/gate/lib + targeted tests + CHAIN_OK + VERIFY_OK;
freeze tag `freeze/p1-t4-unicode-fold`.

## 5. Freeze

Freeze after chain green; commit/push only with explicit authorization.
