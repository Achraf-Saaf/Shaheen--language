# OGA-BORROW — R0 — LEAD FINAL CLOSURE DECISION: CLOSED / VERIFIED 🔒

Date: 2026-09-21 — Authority: Lead Closure Decision (final, binding).

## Decision

**OGA-BORROW = CLOSED / VERIFIED 🔒** — effective immediately, pursuant to:

1. `docs/compiler/BORROW_R0_CONTRACT_AND_EVIDENCE_REPORT.md` — contract approved, Team 1 Review Log §17 = PASS.
2. `docs/compiler/BORROW_IMPLEMENTATION_REPORT_R0.md` — implementation WP report, all suites green, live-driver delta demonstrated.
3. `docs/compiler/BORROW_IMPLEMENTATION_REPORT_R0_CLOSURE_REVIEW.md` — Team 1 Closure Review: 9/9 areas PASS, one coverage finding.
4. This Lead decision: the coverage finding is **accepted as-is** — it is a coverage-only gap, NOT an architectural defect or correctness failure. Both flagged branches (C1-mirror index-entry-unresolved ⇒ Unavailable; served>1 ⇒ FALSE-IDENTITY/Failed) were verified by closure review to match the contract by inspection.

## Global ownership-gate state

| Obligation | Status |
|---|---|
| OGA-UAM | CLOSED / VERIFIED 🔒 |
| OGA-MOVE | CLOSED / VERIFIED 🔒 |
| OGA-BORROW | **CLOSED / VERIFIED 🔒** (now) |
| OGA-NLL | LOCKED 🔒 |
| OGA-DROP | LOCKED 🔒 |
| OGA-DBLFREE | LOCKED 🔒 |

Three production-grade detectors closed: UAM + MOVE + BORROW.

## Supersedes (record hygiene)

`decisions/OWNERSHIP_GATE_BORROW_R0_CLOSURE_AND_EVIDENCE_R0.md` recorded a **pre-implementation**
state (BORROW Unavailable/LOCKED, "no detector arm") and an assertedly-false §0 claim that no
BORROW report existed. That claim was verified false on the live tree (`BORROW_R0_CONTRACT_AND_
EVIDENCE_REPORT.md` exists; Team 1 Review Log §17 PASS at line 407). This new decision file is the
authoritative closure record; the pre-implementation record is superseded for closure purposes.

## Frozen boundaries (post-closure, binding)

```
SemanticArena::BorrowFact → ArenaToMir → BorrowData.fact → evaluate_borrow → Ownership Gate
```

- `borrow_check.rs` is NOT authority.
- No Oracle in verdict. No second MIR.
- `--force` never rewrites the verdict.
- D-1 preserved: partial/field projection borrows not canonically bindable stay evidence gaps (Unavailable).
- UAM and MOVE frozen.
- NLL / DROP / DBLFREE remain LOCKED.
- No commit and no additional BORROW implementation without a new explicit work order.

## Next step (unless/until opened later)

**OGA-NLL-R0 Contract + Evidence Phase only** — an NLL implementation WP is never opened directly; it requires the contract + evidence phase and an explicit lead authorization first.

**STOP** — record complete.