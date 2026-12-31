# OGA-NLL (R0) — MIR NLL / Lifetime-Region Validity: Contract and Evidence Report

**Phase:** OGA-NLL-R0 Contract + Evidence (read-only forensics)
**Author:** Team 2 (this document)
**Date:** 2026-09-22 (session date)
**Status:** **CLOSED / VERIFIED 🔒 by Lead decision (2026-09-22)** — recorded in `decisions/OWNERSHIP_GATE_NLL_CLOSED_VERIFIED_R0.md`; Closure Review PASS (`MIR_NLL_R0_CONTRACT_AND_EVIDENCE_REPORT_CLOSURE_REVIEW.md`). Production NLL engine NOT claimed. OAD-1..7 OPEN/DEFERRED for any future WP.
**Companion status line:** Frozen baseline — OGA-UAM / OGA-MOVE / OGA-BORROW = CLOSED / VERIFIED; OGA-NLL / OGA-DROP / OGA-DBLFREE = LOCKED (not open for implementation).
**Phase constraint honored:** READ-ONLY. No `src/` edits, no tests written, no cargo/build/test runs, no commit. All citations below were verified by direct Read/Grep/Glob of the working tree.

---

## 1. Executive Summary

This phase produced the authoritative contract + evidence inventory that will govern any future **OGA-NLL — Non-Lexical Lifetime / Region validity** detector on the **shipping MIR** of the Shahin compiler (`A:\wtd\wtd`).

Three findings dominate:

1. **No production NLL/region authority exists today.** The Ownership Gate is the sole production verdict authority (`ownership_gate.rs:1-10`, M6 RES-6), and it explicitly declares **OGA-NLL = "Unavailable (no evidence source)"** (`ownership_gate.rs:35`, `:137`, `:611-624`). Every NLL/region/polonius/borrow-check engine in the tree (`src/nll.rs`, `src/region_inference.rs`, `src/polonius.rs`, `src/borrow_check.rs`, `src/pipeline_validator.rs::validate_nll`) is **legacy / tooling / test-only**, reachable exclusively through the non-shipping `ast_to_mir` path (`ast_to_mir.rs:584-635`, entry `generate_mir_from_program` `ast_to_mir.rs:6535`; consumers `certification.rs:464`, `determinism.rs:67`, `fuzzer.rs:427`, plus lib tests). `main.rs` never invokes any of them.

2. **No canonical region/lifetime evidence exists.** `SemanticArena` emits only borrow-identity facts (`BorrowFact`, `semantic_arena.rs:234-247`) and move facts (`MoveFact`, `semantic_arena.rs:256-274`); neither carries a region/lifetime field. Every `BorrowData.region` written by the arena producer is the constant `region: 0` (`arena_to_mir.rs:2708`), so the region channel is an empty placeholder. Any future NLL detector therefore faces **total Evidence Gap on region/lifetime data** → the honest obligation verdict is `Unavailable`, never a fabricated `Accept`.

3. **The one-MIR proof holds for the shipping path.** `main.rs` produces exactly one `Vec<MirFunction>` buffer (`main.rs:726-727`, `:745`), the gate runs first over it (`main.rs:865`) with a pointer-identity assert (`main.rs:866-870`), and canonicalization/optimization mutate that same buffer in place; codegen consumes it (`main.rs:1033`, `:1066`). The only other `Vec<MirFunction>` allocation is the transient GVN deep clone (`mir_optimize.rs:870`, `pass_manager/mod.rs:166-168`) whose mutations are discarded — not a second pipeline.

**Headline architecture conclusion (Sec. 7-9):** A future OGA-NLL detector is admissible **only as another gate-owned obligation** attached to the **canonical evidence channel** (Arena `BorrowFact` / `MoveFact` → `ArenaToMir` carrier → `OwnershipGate`), computed over the **single shipping MIR buffer**, with **BORROW as the sole supplier of borrow record/identity/provenance**, and with `borrow_check.rs` / `nll.rs` / `region_inference.rs` / `polonius.rs` / `ownership_pass` **fenced as differential/diagnostic only**. It must not create a second verdict authority, must not re-implement the Borrow detector, and must not read a second MIR.

Net effect today: **OGA-NLL stays `Unavailable`/no-verdict.** This report supplies the contract; implementation is gated on the preconditions in Sec. 13.

---

## 2. Authority Inventory (answers to Q NLL-A)

**NLL-A.1 — What is the canonical authority determining lifetime/region semantics today?**

There is **no production authority** for lifetime/region semantics. Concretely:

- The only production verdict authority is the **Ownership Gate** (`ownership_gate.rs:1-10` "SOLE production verdict authority"; `OwnershipPassGate` = `OwnershipForward`, `ownership_gate.rs:363`; `PassKind::Validation`, `:1614-1621`; registered `main.rs:844`, run `main.rs:865`).
- The gate's obligation table **defines OGA-NLL out of authority**: `ownership_gate.rs:35` → `| OGA-NLL | NLL/liveness | Unavailable (no evidence source) |`. The gate-wide no-verdict ceiling is documented at `ownership_gate.rs:25-27, 39-42`: overall verdict can never exceed `Unavailable` while NLL/DROP/DBLFREE lack detectors.
- There is **no compiler pass, no analysis manager output, and no CLI path** that turns region/lifetime data into a verdict anywhere on the shipping path (`main.rs` grep: only `pub use` re-exports of `nll`/`polonius`/`borrow_check` at `main.rs:17,33,36`; zero invocations).

Therefore: the canonical authority question has **no incumbent**; an NLL obligation would be established solely by a future gate-owned detector meeting this contract.

**NLL-A.2 — Do canonical lifetime/region data exist tied to `BorrowFact`?**

**No.** The canonical fact surfaces are:

- `BorrowFact` (`semantic_arena.rs:234-247`): `source: NodeId`, `target: NodeId`, `kind: crate::mir::BorrowKind`, `span: SpanId`, `ty: TypeId`. **No region/lifetime field.**
- `MoveFact` (`semantic_arena.rs:256-274`): `kind: MoveTransferClass`, `source`, `host`, `ty`, `span`, `root`. **No region/lifetime field.**
- `mir::BorrowKind` (`mir.rs:272-275`): `Shared` / `Mutable` only — no regions encoded.
- The only `region` datum that can be attached to a borrow on the shipping MIR is `BorrowData.region: RegionId` (`mir.rs:286`; `RegionId = usize`, `mir.rs:13`), and **the arena producer hard-codes it to `0`** (`arena_to_mir.rs:2708`, inside `Node::ReferenceExpression` lowering; `fact: semantic.borrow_fact_for_node(expr_id)` at `:2704` is the meaningful provenance). Legacy producer also writes `region: 0` (`ast_to_mir.rs:370`).
- `OpaqueTypeDef.regions: Vec<RegionId>` (`mir.rs:595`) exists but is the opaque-type region list, not borrow-region data.
- Grep of `semantic_arena.rs` for `lifetime|region|outlives|expire|borrow_live|nll` yields **only** `ArenaTypeKind::Region(TypeId)` (region-managed memory **type** kind, e.g. `semantic_arena.rs:96,962,964,1176,1178`), i.e. semantically unrelated to borrow/liveness facts.

**NLL-A.3 — Does `SemanticArena` hold any NLL facts or only borrow-identity facts?**

**Only canonical borrow/move identity facts.** `SemanticArena::analyze` (`main.rs:661-663`) records `BorrowFact` via `record_borrow_fact` (`semantic_arena.rs:3055-3067`; `FactId = borrow_facts.len()`, `:3063`; keyed by source `:3065`; sole call site `visit_reference_expression` `:5813-5817`, guarded by `matches!(arena.get(target), Node::Identifier {..})`) and `MoveFact` via `record_move_fact` (`:3085-3096`) / `maybe_record_move_fact` (`:3365-3385`, skips unregistered or Copy types `:3372-3383`) / `collect_move_facts_at` (Bind `:3402`, Assign `:3417`, StructField `:3429`, Return `:3440`) / `materialize_move_facts` (`:3457-3459`). There is **no liveness, no borrow-end/expiration, no outlives, no region table** in the arena.

**NLL-A.4 — Any second source that could wrongly become NLL verdict authority?**

Yes — four families, all **fenced as legacy/oracle** (Sec. 9), none wired to the gate:

1. `src/borrow_check.rs` — `UnifiedBorrowChecker` (`:147`), 15-step `check()` (`:1672-1743`): own dataflow, own region constraints (`generate_constraints` `:214`), NLL wrapper (`run_nll_analysis` `:898`), polonius (`run_polonius_analysis` `:1362`), drop elaboration (`run_drop_elaboration` `:889`). Reachable only via `ast_to_mir.rs:608,635`, self-recursion `:2244`, and unit tests `:2492+`. Never `main.rs`.
2. `src/nll.rs` — `NllAnalyzer` (`:14`) with per-local maps; validators `validate_moves` (`:815`), `validate_borrows` (`:950`), `validate_ownership` (`:1261`), `validate_nll` (`:1458`), `validate_nll_with_db` (`:1469`), `insert_automatic_drops` (`:1411`). Legacy-only (`ast_to_mir.rs:584,596,624`).
3. `src/polonius.rs` — `FactDatabase` (`:104`, `build_from_mir` `:127`), `PoloniusEngine` (`:588`). Invoked only from `nll::validate_nll` (`nll.rs:1463`) and `borrow_check.rs:1694-1696`. Legacy-only.
4. `src/region_inference.rs` — `RegionVid = usize` (`:12`), `OutlivesConstraint` (`:17-24`), SCC solver `RegionInferenceContext` with `validate_region_constraints` (`:1130`). Legacy-only (`ast_to_mir.rs:602,629`).
5. `src/pipeline_validator.rs::validate_nll` (`:158-171`) — **TODO stub returning unconditional `Pass`** for INV-NLL-01/02/03; never invoked anywhere.
6. `src/ownership.rs` / `src/ownership_context.rs` / `src/advanced_ownership.rs` — legacy oracle machinery with string-named `Lifetime` (`ownership.rs:25-28`), `validate_lifetime`/`validate_lifetime_usage`/`validate_lifetime_constraints` (`:1228,:1261,:1434`), `is_borrow_live_at` (`:2450`, consumers `:1616,1728,1819,1946,1963,1980,2212,2503`), legacy NLL fields (`lifetime_ends`, `borrow_ends`, `last_use`, `:912-918`). Not shipping.

None of these may become the NLL authority. `ownership_pass` (`OwnershipPass`, `ownership_pass.rs:18`) is the **advisory oracle** (`main.rs:691-717`, explicit comment "the oracle never decides the ownership verdict — the Gate alone is the production authority" `:708-709`); `oracle_consulted` is always false for the gate (`ownership_gate.rs:313,1334,1589`, asserted `!report.oracle_consulted` `:2120-2124`).

---

## 3. Existing NLL Machinery — NLL-B Inventory

Rubric: **exists? production? shipping-MIR connected? authority-grade? legacy/oracle/tooling?**

| Subsystem | File:citing | exists | production (shipping) | shipping-MIR connected | authority-grade | status |
|---|---|---|---|---|---|---|
| NLL analyzer | `nll.rs:14` (`NllAnalyzer`), `:1458` (`validate_nll`) | yes | no — `ast_to_mir.rs:596,624` only | no — legacy MIR only | no (gate declares OGA-NLL Unavailable) | legacy/tooling |
| Region inference | `region_inference.rs:12`, `:1130` (`validate_region_constraints`) | yes | no — `ast_to_mir.rs:602,629` only; `borrow_check.rs:1318-1356` internal | no | no | legacy/tooling |
| Polonius / facts | `polonius.rs:104`, `:588` | yes | no — `nll.rs:1463`, `borrow_check.rs:1694` only | no | no | legacy/tooling |
| Unified borrow checker | `borrow_check.rs:147`, `:1672`, `:2449` | yes | no — `ast_to_mir.rs:608,635`; tests only | no | no | legacy/tooling |
| Liveness (per-var trace) | `liveness_advanced.rs:15` (`LivenessResult`), `:26` (`LivenessAnalyzer`), `:48` (`analyze`) | yes | **analysis only** — `main.rs:993` (AnalysisKind::Liveness), `pass_manager/manager.rs:180`, `pass_manager/pipeline.rs:139`, cached `pass_manager/analysis.rs:3,148,152` | **yes — same buffer** | no — informational analysis, no gate evidence channel | pass-analysis/metrics |
| CFG | `mir_cfg.rs:6-24` (`MirCfg` incl. `idom`, `dom_children`, `dom_frontier`), `:28` (`build`) | yes | **analysis/opt support** — `main.rs:992`, `pass_manager/manager.rs:153`, `mod.rs:202`, `pipeline.rs:112`, `analysis_ssa.rs:12`; LICM `mir_optimize.rs:998`; Gate OGA-UAM calls `func.build_cfg()` `ownership_gate.rs:552` | **yes — same buffer** | no — verdict-neutral (LICM + display + OGA-UAM CFG view) | pass-analysis/opt support |
| Dominators | inside `MirCfg` `:15-19`; `mir_cfg.rs:424,538,567` (tests) | yes (indirect via CFG) | indirect | yes (via CFG) | no | analysis only |
| Def/Use | `def_use.rs:18` (`MutatingUseContext`), `:48` (`NonMutatingUseContext`), `:87` (`PlaceContext`), `:155` (`ClassifiedPlaceContext`), `:165+` (`classify`) | yes | **no — zero external consumers** (all refs inside `def_use.rs` itself) | no (unwired) | no | dormant |
| Lifetime validation | `pipeline_validator.rs:158-171` | yes (declared) | **no — never invoked** | n/a | no — TODO stub, always `Pass` | stub/dormant |
| Legacy lifetime checks | `ownership.rs:1228,1261,1434,2450` | yes | no — legacy oracle chain (`semantic/mod.rs:2920`, `ownership_context.rs:343`) | no | no | legacy oracle |
| `ShahinType::Region(_)` | `mir.rs` type; matched `nll.rs:1318,1379` | yes | n/a — a heap-managing **type**, drop-relevant, not region inference | n/a | n/a | type term |
| Region field on MIR | `mir.rs:286` (`BorrowData.region`), `:595` (`OpaqueTypeDef.regions`) | yes | producers write `region: 0` (`arena_to_mir.rs:2708`, `ast_to_mir.rs:370`) | yes | no — placeholder/vacuous | placeholder |
| Ownership Gate | `ownership_gate.rs:1`, `:363`, `:1614-1621`, `:611-624` obligations | yes | **yes — `main.rs:844,865`** | **yes — pointer-asserted `main.rs:866-870`** | **YES — sole** | gate |

**Structural observations that constrain any NLL work:**

- The legacy NLL stack (`nll` / `region_inference` / `polonius` / `borrow_check`) is one self-contained, mutually-recursive cluster whose only external reach is `ast_to_mir.rs:584-635` inside the non-shipping MIR producer `generate_mir_from_program` (`ast_to_mir.rs:6535`). Shipping `ArenaToMir` has **zero** references to it.
- `LivenessAnalyzer` and `MirCfg` are the **only** analysis machinery that runs over the **shipping** buffer, but both are consumed as *analysis*, never as verdict evidence (no gate evidence channel exists for them).
- `move_tracking.rs` (MoveOut/Init with locations) is exported (`lib.rs:86`) and separate from `def_use`; it is Move-adjacent, not NLL-adjacent.

---

## 4. Shipping-MIR / One-MIR Proof

**Claim:** the shipping pipeline builds one and only one MIR `Vec<MirFunction>`; the gate judges exactly that buffer; codegen consumes the same allocation.

Ordered evidence (all in `src/main.rs` unless annotated):

1. Front-end → canonical facts: lex+parse (`:565-569`), `validate_ast` (`:591`), normalize (`:635`), convert→arena (`:644-646`), shadow (`:655-658`), `SemanticArena::analyze` (`:661-663`), advisory oracle `OwnershipPass.run` (`:692-707`).
2. **Buffer production:** `ArenaToMir::generate_mir(&arena,&sema,root)` → `arena_mir_functions` (`:726-727`); then `mir_functions = arena_mir_functions` (`:745`) — the shipping buffer.
3. **Registration:** `shipping_mir_ptr = mir_functions.as_slice().as_ptr()` (`:841`); `PassManager::new` + `register_default_pipelines()` + `register_pass(ownership_gate)` (`:842-844`); `PassContext::new(&mut mir_functions, …)` (`:846-852`).
4. **Gate first:** `run_pass("ownership-gate")` (`:865`) — judges the pristine arena→MIR buffer **before** any transform.
5. **One-MIR identity:** `assert_eq!(pm_ctx.mir_functions.as_slice().as_ptr(), shipping_mir_ptr, …)` (`:866-870`).
6. **In-place transforms only:** `canonicalize` (`:945` → `mir_canonicalize::canonicalize`, in-place `pass_manager/mod.rs:136-138`), `mir-validate` (`:949,:955` → `mir_validator`, read-only), `constant-fold` (`:964`), `dce` (`:968`), `copy-propagation` (`:972`) — all in place (`mir_optimize.rs:20,602`); **GVN** (`:977`) runs `global_value_numbering` on a **deep clone** `let mut funcs = ctx.mir_functions.clone()` (`mir_optimize.rs:870`; `pass_manager/mod.rs:166-168`) and only the change count flows back — the clone is dropped, never judged; `licm` is a **no-op** (`mir_optimize.rs:998-1001`).
7. **Final analyses (read-only):** Cfg / Liveness / AliasAnalysis / MemorySSA / EscapeAnalysis (`:992-996`). PassContext dropped `:1007`; buffer allocation survives unchanged.
8. **Codegen:** `generate_ir_from_mir(&mir_functions, …)` (`:1033-1039`) → `qamar::compile_to_exe` (`:1066`) → `run_exe` (`:1074`).

**No validation-only pipeline over a separate MIR exists on the shipping path:** `main.rs` never calls `nll::`, `polonius::`, or `borrow_check::` (only `pub use` re-exports at `:17,:33,:36`); `pipeline_validator::validate_nll` is never invoked; `--compare`/certification dual pipelines (`main.rs:455-479`) are opt-in tooling. `lib.rs` `check()` (`lib.rs:218-324`) stops at semantic error checking and never reaches MIR/gate/codegen.

**Consequence:** a future OGA-NLL detector must run **over `mir_functions` (same buffer, pre-canonicalize, at the gate position)**, consuming canonical facts from `OwnershipInput`/gate transport — exactly the pattern OGA-UAM/MOVE/BORROW already follow. It may not reconstruct MIR, may not consume a second producer's MIR, and may not run post-transform (post-canonicalize/optimize judgments would judge a different program).

---

## 5. Evidence Inventory

For each evidence item a future NLL detector needs, the table states whether shipping/canonical evidence exists today and what is genuine vs placeholder.

| Evidence item | Needed for | Status today | Where | Verdict implication |
|---|---|---|---|---|
| **Borrow identity / `FactId`** | identify each loan | **PRESENT (canonical)** | `record_borrow_fact` `semantic_arena.rs:3055`; `borrow_fact_for_node` `:3077`; carrier `add_borrow` `arena_to_mir.rs:2704-2714` | available for NLL consumer |
| **Borrow kind** (Shared/Mutable) | loan kill rules | **PRESENT (canonical)** | `BorrowFact.kind` `semantic_arena.rs:241`; `BorrowData.kind` `arena_to_mir.rs:2707`; `BorrowKind` `mir.rs:272-275` | available |
| **Borrow origin place** | place-conflict / kill | **PRESENT** | `BorrowData.place` `arena_to_mir.rs:2706`; `Place`/`Projection` `mir.rs:22,:32` | available |
| **MIR `Location`** (block, statement) | ordering of facts | **PRESENT** | `Location { block, statement }` `mir.rs:335`; carrier `arena_to_mir.rs:2709-2712` | available |
| **CFG reachability** | path-based liveness | **PRESENT (shipping analysis)** | `MirCfg` `mir_cfg.rs:6-24`; build `:28`; run `main.rs:992`; also OGA-UAM `ownership_gate.rs:552`; LICM `mir_optimize.rs:998` | available (but no gate evidence channel yet) |
| **Liveness at Location** | borrow end / last-use | **PRESENT (shipping analysis)** | `LivenessAnalyzer` `liveness_advanced.rs:26,:48`; `LivenessResult.live_at/last_use` `:15-20`; run `main.rs:993` | available as analysis; **no gate evidence channel** → treat as not-yet evidence-grade |
| **Region identity** | distinguish regions | **EVIDENCE GAP** | `BorrowData.region` always `0` (`arena_to_mir.rs:2708`; `ast_to_mir.rs:370`); `RegionId=usize` `mir.rs:13` | **Unavailable** — cannot reason about lifetimes today |
| **Region constraints / outlives** | lifetime validity | **EVIDENCE GAP (legacy only)** | `OutlivesConstraint` `region_inference.rs:17-24`; solver `:1130`; legacy-only, fed vacuous `region:0` | **Unavailable** |
| **Borrow end / expiration points** | when loan dies | **EVIDENCE GAP (legacy only)** | `NllAnalyzer.borrow_ends` `nll.rs:16`; `last_use` `:18`; `liveness_advanced.last_use` `:19` (analysis) | **Unavailable** at gate level |
| **Provenance to source span** | diagnostics + correctness | **PRESENT (canonical)** | `BorrowFact.span: SpanId` `semantic_arena.rs:243`; `MoveFact.span` `:271` | available |

**Rule carried into Sec. 10:** anything not provably bound to the canonical channel or the single shipping buffer is **not evidence**; a missing item ⇒ `Evidence Gap` ⇒ `Unavailable`, never a heuristic substitution.

---

## 6. Region/Lifetime Model

**What exists today:**

- `RegionId = usize` (`mir.rs:13`). `BorrowData.region: RegionId` (`mir.rs:286`) — written as `0` by both producers (`arena_to_mir.rs:2708`, `ast_to_mir.rs:370`). `OpaqueTypeDef.regions: Vec<RegionId>` (`mir.rs:595`).
- `ShahinType::Region(TypeId)` is a **type-kind** (region-managed memory) and is normalized/drop-relevant (e.g. `nll.rs:1318,1379`, `trait_solver/normalization.rs:132`), not region inference.
- The only region engine, `region_inference.rs`, is a faithful-SCC reimplementation of rustc-style region inference but is (a) legacy-only and (b) fed `region:0` on every borrow, making its solved graph **vacuous** — it cannot distinguish two borrows by region.

**Model a production OGA-NLL detector requires (contract, not implementation):**

1. **Region identity must be canonical.** Region (lifetime) identity must be produced with the same discipline as `FactId`: recorded by a canonical authority (arena or a sanctioned lowering pass writing into `BorrowData.region`/a carrier), with provenance, never fabricated as a constant.
2. **Every region-relevant MIR datum must be traced**: each `Rvalue::Borrow` → `BorrowData` → region + location + place + `fact`; each `Rvalue::Ref`/deref/field-projection place-path where region variance matters.
3. **Region constraints** (`'sup:'sub`, outlives) must be derivable from the *same canonical MIR* (this is what enables the region graph).
4. **Lifetime end/expiration** must be computed as a *function of liveness over the shipping CFG* (last-use/last-live-at), bound to `Location`, not inherited from lexical scopes.
5. **Semantic meaning** of each region/loan: "borrow end at last use" (NLL semantics) vs any future lexical-lifetime semantics must be fixed in the contract before any detector is implemented.

Because items 1–4 are absent today, the **region/lifetime evidence model is currently empty** (see Sec. 5 gap rows). The model above is the target the detector must satisfy; it does not authorize implementation.

---

## 7. Dependency DAG

**Working rule:** an edge `A → B` (B depends on A / A supplies truth to B) is admitted only when proven by code/contract evidence, never assumed.

**Proven from evidence:**

- `BORROW → NLL`: any NLL detector needs the canonical borrow **records** (identity `FactId`, kind, place, location) to reason about loans. These exist today via `BorrowFact` (`semantic_arena.rs:234-247`) + `BorrowData` carrier (`arena_to_mir.rs:2704-2714`). BORROW (OGA-BORROW detector, closed/verified) is the arbiter of record/identity/provenance of those records. *Direction: BORROW supplies the record; NLL consumes it.*
- `CFG → NLL`: NLL path/liveness semantics are CFG-reachable-path semantics; `MirCfg::build` (`mir_cfg.rs:28`) runs on the shipping buffer (`main.rs:992`) and is already used by the gate branch (`ownership_gate.rs:552`).
- `Liveness → NLL` **only if evidence-grade**: `LivenessAnalyzer` is the only shipping liveness engine and it runs on the same buffer (`main.rs:993`). It is admitted as a dependency **only if** a gate evidence channel is defined for it (an open decision, Sec. 11). Today it is analysis-only.
- `UAM / MOVE → NLL`: **NOT REQUIRED.** Move correctness (OGA-UAM/OGA-MOVE) is a separate obligation; NLL/lifetime validity does not need to import their verdicts to reason about loan lifetimes. NLL must remain verdict-independent from UAM/MOVE to avoid cross-obligation vote trading.

**Forbidden:**

- `NLL → BORROW/UAM/MOVE` cycle: NLL must not re-derive or override borrow-record/provenance truth (that is BORROW's), must not feed its output back into UAM/MOVE verdicts, and must not make the gate's overall verdict depend on NLL *before* the closed obligations.
- `NLL ← borrow_check.rs` / `nll (legacy)` / `polonius` / `region_inference (legacy)`: these are fenced (Sec. 9). NLL (production) may reuse their *algorithms* only after a clean-room, evidence-grade re-implementation; it may not read their runtime results.

**Resulting DAG (production, future state only):**

```
BorrowFact/MoveFact (Arena) ──► ArenaToMir carrier ──► OwnershipInput ──► Gate
                                                                          ▲
BORROW (record/identity/provenance) ─────────────────┐                    │
CFG (shipping MirCfg) ────────────────────────────────┼──► OGA-NLL ───────┤
Liveness (shipping, evidence-grade, pending OAD-2) ───┘   (lifetime/region validity)
                                                          (NO edge to UAM/MOVE/BORROW verdicts)
```

---

## 8. Borrow ↔ NLL Boundary

**Division of labor (contract):**

- **OGA-BORROW (closed/verified)** proves: canonical borrow **record** exists per emitted `Rvalue::Borrow` (event side) and the golden arena `BorrowFact` is served 1:1 (promise side), with provenance-identity (`FactId`) and golden-kind identity. It answers "is the borrow factually recorded and identified?" — it says nothing about *when the loan is live*.
- **OGA-NLL (future)** proves: given the canonical borrow **records**, are lifetimes/region constraints *valid* — i.e., is every use of a place while a loan to it is live, every kill at an expiration point, every outlives edge satisfiable? It answers "is the loan lifetime sound?"

**Non-negotiable:**

1. NLL **must not re-implement** the Borrow detector: it consumes `BorrowData`/`BorrowFact` as given; it never re-validates earlier borrow facts, and it never synthesizes missing borrow records (a missing record is `Unavailable`, forwarded to the same no-fabrication ceiling, `ownership_gate.rs:25-27,39-42`).
2. NLL **must not** treat `borrow_check.rs` (or `nll.rs`, `polonius.rs`, `region_inference.rs`) as an authority — those are fence-only (Sec. 9).
3. Boundary is **write-side orthogonal**: implementing NLL must not change `evaluate_borrow` / `evaluate_uam` / `evaluate_move` or the carrier; the closed obligations stay frozen.
4. Both obligations share the same `GateReport` evidence render path pattern (`main.rs:895-896`), keeping one verdict authority.

---

## 9. Legacy / Oracle Fence

Classification (evidence in Sec. 3):

- **Fenced as legacy/tooling**: `borrow_check.rs` (whole), `nll.rs` (whole), `region_inference.rs` (whole), `polonius.rs` (whole), `pipeline_validator.rs::validate_nll` (stub), `ownership.rs`/`ownership_context.rs`/`advanced_ownership.rs` legacy engine (lifetime fields `:912-918`, lifetime validation `:1228,:1261,:1434`, `is_borrow_live_at` `:2450`).
- **Fenced as advisory oracle**: `ownership_pass::OwnershipPass` (`ownership_pass.rs:18`; `main.rs:691-717`) — print-only differential, explicitly "ليست سلطة الحكم" (not the verdict authority, `main.rs:708-717`); `lib.rs check()` uses legacy `SemanticAnalyzer` only as "silent differential oracle" (`lib.rs:306,314-319`).
- **Fence invariant (must hold in any future WP):** none of these may (a) run on the shipping path, (b) feed the gate's verdict, (c) be cited as production authority in a closure decision. They may be reused only as differential/certification/regression oracles (`certification.rs:464`, `determinism.rs:67`, `fuzzer.rs:427`, `regression_harness.rs:359`) or as algorithm references for a clean-room implementation.
- There is **no `oracle_valid` symbol** and no `RegionSolver`/`BorrowRegion`/`borrow_kind_upgrade` anywhere in `src/` (grep verified zero hits) — no hidden third authority lurks under those names.

---

## 10. Tri-State / Unavailable Matrix

Gate tri-state semantics per `ownership_gate.rs` (`GateVerdict`, `pipeline_decision` `:667`, verdict handling `main.rs:899-936`):

| Condition | NLL obligation verdict | Overall gate effect |
|---|---|---|
| Canonical evidence complete; no lifetime/region violation found | **Accept** (Satisfied) | proceeded (subject to other obligations; overall still Unavailable while DROP/DBLFREE undetectable) |
| Authority-grade lifetime/region violation proven (candidate: outlives unsatisfiable, use after loan-end/expiration conflict, loan live across conflicting mutation at a Location) | **Reject** (Failed) | halts (`main.rs:904-919`); Failed beats Unavailable (`ownership_gate.rs:25-27`) |
| Any evidence item missing / unbindable (region identity, constraints, liveness channel, borrow record) | **Unavailable** | never success; halts unless `--force` (`main.rs:921-936`) |
| NLL detector itself absent | **Unavailable** (today) | honest no-verdict ceiling (`ownership_gate.rs:39-42`) |

**Anti-degradation rules (hard):**
- Unavailable must **never** become Accept because of a missing detector (`ownership_gate.rs:39-42`).
- Unavailable must **never** be promoted to Reject on inference/heuristic.
- Reject requires an authority-grade violation *demonstrated on the canonical evidence*, not a diagnostics message from a fenced engine.

---

## 11. Open Architectural Decisions (explicit, no hidden assumptions)

| OAD | Question | Current default (pending Lead decision) |
|---|---|---|
| OAD-1 | Where is canonical **region identity** produced (arena vs a sanctioned lowering pass writing `BorrowData.region`)? | No producer exists; must be introduced by a future decision. NLL cannot proceed without it. |
| OAD-2 | Is shipping `LivenessAnalyzer` (or CFG-based re-derivation) admissible as **evidence-grade** NLL input via a new gate evidence channel? | Default: only CFG admit today; liveness needs a defined evidence channel + AC before admission. |
| OAD-3 | Should NLL be a single obligation or split (region-validity vs liveness)? | Single obligation OGA-NLL with region-validity as primary scope (liveness as internal ingredient). |
| OAD-4 | Lexical vs NLL end semantics for this language (borrow end = last use vs block end)? | NLL semantics (last use) per module doc `nll.rs:1-4`; to be re-affirmed by Lead before implementation. |
| OAD-5 | Reuse of legacy engines as clean-room algorithm references (allowed) vs direct porting (forbidden without AC)? | Clean-room reference only. |
| OAD-6 | Does OGA-NLL require any change to the `OwnershipInput` transport to add region/outlives tables? | Yes — a future transport addition is expected; changes to the closed gates are out of scope of NLL WP. |
| OAD-7 | Enforcement point: gate-only (production) vs additional offline differential vs legacy NLL in CI? | Gate-only production; CI differential optional and never authoritative. |

---

## 12. Acceptance Criteria AC-NLL-1..12

| # | Criterion | Verified in this report |
|---|---|---|
| AC-NLL-1 | Canonical authority for lifetime/region is explicitly defined | Sec. 2, 6, 9 — Authority = gate-owned OGA-NLL obligation; no incumbent today |
| AC-NLL-2 | No implicit second verdict authority for NLL | Sec. 2 (NLL-A.4), Sec. 9 — legacy/oracle fenced |
| AC-NLL-3 | One-MIR proven: NLL judges the shipping buffer | Sec. 4 — `main.rs:865-870`, in-place transforms, single producer |
| AC-NLL-4 | Borrow↔NLL boundary clear; no circular verdict authority | Sec. 7, 8 — BORROW→NLL only; UAM/MOVE independent; NLL never re-derives borrow records |
| AC-NLL-5 | Region/lifetime evidence model defined | Sec. 5, 6 — model defined; current evidence empty (region:0) |
| AC-NLL-6 | Missing/unresolvable evidence ⇒ Unavailable | Sec. 5, 10 — gap rows ⇒ Unavailable; no fabrication (`ownership_gate.rs:25-27,39-42`) |
| AC-NLL-7 | Authority-grade violation ⇒ Reject | Sec. 10 — Reject on demonstrable violation; Failed beats Unavailable |
| AC-NLL-8 | Complete valid evidence + no violation ⇒ Accept | Sec. 10 — Satisfied path defined |
| AC-NLL-9 | Legacy borrow_check/Polonius/region_inference/Oracle never auto-authority | Sec. 3, 9 — fence invariant |
| AC-NLL-10 | Dependencies on UAM/MOVE/BORROW/CFG/liveness are evidence-proven, not assumed | Sec. 7 — edges proven from carrier/analysis wiring; UAM/MOVE independence asserted |
| AC-NLL-11 | All open decisions explicit, no hidden assumptions | Sec. 11 — OAD-1..7 enumerated |
| AC-NLL-12 | Report proves all the above without any source modification | This phase performed zero source edits, zero tests, zero cargo runs, zero commits (working tree untouched by this phase) |

---

## 13. Implementation Preconditions (future WP gating)

An OGA-NLL implementation WP may open **only after** the Lead resolves, at minimum:

1. **OAD-1**: a canonical producer for region identity (non-constant `BorrowData.region`), with provenance rule.
2. **OAD-2**: evidence-grade status of the shipping liveness/CFG channel feeding the gate.
3. **OAD-4**: NLL-vs-lexical end-semantics for this language, fixed as contract.
4. **OAD-6**: the `OwnershipInput` transport extension contract (region/outlives tables) — added without touching closed detectors.
5. A dedicated AC list for the detector (mirroring AC-UAM/BORROW style, e.g. AC-NLL-I1..), plus regression/test strategy that does NOT depend on fenced engines for expected values except as differential oracles.

Until then **OGA-NLL remains `No Verdict / Unavailable`** in production.

---

## 14. Explicit Non-Scope

Not decided, not implemented, not authorized by this phase:

- Any production NLL/region/lifetime implementation or `evaluate_nll`/`NLLOutcome`.
- Any modification to UAM/MOVE/BORROW detectors or the arena/carrier contracts (closed/verified, frozen).
- Promotion of `borrow_check.rs`, `nll.rs`, `region_inference.rs`, `polonius.rs`, `ownership_pass`, or the `pipeline_validator` stub to any production authority.
- Opening OGA-DROP or OGA-DBLFREE work.
- Creating a second MIR representation or a second gate; `lib.rs check()` remains a semantic-check-only API.
- Any CLI/flag changes, diagnostics additions, or test additions for NLL.
- Re-litigating OGA-BORROW closure (see companion decisions/ trail; the stale `OWNERSHIP_GATE_BORROW_R0_CLOSURE_AND_EVIDENCE_R0.md` remains superseded by `OWNERSHIP_GATE_BORROW_CLOSED_VERIFIED_R0.md`).

---

## 15. Source Line Evidence (index of all claims)

**Gate authority & obligations:** `ownership_gate.rs:1-10` (sole authority), `:25-27` (no-verdict ceiling + Failed precedence), `:29-37` (obligation table incl. OGA-NLL Unavailable `:35`), `:39-42` (honest Unavailable), `:137` (no NLL evidence source), `:313,:1334,:1589` (`oracle_consulted` false, set in both GateReport ctors), `:363` (OwnershipForward), `:611-624` (`owned_obligations` surface), `:552` (OGA-UAM `func.build_cfg()`), `:622-624` (three permanently Unavailable obligations), `:632`/`:667` (overall_verdict, pipeline_decision), `:1614-1621` (pass name/kind), `:2119-2124` (oracle-fence test).

**Driver / one-MIR:** `main.rs:392` (`use_force`), `:414-432` (DebugFlags), `:565-575` (lex/parse), `:591` (validate_ast), `:635` (normalize), `:644-646` (convert), `:655-658` (shadow), `:661-663` (arena analyze), `:691-717` (advisory oracle fence comment `:708`), `:723-727` (ArenaToMir genesis), `:745` (shipping buffer), `:803-832` (OwnershipInput transport), `:841` (`shipping_mir_ptr`), `:842-844` (register), `:846-852` (context), `:865` (gate first), `:866-870` (one-MIR assert), `:899-936` (verdict handling), `:945`/`:949`/`:955`/`:964`/`:968`/`:972`/`:977`/`:981`/`:985` (pass order), `:992-996` (analyses), `:1033` (`generate_ir_from_mir`), `:1066` (`compile_to_exe`), `:1074` (`run_exe`). Re-export-only NLL symbols: `:17,:33,:36`.

**Canonical facts:** `semantic_arena.rs:234-247` (BorrowFact, no region), `:256-274` (MoveFact), `:96,:962,:964,:1176,:1178` (Region *type* kind only), `:3055-3067` (record_borrow_fact, FactId), `:3077` (borrow_fact_for_node), `:3085-3096` (record_move_fact), `:3365-3385` (maybe_record_move_fact), `:3402-3440` (collect_move_facts_at), `:3457-3459` (materialize), `:5799`/`:5813-5817` (visit_reference_expression). Carrier: `arena_to_mir.rs:2680-2722` (borrow lowering), `:2704` (fact), `:2705-2714` (BorrowData incl. `region:0` `:2708`), `:3684-3693` (move note carrier).

**Region/lifetime data:** `mir.rs:13` (RegionId=usize), `:22` (Place), `:32` (Projection), `:272-275` (BorrowKind), `:283-298` (BorrowData; `region` `:286`, `fact` `:297`), `:335` (Location), `:589-595` (OpaqueTypeDef.regions). Producers: `arena_to_mir.rs:2708`, `ast_to_mir.rs:370` — both `region:0`.

**NLL/legacy cluster:** `ast_to_mir.rs:584,596,602,608,624,629,635` (legacy chain), `:6535` (generate_mir_from_program), `:367-377` (legacy borrow). `borrow_check.rs:44,57,70,99` (result/error/stats), `:147,172` (checker), `:192,214,242,302,535` (universal regions + constraint gen), `:889,898,920` (drop elabor/NLL/combined), `:960,1025,1077` (dataflow), `:1318,1362` (solve/polonius), `:1395,1418,1470` (fake borrows), `:1562,1583,1604` (type tests/universal/overwrites), `:1672-1743` (check), `:1746,1809,1891,1972` (checks), `:2006,2011,2017,2028` (early-bound/type-test/closure), `:2038,2043,2048` (results), `:2064,2241,2319` (opaque/promoted/closure), `:2364,2449,2456` (diag/entries), `:2492-2723` (tests). `nll.rs:14-30` (maps), `:815,950,1261` (validators), `:1411,1458,1469,1533` (drops/validate/dangling), `:1318,1379` (Region type), `:1834-2227` (tests). `region_inference.rs:12,17-24,39,99,142,198,233,284-289,623,679,1012,1076,1130`. `polonius.rs:29-64` (facts), `:104,127` (FactDatabase), `:420` (places_conflict_mir), `:588,598` (PoloniusEngine).

**Shipping analyses:** `mir_cfg.rs:6-24` (incl. idom/dom), `:28` (build), uses `main.rs:992`, `pass_manager/manager.rs:153`, `pass_manager/mod.rs:202`, `pass_manager/pipeline.rs:112`, `pass_manager/analysis_ssa.rs:12`, `mir_optimize.rs:998` (LICM), `ownership_gate.rs:552`. `liveness_advanced.rs:15-20,26,48,274`; run `main.rs:993`, cached `pass_manager/analysis.rs:3,148,152`, instantiated `pass_manager/manager.rs:180`, `pass_manager/pipeline.rs:139`. `def_use.rs:18,48,87,155,165+` (unwired). `pipeline_validator.rs:136-151` (validate_mir stub), `:158-171` (validate_nll stub→Pass), `:178-189` (validate_llvm stub); consumer `certification_engine.rs:922`.

**Oracle/type-machinery:** `ownership_pass.rs:18`; `type_properties.rs:87-129` (TypePropertyMap tri-state); `type_inference/constraint_solver.rs:133-134` (LifetimeVar "don't participate in trait checking"), `:316-317,:438-441` (CompoundType::Region unification); `constraint_generator.rs:268`; `generics.rs:132-133`; `trait_solver/normalization.rs:132`; `error.rs:28-29,:114-115`.

**Legacy lifetime/oracle:** `ownership.rs:25-28` (Lifetime), `:874` (OwnershipSystem), `:912-918` (NLL fields), `:1228,:1261,:1434` (lifetime validation), `:2450` (+ uses `:1616,1728,1819,1946,1963,1980,2212,2503`) (`is_borrow_live_at`); `ownership_context.rs:343`; `semantic/mod.rs:2920`; `advanced_ownership.rs` (standalone); `ownership_guard.rs:18-19` (`#[cfg(test)]`).

**Transport / composition:** `lib.rs:69,71,74,80,86,87,90,91,99,103,104,111` (module decls incl. `borrow_check`, `def_use`, `liveness_advanced`, `mir_cfg`, `move_tracking`, `nll`, `polonius`, `region_inference`, `ownership_pass`, `ownership_gate`, `arena_to_mir`); `lib.rs:218-324` (`check()` semantic-only; silent differential at `:306,314-319`); `pass_manager/context.rs:6-16,36`; `pass_manager/manager.rs:223-237` (default pipeline list); `pass_manager/mod.rs:166-168` (GVN clone); `mir_optimize.rs:870` (GVN), `:998-1001` (LICM no-op), `:20,:602` (DCE/copy-prop).

---
*End of OGA-NLL-R0 Contract and Evidence Report. Nothing beyond reading was performed during this phase.*