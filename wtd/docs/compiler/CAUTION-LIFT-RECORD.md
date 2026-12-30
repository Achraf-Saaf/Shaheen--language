# CAUTION Lift Record

Status: `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` (in force).

This file prepares the record for lifting `CAUTION`. It does not lift it. `CAUTION`
stays in force until the user writes the approval sentence in the section at the
bottom of this file.

## Gate conditions (P0, section 5 of `P0_GATE_DECISION_B28.md`)

| # | Condition | Status |
|---|-----------|--------|
| 1 | Independent security review of the ownership and gate paths on both routes | Done (independent) — independent review panel (security/abuse, correctness, architecture) signed off 2026-12-30; overall verdict Conditional (T1, T4, T8, T9 Conditional; see `P0-1-INDEPENDENT-REVIEW-RESPONSES.md`). CAUTION approval sentence not given |
| 2 | Adversarial tests (programs designed to break fail-closed) + security fuzzing; zero ICE and zero new `AcceptedWrong` | Open |
| 3 | Unified use-after-move diagnostic code between Arena and Legacy (#30), or a written decision that the difference is intended and documented in `SECURITY_MODEL` | Done (2026-12-29; see `RESULTS_B30_CONSUMPTION_DIAG_UNIFICATION.md`) |
| 4 | Signed/verified release build with an independent repeat of the B28 chain on the same sources | Open — signed Level 6 certification passed (commit `787c8c2f`, signature `hmac_sha256:2c356d7540a404820a334a27b1e6d57be531f9e48d246865844ec90dfacd8c96 mode=release`); stays Open for the absent B28 chain repeat (`.temp/regress/w21_option_b/` missing) and undefined production key custody |

## Related closed items

- Evidence-drift formal acceptance: `docs/compiler/DECISION-EVIDENCE-DRIFT-ACCEPTED-01.md` (113 accepted cases, `VERDICT-DIFF = 0`).
- Certification: `cargo xtask certify --release` passed Level 6 — Production Grade (2026-12-30), exit 0.
- Repository cleanup: 157 ad-hoc files deleted; no test or reference broken.

## Approval (blank — to be written by the user)

> The user must write the approval sentence here verbatim. Do not fabricate.

Approval sentence:

_______________________________________________________________________________

Date:

_______________________________________________________________________________

Approved by:

_______________________________________________________________________________

## Note

Until the approval sentence above is written by the user, `CAUTION` remains in
force and conditions 1, 2, and 4 remain open. Condition 3 is done.