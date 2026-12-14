# OGA-UAM — CONTRACT + EVIDENCE DESIGN (R0 Draft)

Date: 2026-09-20
Status: **CONTRACT DRAFT — DESIGN-ONLY / READ-ONLY**
Scope: OGA-UAM only. Builds NO detector. Authorizes NOTHING to run.
Bases (FROZEN): `OWNERSHIP_GATE_CONTRACT_FREEZE_R0.md`,
`OWNERSHIP_GATE_IMPLEMENTATION_CONTRACT_R0.md`,
`OWNERSHIP_GATE_DETECTOR_ROADMAP_R0.md`.
Authority prior: `ORA-05` — `Unavailable` is the only honest verdict until an
obligation's AUTHORITY-GRADE evidence source exists.

---

## 0. Non-goals (hard, unchanged)

- This document drafts the UAM contract + evidence model. It is **not** an
  authorization to build the detector, add a `move_facts` table, touch
  producers, or change verdict code.
- **Forbidden now, in full:** edit `semantic_arena.rs`, edit `arena_to_mir.rs`,
  edit producers, relabel `OwnershipPass`, relabel `borrow_check` as authority,
  inject oracle into verdict, build any real UAM detector, touch `--force`,
  open MOVE/NLL/BORROW/DROP/DBLFREE, open M7/M8/M9, open RES-6,
  cargo / test / build / xtask, commit.
- **Allowed now (only):** repo inspection, architecture analysis, contract
  drafting, evidence model, dependency analysis, acceptance criteria — all
  read-only, all documented here.

---

## 1. Authority surface — grounded (read-only, from the working tree)

| Anchor | Grounding (file:line) | What it proves |
|---|---|---|
| `OGA_UAM` | `src/ownership_gate.rs:78` | obligation code exists, verdict slot wired |
| UAM reason | `src/ownership_gate.rs:85-86` | "no authority-grade use-after-move detector - no UAM evidence source" |
| `Unavailable` | `src/ownership_gate.rs:147` (variant), `235` (`unavailable_obligation`), `249` (OGA-UAM → unavailable) | tri-state verdict is the ONLY honest current state |
| No oracle in verdict | `ownership_gate.rs` verdict arithmetic rounds (R1) — gate verdicts NEVER call oracle | verdict is oracle-free by design |
| Golden evidence template | `src/semantic_arena.rs:270` (`borrow_facts` table), `3022-3023` (`FactId` + push), `3036` (`borrow_fact_for_node`) | the ONE authority-grade table/provenance pattern in the tree; UAM must reuse it, not invent a second one |
| Move surface today | `src/arena_to_mir.rs:625,702` — lowers `Operand::Move`/`Operand::Copy` to MIR | move/copy exist in shipping MIR, but **no move-fact table** is materialized |
| Oracle-only move model | `src/ownership_pass.rs:36` (`moved_fields`), `143`, `810` | `OwnershipPass.moved_fields` is oracle/legacy — **not** authority-grade, must NOT back gate verdicts |
| Copy vs Move property | `src/type_properties.rs:12` (`is_copy`), `83-84` (`is_copy()`), `88` (`needs_drop`) | `TypePropertyMap` is the ONLY legal distinguisher for Copy-vs-Move classification (property map = authority-adjacent, not a move-fact table) |

**Immediate consequence (contract-grounded, not opinion):** OGA-UAM today has
**ZERO authority-grade evidence source**. Therefore the verdict MUST remain
`Unavailable` (and `--force` must not and does not change that). The contract
below defines, but does not yet satisfy, the requirements to reach
`Satisfied`/`Failed`.

---

## 2. Definitions of Use-After-Move in Shahin's model

For OGA-UAM, a **place** `p` at node `N`, and an obligation slot tasked as
"after a move-out of `p`, the consuming use of the **moved value** at `p`":

> **Clarification first (contract-grounded, from the move event itself):** the
> **move** `Operand::Move(type_id, place)` / `Rvalue::Use(place)` **itself reads
> its source place** — that read is PART OF the move/transfer event shake. It is
> a move, not a UAM. **UAM is a DISTINCT, LATER read of the SAME place identity**
> `p` **after** that MoveOut** — a read of the place-read hole the move left
> behind, not the move's own source read. Therefore the move node itself is
> NEVER the checked use; only a later, separate consuming read of `p` (same
> place identity) after the MoveOut is a UAM candidate.

- **Satisfied (evidence-grade):** every CFG-reachable use-of-moved-value after a
  move-out of `p` is preceded by an **init/reinit** of `p` (authority table),
  i.e. no use reads the moved-out hole. Specifically: the gate has a
  `move_fact`-grade record and a place-value invariant proving the moved hole
  is not read.
- **Failed (evidence-grade):** ∃ a CFG path move-out(`p`) → (no reinit) → use of
  moved value at `p`. In Shahin's model: use of a moved-from place where the
  `Place::Local(..)`/projection still names the **same place identity** `p`,
  and the use is of a **non-Copy** type per `TypePropertyMap::is_copy` (a Copy
  type is not moved-out by value → no violation).
- **Unavailable:** the evidence source is absent (today's true state).

Key rule mirrored from the roadmap: **Unavailable never becomes Accept**; a
detector with missing authority input does not exist, so no UAM detector is
claimed until the input exists.

---

## 3. The Place we track

- UAM tracks **one place identity** `p` (a `SymbolId`-rooted place:
  `Local`, field projection, or indexing), not a whole-MIR-global set.
- Place identity = `SymbolId` + projection chain (field/index path). This is the
  `Place` shape the shipping MIR already carries (`PlaceKind` canonical
  identity in the arena; `Operand::Move(_ , place)` in shipping MIR).
- Partial moves are tracked per-field: move-out of `p.f` marks place `p.f`,
  NOT the whole `p` (see §6).

---

## 4. Representing MoveOut / Init / Reinit on shipping MIR

Because we are one-MIR (no rebuilt MIR, no second arena), every UAM fact must
be representable on the **existing shipping MIR + existing SemanticArena**, else
the fact is not authority-grade:

1. **MoveOut** — in shipping MIR this is `Operand::Move(type_id, place)` /
   `Rvalue::Use(..)` consuming a place (`arena_to_mir.rs:625,702`).
   MoveOut MUST be materialized into a canonical `move_fact`-grade record
   (FactId + place + type_id + span + node), the same shape the
   `borrow_facts` table has today (`semantic_arena.rs:270,3022-3023`). Until
   that table exists, no UAM fact exists.
2. **Init** — the starting assignment (e.g. `_1 = ...` that first writes `_1`).
   Represented in the arena's place-state model as the place's initial
   "live value" marker.
3. **Reinit** — a later assignment to the SAME place identity `p` after a
   move-out, which re-establishes the value. In ownership-track terms this is a
   `MoveRecord → ReinitRecord` transition on place `p`.
4. **Never represented by re-processing arena→MIR**: REUSE existing
   `PrefixMap`/projection identities; a reinit is just a later write to the same
   place entry, never a new place.

---

## 5. Partial moves

- Move-out of `p.f` marks only the projection `p.f` as moved; `p.g` stays live.
- Use of `p.g` after `p.f` moved = Satisfied (allowed).
- Use of `p.f` (or of whole `p` where `p.f` is required by the use) = Failed
  candidate based on move-fact + CFG path.
- Whole-place use vs field use is decided by which place the consuming
  `Operand`/argument projects (`PlaceKind` identity in arena; projection in
  shipping MIR).
- `TypePropertyMap::needs_drop` (`type_properties.rs:88`) is consulted for the
  whether drops of partially-moved aggregates are gated later (OGA-DROP), not
  for UAM verdicts (OGA-DROP stays locked).
- **Reading rule (lead correction C, contract-grounded):** a use of a place
  `P` is a UAM candidate iff the moved path equals `P` **or `P` is an
  **ancestor** of the moved path** (whole-place read of a partially-moved
  place). A **non-moved sibling** — `p.g` when `p.f` was moved — stays valid
  (Satisfied). **Reading a parent place after moving a field** (use of whole
  `p` after moving `p.f`, where the use requires `p.f`) is a UAM candidate,
  decided by projection identity (AC-UAM-4).

---

## 6. Copy vs Move — ONLY via TypePropertyMap

- Classification of an `Operand::Move` vs an `Operand::Copy` for the moved-use
  rule is decided **exclusively by `TypePropertyMap::is_copy(type_id)`**
  (`type_properties.rs:12,83-84`): if the moved place's type is Copy, then
  consuming reads do not observe a "hole" (Move semantics do not apply) and
  the obligation is Satisfied for those paths.
- This is the ONLY legal copy/move distinguisher. No oracle, no heuristic, no
  type-name guessing. Any UAM fact must carry the `type_id` so the gate can
  re-check Copy-ness against the property map (differential against
  `Operand::Copy` labels in MIR as a consistency check only, never as a
  verdict input).

---

## 7. Crossing the CFG between move and use

- UAM needs a **gate-owned** path from each `move_fact` to each reachable use.
  This is exactly the CFG structure shipping MIR already provides (block →
  block edges; use at Node `N` in a block reachable from the move's block).
- Design decision (aligns with roadmap, does NOT build NLL yet): UAM only needs
  **forward reachability from move to use** on the existing MIR CFG — NOT full
  NLL liveness/borrow analysis. NLL stays Unavailable/locked; reaching UAM
  Satisfied/Failed does NOT require opening NLL.
- A `move_fact` records its source MIR node/block; the gate cross-checks every
  later consuming use in a CFG-reachable block before emitting `Failed`.
- If the CFG/reachability surface used is only the oracle's, verdict stays
  `Unavailable` (the oracle path is never a gate verdict input).
- **Branch-then-join (lead correction B, contract-grounded):** a move in one
  branch followed by a use of the same moved place `p` at a **join point** is
  **Failed** if that move→use CFG path is reachable — it is NOT `Unavailable`
  and never degrades to `Unavailable` merely because the use sits on a
  different branch. Only an **undecidable conditional reinit** (the gate cannot
  prove a reinit on the taken path) keeps the verdict `Unavailable`; and
  `Unavailable` never becomes Accept (`--force` unchanged, R1 tri-state).

---

## 8. Verdict states and their MIR locations

Each obligation result maps to a concrete MIR location:

- **Satisfied** — for every move-fact `f` on place `p`, no CFG-reachable
  non-reinit use of moved `p` exists (each checked use, if any, is preceded by
  reinit). Evidence: the move-fact set + the checked-use set, each stamped with
  MIR node + span.
- **Failed** — ∃ Concrete use `u` (MIR node + span) of moved place `p` after
  move-fact `f`, with no reinit on the taken path, and
  `!TypePropertyMap::is_copy(type_of(p))`. Report cites the move-fact node AND
  the use node (both MIR locations) — this is the authority-shaped verdict
  ("Failed with evidence at :N1 and :N2"), the same shape Provenance borrow
  uses.
- **Unavailable** — no authority-grade input (today: true for UAM). `--force`
  does not change this; tri-state arithmetic (R1) keeps Unavailable distinct.

---

## 9. Evidence ↔ FactId / provenance

Follow EXACTLY the `borrow_facts` template (`semantic_arena.rs:270,3022-3023,
3036`): a UAM authority table must be a real arena table with
`Vec<MoveFact>`-grade records, each:
- `fact_id: FactId` (table index — provenance),
- `node: NodeId` + `span` (MIR location + source span),
- `place` + `type_id` (Copy/Move decided via TypePropertyMap),
- path/step into `OwnershipForward` obligations as `fac` evidence record keyed
  by `FactId`, so gate verdict `reasons` cite the same FactId the arena emitted.

Until this table exists, there is **no FactId tree for UAM**, so the gate has
nothing to accept — hence Unavailable (honest, contract-compliant).

---

## 10. Position in the verdict pipeline

```
OwnershipForward (obligation OGA-UAM)
      │  (move-facts + use-facts, authority table, keyed by FactId)
      ▼
 OGA-UAM evidence (Satisfied / Failed / Unavailable)
      │
      ▼
 OwnershipGate::evaluate  ──►  GateReport { obligation_verdicts, verdict }
      │                          (GateVerdict::Accept | Reject | Unavailable;
      │                            verdict arithmetic is oracle-free, R1)
      ▼
 overall_verdict (Gate 2)  ──►  aggregated, one-MIR
```

- `Unavailable` in a single obligation → overall verdict remains honest
  (`Unavailable` aggregate path; never silently `Accept`, roadmap §3.2/§5).
- UAM data flows through the SAME gate channel Provenance does; the detector
  (whenever authorized later) only materializes the missing move-fact table and
  connects it to the existing gate channel. NOTHING in this draft builds that.

---

## 11. one-MIR guarantee (no rebuilt MIR)

- All UAM facts are posed over the EXISTING shipping MIR (already lowered once).
- Evidence anchors (lead correction E, tree-grounded): the authority-shaped
  finding surface is `GateDiagnostic` (`src/ownership_gate.rs:185-193`, the
  `{code, message, location, provenance}` verdict slot), and the MIR-location
  carrier is `oga_07_locations: Vec<(usize, usize)>`
  (`src/ownership_gate.rs:226`) — fixed mapping **MIR `Location
  (BlockId, statement)` ↔ `(usize, usize)`**; every UAM Satisfied/Failed
  stamps BOTH `(BlockId, statement)` tuple pairs (move + use).
- No re-run of `arena_to_mir`, no second MIR, no new arena pass at verdict time.
- Move/copy classification = `TypePropertyMap` query on the required `type_id`
  already present in the MIR operand (`arena_to_mir.rs:625,702` carry it).
- Therefore: one-MIR, one arena instance, one gate — verified against the exact
  producers that today emit: Provenance (authority-grade), and nothing else.

---

## 12. Acceptance criteria (for a FUTURE, separately-authorized milestone)

AC-UAM-1. A canonical `move_facts` arena table exists (FactId-keyed) BEFORE any
UAM verdict can be Satisfied/Failed. Until then OGA-UAM = Unavailable.
AC-UAM-2. Copy-vs-Move for every UAM fact is decidable via
`TypePropertyMap::is_copy`; a type is Copy → its move is not a UAM hazard.
AC-UAM-3. Every Satisfied/Failed carries MIR location + span + FactId for both
the move and the (checked/offending) use.
AC-UAM-4. Partial-move: moving `p.f` never fails `p.g` uses; whole-place use of
a partially-moved `p` is decided by projection identity.
AC-UAM-5. `--force` semantics unchanged: never turns Unavailable into Accept;
verdict stays tri-state (oracle-free).
AC-UAM-6. No producer, no arena_to_mir, no ownership_pass relabel, no oracle in
verdict; MOVE/NLL/BORROW/DROP/DBLFREE, M7–M9, RES-6 stay locked; **one-MIR
holds** — verdict over the existing shipping MIR only, no rebuild, no second
MIR, no new arena pass.
AC-UAM-7. **No false findings on Copy/Drop fixtures + preserved carrier
semantics** (lead correction D): a Copy-typed place's consuming use is never a
UAM `Failed`; a Drop-typed (`needs_drop`) place's move/drop is never a UAM
verdict input; and the move-carrier preserves the Copy-vs-Move classification
exactly per `TypePropertyMap` (sole authority).

---

## 13. Boundary statement (unchanged)

This contract DRAFT commits to nothing executable. No cargo, no test, no
build, no xtask, no detector, no production edit, no commit. The lead decides
next: freeze this contract (enter Execution Gate) or return for revision.
