# OGA-BORROW Implementation Work Package — Team 1 Report (R0)

Date: 2026-09-21 — Status: **CLOSED / VERIFIED 🔒 by Lead decision (2026-09-21)**.
Basis: lead decision `OGA-BORROW-R0 = CONTRACT + EVIDENCE ACCEPTED → IMPLEMENTATION AUTHORIZED` (Resumption Command, recorded in `BORROW_R0_CONTRACT_AND_EVIDENCE_REPORT.md` §14/§17 Team 1 Review Log = PASS); Closure Review PASS (`BORROW_IMPLEMENTATION_REPORT_R0_CLOSURE_REVIEW.md`) → Lead final closure decision (recorded in `decisions/OWNERSHIP_GATE_BORROW_CLOSED_VERIFIED_R0.md`). No commit per closure protocol.
Scope: gate-owned borrow-validity obligation via the authority chain `SemanticArena::BorrowFact (golden) → ArenaToMir BorrowData carrier → CanonicalBorrowTable (already transported in main.rs:822-825) → shipping MIR`; the OGA-BORROW detector + Ownership-Gate integration (WP R0 §5–§7 of the work order). Team 1 structured report.

---

## 1. Implementation

### 1.1 Authority model (unchanged — respected by construction)
- `BorrowFact` (semantic_arena.rs:233-247) = the golden borrow fact; `BorrowFact.kind` is
  the provenance identity. `SemanticArena` is the only writer (recorded for
  `Identifier` targets of plain `&` references, semantic_arena.rs:3051-3067).
- `ArenaToMir` (arena_to_mir.rs:2680-2722) = producer/materializer: `BorrowData.fact`
  carries the canonical FactId; `region: 0` fixed; bare `Constant`/other targets fall to
  `Constant(0)` — such borrows never bind a golden fact and surface as evidence gaps.
- `borrow_check.rs` is **detector material only** — NEVER consulted as verdict truth.
  The Gate is the sole judge. one-MIR preserved (no second MIR).
- No second provenance source, no Oracle (GateReport.oracle_consulted remains `false`),
  no `--force` modification. Partial/field borrows are NEVER auto-valid; no mapping is
  invented to force an Accept (work order D-1 §7).

### 1.2 OGA-BORROW detector (`src/ownership_gate.rs`)
- `BorrowOutcome` struct (ownership_gate.rs:406) + `evaluate_borrow(&self, mir_functions, canonical)` (ownership_gate.rs:1089), structured as a mirror of `evaluate_move`:
  - **(1) Event side — judge every emitted `Rvalue::Borrow`** against the binding
    contract (exact location + place + kind):
    - emitted borrow with a non-empty projection (`&obj.field`) ⇒ **evidence gap**
      (`OGA-BORROW-UNRESOLVED`) — `BorrowFact` has NO projector representation, so the
      canonical authority cannot bind the place to a golden fact (never fabricated);
    - no matching `BorrowData` at (loc, place, kind) ⇒ **false record**
      (`OGA-BORROW-FALSE-RECORD`);
    - record with `fact: None` (stripped provenance) ⇒ false record;
    - `FactId` not resolving in `borrow_facts` ⇒ false record (invalid provenance);
    - `FactId` not in the `borrow_fact_ids` anchor index ⇒ false record (un-anchored);
    - golden `fact.kind !=` MIR `kind` ⇒ **false identity**
      (`OGA-BORROW-FALSE-IDENTITY`);
    - all checks pass ⇒ a **true borrowed end-point** (classified + location surfaced).
  - **(2) Promise side — every golden indexed `BorrowFact` must be served**:
    - indexed FactId that does NOT resolve ⇒ evidence gap (mirror of Correction C1 –
      never fabricated as a semantic finding);
    - served by ZERO `BorrowData` ⇒ **false promise** (`OGA-BORROW-FALSE-PROMISE`);
    - served by MORE THAN ONE `BorrowData` ⇒ false identity (event ↔ promise 1:1);
    - served exactly once ⇒ satisfied.
  - **Verdict**: `Failed` if any false-record/false-promise/false-identity; else
    `Unavailable` if any evidence gap; else `Satisfied` (vacuously Satisfied for a
    program with zero borrows, mirroring the MOVE-C1 vacuous rule).
- New codes: `OGA-BORROW-FALSE-RECORD`, `OGA-BORROW-FALSE-PROMISE`,
  `OGA-BORROW-FALSE-IDENTITY`, `OGA-BORROW-UNRESOLVED` (ownership_gate.rs:118-129).

### 1.3 Gate integration
- `owned_obligations(prov, uam, mov, bor)` (ownership_gate.rs:601); order stays `[PROV, UAM, MOVE, BORROW, NLL, DROP, DBLFREE]` — BORROW now carries the detector verdict instead of the `unavailable_obligation` stub.
- `evaluate()` step 2e (ownership_gate.rs:1515): BORROW evaluated whenever `self.input.canonical`
  is present (absence ⇒ `Unavailable` via the step-1 authority gate / `no_verdict`). The
  detector NEVER mutates the UAM/MOVE verdicts (proven by AC-BORROW-10/11).
- `GateReport` gains `borrows_classified`, `borrow_false_record_count`,
  `borrow_false_promise_count`, `borrow_false_identity_count`, `borrow_unresolved_count`,
  `borrow_locations` (ownership_gate.rs:345) — surfaced in both `evaluate()` and
  `no_verdict()` (zeros).
- `main.rs` renders the OGA-BORROW evidence line (main.rs:895).
- Production verdict stays pure: `Failed > Unavailable > Accept`; OGA-BORROW success alone
  never yields Accept (overall stays `Unavailable` while NLL/DROP/DBLFREE lack evidence).

## 2. Evidence (fresh, live driver `target/debug/shahin.exe`)

`متغير أ = 5; متغير ب = &أ; اطبع_عدد(*ب)` (canonical valid borrow — LEGAL):
- Gate: `OGA-BORROW — 1 authentic borrowed end-point(s); 0 false-record; 0 false-promise;
  0 false-identity; 0 evidence-gap(s)` → **Satisfied**; rendered evidence line
  `OGA-BORROW evidence: 1 authentic borrowed end-point(s) · 0 …` appears in the obligations block.
- Overall stays **NO VERDICT → EXIT=2** (NLL/DROP/DBLFREE lack evidence) — no Accept fabricated.

Clean string-transfer fixture and pristine numbers fixture: OGA-BORROW **Satisfied (vacuous,
0 end-points)**; OGA-MOVE 1/0 true Move(s) respectively; overall still EXIT=2.

Reject path (inner belt) is exercised in unit tests only on this tree (the outer MIR
validator still fires first for the double-move fixture — unchanged, Exit 1).

## 3. Tests (all run on this working tree)

| Suite | Result |
|---|---|
| `cargo test --lib ownership_gate` | **49 passed, 0 failed** (12 new AC-BORROW + 2 updated + 35 prior) |
| FULL `cargo test --lib` | **1730 passed, 0 failed, 7 ignored** (was 1718 → +12) |
| `cargo test --bin shahin` | 6 passed, 0 failed |

### 3.1 AC-BORROW-1..12 (verdict + diagnostic + provenance evidence asserted)
1. `ac_borrow_canonical_borrow_is_bound_and_satisfied` — pristine `&أ` binds 1:1, kinds match, Satisfied;
2. `ac_borrow_missing_fact_is_false_record_reject` — stripped provenance ⇒ false record, Failed, Reject;
3. `ac_borrow_invalid_fact_id_is_false_record_reject` — out-of-table FactId ⇒ false record, Failed, Reject;
4. `ac_borrow_unanchored_fact_id_is_false_record_reject` — resolves but not in `borrow_fact_ids` ⇒ false record, Failed, Reject;
5. `ac_borrow_golden_fact_unmaterialized_is_false_promise_reject` — record popped ⇒ false promise AND false record, Failed, Reject;
6. `ac_borrow_detector_abhors_identity_mismatch_outside_official_pipeline` — golden kind ≠ MIR kind ⇒ false identity, Failed, Reject;
7. `ac_borrow_partial_field_borrow_is_evidence_gap_never_accept` — projection borrow (with valid anchored record, so OGA-07 still passes) ⇒ evidence gap → Unavailable, OGA-BORROW-UNRESOLVED, verdict Unavailable (D-1);
8. `ac_borrow_multiple_borrows_resolve_with_full_classification` — two references ⇒ two authentic end-points, no 1:1 break;
9. `ac_borrow_copy_move_drop_interplay_does_not_distort_evidence` — borrow + move transfer: independent counters (1 borrow, 1 move), no cross-fabrication;
10. `ac_borrow_never_reverses_the_uam_verdict` — double-move + borrow: BORROW Satisfied, UAM stays Failed, Reject from UAM/`OGA-UAM-USE`;
11. `ac_borrow_never_reverses_the_move_verdict` — MOVE stays Satisfied (2 true Moves), UAM Failed, no OGA-BORROW-* fabrication, Reject sourced by UAM;
12. `ac_borrow_force_remains_consequence_only` — BORROW-driven Unavailable ⇒ `Halt{2}` without `--force`, `ContinueForce{CONTINUE-BY-FORCE}` with it; verdict never rewritten; no BORROW counter-evidence fabricated by `--force`. Label is CONTINUE-BY-FORCE, never plain ACCEPT.

### 3.2 Updated legacy tests
- `contract_12_obligation_surface_is_explicit`: the `[3..]` Unavailable loop narrowed to `[4..]`; obligations[3] (= OGA-BORROW) now asserted Satisfied with the detector counters; NLL/DROP/DBLFREE stay Unavailable with reasons.
- `pristine_fixture_never_fabricates_accept`: Unavailable count 4 → 3; added BORROW Satisfied + counter asserts; overall verdict still Unavailable (never Accept).

## 4. Acceptance criteria mapping (work order AC-BORROW-1..12)
Every criterion is OWNED by a named test in §3.1 (1:1). Additional invariants: UAM/MOVE verdicts
frozen (10/11), canonical table as sole BORROW truth (2–6), vacuous Satisfied rule (pristine driver
run), Failed > Unavailable > Accept precedence (1 vs 7), `--force` consequence-only (12).

## 5. Notes / risks
- **Scope honesty**: OGA-BORROW (R0) proves structural borrow evidence (binding, provenance,
  identity, promise balance) — NOT aliasing/NLL soundness. Cross-statement liveness, two-phase
  borrows, interval rules and partial/field semantics remain OGA-NLL territory (Unavailable).
  A partial/field borrow can currently only be an evidence gap (BorrowFact has no projector
  field); adding one is a D-1 decision for the lead, not this WP.
- The vacuous Satisfied for zero-borrow programs mirrors the MOVE-C1 vacuous rule (C-B6 of the
  approved contract). A `--force` run on Unavailable yields CONTINUE-BY-FORCE (never ACCEPT).
- No commit issued; this report ends the implementation WP per closure protocol.

## 6. Handoff
STOP — awaiting Team 1 Closure Review of `BORROW_IMPLEMENTATION_REPORT_R0.md` → lead decision
(CLOSED/VERIFIED or reopen). No commit before Closure Review.