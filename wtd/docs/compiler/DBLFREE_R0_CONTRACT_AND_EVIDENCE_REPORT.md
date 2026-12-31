# OGA-DBLFREE (R0) — Double-Free Correctness / Exactly-Once-Drop Invariant: Contract and Evidence Report

**Phase:** OGA-DBLFREE-R0 Contract + Evidence (read-only forensics)
**Author:** Single team (Team 1 dissolved; this phase authored and then reviewed by the one remaining team, per Lead directive "ستكون فريق واحد")
**Date:** 2026-09-22 (session date)
**Status:** **CLOSED / VERIFIED 🔒 by Lead decision (2026-09-22)** — recorded in `decisions/OWNERSHIP_GATE_DBLFREE_CLOSED_VERIFIED_R0.md`; Closure Review PASS (`DBLFREE_R0_CONTRACT_AND_EVIDENCE_REPORT_CLOSURE_REVIEW.md`). Double-free detector / canonical double-free authority NOT claimed. OAD-D-1..7 (carried) and OAD-B-1..5 (this report) OPEN/DEFERRED for any future WP. **DBLFREE implementation stays LOCKED — no implementation window.**
**Companion status line:** Frozen baseline — P0 / P1-A = CLOSED / VERIFIED; P1-B = CONTRACT APPROVED / implementation track; OGA-NLL-R1 = CLOSED / VERIFIED (contract-only, OAD-1..7 deferred); **OGA-DROP-R0 = CLOSED / VERIFIED (contract-only, drop authority NOT claimed; DROP is DBLFREE's required predecessor)**; **OGA-DBLFREE-R0 = CLOSED / VERIFIED (contract-only, double-free authority NOT claimed; DBLFREE implementation LOCKED)**.
**Phase constraint honored:** READ-ONLY. No `src/` edits, no tests written, no cargo/build/test runs, no commit. All citations below were verified by direct Read/Grep/Glob of the working tree (`A:\wtd\wtd`) on this session. Line numbers reflect the current file state (gate source-index verified this session; see Sec. 14 data-integrity note).

---

## 1. Executive Summary

This phase produced the authoritative contract + evidence inventory that will govern any future **OGA-DBLFREE — double-free correctness / exactly-once-drop invariant** check on the **shipping MIR** of the Shahin compiler (`A:\wtd\wtd`). It is the **successor obligation of OGA-DROP** (per the reason string at `ownership_gate.rs:141-142`, which demands "drop-fact + CFG exactly-once-drop evidence").

Four findings dominate:

1. **No production double-free *detector* exists — the only double-free defense on the shipping path is a codegen-level pointer-nulling discipline + a NULL-guarded runtime free, i.e. runtime neutralization, not a compile-time proof.** Every emitted free guards a null-check and stores NULL back into the slot: `emit_field_drops` (`mir_to_ir.rs:1119-1276`, null-stores `:1226-1229,:1269-1272`), `emit_pointer_drop` (`:1290-1335`, `@shahin_free` `:1326`, `store null` `:1331-1334`), and moves null their source (`null_moved_place` `:1354-1371`, call sites `:1674,:1753,:1903,:2016-2019,:2944,:2997,:3010`). The runtime `shahin_free` (**`runtime.c:800-805`**) re-guards NULL **only** — it has **no freed-set/memory-tag credit**; a second `free()` of the same *non-null* pointer reaches libc `free()` twice (undefined behavior). So the language's single-drop safety rests **entirely** on the invariant "a moved-from or dropped slot holds NULL by codegen construction", never on any compiler-side exactly-once proof.

2. **There is zero canonical exactly-once-drop evidence on the canonical channel** (carried closure fact from OGA-DROP-R0): no `DropFact`, no `drop_facts`/`drop_fact_ids`, no `drop_records` on `MirFunction`, no canonical drop transport slot (transport carries only `canonical`/`canonical_move`, `main.rs:822-829`). `TypePropertyMap.is_drop` (`type_properties.rs:16,:128-130`) is populated but has **zero consumers**. DBLFREE therefore cannot even be *asked* about evidence today — the reason string's prerequisite ("drop-fact + CFG exactly-once-drop evidence") is absent.

3. **Exactly-once *seeds* exist but are legacy, non-escalating, and gate-disconnected.** `move_tracking::MoveData::build_from_mir` already records `Instruction::Drop` as a **consuming `MoveOut` and sets `is_moved = true`** (`move_tracking.rs:157-169`) — a second `Drop` of the same path accumulates a **duplicate `MoveOut`, detectable on MoveData alone** — but the code only *records*, never *errors*, and `move_tracking` is unwired to the gate. `StorageDead` also marks `is_moved = true` (`:171-178`). Legacy/AST machines *do* reject double-drops (`ownership.rs::can_drop_variable` → `DropWhileMoved`, `:2070-2128`) but run **AST-only**, never on MIR, never on the shipping gate. Notably, one legacy module (`nll::insert_automatic_drops`, run at `ast_to_mir.rs:584`) **can in principle emit a second `Drop` for a moved local** (no moved-guard, `nll.rs:1411-1455`) — a legacy-side double-drop *source* that the shipping codegen null-guard would still neutralize at runtime (defense-in-depth holding).

4. **The one-MIR proof carries.** The single shipping buffer's scope-exit `Drop` instructions are judged by the gate first (`main.rs:865-870`) and later handed to codegen (`:1033-1039`), where the null-guarded free-seque is emitted from the *same* allocation (`:1066,:1074`). Any future DBLFREE detector must judge exactly that buffer (pre-canonicalize, gate position), consuming DROP's schedule + MOVE's consumption truth + CFG path order; it must not read a second MIR and must never re-derive move/drop truth.

**Headline architecture conclusion (Sec. 7-9):** A future OGA-DBLFREE detector is admissible **only as another gate-owned obligation** attached to the **canonical evidence channel**, computing "every owned value is dropped exactly once on every feasible path; a second drop of the same value anywhere on a path is a double-free violation", with **OGA-DROP as the sole supplier of the drop schedule**, OGA-MOVE supplying move-out truth, and CFG supplying path order. The codegen/runtime null-guard and the legacy AST/oracle machines (`ownership.rs`, `ownership_pass`, `ownership_context`, `def_use`, `polonius`, `nll` drop helpers, `drop_elaboration`, `move_tracking`, `security_validator` INV-SEC-12 stub) are **fenced** as defense-in-depth / oracle references only, never authority.

Net effect today: **OGA-DBLFREE stays `Unavailable`/no-verdict** (`ownership_gate.rs:37,:141-142,:637,:1336`) — honest, and consistent with DROP being closed without claiming the schedule DBLFREE requires. This report supplies the contract; implementation is gated on the preconditions in Sec. 13. No implementation window is opened.

---

## 2. Authority Inventory (answers to Q DBLFREE-A)

**DBLFREE-A.1 — What is the canonical authority determining double-free correctness today?**

**There is no production checker.** Concretely:

- The only production verdict authority is the **Ownership Gate** (`ownership_gate.rs:1-10`; `OwnershipForward` `:375-378`; pass `name()` "ownership-gate" `:1648-1649`, `PassKind::Validation` `:1653`; run `main.rs:844,:865`).
- The obligation table **defines OGA-DBLFREE out of authority**: `ownership_gate.rs:37` → `| OGA-DBLFREE | Double-free | Unavailable (no checker) |`, backed by the verbatim reason `DOUBLE_FREE_UNAVAILABLE_REASON` at `:141-142` ("double-free detector NOT IMPLEMENTED — no drop-fact + CFG exactly-once-drop evidence"). `owned_obligations` hard-codes it Unavailable (`:637`), as does `no_verdict` (`:1336`).
- The **security invariant** `INV-SEC-12 "No Double Free"` is a **stub returning `Ok(())`** with no body (`security_validator.rs:155-160`) — it declares, but does not implement, double-free prevention.
- The only *concrete* mechanism that currently prevents a double free is the **codegen null-discipline + NULL-guarded runtime free** (Sec. 6) — a defense-in-depth lowering, **not** a compile-time detector and not a fact-producing authority.

**DBLFREE-A.2 — Do canonical exactly-once / double-free data exist tied to a fact channel?**

**No.** Carried closure fact from OGA-DROP-R0, re-verified this session: `SemanticArena` holds borrow and move fact channels **only** (`record_borrow_fact` `semantic_arena.rs:3055-3067`; `record_move_fact` `:3085-3096`); grep for `drop_facts|drop_fact_ids|DropFact|record_drop|DropKind` in the arena/carrier surface is **zero**. There is no freed-set / second-drop counter anywhere on a shipping structure (`freed_set|freed_ids|drop_records` — zero across `src/`). `MirFunction` has `borrows`/`move_records` but **no** drop/freed records (`mir.rs:547-584`). The transport (`main.rs:803-832`) carries `canonical` (borrow table) and `canonical_move` (move table) **only**. There is no anywhere a counter, a freed-set, or a second-drop marker on any shipping structure.

**DBLFREE-A.3 — Does the shipping MIR encode exactly-once evidence?**

**Structurally only, and without provenance.** `Instruction::Drop(Place)` (`mir.rs:354`) has no kind, no `FactId`, no payload beyond the place. `Terminator::DropAndContinue` (`mir.rs:407`) exists but the arena path never produces it. The shipping emitter appends unconditional scope-exit `Drop`+`StorageDead` for each needs-drop local (`arena_to_mir.rs:685-711`; sites `:1179,:2094,:2178,:2300,:3632`) — a LIFO schedule with **no move-awareness** (a moved-from local is still dropped at scope end; it is the codegen null that makes that second drop safe). The **detectable** exactly-once signal lives only in legacy `move_tracking`.
- `move_tracking::MoveData` (`move_tracking.rs:73`; `build_from_mir` `:104`): `Assign` of type-needs-drop clears `is_moved` (`:115-156`); **`Drop` pushes a `MoveOut` and sets `is_moved = true` (`:157-169`, `:167-169`)** — so a second `Drop` yields a *duplicate* `MoveOut`, which is in-principle checkable from `MoveData` alone; but the record is raised on the legacy path only, never errors, never reaches the gate.
- `StorageDead` also marks `is_moved = true` (`:171-178`), so "dropped" and "storage-dead" collapse into the same moved-state in this record.

**DBLFREE-A.4 — Any second source that could wrongly become double-free verdict authority?**

Yes — one defensive mechanism and five legacy/oracle families, **all fenced** (Sec. 9), none wired to the gate:

1. **Codegen/runtime null-guard** (`mir_to_ir.rs:1098-1335,:1354-1420`, `runtime.c:800-805`) — runtime-neutralizing defense, never a fact, never a verdict.
2. `src/ownership.rs` — AST-only double-drop rejection: `can_drop_variable` returns `DropWhileMoved` for an already-dropped (`:2076-2086`) or moved (`:2089-2099`) variable, `DropWhileBorrowed` for a borrowed one (`:2102-2125`); `drop_variable` (`:2131-2148`); scope-exit **silently skips** already-dropped locals (`:1162-1167`) and moved locals (`:1168-1176`); early-return drop insertion (`:3196`); `is_dropped` (`:2335-2337`). NEver sees MIR (AST/ownership_pass world).
3. `ownership_pass.rs:497` / `ownership_context.rs:234-239` — advisory `is_dropped`/`is_moved` oracle calls (oracle fence).
4. `def_use.rs:171,:219` — records `drops` on `Instruction::Drop`; consumed by `liveness_advanced` only (legacy/dormant).
5. `polonius.rs:1111-1162+` — `detect_use_after_drop` propagates per-block *sets* of dropped locals across the CFG; being set-based, it **cannot** detect a double-drop of the same local (it is a use-after-drop detector).
6. `nll.rs:1411-1455` `insert_automatic_drops` — legacy last-use drop insertion **without a moved-guard** (only a terminator-move skip at `:1424-1427`); reachable only via `ast_to_mir.rs:584` (legacy path). This is a legacy-side *source* of duplicate drops, neutralized at runtime only by the null-guard.

**Grep authority sweep:** `CanonicalDoubleFree|DoubleFreeFact|freed_set|freed_ids|drop_records` across `src/` — **zero**; `OGA_DBLFREE|DOUBLE_FREE` exists in `ownership_gate.rs` only (7 refs, all the obligation/wiring + tests). No hidden authority lurks.

---

## 3. Existing Double-Free / Drop Machinery — DBLFREE-B Inventory

Rubric: **exists? production (shipping)? shipping-MIR connected? authority-grade? legacy/oracle/defense-day?**

| Subsystem | File:citing | exists | production (shipping) | shipping-MIR connected | authority-grade | status |
|---|---|---|---|---|---|---|
| `Instruction::Drop(Place)` | `mir.rs:346-355` (`:354`) | yes | yes | yes | n/a — no kind/fact/provenance | primitive |
| Scope-exit drop emitter | `arena_to_mir.rs:685-711`; `type_needs_drop_static` `:713-726`; sites `:1179,:2094,:2178,:2300,:3632` | yes | **yes — the ONLY production drop emission** | yes — same buffer, before gate | no — emitter only; unconditional/LIFO, move-unaware | production emission (emitter only) |
| Null-on-move (whole local) | `mir_to_ir.rs:1354-1371` `null_moved_place`; call sites `:1674,:1753,:1903,:2016-2019,:2944,:2997,:3010` | yes | **yes** — codegen defense | yes — same buffer | no — runtime defense | defense-in-depth |
| Recursive field/array null | `mir_to_ir.rs:1373-1420` `null_owned_value` | yes | yes | yes | no | defense-in-depth |
| Field-drop null-guard + store-null | `mir_to_ir.rs:1119-1276` `emit_field_drops` (null-stores `:1226-1229,:1269-1272`) | yes | **yes** — codegen defense | yes | no | defense-in-depth |
| Pointer-drop null-guard + store-null | `mir_to_ir.rs:1290-1335` `emit_pointer_drop` (`@shahin_free` `:1326`, `store null` `:1331-1334`) | yes | **yes** — codegen defense | yes | no | defense-in-depth |
| `Drop` lowering dispatch | `mir_to_ir.rs:1098-1114` (params skipped; struct→field drops, `*`→pointer drop; else no-op) | yes | yes | yes | no | defense-in-depth |
| `StorageDead` lowering | `mir_to_ir.rs:1091-1094` | yes | yes | yes | n/a | no-op |
| `DropAndContinue` | `mir.rs:407`; `mir_to_ir.rs:3263-3266` | yes | no | comment-only no-op | no | dormant |
| Runtime free | `runtime.c:800-805` `shahin_free` (NULL-guard only, no freed-set) | yes | **yes** | end of chain | no — NULL-guard only; second free of non-null ptr = libc double-free | defense-in-depth |
| Security invariant | `security_validator.rs:155-160` INV-SEC-12 | yes | yes | n/a | no — **stub `Ok(())`** | declared, unimplemented |
| MoveData Drop→MoveOut | `move_tracking.rs:104,:157-169` (double-drop → duplicate MoveOut; `:167-169`), `StorageDead` `:171-178` | yes | no — run only on legacy analysis chain | no | no — seed only, never raises | legacy/tooling (exactly-once seed) |
| AST double-drop rejection | `ownership.rs:2070-2128` (`DropWhileMoved` `:2076-2099`, `DropWhileBorrowed` `:2102-2125`); `drop_variable` `:2131-2148`; `exit_scope` skip `:1162-1176`; `is_dropped` `:2335-2337` | yes | no — AST only (legacy semantic/ownership_pass) | no | no — oracle | legacy/oracle |
| Advisory is_dropped/is_moved | `ownership_pass.rs:497`; `ownership_context.rs:234-239` | yes | no — advisory oracle | no | no | oracle fence |
| def-use drop records | `def_use.rs:171`: `drops: Vec<(usize,usize,LocalId)>` on `Drop` `:219` | yes | no — legacy chain | no | no | legacy/tooling |
| Automatic-drop insertion | `nll.rs:1411` (last-use → locale `:1430-1452`); run `ast_to_mir.rs:584` | yes | no — legacy MIR producer only | no | no — **no moved-guard** (legacy double-drop source) | legacy/tooling |
| Polonius UAD | `polonius.rs:1111-1162+` (set-based CFG propagation) | yes | no — legacy engine | no | no — sets cannot detect double-drop | legacy/tooling |
| Partial-move field skip | `drop_elaboration.rs:478-568` (skip uninit fields `:546-549`; avoid-double-free comment `:360`) | yes | no — `ast_to_mir.rs:587,:619`/`borrow_check.rs:890` | no | no | legacy/tooling |
| Canonical DropFact / drop / freed channel | — (grep zero) | **no** | no | no | no | **EVIDENCE GAP** |
| Ownership Gate OGA-DBLFREE | `ownership_gate.rs:37,:141-142,:620-639 (:637)`, no-verdict `:1336`, test `:2016-2026` | yes | **yes** — obligation declared Unavailable | yes | **YES — sole authority** (declares gap) | gate |

**Structural observations that constrain any DBLFREE work:**

- The shipping double-free *prevention* is a **single layered codegen discipline** (null on move, null-guarded free, null back-store, NULL-guarded runtime) — elegant and locally airtight, but **unverifiable from MIR facts**: nothing in the canonical channel records "this slot is now NULL". A double-free bug introduced ahead of codegen (e.g., an extra `Drop`) is invisible to the gate today and would only be caught (or not) at runtime.
- The **exactly-once knowledge already required** by the null discipline — "a dropped slot is null *because* each value is dropped once" — is exactly what a DBLFREE detector would *prove*. Today it is assumed by construction, not proven.
- Every legacy processor that could test double-drop (`ownership.rs`, `move_tracking`, `polonius`, `def_use`) lives on the non-shipping AST/legacy-MIR chain; `nll::insert_automatic_drops` shows the legacy chain even *introduces* potential duplicate drops.

---

## 4. Shipping-MIR / One-MIR Proof

**Claim:** the shipping pipeline builds one and only one MIR `Vec<MirFunction>`; its scope-exit `Drop` instructions are judged by the gate, then optimized in place, then carried to codegen where the null-guarded free discipline is emitted from the **same** allocation.

Ordered evidence (all in `src/main.rs` unless annotated; mirrors NLL-R0/DROP-R0 Sec. 4):

1. Front-end → canonical facts: lex+parse (`:565-569`), `validate_ast` (`:591`), normalize (`:635`), convert→arena (`:644-646`), shadow (`:655-658`), `SemanticArena::analyze` (`:661-663`) — borrow/move facts recorded here, **no drop facts**.
2. **Drops born during lowering:** `ArenaToMir::generate_mir` → `arena_mir_functions` (`:726-727`); scope-exit `Drop`+`StorageDead` appended by `drop_all_active_locals` (`arena_to_mir.rs:685-711`); then `mir_functions = arena_mir_functions` (`:745`).
3. **Registration:** `shipping_mir_ptr = mir_functions.as_slice().as_ptr()` (`:841`); pipeline + `ownership_gate` registered (`:842-844`); `PassContext` (`:846-852`).
4. **Gate first:** `run_pass("ownership-gate")` (`:865`) — judges the pristine arena→MIR buffer including its `Drop` instructions.
5. **One-MIR identity assert:** `:866-870`.
6. **In-place transforms only:** `canonicalize` (`:945`), `mir-validate` (`:949,:955`), `constant-fold` (`:964`), `dce` (`:968`), `copy-propagation` (`:972`); **GVN** (`:977`) on a deep clone that is dropped, never judged; `licm` no-op. **DCE treats `Drop` as a use and never removes a drop** (`mir_optimize.rs:89-94`) — post-gate no pass inserts or removes `Drop` on the shipping path (inliner clones drops but is not in the default pipeline).
7. **Final analyses (read-only):** Cfg / Liveness / AliasAnalysis / MemorySSA / EscapeAnalysis (`:992-996`).
8. **Codegen consumes the SAME buffer** (`:1033-1039`) → `compile_to_exe` (`:1066`) → `run_exe` (`:1074`); the null-guarded free sequences emitted from `Instruction::Drop` are exactly the ones judged at step 4 (modulo post-gate transforms, which are un-judged by design).

**Consequence:** a future OGA-DBLFREE detector must run **over `mir_functions` (same buffer, pre-canonicalize, gate position)**, consuming OGA-DROP's schedule + OGA-MOVE's move-out truth + CFG path order. It may not reconstruct MIR, may not read the legacy `ast_to_mir` producer's drops, and may not run post-transform. The codegen null-guard stays a defense layer, never the detector.

---

## 5. Evidence Inventory

For each evidence item a future DBLFREE detector needs, whether shipping/canonical evidence exists today:

| Evidence item | Needed for | Status today | Where | Verdict implication |
|---|---|---|---|---|
| **Canonical drop schedule (which value is dropped where, exactly once)** | the invariant DBLFREE proves | **EVIDENCE GAP** — successor prerequisite | no DropFact, no `drop_records` (`mir.rs:547-584`), no transport slot (`main.rs:822-829`); shipping emits move-unaware LIFO scope-exit drops (`arena_to_mir.rs:685-711`) | **Unavailable** — DROP must supply first (DROP→DBLFREE) |
| **Drop provenance / `FactId` per Drop** | anchor each drop to the schedule | **EVIDENCE GAP** | `Instruction::Drop` has no kind/fact (`mir.rs:354`) | **Unavailable** |
| **Move-out truth** | a dropped moved-from value = double-free | **PRESENT (canonical)** | `MoveFact` (`semantic_arena.rs:256-274`), carrier `move_records`/`fact` (`mir.rs:309-327`), transport `canonical_move` (`main.rs:826-829`); OGA-MOVE closed/verified | available for DBLFREE consumer (MOVE-supplied) |
| **Exactly-once record (double-drop marker)** | detect the violation | **PRESENT AS SEED (legacy)** | `move_tracking.rs:157-169` — second `Drop` → duplicate `MoveOut` (`:167-169`); never raised, never gated | detectability proven; authority absent ⇒ Unavailable |
| **CFG path order** | "exactly once **per path**" | **PRESENT (shipping analysis)** | `MirCfg` `mir_cfg.rs:6-28`; run `main.rs:992`; gate-side `build_cfg` (`ownership_gate.rs:565`) | available; no gate evidence channel yet (OAD-D) |
| **Needs-drop classification (canonical)** | which values carry a drop obligation | **GAP / dangling** | `TypePropertyMap.is_drop` populated (`semantic_arena.rs:981-1046`) but **zero consumers**; three non-canonical rules exist (`arena_to_mir.rs:713-726`, `ast_to_mir.rs:6421`, `nll.rs:1287`) | **Unavailable** (OAD-D-1) |
| **Codegen null-guard discipline** | runtime neutralization | **PRESENT (defense)** | `mir_to_ir.rs:1098-1335,:1354-1420`; `runtime.c:800-805` | defense-in-depth; **not** authority-grade evidence |
| **Freed-set / allocation credit** | proving each pointer freed ≤ once | **EVIDENCE GAP** | runtime has **no** freed-set (`runtime.c:800-805`); zero producers elsewhere | **Unavailable** |
| **AST is_dropped/is_moved sets** | oracle cross-check | **PRESENT (legacy/oracle)** | `ownership.rs:905,:2335-2337`; `ownership_context.rs:234-239`; `ownership_pass.rs:497` | oracle only, never verdict |
| **Polonius UAD** | use-after-drop (not double-drop) | **PRESENT (legacy)** | `polonius.rs:1111` — set-based, **cannot** see double-drop | disjoint from DBLFREE scope (NLL-side) |
| **Security invariant** | declared "No Double Free" | **STUB** | `security_validator.rs:155-160` (`Ok(())`) | no verdict input today; implementation channel unresolved (OAD-B-2) |
| **Destructor binding** | drop effect (user-visible custom destructor) | **REGISTRY ONLY** | `custom_destructors` `semantic_arena.rs:339-341,:1811-1825`; not consumed by emitter/gate | no verdict input today |

**Rule carried into Sec. 10:** anything not provably bound to the canonical channel or the single shipping buffer is **not evidence**; a missing item ⇒ `Evidence Gap` ⇒ `Unavailable`, never a heuristic substitution, never runtime behavior as a substitute verdict.

---

## 6. Double-Free Model

**What exists today (the layered null-discipline):**

1. **Null-on-move:** whenever `Operand::Move` transfers a value, the source slot is stored NULL after the copy — `null_moved_place` (`mir_to_ir.rs:1354-1371`); for owned structs/arrays the nulling recurses into every pointer field/element (`null_owned_value` `:1373-1420`). Applied at move sites `:1674,:1753,:1903,:2016-2019,:2944,:2997,:3010`. **Whole-local only**: `null_moved_place` **returns early for any non-empty projection** (`:1356`) — a field/array-element move source is *not* nulled by this routine (corner flagged in OAD-B-3).
2. **Null-guarded free + null back-store:** every emitted drop of a struct performs per-field `if (%field != null) { call @shahin_free }` + `store null` (`emit_field_drops` `:1119-1276`, e.g. `:1226-1229,:1269-1272`); pointer-typed drops likewise (`emit_pointer_drop` `:1290-1335`, free `:1326`, `store null` `:1331-1334`). `StorageDead` is a no-op (`:1091-1094`).
3. **Runtime re-guard:** `shahin_free` (`runtime.c:800-805`) checks NULL and otherwise frees — **no freed-set**, so defense stops at non-null slots.

The net invariant the discipline maintains: *a moved-from slot and a dropped slot always hold NULL*, so any **later** drop of the same slot is a NULL-free — a no-op. **Consequence:** today's compiler never double-frees *by construction*, but nothing **proves** the construction; the safety is an emergent property of codegen placement, invisible to the gate.

**Model a production OGA-DBLFREE detector requires (contract, not implementation; depends on DROP-R0 Sec. 6 first):**

1. **Canonical schedule (from OGA-DROP):** every `Instruction::Drop` traceable to a scheduled drop obligation of a specific owned value (`FactId`), over CFG locations.
2. **Exactly-once invariant:** on every feasible CFG path, each initialized owned value is dropped exactly once; a second drop of the **same** value (same value identity: the path the value lives at, per move-consumption records) is a **double-free violation**.
3. **Move-interaction rule:** a value consumed by a move no longer carries a drop obligation _here_ (it is dropped at the destination) — dropping the moved-from representation again is a double-free (this is precisely `move_tracking.rs:157-169`'s semantic, promoted to authority).
4. **Projection/field precision:** the invariant must hold at field level (the `null_moved_place` projection early-return `:1356` and the partial-move field-skips `drop_elaboration.rs:546-549` are the legacy boundary of this); the detector decides at what granularity (whole-place vs field `Place`) double-free is defined — OAD-B-3/4.
5. **No runtime reliance:** the detector must prove the invariant from `Instruction::Drop` + move records + CFG; the codegen null-guard (`mir_to_ir.rs`, `runtime.c`) remains defense-in-depth, not input evidence.

Because items 1–4 are absent today (Sec. 5 gap rows), the **exactly-once evidence model is currently empty** — consistent with `DOUBLE_FREE_UNAVAILABLE_REASON` (`ownership_gate.rs:141-142`). The model above is the target; it does not authorize implementation.

---

## 7. Dependency DAG

**Working rule:** an edge `A → B` is admitted only when proven by code/contract evidence, never assumed.

**Proven from evidence:**

- `DROP → DBLFREE`: double-free is exactly a violation of DROP's exactly-once-drop schedule; the DBLFREE reason string names the dependency ("drop-fact + CFG exactly-once-drop evidence", `ownership_gate.rs:141-142`). **Direction: DROP supplies the schedule; DBLFREE proves the invariant.** This justifies DROP-before-DBLFREE ordering — confirmed by DROP-R0 closure; DBLFREE stays LOCKED.
- `MOVE → DBLFREE`: consumption truth is move truth. A moved-from representation must not be dropped again — the very semantic captured by `move_tracking.rs:157-169` (Drop = consuming `MoveOut`). Canonical move truth exists (`MoveFact`, `move_records`, `canonical_move`); OGA-MOVE closed/verified. **DBLFREE consumes it; never re-derives it.**
- `CFG → DBLFREE`: "exactly once **per path**" requires path order; shipping `MirCfg` runs on the buffer (`main.rs:992`) and is already consumed gate-side (`ownership_gate.rs:565`).
- `Arena facts → carrier → OwnershipInput → gate`: unchanged backbone (`main.rs:803-832`; `OwnershipInput` `ownership_gate.rs:200-227`).
- `BORROW → DBLFREE` (sidelined): whether dropping a still-borrowed place can *become* a later double-free is a borrow-liveness/dangling question — out of DBLFREE's core scope unless a path to free-twice through a borrow is demonstrable; would consume BORROW records, never re-derive.

**Forbidden:**

- `DBLFREE → DROP`/`MOVE`/`UAM`/`BORROW` cycles: DBLFREE must not re-derive or synthesize either the drop schedule or move records (set-based inference from `polonius` or `ownership_pass` oracle is fenced — Sec. 9).
- `DBLFREE ← codegen/runtime` as evidence: the null-guard is defense, not a fact channel.
- `DBLFREE →` any other gate at this phase: contributes nothing until its schedule predecessor exists.

**Resulting DAG (production, future state only):**

```
MoveFact/BorrowFact/TypeProperties (Arena) ──► ArenaToMir carrier ──► OwnershipInput ──► Gate
                                                                                      ▲
MOVE (consumption truth) ────────────────────────────────► OGA-DROP ─► OGA-DBLFREE ──┤
CFG (shipping MirCfg) ───────────────────────────────────►  (schedule)  (invariant)  │
                                                             │                        │
codegen null-guard / shahin_free / INV-SEC-12 ───────(defense-in-depth, NO edge to gate)
(NO edge to UAM/MOVE/BORROW verdicts)
```

---

## 8. Double-Free ↔ Drop/Move/Borrow Boundary

**Division of labor (contract):**

- **OGA-DROP (closed/verified R0, future detector)** proves drop-correctness / exactly-once schedule.
- **OGA-MOVE (closed/verified)** proves every executed `Operand::Move` has class-legal canonical `MoveFact` backing. It says what *is moved*. It is a DBLFREE **input**, never re-derived.
- **OGA-DBLFREE (future, this contract)** proves: no owned value representation is dropped twice on any path — i.e., "given the canonical drop schedule and move-consumption records, the schedule is exactly-once". Its Reject set: a second drop of an already-consumed/dropped value on a path.
- **OGA-BORROW (closed/verified)** proves borrow record identity/provenance. It says nothing about drops; DBLFREE only consults it if a borrow could route a value to two drops (flagged, not assumed).
- **OGA-NLL (R0 contract-only)** covers lifetime/liveness; use-after-drop is NLL-side territory (`polonius.rs:1111`), **disjoint** from double-drop — the same value being dropped twice, not used after being dropped once.

**Non-negotiable:**

1. DBLFREE **must not re-implement** the drop scheduler or the move detector: it consumes `DropFact`-grade schedule records and `MoveFact`/`move_records` as given; a missing record ⇒ `Unavailable` (same no-fabrication ceiling, `ownership_gate.rs:22-27,:39-42`).
2. DBLFREE **must not** treat `ownership.rs`, `ownership_pass`, `ownership_context`, `def_use`, `polonius`, `nll` drop helpers, `drop_elaboration`, or `move_tracking` as authority — fence-only (Sec. 9).
3. Boundary is **write-side orthogonal**: implementing DBLFREE must not change `evaluate_uam`/`evaluate_move`/`evaluate_borrow`/`evaluate_drop` (when the latter exists) or the carrier; closed obligations stay frozen.
4. DBLFREE shares the single `GateReport` verdict-render path (`main.rs:899-936`); no second gate, no second verdict authority.

---

## 9. Legacy / Oracle / Defense Fence

Classification (evidence in Sec. 3):

- **Fenced as legacy/tooling (AST/MIR-analysis processors):** `ownership.rs` double-drop/UA-drop machinery (`can_drop_variable` `:2070-2128`, `drop_variable` `:2131-2148`, `exit_scope` drop bookkeeping `:1096-1209` incl. silent-skip `:1162-1176`, early-return drop `:3137-3202`, `dropped_variables` `:905`, `drop_order` `:907`, `needs_drop` `:909`, `is_dropped` `:2335-2337`); `ownership_context.rs:234-239`; `ownership_pass.rs:497`; `def_use.rs:171,:219`; `liveness_advanced::compute_drop_tracking` (`:274`; dormant — zero shipping callers); `polonius.rs:1111` (set-based, cannot see double-drop); `nll.rs` drop helpers (`:1287,:1372,:1411,:1533`); `drop_elaboration.rs` (partial-move field-skips `:546-549`, `avoid double-free` comment `:360`); `move_tracking.rs` (`:104,:157-178`) — legacy **exactly-once seed**, allowlisted as an algorithm reference only.
- **Fenced as defense-in-depth (never evidence, never verdict):** `mir_to_ir.rs` null-move/null-free discipline (`:1098-1335,:1354-1420,:1469-1476`) and `runtime.c:800-805` NULL-guarded `shahin_free`.
- **Fenced as declared-but-unimplemented:** `security_validator.rs:155-160` INV-SEC-12 stub.
- **Fenced as advisory oracle:** `OwnershipPass` (`main.rs:691-717`; `oracle_consulted` never true for the gate — `ownership_gate.rs:1347,:1619`).
- **Registry, not authority:** `SemanticArena.custom_destructors` (`:339-341,:1811-1825`).
- **Fence invariant (must hold in any future WP):** none of the above may (a) run on the shipping path as a checker, (b) feed the gate's verdict, (c) be cited as production authority in a closure decision, (d) have its behavior treated as *the* definition of double-free (that definition comes from the DROP schedule + Sec. 6 model). Reuse allowed only as differential/certification/regression oracle datasets (`certification.rs:464`, `determinism.rs:67`, `fuzzer.rs:427`, `regression_harness.rs:359`) or clean-room algorithm references.
- Grep across `src/` for `CanonicalDoubleFree|DoubleFreeFact|freed_set|freed_ids|drop_records` — **zero**; the only `double free` strings are: the gate reason `:142`, the gate test `:2016-2026` and obligation strings `:637,:1336`, `mir_to_ir.rs` comments (`:1483,:1916`), `drop_elaboration.rs:360`, `ownership_guard.rs:193-198`, `security_validator.rs:156-158`, and `lib.rs:2881,:2886` (e01b runtime tests). No hidden double-free authority lurks under other names.

---

## 10. Tri-State / Unavailable Matrix

Gate tri-state semantics per `ownership_gate.rs` (`GateVerdict`, `overall_verdict` `:645-659`, verdict handling `main.rs:899-936`):

| Condition | DBLFREE obligation verdict | Overall gate effect |
|---|---|---|
| Canonical drop schedule + move records + CFG evidence complete; no double-drop found | **Accept** (Satisfied) | proceeded (subject to other obligations; overall still Unavailable while other obligations undetectable) |
| Authority-grade double-drop proven on canonical evidence (candidate: second `Drop` of a consumed/moved-from value; drop of a never-initialized value; projection/field double-drop) | **Reject** (Failed) | halts (`main.rs:904-919`); Failed beats Unavailable (`ownership_gate.rs:22-27`) |
| Any evidence item missing / unbindable (schedule, DropFact provenance, canonical needs-drop, CFG channel) | **Unavailable** | never success; halts unless `--force` (`main.rs:921-936`) |
| DBLFREE detector itself absent | **Unavailable** (today) | honest no-verdict ceiling (`ownership_gate.rs:37,:141-142`) |

**Anti-degradation rules (hard):**
- Unavailable must **never** become Accept because runtime defense makes double-free *unlikely* (`ownership_gate.rs:39-42` blocks silent accept; the null-guard is not a detector).
- Unavailable must **never** be promoted to Reject by oracle/AST inference (`ownership_pass` `:497`, `ownership.rs` `:2070-2128`).
- Reject requires an authority-grade violation *demonstrated on the canonical schedule*, not a runtime crash probability nor a legacy diagnostics message.

---

## 11. Open Architectural Decisions (explicit, no hidden assumptions)

| OAD | Question | Current default (pending Lead decision) |
|---|---|---|
| OAD-D-1 | Which canonical classifier decides **needs-drop** (existing `is_drop` `type_properties.rs:128-130` vs new arena recording)? | No authority; carries from DROP-R0 — must be fixed before any DROP-schedule → DBLFREE chain. |
| OAD-D-2 | Where is canonical **drop-schedule** produced (arena `DropFact`/carrier `drop_records`/gate-side derivation)? | No producer; DBLFREE waits on its resolution (successor prerequisite). |
| OAD-D-3 | Does **`OwnershipInput` transport** gain a canonical drop-table slot (parallel to `canonical`/`canonical_move`, `main.rs:822-829`)? | Expected yes; out of scope of any closed-gate WP. |
| OAD-D-4 | Drop **semantics** for this language: static LIFO scope-exit vs rust-style flag/partial-move elaboration (`drop_elaboration.rs`)? | Current = static scope-exit, move-unaware (that is why codegen nulls). Must be fixed as contract first. |
| OAD-D-6 | Does `Drop` invoke registered **destructors** (`custom_destructors`, `semantic_arena.rs:339-341`) with observable effects, and must those be represented? | Destructor call not represented on `Instruction::Drop` (`mir.rs:354`); "double-drop" of a destructor-bearing value needs effect-modeling decision. |
| OAD-D-7 | Ordering with **OGA-NLL** (UAD/dangling) and **OGA-DROP**: DBLFREE opens only after OGA-DROP's schedule exists? | Yes — DROP before DBLFREE (DROP-R0 closure); NLL OAD-1..7 own track. |
| **OAD-B-1** | Is the **codegen/runtime null-guard** an acceptable *interim* guarantee while no detector exists (gate stays Unavailable), or must its absence be surfaced stronger (e.g., gate annotates "safety by runtime defense only")? | Current: quiet Unavailable (`:141-142`); runtime defense silent. Decision needed on observability. |
| **OAD-B-2** | **`security_validator` INV-SEC-12** is a stub (`:155-160`). Implement as a real checker (over which channel?) or formally declare non-authoritative? | Stub today; classification decision needed (a stub named "No Double Free" must not be mistaken for authority). |
| **OAD-B-3** | Definition of **double-free**: (a) second `Drop` of same whole place; (b) free of a moved-from representation; (c) drop of never-initialized value; (d) **projection/field case** — `null_moved_place` does not null projected sources (`mir_to_ir.rs:1356`), so field-level double-free is only guarded if the field-drop null-store (`:1226-1229,:1269-1272`) covers it. Which set does DBLFREE Reject on, and at what Place granularity? | (a)-(c) primary; (d) requires the arena path's projection-move existence to be settled from move records (OAD-B-4). |
| **OAD-B-4** | Does the arena path **emit projection/field `Operand::Move`** at all (vs only whole-local `TransferHost` `arena_to_mir.rs:3683-3728`)? Determines whether the `:1356` projection corner is reachable and whether field-precision double-free is in scope. | Determined by move-record evidence; not resolved as a contract default in this phase. |
| **OAD-B-5** | Relationship of DBLFREE evidence to **NLL use-after-drop** (`polonius.rs:1111`) and to **`liveness_advanced::compute_drop_tracking`** (`:274`): shared drop-tracking channel vs disjoint obligations? | Disjoint (UAD ≠ double-drop); drop-tracking for DBLFREE belongs to OGA-DROP's schedule, not the dormant heuristic. |

**Carried (unchanged) from DROP-R0:** OAD-D-1..7 above are restated for continuity; OAD-D-5 (enforcement boundary of a future DROP detector) applies as-is to the feed into DBLFREE.

---

## 12. Acceptance Criteria AC-DBLFREE-1..12

| # | Criterion | Verified in this report |
|---|---|---|
| AC-DBLFREE-1 | Canonical authority for double-free correctness is explicitly defined | Sec. 2 (DBLFREE-A.1), Sec. 6, 9 — authority = gate-owned OGA-DBLFREE obligation; no incumbent today (`ownership_gate.rs:37,:141-142`); INV-SEC-12 is a stub, not authority |
| AC-DBLFREE-2 | No implicit second verdict authority for double-free | Sec. 2 (DBLFREE-A.4), Sec. 9 — legacy/oracle/defense/registry fenced; codegen null-guard classified defense-in-depth |
| AC-DBLFREE-3 | One-MIR proven: DBLFREE would judge the shipping buffer | Sec. 4 — `main.rs:865-870`, in-place transforms, single producer, codegen consumes same buffer |
| AC-DBLFREE-4 | Double-free ↔ Drop/Move/Borrow boundary clear; no circular verdict | Sec. 7, 8 — DROP→DBLFREE; MOVE→DBLFREE (consumption truth); DBLFREE never re-derives moves/drops/schedule |
| AC-DBLFREE-5 | Exactly-once / double-free evidence model defined | Sec. 5, 6 — model defined; current evidence empty (no schedule, no DropFact, no freed-set); MoveData duplicate-`MoveOut` seed documented as algorithm reference only |
| AC-DBLFREE-6 | Missing/unresolvable evidence ⇒ Unavailable | Sec. 5, 10 — gap rows ⇒ Unavailable; no fabrication (`ownership_gate.rs:22-27,:39-42`); runtime defense does not upgrade status |
| AC-DBLFREE-7 | Authority-grade double-drop ⇒ Reject | Sec. 10 — Reject on demonstrable schedule violation; Failed beats Unavailable |
| AC-DBLFREE-8 | Complete valid evidence + no violation ⇒ Accept | Sec. 10 — Satisfied path defined |
| AC-DBLFREE-9 | Legacy/defense double-free machinery never auto-authority | Sec. 3, 9 — fence invariant incl. INV-SEC-12 stub and runtime null-guard |
| AC-DBLFREE-10 | Dependencies on DROP/MOVE/CFG are evidence-proven, not assumed | Sec. 7 — dependency on DROP proven by reason string (`:141-142`) and DROP-R0 closure; MOVE independence (source-of-truth) asserted |
| AC-DBLFREE-11 | All open decisions explicit, no hidden assumptions | Sec. 11 — OAD-D-1..7 restated + new OAD-B-1..5 enumerated |
| AC-DBLFREE-12 | Report proves all the above without any source modification | This phase performed zero source edits, zero tests, zero cargo runs, zero commits (working tree untouched by this phase) |

---

## 13. Implementation Preconditions (future WP gating)

An OGA-DBLFREE implementation WP may open **only after** the Lead resolves, at minimum:

1. **OGA-DROP schedule exists and is available as canonical evidence** (OAD-D-1/2/3 resolved) — the reason string's precondition (`ownership_gate.rs:141-142`). DBLFREE opens only after DROP's contract deliverables exist.
2. **OAD-B-3 / OAD-B-4**: the double-free violation set and Place granularity are fixed as contract (whole-place vs field; whether the `:1356` projection corner is in scope), determined against move-record evidence.
3. **OAD-B-2**: INV-SEC-12 status decided (implemented as a checker over the schedule channel, or formally declared non-authoritative).
4. A dedicated AC list for the detector (mirroring AC-UAM/BORROW/DROP style, e.g. AC-DBLFREE-I1..), plus a regression/test strategy whose expected values do NOT depend on fenced engines except as differential oracles, and which does not rely on runtime crash probes as success criteria.
5. **OAD-B-1**: observability decision for the interim (quiet Unavailable vs explicit "safety by runtime defense") fixed, so closure records are unambiguous.

Until then **OGA-DBLFREE remains `No Verdict / Unavailable`** in production, and double-free safety rests on the (fenced, unproven) codegen null-discipline.

---

## 14. Explicit Non-Scope

Not decided, not implemented, not authorized by this phase:

- Any production double-free detector / `evaluate_dblfree` / `DoubleFreeOutcome`, and any change to codegen's null-guard/free discipline (`mir_to_ir.rs:1098-1335,:1354-1420`, `runtime.c:800-805`).
- Any change to the shipping drop emission (`arena_to_mir.rs:685-711`), the MIR `Drop` surface, or the arena/carrier/gate contracts (frozen; DROP-R0 closed/verified).
- Any modification to UAM/MOVE/BORROW/NLL/DROP closure records or verdict logic.
- Promotion of `ownership.rs`, `ownership_pass`, `ownership_context`, `def_use`, `polonius`, `nll` drop helpers, `drop_elaboration`, `move_tracking`, `liveness_advanced::compute_drop_tracking`, `custom_destructors`, `security_validator` INV-SEC-12, or the codegen/runtime null-guard to any authority.
- Opening **OGA-DROP implementation** or **OGA-NLL work** (DROP contract-only closed; NLL OAD-1..7 deferred).
- Creating a second MIR representation or a second gate; `lib.rs check()` remains a semantic-check-only API.
- Any CLI/flag changes, diagnostics additions, or test additions for DBLFREE (optionally: an operationally inert `--explain`-style observability flag is an OAD-B-1 decision, not authorized here).
- Re-litigating OGA-BORROW / OGA-MOVE / OGA-UAM / OGA-NLL / OGA-DROP closures (see `decisions/` trail).

**Data-integrity note (flagged, not re-opened):** `ownership_gate.rs` sits ≥13 lines later than the NLL R0 report §15 (verified first in DROP-R0 §14; re-confirmed this session). As in DROP-R0, this phase does **not** modify the NLL deliverable; the Lead retains the open question whether to re-stamp the NLL report's §15 source-index (read-only data-integrity fix, classified documentation maintenance, NOT a reopening) or accept the discrepancy.

---

## 15. Source Line Evidence (index of all claims)

**Gate authority & obligations (current verified lines):** `ownership_gate.rs:1-10` (sole authority), `:22-27` (no-verdict ceiling + Failed precedence), `:29-37` (obligation table incl. OGA-DBLFREE `:37`), `:39-42` (honest Unavailable), `:97-103` (codes; `OGA_DBLFREE` `:103`), `:132-142` (unavailable reasons; `DOUBLE_FREE_UNAVAILABLE_REASON` `:141-142` verbatim "double-free detector NOT IMPLEMENTED — no drop-fact + CFG exactly-once-drop evidence"), `:200-227` (`OwnershipInput`; `type_props` `:204`, `canonical` `:221`, `canonical_move` `:226`; **no drop slot**), `:375-378` (`OwnershipForward`), `:620-639` (`owned_obligations`; NLL/DROP/DBLFREE unavailables `:635-637`), `:645-659` (`overall_verdict`), `:701` (`evaluate_uam`), `:850` (`evaluate_move`), `:1112` (`evaluate_borrow`), `:1320-1350` (`no_verdict`; DBLFREE `:1336`; `oracle_consulted: false` `:1347`), `:1398` (`evaluate` — **no `evaluate_dblfree`/drop branch**), `:1619` (main `GateReport` ctor `oracle_consulted: false`), `:1648-1653` (pass `name()`/`PassKind::Validation`), `:2016-2026` (`double_free_explicitly_unimplemented_never_silent_accept` — asserts DBLFREE `reason.contains("NOT IMPLEMENTED")`), `:2181-2184` (unavailable pass path), `:2269-2270` (test-only DBLFREE Satisfied scaffolding — **non-production**). Gate file never references `Instruction::Drop`, `needs_drop`, `drop_elaboration`, `move_tracking`, or any drop/free symbol (grep zero).

**Driver / one-MIR (verified current):** `main.rs:565-569` (lex/parse), `:591` (validate_ast), `:635` (normalize), `:644-646` (convert), `:655-658` (shadow), `:661-663` (arena analyze), `:691-717` (advisory oracle), `:723` (`ArenaToMir::new(&sema)`), `:726-727` (lowering → `arena_mir_functions`), `:745` (shipping buffer `mir_functions = arena_mir_functions`), `:803-832` (OwnershipInput transport; `type_props` `:815`, `canonical` `:822-825`, `canonical_move` `:826-829`), `:841` (`shipping_mir_ptr`), `:842-844` (register), `:846-852` (PassContext), `:865` (gate first), `:866-870` (one-MIR assert), `:899-936` (verdict handling; Reject halt `:904-919`, Unavailable/`--force` `:921-936`), `:945`/`:949`/`:955`/`:964`/`:968`/`:972`/`:977`/`:981`/`:985` (pass order), `:992-996` (analyses), `:1033-1039` (`generate_ir_from_mir`), `:1066` (`compile_to_exe`), `:1074` (`run_exe`). `ast_to_mir::generate_mir` legacy chain (`certification.rs:464`) and `nll::insert_automatic_drops` (`ast_to_mir.rs:584`) are **not** on this path.

**Shipping drop emission + MIR surface:** `arena_to_mir.rs:685-711` (`drop_all_active_locals`; static needs-drop `:702-704`; `Instruction::Drop(Place::local_only(..))` `:705`; `StorageDead` `:708`; reverse/LIFO `:693`), `:713-726` (`type_needs_drop_static`), sites `:1179,:2094,:2178,:2300,:3632`. `mir.rs:346-355` (`Instruction`; `Drop(Place)` `:354`, no kind), `:283-298` (`BorrowData`), `:309-327` (`MirMoveRecord`; `fact` `:326`), `:407` (`Terminator::DropAndContinue`), `:547-584` (`MirFunction`: `borrows` `:561`, `move_records` `:564`; **no `drop_records`/freed records**).

**Codegen null-discipline (defense-in-depth):** `mir_to_ir.rs:1091-1094` (`StorageDead` no-op), `:1098-1114` (`Instruction::Drop` dispatch — params skipped, struct→field drops, `*`→pointer drop), `:1119-1276` (`emit_field_drops`; null-stores `:1226-1229,:1269-1272`), `:1290-1335` (`emit_pointer_drop`; `@shahin_free` `:1326`, `store null` `:1331-1334`), `:1354-1371` (`null_moved_place`; **projection early-return `:1356`**), `:1373-1420` (`null_owned_value` recursive field/array nulling), call sites `:1674,:1753,:1903,:2016-2019,:2944,:2997,:3010`, GEP+load owned-leaf `:1469-1476`, `DropAndContinue` comment-only `:3263-3266`, copy-of-owned-struct shallow-alias guard `:1904-1914`, avoid-double-free comment `:1483,:1916`. `@shahin_free` declaration `:265`. **Runtime:** `runtime.c:800-805` (`shahin_free` NULL-guard only; no freed-set), `untrack_allocation` on free.

**Legacy/oracle/dormant double-free & drop cluster:** `ownership.rs:905` (`dropped_variables`), `:907` (`drop_order`), `:909` (`needs_drop`), `:1096-1209` (`exit_scope`; silent-skip already-dropped `:1162-1167`, moved-cleanup `:1168-1176`, drop-insert `:1190`), `:1602` (move → UseAfterDrop), `:1998` (`AccessKind::Drop` → DropWhileBorrowed), `:2055` (`can_use_variable`), `:2070-2128` (`can_drop_variable`; `DropWhileMoved` `:2076-2099`, `DropWhileBorrowed` `:2102-2125`), `:2131-2148` (`drop_variable`; `can_drop_variable` guard `:2136`, insert `:2138`), `:2335-2337` (`is_dropped`), `:3137-3202` (`handle_early_return`; drop insert `:3196`), `:4208-4222` (double-drop test — second `drop_variable` Err `:4221`). `ownership_context.rs:234-239` (`is_dropped`). `ownership_pass.rs:497` (`ctx.is_dropped(var_id) || ctx.is_moved(var_id)`). `def_use.rs:171` (`drops` field), `:219` (populated on `Instruction::Drop`). `move_tracking.rs:23-32` (`MovePath`; `is_moved`), `:36-41` (`MoveOut`), `:73-88` (`MoveData`), `:104-185` (`build_from_mir`; `Assign` clear `:115-156`; **`Drop` `:157-170`, `is_moved = true` `:167-169`**; `StorageDead` `:171-178`), `:188-207` (`record_move`). `nll.rs:1287` (`needs_drop`), `:1372` (`needs_drop_field`), `:1411-1455` (`insert_automatic_drops`; terminator-move skip `:1424-1427`; **no moved-guard**), `:1533` (`validate_dangling_references`). `polonius.rs:1111-1162+` (`detect_use_after_drop` — set-based per-block dropped sets `:1117-1134`, **cannot detect double-drop**). `liveness_advanced.rs:265-271` (`DropTrackingResult`), `:274` (`compute_drop_tracking`; **zero shipping callers**). `drop_elaboration.rs:28-98` (styles/states/flags), `:328-337` (`elaborate_function`), `:360` (avoid-double-free comment), `:478-568` (partial-move field drops; uninit-field skip `:546-549`), `:656-660` (`elaborate_drops` returns `()`). `ast_to_mir.rs:584-635` (legacy chain only). `borrow_check.rs:889-890` (`run_drop_elaboration`). `security_validator.rs:155-160` (INV-SEC-12 stub `Ok(())`). `ownership_guard.rs:192-198` (`inv_mem_09_no_double_free` — asserts *valid*, no negative probe). `lib.rs:2837,:2881,:2886,:2938` (e01b runtime string-copy null/double-free tests).

**Arena facts & type power (carried from DROP-R0):** `semantic_arena.rs:234-247` (`BorrowFact`), `:256-274` (`MoveFact`), `:339-341` (`custom_destructors`), `:394-395` (`type_prop_map`), `:981,:990,:997,:1004,:1011,:1046` (`is_drop` registration values), `:1811-1825` (destructor API), `:3055-3067` (`record_borrow_fact`), `:3085-3096` (`record_move_fact`). Zero `DropFact|drop_facts|drop_fact_ids|record_drop|DropKind|freed|released` (grep). `type_properties.rs:16` (`is_drop`), `:128-130` (`needs_drop`; **zero consumers**). `mir_cfg.rs:6-28` (`MirCfg`; `main.rs:992`; gate-side `ownership_gate.rs:565`). `mir_optimize.rs:89-94` (DCE: Drop is a use, never removed), `:1714-1725` (offline certifier `drops_preserved` — not in main pipeline). Canonical grep sweep: `CanonicalDoubleFree|DoubleFreeFact|freed_set|freed_ids|drop_records` — zero across `src/`.

---

*End of OGA-DBLFREE-R0 Contract and Evidence Report. Nothing beyond reading was performed during this phase. Status stamped by Lead decision 2026-09-22: **CLOSED / VERIFIED 🔒**. DBLFREE implementation: **LOCKED**.*