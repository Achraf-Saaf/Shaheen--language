# MOVE-R0 — Contract + Evidence Report (OGA-MOVE)

> R0 phase: **DESIGN / FORENSICS ONLY**. No production code changes,
> no verdict changes, no detector, no second MIR, no `--force` changes,
> no oracle into verdict, no commit, no new implementation tests.
>
> This document was delivered **AS-IS** by Team 2, per lead instruction
> ("بعد أن يرجع Team 2 بتقرير MOVE-R0، أعطني التقرير كما هو").
>
> **LEAD DECISION (official):** MOVE-R0 = **ACCEPTED WITH MANDATORY
> AMENDMENTS → IMPLEMENTATION AUTHORIZED.** Amendments A–D are binding and
> are folded into this document in **§10**; the Implementation Work Package
> R0 scope is fixed in **§11**. No new contract round.
>
> Dependency roadmap position: `UAM (closed) → MOVE Contract+Evidence (this,
> amended) → IMPLEMENTATION WP (open) → Closure Review`.

---

## 0. Reference state

Frozen authority state this report builds on (see
`OWNERSHIP_GATE_UAM_CONTRACT_AND_EVIDENCE_R0.md` and
`OWNERSHIP_GATE_UAM_MOVE_CARRIER_PRODUCER_CONTRACT_R0.md`):

- **OGA-PROV** LIVE. **OGA-UAM** CLOSED/VERIFIED (🔒) — canonical Move table +
  `MirMoveRecord` carrier + UAM detector + Gate integration, all closed.
- **OGA-MOVE** LOCKED → this R0 opens it for *design* only. The Gate today
  reports it `Unavailable` with a truthful reason (`ownership_gate.rs:106-107`).
- **OGA-BORROW / OGA-NLL / OGA-DROP / OGA-DBLFREE** LOCKED — out of scope.
- The Gate never fabricates a verdict; `Unavailable` never maps to success.

---

## §1. حصر MoveData / MovePath / init / reinit

Inventory of every move-structure system in the tree, with anchors.

### 1.1 `move_tracking.rs` — the rustc-style module (LIVE, one production consumer)

A self-contained mirror of `rustc_mir_dataflow::move_paths`:

- `MovePath` `move_tracking.rs:23` — `{ place, parent, children, is_moved }`.
- `MoveOut` `:36` — `{ path, location }`.
- `Init` `:45` — `{ path, location, is_reinit, kind: InitKind }`; `InitKind`
  `Deep/Shallow`.
- `MoveData` `:73` — `paths`, `place_to_path`, `move_outs`, `inits`,
  `location_to_moves`, `path_to_moves`, `location_to_inits`.
- `MoveData::build_from_mir(mir)` `:104` — one structured pass over
  blocks/instructions:
  - `Assign(place, rvalue)` → `Init` for the LHS place; `is_reinit`
    computed from prior `path.is_moved` (`:122`).
  - `Rvalue::Use(_, Move(_, p))` → `record_move` `:137-139`.
  - `FieldAccess { object: Move(_, p), .. }` → partial move `:140-144`.
  - `StructConstruct` with `Move` fields → `:146-153`.
  - **`Drop(place)` is recorded as a `MoveOut`** `:157-170` — a drop is
    registered in the move-out index (drop-as-move-out approximation).
  - **`StorageDead(local)` sets `is_moved = true`** `:171-178`.
- Hierarchy: `get_or_create_path` (recursively creates parent paths) `:210`,
  `is_moved` `:278`, `is_moved_or_child_moved` `:283`, `is_ancestor_moved` `:301`,
  `is_effectively_moved` `:314`, `all_children_moved` `:320`,
  `move_path_hierarchical` `:333`, `init_path_hierarchical` `:343`.

**Sole production consumer:** `drop_elaboration.rs:120`
(`MoveData::build_from_mir(mir)`), on the LEGACY pipeline only
(`ast_to_mir.rs:587,619`; `borrow_check.rs:890`). **Not on the arena/shipping
path and not on the Gate path.**

Caution flags (evidence, not fixes):

- `build_from_mir` is **single-pass, not a CFG dataflow fixpoint**: `is_moved`
  is one global bit per path, not a per-point bit set. Branch joins, loops and
  *re-init-after-move on another path* are not modeled precisely.
- `MaybeUninitializedPlaces::compute` `move_tracking.rs:391` **ignores `_mir`**
  (parameter is unused) and is order-insensitive: start all-uninit, remove every
  recorded init, add every recorded move-out. **Not authority-grade.**
- `DenseLocationMap` `:430` and `PerPointDataflowState` `:492` are scaffolding
  with **no consumer anywhere** (module-internal only).

### 1.2 `mir.rs` — the simple MIR-side MoveData (scratch/tests only)

- `MovePathId` / `MovePathState (Unmoved|Moved|Borrowed)` / `MovePath` /
  `MoveData` `mir.rs:816-940`.
- Consumers: `ast_to_mir.rs:69` (`move_data` field), `:353` (reinit),
  `:3403/:3560` (save/restore across closure lowering). It is **never queried
  for semantics** — scratch state for legacy closure capture.

### 1.3 `borrow_check.rs` — legacy borrow checker move handling

- Move/borrow rules over `Operand::Move` `borrow_check.rs:360-634` and the
  operand walk `:1261-1454`.
- Own `MaybeUninitializedPlaces` `borrow_check.rs:910-1011` — a real
  union-based forward analysis ("this matches Rust").
- Pipeline: legacy only (`ast_to_mir.rs:608,635`); emits `UseOfUninitialized`
  diagnostics. Not fed to the Gate.

### 1.4 reinit semantics (drop domain, LOCKED)

- Move→re-init is the `DropStyle::Conditional` machine in `drop_elaboration.rs`
  (test `test_drop_style_conditional` `drop_elaboration.rs:684-693`, snapshots
  `merge_branches` `:718+`). This is **OGA-DROP** territory — locked, not opened
  by this R0.

### 1.5 Golden move events (the authority)

- `MoveFact` `semantic_arena.rs:250-274` — `{ kind: MoveTransferClass, source,
  host, ty, span, root }`.
- `SemanticArena::move_facts` `:306`, `move_fact_ids` `:309`; materializer
  `materialize_move_facts` `:3457`, per-host `maybe_record_move_fact` `:3368`
  with `MoveTransferClass::{Bind,Assign,StructField,Return}` `:3402-3441`;
  lookup `move_fact_for_node` `:3105`.
- **These golden events are per-arena-node** (source `Identifier` node), the
  contract-level "this transfer performs a move".

---

## §2. تحديد المصادر الوحيدة لسلطة Move داخل Gate

Amendment A (mandatory): authority and evidence are separated. There is
**no single, independent "Move authority" composed of
`CanonicalMoveTable + TypePropertyMap + MIR`**. The layers are:

```
SemanticArena / TypePropertyMap
        │
        │ classification authority (type/Copy class)
        ▼
   ArenaToMir
        │
        │ canonical MoveFact / FactId  (producer / materializer)
        ▼
 canonical_move  (CanonicalMoveTable = Gate *evidence carrier*)
        │
        ▼
   OGA-MOVE   (detector judges the shipping MIR — the representation)
        │
        ▼
    OGA-UAM
```

Per role:

| Role | Holder in the tree |
|---|---|
| type/Copy **authority** | `TypePropertyMap` (`type_properties.rs:60`) — the ONLY classification authority |
| golden semantic Move fact | `SemanticArena::MoveFact` / `move_facts` / `move_fact_ids` (`semantic_arena.rs:250-309`) |
| **producer / materializer** | `ArenaToMir` (`arena_to_mir.rs:3636-3684`) + `semantic_arena` materializer (`:3368-3457`) |
| Gate **evidence carrier** | `CanonicalMoveTable` (`main.rs:826-829`) — carries `FactId`-anchored evidence INTO the Gate |
| representation being judged | the **shipping MIR** (`main.rs:841-869`, one-MIR identity) |

**No independent fifth Move authority exists.** `CanonicalMoveTable` is
authority-grade *evidence* inside the Gate (`mir.rs:324-326`: `fact = Some`
= anchored to the golden authority) — it does not decide what a Move *means*;
only `TypePropertyMap` + the golden `MoveFact` set do that.

Accordingly:

- **Authority grade:** `TypePropertyMap` (class) + golden `MoveFact`s
  (semantic event) joined with the shipping MIR's executed
  `Operand::Move`/`MirMoveRecord` **by `FactId`** (produced by
  `ArenaToMir`).
- **Everything else is disqualified from authority:** `move_tracking`,
  `mir::MoveData`, `borrow_check`, ownership pass, validators (see §4).

---

## §3. ربط Move بـ `TypePropertyMap::is_copy` + semantic MoveFact — دون جدول Copy/Move ثانٍ

Amendment B (mandatory): **`!is_copy(type)` alone is never the reason to emit
`Operand::Move`.** A Move requires all three, jointly:

```
semantic MoveFact (golden event)
        +
canonical source/place identity (FactId → MIR place)
        +
TypePropertyMap classification (registered + non-Copy)
        ↓
   Operand::Move
```

non-Copy ≠ "every use is a Move" — there must be a semantic transfer event.
There is no second Copy/Move table:

- One `TypePropertyMap` (`type_properties.rs:60-95`), propagated into
  `OwnershipInput` (`main.rs:815`), probed by the materializer and the carrier.
- Carrier emission rule (the tenet to carry into OGA-MOVE):
  `arena_to_mir.rs:3636-3677` — emit `Operand::Move` **only** when the source
  is a direct identifier read **whose type is registered and non-Copy** in
  `TypePropertyMap` **and** the authority has a golden move fact for the node.
  Every other read stays `Operand::Copy`.
- **Presence-gap rule (formal invariant B2, Amendment C):** absence of a type
  in the map is a presence gap — **absence/unresolved registration ≠ proof of
  Move**. Unresolved properties yield an **evidence gap / `Unavailable`**
  where the verdict requires the property; they never fabricate a Move
  (`arena_to_mir.rs:3655-3659`).

### §3.1 Formal invariant B2 (mandatory Amendment C — RESOLVED AT IMPLEMENTATION)

The dual unregistered-type default is **prohibited**:

1. `TypePropertyMap::get()` defaulting to **`move_type()`** for unregistered
   `TypeId` → `is_copy == false` (`type_properties.rs:78-80`).
2. The materializer/carrier **presence probe** (`iter().any(...)`) treating
   absence as **Copy** (`arena_to_mir.rs:3658`).

**Invariant:** absence/unresolved registration is neither Copy nor Move — it is
**Unresolved**. The authority API (`TypePropertyMap`) exposes a tri-state
classification so that:

- `Resolved(Copy)` → copy reads only; never a Move event.
- `Resolved(Move)` → a Move requires the golden semantics event on top.
- `Unresolved` → **evidence gap**: the carrier emits no fabricated Move, and
  the detector reports `Unavailable` where the property is required (never
  `Satisfied`, never `Failed`).

Legacy advisory consumers that call `is_copy(tid)` directly
(`ownership_pass.rs:656,787,808,862,1064,1101`) remain non-authority; the
authority consumers (carrier, detector, Gate) use the tri-state
classification only. This formalizes the fix so the UAM-era contradiction is
not re-litigated and no old-style "default-to-Move" error is reintroduced.

---

## §4. حصر مصادر Move الحالية وتصنيفها

Complete enumeration of `Operand::Move` sources and consumers in `src/`
(100+ matches), classified into four tiers.

### 4.1 Production candidate (authority-grade, this R0 keeps them)

| Source | Anchor | Class |
|---|---|---|
| Golden move events (`MoveFact`) | `semantic_arena.rs:250-274,:306,:309,:3368-3457` | event authority |
| Copy/Move class (`TypePropertyMap`) | `type_properties.rs:60-95` | class authority |
| **Only** production emission | `arena_to_mir.rs:3674` (`lower_transfer_operand`) | executed move |
| Move record attach | `arena_to_mir.rs:3684` (`add_move_note`) | evidence transport |
| Transport into Gate | `main.rs:814-831` (`CanonicalMoveTable`) | gate input |
| UAM evaluation over the set | `ownership_gate.rs:583` (`evaluate_uam`), `:411-580` (cross-check, served-records) | gate consumer |

`arena_to_mir` also pattern-matches `Operand::Move` at `:641,:718,:2841,
:2861,:3401,:3515,:3723,:3739,:3760` — but only as consumers for lowering
place/type extraction; `:4005` explicitly bans re-emission ("it must NOT be
`Operand::Move` (the authority carrier ...)").

### 4.2 Legacy-oracle (facts absent — `fact: None` by contract)

| Source | Anchor |
|---|---|
| ast_to_mir bind/assign operand move | `ast_to_mir.rs:1926` |
| ast_to_mir return result move | `ast_to_mir.rs:3235` |
| ast_to_mir match tag moves | `ast_to_mir.rs:4439,:4533` |
| ast_to_mir by-value call argument moves | `ast_to_mir.rs:5186` |
| ast_to_mir receiver moves | `ast_to_mir.rs:5972,:6041,:6068,:6226` |
| legacy borrow checker | `borrow_check.rs:360-634,:1261-1454,:910-1011` |

All legacy-emissions carry **no** `MirMoveRecord` and **no** golden `FactId`
(`mir.rs:324-326` documents this as the legacy/oracle trait). They feed the
legacy pipeline (`generate_mir_from_program`, certification, fuzzer,
borrow-check) — never the shipping Gate buffer.

### 4.3 Diagnostic-only (hard checks, but not Gate authority)

| Source | Anchor |
|---|---|
| MIR validator used-after-move (outer belt) | `mir_validator.rs:742,:775`; invoked `arena_to_mir.rs:1243` |
| verifier used-after-move | `verifier.rs:841,:866` |
| ownership pass (print-only advisory) | `main.rs:692-717` — explicitly *"Differential/Advisory (print-only، ليست سلطة الحكم)"*; `ownership_pass.rs:1052-1134` |

The outer belt (`mir_validator`) is the client that hard-rejects
used-after-move in the shipping path (`main.rs:748-755`); it is a MIR
validator, **not** the Gate, and OGA-MOVE does not replace it.

### 4.4 Dead / unconnected

| Source | Anchor |
|---|---|
| `mir.rs::MoveData` (scratch + self-tests) | `mir.rs:816-940,:1299-1347`; `ast_to_mir.rs:353,:3403,:3560` |
| `move_tracking::DenseLocationMap` / `PerPointDataflowState` | `move_tracking.rs:430,:492` — no consumer |
| `move_tracking::MaybeUninitializedPlaces::compute` (ignores `_mir`) | `move_tracking.rs:391` — no gate consumer |

---

## §5. كيف تنتقل authority-grade Move evidence إلى Ownership Gate

Transport roles (Amendment A): the **carrier** (`CanonicalMoveTable` +
`MirMoveRecord`) carries evidence; it is not an authority. Current (UAM-era)
transport, re-used unchanged for OGA-MOVE:

1. `SemanticArena.analyze` materializes golden events →
   `move_facts`/`move_fact_ids` (`semantic_arena.rs:3368-3457`).
2. Driver lifts them into the transport:
   `main.rs:826-829` (`CanonicalMoveTable { move_facts, move_fact_ids }`).
3. `OwnershipForward::new(input)` `main.rs:831`; registered first
   (`main.rs:844`); evaluated over the **shipping MIR buffer only**
   (one-MIR identity assert `main.rs:866-869`).
4. `evaluate` → `evaluate_uam(mir_functions, table)` `ownership_gate.rs:583`,
   which resolves the authoritative move set:
   - emitted `Operand::Move` end-points `collect_emitted_moves` `:416`,
   - every emission must have a **matching `MirMoveRecord` carrying
     `fact = Some`** (anchored) `:597-633`,
   - every golden fact must be **served** by at least one record
     `:680-703` (AC-PROD-5 false-Copy audit),
   - terminal records re-anchored via `effective_record_location` `:404`.

**OGA-MOVE plugs into the same transport** — it is a new obligation
(`owned_obligations` `ownership_gate.rs:511-521`, constant `OGA_MOVE` `:97`)
evaluated over the *same* `CanonicalMoveTable + TypePropertyMap + shipping MIR`
triple. No new authority input is proposed. The `MoveTransferClass` basis
(`:128-134`) is the C4 promised/preformed balance the move set reasons over.

---

## §6. Dependency: OGA-MOVE → OGA-UAM (NOT the reverse)

Contract direction, per lead rule — *canonical Move event ↓ OGA-MOVE ↓
OGA-UAM*:

1. **Golden move events** (`move_facts`) are produced once by the materializer.
2. **OGA-MOVE** consumes them + the executed emissions: validates move
   semantics (class correctness, member-of-set legality, one-to-one execution)
   and outputs the **sanctioned move set** (the authoritative,
   FactId-anchored moves that are legal).
3. **OGA-UAM** consumes **only** that sanctioned set via
   `scan_use_after_move` (`ownership_gate.rs:463`) — it MUST NOT re-derive the
   move set itself.

Why: UAM answers "after this legal move, is the place still read?" — if the
move set itself is unchecked, UAM would be evaluating "uses-after *(possibly
illegal)* moves". Ordering OGA-MOVE upstream gives UAM a guaranteed-legal,
exactly-once basis. Reverse ordering (UAM first) would make UAM the de-facto
move-set authority — explicitly forbidden.

(Gate evaluation order after implementation: OGA-MOVE resolution → OGA-UAM
scan. No reordering is done in this phase.)

---

## §7. false-Move / false-Copy — semantics خاصية لـ MOVE

Distinct from the already-closed UAM false-Move/false-Copy (end-point ↔ record
↔ fact balancing in §5.4):

**OGA-MOVE false-Move** — a `MoveFact` that is *illegal as a move* at its
location:

- source place not available for the move at that exact path (uninitialized /
  already moved out on that path);
- partial-move hierarchy violation (moving a parent whose child is moved, or
  vice-versa, per `MovePath` hierarchy: `is_effectively_moved`, `move/init_path
  hierarchical` in `move_tracking.rs:283-343`).

These cannot be resolved with today's order-insensitive state — they require
**location-keyed init-state dataflow**. R0 therefore *specifies* the semantics
and defers the machinery to the MOVE Detector WP (blocker B1).

**OGA-MOVE false-Copy** — a *copy class produced where the authority says move,
or a move where the authority says copy*:

- a `MoveFact` (i.e. a move event) emitted for a **Copy-class** place — since
  the materializer never creates facts for Copy types
  (`semantic_arena.rs:3656-3659`), any such emission is an anomaly → OGA-MOVE
  false-Copy; and
- the complementary case of the UAM false-Copy: golden fact unserved remains
  **OGA-UAM-FALSE-COPY** (already closed). OGA-MOVE must not re-consume it.

Keep the two families distinct (codes `OGA-MOVE-FALSE-MOVE`,
`OGA-MOVE-FALSE-COPY` vs `OGA-UAM-FALSE-MOVE`, `OGA-UAM-FALSE-COPY`) — same
words, separate obligations, separate evidence.

---

## §8. Operational acceptance criteria (MOVE)

To be satisfied by the eventual MOVE Carrier/Detector implementations; stated
here as the acceptance contract (unchanged verdict discipline:
`Failed ≻ Unavailable ≻ Satisfied`, `overall_verdict` `ownership_gate.rs:527-540`):

- **AC-MOVE-1** — every emitted `Operand::Move` in the shipping MIR is served
  1:1 by a `MirMoveRecord` with `fact = Some(anchored)`. No orphan moves.
- **AC-MOVE-2** — the sanctioned move set derives **only** from the layered
  authority + evidence: `TypePropertyMap` classification (registered + class),
  golden `SemanticArena::MoveFact`s, and the carrier evidence in
  `CanonicalMoveTable` over the shipping MIR. No second move table, no
  independent Move authority.
- **AC-MOVE-3** — every golden move event is consumed by exactly one served
  record (promised/preformed 1:1) and none is doubled or dropped.
- **AC-MOVE-4** — init-state legality per path: at each record's (anchored)
  location the source is available (blocker B1 — implemented by the Detector).
- **AC-MOVE-5** — class correctness by the **tri-state rule (§3.1)**: no
  OGA-MOVE false-Copy; unresolved ⇒ evidence gap / `Unavailable`, never
  fabricated Move or Copy.
- **AC-MOVE-6** — OGA-MOVE reports `Satisfied/Failed/Unavailable`; `Unavailable`
  never Accepts; existing 27 `ownership_gate` tests remain green; driver exit
  semantics unchanged.
- **AC-MOVE-7** — OGA-UAM consumes only the OGA-MOVE-sanctioned set
  (dependency §6).

---

## §9. Architectural blockers

Amendment D (mandatory): **Carrier ≠ Detector.** B1/B5 (and all
CFG/init-state/dataflow concerns) are **Detector** concerns; the Carrier is
not extended to solve them.

- **B1 — no CFG init-state dataflow available to the Gate (DETECTOR gap).**
  The only init-state machinery is legacy/oracle (`borrow_check.rs:910-1011`)
  or order-insensitive (`move_tracking.rs:391`, `_mir` unused). AC-MOVE-4 and
  the OGA-MOVE false-Move *illegality-at-path* class require a
  location-keyed, per-point init-state produced *for the shipping MIR*. That
  is the MOVE **Detector** (own work package, after Carrier). The Carrier in
  this WP must NOT attempt to solve it.
- **B2 — dual unregistered-type default (§3.1).** Formally resolved by the
  tri-state classification authority (Amendment C): `Unresolved` → evidence
  gap / `Unavailable`, never fabricated Move.
- **B3 — legacy emissions are fact-less.** ast_to_mir moves (est. 9 sites, §4.2)
  carry no facts/records. OGA-MOVE is **arena/shipping-MIR-only** (enforced by
  one-MIR identity, `main.rs:866-869`); any cross-pipeline use is out of scope.
- **B4 — terminal-index provisionality.** `MirMoveRecord.terminal`
  (`mir.rs:322`) and re-anchoring `effective_record_location` (`ownership_gate.rs:404`)
  must be used for location-keyed init lookup; OGA-MOVE must key on the
  *anchored* location.
- **B5 — drop-as-move-out ambiguity (DETECTOR concern).** `move_tracking`
  records `Drop` as a `MoveOut` (`move_tracking.rs:157-170`). OGA-MOVE counts
  only golden-event-backed **user moves** as user moves — and even that must be
  evidenced; `Drop`/`StorageDead` never constitute a semantic Move **in the
  Carrier** (Amendment B: only golden `MoveFact` transfer hosts do).

---

## §10. Mandatory amendments adopted (lead decision, binding)

**MOVE-R0 = ACCEPTED WITH MANDATORY AMENDMENTS → IMPLEMENTATION AUTHORIZED.**
No new contract round. The four amendments:

- **A — Authority ≠ Evidence.** Replaces any phrasing of a single
  "Move authority" (`CanonicalMoveTable + TypePropertyMap + MIR`) with the
  layered model in §2: `TypePropertyMap` = type/Copy authority;
  `SemanticArena::MoveFact` = golden semantic Move fact;
  `ArenaToMir` = producer/materializer; `CanonicalMoveTable` = Gate evidence
  carrier; shipping MIR = the representation judged. **No independent fifth
  Move authority.**
- **B — semantic MoveFact gate.** `!is_copy(type)` alone never emits
  `Operand::Move`. Move requires `semantic MoveFact + canonical
  source/place identity + TypePropertyMap classification` (§3).
- **C — B2 formal invariant.** Unresolved/unregistered property never
  auto-converts to Move; absence = evidence gap / `Unavailable` where
  required, never fabricated Move (§3.1).
- **D — Carrier ≠ Detector.** B1/B5 and all CFG/init-state/dataflow concerns
  belong to the Detector, never the Carrier (§9).

## §11. Implementation Work Package R0 (opened)

After amendment adoption, per lead order:

- Build **Move Carrier** in `ArenaToMir` bound to `SemanticArena::MoveFact`
  (`FactId` canonical identity).
- Use `TypePropertyMap::is_copy` as the Copy/Move **classification** source and
  pin presence/unresolved semantics (B2) via the tri-state classification API.
- Prove **source → MIR place identity** anchored by `FactId`.
- Produce `canonical_move` evidence (golden events ↔ served records).
- `Drop`/`StorageDead` are **never** semantic Moves.
- One-MIR identity maintained; `ast_to_mir` / `move_tracking` /
  `borrow_check` are **not** production authority.
- Build **OGA-MOVE detector** per B1–B5 with evidence classes: true Move,
  true Copy, false Move, false Copy, unresolved property, partial move,
  reinitialization (partial move / reinit evidence within scope, else a
  documented evidence gap).
- Wire detector into the Gate: tri-state `Satisfied / Failed / Unavailable`;
  no reverse change to OGA-UAM.
- Full acceptance tests + one implementation report.
- **Frozen boundaries:** OGA-UAM CLOSED/VERIFIED 🔒 (protected; touched only
  on a proven regression); BORROW/NLL/DROP/DBLFREE/M7–M9/RES-6 LOCKED; no
  oracle in the verdict; no second MIR; no `--force` change; no commit before
  Closure Review. On a blocker crossing a locked boundary → STOP + report,
  no workaround.

## Appendix A — real tree evidence

All anchors verified by read/grep on the working tree `A:\wtd\wtd`:

- Produced above; every `file:line` is a live anchor.
- `Cargo` test state (from UAM closure): lib **1708 passed / 0 failed / 7
  ignored**; `ownership_gate` **27**; `arena_to_mir` **105**; `semantic_arena`
  **122 (+5 ignored)**; `mir` **274**. Integration target
  `differential_different_sources_produce_different_pipeline`
  (`tests/differential_tests.rs:100`) remains red — E17 inferred-template
  regression, proven independent of UAM, untouched here.

**✓ End of MOVE-R0 (amended). Status: ACCEPTED WITH MANDATORY AMENDMENTS →
IMPLEMENTATION AUTHORIZED. Implementation Work Package R0 open (§11).**