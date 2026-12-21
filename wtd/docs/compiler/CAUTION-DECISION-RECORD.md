# CAUTION Decision Record

Decision: Keep `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` in force.

This record does not lift CAUTION.

Status: Final decision for now.

Evidence considered:
- Release certification passed on 2026-12-21 (Level 6 — Production Grade).
- Fast certification passed on 2026-12-21 (Level 3 — Security Certified).
- `VERIFY_OK` is recorded for the live tree.

The certification result stays intact. CAUTION is not lifted by certification alone.

CAUTION may be lifted only by a later explicit written decision.

Required before lifting:

1. Release certification passes.
2. `VERIFY_OK` is recorded for the live tree.
3. No G2 or G3 verdict drift exists.
4. The full chain is green.
5. An explicit written decision record is added.

Until then, all production-readiness claims remain blocked.
