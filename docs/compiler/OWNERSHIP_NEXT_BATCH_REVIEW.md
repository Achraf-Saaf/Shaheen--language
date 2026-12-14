# OWNERSHIP TRACK — NEXT BATCH REVIEW (R0)

> Status: **READ-ONLY / BATCH PLANNING** — no source changes, no test changes,
> no commits, no contract. Suite state locked at (lib 1778/0, gate 75/0).
> Date: 2026-09-24. Authority: `OWNERSHIP_NEXT_BATCH_REVIEW` per the Lead's
> Batch-Planning order (🔒 STOP → BATCH REVIEW AUTHORIZED → Read-Only).
> Every row below is grounded in the working tree at the cited `file:line`.

---

## 0. Scope & hard constraints honored by this review

- **Produced exactly one document** (this file). Nothing else was run besides
  read-only inspection.
- **No gate opened**: the six implementations are treated as one live surface.
- **Freeze respected** (unchanged): `semantic_arena.rs`, `arena_to_mir.rs`,
  `mir.rs`, `type_properties.rs`, `mir_to_ir.rs`, `security_validator.rs`,
  `qamar/runtime.c`, and `MirDropRecord`/`drop_records`/`evaluate_drop`
  (ownership_gate.rs) are NOT part of any proposed touch-set. Producers are
  frozen: derived gate-owned evidence (the DBLFREE precedent) is the only way
  to close producer-silence gaps without unfreezing them — see Batch-2 risk.

---

## 1. Current Ownership map (from the working tree)

```
SemanticArena (golden facts: move_facts/move_fact_ids, borrow_facts/
               borrow_fact_ids — semantic_arena.rs:256-310)
      ↓
ArenaToMir (carrier: MirMoveRecord/MirDropRecord/BorrowData/facts on the
            shipping MIR — arena_to_mir.rs, frozen)
      ↓
Shipping MIR (Vec<MirFunction> + drop_records + move_records + borrows)
      ↓
Ownership Gate (OwnershipForward::evaluate — ownership_gate.rs:2640+)
      UAM · MOVE · BORROW · NLL · DROP · DBLFREE (+OGA-PROV)
      ↓
Single Gate Verdict (overall_verdict, pure function — step 4, ownership_gate.rs:2828)
      ↓
main.rs:803-832 builds the gate on real sema facts; :844 registers it as a
Pass; :855-863 enforces halt semantics (Reject/Unavailable → halt unless
--force; --force is consequence-only) → then Optimization / mir_to_ir.
```

---

## 2. Authority-by-authority review (the exact columns requested)

| Authority | Current status | Actual input / evidence | What is genuinely proven | Remaining gap | Depends on | Safety-critical? | Batchable? |
|---|---|---|---|---|---|---|---|
| **OGA-PROV** (canonical provenance) | Satisfied/Failed | `borrow_facts`/`borrow_fact_ids` (canonical) × every `BorrowData.fact` on the shipping MIR (evaluate, `:2660-2707`) | Every borrowing end-point's FactId resolves & is anchored | Only arena-silent borrow sites (same channel as BORROW) | canonical borrow table (frozen) | Soundness (binding) | With BORROW |
| **OGA-UAM** | Satisfied/Failed/Unavailable | `canonical_move` (optional) + emitted `Operand::Move` ↔ `MirMoveRecord` ↔ canonical FactId (:1477-1529); use-after-move scan `scan_use_after_move(rec.place.local(), …)` (:1536) | Whole-local transfer legitimacy + **root-local** use-after-move from shipping MIR | (a) `fact: None` on a legitimate construct → **false-Move Failed** (:1502-1527); (b) the scan is **root-local granularity** (`rec.place.local()`), so field-separated reuse (move `x.f`, keep using `x.g`) is mis-scoped; (c) canonical fact coverage is arena-node-driven | canonical move table (frozen) + shipping `move_records` | **Soundness + practical** (both false-Reject and missed-use risks) | **YES — the UAM axis of Batch-1/2** |
| **OGA-MOVE** | Satisfied/Failed/Unavailable | Same `canonical_move`; whole-place executed moves vs MoveFact events (Bind/Assign/StructField/Return) + B2 tri-state class (:1616-1857) | Every **executed whole-place move** has a canonical semantic event + resolving class; B2 Unresolved → Unavailable (:1709-1722) | (a) `fact: None` → **false-Move** (:1667-1679) on arena-silent constructs (e.g. field/struct-literal moves); (b) no projection-level event/place reconciliation (whole-place only) | canonical move table (frozen) | Soundness | **YES — with UAM/BORROW** |
| **OGA-BORROW** | Satisfied/Failed/Unavailable | `canonical` borrow table + `Rvalue::Borrow` ↔ exact-loc/place/kind `BorrowData` + anchored FactId + golden kind (:1895-2080) | Whole-local borrowing binding/provenance/identity | **Struct-field / array-element borrows (`place.projection() non-empty`) → OGA-BORROW-UNRESOLVED → Unavailable, unconditionally (:1909-1926)** — `BorrowFact` has NO projector representation. **This is the single largest real-program silence source.** | canonical borrow table (frozen) | Soundness + **practical** (every field borrow halts) | **YES — flagship of Batch-1** |
| **OGA-NLL** | Satisfied/Failed/Unavailable | shipping MIR StorageLive/StorageDead markers; gate-owned `detector_nll`; `BorrowData.region` (stub 0) is OUT of R1 (:2782-2783) | Storage-lifetime crossings for marker-covered targets (WP R1 battery, :4330-4404) | A borrow target whose root has NO markers → **uncovered → Unavailable** (:2142-2150); granularity is the target "root" | shipping MIR markers | Soundness (liveness) | **YES — with BORROW place targets** |
| **OGA-DROP** | CLOSED/VERIFIED/FROZEN | `drop_records` (E-2) + `need_drop` tri-state (E-1); 1:1 record↔emission; exactly-once/missing per-block rules | Drop scheduling + per-block exactly-once + dropped-class | CFG-level exactly-once deliberately belongs to DBLFREE (G2, disjoint); `evaluate_drop` is **FROZEN — not touchable** | none new | Soundness | **NO touch — excluded from all batches** |
| **OGA-DBLFREE** | CLOSED/VERIFIED/FROZEN → **ACTIVE** | `drop_records`/`move_records` (re-anchored) + `need_drop` + **shipping `MirCfg`** fixpoint (Model A) | Projection-aware exactly-once: R1/R2/R3/EVIDENCE; whole-local sweep no-op; merge≠double | none structural — its `dbl_covers`/`DblfreeState`/`MirCfg` machinery is now the **reusable temple** | shipping MIR records | Soundness | **Seed of Batch-1** (as evidence, not change) |
| **Stage-5 consumer** (Gate verdict → Optimization/mir_to_ir) | Wired (main.rs:803-863) | `pm_ctx.ownership_gate_report` + `pipeline_decision` | Unit-level policy (Reject/Unavailable halt unless --force; --force consequence-only) | **No end-to-end (compile-driver) proof** that Optimization/mir_to_ir never runs on an un-forced Reject/Unavailable, and never on a forged Accept | main.rs + pass_manager (unfrozen) | Soundness (enforcement) | YES (Batch-3) |

---

## 3. Root-cause clustering — the three shared "authority wells"

Two independent root causes cover ~all remaining straight-line gaps, plus one
evidence/machine-room item:

- **Well-A — Place Identity & CFG semantics (`Local + Projection*` × shipping
  MIR).** DBLFREE owns it (R-B). BORROW has *none* for projections (unresolved
  → Unavailable), UAM scans at root-local granularity, MOVE at whole-place,
  NLL at target-root. One identity, one CFG, one place-cover — five detectors
  are at four different granularities today.
- **Well-B — Authority-channel silence.** Where the frozen producer does not
  emit a canonical fact (`MirMoveRecord.fact: None`), a borrow fact, or an NLL
  marker, the gate's only outcomes today are false-Move Failed or blanket
  Unavailable — legitimate programs halt. The DBLFREE precedent (gate-owned
  derived evidence with strict EVIDENCE-gap discipline) is the sanctioned way
  to close this without unfreezing producers.
- **Well-C — Single-gate surface & enforcement evidence.** Counter naming is
  per-obligation; there is shared place machinery to consolidate, and there is
  no end-to-end backend-halt proof yet.

Per the **new speed criterion**: Well-A and Well-B gaps depend on the *same*
authority (shipping MIR place/CFG) and are therefore grouped into separate
batches — never micro-gates. Well-C is the smallest safe batch that also
builds the regression scaffold for A and B.

---

## 4. Proposed batches (exactly 3; ONE recommended)

### BATCH-1 — OGA Projection-Semantics Completion (Place-Identity × UAM/MOVE/BORROW/NLL)
> RECOMMENDED. Largest safe, coherent, provable increment; no producer change.

- **Objective**: bring every place-judging obligation to the DBLFREE-ratified
  identity — `Local + Projection*` cover semantics (`dbl_covers`,
  ownership_gate.rs:981) over the shipping `MirCfg` (Model A) — so a field
  borrow is a resolvable sub-place of its whole-place canonical fact, a moved
  field leaves the rest of its root usable, and NLL targets are places, not
  roots. Closes the single largest Unavailable source (field borrows).
- **Authorities involved**: UAM, MOVE, BORROW, NLL. (DBLFREE frozen-fixed as
  the reference; DROP untouched/frozen; PROV out of scope.)
- **Existing evidence**: DBLFREE battery (whole/field moves, branchy merge,
  R1/R2/R3/EVIDENCE); UAM/MOVE whole-place batteries; BORROW whole-local
  battery; NLL marker battery; struct fixtures
  `هيكل م { حقل: … }` (field move, whole struct move, post-move write).
- **Missing evidence** (to ADD in the batch): (1) struct-field borrow fixture
  `&ن.حقل` → must flip BORROW from Unavailable to Satisfied via a
  gate-derived projector bound to the whole-place canonical fact; (2)
  field-separated reuse (move `ن.حقل`, re-init `ن.حقل`, or use `ن.+other`
  field) → UAM allows non-overlapping projections; (3) projection-level
  use-after-move scan (place-cover, not `rec.place.local()`); (4) NLL
  projection-target markers; (5) explicit consequences today for
  `fact: None` on struct-literal / field moves (needs an evidence probe of the
  golden arena's fact coverage on struct surface).
- **Dependencies**: none new. All inputs exist: shipping `MirCfg::build`,
  `dbl_covers`, `need_drop`/`classify`, arena-emitted struct MIR. No producer
  change required.
- **Production touch-set**: `src/ownership_gate.rs` ONLY — `evaluate_uam`,
  `evaluate_move`, `evaluate_borrow`, `evaluate_nll` bodies + new shared
  place-semantics helpers (new code; **no `evaluate_drop` edit**). Optionally
  `src/detector_nll.rs` (gate-owned, un-frozen) if the NLL granularity change
  needs it — otherwise kept in-gate.
- **Regression scope**: full lib (1778 → parity-or-better), gate suite (75 →
  parity for ALL whole-place fixtures, byte-equal verdicts), plus the new
  projection battery; relevant integration suites (`ownership_type_safety`,
  `ownership_edge_cases`) as smoke.
- **Definition of Done**: (1) one shared place-identity consumes all four
  detectors; (2) a struct-field-borrow fixture verifies BORROW Satisfied
  (no Unavailable) — new evidence class; (3) field-separated-use fixture
  verifies UAM legal exit (whole root NOT wholly invalidated); (4) every
  existing whole-place fixture keeps identical verdict + reason; (5) evidence
  report + closure package submitted.

### BATCH-2 — OGA Evidence-Silence Completion (gate-owned derived evidence, strict gap discipline)
> Soundness-strict alternative; higher risk (authority-boundary adjacent).

- **Objective**: where the frozen canonical channel is silent (`fact: None`,
  missing borrow fact, missing NLL marker), replace blanket false-Move Failed /
  Unavailable with a gate-owned *derived* verdict over the shipping MIR that
  is either (a) positive gate-owned verification, or (b) a precise, labeled
  EVIDENCE gap — never a fabricated value, never a false Reject on legitimate
  code. This is the DBLFREE `DBLFREE-EVIDENCE`/Model-A precedent applied to
  UAM/MOVE/BORROW/NLL.
- **Authorities involved**: UAM, MOVE, BORROW, NLL (evidence axes); DBPFREE
  machinery reused as the verifier; DROP frozen out.
- **Existing evidence**: B2/BORROW-UNRESOLVED/EVIDENCE gaps already
  implemented and tested (OGA_MOVE_UNRESOLVED :1709, OGA_BORROW_UNRESOLVED
  :1914, NLL uncovered :2142, DBLFREE-EVIDENCE gap battery).
- **Missing evidence**: golden drive over fixtures where the arena is fact-silent
  (struct moves, field moves, calls) proving each now lands on a precise
  outcome; a strict "derived ≠ canonical" provenance label (`Derived-MIR`).
- **Dependencies**: none new; depends on Batch-1 landing Place-Identity first
  (to name places precisely in derived evidence).
- **Production touch-set**: `src/ownership_gate.rs` only.
- **Regression scope**: full lib + gate suite parity + derived-gap battery.
- **Definition of Done**: (1) every canonical-silence case resolves to a
  gate-owned verdict or a labeled EVIDENCE gap — zero blanket false-Move
  Rejects; (2) provenance labels distinguish canonical vs derived; (3) no
  `Accept` appears without concrete evidence; (4) evidence report + closure.

### BATCH-3 — OGA Single-Gate Consolidation + e2e Backend-Halt Evidence
> Smallest/safest; also builds the regression scaffold for BATCH-1/2.

- **Objective**: one shared place-semantics module + counter naming across the
  six detectors, and an end-to-end (compile-driver) proof of the single-verdict
  enforcement boundary: Optimization/mir_to_ir never runs on an un-forced
  Reject/Unavailable; `--force` is consequence-only; Accept proceeds.
- **Authorities involved**: UAM/MOVE/BORROW/NLL/DROP/DBLFREE (shared
  housekeeping) + Stage-5 consumer.
- **Existing evidence**: `pipeline_decision`/`run_pass` unit tests; main.rs
  wiring (:855-863).
- **Missing evidence**: a driver-level test (real program → gate → halt
  semantics → backend unreached) captured in the evidence report.
- **Dependencies**: none (pure refactor + test evidence); may be executed
  before Batch-1 to de-risk it.
- **Production touch-set**: `src/ownership_gate.rs` (+ one driver-level test
  harness; no backend change needed).
- **Regression scope**: full lib + gate suite parity.
- **Definition of Done**: consolidated place module compiles with zero behavior
  delta (parity); backend-halt e2e evidence captured; stop.

---

## 5. Closing decision package

### RECOMMENDED BATCH
**BATCH-1 — OGA Projection-Semantics Completion.** Largest safe, coherent
(best coverage per batch), single authority well (place identity + shipping
MIR CFG), zero producer risk, reuses already-ratified DBLFREE machinery, and
directly closes the biggest real-program Unavailable (field/partial borrows).

### ALTERNATIVE BATCHES
- **BATCH-2** (if the Lead prefers soundness-strict evidence completion first,
  or has decided to unfreeze producers — see Risks).
- **BATCH-3** (if the Lead wants the smallest safe increment now to capture
  e2e enforcement evidence and build the regression scaffold before larger
  work).

### RISKS
- **BATCH-1**: place-cover mis-scoping could introduce false Rejects (avoid
  by keeping `dbl_covers` prefix semantics; conservative: any projection under
  a moved root stays moved until explicit field re-init evidence). Must keep
  whole-place fixtures byte-equal.
- **BATCH-2**: authority-boundary doctrine — derived evidence must never be
  conflated with canonical evidence and never fabricate; mitigation is the
  strict EVIDENCE-gap discipline already proven on DBLFREE. If the Lead would
  instead prefer unfreezing `semantic_arena.rs` to add canonical projector
  facts, that is an explicit decision that changes this batch.
- **BATCH-3**: near zero behavior risk; only risk is consolidating counters
  into a module before BATCH-1/2 (choose order deliberately).
- **Freeze compliance**: `evaluate_drop`/`drop_records`/`MirDropRecord` are
  out of every batch. No batch touches a producer file.

### DEPENDENCIES
- BATCH-1 and BATCH-2 share the same authority well; BATCH-2 nominally depends
  on BATCH-1's place identity. BATCH-3 is independent and can run first.
- No library/environment changes (GNU toolchain, same command set).

### IMPLEMENTATION BOUNDARY (applies to whichever batch is authorized)
- **In**: `src/ownership_gate.rs`; optionally `src/detector_nll.rs`
  (gate-owned, un-frozen); NEW evidence docs under `docs/compiler/`; the
  in-gate test battery. One obligation surface (UAM/MOVE/BORROW/NLL; DROP
  excluded; DBLFREE used as reference only).
- **Out (frozen / forbidden)**: `semantic_arena.rs`, `arena_to_mir.rs`,
  `mir.rs`, `type_properties.rs`, `mir_to_ir.rs`, `security_validator.rs`,
  `qamar/runtime.c`, `ownership_pass.rs`, legacy `borrow_check`/`polonius`/
  `nll`/`def_use`/`drop_elaboration`, and `MirDropRecord`/
  `drop_records`/`evaluate_drop`. No oracle; no second authority; no MIR
  rewriting in the gate.
- **No commits** unless the Lead's execution order authorizes them.

### DEFINITION OF DONE (batch-agnostic)
Everything green on the GNU toolchain: full lib suite parity-or-better,
gate suite parity for all whole-place fixtures, the batch's new fixture
battery green, one Implementation Evidence Report + Closure package submitted
with the Lead's required columns (objective / authorities / existing evidence /
missing evidence / dependencies / touch-set / regression scope / DoD), then
**STOP — AWAITING LEAD BATCH AUTHORIZATION**.

---

**STOP — AWAITING LEAD BATCH AUTHORIZATION.** Read-only review complete;
no gate opened, no file changed beyond this document.