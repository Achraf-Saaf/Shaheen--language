# P1 and Production-Readiness Exit Criteria

This document defines the exit criteria. It does not change compiler behavior.

## P1 exit criteria

P1 is closed only when all of these are true:

1. T1 through T5 controls pass in debug and release on both routes.
2. The library gate is at least 80/128.
3. There is no G2 or G3 verdict drift.
4. The full chain is green.
5. A fresh `VERIFY_OK` exists for the live tree.

## Production-readiness exit criteria

Production readiness is reached only when all of these are true:

1. All P1 exit criteria are met.
2. The P5 certification gate passes, including `cargo xtask certify --level production`.
3. An explicit written decision lifts `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY`.

## Current blockers

- No explicit written decision has lifted `CAUTION`.

## Recorded result

- `VERIFY_OK` recorded for the live tree on 2026-12-21 via release certification (Level 6 — Production Grade).
- Fresh fast certification passed on 2026-12-21 (Level 3 — Security Certified).
- Fresh release certification passed on 2026-12-21 (Level 6 — Production Grade).
- `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force.

## Notes

- Accepted evidence-drift cases are not blockers.
- The 10 both-failed cases are shared failures on invalid programs and are pinned by tests.
- Closing P1 does not lift `CAUTION`.
