# OGA-NLL R1 — Implementation Evidence Report (R0)

> Status: **CLOSED / VERIFIED 🔒** — official closure ruling by the user on
> 2026-09-23. Scope confinement confirmed, acceptance criteria E1–E8 held,
> no scope expansion. Implementation window CLOSED; OGA-NLL R1 FROZEN.
> Authority: opened ONLY by the explicit user command **"ابدأ"**, and ONLY as a
> separate Implementation WP over the APPROVED / FROZEN contract
> `OWNERSHIP_GATE_OGA_NLL_CONTRACT_AND_EVIDENCE_PLAN_R0.md`.
> Toolchain: GNU (`A:\wtd\wtd\w64devkit\bin` on PATH), `--offline`.

---

## 1. WP Scope, Authority, Acceptance (fixed BEFORE any code)

| Item | Content |
|---|---|
| **WP name** | OGA-NLL R1 Implementation WP |
| **Baseline (literal, frozen)** | `docs/compiler/decisions/OWNERSHIP_GATE_OGA_NLL_CONTRACT_AND_EVIDENCE_PLAN_R0.md` — no redesign, no scope expansion |
| **Authority** | 1) OGA-NLL R1 CONTRACT APPROVED / FROZEN 🔒; 2) explicit "ابدأ" |
| **Defect class (exclusive)** | ONLY: *borrow يتجاوز نهاية عمر تخزين الـ target* |
| **Authority for truth** | NEW `DataflowAnalysis` type in NEW module, gate-owned, over shipping MIR |
| **Out of scope (explicit)** | region inference (R1); DROP; DBLFREE; P1-B engine modification; producer modification; P1-C snapshot behavior |
| **Acceptance criteria** | A1: verdicts assignable to the defect class only (Satisfied / Unavailable / Failed); A2: gap ⇒ Unavailable, never fabricated; A3: `OGA-NLL = Satisfied` alone does NOT imply `Overall = Accept`; A4: oracle never consulted for the verdict; A5: all frozen baselines stay green; A6: evidence reproducible `--offline` |
| **Stopping rule** | Implementation evidence report submitted → **STOP** for closure review; no auto-transition to next phase |

## 2. Deliverables

- `src/detector_nll.rs` (NEW): `NllViolation`, `NllAnalysisResult`, `NllState`,
  `NllAnalysis: DataflowAnalysis`, `analyze_nll(&MirFunction)`.
  - Single stepping source (`apply_instruction` / `apply_terminator` with a sink)
    is shared verbatim by the lattice `transfer` and the evidence pass; a fixpoint
    and a violation can never diverge.
  - `L ∉ live` at a program point ⇒ storage dead on **every** path (may-live union
    lattice) ⇒ sound violation. Targets with NO StorageLive/StorageDead marker are
    `uncovered` ⇒ evidence gap (gate reports Unavailable, never fabricated).
  - `emit_gap = func.borrows.len() > emitted_borrow_assigns` closes the gap between
    self-referential borrow records and actual `Rvalue::Borrow` emissions.
- `src/lib.rs`: `pub mod detector_nll;` registered after `pub mod dataflow;`.
- `src/ownership_gate.rs` (seam only — P1-B engine untouched):
  - `pub const OGA_NLL_VIOLATION: &str = "OGA-NLL-VIOLATION";`
  - `NllOutcome { verdict, checked, uncovered_count, violation_count, locations, diagnostics }`
    from `evaluate_nll(&[MirFunction])` (Failed ⇒ violations, Unavailable ⇒
    uncovered>0 or emit_gap, else Satisfied).
  - `evaluate` step **2f**; `owned_obligations(_)` gained the 5th `ObligationVerdict`
    parameter (the old literal `unavailable_obligation(OGA_NLL, …)` seam is gone).
  - `GateReport` new fields: `nll_checked`, `nll_uncovered_count`,
    `nll_violation_count`, `nll_locations` (+ `no_verdict` zeros).
  - Module doc updated: obligation table, "two deeper obligations (DROP/DBLFREE)",
    and the R1 acceptance correction (§8).

## 3. Live Evidence (all captured `--offline`, GNU build)

| # | Evidence | Command | Result |
|---|---|---|---|
| E1 | Legal anchor (compile + linkage) | `cargo check --offline` | **EXIT 0** |
| E2 | Detector unit tests (E1, E2, E3, E5, E8, borrow-rebinding, call-arg/return crossing) | `cargo test --offline --lib detector_nll` | **7 passed / 0 failed** |
| E3a | OGA-NLL wire-in + **updated seam-pinning** (`contract_12_obligation_surface_is_explicit`, `pristine_fixture_never_fabricates_accept`) | `cargo test --offline --lib ownership_gate` | **53 passed / 0 failed** |
| E3b | New gate-level AC (end-to-end over golden MIR): crossing⇒Reject, Satisfied≠Accept, missing-markers⇒Unavailable | same run | `ac_nll_storage_dead_crossing_rejects_with_concrete_evidence`, `ac_nll_satisfied_does_not_imply_overall_accept`, `ac_nll_missing_markers_is_unavailable_not_satisfied` all **ok** |
| E4 | Oracle isolation | `grep` on `detector_nll.rs` + code audit | `detector_nll.rs` has **zero** references to `ownership_gate`; legacy `nll.rs` / `region_inference.rs` / `polonius.rs` / `borrow_check.rs` are never consulted for the verdict |
| E5 | Gap ⇒ Unavailable, never fabricated | `e5_unmarked_target_is_evidence_gap_not_verdict` + `ac_nll_missing_markers_is_unavailable_not_satisfied` | **ok** (uncovered target; `nll_checked == 0`, `nll_violation_count == 0`) |
| E6 | §8 acceptance correction | `ac_nll_satisfied_does_not_imply_overall_accept` | **ok** (OGA-NLL Satisfied, overall stays Unavailable via DROP/DBLFREE) |
| E7 | Frozen-baseline integrity | `--lib dataflow` (P1-B engine), `--test ownership_type_safety`, `--test ownership_edge_cases` | **15/15**, **32/32**, **32/32** |
| E8 | Release criteria vs §1 acceptance | full battery above | **all 6 criteria met** |

The two seam-pinning tests had to be updated because the seam literally *is*
OGA-NLL's delivery point: obligations[4] changed from a literal-Unavailable stub
to a computed `Satisfied` (and the unconditional `Unavailable` loop now runs over
`obligations[5..]`). `ac_borrow_canonical_borrow_is_bound_and_satisfied` still
passes unchanged — the overall verdict remains Unavailable, driven solely by the
still-undetectable DROP/DBLFREE obligations.

## 4. Status Update

| Item | Status |
|---|---|
| P0 | CLOSED / VERIFIED 🔒 |
| P1-A | CLOSED / VERIFIED 🔒 |
| P1-B | CONTRACT APPROVED / implementation track |
| **OGA-NLL R1** | **CLOSED / VERIFIED 🔒** (official closure, 2026-09-23) |
| OGA-DROP-R0 | CLOSED / VERIFIED 🔒 |
| DBLFREE | LOCKED 🔒 |

Pre-existing unrelated `--all-targets` failures (`e10_collection_contracts.rs`,
`e19_option_result_contract.rs`) are excluded from this WP's evaluation, as before.

## 5. STOP

Sufficient and reproducible evidence for R1 closure has been produced. Per the
contract's stopping rule, this report pauses the WP for **closure review**.
The next phase (if any) will open only on explicit instruction and shall be a
separate WP with its own scope/authority/acceptance.