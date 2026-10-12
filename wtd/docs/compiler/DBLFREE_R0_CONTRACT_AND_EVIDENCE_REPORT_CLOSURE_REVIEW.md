# OGA-DBLFREE (R0) — Contract and Evidence Report: Single-Team (Team 1 role) Closure Review

Date: 2026-09-22 — **STATUS: CLOSURE REVIEW PASS (pre-Lead)** — **awaiting Lead decision: CLOSED / VERIFIED 🔒 or Correction WP.**
Organization note: Team 1 dissolved per Lead order ("ستكون فريق واحد"); the single team (this review) performs Team 1's read-only slate. Deliverable authored by the same team (Team 2 role) in the same session; this review is performed afresh against the frozen working tree.

---

## Basis

Lead OGA-DBLFREE-R0 authorization (Lead-selected next phase, following OGA-DROP-R0 closure): read-only forensics → deliverable `docs/compiler/DBLFREE_R0_CONTRACT_AND_EVIDENCE_REPORT.md` (15 required sections, AC-DBLFREE-1..12) → Team-1-role read-only Closure Review → **Lead alone decides** CLOSED/VERIFIED or Correction WP. No implementation window is opened by any phase (DBLFREE stays LOCKED; it is the successor obligation of OGA-DROP and consumes OGA-DROP's exactly-once-drop schedule, per `ownership_gate.rs:141-142`).

**Constraints honored during review:** zero `src/` edits, zero tests written, zero cargo/build/test runs, zero commits. Only Read/Grep/Glob used against the frozen tree. No report-text citation corrections were required this pass (all deliverable lines re-verified current — see Area 14); no source touched.

---

## Re-verification performed (primary-source, not re-reading the report)

| Claim in deliverable | Re-verified source (current session) | Result |
|---|---|---|
| Gate is SOLE authority, one-MIR | ownership_gate.rs:1-10, :375-378 (OwnershipForward); main.rs:865 (run) + :866-870 (pointer assert); shipping lowerer = `ArenaToMir::new(&sema)` main.rs:723 + `generate_mir` :727 | ✅ |
| OGA-DBLFREE = Unavailable (`:37` table, reason `:141-142`, surface `:637`, `no_verdict` `:1336`) | ownership_gate.rs:29-37 table (DBLFREE :37), :103 `OGA_DBLFREE`, :141-142 `DOUBLE_FREE_UNAVAILABLE_REASON` (verbatim "double-free detector NOT IMPLEMENTED — no drop-fact + CFG exactly-once-drop evidence"), :620-639 `owned_obligations` (DBLFREE :637), :1320-1350 `no_verdict` (DBLFREE :1336), :1398 `evaluate` (no `evaluate_dblfree`/drop branch) | ✅ |
| Gate test asserts DBLFREE explicitly NOT IMPLEMENTED | ownership_gate.rs:2016-2026 `double_free_explicitly_unimplemented_never_silent_accept` (asserts `reason.contains("NOT IMPLEMENTED")`); :2181-2184 unavailable pass path; :2269-2270 test-only DBLFREE-Satisfied scaffolding (non-production) | ✅ |
| No canonical drop/double-free facts; transport has no drop slot | grep `drop_facts|drop_fact_ids|DropFact|record_drop|DropKind` in arena/carrier → zero; `MirFunction` (mir.rs:547-584) has `borrows` :561, `move_records` :564, no `drop_records`; grep `CanonicalDoubleFree|DoubleFreeFact|freed_set|freed_ids|drop_records` across `src/` → zero; transport (main.rs:803-832; `canonical` :822-825, `canonical_move` :826-829) | ✅ |
| `Instruction::Drop(Place)` primitive w/o kind/fact | mir.rs:346-355 (Drop :354); `Terminator::DropAndContinue` :407 (not arena-emitted; codegen no-op comment mir_to_ir.rs:3263-3266) | ✅ |
| Shipping scope-exit emitter = static LIFO, move-unaware | arena_to_mir.rs:685-711 (`Drop` :705, `StorageDead` :708, reverse :693, static :702-704, `type_needs_drop_static` :713-726); sites :1179,:2094,:2178,:2300,:3632 | ✅ |
| Codegen null-discipline = the only shipping double-free defense | mir_to_ir.rs:1098-1114 (Drop dispatch, params skipped); :1119-1126 `emit_field_drops` recursion; :1220-1229 null-guard free + `store null` (:1226-1229); :1316-1334 `emit_pointer_drop` `icmp eq ..., null` + `@shahin_free` :1326 + `store null` :1331-1334; :1354-1371 `null_moved_place` (projection early-return :1356; `null_owned_value` :1373-1420); move-source nulls at :1674,:1753,:1903 (load/store+null :1888-1913),:2016-2019 (concat operands),:2944,:2997,:3010; string-copy null :1904-1914 | ✅ |
| Runtime has NULL-guard only, no freed-set | runtime.c:800-805 `shahin_free` (`if (ptr != NULL) { untrack_allocation(ptr); free(ptr); }`) | ✅ |
| INV-SEC-12 "No Double Free" is a stub | security_validator.rs:155-160 (returns `Ok(())`, no body) | ✅ |
| Exactly-once seed: MoveData records Drop→MoveOut + is_moved, StorageDead marks moved; never raises, never gated | move_tracking.rs:73 `MoveData`, :104 `build_from_mir` (:115-156 Assign clears; :157-170 `Drop` → MoveOut + `is_moved = true` :167-169; :171-178 StorageDead marks moved) | ✅ |
| Legacy AST double-drop rejection (oracle-only) | ownership.rs:905 `dropped_variables`, :1601-1602 dropped-source → `UseAfterDrop`; :1998 `AccessKind::Drop` → `DropWhileBorrowed`; :2070-2128 `can_drop_variable` (`DropWhileMoved` :2076-2099, `DropWhileBorrowed` :2102-2125); :2131-2148 `drop_variable` (guard :2136, insert :2138); :2335-2337 `is_dropped`; :1162-1176 exit_scope silent-skip already-dropped/moved; :3192-3198 early-return silent double-drop check + insert :3196; test_drop second-drop Err :4207-4222 | ✅ |
| Advisory is_dropped/is_moved oracle | ownership_pass.rs:496-498 (`ctx.is_dropped(var_id) || ctx.is_moved(var_id)`); ownership_context.rs:233-239 `is_dropped` | ✅ |
| def_use drop records | def_use.rs:213-220 (Drop → context + `drops.push((block_id, stmt_idx, place.local()))` :219) | ✅ |
| Legacy `insert_automatic_drops` has NO moved-guard (legacy double-drop source) | nll.rs:1411-1455 (last-use → Drop at statement+1 :1430-1441; fallback into first Return block :1446-1452; only terminator-move skip :1424-1427); sole caller ast_to_mir.rs:584 (legacy path; shipping path uses main.rs:723,:727) | ✅ |
| Polonius UAD is set-based, cannot detect double-drop | polonius.rs:1111-1134 (per-block `HashSet<LocalId>` of dropped locals :1117-1134; propagation over CFG) | ✅ |
| DCE treats Drop as a use, never removes a drop | mir_optimize.rs:89-94 (`// Drop is a USE of the local — it calls the destructor.`; keeps instruction) | ✅ |
| Partial-move field skip (legacy) | drop_elaboration.rs:536-553 (skip `InitState::Uninit` fields :546-549); avoid-double-free comment :360; callers ast_to_mir.rs:587,:619 and borrow_check.rs:889-890 | ✅ |
| Gate file contains zero drop/free machinery | grep in ownership_gate.rs for `Instruction::Drop|needs_drop|drop_elaboration|move_tracking|DoubleFree`-family → only the obligation/reason/test surface; no detector | ✅ |
| e01b / INV-MEM double-free surface = runtime tests + oracle tests, not authority | lib.rs:2837,:2881 (string-copy null, "prevent double-free" assertion),:2886,:2938; ownership_guard.rs:192-198 `inv_mem_09_no_double_free` (asserts *valid*; no negative probe) | ✅ |
| oracle fence: `oracle_consulted=false` | ownership_gate.rs:1347 (no_verdict ctor), :1619 (main GateReport ctor); advisory-only OwnershipPass (main.rs:691-717) | ✅ |

---

## Area-by-Area Review (deliverable content against the 15 required sections + AC-DBLFREE-1..12)

### 1. Deliverable structure ✅ PASS
All 15 required sections present and in required order: §1 Executive Summary, §2 Authority Inventory (DBLFREE-A), §3 Existing Double-Free / Drop Machinery (DBLFREE-B rubric table), §4 Shipping-MIR/One-MIR Proof, §5 Evidence Inventory, §6 Double-Free Model, §7 Dependency DAG, §8 Double-Free ↔ Drop/Move/Borrow Boundary, §9 Legacy/Oracle/Defense Fence, §10 Tri-State/Unavailable Matrix, §11 Open Architectural Decisions (carried OAD-D-1..7 + new OAD-B-1..5), §12 Acceptance Criteria, §13 Implementation Preconditions, §14 Explicit Non-Scope (incl. data-integrity note), §15 Source Line Evidence index.

### 2. Authority Inventory (DBLFREE-A.1–4) ✅ PASS
- DBLFREE-A.1: no double-free detector authority today; gate declares Unavailable (ownership_gate.rs:37,:141-142); INV-SEC-12 is a stub (security_validator.rs:157-159); only concrete defense = codegen null-discipline + NULL-guarded runtime. ✅
- DBLFREE-A.2: zero canonical exactly-once/double-free data tied to a fact channel (no DropFact, no freed-set/counter, no transport slot). ✅
- DBLFREE-A.3: shipping MIR encodes drops structurally only (place-only `Instruction::Drop`); exactly-once *detectability* exists only in legacy MoveData (duplicate `MoveOut`), never raised. ✅
- DBLFREE-A.4: codegen/runtime defense + five legacy/oracle families enumerated and fenced; `nll::insert_automatic_drops`'s missing moved-guard identified as a legacy-side double-drop *source*; polonius set-based detection correctly shown incapable of seeing double-drop; no hidden authority by symbol-name grep. ✅

### 3. DBLFREE-B machinery inventory ✅ PASS
Full 5-axis rubric table. Correctly isolates the shipping defenses (null-on-move, null-guarded field/pointer free, store-null-back) as **defense-in-depth, not authority**, and the shipping emitter as emitter-not-checker; correctly classifies MoveData as the exactly-once *seed* (algorithm reference only) and records the silent-skip double-drop checks of `ownership.rs` as oracle-only. ✅

### 4. One-MIR proof (double-free-specific) ✅ PASS
Emphasizes the key corollary: the single buffer the gate judges (`main.rs:865-870`) is the buffer codegen later turns into null-guarded frees (`:1033-1039,:1066,:1074`), so any future DBLFREE detector judging that buffer *is* judging the exact drops whose lowering guarantees the current safety; post-gate transforms are un-judged; DCE never removes a drop (`mir_optimize.rs:89-94`). ✅

### 5. Evidence inventory ✅ PASS
Rows honestly split Present vs Gap. Present-as-canonical: MoveFact consumption truth, CFG, destructor registry, span provenance (n/a—no drop fact). Present-as-defense: codegen null-guard (correctly de-authoritized). Present-as-seed: MoveData duplicate-`MoveOut` detectability (legacy). Gap: canonical drop schedule (the successor prerequisite), DropFact provenance, canonical needs-drop, freed-set/allocation credit. Each Gap ⇒ Unavailable. ✅

### 6. Double-Free model ✅ PASS
Correctly explains the *layered null-discipline invariant* (moved-from slot or dropped slot ⇒ NULL; any later drop is a NULL-free no-op) and states plainly the compiler neither proves nor facts it. Contract target defined (canonical schedule from OGA-DROP + exactly-once per owned value per path + move-interaction rule + projection/field precision + no runtime reliance), asserted empty today. Identifies the projection corner (`null_moved_place` early-return `:1356`) as the field-level caveat — firmly within the "no invention" discipline. ✅

### 7. Dependency DAG ✅ PASS
Edges proven: DROP→DBLFREE (reason string :141-142 names the evidence; DROP-R0 closure confirmed the ordering), MOVE→DBLFREE (consumption truth; `move_tracking.rs:157-169` records Drop-as-consumption), CFG→DBLFREE (path order; mir_cfg.rs:28; gate precedent ownership_gate.rs:565). Forbidden: DBLFREE re-deriving moves/schedule; codegen/runtime as evidence; circular verdict authority. No cycle. ✅

### 8. Double-Free ↔ Drop/Move/Borrow boundary ✅ PASS
Division of labor crisp: DROP=schedule; MOVE=consumption truth (input, never re-derived); DBLFREE=exactly-once invariant; BORROW=record identity (consulted only if demonstrable); NLL=UAD, disjoint from double-drop. Non-negotiables: no schedule/move re-implementation, no legacy/defense authority, write-side orthogonality, single evidence-render path. ✅

### 9. Legacy/Oracle/Defense fence ✅ PASS
Five legacy/oracle families + dormant `compute_drop_tracking` + advisory OwnershipPass + INV-SEC-12 stub + codegen/runtime null-guard + destructor registry all fenced with the explicit "must not be cited as the *definition* of double-free" invariant; differential/clean-room reuse only; zero hidden symbol names (grep `CanonicalDoubleFree|DoubleFreeFact|freed_set|freed_ids|drop_records`). ✅

### 10. Tri-state / Unavailable matrix ✅ PASS
Rows: complete+valid→Accept; authority-grade violation→Reject (Failed beats Unavailable, ownership_gate.rs:22-27); missing evidence→Unavailable; detector absent→Unavailable *today even though the runtime rarely double-frees* (anti-degradation: the null-guard must not silently upgrade the state). Driver consequences bound to main.rs:899-936. ✅

### 11. Open Architectural Decisions ✅ PASS
Carried OAD-D-1..7 restated (continuity with DROP-R0) + new OAD-B-1..5 explicit with current defaults: interim observability (B-1), INV-SEC-12 status (B-2), double-free violation set + Place granularity incl. `:1356` projection corner (B-3), whether arena path emits projection `Operand::Move` (B-4), DBLFREE-vs-UAD/drop-tracking relationship (B-5). No hidden assumptions. ✅

### 12. Acceptance criteria AC-DBLFREE-1..12 ✅ PASS
All 12 mapped with section pointers, each traced back to §2/§3/§4/§5/§6/§9/§10/§11, not rubber-stamped. AC-DBLFREE-12 (zero source modification) independently verified: no src edits, no tests, no cargo, no commit in forensics or review. ✅

### 13. Preconditions + Non-scope ✅ PASS
Preconditions correctly gated on (1) OGA-DROP schedule existing as canonical evidence (the reason-string prerequisite), (2) OAD-B-3/4 violation-set + granularity, (3) OAD-B-2 INV-SEC-12 status, (4) dedicated AC-DBLFREE-I series + non-crash-probe test strategy, (5) OAD-B-1 observability — consistent with LOCKED status; DROP implementation / NLL work explicitly not opened; second-MIR/detector-promotion/re-litigation excluded. Data-integrity note (NLL report §15 staleness) appropriately flagged, not actioned — same standing as DROP-R0 Area 14. ✅

### 14. Citation integrity ✅ PASS (no corrections required)
Re-verification of every load-bearing §15 line against the current tree this session found **no drift**: gate lines (`:37,:103,:141-142,:637,:1336,:1398,:2016-2026,:2181-2184,:2269-2270`), transport (`main.rs:723,:727,:803-832,:1033-1039`), codegen defense (`mir_to_ir.rs:1098-1114,:1119-1126,:1220-1229,:1316-1334,:1354-1371,:1888-1913,:2016-2019`), runtime (`runtime.c:800-805`), legacy/oracle (`ownership.rs:905,:1162-1176,:1601-1602,:1998,:2070-2128,:2131-2148,:2335-2337,:3192-3198,:4207-4222`; `ownership_pass.rs:496-498`; `ownership_context.rs:233-239`; `def_use.rs:213-220`; `move_tracking.rs:73,:104-185`; `nll.rs:1411-1455`; `polonius.rs:1111-1134`; `drop_elaboration.rs:360,:536-553`) and `main.rs` one-MIR chain all verified verbatim. **main.rs remains stable vs the NLL-R0/DROP-R0 citation sets**; the NLL-report §15 staleness remains confined to `ownership_gate.rs`, as the deliverable's data-integrity note states.

---

## Findings Summary

| # | Area | Status | Finding |
|---|---|---|---|
| 1 | Deliverable structure (15 sections) | ✅ PASS | All sections present and ordered |
| 2 | Authority (DBLFREE-A) | ✅ PASS | No incumbent; INV-SEC-12 stub; codegen/runtime defense + five legacy/families fenced; no hidden authority |
| 3 | DBLFREE-B machinery inventory | ✅ PASS | Shipping defense = null-discipline (defense-in-depth); MoveData = exactly-once *seed*, not authority |
| 4 | One-MIR proof (double-free-specific) | ✅ PASS | Gate-judged buffer = codegen-null-guarded buffer; DCE never removes Drop |
| 5 | Evidence inventory | ✅ PASS | Drop schedule/DropFact/needs-drop/freed-set = genuine Gap ⇒ Unavailable |
| 6 | Double-Free model | ✅ PASS | Null-discipline invariant explained and honestly characterized as unproven-by-construction; contract target defined, empty today |
| 7 | Dependency DAG | ✅ PASS | DROP→DBLFREE + MOVE→DBLFREE + CFG→DBLFREE proven; no cycle; runtime excluded as evidence |
| 8 | Double-Free ↔ boundary | ✅ PASS | No schedule/move re-implementation; write-side orthogonal; DBLFREE = invariant consumer |
| 9 | Legacy/Oracle/Defense fence | ✅ PASS | Fence invariant incl. INV-SEC-12 stub and runtime null-guard; clean-room reuse only |
| 10 | Tri-state matrix | ✅ PASS | Runtime defense cannot silently upgrade Unavailable; heuristic promote barred |
| 11 | Open decisions | ✅ PASS | OAD-D-1..7 restated + OAD-B-1..5 explicit, gated on Lead |
| 12 | AC-DBLFREE-1..12 | ✅ PASS | All traced; AC-DBLFREE-12 independently verified |
| 13 | Preconditions / Non-scope | ✅ PASS | Consistent with LOCKED status; gated first on OGA-DROP schedule; DROP impl/NLL not opened |
| 14 | Citation integrity | ✅ PASS | Zero corrections; main.rs stable; NLL-report §15 staleness confined to ownership_gate.rs (unchanged standing) |

**Coverage finding (informational):** like AC-NLL-12 / AC-DROP-12, AC-DBLFREE-12 is proven by read-only source forensics, not by executing a detector — by phase design (no cargo, no detector exists). The single shipping double-free *prevention* mechanism, the codegen null-guard (`mir_to_ir.rs:1098-1335,:1354-1420`; `runtime.c:800-805`), is documented as defense-in-depth whose invariant ("dropped/moved slot ⇒ NULL") is neither proven nor facted — which is precisely why the gate's honest verdict is `Unavailable` (`ownership_gate.rs:37,:141-142,:637,:1336`).

**Cross-phase finding (informational, forwarded to Lead):** the deliverable's dependency of DBLFREE on OGA-DROP's not-yet-existing canonical schedule is the strongest constraint in the contract — **DBLFREE's precondition #1 is the DROP-R0 contract deliverables themselves** (Sec. 13.1). This keeps DBLFREE LOCKED until a future DROP implementation WP is resolved and Lead-verified post-DROP-R0. The §14 data-integrity note (NLL report §15 staleness) stands exactly as in DROP-R0 Area 14 — the Lead's open decision on re-stamping the NLL report's §15 source-index (read-only) is unchanged and pending.

---

## Team 1 Verdict (single-team role)

**CLOSURE REVIEW PASS (pre-Lead).**

The OGA-DBLFREE-R0 Contract and Evidence Report satisfies all 15 required sections and all 12 acceptance criteria. Every load-bearing citation was re-verified against the frozen working tree on this review pass; **no report-text corrections were required**, and no source modification, no tests, no cargo run, and no commit were performed during the phase or the review.

Ground truth confirmed by review: **OGA-DBLFREE has no detector authority — INV-SEC-12 is a stub, no canonical exactly-once/drop/freed evidence exists anywhere, the only shipping double-free defense is the codegen null-guard + NULL-guarded runtime (unproven-by-construction, gate-invisible), and every double-drop-capable engine (ownership.rs, ownership_pass, ownership_context, def_use, polonius, nll drop helpers, drop_elaboration, move_tracking) is legacy/oracle or a mere seed** — so the honest obligation verdict is `Unavailable`, exactly as the gate already reports (`ownership_gate.rs:37,:141-142,:637,:1336`) and exactly as the report contracts. The report opens no implementation window; it supplies the evidence model, dependency DAG (DROP→DBLFREE, MOVE→DBLFREE, CFG→DBLFREE), boundary, fence, and five new open decisions (OAD-B-1..5) atop the carried OAD-D-1..7, gated first on a future OGA-DROP implementation delivering the canonical schedule.

Per protocol, the single team does not open implementation during Closure Review. **The Lead alone issues the final verdict** for OGA-DBLFREE-R0: CLOSED / VERIFIED 🔒, or a Correction WP if the Lead dissents on any finding.

(End of review — read-only phase.)