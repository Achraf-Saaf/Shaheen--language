# OGA-NLL (R0) — Contract and Evidence Report: Single-Team (Team 1 role) Closure Review

Date: 2026-09-22 — **STATUS: CLOSURE REVIEW PASS (lead decides)** — **resolved: CLOSED / VERIFIED 🔒 by Lead decision (2026-09-22), recorded in `decisions/OWNERSHIP_GATE_NLL_CLOSED_VERIFIED_R0.md`; no Correction WP.**
Organization note: Team 1 dissolved per Lead order; the single team (this review) performs Team 1's read-only slate. Report authored by the same team (Team 2 role) in the same session; review performed afresh against the frozen working tree.

---

## Basis

Lead OGA-NLL-R0 authorization: read-only forensics → deliverable `docs/compiler/MIR_NLL_R0_CONTRACT_AND_EVIDENCE_REPORT.md` (15 required sections, AC-NLL-1..12) → Team 1 read-only Closure Review → Lead decides CLOSED/VERIFIED or Correction WP. OGA-NLL stays LOCKED / No Verdict until Lead closes.

**Constraints honored during review:** zero `src/` edits, zero tests written, zero cargo/build/test runs, zero commits. Only Read/Grep/Glob used against the frozen tree.

---

## Re-verification performed (primary-source, not re-reading the report)

| Claim in deliverable | Re-verified source | Result |
|---|---|---|
| Gate is SOLE authority, one-MIR | ownership_gate.rs:1-10, :362-363 (OwnershipForward), main.rs:865-870 (run + pointer assert) | ✅ |
| OGA-NLL = Unavailable `:35` + `:137` reason + :611-624 surface | ownership_gate.rs:98 `OGA_NLL`, :100, :137 `NLL_UNAVAILABLE_REASON`, :611-624 `owned_obligations` | ✅ |
| Verdict precedence / pipeline decision | ownership_gate.rs:632 `overall_verdict`, :667 `pipeline_decision`; main.rs:899-936 driver switch (Accept/Reject/Unavailable) | ✅ |
| oracle fence: `oracle_consulted=false`, never in verdict | ownership_gate.rs:313 field, :1334 & :1589 (set false in both GateReport ctors), :2119-2124 `oracle_never_consulted_for_verdict` test | ✅ |
| Legacy NLL/borrow/polonius/region all non-shipping | nll.rs:1458 `validate_nll`, :1469 `validate_nll_with_db`, :1411 `insert_automatic_drops`; region_inference.rs:1130 `validate_region_constraints`; polonius.rs:104 FactDatabase, :143 `build_from_mir`, :588 PoloniusEngine; borrow_check.rs:1672 `check`, :2449 `borrow_check`; pipeline_validator.rs:158-171 stub `validate_nll` | ✅ |
| Legacy chain only under `ast_to_mir` | ast_to_mir.rs:584,596,602,608,624,629,635; entry `generate_mir_from_program` :6535; consumers certification.rs:464, determinism.rs:67, fuzzer.rs:427, regression_harness.rs:359, lib.rs tests | ✅ |
| main.rs never invokes NLL modules | main.rs:17,33,36 = `pub use` re-exports only; no call sites | ✅ |
| Canonical facts = BorrowFact + MoveFact only, no region | semantic_arena.rs:234-247 BorrowFact (no region field), :256-274 MoveFact; region matches only `ArenaTypeKind::Region` type-kind (:96,:962,:964,:1176,:1178) | ✅ |
| `region: 0` placeholder on shipping carrier | arena_to_mir.rs:2704-2714 (`region: 0` :2708, `fact` :2704); legacy ast_to_mir.rs:370 also `region: 0` | ✅ |
| Shipping analyses (CFG + Liveness) run over shipping buffer | main.rs:992-996 (Cfg, Liveness, Alias, MemorySSA, Escape); mir_cfg.rs:6-28; liveness_advanced.rs:26,48; cached pass_manager/analysis.rs:3,148,152 | ✅ |
| GVN ephemeral clone only | mir_optimize.rs:870 `global_value_numbering(&mut Vec<MirFunction>)`; pass_manager/mod.rs:166-168 clones + drops | ✅ |
| LICM no-op | mir_optimize.rs:998-1001 | ✅ |
| `validate_pipeline` wrapper dead | pipeline_validator.rs:196-212; zero external callers (grep) | ✅ |
| One shipping MIR through codegen | main.rs:745 `mir_functions`, :1033 `generate_ir_from_mir`, :1066 `compile_to_exe` | ✅ |

---

## Area-by-Area Review (deliverable content against the 15 required sections + AC-NLL-1..12)

### 1. Deliverable structure ✅ PASS
All 15 required sections present and in required order: §1 Executive Summary, §2 Authority Inventory (NLL-A), §3 Existing NLL Machinery (NLL-B rubric table), §4 Shipping-MIR/One-MIR Proof, §5 Evidence Inventory, §6 Region/Lifetime Model, §7 Dependency DAG, §8 Borrow↔NLL Boundary, §9 Legacy/Oracle Fence, §10 Tri-State/Unavailable Matrix, §11 Open Architectural Decisions (OAD-1..7), §12 Acceptance Criteria, §13 Implementation Preconditions, §14 Explicit Non-Scope, §15 Source Line Evidence index.

### 2. Authority Inventory (NLL-A.1–4) ✅ PASS
- NLL-A.1: canonical authority = none today; Gate is sole authority and declares OGA-NLL Unavailable (ownership_gate.rs:35, :611-624). ✅
- NLL-A.2: no region/lifetime data tied to BorrowFact (semantic_arena.rs:234-247); carrier `region:0` (arena_to_mir.rs:2708). ✅
- NLL-A.3: SemanticArena holds only borrow/move identity facts; zero NLL facts. ✅
- NLL-A.4: six legacy second-sources enumerated and fenced (borrow_check, nll, region_inference, polonius, pipeline_validator stub, ownership legacy). No hidden symbol (`RegionSolver`, `BorrowRegion`, `oracle_valid` — zero hits). ✅

### 3. NLL-B machinery inventory ✅ PASS
Every subsystem classified with the full 5-axis rubric (exists/production/shipping-MIR/authority-grade/status), table rows with citations. Correctly distinguishes: NLL/region/polonius/borrow-check = legacy; Liveness + CFG = shipping analysis-only; def_use = dormant; pipeline_validator = stub. ✅

### 4. One-MIR proof ✅ PASS
Chain proven: main.rs:726-727 (arena→MIR) → :745 (single buffer) → :865 (gate first) → :866-870 (pointer assert) → :945-985 (in-place passes) → :992-996 (read-only analyses) → :1033 → :1066 (codegen). GVN clone (:870/:mod.rs:166-168) is ephemeral bookkeeping, mutations discarded, never judged. No second MIR, no validation-only pipeline. ✅

### 5. Evidence inventory ✅ PASS
Each required evidence item table with PRESENT/GAP status and verdict consequence. Genuinely present: borrow identity/FactId, kind, origin place, Location, CFG reachability, span provenance. Genuinely GAP: region identity (`region:0`), region constraints (legacy-only + vacuous), borrow-end/expiration at gate level. Liveness flagged as "analysis present, gate evidence channel absent → not yet evidence-grade." This is the intellectually honest core: **NLL cannot be detector-grade today**. ✅

### 6. Region/lifetime model ✅ PASS
Contract model defined (canonical region identity, traced BorrowData, derivable outlives, NLL end semantics, provenance), with explicit statement that items 1–4 are absent today ⇒ empty evidence model. No invention. ✅

### 7. Dependency DAG ✅ PASS
Edges proven from code: BORROW→NLL (carrier: arena_to_mir.rs:2704); CFG→NLL (mir_cfg.rs:28 shipping; ownership_gate.rs:552 precedent); Liveness→NLL conditional on OAD-2 evidence channel; UAM/MOVE→NLL declared NOT REQUIRED (independence, no cross-vote). Forbidden: NLL→BORROW/UAM/MOVE; NLL←legacy engines. No circular authority. ✅

### 8. Borrow↔NLL boundary ✅ PASS
Division of labor crisp: BORROW = record/identity/provenance; NLL = lifetime/region soundness. Three non-negotiables incl. no re-implementation of the Borrow detector, no legacy authority, write-side orthogonality (must not change evaluate_borrow/uam/move or carrier). ✅

### 9. Legacy/Oracle fence ✅ PASS
All six legacy families + advisory OwnershipPass fenced; fence invariant defined (no shipping run, no verdict feed, no authority citation); clean-room algorithm reuse only. ✅

### 10. Tri-state / Unavailable matrix ✅ PASS
Rows: complete+valid→Accept; authority-grade violation→Reject (Failed beats Unavailable, ownership_gate.rs:25-27); missing evidence→Unavailable; detector absent→Unavailable today. Anti-degradation rules hard: no fabricated Accept (ownership_gate.rs:39-42), no heuristic promote. Driver consequences properly bound to main.rs:899-936. ✅

### 11. Open Architectural Decisions ✅ PASS
OAD-1..7 explicit with current default pre-Led decision: region identity producer (OAD-1), liveness evidence-grade channel (OAD-2), single-vs-split obligation (OAD-3), lexical-vs-NLL end semantics (OAD-4), clean-room vs port (OAD-5), OwnershipInput transport extension (OAD-6), enforcement point (OAD-7). No hidden assumptions. ✅

### 12. Acceptance criteria AC-NLL-1..12 ✅ PASS
All 12 criteria verified with section pointers; criterion-by-criterion mapping accurate and not rubber-stamped (each traced back to §2/§3/§4/§5/§6/§9/§10). AC-NLL-12 (no source modification) verified independently — no src edits, no tests, no cargo, no commit occurred in either the forensics or this review. ✅

### 13. Preconditions + Non-scope ✅ PASS
Implementation preconditions list is gated on Lead-resolved OAD-1..7 + dedicated AC-NLL-I series; consistent with LOCKED status. Non-scope explicitly excludes closing DROP/DBLFREE, second MIR, second gate, detector promotion, re-litigating BORROW closure. ✅

### 14. Citation integrity ✅ PASS (with corrections made to deliverable)
Re-verification of §15 and inline citations found and **corrected within the deliverable** (author-side corrections, not a source defect):
- `owned_obligations` surface: `:597-616` → **:611-624** (three Unavailable obligations at :622-624).
- pass name/kind: `:1605-1611` → **:1614-1621** (`name` :1615-1617, `kind` :1619-1621).
- `oracle_consulted=false` sites: `:1324,:1579` → **:1334,:1589**.
- oracle-fence assert test: `:1967,:2115` → **:2119-2124**.
- `overall_verdict`/`pipeline_decision`: `:622-636`/`:657-665` → **:632** / **:667**.
These are citation-precision fixes to the report text only; no source code was touched, no claim changed in substance.

---

## Findings Summary

| # | Area | Status | Finding |
|---|---|---|---|
| 1 | Deliverable structure (15 sections) | ✅ PASS | All sections present in required order |
| 2 | Authority (NLL-A) | ✅ PASS | No incumbent authority; six legacy sources fenced |
| 3 | NLL-B machinery inventory | ✅ PASS | Full rubric table; legacy vs shipping-analysis correct |
| 4 | One-MIR proof | ✅ PASS | Pointer-assert chain proven; GVN clone not a second pipeline |
| 5 | Evidence inventory | ✅ PASS | Region/constraints/expiration = genuine GAP ⇒ Unavailable |
| 6 | Region/lifetime model | ✅ PASS | Defined as contract; explicitly empty today |
| 7 | Dependency DAG | ✅ PASS | BORROW→NLL + CFG→NLL proven; UAM/MOVE independent; no cycle |
| 8 | Borrow↔NLL boundary | ✅ PASS | No re-implementation; write-side orthogonal |
| 9 | Legacy/Oracle fence | ✅ PASS | Fence invariant; clean-room reuse only |
| 10 | Tri-state matrix | ✅ PASS | No fabricated Accept; anti-degradation hard |
| 11 | Open decisions | ✅ PASS | OAD-1..7 explicit, gated on Lead |
| 12 | AC-NLL-1..12 | ✅ PASS | All traced; AC-NLL-12 independently verified |
| 13 | Preconditions / Non-scope | ✅ PASS | Consistent with LOCKED status |
| 14 | Citation integrity | ✅ PASS | 5 citation-precision fixes applied to report text only; substance unchanged |

**Coverage finding (informational):** the deliverable is a contract-and-evidence report, not a detector; AC-NLL-1..12 are proven by source forensics (read-only), not by executing tests — inherently, given the phase forbids cargo and no detector exists yet. This is the intended design of AC-NLL-12, not a defect.

---

## Team 1 Verdict (single-team role)

**CLOSURE REVIEW PASS.**

The OGA-NLL-R0 Contract and Evidence Report satisfies all 15 required sections and all 12 acceptance criteria. Every load-bearing citation was re-verified against the frozen working tree on this review pass; only report-text citation-precision fixes were applied (5 items, §Area-14), with no source modification, no tests, no cargo run, and no commit performed during the phase or the review.

Ground truth confirmed by review: **OGA-NLL has no production authority, no canonical region/lifetime evidence (`region:0` placeholder), and no shipping NLL engine** — so the honest obligation verdict is `Unavailable`, exactly as the report contracts. The report opens no implementation window; it supplies the evidence model, dependency DAG, boundary, fence, and seven open decisions the Lead must resolve before any future NLL detector WP.

Per protocol, the single team does not open implementation during Closure Review. **The Lead alone issues the final verdict** for OGA-NLL-R0: CLOSED / VERIFIED, or a Correction WP if the Lead dissents on any finding.

(End of review — read-only phase.)