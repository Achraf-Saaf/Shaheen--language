# OGA-BORROW-R0 — Contract + Evidence Report (forensics only)

Status: **R0 DESIGN/FORENSICS — no code, no executable tests, no commit**
Owner: Team 2 forensics → pending Team 1 review (lead order 2026-09-21).
Frozen scopes it depends on: UAM 🔒 CLOSED/VERIFIED, MOVE 🔒 CLOSED/VERIFIED.
LOCKED (do not open): NLL, DROP, DBLFREE. Also locked: M1–M5, M6 infrastructure,
M7–M9 / RES-6 behavioral evidence.

---

## 1. Purpose & method

OGA-BORROW is the only owned obligation still gated as a hard
`Unavailable` (BORROW_UNAVAILABLE_REASON). This phase (R0) is **Contract +
Evidence only**, mirroring the MOVE-R0 methodology:

1. Locate the real borrow authority (who owns the semantic truth of a borrow).
2. Identify the canonical borrow facts and their provenance identity.
3. Trace the producer chain SemanticArena → ArenaToMir → MIR borrow representation.
4. Separate carrier (MIR) from detector (Gate) and keep the legacy checker non-authoritative.
5. Pin down the Borrow ↔ Place identity relation and partial/field-borrow status.
6. Delineate what legitimately requires CFG/NLL and must therefore stay `Unavailable`.
7. Enumerate every case that must be `Unavailable` instead of `Accept`.
8. Preserve one-MIR and the dependency direction (incl. `UAM ─X→ BORROW`).

Deliverable: this single report. No source file was modified in this phase.

---

## 2. Terminology

- **BorrowFact** — the canonical structural borrow fact owned by `SemanticArena`
  (semantic_arena.rs:233-247): `{ source: NodeId, target: NodeId, kind:
  BorrowKind, span: SpanId, ty: TypeId }`.
- **BorrowData** — the MIR execution record for one emitted borrow
  (mir.rs:283-298): `{ place, kind, region, location, fact: Option<FactId> }`.
- **FactId** — provenance index into `SemanticArena::borrow_facts`
  (semantic_arena.rs:36). Established by M5/RES-5.
- **Carrier** — `mir.borrows: Vec<BorrowData>`; an execution record
  (INV-OWN-A5), never an authority. The thing that MOVES, is recorded, and is jury-d.
- **Detector** — the Ownership Gate obligation producing the verdict.
- **OGA-07** — the existing borrow-provenance cross-check in `evaluate()`
  (surfaces under OGA-PROV today, see §5).

---

## 3. Ground-truth inventory of today's borrow evidence chain

| Layer | Artifact | Location | Role |
|---|---|---|---|
| Authority | `BorrowFact` + `borrow_facts` + `borrow_fact_ids` | semantic_arena.rs:233-247, 293-300 | golden structural facts, written ONLY during `analyze()` |
| Authority writer | `record_borrow_fact()` — single writer | semantic_arena.rs:3051-3067 | invoked from `visit_reference_expression` |
| Authority writer trigger | `visit_reference_expression` (fact recorded only when target is `Identifier`) | semantic_arena.rs:5799-5820 | M5 (RES-5) canonical event |
| Visitor dispatch | `Node::ReferenceExpression` → visitor | arena_visitor.rs:103 | analyze-time |
| Producer (lowering) | `Node::ReferenceExpression` → `Rvalue::Borrow` + `BorrowData` | arena_to_mir.rs:2680-2722 (borrow at :2692, `BorrowData` at :2704-2714) | the ONLY authority-path emitter |
| Transport (MIR) | `BorrowData` (`fact: Option<FactId>`) | mir.rs:283-298; `add_borrow` mir.rs:718 | carrier + provenance |
| Gate input | `CanonicalBorrowTable` | ownership_gate.rs:126-134; input field :203 | transport from `sema` |
| Transport build | `borrow_facts` / `borrow_fact_ids` cloned from sema | main.rs:823-824 | one-MIR single source |
| Detector (exists) | OGA-07 cross-check (emitted↔record; record→canonical) | ownership_gate.rs:1104-1191 | PROV obligation authenticity |
| Detector (obligation) | `OGA-BORROW` = Unavailable | ownership_gate.rs:563, 1038; reason :116-117 | frozen until this R0 approved |

Authoritative "today behavior": on any arena-program, `OGA-PROV` = Satisfied iff
every emitted `Rvalue::Borrow` has a matching `BorrowData` (same
location+place+kind) and every `BorrowData` carries a FactId that resolves in
`borrow_facts` AND is anchored in `borrow_fact_ids` (ownership_gate.rs:1104-1191,
1237-1255). Verified by tests: ac UAM fixtures through `golden_drive(BORROW_FIXTURE)`,
strip-provenance OGA-07 rejection (ownership_gate.rs:1808-1819), FactId
out-of-range handling (ownership_gate.rs:1475-1478, 1682-1691), E8 provenance-hierarchy
exposure (ownership_gate.rs:1914-1920). Live: clean_string driver shows
"every borrow record carries a valid anchored FactId provenance (N borrow
end-points cross-checked, OGA-07)".

## 4. The real borrow authority

**`SemanticArena` owns the structural truth of a borrow** (M5/RES-5): a
`ReferenceExpression` node whose target is an `Identifier` IS a borrow event with
kind Shared/Mutable. There is exactly one writer (`record_borrow_fact`,
semantic_arena.rs:3051), invoked only from `visit_reference_expression` during
`analyze()` (semantic_arena.rs:5813-5818), and exactly one lookup door
(`borrow_fact_for_node`, semantic_arena.rs:3069-3079) used by the transport. No
module other than `semantic_arena` writes `borrow_facts`/`borrow_fact_ids`
(grep-verified). The authority is **not** `borrow_check.rs`, not `nll.rs`, not
`polonius.rs`, not `alias_analysis.rs` — all of those are downstream consumers
over MIR (§10).

Authority identity rule (C4-analog, MOVE pattern): one FactId per
`ReferenceExpression` node, `FactId = index into borrow_facts`
(FactId(source-node → fact) anchors it).

## 5. Canonical borrow facts / provenance

- Facts stored: `borrow_facts: Vec<BorrowFact>` (FactId = index).
- Anchoring index: `borrow_fact_ids: HashMap<NodeId, FactId>` keyed by the
  `ReferenceExpression` node (semantic_arena.rs:300).
- A ProvenanceChain (E8) is built `FactId → BorrowFact` for diagnostics
  (ownership_gate.rs:247-264, used at :1148-1156).
- **Canonical = resolves in `borrow_facts` AND anchored in `borrow_fact_ids`**
  (ownership_gate.rs:1104-1106). Same double test used by `canonical_ids`.
- The transport carries absence truthfully: `borrow_fact_for_node` returns
  `None` when no fact exists, and `BorrowData.fact = None` records it — never a
  fabricated default (arena_to_mir.rs:2700-2713; mir.rs:288-297).
- Unlike MOVE, borrow facts carry NO transfer class basis beyond `kind`
  (Shared/Mutable); there is no `type_properties` involvement (borrow does not
  depend on Copy/Move/Drop classification). C1's "evidence-gap ≠ semantic
  false-x" invariant is inherited as a contract axiom (§9, decision D-3).

## 6. Producer chain: SemanticArena → ArenaToMir → MIR borrow representation

```
SemanticArena.visit_reference_expression      (records BorrowFact, semantic_arena.rs:5799)
        ↓ only for Identifier targets
BorrowFact { source=ReferenceExpression, target=Identifier, kind, ty, span }
        ↓ borrow_fact_for_node (fact lookup — NOT creation)
ArenaToMir lower_expression (arena_to_mir.rs:2680-2722)
        ↓ presence probe: lookup_var(name) ⇒ local_id
Assign(dest, Rvalue::Borrow(borrow_ty, kind, Place::Local{local, projection:[]}))
        ↓ + BorrowData { place, kind, region: 0, location, fact } (add_borrow)
mir.borrows  (carrier)
        ↓ transport (main.rs:823-824)
CanonicalBorrowTable → Gate evaluate() (OGA-07) / future OGA-BORROW detector
```

Key facts:
- The borrow `place` is always `Place::Local { local, projection: [] }` — the
  local resolved by the target identifier's name (`lookup_var`, arena_to_mir.rs:2683-2684).
- `region: 0` is hard-coded (arena_to_mir.rs:2708). There is NO region/lifetime
  information in the authority path today.
- The only authority-path `Rvalue::Borrow` emitter is arena_to_mir.rs:2692.
  All other emitters are legacy (`ast_to_mir.rs` at :2001, :2055, :2697, :2740,
  :5056, :5091, :5213, :6031, :6058, :6212) or intra-analysis tests
  (borrow_check.rs, nll.rs, alias_analysis.rs, def_use.rs, ssa.rs, polonius.rs,
  mir_optimize.rs) — none feeds the gate.

## 7. Carrier vs Detector

- `mir.borrows` is the carrier/execution record (INV-OWN-A5, mir.rs:295-296).
  `BorrowData.fact = Some(fid)` means "this emitted borrow is anchored to the
  golden authority"; `None` is a legitimate carrier state for stripped/legacy
  lowering — the gate decides, never the carrier.
- The Detector today is only OGA-07 (authenticity cross-check) surfaced under
  OGA-PROV (ownership_gate.rs:1237-1255). There is NO borrow-validity (alias
  safety) detector; that is exactly the (future) OGA-BORROW WP. R0 does not build it.

## 8. Borrow ↔ Place identity; partial / field borrows

**Identity (today, derivable with zero code):** Fact `f = borrow_facts[i]` binds to
exactly one `BorrowData` via the one-MIR invariant — each `ReferenceExpression`
has a unique node → `visit_reference_expression` records one fact and the
lowering emits one `Assign(Rvalue::Borrow)` for that same node at its recorded
`location`, with `place` deterministically reconstructed from
`target` (identifier name → local) like MOVE's C3/I0. OGA-07 already ties emitted
↔ record by exact `location + place + kind` (ownership_gate.rs:1122-1124). The
fact carries `source` and `target`; `BorrowData` carries `place`. A structural
match against the fact's projected place is therefore recoverable.

**Gap (finding):** `BorrowFact` has NO `Place`/projection field. Partial/field
borrows (`&obj.field`) do NOT reach the borrow representation at all today:
- semantic_arena records a fact only when target is `Identifier`
  (semantic_arena.rs:5813-5818);
- arena_to_mir lowers a non-Identifier `ReferenceExpression` target to a
  `Constant(0)` with NO `Rvalue::Borrow` and NO `BorrowData`
  (arena_to_mir.rs:2720).

Consequence: `&obj.field` today compiles to a constant with no borrow event and
no fact. This is a silent semantic hole that must be an explicit contract
decision (D-1), not left unattended.

## 9. What needs CFG / NLL (the boundary — NLL stays LOCKED)

The following borrow-safety properties cannot be decided from
structural facts + one borrow record alone; they require control flow, liveness,
regions/ties, or inter-procedural reachability — i.e., the machinery in the
LOCKED NLL / polonius / region_inference stack:

1. Simultaneous-alias legality (`&mut`×`&mut`, `&mut`×`&` on the same place
   reaching a conflict point).
2. Read/write(deref) safety while a borrow is live — borrow of a local being
   mutated/freed before the region ends -> dangling/UB.
3. Region end-points (when the borrow's lifetime logically expires).
4. `MoveWhileBorrowed` — moving a place whose borrow may still be in scope
   (crosses the UAM boundary; NLL-owned, see §12).
5. Path-sensitive conflicts (borrow in one CFG edge vs use in another).
6. Any interprocedural / closure-capture and fake-borrow inference
   (borrow_check.rs stages 7-8; closure_capture.rs).

Until these are available, EVERY property in this list must yield
`OGA-BORROW = Unavailable`, not a fabricated verdict.

## 10. `borrow_check.rs` must NOT auto-become authority

`borrow_check.rs` (2723 lines, "Unified Borrow Checker") is a legacy, analyze-time
analyzer mirroring rustc borrowck stages 1-10 (BorrowSet, MoveData, NLL via
`nll::NllAnalyzer`, Polonius, fake borrows, closure requirements, type-test
verification — borrow_check.rs:5-23). Facts:
- It is invoked ONLY inside the legacy `ast_to_mir` pipeline for closures
  (ast_to_mir.rs:608, :635), producing `BorrowCheckResult`.
- It depends on NLL + polonius + region_inference — all LOCKED/NLL.
- Nothing in the arena→gate path reads `BorrowCheckResult`; `OGA-BORROW` is
  currently a static `unavailable_obligation` (ownership_gate.rs:563, 1038).
- Separate consumers of borrow data (alias_analysis, escape_analysis,
  closure_capture, def_use, liveness_advanced, ssa, mir_optimize, polonius,
  region_inference, nll, ownership_pass:962) exist for other passes; none is a
  gate authority input.

**Guard (contract):** a future OGA-BORROW detector may ONLY derive verdicts from
`CanonicalBorrowTable` (semantic_arena facts) + shipping-MIR `BorrowData`
(+ `OGA-07` on the same buffer). It must never ingest `borrow_check::BorrowCheckResult`,
`nll` / `polonius` / `region_inference` outputs, or any intra-analysis artifact
(each of those would silently reopen NLL). This is enforced by construction:
the gate's input surface (`GateInput`, ownership_gate.rs:200-210) contains only
the two canonical tables + MIR + context hints.

## 11. one-MIR

The gate evaluates exactly the `mir_functions` buffer produced by
`ArenaToMir` for the same `sema`, transported together with
`sema.borrow_facts`/`borrow_fact_ids` (main.rs:799-832; certification.rs:548-587
also uses `ArenaToMir`). `ast_to_mir` legacy emitters never reach the judged
buffer (same conclusion as MOVE-R0). OGA-07 and any future OGA-BORROW detector
cross-check the SAME buffer — no second authority.

## 12. Dependency direction (lead's architecture, endorsed)

```
SemanticArena                  ← owns BorrowFact truth (M5/RES-5)
   ↓ (authors internally)
Borrow Facts / Provenance      ← borrow_facts + borrow_fact_ids
   ↓ (borrow_fact_for_node)
ArenaToMir                     ← lowering (arena_to_mir.rs:2680-2722)
   ↓
MIR Borrow representation      ← mir.borrows (BorrowData, carrier)
   ↓
OGA-BORROW                     ← future detector (this R0 defines its contract)
   ↓
OGA-NLL                        ← later, NOT now (LOCKED)

OGA-BORROW ──→ OGA-UAM     (future borrow-aware rules may feed/consume UAM, e.g. MoveWhileBorrowed)
OGA-MOVE   ──→ OGA-UAM     (already: MOVE never reverses the UAM verdict)
OGA-UAM   ─X→ OGA-BORROW   (UAM is NOT an authority on Borrow — its audit is move-safe only)
```

Consistency note: today the ONLY borrow cross-check (OGA-07) is an authenticity
check surfaced under OGA-PROV; UAM does not read borrow facts (verified: UAM
detector consumes `canonical_move` only, ownership_gate.rs:1197-1204); the C1
reclassification does not touch OGA-07. The lead's arrow `BORROW → UAM` is a
forward-looking design commitment only — nothing to implement in R0.

## 13. Cases that MUST be Unavailable, never Accept (contract matrix)

| # | Condition | Verdict | Today |
|---|---|---|---|
| U-1 | `CanonicalBorrowTable` missing / authority absent | Unavailable | yes (BORROW_UNAVAILABLE_REASON) |
| U-2 | Any program point with a projection/partial borrow (`&obj.field`) | Unavailable (or D-1 alternative) | n/a (lowers to Constant) |
| U-3 | Any check requiring CFG/liveness/regions/ties (§9 list) | Unavailable | n/a (no such obligation exists) |
| U-4 | Facts/records whose class cannot be resolved (D-3 analog of MOVE-C1) | Unavailable | OGA-07 unchanged; detector future |
| U-5 | `borrow_check.rs`/NLL/polonius/region artifacts | never ingested | guaranteed by input surface |
| U-6 | Non-Identifier borrow sources (`&*p`, `&f()`) | Unavailable / D-1 | lowers to Constant today |

A future OGA-BORROW detector may reach `Satisfied` ONLY on structural evidence
that survives U-1..U-4 (e.g., every golden `BorrowFact` is served 1:1 by a
matching `BorrowData` with consistent kind, on the one shipping MIR). Any
class-independent absence → `Unavailable` (invariant B2 inherited: Unresolved ≠
Copy ≠ Move ≠ any fabricated x).

## 14. Contract draft — OGA-BORROW (design ONLY, for Team 1 review)

The following is the R0 contract for the FUTURE OGA-BORROW detector. It is a
specification; nothing here is implemented in this phase.

**C-B1. Authority:** SemanticArena `BorrowFact` (single writer
`record_borrow_fact`). No new identity invented.

**C-B2. Canonical:** `FactId` resolves in `borrow_facts` AND anchored in
`borrow_fact_ids` (existing double test, §5).

**C-B3. Carrier:** `mir.borrows` (`BorrowData`), one-MIR, forever an execution
record (INV-OWN-A5). `fact: None` = stripped/absence, transported truthfully.

**C-B4. Binding (identity):** one golden fact ⇄ 1:1 emitted `Rvalue::Borrow` ⇄
1:1 `BorrowData`, by exact `location + place + kind` (as OGA-07) under the
one-MIR invariant; place deterministically derived from fact.target name.

**C-B5. Kinds:** `BorrowKind::Shared` ⇔ `mutable=false`, `Mutable` ⇔
`mutable=true`; a kind mismatch between golden fact and MIR event = counter-evidence.

**C-B6. Classification (future detector, mirroring MOVE-C1):**
- resolved+served = Satisfied-class;
- resolved class but unserved (golden fact with no BorrowData event) = the ONLY
  class-legal counter-evidence case (Failed-class) — a ReferenceExpression that
  was promised a borrow but the shipping MIR has no event;
- unresolvable / missing / projection / region-dependent = evidence gap →
  `Unavailable`;
- verdict rule (analogous): any definitive counter-evidence ⇒ Failed; any
  evidence gap (unless a definitive counter-evidence exists) ⇒ Unavailable;
  zero borrows ⇒ vacuously Satisfied.

**C-B7. Verdict precedence:** `Failed ≻ Unavailable ≻ Satisfied`; overall gate
unchanged (§ §1.5/1.12). Unavailable NEVER maps to accept (AC-3).

**C-B8. Non-authority guard:** §10 (§ §1.x inputs only). No `borrow_check.rs`.
No NLL/polonius/region artifacts.

**C-B9. Frozen-obligation interplay:** PROV (OGA-07 = authenticity) stays as is;
UAM/MOVE CLOSED untouched; BORROW→UAM and MOVE→UAM arrows are design
commitments; `UAM ─X→ BORROW`.

**C-B10. One-MIR:** §11.

**C-B11. Owner-output minimum (whenever the detector WP is later opened):** a
report surface like OGA-MOVE's: `borrows_classified`, false-borrow /
false-kind / unresolved counts, locations, diagnostics
(`OGA_BORROW_FALSE_BORROW`, `OGA_BORROW_KIND_MISMATCH`,
`OGA_BORROW_UNRESOLVED` mirrored naming) — NOT part of R0.

## 15. Blockers / open decisions for Team 1

- **D-1 — partial/field borrows.** Today `&obj.field` compiles to `Constant(0)`
  with no borrow, no fact, no record (silent hole, §8). Decide:
  (a) explicit compile error for non-Identifier borrow targets, or
  (b) later projector-aware `BorrowFact` (with a projector identity) inside the
  SAME SemanticArena authority (open the borrow representation, NOT NLL), or
  (c) documented Unavailable. R0 does not implement any; it flags the silence.
- **D-2 — tamper-evident fact↔node binding.** Whether a future `BorrowData`
  gains an optional `source: NodeId` (like MOVE uses node identity) or relies on
  the deterministic loc+place+kind binding. R0: no field added.
- **D-3 — mirror MOVE-C1 exactly?** Confirm the unserved-golden-fact rule in
  C-B6 (only class-legal promise unexecuted ⇒ Failed; else evidence gap ⇒
  Unavailable). Recommend YES for symmetry with MOVE (B2).
- **D-4 — OGA-07 ownership.** Approve keeping OGA-07 under OGA-PROV as
  authenticity while the future OGA-BORROW detector owns structural semantics
  (mirror: UAM's authenticity vs MOVE's semantics split). Recommend keep.

No architecture change was required by the forensics to record these decisions;
if the agreed resolution of D-1..D-4 requires opening NLL or any other locked
obligation, STOP and report — no self-initiated change (lead order).

## 16. Compliance & change log

- No source code modified, no tests added, no commit in this phase (verified:
  working tree borrow-forensics produced only this document).
- UAM/MOVE untouched; NLL/DROP/DBLFREE remain LOCKED; one-MIR preserved.
- Evidence anchors (all file:line current as of this report): §3 table.
- Next step: Team 1 review of this contract; on approval, a separate WORK ORDER
  is required before any implementation WP for OGA-BORROW opens.

---

## 17. Team 1 Review Log (authority-required review, lead 2026-09-21)

Review scope: PASS/FAIL on this contract+evidence draft ONLY. Prohibited all
along: code, tests, commit, opening NLL / DROP / DBLFREE, touching UAM / MOVE,
elevating `borrow_check.rs`, starting any OGA-BORROW implementation. Verified:
no source file, no test, no commit was produced by this review; the only new
artifact of BORROW-R0 remains this document. All evidence anchors below were
re-checked against the working tree at review time.

### 17.1 Itemized findings (each PASS after re-verification against source)

| # | Item | Verdict | Verification |
|---|---|---|---|
| 1 | Real borrow authority = SemanticArena; single writer `record_borrow_fact`, fact only for `Identifier`-targeted `ReferenceExpression`; single lookup door | PASS | semantic_arena.rs:3051-3067, 5799-5820, 3069-3079; arena_visitor.rs:103 |
| 2 | Canonical facts/provenance: FactId index, `borrow_fact_ids` anchor index, double canonical test, E8 chain, truthful `None` transport | PASS | semantic_arena.rs:36, 293-300; ownership_gate.rs:1104-1106, 1148-1156; mir.rs:288-297 |
| 3 | Producer chain SemanticArena → ArenaToMir → MIR borrow; `region:0`; only authority-path emitter | PASS | arena_to_mir.rs:2680-2722 (borrow:2692, region:2708, `_=>Constant(0)`:2720, BorrowData:2704-2714) |
| 4 | Carrier vs Detector: `mir.borrows` = execution record (INV-OWN-A5); OGA-07 under OGA-PROV; no validity detector yet | PASS | mir.rs:283-298; ownership_gate.rs:1104-1191, 1237-1255 |
| 5 | Borrow ↔ Place identity + partial/field-borrow finding (D-1): `&obj.field` → no fact, no `Rvalue::Borrow`, no `BorrowData` (Constant) | PASS | semantic_arena.rs:5813-5818; arena_to_mir.rs:2720 |
| 6 | CFG/NLL boundary: the six §9 groups all demand NLL machinery → remain `Unavailable`; NLL stays LOCKED | PASS | borrow_check.rs:5-23 (stages 1-10 incl. NLL/Polonius), :79 MoveWhileBorrowed; nll.rs / region_inference.rs:1132 consumers |
| 7 | Unavailable matrix U-1..U-6 (never Accept; AC-3 preserved) | PASS | ownership_gate.rs:563, 1038 (static Unavailable today); report §13 |
| 8 | `borrow_check.rs` non-authority: legacy-only invocation, never a gate input | PASS | ast_to_mir.rs:608, :635; ownership_gate.rs:200-210 (input surface) |
| 9 | one-MIR preserved; gate evaluates the shipping buffer; transport built from the same `sema` | PASS | main.rs:822-829 (canonical from `sema.borrow_facts`/`borrow_fact_ids`), :838-839 (one-MIR); certification.rs:549 |
| 10 | Dependency direction incl. `UAM ─X→ BORROW` | PASS | UAM consumes `canonical_move` only, ownership_gate.rs:1197-1204; §12 |
| 11 | D-1..D-4 conformance (lead's four decision points) | PASS | see 17.2 |
| 12 | Extra lead decisions: NO borrow-class invented in `TypePropertyMap`; `borrow_check.rs` stays detector-candidate/legacy surface | PASS | §5 (borrow independent of Copy/Move/Drop classification); §10, C-B8 |
| 13 | Prohibitions honored: no code/tests/commit; NLL/DROP/DBLFREE untouched; UAM/MOVE untouched; only-document deliverable | PASS | §1, §16 |

### 17.2 Decision points D-1..D-4 — conformance details

- **D-1 partial/field borrows**: the finding is accurate and the contract leaves
  exactly the three mandated options open — evidence-gap Unavailable, explicit
  scope exclusion, or later producer correction (report §8, §13 U-2, §15 D-1).
  No option was silently chosen in R0. PASS.
- **D-2 source binding / identity**: contract C-B4 (§14) binds one golden fact ⇄
  one emitted `Rvalue::Borrow` ⇄ one `BorrowData` by exact
  location+place+kind on the one shipping MIR, matching MOVE's strictness
  (fact→place deterministically derivable from the fact's `target` name).
  Confirmed this is a FUTURE-WP requirement: the current OGA-07 record→fact
  step validates FactId resolution+anchoring only (ownership_gate.rs:1148-1188)
  and does not yet assert the 1:1 node-level binding. No gap in the contract;
  D-2 is correctly staged at the (non-authorized) implementation WP. PASS.
- **D-3 MOVE-C1 evidence-gap rule**: adopted verbatim in C-B6/U-4 — missing /
  unresolved / unverifiable borrow evidence = `Unavailable`, never `Accept`;
  only a class-legal golden promise unexecuted in MIR is counter-evidence.
  PASS.
- **D-4 OGA-07 placement**: stays a provenance/authenticity obligation under
  OGA-PROV (report §7, §13, C-B9) — preserves separation of concerns; the
  future OGA-BORROW owns structural semantics. PASS.

### 17.3 Non-blocking notes (explicitly NOT amendments)

1. Item 5's D-1 finding will remain invisible to users until D-1 is resolved:
   today `&obj.field` produces a benign `Constant(0)` with no diagnostic. This
   is a UX/decision matter for the later WP, not a contract defect.
2. The §3 anchor pair `semantic_arena.rs:233-247 / 3051-3067` spans the
   doc-comment through the function; exact fn body is :3055-3067. Cosmetic.

### 17.4 Overall verdict

**OGA-BORROW-R0 — Contract + Evidence report: PASS** (13/13 items; no FAIL,
no amendments required). No locked obligation needs opening as a consequence of
this review. The contract draft is approved for lead endorsement; any
implementation that follows requires a separate WORK ORDER.