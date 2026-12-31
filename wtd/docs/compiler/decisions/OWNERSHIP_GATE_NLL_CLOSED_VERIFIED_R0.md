# OGA-NLL (R0) — LEAD FINAL CLOSURE DECISION: CLOSED / VERIFIED 🔒

Date: 2026-09-22 — Authority: Lead Closure Decision (final, binding).

## Decision

**OGA-NLL-R0 = CLOSED / VERIFIED 🔒** — effective immediately, pursuant to:

1. `docs/compiler/MIR_NLL_R0_CONTRACT_AND_EVIDENCE_REPORT.md` — Contract + Evidence report (15 required sections, AC-NLL-1..12) delivered per the OGA-NLL-R0 work authorization.
2. `docs/compiler/MIR_NLL_R0_CONTRACT_AND_EVIDENCE_REPORT_CLOSURE_REVIEW.md` — Team-1 role Closure Review: PASS, after read-only re-verification of every load-bearing citation against the frozen working tree (5 report-text citation-precision fixes; zero source edits).
3. This Lead decision: **no Correction WP is opened.** The decisive reason is NOT that NLL is now implemented — it is the opposite: R0 precisely proved the current authority boundary and prevented any claim of an NLL that does not exist.

## Basis (accepted by Lead as final)

- **OGA-NLL is not a production authority — proven.** No legal region/lifetime engine exists today; `region: 0` in `arena_to_mir.rs:2708` confirms it.
- **Correct verdict on the current path is `Unavailable`** — never a fabricated Accept, never a fabricated Reject (`ownership_gate.rs:35`, `:39-42`, `:611-624`).
- **One-MIR invariant verified** — `main.rs:866-870` pointer assert proves the GVN deep clone is NOT a second production MIR path (`mir_optimize.rs:870`, `pass_manager/mod.rs:166-168`).
- **BORROW → NLL remains record-supply only**, without granting NLL authority over UAM or MOVE.
- **UAM and MOVE remain independent** — no new authority cycle.
- **The oracle plays no part in the production verdict** — `oracle_consulted` is always `false` (`ownership_gate.rs:313,:1334,:1589`; fence test `:2119-2124`).
- **The five corrections are report-only** and do not change the source baseline.
- **No closure-blocking issue remains** for closing R0.

## Status of OAD-1..7

**OAD-1..7 are NOT reasons to keep R0 open.** They are Architectural Open Decisions to be resolved when a future NLL-related WP is opened. They must not today be converted into implementation, nor into a pseudo-closure.

```
OGA-NLL-R0
├── Contract                  ✅ CLOSED
├── Evidence                  ✅ VERIFIED
├── Authority boundary        ✅ VERIFIED
├── One-MIR                   ✅ VERIFIED
├── Safety separation         ✅ VERIFIED
├── Production NLL engine     ❌ NOT CLAIMED
└── Future OAD-1..7           🔒 OPEN / DEFERRED
```

## Global ownership-gate state

| Obligation | Status |
|---|---|
| OGA-UAM | CLOSED / VERIFIED 🔒 |
| OGA-MOVE | CLOSED / VERIFIED 🔒 |
| OGA-BORROW | CLOSED / VERIFIED 🔒 |
| OGA-NLL | **LOCKED 🔒 — R0 Contract+Evidence CLOSED / VERIFIED** (now) |
| OGA-DROP | LOCKED 🔒 |
| OGA-DBLFREE | LOCKED 🔒 |

Three production-grade detectors closed (UAM + MOVE + BORROW); the fourth obligation's R0 contract-and-evidence phase closed with the production engine NOT claimed.

## Operational consequence (binding)

**R0 is officially closed.** There is currently:

- No Correction WP
- No implementation WP
- No NLL engine work
- No region/lifetime implementation
- No modification to `arena_to_mir`
- No modification to `ownership_gate`
- No modification to MIR
- No team reopening

Reaching an NLL production engine later requires an **independent opening decision** built on OAD-1..7 (canonical region-identity producer; evidence-grade liveness channel; obligation scope; region semantics; clean-room reuse policy; OwnershipInput region/outlives transport; enforcement point).

## Architectural separation (final)

```
R0 = proof of current NLL boundaries and the soundness of NLL's architectural slot,
     NOT an NLL implementation.
```

**OGA-NLL-R0: CLOSED / VERIFIED 🔒**

**STOP** — record complete. No commit issued; working tree source unchanged by this phase.