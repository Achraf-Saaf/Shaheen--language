# OGA-DROP (R0) — Drop Correctness / Exactly-Once-Drop: Contract and Evidence Report

**Phase:** OGA-DROP-R0 Contract + Evidence (read-only forensics)
**Author:** Single team (Team 1 dissolved; this phase authored and then reviewed by the one remaining team, per Lead directive "ستكون فريق واحد")
**Date:** 2026-09-22 (session date)
**Status:** **CLOSED / VERIFIED 🔒 by Lead decision (2026-09-22)** — recorded in `decisions/OWNERSHIP_GATE_DROP_CLOSED_VERIFIED_R0.md`; Closure Review PASS (`DROP_R0_CONTRACT_AND_EVIDENCE_REPORT_CLOSURE_REVIEW.md`). Drop-schedule detector / canonical drop authority NOT claimed. OAD-D-1..7 (and NLL OAD-1..7) OPEN/DEFERRED for any future WP.
**Companion status line:** Frozen baseline — OGA-UAM / OGA-MOVE / OGA-BORROW = CLOSED / VERIFIED; OGA-NLL-R0 = CLOSED / VERIFIED (contract-only, OAD-1..7 deferred); **OGA-DROP-R0 = CLOSED / VERIFIED (contract-only, drop authority NOT claimed)**; OGA-DBLFREE = LOCKED.
**Phase constraint honored:** READ-ONLY. No `src/` edits, no tests written, no cargo/build/test runs, no commit. All citations below were verified by direct Read/Grep/Glob of the working tree (`A:\wtd\wtd`) on this session.

---

## 1. Executive Summary

This phase produced the authoritative contract + evidence inventory that will govern any future **OGA-DROP — drop correctness / exactly-once-drop** detector on the **shipping MIR** of the Shahin compiler (`A:\wtd\wtd`).

Three findings dominate:

1. **No canonical drop-schedule evidence exists anywhere on the shipping path.** `SemanticArena` emits borrow facts and move facts only — there is **no** `DropFact`, no `drop_facts`/`drop_fact_ids`, no `record_drop`, and no drop channel parallel to `BorrowFact`/`MoveFact` (grep-verified zero matches). The transport carries `canonical` (borrow table) and `canonical_move` (move table) (`main.rs:822-829` → `OwnershipInput`, `ownership_gate.rs:218-227`) — **no canonical drop table slot exists**. `MirFunction` has `borrows` (`mir.rs:561`) and `move_records` (`mir.rs:564`) — **no `drop_records`**. The gate's only `Drop`-related content is the obligation declaration itself: **OGA-DROP = Unavailable ("no drop-schedule evidence source — drop correctness not gate-checkable today")** (`ownership_gate.rs:139-140`).

2. **The shipping pipeline DOES emit drops — but as a static, unconditional scope-exit emission, never as a schedule.** `ArenaToMir::drop_all_active_locals` (`arena_to_mir.rs:685-711`) appends `Instruction::Drop(Place::local_only(local_id))` (`:705`) + `Instruction::StorageDead` (`:708`) for every local whose type "needs drop" by a **static type walk** (`type_needs_drop_static`, `:713-726`), at five scope-exit lowering sites (`:1179`, `:2094`, `:2178`, `:2300`, `:3632`). There is **no conditional drop, no drop flag, no partial-move handling** on the shipping path: the rust-style elaboration machinery (`drop_elaboration.rs`) that would turn `Drop` into a per-path correct schedule is **legacy-only** (`ast_to_mir.rs:587,:619`; `borrow_check.rs:890`). The richer drop-flag/partial-move model (`DropStyle`, `DropFlagMode`, `DropFlagState`, `InitState`, `drop_flags`) exists only there.

3. **The one-MIR proof holds for the drop question as well.** Drops are born inside the shipping single buffer during lowering (`arena_to_mir`), the gate judges that same buffer first (`main.rs:865`) under a pointer-identity assert (`main.rs:866-870`), and in-place canonicalization/optimization/codegen mutate the same allocation (`main.rs:945-985`, `:1033`, `:1066`). Any future DROP detector must judge exactly that buffer — the pristine scope-exit emission — because post-gate transforms are not judged.

**Headline architecture conclusion (Sec. 7-9):** A future OGA-DROP detector is admissible **only as another gate-owned obligation** attached to the **canonical evidence channel** (Arena facts → `ArenaToMir` carrier → `OwnershipInput` → `OwnershipForward`), computed over the **single shipping MIR buffer**, with **MOVE as the sole supplier of move-out truth** (a moved value's drop obligation dies with the move), with **CFG** providing path order, and with `drop_elaboration.rs` / `nll.rs` drop helpers / `liveness_advanced::compute_drop_tracking` / `polonius` UAD+dangling / `custom_destructors` **fenced as dataset/oracle references only**. It must not create a second verdict authority, must not re-derive moves, and must not read a second MIR.

Net effect today: **OGA-DROP stays `Unavailable`/no-verdict.** This report supplies the contract; implementation is gated on the preconditions in Sec. 13. **OGA-DBLFREE is a successor obligation of OGA-DROP** (exactly-once-drop is the evidence DBLFREE's "double-free detector" needs, `ownership_gate.rs:141-142`), which is why DROP precedes DBLFREE and DBLFREE stays LOCKED.

---

## 2. Authority Inventory (answers to Q DROP-A)

**DROP-A.1 — What is the canonical authority determining drop correctness today?**

There is **no production authority** for drop schedules. Concretely:

- The only production verdict authority is the **Ownership Gate** (`ownership_gate.rs:1-10` "SOLE production verdict authority"; `OwnershipForward` `:375-378`; pass `name()` "ownership-gate" `:1648-1649`, `PassKind::Validation` `:1653`; registered/run `main.rs:844,:865`).
- The gate's obligation table **defines OGA-DROP out of authority**: `ownership_gate.rs:36` → `| OGA-DROP | Drop correctness | Unavailable (no checker) |`. The gate-wide no-verdict ceiling is documented at `ownership_gate.rs:22-27,:39-42`: the overall verdict can never exceed `Unavailable` while NLL/DROP/DBLFREE lack evidence sources.
- The mandatory obligation surface hard-codes OGA-DROP as irrevocably Unavailable: `owned_obligations` (`ownership_gate.rs:620-639`) appends `unavailable_obligation(OGA_DROP, "drop correctness", DROP_UNAVAILABLE_REASON)` at `:636` (NLL `:635`, DBLFREE `:637`), independently of any input.
- There is **no gate branch, no pass, and no CLI path** that turns a drop schedule into a verdict anywhere on the shipping path. Grep of `ownership_gate.rs` for `Instruction::Drop|needs_drop|elaborate_drop|compute_drop` yields **zero rows inside the gate file itself** — the gate never touches drop machinery at all.

Therefore: the canonical authority question has **no incumbent**; a DROP obligation would be established solely by a future gate-owned detector meeting this contract.

**DROP-A.2 — Do canonical drop-schedule data exist tied to a fact channel?**

**No.** The canonical fact surfaces are borrow and move only:

- `SemanticArena` holds `borrow_facts`/`borrow_fact_ids` and `move_facts`/`move_fact_ids` (channels built by `record_borrow_fact` `semantic_arena.rs:3055-3067`/`record_move_fact` `:3085-3096`); grep for `drop_facts|drop_fact_ids|DropFact|record_drop|DropKind` in `semantic_arena.rs` is **zero**.
- The only drop-adjacent token in the arena is the **custom destructor registry**: `custom_destructors: HashMap<String,String>` (type name → destructor function name; `semantic_arena.rs:339-341`), API `register_destructor`/`lookup_destructor`/`has_destructor` (`:1811-1825`). This is a name lookup registry, **not** a drop schedule, not a DropFact, and not read by the gate (gate grep above) nor by the shipping drop emitter (which classifies by static type walk, `arena_to_mir.rs:713-726`).
- `TypePropertyMap.is_drop` is populated (type-registration values `semantic_arena.rs:981,:990,:997,:1004,:1011,:1046`; accessor `type_properties.rs:128-130`) and carried into the gate (`OwnershipInput.type_props`, `ownership_gate.rs:204`; populated `main.rs:815`), but grep shows **zero consumers** of `TypePropertyMap::needs_drop` anywhere — the needs-drop column is **inert**, never used to decide, compare, or verify a drop.

**DROP-A.3 — Does the shipping MIR encode a drop schedule?**

**Partially, and only structurally.** `Instruction::Drop(Place)` exists (`mir.rs:354`, enum `mir.rs:346-355`) with **no kind tag, no `FactId`, and no payload beyond the place**. `MirFunction` records `borrows`/`move_records` (`mir.rs:561,:564`) but **no `drop_records`**. `Terminator::DropAndContinue(Place, BlockId)` exists (`mir.rs:407`) but is **not produced by the arena path** (arena lowering emits terminator drops only via the pre-`Return` scope-exit instruction pass, `arena_to_mir.rs:2300-2304`). So the shipping MIR's drop content is: static `Drop` instructions appended at scope exits with no provenance and no conditional semantics.

**DROP-A.4 — Any second source that could wrongly become drop verdict authority?**

Yes — five families, all **fenced as legacy/oracle/tooling** (Sec. 9), none wired to the gate:

1. `src/drop_elaboration.rs` — rustc-style `elaborate_drops` (`:656-660`, returns `()`), `DropStyle` `:28-37`, dead `DropFlagMode` `:41-46` / `DropFlagState` `:50-61`, `InitState` `:65-72`, `DropElaboration` `:74-98`, `elaborate_function` `:328-337` (collect init states / elaborate drops-in-MIR / insert flag inits), partial-move field-drop rewrite `:478-568`. Reachable only from `ast_to_mir.rs:587,:619` and `borrow_check.rs:890` (legacy path). Never `main.rs`.
2. `src/nll.rs` — `insert_automatic_drops` (`:1411`; last-use → Drop at statement+1 `:1430-1441`, fallback into first Return block `:1443-1452`; `needs_drop` `:1287`, `needs_drop_field` `:1372`) and `validate_dangling_references` (`:1533`). Legacy-only.
3. `src/liveness_advanced.rs::compute_drop_tracking` (`:274`, result `DropTrackingResult` `:265-271`) — last-use-placement heuristic keyed on a fragile `format!("{:?}", ty)` primitive probe (`is_primitive_type` `:306-318`). **Zero shipping callers** (dormant).
4. `src/polonius.rs` — `detect_use_after_drop` (`:1111`, CFG-forward drop-propagation dataflow `:1114-1162+`) and `detect_dangling_references` (`:1255`), phases inside the legacy engine (`:617-621`). Legacy-only.
5. `src/move_tracking.rs` — `MoveData` (`:73`; `build_from_mir` `:104`) treats `Instruction::Drop` as a **consuming `MoveOut`** (`:157-169`): drop kills the path (`is_moved = true`). This is the correct semantic seed for exactly-once reasoning, but it is a legacy/tooling record, not shipping and not gate-connected. (A separate, unrelated move-path `MoveData` also exists at `mir.rs:871`.)

None of these may become the drop authority. `ownership_pass` remains the advisory oracle fence carried from the NLL-R0 closure (`main.rs:691-717`; `oracle_consulted` never true for the gate — `ownership_gate.rs:1347,:1619`).

---

## 3. Existing Drop Machinery — DROP-B Inventory

Rubric: **exists? production? shipping-MIR connected? authority-grade? legacy/oracle/tooling?**

| Subsystem | File:citing | exists | production (shipping) | shipping-MIR connected | authority-grade | status |
|---|---|---|---|---|---|---|
| Scope-exit drop emitter | `arena_to_mir.rs:685-711` (`drop_all_active_locals`; static `type_needs_drop_static` `:713-726`; call sites `:1179,:2094,:2178,:2300,:3632`) | yes | **yes — the ONLY production emission** | yes — same buffer, before gate | no — an emitter, not a checker; unconditional/LIFO, no schedule | production emission (emitter only) |
| `Instruction::Drop(Place)` | `mir.rs:346-355` (`:354`) | yes | yes | yes | n/a — no kind, no fact, no schedule payload | primitive |
| `Terminator::DropAndContinue` | `mir.rs:407` | yes | no | no — not emitted by arena path | no | dormant |
| Drop elaboration (flags/partial-move) | `drop_elaboration.rs:28-98,:328-337,:478-568,:646-660` | yes | no — `ast_to_mir.rs:587,:619`; `borrow_check.rs:890` only | no | no | legacy/tooling |
| Automatic drop insertion | `nll.rs:1411` (legacy), `:1430-1452` | yes | no — `ast_to_mir.rs:584` chain only | no | no | legacy/tooling |
| Dangling-on-drop validation | `nll.rs:1533` (`validate_dangling_references`) | yes | no — legacy | no | no | legacy/tooling |
| Last-use drop tracking | `liveness_advanced.rs:265-271,:274,:306-318` | yes | no — **zero shipping callers** | no | no | dormant |
| Polonius UAD / dangling | `polonius.rs:1111,:1255` (phases `:617-621`) | yes | no — legacy engine | no | no | legacy/tooling |
| Move-data side effect | `move_tracking.rs:104,:157-169` (Drop → MoveOut) | yes | no — `move_tracking` unwired to gate | no | no — but correct semantic seed | legacy/tooling |
| Needs-drop property (static) | `type_properties.rs:16,:128-130`; populated `semantic_arena.rs:981-1046` | yes | yes (input exists) | yes (`OwnershipInput.type_props` `:204`, `main.rs:815`) | no — **zero consumers** of needs_drop | inert column |
| Destructor registry | `semantic_arena.rs:339-341,:1811-1825` | yes | n/a | no | no — name↔fn registry, not schedule | registry (unused by drop) |
| Canonical DropFact / drop table | — (grep: zero) | **no** | no | no | no | **EVIDENCE GAP** |
| Ownership Gate OGA-DROP | `ownership_gate.rs:36,:139-140,:620-639 (:636)`, no-verdict `:1335` | yes | **yes** — obligation declared Unavailable | yes | **YES — sole authority** (declares gap) | gate |

**Structural observations that constrain any DROP work:**

- The shipping emitter and every legacy drop module compute "does this type need drop" by **three different ad-hoc rules**: arena static type walk (`arena_to_mir.rs:713-726`), ast_to_mir's `needs_drop`/`type_needs_drop` (`ast_to_mir.rs:6408-6431`), and nll.rs's arena-consulting `needs_drop` (`nll.rs:1287`). None is canonical; the arena's own `type_prop_map` `is_drop` column is never consulted.
- No shipping module computes **conditional** drops; the arena path emits unconditional static drops at scope exits and never runs partial-move/field-drop elaboration. Any later move/field-move interplay is therefore not reflected in the emitted drop schedule today.
- `drop_elaboration.rs`, `nll` drop helpers, `liveness_advanced`, `polonius`, and `move_tracking` form a diffuse legacy cluster whose only external reach is the non-shipping `ast_to_mir`/`borrow_check` MIR producers (fence evidence: the same legacy chain `ast_to_mir.rs:584-635` proven in NLL-R0).

---

## 4. Shipping-MIR / One-MIR Proof

**Claim:** the shipping pipeline builds one and only one MIR `Vec<MirFunction>`; the scope-exit drops live inside that single buffer; the gate judges exactly that buffer; codegen consumes the same allocation.

Ordered evidence (all in `src/main.rs` unless annotated; mirrors NLL-R0 Sec. 4):

1. Front-end → canonical facts: lex+parse (`:565-569`), `validate_ast` (`:591`), normalize (`:635`), convert→arena (`:644-646`), shadow (`:655-658`), `SemanticArena::analyze` (`:661-663`) — borrow/move facts recorded here, **no drop facts**.
2. **Drops are born during lowering:** `ArenaToMir::generate_mir(&arena,&sema,root)` → `arena_mir_functions` (`:726-727`); lowering appends `Drop`/`StorageDead` via `drop_all_active_locals` (`arena_to_mir.rs:685-711`, call sites `:1179,:2094,:2178,:2300,:3632`); then `mir_functions = arena_mir_functions` (`:745`) — the shipping buffer.
3. **Registration:** `shipping_mir_ptr = mir_functions.as_slice().as_ptr()` (`:841`); `PassManager::new` + `register_default_pipelines()` + `register_pass(ownership_gate)` (`:842-844`); `PassContext::new(&mut mir_functions, …)` (`:846-852`).
4. **Gate first:** `run_pass("ownership-gate")` (`:865`) — judges the pristine arena→MIR buffer including its scope-exit `Drop` instructions, **before** any transform.
5. **One-MIR identity:** `assert_eq!(pm_ctx.mir_functions.as_slice().as_ptr(), shipping_mir_ptr, …)` (`:866-870`).
6. **In-place transforms only:** `canonicalize` (`:945`), `mir-validate` (`:949,:955`), `constant-fold` (`:964`), `dce` (`:968`), `copy-propagation` (`:972`) — all in place; **GVN** (`:977`) runs on a deep clone that is dropped, never judged; `licm` is a no-op. Drop instructions are touched by optimizers only here, post-gate, un-judged.
7. **Final analyses (read-only):** Cfg / Liveness / AliasAnalysis / MemorySSA / EscapeAnalysis (`:992-996`). Buffer allocation survives.
8. **Codegen:** `generate_ir_from_mir(&mir_functions, …)` (`:1033-1039`) → `compile_to_exe` (`:1066`) → `run_exe` (`:1074`).

**No validation-only pipeline over a separate MIR exists on the shipping path** (`main.rs` never calls `drop_elaboration::`, `nll::`, `polonius::`, `move_tracking::`, `liveness_advanced::`).

**Consequence:** a future OGA-DROP detector must run **over `mir_functions` (same buffer, pre-canonicalize, at the gate position)**, consuming canonical facts from `OwnershipInput`/gate transport — exactly the OGA-UAM/MOVE/BORROW pattern. It may not reconstruct MIR, may not consume a second producer's MIR (no legacy-`ast_to_mir` drop schedule), and may not run post-transform.

---

## 5. Evidence Inventory

For each evidence item a future DROP detector needs, the table states whether shipping/canonical evidence exists today and what is genuine vs placeholder.

| Evidence item | Needed for | Status today | Where | Verdict implication |
|---|---|---|---|---|
| **Drop provenance / `FactId` per Drop** | anchor each drop to golden authority | **EVIDENCE GAP** | no `DropFact`; no `FactId` on `Instruction::Drop` (`mir.rs:346-355`); no `drop_records` on `MirFunction` (`:547-584`) | **Unavailable** — nothing anchors a drop |
| **Needs-drop classification (canonical)** | decide which values drop | **GAP / dangling** | `TypePropertyMap.is_drop` populated (`semantic_arena.rs:981-1046`) but **zero consumers**; shipping emitter uses separate static walk (`arena_to_mir.rs:713-726`); legacy has two more rules (`ast_to_mir.rs:6408-6431`, `nll.rs:1287`) | **Unavailable** — three competing non-canonical rules |
| **Drop schedule (placement/order)** | exactly-once, per-path | **GAP (partial)** | shipping emits only LIFO unconditional scope-exit drops (`arena_to_mir.rs:685-711`); no CFG-conditional drop, no flags | **Unavailable** — no schedule evidence; only an emitter's output |
| **Conditional / drop-flag semantics** | maybe-initialized paths | **GAP (legacy only)** | `DropStyle`/`DropFlagMode`/`DropFlagState`/`drop_flags` `drop_elaboration.rs:28-98`; never run on shipping | **Unavailable** |
| **Partial-move / field-level drop** | moved-field suppression | **GAP (legacy only)** | partial-move rewrite `drop_elaboration.rs:478-568`; never run on shipping | **Unavailable** |
| **Move-out truth (what was consumed)** | drop of a moved value = error | **PRESENT (canonical)** | `MoveFact` (`semantic_arena.rs:256-274`), carrier `move_records` + `fact` (`mir.rs:309-327`), transport `canonical_move` (`main.rs:826-829`); OGA-MOVE closed/verified | available for DROP consumer (MOVE-supplied) |
| **CFG path order** | ordering drops on paths | **PRESENT (shipping analysis)** | `MirCfg` `mir_cfg.rs:6-28`; run `main.rs:992`; gate branch uses `build_cfg` (`ownership_gate.rs:565`) | available (no gate evidence channel yet — OAD-D) |
| **Liveness for last-use placement** | drop-after-last-use | **PRESENT as analysis** | `LivenessAnalyzer` `liveness_advanced.rs:26,:48`; run `main.rs:993` | available as analysis; evidence-grade pending decision |
| **Exactly-once / use-after-drop proof** | OGA-DROP Reject set | **GAP (legacy only)** | `polonius.rs:1111` (UAD), `nll.rs:1411` (auto-drop), `move_tracking.rs:157-169` (Drop→MoveOut seed) | **Unavailable** |
| **Dangling-on-drop proof** | dropping live references | **GAP (legacy only)** | `nll.rs:1533`, `polonius.rs:1255`, legacy `ownership.rs` | **Unavailable**; DBLFREE/NLL-adjacent |
| **Destructor binding** | effect of a drop | **REGISTRY ONLY** | `custom_destructors` `semantic_arena.rs:339-341,:1811-1825`; not consumed by emitter/gate | no verdict input today |
| **Provenance to source span** | diagnostics | **PRESENT (canonical)** | `BorrowFact.span`/`MoveFact.span` (`semantic_arena.rs:243,:271`); no drop fact to carry one | n/a until DropFact exists |

**Rule carried into Sec. 10:** anything not provably bound to the canonical channel or the single shipping buffer is **not evidence**; a missing item ⇒ `Evidence Gap` ⇒ `Unavailable`, never a heuristic substitution.

---

## 6. Drop-Schedule Model

**What exists today:**

- `Instruction::Drop(Place)` (`mir.rs:354`) carries only the place — no kind, no condition, no provenance, no drop-flag.
- The shipping emitter produces a **static LIFO scope-exit drop** for every local whose type trips `type_needs_drop_static` (`arena_to_mir.rs:702-708,:713-726`), at function-body end (`:1179`), statement/branch scope ends (`:2094`,`:2178`), pre-`Return` (`:2300`, return-value local excluded), and closure-body end (`:3632`). No move-awareness, no flag, no CFG conditionality.
- The rustc-model schedule machinery (`drop_elaboration.rs`) — `DropStyle {Dead, Static, Conditional, Open}` (`:28-37`), per-local + per-field `InitState` (`:65-72`), flags `:82-85`, partial-move field-drop selection `:478-568` — is a faithful but legacy-only re-implementation.
- `move_tracking::MoveData` already models the critical semantic: **a `Drop` is a consuming event** (records a `MoveOut` and marks the path moved, `move_tracking.rs:157-169`) — exactly the primitive an exactly-once proof needs, but it is a legacy record with no canonical drop counterpart.

**Model a production OGA-DROP detector requires (contract, not implementation):**

1. **Needs-drop must be canonical.** One authoritative classifier (candidate: the existing `TypePropertyMap.is_drop` column promoted to authority, `type_properties.rs:128-130`, present in transport `ownership_gate.rs:204`) — never three ad-hoc rules.
2. **Every drop must be traceable.** A canonical `DropFact` (mirroring `BorrowFact`/`MoveFact` discipline: recorded by an authority with `FactId` and span) per emitted `Instruction::Drop`, OR a gate-visible carrier record; the schedule must be bound to `Location` + CFG path.
3. **Exactly-once per owned value:** every initialized value on every feasible CFG path is dropped exactly once; a drop of a moved/absent value and a missing drop of a live value are both violations.
4. **Conditional and partial-move semantics:** paths where a value is maybe-initialized need flag semantics; moved-out fields must be excluded from the drop (the `DropStyle`/`InitState` model, re-derived from canonical data).
5. **Last-use placement discipline:** drop points must respect liveness (drop-after-last-use), using shipping liveness/CFG — evidence-grade admission is an open decision (OAD-D).
6. **Semantics of `Drop` in this language:** is `Drop` a pure deallocation primitive, or does it invoke a registered destructor (`custom_destructors`, `semantic_arena.rs:339-341`) with user-visible effects? The contract must fix this before a Reject set can be defined (OAD-D).

Because items 1–5 are absent today, the **drop-schedule evidence model is currently empty** (see Sec. 5 gap rows). The model above is the target the detector must satisfy; it does not authorize implementation.

---

## 7. Dependency DAG

**Working rule:** an edge `A → B` (B depends on A / A supplies truth to B) is admitted only when proven by code/contract evidence, never assumed.

**Proven from evidence:**

- `MOVE → DROP`: drop correctness is defined against the move schedule — a moved-out value no longer carries a drop obligation, and dropping it again is a double-drop. `move_tracking.rs:157-169` already proves the semantic (Drop = consuming `MoveOut`), and canonical move truth exists (`MoveFact` + `move_records` + `canonical_move`, `mir.rs:309-327`, `main.rs:826-829`). **Direction: MOVE supplies consumption truth; DROP consumes it.**
- `CFG → DROP`: path order is needed to say "exactly once per path"; `MirCfg::build` (`mir_cfg.rs:28`) runs on the shipping buffer (`main.rs:992`) and is already consumed gate-side (`ownership_gate.rs:565`).
- `TypeProperties(is_drop) → DROP`: the canonical classifier must come from `type_properties.rs:128-130` (already in transport `:204`) — but its **authority status** is OAD-D-1 (currently zero consumers).
- `DROP → DBLFREE`: double-free is exactly a violation of exactly-once-drop; the DBLFREE reason string itself requires "drop-fact + CFG exactly-once-drop evidence" (`ownership_gate.rs:141-142`). **Direction: DROP supplies the schedule; DBLFREE proves the invariant.** This justifies DROP-before-DBLFREE ordering (DBLFREE stays LOCKED).
- `BORROW → DROP` (dangling-on-drop side only): whether a drop of a still-borrowed place is legal is a borrow-liveness/dangling question — **out of OGA-DROP's core scope** (Sec. 8); if included it would consume BORROW records, never re-derive them.

**Forbidden:**

- `DROP → MOVE`/`UAM`/`BORROW` cycles: DROP must not re-derive or override move/copy or borrow-record truth (that is OGA-MOVE/OGA-UAM/OGA-BORROW's), and must not feed its output into their verdicts.
- `DROP ← drop_elaboration.rs` / `nll.rs` drop helpers / `liveness_advanced::compute_drop_tracking` / `polonius` UAD+dangling / legacy `ast_to_mir` emission: fenced (Sec. 9). Reuse of *algorithms* only after clean-room, evidence-grade re-implementation.
- `DBLFREE →` anything at this phase: DBLFREE stays fenced/LOCKED until DROP's schedule exists.

**Resulting DAG (production, future state only):**

```
MoveFact/BorrowFact/TypeProperties (Arena) ──► ArenaToMir carrier ──► OwnershipInput ──► Gate
                                                                                      ▲
MOVE (consumption truth) ─────────────────────────┐                                  │
CFG (shipping MirCfg) ────────────────────────────┼──► OGA-DROP ────────────────────┤
is_drop classifier (canonical, pending OAD-D-1) ──┘   (exactly-once-drop schedule)   │
    │                                                                                │
    └──► OGA-DBLFREE (future, LOCKED — double-free consumes the schedule)
    (NO edge to UAM/MOVE/BORROW verdicts)
```

---

## 8. Drop ↔ Move/Borrow Boundary

**Division of labor (contract):**

- **OGA-MOVE (closed/verified)** proves: every executed `Operand::Move` has class-legal canonical `MoveFact` backing and vice-versa (Amendments A/B/C/D). It says what *is moved*.
- **OGA-DROP (future)** proves: given the canonical move-consumption record and the emitted scope-exit/injected drops, is every owned value dropped **exactly once on every path**, conditionally correct under partial moves — i.e., "is the drop schedule sound?".
- **OGA-BORROW (closed/verified)** proves: borrow record identity/provenance (`BorrowData` ↔ `BorrowFact`, `FactId`). It says nothing about drops.
- **OGA-DBLFREE (future, LOCKED)** proves: no value is ever dropped twice — a direct corollary of OGA-DROP's schedule.
- **OGA-NLL (R0, closed contract-only)** covers lifetime/liveness validity; the dangling-on-drop corner (`nll.rs:1533`, `polonius.rs:1255`) is shared territory — DROP-R0 leaves it to the future NLL/DBLFREE obligation, flagged as an OAD.

**Non-negotiable:**

1. DROP **must not re-implement** the Move detector: it consumes `MoveFact`/`move_records` as given; it never re-validates move semantics, and it never synthesizes missing move records (a missing record ⇒ `Unavailable`, same no-fabrication ceiling, `ownership_gate.rs:22-27,:39-42`).
2. DROP **must not** treat `drop_elaboration.rs`, `nll.rs`, `liveness_advanced`, `polonius`, or `move_tracking` as an authority — fence-only (Sec. 9).
3. Boundary is **write-side orthogonal**: implementing DROP must not change `evaluate_uam`/`evaluate_move`/`evaluate_borrow` or the carrier; the closed obligations stay frozen.
4. Both obligations share the same `GateReport` evidence-render path pattern (same verdict switch `main.rs:899-936`), keeping one verdict authority.

---

## 9. Legacy / Oracle Fence

Classification (evidence in Sec. 3):

- **Fenced as legacy/tooling**: `drop_elaboration.rs` (whole), `nll.rs` drop helpers (`:1287,:1372,:1411,:1533`), `liveness_advanced::compute_drop_tracking` (`:274`; dormant — zero shipping callers), `polonius.rs` UAD/dangling (`:1111,:1255`), `move_tracking.rs` (Drop→MoveOut record, `:157-169`), legacy `ast_to_mir` drop emission (`:1833,:3126,:5050,:5073,:6465`; `needs_drop` `:6408`, `type_needs_drop` `:6421`), `borrow_check.rs::run_drop_elaboration` (`:889-890`).
- **Fenced as advisory oracle**: `ownership_pass::OwnershipPass` (`ownership_pass.rs:18`; `main.rs:691-717`), per the NLL-R0 closure carrying forward.
- **Registry, not authority**: `SemanticArena.custom_destructors` (`:339-341,:1811-1825`) — a name↔destructor lookup table; not read by the gate or shipping emitter.
- **Fence invariant (must hold in any future WP):** none of these may (a) run on the shipping path, (b) feed the gate's verdict, (c) be cited as production authority in a closure decision. They may be reused only as differential/certification/regression oracle datasets (`certification.rs:464`, `determinism.rs:67`, `fuzzer.rs:427`, `regression_harness.rs:359`) or as clean-room algorithm references.
- Grep across `src/` for `CanonicalDropTable|MirDropRecord|DropNote|drop_table` is **zero** — no hidden drop authority lurks under those names.

---

## 10. Tri-State / Unavailable Matrix

Gate tri-state semantics per `ownership_gate.rs` (`GateVerdict`, `overall_verdict` `:645-659`, verdict handling `main.rs:899-936`):

| Condition | DROP obligation verdict | Overall gate effect |
|---|---|---|
| Canonical drop-schedule evidence complete; no drop violation found | **Accept** (Satisfied) | proceeded (subject to other obligations; overall still Unavailable while NLL/DBLFREE undetectable) |
| Authority-grade drop violation proven on canonical evidence (candidate: double-drop of a moved value, drop of a never-initialized value, a live value never dropped on a path) | **Reject** (Failed) | halts (`main.rs:904-919`); Failed beats Unavailable (`ownership_gate.rs:22-27`) |
| Any drop-evidence item missing / unbindable (DropFact, canonical needs-drop, schedule, CFG/liveness channel) | **Unavailable** | never success; halts unless `--force` (`main.rs:921-936`) |
| DROP detector itself absent | **Unavailable** (today) | honest no-verdict ceiling (`ownership_gate.rs:36,:39-42,:139-140`) |

**Anti-degradation rules (hard):**
- Unavailable must **never** become Accept because of a missing detector (`ownership_gate.rs:39-42`).
- Unavailable must **never** be promoted to Reject on inference/heuristic (e.g. the dormant `compute_drop_tracking` string-probe, `liveness_advanced.rs:306-318`).
- Reject requires an authority-grade violation *demonstrated on the canonical evidence*, not a diagnostics message from a fenced engine.

---

## 11. Open Architectural Decisions (explicit, no hidden assumptions)

| OAD | Question | Current default (pending Lead decision) |
|---|---|---|
| OAD-D-1 | Which canonical classifier decides **needs-drop** (promote the existing but unused `TypePropertyMap.is_drop` `type_properties.rs:128-130` vs a new arena recording)? | No authority today; three non-canonical rules (`arena_to_mir.rs:713-726`, `ast_to_mir.rs:6421`, `nll.rs:1287`). Must be fixed before any detector. |
| OAD-D-2 | Where is canonical **drop-schedule** produced (arena `DropFact`/`FactId` mirroring Borrow/Move, or a carrier `drop_records` on `MirFunction`, or gate-side derivation from shipping `Instruction::Drop`)? | No producer exists; must be introduced by a future decision. |
| OAD-D-3 | Does the **`OwnershipInput` transport** gain a canonical drop-table slot (parallel to `canonical`/`canonical_move`, `main.rs:822-829`)? | Expected yes; change is out of scope of any closed-gate WP. |
| OAD-D-4 | Drop **semantics** for this language: current static LIFO scope-exit only, vs rust-style `DropStyle`/flag/partial-move elaboration (`drop_elaboration.rs:28-98,:478-568`)? Is a partial-move schedule required before OGA-DROP can Reject? | Current behavior = static scope-exit only; partial-move handling not shipped. Semantics must be fixed as contract. |
| OAD-D-5 | Enforcement boundary: does OGA-DROP Reject on a **double-drop of a moved value** only, or also on **missing drops** and **use-after-drop** (the latter overlapping NLL/DBLFREE)? | Double-drop primary scope; UAD/dangling deferred to NLL/DBLFREE obligations (OAD-D-7). |
| OAD-D-6 | Does `Drop` invoke registered **destructors** (`custom_destructors`, `semantic_arena.rs:339-341`) with observable effects, and must those appear in MIR for drop semantics? | Destructor call not represented in shipping MIR today (no kind payload on `Instruction::Drop` `mir.rs:354`). |
| OAD-D-7 | Ordering with **OGA-DBLFREE** (reason requires "drop-fact + CFG exactly-once-drop evidence", `:141-142`) and **OGA-NLL** dangling-on-drop: DBLFREE WP opens only after this contract's schedule exists? | DROP before DBLFREE; DBLFREE stays LOCKED; NLL OAD-1..7 already deferred. |

---

## 12. Acceptance Criteria AC-DROP-1..12

| # | Criterion | Verified in this report |
|---|---|---|
| AC-DROP-1 | Canonical authority for drop correctness is explicitly defined | Sec. 2, 6, 9 — Authority = gate-owned OGA-DROP obligation; no incumbent today (`ownership_gate.rs:36,:139-140`) |
| AC-DROP-2 | No implicit second verdict authority for drop | Sec. 2 (DROP-A.4), Sec. 9 — legacy/oracle/registry fenced |
| AC-DROP-3 | One-MIR proven: DROP judges the shipping buffer | Sec. 4 — `main.rs:865-870`, in-place transforms, single producer |
| AC-DROP-4 | Drop↔Move/Borrow boundary clear; no circular verdict authority | Sec. 7, 8 — MOVE→DROP (consumption truth); DROP→DBLFREE; DROP never re-derives moves/borrows |
| AC-DROP-5 | Drop-schedule evidence model defined | Sec. 5, 6 — model defined; current evidence empty (no DropFact, no canonical needs-drop) |
| AC-DROP-6 | Missing/unresolvable evidence ⇒ Unavailable | Sec. 5, 10 — gap rows ⇒ Unavailable; no fabrication (`ownership_gate.rs:22-27,:39-42`) |
| AC-DROP-7 | Authority-grade violation ⇒ Reject | Sec. 10 — Reject on demonstrable violation; Failed beats Unavailable |
| AC-DROP-8 | Complete valid evidence + no violation ⇒ Accept | Sec. 10 — Satisfied path defined |
| AC-DROP-9 | Legacy drop machinery never auto-authority | Sec. 3, 9 — fence invariant |
| AC-DROP-10 | Dependencies on MOVE/CFG/TypeProperties are evidence-proven, not assumed | Sec. 7 — edges proven from carrier/analysis wiring; MOVE independence asserted |
| AC-DROP-11 | All open decisions explicit, no hidden assumptions | Sec. 11 — OAD-D-1..7 enumerated |
| AC-DROP-12 | Report proves all the above without any source modification | This phase performed zero source edits, zero tests, zero cargo runs, zero commits (working tree untouched by this phase) |

---

## 13. Implementation Preconditions (future WP gating)

An OGA-DROP implementation WP may open **only after** the Lead resolves, at minimum:

1. **OAD-D-1**: a canonical needs-drop classifier (promotion of `TypePropertyMap.is_drop` or a new recording), with provenance rule.
2. **OAD-D-2 / OAD-D-3**: a canonical drop-schedule representation and its gate transport slot (mirroring `canonical`/`canonical_move`), added without touching closed detectors.
3. **OAD-D-4**: drop semantics for this language (static scope-exit vs rust-style flag/partial-move elaboration) fixed as contract — including whether partial-move handling is required before a Reject set is legal.
4. **OAD-D-6**: destructor-effect representation decision.
5. A dedicated AC list for the detector (mirroring AC-UAM/BORROW style, e.g. AC-DROP-I1..), plus a regression/test strategy that does NOT depend on fenced engines for expected values except as differential oracles.

Until then **OGA-DROP remains `No Verdict / Unavailable`** in production.

---

## 14. Explicit Non-Scope

Not decided, not implemented, not authorized by this phase:

- Any production drop-schedule implementation or `evaluate_drop`/`DropOutcome`, and any change to the shipping emitter's drop behavior (`arena_to_mir.rs:685-711`).
- Any modification to UAM/MOVE/BORROW detectors, the arena/carrier contracts, or the gate verdict logic (closed/verified, frozen).
- Promotion of `drop_elaboration.rs`, `nll.rs` drop helpers, `liveness_advanced::compute_drop_tracking`, `polonius`, `move_tracking`, `custom_destructors`, or `ownership_pass` to any production authority.
- Opening **OGA-DBLFREE** or **OGA-NLL** work (both LOCKED; NLL has its own deferred OAD-1..7; DBLFREE awaits this contract's exactly-once-drop evidence).
- Creating a second MIR representation or a second gate; `lib.rs check()` remains a semantic-check-only API.
- Any CLI/flag changes, diagnostics additions, or test additions for DROP.
- Re-litigating OGA-BORROW / OGA-MOVE / OGA-UAM / OGA-NLL closures (see `decisions/` trail).

**Data-integrity note (flagged, not re-opened):** the `ownership_gate.rs` source-index quoted in the NLL R0 report §15 (e.g. `owned_obligations :611-624`, `:313,:1334,:1589`) does not match the current file state verified this session (e.g. `owned_obligations` now `:620-639`, `no_verdict` oracle-consulted-false now `:1347`, pass name/kind `:1648-1653`, `evaluate` `:1398`, `evaluate_borrow` `:1112`) — the file sits ≥13 lines later. Since the gate is a frozen file, either the NLL report quoted a pre-edit snapshot or NLL sources drifted. This phase does **not** modify the NLL deliverable; the Lead is asked to decide whether to re-stamp the NLL report's §15 source-index to current lines (read-only data-integrity fix) or accept the discrepancy.

---

## 15. Source Line Evidence (index of all claims)

**Gate authority & obligations (current verified lines):** `ownership_gate.rs:1-10` (sole authority), `:22-27` (no-verdict ceiling + Failed precedence), `:29-37` (obligation table incl. OGA-DROP `:36` "Unavailable (no checker)", OGA-DBLFREE `:37`), `:39-42` (honest Unavailable), `:97-103` (codes; `OGA_DROP` `:102`, `OGA_DBLFREE` `:103`), `:132-142` (unavailable reasons; `DROP_UNAVAILABLE_REASON` `:139-140`, `DOUBLE_FREE_UNAVAILABLE_REASON` `:141-142`), `:200-227` (`OwnershipInput`; `type_props` `:204` plain, `canonical` `:221`, `canonical_move` `:226`; **no drop slot**), `:375-378` (`OwnershipForward`), `:620-639` (`owned_obligations`; NLL/DROP/DBLFREE unavailables `:635-637`, DROP `:636`), `:645-659` (`overall_verdict`), `:701` (`evaluate_uam`), `:850` (`evaluate_move`), `:1112` (`evaluate_borrow`), `:1320-1350` (`no_verdict`; `oracle_consulted: false` `:1347`), `:1398` (`evaluate`), `:1619` (main `GateReport` ctor `oracle_consulted: false`), `:1648-1653` (pass `name()` "ownership-gate", `PassKind::Validation`), `:2016-2026` (`double_free_explicitly_unimplemented_never_silent_accept` — asserts DBLFREE `reason.contains("NOT IMPLEMENTED")`).

**Driver / one-MIR (verified current):** `main.rs:565-569` (lex/parse), `:591` (validate_ast), `:635` (normalize), `:644-646` (convert), `:655-658` (shadow), `:661-663` (arena analyze), `:691-717` (advisory oracle), `:726-727` (ArenaToMir genesis), `:745` (shipping buffer), `:803-832` (OwnershipInput transport; `type_props` `:815`, `canonical` `:822-825`, `canonical_move` `:826-829`), `:841` (`shipping_mir_ptr`), `:842-844` (register), `:846-852` (context), `:865` (gate first, `"ownership-gate"`), `:866-870` (one-MIR assert), `:899-936` (verdict handling incl. Reject halt `:904-919`, Unavailable/`--force` `:921-936`), `:945`/`:949`/`:955`/`:964`/`:968`/`:972`/`:977`/`:981`/`:985` (pass order), `:992-996` (analyses), `:1033-1039` (`generate_ir_from_mir`), `:1066` (`compile_to_exe`), `:1074` (`run_exe`).

**Shipping drop emission:** `arena_to_mir.rs:685-711` (`drop_all_active_locals`; static needs-drop check `:702-704`; `Instruction::Drop(Place::local_only(..))` `:705`; `Instruction::StorageDead` `:708`; reverse/LIFO `:693`), `:713-726` (`type_needs_drop_static`), call sites `:1179` (function body end; pre-Return fixup `:1173-1177`), `:2094`, `:2178` (scope ends), `:2300-2304` (`Node::ReturnStatement`; return value excluded `:2295-2300`; "function-finalization may append more" `:2301-2304`), `:3632` (closure body end).

**MIR drop surface:** `mir.rs:346-355` (`Instruction`; `Drop(Place)` `:354`, no kind), `:283-298` (`BorrowData`; `region` `:286`, `fact` `:297`), `:309-327` (`MirMoveRecord`; `fact` `:326`), `:407` (`Terminator::DropAndContinue`), `:547-584` (`MirFunction`: `borrows` `:561`, `move_records` `:564`; **no `drop_records`**).

**Arena facts & type power:** `semantic_arena.rs:234-247` (`BorrowFact`, no region), `:256-274` (`MoveFact`), `:339-341` (`custom_destructors` registry), `:394-395` (`type_prop_map`), `:981,:990,:997,:1004,:1011,:1046` (`is_drop` registration values), `:1811-1825` (`register_destructor`/`lookup_destructor`/`has_destructor`), `:3055-3067` (`record_borrow_fact`), `:3085-3096` (`record_move_fact`). Zero `DropFact|drop_facts|drop_fact_ids|record_drop|DropKind` (grep). `type_properties.rs:16` (`is_drop`), `:87-129` (`TypePropertyMap`; `needs_drop` `:128-130`; **zero consumers** of `needs_drop` — grep).

**Legacy/dormant drop cluster:** `ast_to_mir.rs:584-635` (legacy chain; `elaborate_drops` calls `:587,:619`; drop emission `:1833,:3126,:5050,:5073,:6465`; `needs_drop` `:6408-6414`, `type_needs_drop` `:6421-6431`). `borrow_check.rs:889-890` (`run_drop_elaboration`). `drop_elaboration.rs:28-37` (`DropStyle`), `:41-61` (`DropFlagMode`/`DropFlagState`), `:65-72` (`InitState`), `:74-98` (`DropElaboration`; flag maps `:82-85`), `:328-337` (`elaborate_function`), `:478-568` (partial-move field drops), `:646-660` (`DropElaborationSnapshot` `:646-651`, entry `elaborate_drops` `:656-660` returns `()`). `nll.rs:1287` (`needs_drop`), `:1372` (`needs_drop_field`), `:1411` (`insert_automatic_drops`; `:1430-1452` placement), `:1533` (`validate_dangling_references`). `liveness_advanced.rs:265-271` (`DropTrackingResult`), `:274` (`compute_drop_tracking`; **no shipping callers**), `:306-318` (`is_primitive_type`). `polonius.rs:617-621` (phases), `:1111` (`detect_use_after_drop`; propagation `:1114-1162+`), `:1255` (`detect_dangling_references`). `move_tracking.rs:73` (`MoveData`), `:104` (`build_from_mir`), `:157-169` (`Instruction::Drop` → `MoveOut`, `is_moved = true`). `mir.rs:871` (`MoveData` — separate move-path struct).

**Analysis/transport (carried from NLL-R0, re-verified):** `mir_cfg.rs:6-28` (`MirCfg`, `build`; `main.rs:992`; gate-side `ownership_gate.rs:565` `func.build_cfg()`), `liveness_advanced.rs:26,:48` (`LivenessAnalyzer`; `main.rs:993`). `ownership_pass.rs:18` (advisory oracle; `main.rs:691-717`). `certification.rs:464`, `determinism.rs:67`, `fuzzer.rs:427`, `regression_harness.rs:359` (legacy consumers). `main.rs:17,:33,:36` (re-export-only NLL/borrow symbols). Grep across `src/` for `CanonicalDropTable|MirDropRecord|DropNote|drop_table` — zero.

---

*End of OGA-DROP-R0 Contract and Evidence Report. Nothing beyond reading was performed during this phase.*