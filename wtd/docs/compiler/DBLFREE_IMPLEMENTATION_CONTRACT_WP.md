# OGA-DBLFREE — Implementation Contract Work Package

**WP type:** Contract / Scope Reconfirmation (READ-ONLY). **NOT** an implementation window.
**Author:** Single team (one team per Lead directive "ستكون فريق واحد").
**Date:** 2026-09-23 (session date).
**Command (Lead, verbatim):** `AUTHORIZE — OGA-DBLFREE CONTRACT REACTIVATION / SCOPE RECONFIRMATION`. Contract + scope ONLY. No implementation.
**Status:** **APPROVED / RATIFIED / FROZEN 🔒 by Lead decision (2026-09-23)** — `CONTRACT APPROVED`; recorded in `decisions/OWNERSHIP_GATE_DBLFREE_CONTRACT_APPROVED_RATIFIED_FROZEN.md`. The Lead ratified the authority chain, the DROP→DBLFREE re-examination (evidence availability ≠ evidence sufficiency), the three-level meaning, the legal-evidence model, the implementation boundary, and AC-DBLFREE-1..12 as Contract Criteria (`AC-DBLFREE-I-1..12` = Future Implementation Acceptance Criteria). Binding supplementary points fixed at approval: (a) the detector must run a **state-transition model** (Uninitialized → Initialized → Consumed → (reinitialize) → Initialized → Destroyed) with illegal transitions Destroyed→Drop / Consumed→Drop / Uninitialized→Drop and legal Consumed→Initialized→Drop; (b) "every feasible CFG path" must be disambiguated at implementation into **CFG-reachable (conservative model A)** vs **semantic-feasibility (model B)** — no feasibility analysis may be invented inside DBLFREE without an independent contract; (c) OAD-B-2 re-scored **PROVEN / CLOSED as NON-AUTHORITATIVE FENCE** (not UNAVAILABLE); (d) **OAD-B-3(d) + OAD-B-4 = hard pre-implementation contract gates** — no whole-local assumption, the truth of `move_records`/`canonical_move`/`Place`/`Projection` must be read then R1/R2 declared whole-place, projection-aware, or bounded. **This approval authorizes no source change and opens no implementation window; DBLFREE implementation stays LOCKED 🔒 — NOT AUTHORIZED.**
**Primary reference (frozen, unchanged):** `docs/compiler/DBLFREE_R0_CONTRACT_AND_EVIDENCE_REPORT.md` + its Closure Review.
**Mandatory new reference (frozen):** **OGA-DROP-I = CLOSED / VERIFIED / FROZEN 🔒** (Lead, 2026-09-23) — `docs/compiler/decisions/OWNERSHIP_GATE_DROP_I_IMPLEMENTATION_EVIDENCE_REPORT_R0.md`.
**Phase constraint honored:** READ-ONLY. No `src/` edits, no tests, no cargo/build/test runs, no commit. All citations below verified by direct Read/Grep this session.

---

## 1. Purpose & Lineage

OGA-DBLFREE-R0 (closed/verified 🔒, 2026-09-22) established that **no canonical drop-schedule evidence existed** on the shipping path — the DBLFREE reason precondition ("drop-fact + CFG exactly-once-drop evidence", `ownership_gate.rs:182-183`) was unmet — and left **OAD-B-1..5** open, DBLFREE **LOCKED**, with the DROP→DBLFREE ordering ratified.

That precondition has now been **rebuilt and frozen**: OGA-DROP-I (CLOSED / VERIFIED / FROZEN 🔒) delivered and locked the drop scheduling evidence on the shipping MIR. This WP reactivates DBLFREE at **contract level only**: it re-establishes the authority chain, re-examines the DROP→DBLFREE dependency (proving evidence *availability* — never pre-judging *sufficiency*), pins down precisely what double-free/drop-exactly-once means, re-scores OAD-B-1..5, and re-validates AC-DBLFREE-1..12 against the current tree — marking obsolete wording explicitly, never deleting it silently. No implementation may follow from this document alone.

---

## 2. Authority Chain (rebuilt — DBLFREE creates NO new authority)

```
SemanticArena  (MoveFact / BorrowFact / type_prop_map — canonical truth)
      │
      ▼
ArenaToMir  (drop_all_active_locals — the SOLE shipping drop-issuance site,
             carries MirDropRecord 1:1 with every emitted Instruction::Drop)
      │
      ▼
MIR  Move evidence (move_records, canonical_move)  +  Drop evidence (drop_records, MirDropRecord)
      │
      ▼
Ownership Gate  (SOLE production verdict authority — single evaluate, single pass)
      │
      ▼
OGA-DROP  (CLOSED / VERIFIED / FROZEN 🔒 — consumes Move truth, E-1 classifier; produces the SCHEDULE)
      │
      ▼
OGA-DBLFREE  (THIS contract — consumes the frozen schedule + Move truth + CFG; proves exactly-once)
      │
      ▼
Accept / Reject   (single verdict path, Failed > Unavailable > Accept)
```

- The gate remains the **sole** verdict authority (`ownership_gate.rs`, pass `ownership-gate`; run `main.rs` at gate-first on the single shipping buffer).
- DBLFREE is **one more gate-owned obligation slot** inside the existing `evaluate` (next to UAM/MOVE/BORROW/NLL/DROP), exactly as OGA-DROP-I added exactly one obligation and one `evaluate_drop`. **No second pass, no second gate, no parallel authority.**
- All legacy/oracle/defense machinery (Sec. 9 fence of DBLFREE-R0) stays fenced, unchanged: `ownership.rs`, `ownership_pass`, `ownership_context`, `def_use`, `polonius`, `nll` drop helpers, `drop_elaboration`, `move_tracking` (algorithm reference only), `liveness_advanced::compute_drop_tracking` (zero shipping callers), `security_validator.rs:155-160` (INV-SEC-12 stub), and the codegen/runtime null-guard (`mir_to_ir.rs`, `runtime.c:800-805`). None may feed a verdict or be cited as authority.

---

## 3. Dependency Re-Examination — DROP → DBLFREE (evidence availability PROVEN; sufficiency NOT claimed)

### 3.1 What was missing in DBLFREE-R0 (§5 gap rows) → what exists today (OGA-DROP-I FROZEN)

| Evidence item | DBLFREE-R0 status | Now (OGA-DROP-I FROZEN) | DBLFREE verdict implication |
|---|---|---|---|
| **Canonical drop schedule (which value is dropped where)** | **EVIDENCE GAP** — no `drop_records`, no DropFact | **PRESENT** — `MirDropRecord` (`mir.rs:342-358`) + `MirFunction.drop_records` (`mir.rs:599`, `:693`), appended 1:1 by `drop_all_active_locals` at the sole shipping site (`arena_to_mir.rs:685-723`, carrier `:707-717`), covering all five sweep emitters (`:1191,:2106,:2190,:2312,:3644`) | **Prerequisite MET as evidence availability.** The schedule OAD-D-2 hypothesized now exists and is frozen. |
| **Drop provenance / drop-fact** | **EVIDENCE GAP** — `Instruction::Drop` no kind/fact | **PARTIAL (honest gap)** — records carry `fact: Option<FactId> = None` reserve; provenance = (presence-aware classifier binding + emission `Location`) per OGA-DROP-I (E-3). No `FactId` binding yet. | Not a blocker per DROP-I design; DBLFREE consumes location + classifier binding. |
| **Canonical needs-drop classifier** | **GAP / dangling** — `is_drop` populated, zero consumers | **PRESENT as authority** — `TypePropertyMap::need_drop` tri-state (`type_properties.rs:152-171`, `DropClass` `:85-103`), consumed by `evaluate_drop` | E-1 available; unregistered ⇒ Unavailable (G1), carried. |
| **Move-out truth** | PRESENT (canonical) | **PRESENT (unchanged)** — `move_records` + `canonical_move`; OGA-MOVE closed/verified | Available to DBLFREE; consumed, never re-derived (INV-D-B-2). |
| **CFG path order** | PRESENT (shipping `MirCfg`) | **PRESENT (unchanged)** — `MirCfg` on the buffer; gate-side `build_cfg` precedent | Available; required for "per path". |
| **Exactly-once seed (legacy MoveData)** | PRESENT-as-seed (non-shipping) | **Unchanged, still fenced** — DROP-I did **not** adopt it; algorithm reference only | Not legal evidence (INV-D-B-4). |
| **Runtime free-safety credit (freed-set)** | **EVIDENCE GAP** — `shahin_free` (`runtime.c:800-805`) NULL-guard only, no freed-set | **UNCHANGED GAP** | Needed only for *runtime free-safety* claims — which are **out of the detector's scope**; not evidence for the MIR-level invariant (Sec. 4). |
| **Codegen null-guard discipline** | defense-in-depth | **Unchanged defense** (`mir_to_ir.rs`; `runtime.c:800-805`) | **Never evidence, never verdict** (INV-D-B-4). |

### 3.2 What has NOT been proven (explicit, per command — no premature sufficiency)

OGA-DROP-I's detector proves **drop SCHEDULING integrity** within its static-emission boundary:
1:1 record↔emission audit, presence-aware classification, same-sweep statement-ordered exactly-once, and missing-drop of classified locals — over the **whole-place, same-swEEP-block** model, with the established lemma that each shipping top-level function ends in exactly one terminal sweep per path.

This is **not yet** a DBLFREE proof, because DBLFREE must additionally:
1. **Cross-block / CFG-path** reasoning: "per feasible path" across branches, merges, and multiple return blocks — beyond the single-sweep lemma;
2. **Fix the violation set + Place granularity** (OAD-B-3/4): whole-place vs field/projection, never-initialized values, destructor-bearing values;
3. **Bind the classifier and move truth per path** so a moved-from representation freed again on a reachable path is a definite violation — this is where DBLFREE's exactly-once *destruction* claim lives, distinct from OGA-DROP's *scheduling* claim.

**Therefore:** the DROP→DBLFREE dependency is now **evidence-satisfied at the availability level** (the formerly-missing schedule channel exists, is canonical, and is frozen). Whether that evidence **suffices** to prove exactly-once destruction is **open** and is precisely the contract this WP fixes (Sec. 4-7) for a future implementation WP. No implementation follows from this document.

---

## 4. What DBLFREE Actually Means (three distinct levels — never conflated)

The command requires a precise separation:

1. **DROP scheduling** (what OGA-DROP, CLOSED/VERIFIED/FROZEN, proves): the emitted scope-exit `Drop` instructions correspond 1:1 to a presence-aware-classified schedule; same-sweep double-drop and missing-drop Reject; emitter semantics untouched. It does **not** claim runtime safety and does not model destructor effects or field granularity.
2. **Exactly-once destruction proof** (what OGA-DBLFREE must prove): for **every locally-initialized owned value representation**, on **every feasible CFG path** reaching scope exit / a return terminator, the free implied by the schedule is executed **at most once** — a second drop of the same representation on the same path (without an intervening reinitialization) is a **double-free violation**, and a drop of a representation already consumed by a move on the path is a **moved-out double-destruction violation**.
3. **Runtime free safety** (what the codegen NULL-discipline + `shahin_free` provide as **defense only**): a moved-from or dropped slot is nulled by construction, so a later drop becomes a NULL-free; the runtime re-guards NULL (`runtime.c:800-805`) but has **no freed-set** — a second `free()` of the same *non-null* pointer still reaches libc `free()` twice (undefined behavior). This is **emergent runtime neutralization, never a Gate proof, never a verdict input.**

### 4.1 The legal evidence that "a resource is dropped exactly once"

At the MIR level, the **only** legal evidence is the frozen canonical channel over the **single shipping buffer** (gate-first position, `main.rs`: one-MIR asserted; DROP-I already verified live on it):

```
Exactly-once.resource ≡
   E-2  (MirDropRecord drop schedule: place, ty, Location, terminal, fact)   — given
 ∧ E-4  (move_records ∧ canonical_move consumption truth)                    — given
 ∧ E-5  (shipping MirCfg path order over the same buffer)                    — given
 ∧ E-1  (TypePropertyMap::need_drop presence-aware classification)           — given
adjudicated ONLY by the OGA-DBLFREE gate-owned obligation.
```

Anything else is **not legal evidence** for the verdict: runtime NULL guards, `shahin_free`'s behavior, a freed-set (if ever built), legacy `MoveData` duplicate-`MoveOut`, AST `can_drop_variable`, codegen layout, `security_validator` INV-SEC-12.

---

## 5. Invariants (hard rules a DBLFREE detector must satisfy)

| # | Invariant | Formal statement | Source of obligation |
|---|---|---|---|
| INV-D-B-1 | **Single authority, single buffer** | DBLFREE judges the same shipping MIR buffer at gate-first position that OGA-DROP-I already judged (one-MIR assert); it never reads a second MIR, never runs post-transform, never reconstructs drops. | DROP-I INV-D-I-1, AC-DROP-I-3; DBLFREE-R0 §4 |
| INV-D-B-2 | **Consume, never re-derive** | DBLFREE takes the schedule (`drop_records`), move truth (`move_records`/`canonical_move`) and classifier (`need_drop`) as given; a missing record ⇒ Unavailable. It may not re-validate OGA-DROP/MOVE or synthesize records. | DROP-I INV-D-I-4; no-fabrication ceiling |
| INV-D-B-3 | **Exactly-once per representation per feasible path** | On every feasible CFG path each initialized owned representation is dropped at most once; a second drop without a reinitialization, or a drop of a move-consumed representation, is a violation (within the OAD-B-3 boundary). | DROP-I INV-D-I-5 carried to CFG level; DBLFREE-R0 §6 |
| INV-D-B-4 | **No runtime reliance** | Codegen null-guard (`mir_to_ir.rs`), `shahin_free` (`runtime.c:800-805`), INV-SEC-12 stub and any freed-set never act as input evidence; the proof is over `Instruction::Drop` + move records + CFG only. | DBLFREE-R0 §6.5, §9 fence |
| INV-D-B-5 | **Write-side orthogonality** | Implementing DBLFREE must not change `evaluate_uam`/`evaluate_move`/`evaluate_borrow`/`evaluate_nll`/`evaluate_drop`, the carrier, the emitter (`arena_to_mir.rs:685-723`), codegen, runtime, or any closed detector. | DROP-I INV-D-I-6; DBLFREE-R0 §8.3 |
| INV-D-B-6 | **Honest tri-state** | Missing/unbindable evidence ⇒ Unavailable (never Accept-on-inference); authority-grade violation ⇒ Reject (Failed beats Unavailable); complete+valid ⇒ Satisfied. Single verdict path. | DROP-I INV-D-I-8; DBLFREE-R0 §10 |
| INV-D-B-7 | **Boundary discipline** | UAD/dangling (NLL), destructor side effects, runtime/freed-set safety, allocator behavior, concurrency, region inference are out of scope; cross-block exactly-once starts from the frozen static-emission schedule. | DROP-I §5; this WP Sec. 8 |

---

## 6. Dependencies (re-scored)

| Dependency | Status | Evidence |
|---|---|---|
| `DROP → DBLFREE` | **PROVEN (frozen prerequisite)** — schedule evidence now exists and is CLOSED/VERIFIED/FROZEN | `drop_records`/`MirDropRecord` (`mir.rs`), carrier (`arena_to_mir.rs`), `evaluate_drop` (`ownership_gate.rs:1549`); DROP-I closure (2026-09-23) |
| `MOVE → DBLFREE` | **PROVEN** (consumption truth, canonical, closed/verified) | `MoveFact`/`move_records`/`canonical_move`; OGA-MOVE closure |
| `CFG → DBLFREE` | **PROVEN available** (shipping `MirCfg`; gate-side `build_cfg` precedent) | `mir_cfg.rs:6-28`; `ownership_gate.rs:565` precedent |
| `E-1 classifier → DBLFREE` | **PROVEN available** (presence-aware tri-state, consumed by OGA-DROP) | `type_properties.rs:152-171`; `evaluate_drop` |
| `BORROW → DBLFREE` | **SIDELINED (unchanged flag)** — only if a borrow could route a value to two drops on a path; consumes BORROW records, never re-derives | DBLFREE-R0 §7 |
| `DBLFREE → any cycle` | **FORBIDDEN** — no re-derivation of schedule/move/drop; no edge from codegen/runtime/legacy to the gate | DBLFREE-R0 §7, INV-D-B-2/4 |

---

## 7. OAD-B-1..5 — Re-examination against the new state (classification, no implementation)

Rubric per command: **PROVEN / UNAVAILABLE / OPEN / INVALIDATED**.

| OAD | Question | Re-examination vs current tree | Status |
|---|---|---|---|
| **OAD-B-1** | Codegen/runtime NULL-guard as interim guarantee; observability of "safety by runtime defense" | The interim question changes now that OGA-DROP Satisfied: overall verdict is Unavailable solely via DBLFREE's reason string `ownership_gate.rs:182-183` ("double-free detector NOT IMPLEMENTED — no drop-fact + CFG exactly-once-drop evidence"). Half of that precondition (drop-record evidence) now **exists**; the reason wording is stale and must be re-inventoried at implementation (observability decision). NULL-guard stays defense, never a substitute. | **OPEN** (Lead decision on observability + reason-string inventory at implementation; NOT a blocker) |
| **OAD-B-2** | `security_validator` INV-SEC-12 stub | Stub unchanged (`security_validator.rs:155-160`). Must be **formally fenced as non-authoritative** (documented), never mistaken for a checker. | **UNAVAILABLE** (no decision yet; recommend formal declaration at implementation) |
| **OAD-B-3** | Definition of double-free: (a) second Drop of same whole place; (b) free of moved-from representation; (c) drop of never-initialized value; (d) projection/field double-free | **(a) PROVIDED for the same-sweep case by OGA-DROP (verify)**; DBLFREE extends (a) to cross-block/CFG-reach. **(b) definable NOW from move records** (moved-from representation freed again on a path). **(c) needs initialization-state admission** — bound to the static-emission model; liveness admission deferred in DROP-I ⇒ **OPEN**. **(d) bound to OAD-B-4** (codegen `null_moved_place` projection early-return `mir_to_ir.rs:1356` unchanged) ⇒ **OPEN**. | (a)(b) **PROVEN-definable**; (c)(d) **OPEN** |
| **OAD-B-4** | Does the arena path emit projection/field `Operand::Move` (vs whole-local moves only)? | Unresolved in R0; DROP-I did **not** need field granularity (whole-place). The question must be **determined from move-record evidence at implementation design** — a default is NOT fixed in this contract. | **OPEN** (resolved at implementation design from `move_records`; no default) |
| **OAD-B-5** | Relationship to NLL UAD (`polonius.rs:1111`) and `liveness_advanced::compute_drop_tracking` | **Disjoint** — UAD (use-after-drop) ≠ double-drop (drop-twice); `polonius` is set-based and cannot express a second drop of the same value; `liveness_advanced::compute_drop_tracking` has zero shipping callers. DROP-I did not merge them. | **PROVEN / CLOSED (carried)** |

**Carried from DROP-I (frozen, not re-opened):** OAD-D-1..7 resolved and frozen by the DROP-I implementation (presence-aware classifier, carrier records, no transport slot, static LIFO emission, DROP Reject set, `Drop` = deallocation event, ordering). The MOVE→DROP→DBLFREE ordering demanded by OAD-D-7 is now the **implemented reality**, not a recommendation.

---

## 8. Exclusions (boundary of the DBLFREE contract/implementation)

1. **Runtime free safety / freed-set / allocator redesign / concurrency / region inference** — out. Runtime behavior is never verdict evidence.
2. **Destructor effects** (OAD-D-6 default, carried): `Instruction::Drop` stays a deallocation event; `custom_destructors` registry (`semantic_arena.rs:339-341`) unconsumed; no double-count/reorder claims involving destructor side effects.
3. **Use-after-drop / dangling-on-drop** — NLL territory, disjoint (OAD-B-5).
4. **Re-derivation** of drop schedule, move truth, or classifier — forbidden.
5. **Closed tracks** — UAM/MOVE/BORROW/NLL/DROP closures, P1-B, carrier, arena, emitter, codegen, runtime: unchanged. No second gate / second MIR.
6. **CLI/diagnostics/flag changes** — not part of this contract (OAD-B-1 observability decision may authorize an inert `--explain`-style surface at implementation, nothing here).
7. **This WP** — no source edits, no tests, no cargo/build/test, no commit.

---

## 9. Acceptance Criteria — AC-DBLFREE-1..12 re-validated (obsolete wording marked, never deleted)

| # | Criterion (R0 wording) | Status vs current tree | Re-formulation for the current tree |
|---|---|---|---|
| AC-DBLFREE-1 | Canonical authority for double-free correctness explicitly defined | **HOLD** | Gate-owned OGA-DBLFREE obligation; no incumbent exists beyond the declared-`Unavailable` slot (`ownership_gate.rs:38,:763,:1798`). |
| AC-DBLFREE-2 | No implicit second verdict authority | **HOLD** | Fence unchanged; the new E-1/E-2 carriers are OGA-DROP-owned schedule evidence (frozen), NOT new double-free authority. |
| AC-DBLFREE-3 | One-MIR proven | **HOLD, now STRONGER** | OGA-DROP-I already judges the single buffer at gate-first (verified live); DBLFREE judges the same buffer. |
| AC-DBLFREE-4 | Drop/Move/Borrow boundary; no circular verdict | **HOLD** | DROP→DBLFREE, MOVE→DBLFREE (consumption), CFG→DBLFREE; DBLFREE never re-derives schedule/move/classifier. |
| AC-DBLFREE-5 | Exactly-once evidence model defined | **REVISED — R0's "evidence empty" claim is OBSOLETE (schedule now EXISTS)** ⚠ | New model in Sec. 4.1: (E-2 ∧ E-4 ∧ E-5 ∧ E-1) over the single buffer; runtime/legacy never input. |
| AC-DBLFREE-6 | Missing/unresolvable evidence ⇒ Unavailable | **HOLD** | No fabrication (`DROP-I INV-D-I-8`); runtime defense never upgrades status. |
| AC-DBLFREE-7 | Authority-grade double-drop ⇒ Reject | **HOLD, boundary now partially concrete** | Reject set per OAD-B-3 (a)(b) definable now; (c)(d) gated on OAD-B-4 + init-state admission. Failed beats Unavailable. |
| AC-DBLFREE-8 | Complete valid evidence + no violation ⇒ Accept (Satisfied) | **HOLD** | Satisfied definable upon full evidence; overall may then reach Accept via the single verdict path once every obligation resolves. |
| AC-DBLFREE-9 | Legacy/defense machinery never auto-authority | **HOLD** | Fence + INV-D-B-4; codegen/runtime NULL-guard and INV-SEC-12 stub fenced. |
| AC-DBLFREE-10 | Dependencies on DROP/MOVE/CFG evidence-proven, not assumed | **HOLD, now PROVEN by FROZEN implementation** | The DROP schedule the R0 could only hypothesize now exists and is CLOSED/VERIFIED/FROZEN (Sec. 6). |
| AC-DBLFREE-11 | All open decisions explicit | **HOLD** | OAD-B-1..5 re-scored (Sec. 7); no hidden assumptions. |
| AC-DBLFREE-12 | Report proves all without source modification | **REVISED — R0-scoped** ⚠ | R0's zero-source-edit proof was phase-specific; this WP re-states it as a per-phase discipline (AC-DBLFREE-I-12 below). The claims it certified (schedule evidence) are now implemented and frozen; the "emptiness" premise is superseded by AC-DBLFREE-5's revision. Not deleted — explicitly superseded. |

### 9.1 New implementation-phase acceptance criteria (mirror DROP-I style; effective ONLY with a separate Implementation Authorization)

AC-DBLFREE-I-1..12: schema — (1) consume frozen `drop_records` schedule as given; (2) consume `move_records`/`canonical_move` as given; (3) CFG path order from shipping `MirCfg` on the same buffer; (4) exactly-once per initialized representation per feasible path over (schedule ∧ move ∧ CFG), Reject on R1 (same-value second drop, no reinit) and R2 (drop of move-consumed representation) at minimum; (5) cross-block/merge path reachability implemented explicitly (extends OGA-DROP's same-sweep lemma); (6) missing/unbindable evidence ⇒ Unavailable, never fabricated; (7) violation ⇒ Reject, Failed beats Unavailable, single verdict path; (8) runtime/defense/legacy never input evidence (INV-SEC-12 fenced); (9) write-side orthogonality — `evaluate_uam/move/borrow/nll/drop`, carrier, emitter, codegen, runtime unchanged; (10) same buffer, gate-first, no second MIR/authority; (11) OAD-B-3(c)(d) granularity and OAD-B-4 projection-move question resolved AS CONTRACT before that implementation begins; test strategy independent of fenced engines except as differential oracles, no runtime-crash-probe success criteria; (12) this contract phase performed zero source edits / tests / cargo runs / commits (read-only discipline).

---

## 10. Implementation Boundary (for a FUTURE, separately-authorized WP — NOT THIS ONE)

Permitted touch-set at implementation time, only after explicit `Implementation Authorization`:
- `src/ownership_gate.rs`: new DBLFREE consts + `evaluate_dblfree`/`DblfreeOutcome`, a step in `evaluate` after step 2g, `owned_obligations` slot 7 computed (the literal `unavailable_obligation(OGA_DBLFREE, …)` seam replaced), `GateReport` + `no_verdict` fields, module-table row, test battery (AC-DBLFREE-I-1..12) — all mirroring the OGA-DROP-I pattern.
- **Evidence inputs:** `func.drop_records`, `func.move_records` + `canonical_move`, `input.type_props.need_drop`, shipping `MirCfg`/gate-side CFG — **read-only**.
- **Forbidden touch-set (hard):** emitter (`arena_to_mir.rs:685-723`), MIR `Drop` surface, carrier records, arena, transport, codegen null-guard (`mir_to_ir.rs`), runtime (`runtime.c`), `security_validator`, all closed detectors, P1-B, OGA-NLL, OGA-DROP-I (frozen — no `MirDropRecord` change).

---

## 11. Approval Request (Lead) — DECIDED 2026-09-23 ✅

**Lead decision: OGA-DBLFREE Contract WP = APPROVED / RATIFIED / FROZEN 🔒.** Adjudication (binding, recorded in `decisions/OWNERSHIP_GATE_DBLFREE_CONTRACT_APPROVED_RATIFIED_FROZEN.md`):

| Item | Lead ruling |
|---|---|
| Authority Chain (Sec. 2) | **RATIFIED ✅** — DBLFREE is not a new Authority, not a second gate, not a second MIR. |
| DROP → DBLFREE (Sec. 3) | **RATIFIED ✅** — evidence availability ≠ evidence sufficiency; implementation starts precisely at the Sec. 3.2 open items. |
| Three levels (Sec. 4) | **RATIFIED ✅** — NULL guard ≠ double-free proof; runtime `free()` behavior ≠ gate evidence; OGA-DROP correctness ≠ DBLFREE correctness. |
| Legal evidence model (Sec. 4.1) | **RATIFIED ✅ with one binding addition** — DBLFREE must not prove exactly-once from schedule alone; a **state-transition model** is required (see header note (a)). |
| OAD-B-1..5 (Sec. 7) | **ADJUDICATED** — see Lead re-scoring below (esp. B-2 → PROVEN/CLOSED as fence). |
| AC-DBLFREE-1..12 (Sec. 9) | **RATIFIED AS CONTRACT CRITERIA ✅** (AC-5/AC-12 superseded-wording noted, history preserved). |
| AC-DBLFREE-I-1..12 (Sec. 9.1) | **RATIFIED AS FUTURE IMPLEMENTATION ACCEPTANCE CRITERIA ✅** — not implementation now. |
| Feasibility semantics | **BINDING REQUIREMENT** — CfG-reachable (model A) vs semantic-feasibility (model B) must be chosen in the implementation contract; no invented feasibility analysis (header note (b)). |
| Place / projection (OAD-B-3(d)/B-4) | **HARD PRE-IMPLEMENTATION GATES** — no whole-local assumption; read `move_records`/`canonical_move`/`Place`/`Projection`, then declare R1/R2 as whole-place, projection-aware, or a defined boundary (header note (d)). |
| Implementation Boundary (Sec. 10) | **RATIFIED 🔒** — touch-set accepted; forbidden touch-set unchanged. |
| `Implementation Authorization` | ❌ **NOT GRANTED.** |

**Lead re-scoring of OAD-B (supersedes the Sec. 7 team proposal where differing):** B-1 = OPEN (non-blocking); B-2 = **PROVEN / CLOSED as NON-AUTHORITATIVE FENCE**; B-3(a) = PROVEN boundary / implementation extension required; B-3(b) = PROVEN-definable; B-3(c) = OPEN; B-3(d) = OPEN (hard gate via B-4); B-4 = OPEN (must resolve before implementation); B-5 = PROVEN / CLOSED.

The six numbered request items above are all **resolved** by the ruling: ratification recorded, sufficiency deliberately unclaimed, three-level separation binding, OAD-B adjudicated, AC series ratified as criteria, and no source change authorized.

---

## 12. Explicit Non-Scope (of THIS WP)

- ❌ Source modification (any), tests, cargo/build/test runs, commit.
- ❌ Any `evaluate_dblfree`/detector/code/diagnostic work.
- ❌ Modification of `MirDropRecord`, `drop_records`, `evaluate_drop` (DROP-I frozen), P1-B, OGA-NLL.
- ❌ runtime changes, double-free remediation, allocator redesign, concurrency, region inference.
- ❌ Opening implementation or auto-starting it upon approval.

---

## 13. Status & Standing

| Item | Status |
|---|---|
| P0 / P1-A / P1-B / OGA-NLL-R1 / OGA-DROP-R0 / **OGA-DROP-I** | CLOSED / VERIFIED / FROZEN 🔒 |
| **OGA-DBLFREE — Contract** | **APPROVED / RATIFIED / FROZEN 🔒** (this WP; Lead 2026-09-23) |
| **OGA-DBLFREE — Implementation** | **LOCKED 🔒 — ❌ NOT AUTHORIZED** |
| Future opening | Separate, explicit command only: `IMPLEMENTATION AUTHORIZATION — OGA-DBLFREE` — at which point an Implementation WP is written/executed, with B-3(c), B-3(d), B-4 (initialization/reinitialization state + Place granularity + CFG feasibility semantics) resolved **before** any code |

---

**STOP — Awaiting the separate `IMPLEMENTATION AUTHORIZATION — OGA-DBLFREE` command. Contract approved; no implementation window open.**

*Nothing beyond reading, this single contract deliverable, and its approval stamp was performed during this phase. No `src/` file was modified; no test, no cargo/build/test run, no commit.*