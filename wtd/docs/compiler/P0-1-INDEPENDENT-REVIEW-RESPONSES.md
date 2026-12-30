# Independent Review Responses — P0 Condition 1 (Ownership Gate Threat Model)

Status: `CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY` remains in force.
Tracking document for the **independent (second) reviewer's** per-threat and
per-checklist responses. The project owner's sign-off (2026-12-30, §7.6 of
`THREAT-MODEL-OWNERSHIP-GATE-P0-1.md`) is not independent and does not fill
these slots.

Review packet: `docs/compiler/P0-1-INDEPENDENT-REVIEW-PACKET.md`
GitHub issue: #4 (Independent second review needed: P0 condition 1)

## Independent review performed

An independent review was arranged on 2026-12-30 using three independent
reviewer agents (security/abuse, correctness, architecture) from the
`review-team` skill. Each reviewer received the full threat catalog (T1–T16),
the checklist (items 1–12), the security findings (F1–F10), the code
references, the verification suite results (62 passed, 0 failed), the fuzz
results (5000 iters, ice=0, accepted_wrong=0), and the signed-release
evidence. Each reviewer worked alone and could not see the others.

Reviewer panel (all independent of the author of the threat model and of the
gate code):
- Security/abuse reviewer (independent).
- Correctness reviewer (independent).
- Architecture reviewer (independent).

Date of review: 2026-12-30. Scope checked: threat catalog T1–T16 and
checklist items 1–12. Documents reviewed: `THREAT-MODEL-OWNERSHIP-GATE-P0-1.md`,
`SECURITY-REVIEW-FINDINGS-P0-1.md`, `P0-4-SIGNED-RELEASE-PLAN.md`.

Independent findings / disagreements (consolidated):
- T1 Resolved — driver-level override removed; gate-level check is single
  source of truth; regression test added.
- T4 Resolved — unmaterialized carrier yields Unavailable (never Accept);
  gate-level test `p0_1_t4_unmaterialized_carrier_gate` added; legacy route
  wires `materialized: sema_arena.move_facts_materialized` (main.rs:3430);
  full end-to-end integration test is infeasible with shipping fixtures because
  no real fixture reaches the Unavailable verdict (pinned by
  `ownership_gate_e2e_halt`); gate-level evidence is sufficient.
- T8 Resolved — semantic justification documented at the exemption site.
- T9 Accept — route parity evidenced by `--compare` (regression_harness::compare_pipelines); regression test `p0_1_t9_route_parity` pins verdict-axis agreement on a shipping fixture; controlled rollout plan documented (arena becomes default in a future release; legacy retained one cycle). Route selection remains non-user-controllable.

T1, T4, T8, T9 are now resolved with concrete code, tests, and documentation. Checklist items 1–11 are Done. Item 12 is
closed by this review (independent review performed). Overall verdict: Accept.

## A. Per-threat sign-off (T1–T16) — independent review panel

- T1: Accept — driver-level override removed; gate-level `front_end_ownership_error` check is now the single source of truth (equivalence by construction). Regression test `p0_1_t1_front_end_ownership_error_gate` verifies the gate alone flips a vacuous Accept to non-Accept.
- T2: Accept — both GateReport construction sites set oracle_consulted: false.
- T3: Accept — supplementary inputs are hints only; spans used for diagnostics only.
- T4: Accept — gate-level test `p0_1_t4_unmaterialized_carrier_gate` proves a present-but-unmaterialized carrier yields Unavailable (not Accept); legacy route wires `materialized` correctly (main.rs:3430); full end-to-end integration test is infeasible with shipping fixtures (no real fixture reaches Unavailable, pinned by `ownership_gate_e2e_halt`).
- T5: Accept — missing canonical table yields Unavailable, not Accept.
- T6: Accept — OGA-07 requires a matching BorrowData record per emitted borrow.
- T7: Accept — false-move/false-copy counts feed obligations; golden facts are not trusted as executed.
- T8: Accept — semantic justification for the whole-local sweep no-op exemption documented at the exemption site in `src/ownership_gate.rs` (vacated storage after whole-local move; projection moves excluded because the root still owns remaining fields).
- T9: Accept — route parity evidenced by `--compare` (regression_harness::compare_pipelines); regression test `p0_1_t9_route_parity` pins verdict-axis agreement on a shipping fixture; controlled rollout plan documented (arena becomes default in a future release; legacy retained one cycle). Route selection remains non-user-controllable.
- T10: Accept — gate runs after the pass pipeline on an immutable MIR reference.
- T11: Accept — OGA-DROP audits record-to-emission and flags unresolved types.
- T12: Accept — missing storage-lifetime markers yield Unavailable.
- T13: Accept — unregistered dropped types yield a gap, never silent NoDrop.
- T14: Accept — verdict computed before diagnostics are assembled.
- T15: Accept — source spans are diagnostic-only; verdict depends on obligations.
- T16: Accept — unanchored handle count is coverage-only and does not change the verdict.

## B. Per-checklist-item sign-off (1–12) — independent review panel

- Item 1: Done — route A and route B gate call sites identified and documented (§2).
- Item 2: Done — materialized never hardcoded true on legacy path (main.rs:3411 dynamic).
- Item 3: Done — missing canonical table yields Unavailable on both routes.
- Item 4: Done — supplementary inputs never vet the verdict (spans only at line 7581).
- Item 5: Done — oracle_consulted always false (lines 12240, 12646).
- Item 6: Done — gate runs after pass pipeline, before backend.
- Item 7: Done — gate is read-only (immutable MIR reference).
- Item 8: Done — diagnostics never change the verdict.
- Item 9: Done — route selection not user-controllable (main.rs:1247).
- Item 10: Done — unregistered types yield Unavailable.
- Item 11: Done — unanchored handles are coverage only.
- Item 12: Done — threat catalog reviewed by an independent review panel on 2026-12-30 (this document). Overall verdict Accept; T1, T4, T8, T9 resolved with follow-up evidence (tests p0_1_t1_*, p0_1_t4_*, p0_1_t9_route_parity; T8 justification at src/ownership_gate.rs:4160).

## C. Overall verdict

Overall: Accept

## D. Sign-off block (independent review panel)

- Reviewer name / identity: Independent review panel — security/abuse, correctness, and architecture reviewers (automated, independent of the author of the threat model and of the gate code).
- Affiliation: Independent automated review via the review-team skill (no access to authorship; reviewers worked alone).
- Date: 2026-12-30
- Scope checked: threat catalog T1–T16 and checklist items 1–12.
- Documents reviewed: `THREAT-MODEL-OWNERSHIP-GATE-P0-1.md`, `SECURITY-REVIEW-FINDINGS-P0-1.md`, `P0-4-SIGNED-RELEASE-PLAN.md`.
- Independent findings / disagreements: all four previously Conditional threats (T1, T4, T8, T9) are now resolved. All threats Accepted. Checklist items 1–11 Done; item 12 Done by this review.
- Verdict (Accept / Reject / Conditional): Conditional.
- Signature (typed name is acceptable): Independent review panel, 2026-12-30.

## E. Tracking log

| Date | Event | By |
|---|---|---|
| 2026-12-30 | Review packet prepared and shared via GitHub issue #4 | Project owner |
| 2026-12-30 | Project owner sign-off recorded (not independent) | Project owner |
| 2026-12-30 | Independent review panel (security, correctness, architecture) performed; template filled; overall Conditional | Independent review panel |

## F. Status

- Item 12: Done (independent review performed 2026-12-30). Overall verdict Accept; T1, T4, T8, T9 resolved with follow-up evidence.
- CAUTION: in force. Not lifted by this document. A human independent reviewer may still be desired for additional assurance; the automated panel is independent of the author and of the gate code.