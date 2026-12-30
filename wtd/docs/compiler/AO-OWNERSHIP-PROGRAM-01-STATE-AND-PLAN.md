# AO-OWNERSHIP-PROGRAM-01 — State Recovery, Unified Contract, Dependency Plan

Status: **living program document** (Phase 0 + Phase 1 + Phase 2 of the
SHAHIN Ownership & Language Security Completion Mandate).
Scope: the ownership / borrow / lifetime / drop / MIR-record / gate subsystem.

## 0. Latest verified continuation — 2026-11-03

- Current branch: `milestone/i9.3`; latest local HEAD: `d53a3a39`.
- Local commit `9f904cee` implements the async/await fail-closed boundary, recorded in `AO-ASYNC-FAIL-CLOSED-IMPLEMENTATION-01.md`: E20025 rejects unsupported `await`, async functions, async struct methods, async implementation methods, and async trait methods. AST-to-Arena conversion preserves an internal await marker instead of erasing the operation.
- Local commit `0cb8ee9a` restates the projected loop-return regression in `tests/arena_loop_scope_drop.rs`; `AO-ARENA-LOOP-PROJ-RETURN-01.md` records the evidence. The tested two-owned-field projection is accepted by both Legacy and Arena, the sibling field is dropped, and the escaping field survives 4,000 allocator-churn calls.
- Local commit `d53a3a39` adds a negative regression for depth-2 nested projected returns: Legacy rejects with `OGA-UAM-FALSE-COPY`; Arena rejects with an explicit unsupported nested-field-move diagnostic. Neither emits an executable.
- Verification: `cargo test --lib --target x86_64-pc-windows-gnu` = **1989 passed / 0 failed / 7 ignored**; `cargo test --bin shahin --target x86_64-pc-windows-gnu` = **27 passed / 0 failed**; `cargo test --test arena_loop_scope_drop --target x86_64-pc-windows-gnu` = **12 passed / 0 failed**. Manual Legacy and Arena runtime probes for the single-level projected return both printed `escape` and exited 0.
- Remaining tooling discrepancy: `--stop-after mir` was not honored by the Arena CLI probe and continued into LLVM generation; track separately. Dynamic index/slice, downcast, dereference, and unwind projection cases remain open.
- No push was performed. The four pre-existing HFL/KPI modifications remain untouched and uncommitted.
- Overall status remains **CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY**. Do not confuse this continuation with the older historical repository snapshots below; use live Git status and the execution addenda for current claims.

---

## 1. Phase 0 — Current truth (evidence-linked)

### 1.1 Repository state

* Branch `milestone/i9.3`; `HEAD = df1efa21163294ed85ada81906b8ae34d5020691`.
* **2026-10-31 — the working tree was CORRUPTED and has been recovered.**
  `src/semantic_arena.rs` on disk was not buildable: its first ~9,400 lines
  contained undecodable bytes (line ends written as raw `0x0C`), a broken
  `function` keyword and mangled Arabic identifiers, so `cargo build` failed
  before any test could run. Nothing could be restored from Git (the whole tree
  is uncommitted), so the header was reconstructed from the in-session
  `semantic_arena_head_exact.tmp.rs` snapshot by matching the surviving lines,
  and every item the document below claims as *implemented* but which was
  **absent from the file** was re-implemented: `copy_marker_types`,
  `struct_has_copy_marker`, `refresh_type_properties` (Option C),
  `ArenaTypeKind::UnsafeFunction` plus both `ShahinType` bridges,
  `borrow_fact_for_span`/`borrow_fact_for_source_span`, and the missing
  `ArenaTypeKind::List`/`Map` arms that `arena_to_mir.rs` already matched on.
  `cargo build --lib` and `cargo build --bins` are green again.
* Branch `milestone/i9.3`; `HEAD = df1efa21163294ed85ada81906b8ae34d5020691`.
  Working tree **uncommitted by design**: the live `git status --short` reports
  **626 entries** (the earlier "~31 modified `src` / ~27 untracked docs" estimate
  is stale; treat the live count as authoritative). No
  `git add/commit/reset/clean/stash` is performed.
* **Prior baseline snapshot (2026-10-30, after Option C + B3 + B5):**
  `cargo test --lib` = **1872 passed / 0 failed / 7 ignored**;
  `cargo test --test test_ownership_regression` = **9 passed / 0 failed / 7
  ignored**; `cargo check --lib --bins` = **0**. These counts predate the
  current MIR→IR changes. This handoff located the repository-local LLVM and
  w64devkit tools; the focused split-borrow runtime test passed (**1/1**, output
  `1` then `2`), and `cargo fmt --check` passed. Several integration helpers were
  updated to handle the IR generator's `Result`. A full test-target compile was
  attempted, but `cargo test --no-run` exceeded the 120-second command window;
  no final status was captured. Full-suite health remains unverified.

### 1.2 Work classification

| Class | Items |
| --- | --- |
| **Copy/Move authority (Option C) — IMPLEMENTED & VERIFIED (2026-10-30)** | `ADR-OWNERSHIP-COPY-AUTHORITY-01.md` is now **ACCEPTED**. A struct is Copy iff **all fields are Copy (§3.8 eligibility)** AND it implements `نسخ_مباشر` (§4.1 opt-in); otherwise Move (fail-closed on a missing marker or unknown field). Implemented in both paths: `semantic_arena.rs` (`copy_marker_types`, `refresh_type_properties`, `struct_has_copy_marker`, Struct Copy arm) and `semantic/mod.rs` (`is_copy_for_move`, `is_copy_field_inner`, the three move gates). Tests: 2 arena unit + 3 integration; CLI positive/negative/UAM probes hold on both paths. Enums are structurally Copy per spec §3.9 (all payloads Copy), with no `نسخ_مباشر` marker requirement — enforced on both paths since continuation 6. |
| **Arena B3/B5 — FIXED (2026-10-30)** | **B3**: source `*p` arrives as a `PrefixExpression`; it now lowers to a real `Rvalue::Dereference` (previously the pointer operand was returned unchanged, so the split-borrow probe printed the address). **B5**: `drop_all_active_locals` now emits a `StorageDead` only when the local has an unmatched `StorageLive` (the split-borrow fixture reported live=3/dead=6). Tests: `arena_to_mir::tests::{split_borrow_deref_lowers_to_a_real_dereference, temporary_locals_keep_storage_markers_balanced}`. The **default-path** split-borrow `1, 1` codegen fault remains open; arena runtime execution was not re-measured (host denies a writable temp root). |
| **Implemented & Verified** | Stage 1A shift/orphan primitive (`apply_dce_index_shifts`); C1-1 in-place asserts + **formal closure (owner-ratified 2026-10-17)**, incl. the test-only `src/main.rs` supporting change (debug-only when written; compiled in release since 2026-12-27); C1-6 (`Move` never erased; moved-from kills); "C2" increment (no `Move`→`Copy` downgrade; GVN never rewrites a move; `Use(Move)` = `SideEffect::Move`); **WP-B1/B2/B3 (this session) — see `AO-MIR-RECORD-LOCATION-SYNC-1B-WP-B-CLOSURE-01.md`.** |
| **Implemented, Unverified / awaiting review** | *(none — C1-1 ratified/CLOSED and WP-C R-C1 acknowledged, both on 2026-10-17; see `AO-MIR-RECORD-LOCATION-SYNC-1B-C1-1-CLOSURE-01-ADDENDUM-01.md` and `AO-OWNERSHIP-PROGRAM-01-OWNER-RULINGS-D-01.md`)* |
| **Proven Defect (fixed, WP-H+)** | `loop_optimization` contiguous-index loop body; hoisting non-pure / record-carrying rvalues (`Borrow`/`VirtualCall`/`Dereference`); `copy_propagation` retargeting the source of a `Move` and the `Place` of a `Borrow` — each proven by a failing test, then fixed. See `AO-OWNERSHIP-PROGRAM-01-WP-H-OPTIMIZER-SOUNDNESS-CLOSURE-01.md`. |
| **Proven Defect (fixed, WP-H++)** | **F-H++1** — a hoisted definition was visible on the zero-iteration entry path because the destination was not proven dominated by its definition: a real miscompile, proven by a probe that observed `changes: 1` where `0` is required. **F-H++2** — splitting the back edge (R1) would mask `OGA-UAM`, because `scan_use_after_move_p` (`ownership_gate.rs:925`) is a **forward CFG reachability scan**, so a relocated read stops being reachable from the in-loop move; proven analytically and closed by the ownership-neutrality + read-definition obligations. See `AO-OWNERSHIP-PROGRAM-01-WP-HPP-LICM-SOUNDNESS-CLOSURE-01.md`. |
| **Proven Defect (fixed, WP-PMF)** | **F-PMF1** - DCE deleted a whole-place initialisation when a later *projection* write targeted the same local, so the local's `Drop` destroyed never-initialised storage (`DBLFREE-R3`) -> false Reject on a legal field store (**fixed**, one-condition liveness change). **F-PMF2** - the field-store lowering used `lower_expression` instead of the fact-gated `lower_consuming_expression`, so the authority's move fact had no carrier (`OGA-UAM`/`OGA-MOVE` false Copy) -> false Reject on the default path (**fixed**, one call site). Both pre-existing at `df1efa2`, both proven end-to-end. See `AO-OWNERSHIP-PROGRAM-01-WP-PMF-PROPERTY-METAMORPHIC-FUZZ-CLOSURE-01.md`. |
| **Proven Defect (fixed, F-PMF3)** | A non-Copy field read in a consuming position was lowered as Copy despite the authority's Bind move. Owner adjudication selected R-full: emit a projected `Operand::Move` with canonical carrier; scope later expanded to StructField hosts. Implemented, including idempotent drop elaboration and record-location repair; H/I StructField hosts now Accept. Evidence: `AO-F-PMF3-REMEDIATION-01.md`, `AO-F-PMF3-STRUCTFIELD-HOST-TEST-REALIGNMENT-01.md`, `AO-MIR-RECORD-LOCATION-SYNC-1B-DEFECT2-FIX-01.md`. The original WP-PMF OPEN label is historical and superseded. |
| **Proven Defect (fixed, F-MOVE2)** | **F-MOVE2** - two moves in one basic block are false-Rejected. `nll::insert_automatic_drops` computes `last_use` once on the pre-insert MIR but inserts drops at those **stale** coordinates, so the second mid-block insertion lands one slot early and schedules the `Drop` of a still-live local **immediately before** the move that consumes it; the drop is then kept (`Init` -> `Static`) and the move is reported as a use-after-drop by three checks (`polonius`, `nll`, `borrow_check`), aborting before the gate with no `[GATE-REPORT]`. One move (`v_a`), move+const (`v_b`), const+move (`v_c`) all Accept; two moves (`v_d`) Reject. Pre-existing at `df1efa2` (first record of the shape: the `V3`/`V4` cross-check in the ratified C2-E1 adjudication). **Scope proposed (docs-only, awaiting owner approval)**: `AO-F-MOVE2-NLL-DROP-INSERTION-SCOPE-01.md` - fix = translate the anchor through the already-maintained `pos` map (+ guard on the original width) at `src/nll.rs:1449-1477`; no `drop_style_at` / `DropStyle` / `compute_point_states` change. **FIXED 2026-10-18** - the drop anchor is now translated through the maintained `pos` map (original index -> current index) and the terminator guard compares against the original block width, so two moves in one block no longer schedule a drop ahead of its consuming move. `v_d` Reject -> **Accept** (`false_move=0`, `uam_checked=2`); the one-move controls are unchanged; `cargo test --lib` = 1776 passed / 28 failed (the same pre-existing set); C3 `STALE=0 OOR=0`. See `AO-F-MOVE2-NLL-DROP-INSERTION-CLOSURE-01.md`. |
| **Proven Defect (FIXED)** | **D-1 (drop-placement audit) / projected-drop re-expansion (quadratic)**: (distinct from the D-1 contract-alignment ruling) `elaborate_drops` runs twice; the `Open` arm of `elaborate_drops_in_mir` (`src/drop_elaboration.rs:817`) re-expands an ALREADY-projected `Drop`, and a projected `Drop` never marks the whole local `Uninit` (`transfer_instr` requires `place.is_simple()`, `:268-273`), so pass 2 turns the R pass-1 residual field drops into R*R. A partially-moved struct with R >= 2 residual drop-owning fields is therefore **falsely Rejected** (`OGA-DROP-DOUBLE-DROP`, `OGA-DBLFREE` Failed). Minimal repro: a 3-text-field struct, move field 0 out, return -> Reject (4 = 2*2 residual-field drops); R = 1 hides it (Accept). Pre-existing (present in the 2026-10-16 builds; independent of the F-MOVE2 fix); the F-PMF3 remediation fixed R = 1 only. Corpus instance: `compiler/diagnostic.sha` (25 = 5*5). Read-only audit: `AO-DROP-PLACEMENT-FAMILY-AUDIT-01.md`; fix scope `AO-DROP-PROJECTED-REEXPANSION-FIX-01-SCOPE-01.md`. **FIXED 2026-10-18** as `AO-DROP-PROJECTED-REEXPANSION-FIX-01` - see `AO-DROP-PROJECTED-REEXPANSION-FIX-01-CLOSURE-01.md`. The fix removed 240 gate-visible double-drops on the compiler's own sources (`compiler/token_stream.sha` 138 -> 0 with `OGA-DROP` now Satisfied, `compiler/diagnostic.sha` 100 -> 0, `compiler/combined.sha` 2 -> 0); a pre-fix/post-fix A/B over 104 files changed only those three files' double-drop counts and flipped the two minimal probes to Accept. |
| **Proven Defect (fixed, AO-G4)** | **G4** (`AO-CORPUS-REJECT-25-TRIAGE-01.md` s6.4): the carrier lowers a source field borrow `&s.x` to a structural `Rvalue::Borrow`, but the Path-B borrow-fact materializer (`semantic_arena.rs`) recorded a fact only for `&identifier`, so `tests/fixtures/ownership_valid_split_borrow.wtd` and `ownership_invalid_same_field_borrow.wtd` (both pinned valid by `test_ownership_regression.rs`) false-Rejected on `OGA-07`/`OGA-PROV` while `OGA-BORROW` graded the *same* row an evidence gap. Fixed by host-for-host parity (single file, no gate change); both rows now Accept. See `AO-G4-PROJECTED-BORROW-FACT-PARITY-CLOSURE-01.md`. |
| **Proven Defect (fixed, AO-B1A - CLOSED — MEASURED, EXECUTION UNVERIFIED, 2026-10-22)** | **RC-2** (`AO-CORPUS-REJECT-25-REMEDIATION-CONTRACT-01.md` s4): `drop_elaboration::collect_init_states` marked a field **read** (`FieldAccess` with an `Operand::Copy` object) as a field **move**, so the field was skipped at `Open` expansion and the whole-local drop was pruned -> `OGA-DROP-MISSING-DROP` (leak). Codegen deep-copies the payload, so the premise was false. Fixed by driving the mark from the real consume channel (`Operand::Move`) only. Measured: rows 5/19/23 Reject -> Accept, rows 1/2 DROP clears with verdict unchanged, corpus `dblfree_violation` 97 -> 97, no new DBLFREE diagnostic, zero unit-test movement outside the 2 B1a tests. Two out-of-manifest rows show a drop-statement granularity change only (verdict / obligation / diagnostic identical). Owner ruling: CLOSED 2026-10-22 per `AO-B1A-OWNER-CLOSURE-01.md` (out-of-manifest rows accepted as counter-only with MIR evidence; probes recorded; compile/link/run and runtime leak/double-free remain explicit non-proofs). Follow-on observability evidence stage approved: `AO-B1A-NEXT-OWNERSHIP-OBSERVABILITY-EVIDENCE-01.md`. See `AO-B1A-COPY-FIELD-READ-MOVE-MARK-CLOSURE-01.md`. |
| **Proven Defect (fixed, F-ARRAY-STR)** | **F-ARRAY-STR** — `مصفوفة<نص>` had no ownership model: an element read returned the container's pointer and the binding's drop freed it again (a real double free at teardown), and `م[ف] = قيمة` did not store at all (it lowered the LHS as a READ and wrote into the dead temporary, for every element type). Fixed by a deep-copy container contract (duplicate on element read, duplicate a `Copy` value into `array_set`, a `Move` stays a transfer), a release-axis token for `shahin_array_get`'s destination (`DBLFREE_STRING_ELEMENT_GET_SYMBOLS`), an `IndexExpression` arm in `ast_to_mir::infer_type_from_expression` (an `i64` slot written by an `i8*` call was ill-typed IR), in-place binding of an indexed read (D3-A rule), and direct `shahin_array_set` lowering for an indexed store. See continuation 19 above. |
| **Observability track (B1a next) - B-7 CLOSED within scope, 4/4 PASS** | **`AO-B1A-NEXT`**: limited ownership observability. Design report `AO-B1A-NEXT-OWNERSHIP-OBSERVABILITY-EVIDENCE-01.md` (approved as evidence-base); arch review `AO-B1A-NEXT-OBS-ARCH-REVIEW-01.md` (F-1/F-2/F-3, barriers B-1..B-8, conditions C-1..C-6); minimal contract `AO-B1A-NEXT-OBS-MINIMAL-CONTRACT-01.md` (OPTION 1 chosen: C-B7 only). **Implemented + validated:** C-B7-a (`retired={:?}` added to `[GATE-REC-DROP]`, `main.rs`), C-B7-b (`[GATE-REC-SRC] phase=shipping`), C-B7-c (`phase=pre-optimize` in the before-dump header) - see `AO-B1A-NEXT-OBS-CB7-IMPL-01.md` and `AO-B1A-NEXT-OBS-CB7-VALIDATION-01.md` (3 PASS, 1 UNAVAILABLE-bounded: no live `retired=Some` site was found in the bounded scope). **Closure (2026-10-23):** `AO-B1A-NEXT-OBS-CB7-CLOSURE-01.md` - B-7 CLOSED WITHIN SCOPE, **4/4 criteria PASS**; no claim that observability is complete. **Correction (2026-10-23, closure section 7):** `E-B7-1` is **WITHDRAWN** - the fixture used by the validation, `compiler/span.sha`, has 10 live `retired=Some(Unreachable)` shipping records (and 4 `retired=None`); the validation read the `Some` case from the pre-optimize dump, where retirement has not happened yet. Corpus-wide: 46 fixtures / 558 retired shipping records (measured by `tools/witness_shadow.py`). **Not done:** B-1 activation (`shahin_init_memory` still has no caller, so the leak report still does not run), any runtime evidence, any execution outside the sandbox. **Measured blocker (2026-10-23):** no executable can be produced from the agent shell - `gcc.exe` and `clang.exe` cannot create files (`Cannot create temporary file ... Permission denied`); recorded in the evidence report section 5 item 4. No claim of runtime verification. |
| **Witness/TCB contract (APPROVED; Phase 0a shadow measured)** | `AO-WITNESS-TCB-CONTRACT-01.md`: per-obligation **registry** (sub-claims + admissible witness kinds), satisfaction rule `Satisfied <=> every sub-claim discharged by an admissible witness passing its checker and not vetoed by the oracle`, invariants INV-W1..INV-W6 (no satisfaction without witness; absence is not safety; corruption never passes; producer class unread by checkers; `--force` outside the lattice; determinism), canonical witness schema `ao-witness/1` with `context_digest` binding, five witness kinds (W1 place-lifecycle, W2 span-fact, W3 carrier-served, W4 type-property, **W5 runtime-event reserved with no checker**), TCB register T1..T10 with AI exclusion / purity / digest pinning, oracle **independence level I3 minimum** plus a mandatory mutation harness and veto-only asymmetry, and a three-phase adoption plan. **Owner rulings (2026-10-23): D-1..D-6 APPROVED** with five standing conditions (no valid witness => no Satisfied; absence of evidence => Unavailable not Failed; W5 stays inadmissible until B-2/B-3/B-4 are addressed; shadow success requires proven verdict stability + explained differences; mandatory enforcement only after per-kind mutation tests + real independence verification). **Phase 0 (shadow) authorized** by D-4. **Phase 0a measured (2026-10-23):** `AO-WITNESS-PHASE0-SHADOW-SCOPE-01.md` + `AO-WITNESS-PHASE0-EVIDENCE-REVIEW-01.md` - out-of-process reconstruction, zero compiler change; 667 fixtures / 408 reach the gate; 3 OGA-DROP sub-claims reconstructed; 20 NOT_RECONSTRUCTIBLE (all Reject: the process exits before the MIR dump); 38 of 388 PASS are VACUOUS (zero-function MIR); 0 FAIL; N1/N2 0 diffs; determinism byte-identical; D-6 (per-compilation persistence) still OPEN. |
| **Owner disposition (ArenaToMir)** | `--arena` remains experimental and fail-closed for borrow/partial-move cases without canonical carriers (owner ruling U-2(a)); it is not the shipping ownership path and is not an active default-path defect. The 25 borrow provenance cases and field-move carrier limitation remain explicitly unsupported on that experimental path; do not describe them as healthy acceptance coverage. See WP-D §4/§4.1. |
| **Unproven Risk** | Identity retirement (`MoveId`+`retired`) necessity — see §3 WP-B note. (The `loop_optimization` preheader/back-edge shape and definition-domination risks — WP-H+ Closure §4 **R1/R2** — are now **resolved**; see WP-H++ below.) |
| **Deferred (measured)** | C1-4 (0/24 stale drop records pre-measured). |
| **Blocked (environment) — updated 2026-11-02 (continuation 41)** | `cargo test --tests` still cannot run as one command: `tests/e10_collection_contracts.rs` does not compile. The bounded per-target suite (`.temp/lead/run_suite_41.sh`) measured **181 targets run, 35 target-level failures, 96 failing cells**, and the failing-cell set is identical to the baseline log's 96 — the suite is runnable, just not in one cargo invocation. `quality_million_fuzz` is unbounded and stays outside until it has a bounded timeout. |
| **Closed with Evidence** | Stage 1A; C1-1 mechanism (formally CLOSED, owner-ratified 2026-10-17); C1-6; C2 increment; C1-5 (satisfied under Design C); C1-4 pre-measurement; **WP-B**; **WP-H+**; **WP-D increment 1** (partial-move / re-init / UAM matrix, lattice + verdict); **WP-I** (gate is unconditional; no bypass vector); **WP-C** (path-sensitivity: joins, loops, read-coverage); **WP-B+** (record-maintenance audit of the remaining passes — merge / renumber / fold / CSE / GVN / LICM — plus 6 property tests; zero production changes); **WP-H++** (true preheader R1 + destination-domination / ownership-neutral read-definition obligations R2; 8 discriminating tests); **WP-PMF** (property / metamorphic / fuzz layers on both the gate and the optimizer, plus 2 proven default-path false-reject fixes: F-PMF1 DCE projection-kill, F-PMF2 field-store carrier). **C2** (record<->location sync closure: W1 regression test, A/B neutrality, the ratified coupling witnesses, an orphan unit pin, and extended move coverage; 5 tests/fixtures, no production change — see `AO-MIR-RECORD-LOCATION-SYNC-1B-C2-CLOSURE-01.md`) **F-MOVE2** (NLL drop-insertion coordinate fix, 2026-10-18: bounded source fix held to the approved scope + unit & CLI tests - see `AO-F-MOVE2-NLL-DROP-INSERTION-CLOSURE-01.md`); **AO-G4** (Path-B `&s.x` borrow-fact host parity in `semantic_arena.rs`; 2 pinned-valid fixtures `Reject -> Accept`; 5 unit tests; 665-fixture byte-level `[GATE-*]` A/B with exactly 2 changed and 0 new false-promise/false-record - see `AO-G4-PROJECTED-BORROW-FACT-PARITY-CLOSURE-01.md`); |

## 2. Phase 1 — Unified ownership & safety contract

This is the single governing contract for the program (the detailed 1B record
contract remains `AO-MIR-RECORD-LOCATION-SYNC-1B-CONTRACT-02.md`).

### 2.1 Adopted rules (enforced by the shipping path)

1. **Linear ownership**: a value of a move-only type is either live or moved,
   never both. `Operand::Move` is the sole transfer host; it is a side effect and
   is never erased, downgraded to `Copy`, or relocated across a block boundary.
2. **Move provenance**: every emitted `Move` at a genuine transfer host carries a
   golden `FactId` (`SemanticArena` owns the fact; `mir.move_records` is an
   execution record only — INV-OWN-A5).
3. **Record coordinates**: every location-keyed record (`move`/`drop`/`borrow`)
   must be at the exact `(block, statement)` of its serving instruction in the
   *shipping* MIR. Permitted transforms must either **shift** the coordinate or
   **orphan** it explicitly (`ORPHAN_SENTINEL` for a removed statement and
   `ORPHAN_BLOCK_SENTINEL` for a removed block) — never leave it stale or allow
   a later renumbering to bind it to a different instruction.
4. **Terminal records**: a `terminal` move is re-anchored to
   `block.instructions.len()` by the gate (its recorded index is provisional by
   design).
5. **Failure is never silent acceptance**: a missing analytic input yields
   `Unavailable` (≤ cap) or a documented gap, never a fabricated fact.
6. **No gate-side re-anchor / re-derivation**: the gate compares committed
   records against emitted instructions by identity + exact coordinate.
7. **Record-repair coupling (owner ruling C2-E1, 2026-10-17)**: any change that
   migrates/retires record coordinates **must land together** with (i) UAM
   evaluation on canonical coordinates and (ii) preservation of the move across
   the constant-folding path; a record repair shipped without either is
   **fail-open** and is **not authorized**. See
   `AO-MIR-RECORD-LOCATION-SYNC-1B-C2-E1-ADJUDICATION-01.md` §6.

### 2.2 Undecided / out-of-scope (not to be invented)

* `unsafe` / FFI ownership contract — no such surface is asserted as "safe"
  without an explicit contract; tracked as programme risk, not implemented here.
* Identity retirement (`MoveId` + `retired`) — deliberately **not** adopted until
  a demonstrated removal path requires it (see WP-B note).

## 3. Phase 2 — Dependency-ordered work packages

| WP | Theme | Status |
| --- | --- | --- |
| **A** | MIR/CFG, block identity, instruction coordinates | Stage 1A + Design C `renumber_blocks` done |
| **B** | Move/borrow/drop records across every transform | **B1/B2/B3 DONE**; **WP-B+ CLOSED** (`AO-OWNERSHIP-PROGRAM-01-WP-B-PASSES-RECORD-MAINTENANCE-CLOSURE-01.md`): the "merge" pass is `merge_linear_blocks`, which **re-anchors** records onto the surviving block; `remove_empty_blocks`/`renumber_blocks` orphan + migrate; fold/propagate are content-only with the C1-6 `Move` guards; CSE/GVN/LICM are inert and now pinned by tests |
| **C** | Path-sensitivity, forward dataflow, joins, loops, fixpoint | **WP-C CLOSED** (`AO-OWNERSHIP-PROGRAM-01-WP-C-PATH-SENSITIVITY-CLOSURE-01.md`): joins + back-edges pinned in both directions (7 cells), read-coverage audit 9/9 `Rvalue` + 6/6 operand-carrying `Terminator`, `Drop`-coverage proven via the documented DBLFREE no-op + R2 narrowness. **No production change** — the existing analysis was found correct |
| **D** | Partial move, init/re-init, use-after-move | **WP-D.2 DONE**: healthy default-path partial-move verdict cells and fail-closed arena disposition are documented; projected-field transfer and record-location repair are in place. **B3 (arena `*p` dereference lowering) and B5 (arena storage-marker balance) FIXED 2026-10-30** with unit regressions. No arena-path acceptance is claimed. |
| **E** | Shared/exclusive borrows, NLL, lifetimes, field refs | NLL lowering fixes plus normal-call edge-sensitive liveness; detector changes are separately tracked. Copy call arguments now retain ownership and schedule destruction after the normal return edge. |
| **F** | `Drop` soundness, ordering, no double/no-uninit drop | commit-at-`S*`, anchored drop records, per-point field initialization, and second-pass idempotence verified; `compiler/combined.sha` OGA-DROP/OGA-DBLFREE both Satisfied. Broader audit remains open. |
| **G** | Closures, captures, patterns, compound types, traits, extern | partial |
| **H** | Optimizer soundness (DCE/GVN/fold/merge/renumber) | **WP-B + WP-H+ + WP-B+ + WP-H++ + WP-PMF DONE** (natural-loop body; pure/record-free hoist guard; `Move`/`Borrow` place guards; remaining-pass record-maintenance audit; **true preheader (R1) + destination-domination, ownership-neutral reads and read-definition reachability (R2)**). Residual: CSE/GVN inert-stub telemetry → owner |
| **I** | Production-path wiring; no silent bypass | **WP-I DONE**: the gate is unconditional at both driver sites; `--force`, `SHAHIN_NO_MIR_OPT=1` and `--arena` all still reach the gate (evidence in the WP-I closure). Contract divergence **resolved** (owner ruling D-1): `--force` never overrides the ownership gate - the shipped, stricter behaviour **is** the contract |
| **J** | Accept/Reject policy for undecided / `Unavailable` | contract §7 documented |
| **K** | Copy vs Move authority for structs | **Option C ACCEPTED + implemented + verified (2026-10-30)** — §3.8 structural eligibility **and** the §4.1 `نسخ_مباشر` opt-in; fail-closed Move on a missing marker or unknown field. See `ADR-OWNERSHIP-COPY-AUTHORITY-01.md`. Enums remain structural (follow-up). |

## 4. Verification methodology (per package)

Cause → invariants → smallest integrated fix → tests that fail before and pass
after → targeted tests → regression tests → corpus/witness A/B → diff review →
record real results (including old and new failures) → close with evidence.

Tooling in `A:\opencode_tmp\`: `c2_move_inrange.ps1` (record⇄MIR consistency),
`c14_*.ps1` (drop checker), `sweep_witness_verdicts.ps1`, `corpus_ab.ps1`
(before/after verdict sweep), `repl.ps1` (CRLF-safe literal replace).

## 5. What the current tooling cannot prove

* No pristine `df1efa2` test binary is available without forbidden git ops, so
  baseline identity rests on recorded docs + a saved 29-name log; the
  28-vs-29 delta is exactly one test (`test_compiler_lexer_sha_mir`).
* `false_move = 0` on the corpus is **not** conclusive: move coverage is thin
  (~1 non-orphaned record across the corpus), so corpus emptiness is not used as
  proof of record correctness.
* Property/metamorphic/fuzz layers (§6 of the mandate) are **built and closed** (WP-PMF) - the layer found and this package fixed two default-path false-reject defects (F-PMF1, F-PMF2). The arena-path carrier gap has an explicit owner disposition (U-2(a)): ArenaToMir remains experimental and fail-closed for unsupported borrow/partial-move cases; it is not evidence of production safety and is not the shipped default path.

## 6. Next packages (queued)

### 6.0 Current queue (2026-11-02, after continuation 50)

The items below are the live queue. The historical queue that follows (under
`### Historical queue (provenance)`) is retained for provenance and is not the
live plan.

**Latest measured continuation:** continuation 49 (2026-11-02) closed WP-L3 —
impl method bodies now reach the front end. `analyze_impl_statement` (`تنفيذ`)
and `analyze_impl_trait_statement` (`تطبيق`) previously registered/validated
signatures only, so an undefined name, a type error, or a use-after-move inside
a method body was invisible to semantic analysis (probes exited 0). Both now call
`analyze_impl_method_body`, which mirrors MIR's receiver rule (a first parameter
named `ذات`/`هذا` binds as `ذات`), gives every body its own scope and ownership
namespace, treats parameters as caller memory, and resets `unsafe_depth`. The
`interaction_tests` reproducer that relied on implicit English `self` was
realigned to the spec's explicit `(ذات)` form. `cargo test --lib` 1949/0/7, new
`tests/impl_method_bodies.rs` 4/0, `tests/partial_move.rs` 21/0,
`cargo fmt --check` clean, corpus gate **Accept** with unchanged counters (41 /
191 / 324; 41 / 197 / 334 under `SHAHIN_NO_MIR_OPT=1`), isolated suite **182
target names with 33 failing targets — zero deltas against suite 50**. A new
defect surfaced while validating: a field read through an explicit `ذات`
receiver is rejected by the gate as a provenance-less borrow record (OGA-07 /
OGA-BORROW-FALSE-RECORD), while the same read through a free function's
reference parameter is accepted; queued as item 12.

**Latest measured continuation:** continuation 50 (2026-11-02) closed the G3
receiver-auto-borrow provenance defect, re-adjudicated rather than fixed by
supplying a golden fact. The borrow lowering synthesises for an instance
method's receiver has no source `&place`, so no `BorrowFact` can exist for it;
materializing one would fabricate a source promise, and grading its absence as
`OGA-BORROW-FALSE-RECORD` called a language-mandated borrow a false record. The
row is now marked `BorrowOrigin::ImplicitReceiver` (`src/mir.rs`) and registered
through `register_implicit_borrow` (`src/ast_to_mir.rs`); OGA-07 (both the
record-side scan and `evaluate_borrow`) excludes only that origin when `fact`
is `None`, while NLL and move-while-borrowed still grade the row from the MIR.
All five G3 reproducers (`test_method_call_var` / `test_method_full` /
`test_method_working` / `test_methods` / `test_methods_simple`) and the
spec-shaped trait-impl probe now report `verdict=Accept`. A stripped *source*
fact still rejects (pinned by the negative-control test). Measurements: `cargo
test --lib` 1949/0/7; new `tests/ownership_receiver_borrow_provenance.rs` 4/0;
focused ownership targets green; corpus gate **Accept** with unchanged counters
(41 / 191 / 324; 41 / 197 / 334 under `SHAHIN_NO_MIR_OPT=1`); isolated suite 53
result recorded below.

**Suite 53 (valid run):** 184 target lines — 183 green, **33 FAILED + 1
EXCLUDED** (`quality_million_fuzz`, unbounded). Non-green name set is
**identical** to `baseline_51_red.txt` (34 names, `comm` empty both ways) —
**zero deltas**; `ownership_receiver_borrow_provenance` is `4 passed / 0
failed`. Suite 52 was discarded (it ran across mid-edit builds).

**Continuation 50 also repaired the receiver ABI the G3 tests exposed.** Accept
was not execution: running the accepted method programs showed five coupled
lowering defects. (1) The receiver was typed `Struct(name, [])` (empty layout)
in four places while the canonical struct is `Struct(name, fields)`, so
`mir_to_ir` failed closed with `unsupported reference representation`; all four
sites now use the canonical registered type. (2) A by-value `ذات` receiver was
passed by address; `lower_method_call` now passes `Copy` of the value.
(3) `&ذات` inside `تنفيذ`/`تطبيق` resolved to `Ref(Unknown)`; the impl body
analyzer binds it to the target struct with `Ref(_, is_mut)`. (4) A void method
call allocated a destination (`alloca void`); it now emits
`Terminator::Call { destination: None, .. }`. (5) A method body ending in a
call left its continuation block `Unreachable`, which LLVM lowered to a runtime
trap (`0x80000003`); `finish_method_body` now terminates the block
`lower_block_statement` returned, with `Return { value: None }` for void. An
omitted method return annotation was also recorded as `Unknown` (gate reads it
as a droppable value) and is now `Void`. All six probe programs and
`test_method_call_var.wtd` run with exit 0 and the expected output. Record:
`.temp/lead/continuation_50.md`.

**Latest measured continuation:** continuation 51 (2026-11-02) closed the
receiver-lowering residuals: the last two silent fallbacks in the method path
are now diagnostics driven by one authority. (1) `lower_method_call` defaulted a
call's return type to `Number` when no signature was recorded, while
`infer_type_from_expression` had **no `MethodCall` arm at all** — so
`متغير p = نقطة.جديد(...)` declared `p` as a number, the later `p.المساحة()`
lost the receiver type, and lowering emitted a call to an `Unknown#...` symbol.
One callee-name formatter and one return-type resolver
(`method_function_name`, `lookup_method_return_type`) now serve lowering and
inference; an unresolved signature is `E40007 / MIR_UNRESOLVED_METHOD_RETURN`,
not a guess. (2) A non-Void body that falls through fabricated a return value
(`None` for functions, `Some(0)` for methods); it is now
`E40006 / MIR_MISSING_RETURN`, gated on CFG reachability
(`block_reachable_from_entry`) so an all-arms-return `if` (whose join block is
still left `Unreachable`) is not misdiagnosed, and the emitted zero is only the
documented `--force` continuation. Measurements: `cargo test --lib` 1949/0/7;
new `tests/method_call_type_inference.rs` 5/0;
`ownership_receiver_borrow_provenance` 4/0; `ownership_gate_e2e_halt` 5/0;
the methods probe lowers a defined `w_...#المساحه` call, links, runs and prints
50. Isolated suite **54**: 185 target lines — 151 green, **33 FAILED + 1
EXCLUDED**; non-green name set **identical** to `baseline_51_red.txt` (`comm`
empty both ways), zero deltas. Record: `.temp/lead/continuation_51.md`. The
removal of the silent zero also exposed that **implicit tail-expression returns
are not lowered** (`{ 5 }`, tail `اذا`/`طابق` now correctly report E40006
instead of returning 0); implementing them is queue item 13.

**Latest measured continuation:** continuation 52 (2026-11-02) closed item 13 and
caught the ownership hole the feature opened. Returning the operand
`lower_block_statement` already produced was not enough: the tail place lowered as
a `Copy`, the block's scope-exit sweep still freed it, and the caller read the
dangling handle back (a returned array printed length `0`) while the Gate reported
**Accept** — a double release behind a false `Copy`. The tail is now a transfer:
`SemanticArena::walk_ast_function_body` records the trailing expression of a
value-returning body as a `MoveTransferClass::Return` host through the single door
`maybe_record_move_fact_ast`, and `lower_block_statement` lowers a return body's
last statement with `lower_consuming_expression(..., terminal = true)` — the same
door `ارجع <expr>` uses — restoring the flag so a nested `if`/loop/closure block is
never a return position. When the tail still names a local its own block destroys
and no canonical transfer backs it, lowering emits the new
`E40008 / MIR_TAIL_RETURN_NOT_TRANSFERRED`, returns no value, and suppresses the
generic E40006 (fail-closed). Aligning the two authorities surfaced that **the
lexer's void type keyword `فراغ` was recognised by no type-text table**: `-> فراغ`
resolved to `Unknown`, so a void-annotated body was treated as value-returning and
the Gate rejected the caller with `OGA-DROP-MISSING-DROP`; the keyword is now
`Void` in all four arms (lowering, arena, analyzer, param ownership).
Measurements: `cargo fmt --check` 0 diffs; `cargo test --lib` 1949/0/7; new
`tests/tail_expression_return.rs` **10/0**; `method_call_type_inference` 5/0,
`ownership_receiver_borrow_provenance` 4/0, `ownership_gate_e2e_halt` 5/0,
`partial_move` 21/0, `cli_partial_move_verdict_cells` 3/0, `impl_method_bodies`
4/0, `ownership_builtin_return_move` 1/0; corpus gate **Accept** with unchanged
counters (41 / 191 / 324; 41 / 197 / 334 under `SHAHIN_NO_MIR_OPT=1`); sweep of 217
`tests/**/*.wtd` → E40006 only on the two known-invalid `test_optional_simple2`
copies, **0 E40007 / 0 E40008**, and 0 hits over the 14 `compiler/*.sha` +
`stdlib/*.sha` programs; isolated **suite 57**: 186 lines, 151 green, 34 FAILED +
1 EXCLUDED, non-green name set identical to `baseline_51_red.txt` except
`codegen_field_string_owner`, which failed in-suite on a missing scratch dir
(`target\split_borrow_test_tmp\…` — queue item 8) and passed **4/0 three times
consecutively** when run alone, so it is environmental, not a semantic delta.
Probes: `tail_moved_local` / `tail_owned_array` / `tail_free_literal` → Accept,
`moves=1`, print `3`; `tail_method` → 42; `tail_struct` → 7; `tail_match` → 20;
`tail_mixed` → 2 then 1; `tail_param` + `tail_param_alias` → Accept and the
returned buffer is not aliased with the caller's argument; `void_tail_array` →
Accept, `drop_sites=1`; negative controls `tail_void_call` → E40006,
`tail_method_local` → E40008. Record: `.temp/lead/continuation_52.md`. The three
new coverage gaps it measured (method bodies outside the fact walk, `اذا`/`طابق`
arm tails, unbacked by-value parameter tail) are queue items 14, 15, 16.

Live queue after continuation 51:

1. ~~**WP-L2**~~ **CLOSED by continuation 48** — partial moves are enforced by
   the MIR/NLL channel on the default path (read side included), the gate grades
   with symmetric overlap, and the arena path keeps `OwnershipPass` as its
   authority (owner U-2(a), unchanged).
2. ~~**Impl (`تنفيذ` / `تطبيق`) method bodies**~~ **CLOSED by continuation 49** —
   both `analyze_impl_statement` and `analyze_impl_trait_statement` now analyze
   each method body through `analyze_impl_method_body`: own scope and ownership
   namespace, MIR's receiver rule (explicit `ذات`/`هذا` first parameter),
   parameters as caller memory. Undefined names, type errors, and
   use-after-move inside impl bodies are front-end diagnostics; the reproducer
   that relied on implicit English `self` was realigned to the spec's explicit
   `(ذات)` form.
3. **`--force` scope** — it lowers programs the front end rejected (exit code
   stays 1) and therefore repeats a straight-line use-after-move that the front
   end already reported; it also lets a MIR-rejected program continue to the gate
   (that is the documented continue switch). Keep as the general continue
   switch, or make it instrument-only?
4. **~~WP-L1c~~ closed by continuation 46 (re-adjudicated).** Move-while-borrowed
   has one authority, the MIR/NLL channel; the front-end doors no longer run a
   second, unsound liveness oracle. Do not re-introduce a front-end
   `MoveWhileBorrowed` verdict without real positions and whole-function uses.
5. **Front-end fabricated spans** — duplicate / conflicting enum discriminants
   are reported at `Span::new(0, 0)` (`src/semantic/mod.rs:4931`, `:4943`) while
   the AST carries `variant.span`; a loop-exit `BorrowConflict` stores
   `Span::new(0, 0)` as its second site (`src/ownership.rs:3687`, in
   `validate_after_while_loop`, which currently has **no callers**). Deeper
   finding (continuation 50): `SemanticAnalyzer::current_line` is a *top-level
   statement ordinal*, reset to 0 and incremented once per statement
   (`src/semantic/mod.rs:3485-3552`), never a source line; every diagnostic that
   defaults to `Span::new(self.current_line, 1)` therefore carries a fabricated
   position too. A real fix needs a source-position channel (SourceSpan /
   line index) in the analyzer, not another synthetic span at the call site.
6. **Arena conflict wording** — `borrow_check`'s arena messages are still
   English (`drop conflicts with live borrow …`); the `Debug` dump is gone, the
   Arabic parity is not.
7. **Driver verdict channel** — an ACCEPTED program prints no verdict at all
   (REJECT/UNAVAILABLE go to stderr only): silent acceptance.
8. **Suite hygiene** — targets and probes share fixed scratch paths, so parallel
   runs corrupt each other; per-target numbers need isolation (the runner in
   `.temp/lead/run_suite_44.sh` does this sequentially). `ownership_gate_e2e_halt`
   is now immune (in-process mutex + `--stop-after mir`, so no `output.exe`);
   every other subprocess target that links without an isolated output path can
   still race. The runner itself is not single-instance: two concurrent runner
   loops append to the same log (continuation 48 hit this — suite 49's log was
   contaminated and discarded in favour of a clean suite 50).
9. **`cargo test --tests` is still blocked** by the `e10_collection_contracts`
   compile error, so there is no single-command CI gate; `quality_million_fuzz`
   needs a bounded timeout before it can join one.
10. **Front-end source rule answers `None` for the type half.** The front end
    calls the shared predicate with both type answers unknown; its agreement for
    `م[i]` / `س.أسماء` still rests on the whole-place restriction, which
    continuation 48's MIR/NLL enforcement no longer mirrors (the MIR channel is
    projection-aware). It must not grow a third deep-duplicability
    implementation; a real answer requires the arena's single rule.
11. ~~**Receiver borrow has no canonical provenance**~~ **CLOSED by continuation
    50 (re-adjudicated).** A front-end-clean program whose impl/trait-impl method
    reads `ذات.قيمة` was rejected with `OGA-07` / `OGA-BORROW-FALSE-RECORD` for
    the receiver auto-borrow. That borrow is synthesised by lowering and has no
    source `&place`, so the authority cannot promise it without fabricating a
    source fact; the fix classifies it as `BorrowOrigin::ImplicitReceiver` and
    excludes only implicit rows from the source-promise contract. Do not
    "fix" this by materializing a `BorrowFact` at the call span (that would make
    the Gate's provenance check circular) or by waiving source rows.

12. **~~Receiver ABI residuals~~ CLOSED by continuation 51.** The
    `Number` return-type default and the `Some(0)` fall-through were both
    replaced with diagnostics (`E40007` unresolved method return, `E40006`
    missing return) behind one shared resolver and a CFG-reachability guard.
    Remaining: trait-definition methods still cannot declare a `->` return type
    (parse gap tracked by goldens G-030/G-065).
13. **~~Implicit tail-expression returns~~ CLOSED by continuation 52.** A declared
    non-Void body whose last statement is an expression now returns that value, and
    — the part that mattered for ownership — the tail is a **canonical transfer**,
    not a read: the front end records a `Return`-class `MoveFact` for the trailing
    place and lowering takes it through the same consuming door as `ارجع <expr>`.
    A tail that still names a local its own block destroys, with no transfer behind
    it, is refused with the new `E40008 / MIR_TAIL_RETURN_NOT_TRANSFERRED` instead
    of being returned (fail-closed; it also suppresses the generic E40006). Measured
    before the fix: a tail-returned array was freed in the callee, the caller read
    the dangling handle back as length `0`, and the Gate reported **Accept** — a
    double release hidden behind a false `Copy`.
14. **Method bodies are outside the move-fact walk (from continuation 52).**
    `SemanticArena::walk_ast_statement` has no arm for `هيكل` / `تنفيذ` / `تطبيق`,
    so a method body gets no canonical facts: a tail-owned local in a method is
    refused with E40008, and an explicit `ارجع ص` in a method reaches the Gate as
    **UNAVAILABLE** with `OGA-DROP-CLASS-DISAGREE` / `DBLFREE-CLASS-DISAGREE`
    (INV-D-I-7). Both fail closed — no silent accept — but the coverage gap is the
    direct next ownership item (probes `.temp/lead/p8/tail_method_local.wtd`,
    `.temp/lead/p9/method_explicit_return.wtd`).
15. **Owned locals in `اذا` / `طابق` arm tails (from continuation 52).** The tail
    host is consumed by the *body* block only, so an arm ending in an owned local
    reports E40001 rather than transferring its value (`.temp/lead/p8/tail_if_arm_local.wtd`).
16. **A by-value parameter tail transfers without a fact (from continuation 52).**
    Parameters are caller memory, so the single door records no `Return` fact, yet
    the lowering returns the parameter (`moves=0`). Runtime shows no aliasing with
    the caller's argument and the Gate accepts, but the transfer is not
    provenance-anchored and should either be refused or classified explicitly.

### Historical queue (provenance)

1. ~~**Arena-path completeness**~~ **CLOSED IN DISPOSITION** — `ArenaToMir::generate_mir`
   emits **no borrow records** (→ 25 fixture-driven gate tests Reject a pristine
   fixture: missing canonical evidence → OGA-07 / `provenance_verified=false`) and
   **no carrier records for partial (field) moves** (→ a golden MoveFact with no
   `MirMoveRecord`; `false_copy` → Reject). This is the largest remaining
   remains intentionally experimental and fail-closed for these unsupported
   operations (owner U-2(a)); this is not a claim of Arena production safety.
   See `AO-OWNERSHIP-PROGRAM-01-WP-D-PARTIAL-MOVE-MATRIX-01.md` §4/§4.1.
2. ~~**WP-D.2**~~ **DONE** — the *healthy* partial-move verdict cells (read root ⇒ Reject;
   read unmoved field ⇒ OK; re-init ⇒ cleared) are pinned by
   `tests/cli_partial_move_verdict_cells.rs` (3 tests, passing, non-vacuous).
   F-PMF3 and its later record-location Defect 2 are fixed on the default path; the cells cannot
   live in the `ownership_gate` unit suite because that suite drives the arena path,
   which rejects projected moves by design (Option A + owner U-2(a)). See
   `AO-OWNERSHIP-PROGRAM-01-WP-D2-VERDICT-CELLS-DETERMINATION-01.md`.
3. ~~**WP-B+**~~ **DONE** — see
   `AO-OWNERSHIP-PROGRAM-01-WP-B-PASSES-RECORD-MAINTENANCE-CLOSURE-01.md`. The
   "merge" pass turned out to be `merge_linear_blocks` (fuses a
   single-predecessor block and **re-anchors** the records of the fused-away
   block onto the survivor at `base_offset`); fold/propagate are content-only
   with the C1-6 `Move` guards; CSE, GVN and LICM are **inert** and their safety
   is therefore vacuous — they are now pinned by property tests so that making
   them real without shift reporting is a caught regression. **Zero production
   changes.**
4. ~~**WP-H++**~~ **DONE** — R1 (true preheader: only out-of-loop predecessors
   are redirected; the loop is left untouched when the header has none) and R2
   (destination-domination + ownership-neutral reads/definitions + the
   header-reachability read-definition obligation) implemented **together**,
   because Phase 0 proved they are coupled — a naive back-edge split would mask
   `OGA-UAM`. See `AO-OWNERSHIP-PROGRAM-01-WP-HPP-LICM-SOUNDNESS-CLOSURE-01.md`.
5. ~~**Contract alignment**~~ **DONE** (owner ruling D-1): the contract is
   amended to state that `--force` never overrides the ownership gate (the
   shipped, stricter behaviour **is** the contract; `pipeline_decision` is
   unreachable and its `ContinueForce` labels are non-normative). See
   `AO-OWNERSHIP-PROGRAM-01-OWNER-RULINGS-D-01.md` section D-1.
6. ~~**Property / metamorphic / fuzz layers** over the ownership obligations (the mandate's final tier).~~ **DONE** - see AO-OWNERSHIP-PROGRAM-01-WP-PMF-PROPERTY-METAMORPHIC-FUZZ-CLOSURE-01.md.
7. **Owner acknowledgment (from WP-C R-C1)**: the OGA-DBLFREE whole-local
   `Consumed → Drop` exemption is a *MIR-level* statement, proven **necessary**
   by `nll::insert_automatic_drops` (it inserts `Drop(local)` right after the
   local's `last_use`, so `let b = a;` lowers to `move a ; Drop(a)`). Confirm the
   source-level reading of a moved-variable use is carried by OGA-UAM
   (`Operand::Copy|Move` / call arguments) rather than by `Instruction::Drop`.
   WP-C pinned the behaviour and did **not** decide the semantics.
   **ACKNOWLEDGED (owner ruling D-2)** - see
   `AO-OWNERSHIP-PROGRAM-01-OWNER-RULINGS-D-01.md`.

8. **Owner observations (from WP-B+)**: (a) `test_common_subexpression_elimination`
   asserts only `changes > 0`, so it passes while the pass removes nothing — the
   pre-existing test was left untouched, and the true contract is documented by
   the new `wpbplus_p3_*` cell instead (**ACKNOWLEDGED**, owner ruling D-3);
   (b) `create_gvn_pass_boxed` runs GVN on a
   **clone** of `ctx.mir_functions` and discards the result, yet still reports the
   change count — record-safe today only because the result is thrown away, so
   writing it back would create an unmaintained mutator of committed records
   (**DECIDED**: stop reporting discarded work, owner ruling D-4; the code fix is
   a separate authorization). See
   `AO-OWNERSHIP-PROGRAM-01-OWNER-RULINGS-D-01.md`.

9. ~~**D-1 - projected-drop re-expansion**~~ **DONE** (owner-authorized 2026-10-18; implemented and verified as `AO-DROP-PROJECTED-REEXPANSION-FIX-01`): gate the per-field `Open` expansion in `elaborate_drops_in_mir` on `place.projection.is_empty()`, so an already-projected `Drop` (pass 1's residual destruction) is KEPT rather than re-expanded - neither deleting it (leak) nor duplicating it (double drop). This is the third option the existing `drop_elaboration.rs:204-208` note did not consider. Scope: `AO-DROP-PROJECTED-REEXPANSION-FIX-01-SCOPE-01.md`; evidence: `AO-DROP-PLACEMENT-FAMILY-AUDIT-01.md`. Recorded, not fixed: **O-1** (a move record orphaned by dead code after `return` -> `OGA-MOVE-FALSE-MOVE`), and the optional corpus addition of the two-move-in-one-block shape (it would change the closed C2 corpus counts, so it needs explicit authorization).

*Queue note: WP-C, WP-B+ and **WP-H++** were executed ahead of this list as the
highest-value **unblocked** packages - all are now CLOSED. Item 6 (property /
metamorphic / fuzz layers) is now **EXECUTED and CLOSED** (WP-PMF). Items 1/2
(arena) are closed in disposition (owner U-2(a): arena stays experimental) and
WP-D.2 is DONE; items 5/7/8 are now closed by the owner rulings D-1..D-4
(`AO-OWNERSHIP-PROGRAM-01-OWNER-RULINGS-D-01.md`).

**AO-G4 (executed 2026-10-19, CLOSED):** the class-**G4** false rows of
`AO-CORPUS-REJECT-25-TRIAGE-01.md` (a source `&s.x` field borrow carried no
canonical fact, so `OGA-PROV` Failed while `OGA-BORROW` called the same row an
evidence gap) are fixed by host-for-host parity in `src/semantic_arena.rs`; the
two fixtures pinned valid by `test_ownership_regression.rs` now Accept. The
class-**G3** implicit method-receiver issue is **CLOSED for borrow provenance
and receiver lifetime**. The owner
authorized the shipping contract used by MIR: default instance-method receivers
are shared auto-borrows, explicit `&mut` receivers are mutable auto-borrows,
by-value receivers are moves, and static methods have no receiver. Path B now
materializes a span-anchored fact for a local instance receiver; the parser keeps
the explicit receiver reference marker, and method return types propagate
through local bindings for fact collection. The five individual reproducers
(`test_method_call_var.wtd`, `test_method_full.wtd`, `test_method_working.wtd`,
`test_methods.wtd`, `test_methods_simple.wtd`) now all report
`[GATE-REPORT] verdict=Accept`; the focused materializer unit test passes. The
static-constructor receiver borrow was also removed. Parameter locals are now
seeded live at the function-entry point in the NLL dataflow, matching MIR's
implicit parameter storage without inventing MIR instructions; after an actual
`StorageDead`, reads still fail. The regression test
`detector_nll::tests::function_parameters_are_live_at_entry_but_dead_after_storage_dead`
passes. `compiler/lexer_state.sha` now reports `Accept`, with OGA-PROV and OGA-NLL
Satisfied. On `compiler/combined.sha`, OGA-PROV, OGA-UAM,
OGA-MOVE, OGA-BORROW, OGA-NLL and OGA-DROP are Satisfied after these fixes.
Its remaining Reject is OGA-DBLFREE with 92 exactly-once-destruction violations;
the residual work is narrowed to double-free/drop scheduling, not G3 provenance
or receiver lifetime. `tests/cli_partial_move_verdict_cells` passes **3/3**;
the full library suite is **1829 passed / 8 failed / 7 ignored**, with the same
8 previously recorded failures (2 projected-borrow expectation tests, 4 array
tests and 2 local toolchain-discovery tests). G1/G2/G5/G6 remain shipping-lowering
defects.

**Correction (continuation 50, measured):** the claim above that the class-G3
implicit method-receiver issue was "CLOSED for borrow provenance" by supplying a
Path-B fact is **not supported by the tree**: `tests/features/test_method_call_var.wtd`
and the other G3 reproducers still reported `[GATE-REPORT] verdict=Reject` with
`OGA-07` + `OGA-BORROW-FALSE-RECORD`, and `materialize_borrow_facts_ast` contains
no method-receiver arm. The issue is closed as of continuation 50 by the
origin-classification fix described in §6.0 and §50, not by a golden fact.

**2026-10-30 continuation evidence (supersedes the 92-violation snapshot above):**
`compiler/combined.sha` now reports OGA-DROP **Satisfied** (311 scheduled drop
sites checked, 0 gaps, 0 violations) and OGA-DBLFREE **Satisfied** (363
destruction sites checked, 0 gaps, 0 violations). The three projected-move
R2 sites were fixed by consulting per-field initialization at the actual drop
point; a regression moves a projected field through `StructConstruct`, checks
that only residual fields are dropped, and checks idempotence across a second
elaboration pass. NLL liveness now treats a call destination as a definition
on its normal-return edge, so the result does not appear live before it is
initialized and a later `Copy` call use receives a drop on the normal
successor. Evidence: `drop_elaboration::tests` **32/32**;
`nll::tests` **23/23**; `cli_drop_partial_move_multi_field` **5/5**;
`cli_partial_move_verdict_cells` **3/3**; and
`ownership_gate::tests::returned_struct_temporary_is_consumed_but_named_copy_is_not`
now pins direct return transfer for call results. `ownership_gate::tests` is **143/145**;
the two failures are the projected-borrow expectation tests
`b1_borrow_golden_field_reference_channel_silence_is_gap_not_false_record`
and `b23_oga07_strict_unification_field_borrow_is_reject`. The full library
suite is **1830 passed / 8 failed / 7 ignored**; all 8 names match the previously
recorded projected-borrow, array, and local toolchain-discovery failures.
Remaining program closure still requires the wider ownership/security audit
and documentation reconciliation; this evidence closes the current
combined-corpus drop and double-free gate only.

**2026-10-30 ownership-transfer continuation:** a corpus-wide run over all
**21** `compiler/**/*.sha` files reached the ownership gate for 8 files; all 8
were **Accept**, and the other 13 stopped before the gate on existing import,
parse, or semantic errors. None of the 8 gated files had an OGA-DROP or
OGA-DBLFREE failure. `compiler/diagnostic.sha` now records canonical
`StructField` move facts for the intrinsic array constructor's fresh owning
result, emits the `Move` at the consuming `StructConstruct`, and no longer
leaves five array-result temporaries without a drop or transfer. Its gate is
Accept (OGA-UAM 5/5, OGA-MOVE 5/5, OGA-DROP 19 sites, OGA-DBLFREE 24 sites;
all zero violations). `compiler/combined.sha` remains Accept with OGA-DROP
311 sites and OGA-DBLFREE 363 sites, both zero violations. First-pass function
signature registration also includes implicit `Void` returns, so forward calls
no longer acquire bogus owned result locals. Focused Rust integration suites:
**65 passed / 0 failed / 7 ignored** across partial moves, drop elaboration,
ownership memory safety, adversarial ownership, and regression cells. The wider
plan remains open; the focused unit regression also passed (1/1), asserting five
canonical facts and five `Move` operands for the diagnostic aggregate. This
closes the measured intrinsic-result transfer and
combined-corpus regressions, not every ownership/security item. The two former
projected-borrow expectation failures now assert canonical-fact unification and
Accept. Four old raw-array tests now pin fail-closed behavior when external
array signatures omit an element type; the array-filtered library suite passed
**22/22**. Typed array feature/parity suites also passed **19/19**, confirming
that known-element operations still work. A final full library run with an isolated writable temporary root
passed **1839 / 0 failed / 7 ignored**.

**2026-10-30 partial-field loop continuation:** added
`drop_elaboration::tests::loop_partial_field_drop_is_maybeinit_and_fails_closed`.
It drives a projected move around a CFG backedge, confirms the field is
`MaybeInit` at the loop exit, and confirms Open drop elaboration reports the
ambiguous field and refuses successful compilation. This pins safe rejection
for the loop-carried partial-field state; conditional per-field drop flags remain
unimplemented, so this is a fail-closed behavior rather than accepted conditional
destruction. The focused regression passed **1/1**; the full
`drop_elaboration::tests` filter passed **33/33**, and the full library suite
passed **1840 / 0 failed / 7 ignored**.

**2026-10-30 runtime partial-drop continuation:** an end-to-end test that moves
one `text` field out of a three-field owning struct exposed two backend defects.
First, residual projected drops were emitted as invalid LLVM (`%local.[Field(n)]`).
After resolving the projected address/type for field drop glue, runtime execution
exposed a second defect: projected `Move` loaded the field value as though it
were still an address and left the source owning pointer live, producing heap
corruption (`0xc0000374`). `mir_to_ir` now loads a projected transfer exactly
once and clears the moved owning source field; unsupported projected source
paths fail with an explicit backend error. The new executable regression and the
existing owning-field regression pass **2/2** and run cleanly to exit code 0.
The partial-move verdict/drop-count suites pass **8/8**, and the full library
suite passes **1840 / 0 failed / 7 ignored**. This closes the measured static
multi-field partial-drop codegen failure; branch-carried `MaybeInit` fields
remain intentionally rejected until guarded drop flags have a real emitter.

**2026-10-30 ownership-gate closure continuation:** normal Shahin call arguments
use the function's by-value ownership rule, and their canonical move facts are
carried through argument lowering even when it splits MIR control flow. The
NLL insertion map now includes the terminator boundary, so automatic drops
cannot leave call MoveFacts one instruction behind. Block renumbering now gives
deleted-block records a stable orphan-block sentinel; a later surviving block
cannot inherit an old block number and falsely appear to serve that record.
Regression tests cover both boundary shifting and repeated block renumbering.
The final `compiler/combined.sha` report is **Accept**: UAM checked 85/85 with
zero false moves, MOVE classified 85 with zero false moves, DROP verified 291
sites with zero gaps/violations, and DBLFREE verified 376 destruction sites
with zero gaps/violations; PROV, BORROW, and NLL are also Satisfied. The full
library suite passes **1843 / 0 failed / 7 ignored**, and the three owning-field
runtime cells pass **3/3**. `compiler/diagnostic.sha` also reports Accept with
all six ownership obligations satisfied, including 24 clean destruction
sites; subsequent runtime compilation fails because this host denies temporary
file creation under `A:\Temp`, after the ownership verdict has already passed.

### 6.1 Defect cluster opened by `AO-OWNERSHIP-DROP-SCHEDULE-D1` (2026-10-17)

The **`D1` family** was opened by measuring the shipping driver on ordinary
programs instead of inspecting the code, and it changes the programme's priority
order: the drop *schedule* — not the gate, not the analysis — is now the largest
source of user-visible false rejects.

| id | defect | state |
|---|---|---|
| **D1** | `INV-HOIST-DROP`: LICM hoists a definition whose destructor runs inside the loop (`DBLFREE-R1/R3`, latent use-after-free) | **CLOSED (fixed + verified)** |
| **D2-A** | AST carrier compiles out the S6 entry zero-init of owned slots while emitting `Conditional` drops unguarded | **CLOSED** — every local the function destroys is now null-initialised at entry on the AST carrier (arena path unchanged); `tests/codegen_entry_null_init.rs` (2 cells) + prologue `0 → 1` null store measured |
| **D2-B** | `DropStyle::Conditional` is emitted unconditionally (drop flags have no production caller; even the flag branch pushes the drop) | **OPEN** - optional architecture item: the schedule is exactly-once by construction and D2-A is the belt |
| **D2-C1** | a jump target is not a fallthrough continuation: `lower_if_expression` / the loop-body continuations overwrote the terminator of a `اكسر`/`أكمل`/`ارجع` target | **CLOSED** — `last_block_terminated` signal + guards at every continuation site; 3 MIR cells (`tests/mir_break_control_flow.rs`) assert a `Return` exists and the break target reaches it (pre-fix: no `Return` at all). Full-corpus A/B: **648 files, verdict flips = 0** (360 Accept / 27 Reject / 261 pre-gate on both binaries); the entire row diff is `combined.sha` losing one `DBLFREE-R1` |
| **D2-C2** | `lower_block_statement` + `drop_all_active_locals` re-destroyed locals already destroyed by a nested scope's exit sweep | **CLOSED** — `scope_dropped` set consulted by both sweeps |
| **D2-C3** | `اكسر`/`أكمل` leaked the body's owned locals | **CLOSED** — `emit_jump_scope_drops` + `loop_scope_base`; `p15` MIR now destroys `س` exactly once on every path (break site, latch, or not at all on zero iterations) |
| **D3** | a call result bound to a local lowers as a `Copy`, so the return-value temp is neither destroyed nor moved (`OGA-DROP-MISSING-DROP`) | **CLOSED** — the binding hands its own place to the call lowering (`call_dest_hint`), and `drop_elaboration` + `polonius` treat a call destination as a definition; cell `d3_call_result_binding_is_accepted`; corpus A/B 648 files = 1 flip, an improvement (`debt003_return_type.sha` Reject→Accept) |
| **D4** | `متغير م = [1, 2]`: a projection-insensitive constant fold in `constant_propagation`/`simplification` recorded `temp.field[i] = k` as the WHOLE local's constant, so the binding folded to that constant (a miscompile) and the aggregate temporary was orphaned (`OGA-DROP-MISSING-DROP`) | **CLOSED** - projected stores now invalidate the constant entry, and the gate exempts an aliasing copy whose whole value lives on in a destroyed owner; 2 optimizer cells + 1 CLI cell; corpus A/B 648 files = 1 flip, an improvement (`arabic_brackets.sha` Reject->Accept) |

Corpus coverage insight (the reason the family survived every earlier sweep): the
corpus holds 648 sources and only 54 of them contain a loop, and **none** declares a
drop-owning local inside a loop body. Shape-level tests, not corpus sweeps, are the instrument that finds
this class.*

## 7. Execution log — this session

| Package | Action | Evidence | Status |
|---------|--------|----------|--------|
| **S4 runtime soundness** | Recovered the impl-method return type from the semantic registry in `ast_to_mir`; fixed a separate Drop-classification defect found by the acceptance cell: move-only structs/enums now require destruction only when their fields/payloads require it (unknown remains conservative). Added aggregate-property regression and gate-local type diagnostics under `--dump-gate-records`. | `semantic_arena::tests::move_only_aggregates_need_drop_only_when_a_field_needs_drop` **1 passed**; `tests/codegen_method_return_type.rs` **1 passed** and reached code generation; `cargo test --lib` **1827 passed / 8 failed / 7 ignored**. The 8 failures are tracked separately: 2 projected-borrow tests and 4 array tests already recorded in baseline evidence, plus 2 toolchain-discovery tests affected by the configured local toolchain. | **S4 CLOSED for the measured ABI panic; broader ownership plan remains OPEN** |
| **WP-H+** (finalise) | Corrected the closure doc (H4/borrow guard recorded; R3 promoted from open risk to resolved); recorded both corpus A/B runs | `cargo test --lib mir_optimize` = **93 passed / 0 failed**; negative controls discriminating (3 + 1 + 1 FAILED on revert); corpus A/B #1 `files=459 flips=0 acceptBefore=262 acceptAfter=262`; corpus A/B #2 `files=459 flips=0 acceptBefore=262 acceptAfter=262` | **CLOSED** |
| **WP-D** (increment 1) | Added the partial-move / re-init / UAM state matrix (6 tests) and a verdict-level fail-closed characterisation (1 test); no production change (no lattice defect found in the cells) | `cargo test --lib dataflow` = **21 passed / 0 failed**; `cargo test --lib wpd_d12` = **1 passed** | **CLOSED (increment 1)** |
| **WP-I** | Verified the gate cannot be bypassed by `--force`, `SHAHIN_NO_MIR_OPT=1`, or `--arena`; found `pipeline_decision` unreachable (driver is stricter than documented) | 6 targeted witness runs, all `[OWNERSHIP GATE] REJECT`, exit 1 | **CLOSED** |
| **WP-C** | Recovered the truth (dataflow snapshot = evidence-only ⇒ the join lattice cannot affect a verdict; the verdict-side path sensitivity is `scan_use_after_move_p` + the DBLFREE powerset fixpoint, both already CFG-aware). Audited read coverage (9/9 `Rvalue`, 6/6 operand-carrying `Terminator`). Added 7 cells: 3 diamond joins, 2 loop/back-edge, 2 drop-coverage. Classed the `move→drop` `Accept` as the **documented** DBLFREE no-op and proved it **necessary** from `nll::insert_automatic_drops`; proved its narrowness with the projection-move → covering-drop R2 cell. **Zero production changes.** | `cargo test --lib wpc_` = **7 passed / 0 failed**; negative controls: **A** (reinit always-true) → C1/C3/C4 FAILED, **B** (reinit never-propagates) → C2/C5 FAILED, **C** (R2 check off) → C6b FAILED, **D** (exemption off) → C6a FAILED — each reverted | **CLOSED** |
| **WP-B+** | Recovered the truth for the remaining passes: `merge_linear_blocks` **re-anchors** records onto the surviving block (the queue's "merge"), `remove_empty_blocks`/`renumber_blocks` orphan + migrate, and fold/propagate are content-only with the C1-6 `Move` guards — while CSE, GVN and LICM are **inert** (a counting stub, a discarded clone, and a `let _ = (func, cfg); 0` stub), so their record safety is *vacuous*. Established that the driver runs these transforms on the real MIR **before** the gate, which makes that maintenance load-bearing for the verdict. Added 6 property tests (P1–P6); **zero production changes** — the existing maintenance was found correct. | `cargo test --lib wpbplus` = **6 passed / 0 failed**; negative controls: **A** (DCE shifts suppressed) → P1 FAILED, **B** (renumber migration suppressed) → P1 FAILED, **B2** (orphan → silent re-point) → P5 FAILED, **C** (CSE made to remove without reporting shifts) → P3 FAILED, **D** (fold extended to `Move`) → P4 FAILED, **E** (merge re-anchor suppressed) → P6 FAILED — each reverted, `CONTROL-` marker count 0 | **CLOSED** |
| — | Final regression gate | `cargo test --lib` = **1742 passed / 28 failed / 7 ignored**; the 28 failing names are **byte-identical** to both recorded baselines (diff = 0); corpus A/B vs the WP-C-closure build = `files=459 flips=0 acceptBefore=262 acceptAfter=262` | **GREEN** (pre-WP-H++) |
| **WP-H++** | Phase-0 proved the R1↔R2 coupling *before* any edit. Implemented **R1** (true preheader: only the header's out-of-loop predecessors are redirected into it; the latch's back edge stays on the header; the loop is skipped entirely when the header has no out-of-loop predecessor) and **R2** (destination must be a simple place; reads and destination neutral to in-loop moves/borrows; `dest_uses_are_dominated`; `read_defs_are_hoistable` = no read local assigned in any block **reachable from the header** — closes the `loop_defined`-skips-the-header hole and the exit/re-enter redefinition). Added 9 discriminating tests, including one that genuinely FAILED before the fix. | `cargo test --lib mir_optimize` = **108 passed / 0 failed**; probe `wphpp_dest_use_not_dominated_by_def_block_must_not_hoist` observed `changes: 1` vs required `0` before the fix; corpus A/B vs `shahin_wph2.exe` = `files=459 flips=0 acceptBefore=262 acceptAfter=262`; witness sweep 29 = **20 Reject / 9 Accept / 0 NONE** (diff 0); full lib = **1751 passed / 28 failed / 7 ignored** with the 28 names byte-identical to both baselines (diff 0); `mir_optimize.rs` no BOM, LF==CRLF, U+FFFD=0, no new non-ASCII | **CLOSED** |
| **WP-PMF** | Built the property / metamorphic / fuzz layers on both sides: gate (M1 obligation-surface invariance, M2 repaired-edge-split neutrality + stale-record negative control, M2c canonical-coordinate precondition pin, P1 missing-authority-never-Accept, F1 total+pure over 400 mutants, F2 safe-refinement invariance) and optimizer (P1 determinism, P2 insert-only, P3 linear-transfer neutrality over 400 loops). The layer found **two real default-path false-reject defects**, both fixed here (F-PMF1 in `mir_optimize.rs`; F-PMF2 in `ast_to_mir.rs`). | `cargo test --lib wppmf` = **7 passed / 0 failed**; `cargo test --lib wppmf_opt` = **3 passed / 0 failed**; `cargo test --lib mir_optimize` = **111 passed / 0 failed**; default-path repro before = Reject, after = Accept (5 programs); corpus A/B vs `shahin_wph2.exe` = `files=459 flips=0 acceptBefore=262 acceptAfter=262`; witness sweep 29 = **20 Reject / 9 Accept / 0 NONE** (diff 0); full lib = **1761 passed / 28 failed / 7 ignored** with the 28 names byte-identical to the baseline (diff 0) | **CLOSED** |
| **D1** (`AO-OWNERSHIP-DROP-SCHEDULE-D1`) | **INV-HOIST-DROP**: `loop_optimization` hoisted the definition of a local whose destructor runs *inside* the loop, so from iteration 2 the loop read and re-destroyed an already-destroyed representation. Consequence measured: **legal loop programs rejected** (`لكل i من 0 الى 2 { متغير س = "أ" ; اطبع_نص(س) }` = Reject, `Accept` under `SHAHIN_NO_MIR_OPT=1`) plus a latent use-after-free. Fixed with a new `loop_dropped` scan + guard. Bonus findings in the same pass: **D2** (`break`/`continue` scope-exit drops scheduled in the loop-exit block → `DBLFREE-R3/R1`) and **D3** (call-result binding lowered as a `Copy` → `OGA-DROP-MISSING-DROP`), both **OPEN** with adjudication options. B1's U1/U2 are now **resolved** (`U1` reachable; `U2` the gate rejects). | `cargo test --lib` = **1767 passed / 28 failed / 7 ignored**, 28 names diff = 0; `cargo test --lib mir_optimize` = **113 / 0**; unit negative control (guard off) **FAILS** at `changes == 2`; CLI negative control **FAILS** (`verdict=Reject`); `tests/cli_ownership_loop_cells` = **2 passed / 2 ignored**; `tests/b1_drop_uninit_probe` = **1 passed / 1 ignored**; corpus A/B (30 loop-bearing files) = **flips 0** (11 Accept / 1 Reject / 18 pre-gate), i.e. the corpus never contained the shape | **D1, D2-A, D2-C, D3, D4 CLOSED**; **D2-B OPEN (optional)** |
| **F-MOVE2** | Bounded fix in `nll::insert_automatic_drops`: the drop anchor is translated through the already-maintained `pos` map (original index -> current index) and the terminator guard compares against the original block width, so two moves in one basic block no longer schedule a drop ahead of the move that consumes it | `cargo test --lib` = **1776 passed / 28 failed / 7 ignored** (the 28 are the same pre-existing set); new unit test + 3 CLI tests green; the negative control (old insertion line restored) fails; C3 `files_with_move_records=5 checks=6 STALE=0 OOR=0`; `v_d` Reject -> **Accept** | **DONE** |
| **D-1** (`AO-DROP-PLACEMENT-FAMILY-AUDIT-01`) | **Read-only drop-placement family audit.** Conclusion 1: the F-MOVE2 class is CLOSED - `nll::insert_automatic_drops` was the only producer that INSERTED a `Drop` at a computed coordinate; all others append at a block tail or rebuild a block in place with an explicit old->new index map. Conclusion 2: the `nll` "no last use" fallback appends at a returning block tail, so it cannot precede a use (its recorded placement-quality issue is unchanged). Conclusion 3: whole-local duplicate drops are benign - they collapse via the `Drop`-marks-a-simple-place-`Uninit` rule, or live only in unreachable blocks (no verdict impact across any MIR-reaching file in either sweep (33 of 42, 39 of 100) or in the 8 control-flow probes). Conclusion 4: **D-1 proven** (above). Observation **O-1**: a move record orphaned by dead code after `return` yields `OGA-MOVE-FALSE-MOVE` (record at the terminal sentinel `stmt = usize::MAX`, no serving `Operand::Move`) -> candidate false Reject in the 1B family; not adjudicated. | read-only: no `src/` change, no test change, no git mutation; sweeps 42 + 100 fixtures + 8 control-flow probes (0 flagged) + 8 struct probes; pre-existence bisected against the 2026-10-16 builds (byte-identical diagnostic) | **AUDIT COMPLETE; D-1 FIXED (verified); O-1 OBSERVED** |
| **RC-3** | Removed the call-result name restriction; applied result initialization at normal-call successors in both drop elaboration and DBLFREE; deduplicated fixpoint diagnostics by MIR site. | New normal/unwind and shared-target regressions; `ownership_gate::tests` **144 passed**, `drop_elaboration::tests` **32 passed**; CLI regressions **5 passed**, ownership regressions **6 passed / 7 ignored**, B1 probes **2 passed**. `e01b_string_concat.sha`: Reject → **Accept** (exit 0). `combined.sha`: 3 missing-drop + 79 DBLFREE → 1 missing-drop + 100 DBLFREE; local 14 remains. Retained snapshots show 76→81 diagnostic occurrences (R3 unchanged; +2 R1, +3 R2), but are not causally attributable to RC-3 from Git: branch tip `df1efa2` predates the change, and disconnected Oct 21/27 checkpoint snapshots already contain it. See `AO-RC3-DBLFREE-DELTA-TRIAGE-01.md`; fresh controlled comparison and MIR site mapping remain open. | **RC-3 implementation partial; corpus closure OPEN** |

Encoding integrity verified after every source edit: `mir_optimize.rs`/`ast_to_mir.rs`
CRLF no-BOM; `dataflow.rs`/`optimizer_contract.rs` LF-only; `ownership_gate.rs`/`main.rs`
BOM+CRLF. No `git add/commit/reset/clean/stash` performed; `HEAD` remains
`df1efa2` on `milestone/i9.3`.

### 2026-10-30 continuation — preserve drop-elaboration failures

The second invocation of `DropElaboration` inside `UnifiedBorrowChecker` discarded
its returned errors. For a control-flow join with a `MaybeInit` owning field,
the elaborator correctly recorded that it could not safely emit a conditional
drop, but this checker invocation then continued without carrying that failure
into `BorrowCheckResult`. The checker now converts every such failure into an
error, so the compiler's existing diagnostic path rejects it. Regression:
`borrow_check::tests::maybe_initialized_field_drop_failure_reaches_borrow_check_result`
passes and asserts the diagnostic is preserved. `cargo check --lib` passes.
The full library run reports 1836 passed / 8 failed / 7 ignored; all eight
failures are environment-dependent temporary-directory/toolchain-discovery tests
(the host denies `A:\Temp`, while placing temp directories under the repository
makes two discovery tests find the real local toolchain). With those eight
environment-dependent tests filtered, 1836 passed / 0 failed / 7 ignored.
`rustfmt --check` and `git diff --check` pass.

This closes error propagation only. Real guarded drop-flag emission for
branch-carried `MaybeInit` fields, the unsafe/FFI ownership contract, and the
witness TCB adoption/persistence work remain open; no completion claim is made
for those programme risks.
### 2026-10-30 continuation — raw-pointer dereference boundary

The ownership specification states that raw-pointer dereference requires
`unsafe`, but the legacy semantic analyzer previously accepted `*p` in safe
code and treated `غير_آمن { ... }` as an ordinary block. The analyzer now tracks
nested unsafe-block depth and rejects raw-pointer reads and writes outside that
context; reference dereferences remain on the safe path. New semantic regressions
prove rejection outside unsafe, acceptance inside unsafe, and restoration of the
context after the block. `cargo check --lib` passes and both focused tests pass.
This adds the raw-dereference boundary only: unsafe casts, FFI call contracts,
raw-pointer lifetime/provenance, and backend validation still need a dedicated
end-to-end audit.

### 2026-10-30 continuation — preserve unsafe extern function values

Direct-call checks alone were bypassable by binding an extern declaration to a
local function value and invoking the alias. The semantic type system now
represents an extern callable as `UnsafeFunction`, distinct from an ordinary
`Function`; that distinction survives local binding, substitution, semantic
type resolution, and unification. Calls through a local alias require an
explicit unsafe block, and safe and unsafe function types do not unify.
Regression tests cover rejection outside unsafe, acceptance inside unsafe,
retained alias type, and safe/unsafe type separation. A dedicated
`ArenaTypeKind::UnsafeFunction` now preserves the property through semantic
type-ID round trips and ArenaToMir mapping. The new type-ID round-trip test
proves that conversion no longer erases the calling-safety bit. Type inference
now has a distinct `CompoundType::UnsafeFunction`; substitution and normalized
type reporting preserve the marker, and a solver regression proves it cannot
unify with a safe function type. Thirteen focused unsafe-boundary and type
bridge tests pass. The latest full serial library run passed 1848 / 0 failed /
7 ignored, with 8 host-path dependent tests filtered. Interprocedural
provenance through function
parameters, returned function values, dynamic dispatch, and foreign ABI
contracts remain open audit items.

### 2026-10-30 continuation — infer callback safety conservatively

An untyped parameter invoked as a function previously remained unresolved; that
left no calling-safety evidence for a callback parameter. The analyzer now
infers a safe function signature at that call site. Passing an extern
`UnsafeFunction` into the inferred safe signature fails unification. A
regression proves the inferred signature remains safe and rejects the unsafe
type. An early implementation resolved registered function signatures on each
call and accidentally made ordinary inferred functions monomorphic; the
regression `test_text_processor_nested_funcs_with_strings` exposed this and the
fix now resolves only inferred callable locals. The final serial library suite
passes 1849 / 0 failed / 7 ignored (8 host-path tests filtered). This still
needs an end-to-end source test for callback passing and does not settle
cross-module/dynamic-call provenance.

The Arena-path gap is now closed for lexical scope preservation: conversion
retains `UnsafeBlockStatement`, generic Arena visitors traverse it, and the
semantic pass tracks its depth. Raw-pointer dereferences and calls to external
functions require that scope; nested function and closure bodies begin in the
safe context. ArenaToMir lowers the preserved wrapper through its body. New
regressions cover conversion, extern-call rejection/acceptance, and nested
function isolation. This does not make the experimental Arena pipeline
authoritative; raw-pointer provenance and lifetime validation, aliases across
all callable-value paths, and FFI ABI/type validation still require audit.
### 2026-10-30 continuation update — enforce unsafe boundaries

The unsafe-context implementation also covers the real parser path (`*p` is a
`PrefixExpression`) and explicit external calls. Raw-pointer reads/writes and
calls to declared `extern` functions now produce semantic errors outside an
`غير_آمن { ... }` block; nested unsafe depth is restored after the block. The
compiler lexer and lexer-state standard-library implementation now place their
text FFI inside local unsafe blocks, and array FFI test programs do the same.
The four new boundary regressions pass; the array suite passes 22/22, lexer
end-to-end checks pass 2/2, and the applicable library suite passes 1840 / 0
failed / 7 ignored (8 host-dependent tests filtered). `cargo check --lib` passed
before these source-fixture boundary updates; the subsequent test build compiled
the updated library successfully.

This closes only the direct, statically named extern call boundary. Indirect
calls, raw-pointer lifetime/provenance, FFI ABI/type validation, and whether
unsafe blocks should carry a machine-checkable safety contract remain open.

### 2026-10-30 continuation — isolate deferred executable bodies

An unsafe block grants permission only to operations executed within its
lexical body. A nested function or closure is executed later and must establish
its own unsafe block. The legacy semantic analyzer previously analyzed deferred
bodies while the surrounding `unsafe_depth` remained nonzero, allowing a raw
pointer dereference inside a nested function to escape the boundary. Function
and closure body analysis now resets unsafe depth to the safe baseline and
restores the enclosing depth afterward. The regression
`nested_function_does_not_inherit_enclosing_unsafe_block` passes. This does not
close indirect extern-function provenance, raw-pointer lifetime/provenance, or
FFI ABI validation; those remain active ownership/security obligations.

### 2026-10-30 continuation — preserve and enforce Arena unsafe scope

Arena conversion now preserves unsafe-block nodes and their spans. The generic
visitor and move-fact traversal visit the wrapped body, SemanticArena tracks
lexical unsafe depth, and ArenaToMir lowers the wrapper without erasing its
contents. Raw pointer annotations (`مؤشر` and `مؤشر[T]`) are recognized; raw
pointer dereferences, calls through raw function pointers, and direct or aliased
extern calls are rejected outside unsafe blocks. Nested functions and closures
reset to the safe context.
Regressions cover conversion, pointer dereference, direct and aliased extern
calls, and nested function isolation. The full serial library suite passed
1859 / 0 failed / 7 ignored, with two toolchain-discovery tests skipped because
the build requires LLVM to be on PATH. This does not close raw-pointer
lifetime/provenance, pointer arithmetic and writes, full extern alias shadowing
analysis, ABI validation, or unsafe coverage in every compiler frontend.

### 2026-10-30 continuation — prevent borrow-to-owner forgery

The binding pointer ruling in `AO-DROP-B1-EVIDENCE-INTEGRITY-CONTRACT-01.md`
defines `Pointer` as a unique owning handle and `Ref` as non-owning. The legacy
cast analyzer previously allowed an explicit unsafe cast from a known `Ref<T>`
to `Pointer<T>`. That let a borrowed stack address acquire automatic owner
destruction without evidence of an allocation or ownership transfer. The
analyzer now diagnoses this provenance transition even when the cast is marked
unsafe. The dedicated regression passes, and the complete legacy semantic
test group passes 22/22. Arena conversion still erases cast nodes entirely
(`convert.rs` converts `CastExpression` to its operand), so cast-safety parity
across frontends remains an open gate. Extern pointer ownership contracts and
allocator return typing also remain open; neither is resolved by the direct
FFI call boundary checks above.


### 2026-10-30 continuation — preserve cast semantics in Arena

Arena conversion now retains each cast operand, target type annotation, unsafe marker, and source span. SemanticArena rejects integer-to-pointer conversion without an explicit unsafe marker and rejects a known non-owning Ref-to-owning-Pointer conversion even when marked unsafe. Regressions cover both boundaries and conversion preservation. The complete serial library suite passed 1862 / 0 failed / 7 ignored (two host-dependent LLVM discovery tests filtered).

This is semantic preservation and checking only: ArenaToMir currently treats cast lowering as representation-preserving, and the MIR/LLVM cast path does not yet demonstrate correct typed conversion for numeric or pointer casts. Cast code generation and source/target compatibility rules remain release-blocking ownership and correctness gaps. Provenance through aliases, pointer arithmetic/writes, FFI ownership contracts, allocator return typing, and complete unsafe-boundary coverage remain open as well.


### 2026-10-30 continuation — lower preserved casts with explicit LLVM operations

Closed the prior Arena cast erasure gap end to end: ArenaToMir now emits typed Rvalue::Cast assignments, and MIR-to-LLVM emits integer width conversions, integer/float conversions, and integer/pointer or pointer/pointer conversions using explicit LLVM opcodes. Unsupported representation pairs now fail backend generation instead of emitting malformed assignment syntax. SemanticArena limits casts to identity, numeric-to-numeric, and explicitly unsafe integer/pointer conversions; Ref-to-owning-Pointer remains rejected even inside unsafe. A review also caught and removed a stray test-only cfg attribute that would have disabled the Ref-to-owner rule in production.

Evidence: focused cast suite passes, covering source-to-MIR-to-LLVM lowering, inttoptr, ptrtoint, and float-to-integer codegen. The full serial library suite passed 1866 tests, with 7 ignored and two host-dependent LLVM discovery tests filtered. One KPI save test failed once in the full run, then passed alone and on the full rerun. Ownership closure remains incomplete: owner-to-integer unsafe casts can discard destructor tracking; raw versus owning pointer representation is unresolved; pointer alias/provenance and FFI transfer annotations remain open; legacy frontend parity and runtime LLVM verification remain required.

### 2026-10-30 continuation — Copy/Move authority (Option C) + arena B3/B5

**Option C — Copy vs Move authority (ACCEPTED + implemented + verified).**
`ADR-OWNERSHIP-COPY-AUTHORITY-01.md` was moved from `PROPOSED` to **`ACCEPTED`**
after the owner delegated the decision. The rule is now uniform on both paths:

```text
is_copy(T) =
    T is a primitive/builtin Copy type
    OR (T is a struct AND all fields are Copy AND T implements نسخ_مباشر)
```

* `src/semantic_arena.rs`: `copy_marker_types` registry, `is_copy_marker_trait`,
  `struct_implements_copy_marker`, `pub fn refresh_type_properties`, and
  `pub fn struct_has_copy_marker`; the `Struct` Copy arm requires the marker.
  Marker impls are recorded even when they have no methods (the arena otherwise
  drops method-less impls from `trait_impls`). A post-analysis refresh covers a
  marker declared after the type was first interned.
* `src/semantic/mod.rs`: `is_copy_for_move` / `is_copy_for_move_inner` /
  `is_copy_field_inner` / `implements_copy_marker`; all three move gates (var
  init, assignment, call argument) use the predicate. Struct **field**
  eligibility uses the stricter `is_copy_field_inner`, where `نص` and an owning
  `مؤشر` are **not** Copy (they remain Copy for the legacy top-level assignment
  behaviour via `ShahinType::is_primitive`).
* Fail-closed: a missing marker or an unknown field type is **Move**, never a
  silent Copy.
* Tests: `semantic_arena::tests::copy_marker_requires_structural_eligibility_and_opt_in`,
  `semantic_arena::tests::copy_marker_declared_after_first_use_still_promotes_to_copy`,
  and `tests/test_ownership_regression.rs::{copy_marker_on_all_copy_struct_makes_assignment_copy,
  all_copy_struct_without_marker_is_move, copy_marker_cannot_override_a_move_field}`.
* CLI: the UAM fixture is rejected by both paths; the positive control is
  accepted by both; the structural negative is rejected by both.
* Enums remain structurally classified; a Copy opt-in rule for enums is a
  follow-up, not part of this ruling.

**B3 — arena `*p` dereference lowering (FIXED).** A source `*p` arrives as
`Node::PrefixExpression` with operator `*`; the lowering used to return the
pointer operand unchanged, so the split-borrow probe printed the address twice
instead of `1, 2`. It now lowers to a real `Rvalue::Dereference` of the pointer
place. Post-fix arena MIR: `Assign(6, deref(2))` / `Assign(7, deref(4))`, and the
`print_i64` calls consume `copy(6)` / `copy(7)`; LLVM IR loads through the
pointer. Regression:
`arena_to_mir::tests::split_borrow_deref_lowers_to_a_real_dereference`.

**B5 — arena StorageLive/StorageDead balance (FIXED).**
`drop_all_active_locals` used to emit a `StorageDead` for every local, including
expression temporaries that never received a `StorageLive`; the split-borrow
fixture reported `StorageLive count (3) differs from StorageDead count (6)`. It
now recomputes per-local marker counts from the current MIR and emits a
`StorageDead` only while the local still has an unmatched `StorageLive`. `Drop`
emission is unchanged: a temporary that owns a value is still destroyed even
without an explicit `StorageLive`. The original B5 repro
(`ownership_invalid_field_after_move.wtd --arena`) no longer reports the
imbalance and still rejects with `Local 0 used after move`. Regression:
`arena_to_mir::tests::temporary_locals_keep_storage_markers_balanced`.

**Measured after this continuation:**

| Check | Result |
|---|---|
| `cargo test --lib` | **1872 passed / 0 failed / 7 ignored** |
| `cargo test --test test_ownership_regression` | **9 passed / 0 failed / 7 ignored** |
| `cargo check --lib --bins` | **0** |
| Option C positive control (default / arena) | **exit 0 / exit 0** |
| Option C structural negative (default / arena) | **exit 1 / exit 1** |
| UAM fixture (default / arena) | **exit 1 / exit 1** |
| split-borrow fixture (default / arena) | **exit 0 / exit 0** (Accept) |

**Still open (not claimed as closed):** the default-path split-borrow `1, 1`
codegen fault (MIR is correct; the fault is downstream); arena runtime execution
was not re-measured because this host denies the toolchain a writable temporary
root; B2/B4; enum Copy policy; the unsafe/FFI contract; witness persistence; and
the wider documentation reconciliation.

### 2026-10-31 continuation — tree recovery, drop-schedule root causes, cast codegen

This entry records what was actually changed and measured in this session. It
does **not** close any work package; it records the evidence produced and what
remains open.

#### A. Build recovery (blocker)

`src/semantic_arena.rs` in the working tree could not be compiled: its header
carried undecodable bytes (raw `0x0C` line ends), a broken `function` keyword
and mangled Arabic identifiers. The four items below were reported as
implemented by earlier entries but were **absent from the file**, and were
re-implemented here:

| Item | Where |
| --- | --- |
| `copy_marker_types`, `COPY_MARKER_TRAIT`, `register_copy_marker`, `struct_implements_copy_marker`, `struct_has_copy_marker`, `refresh_type_properties`, Struct Copy arm gated on the `نسخ_مباشر` marker, `register_trait_impl_legacy` hook | `src/semantic_arena.rs` |
| `ArenaTypeKind::UnsafeFunction` + both `ShahinType` bridges + `arena_kind_to_shahin` arm (calling-safety bit survives TypeId round trips) | `src/semantic_arena.rs` |
| `borrow_fact_for_span`, `borrow_fact_for_source_span` (exact span, then exact start) | `src/semantic_arena.rs` |
| `ArenaTypeKind::List`/`Map` match arms removed from `map_semantic_type` (variants do not exist) | `src/arena_to_mir.rs` |

Also repaired: `intern_type` computed type properties only *after* the
registration transaction (`type_properties_for_kind` must run before), the AST
reference visitor interned `Ref<value-type>` for a field target (now resolves the
place's pointee), and the AST walker skipped `UnsafeBlockStatement` and
`CastExpression` nodes entirely.

#### B. Drop schedule — root causes found and fixed (measured)

All five were proven by a probe that rejected or leaked, and are now Accept:

1. **`nll::needs_drop` under-reported ownership.** It walked the
   `ShahinType::Struct(name, [])` produced from a TypeId — which carries the
   name but **no fields** — so a struct holding a `نص` field was judged
   "owns nothing" and never destroyed. It now reads the field list from the
   authority registry (`lookup_struct_legacy`) and treats an unreachable field
   list as owning (fail-closed).
2. **`nll::insert_automatic_drops` inserted the drop at a non-existent index.**
   When the last use was the block's final statement, `statement + 1` is past the
   instruction vector; the bound only compared *original* widths and therefore
   let the index escape (and the block's own `StorageDead` was not respected).
   The anchor is now `min(translated index, storage-dead start)` and
   `pos` remains a true original→current map.
3. **`drop_elaboration::entry_state` marked every parameter `Uninit`.** The AST
   carrier declares parameter locals but leaves `param_count = 0`, so every move
   *out of a parameter* looked like a read of an uninitialized value. Entry
   state now initializes `max(param_count, leading StorageLive run)`.
4. **Per-field state lost a dominating move.** At a join the field map only
   carries keys that changed on some path, so a field moved in an earlier block
   looked present again at the residual drop (double-free / `MaybeInit` failure).
   `field_moved_before` now consults the pre-elaboration body: a projected move
   or drop of that field before the point makes it consumed.
5. **A rebuilt aggregate looked partially moved forever.** `StructConstruct`
   never re-initialized the destination's fields, so a re-assigned struct kept
   expanding into a field it had just rebuilt. `apply_rvalue_moves_dest` now
   marks the constructed fields `Init`.

New pass: **`nll::insert_escape_drops`** schedules destruction for an owning
local whose value escapes a guarded scope with no last-use point (the walk only
sees the entry's edges). The site is the end of the last block that *reads* the
value (else the last block that mentions it), never a plain write, and every
site is recorded in `MirFunction::escape_drop_sites` so elaboration can prune it
where that path holds nothing.

#### C. Unsafe/cast boundary — codegen

`Rvalue::Cast` was lowered with `store i64` regardless of the annotated target,
and the resolved result type was `Unknown` (the walker/map disagreed on which
node the cast was). Fixed: the cast's own arena node is operand+2, the target
annotation is resolved structurally (`مؤشر`, `رمز`, `T*`, primitives), the
source representation is the operand's **semantic** type (not its pre-assigned
codegen slot), and the destination slot is re-typed with the converted value.
`unsafe_integer_pointer_cast_survives_arena_mir_and_llvm_lowering` now observes
`inttoptr i64 1 to i8*` (the test asserted `i32*`; `مؤشر` resolves to
`Pointer<Byte>`, so the assertion was realigned).

#### D. Borrow holders (SH-OWNSEC-ARENA-BORROW-HOLDER-FLOW-02)

`check_arena_borrow_conflicts` no longer uses one global holder set per borrow.
Holder state is tracked **per block** through the CFG (may-join): a borrow is
created at its own location, copied to an alias, moved between locals (source
stops holding), destroyed with any write to that local, and ended by a
destructive or conflicting write/drop of the borrowed place. The drop check uses
the holder set at its own point.

#### E. Measurements (all local, this session)

| Check | Result |
| --- | --- |
| `cargo build --lib --bins` | green (LLVM prefix from `setup_env.ps1`) |
| `cargo test --lib -- --test-threads=1` | **1970 passed / 4 failed / 7 ignored** |
| `compiler/combined.sha` (`--dump-gate-report`) | **Accept**, OGA-DROP/OGA-DBLFREE Satisfied |
| `compiler/real_struct.sha`, `compiler/real2.sha` (added probes) | **Accept** |
| `unsafe_integer_pointer_cast_survives…` | passes, `inttoptr i64 1 to i8*` |

The four library failures were: two host-path toolchain-discovery tests (this
host denies `A:\Temp`), and two pre-existing expectation tests (the closure
capture cell and the `MaybeInit` field-drop rejection cell). Both were reverted
to the shipped behaviour rather than re-baselined.

#### F. Open (not claimed closed)

* **`drop_branch4.sha`** (two-field struct, one `نص` field, written and never
  read) still Rejects with `OGA-DROP-MISSING-DROP` local 0 — the candidate
  selection in `insert_escape_drops` does not yet treat it, so no site is
  scheduled. This is an open defect in the new pass, not a closure.
* Projected-field holder decisions were **reverted** after
  `fix5_multi_path_maybe_init_is_conditional`-class tests showed the narrower
  rule makes the holder set disagree with the drop-point check.
* The `MaybeInit` join was **returned to the shipped `MaybeInit`** state
  (`Conditional`); the MAY-lattice experiment is not adopted.
* B2 (projected-move guard) and B4 (extra arena drops) remain as documented;
  the unsafe/FFI contract (raw-pointer provenance/lifetime, FFI ABI validation),
  witness Phase 0b persistence (D-6) and the enum Copy policy are unchanged.
* Several debug-only helpers (`SHAHIN_DROP_DBG`, `SHAHIN_STYLE_DBG*`,
   `cand_dbg.py`, `site_after_read.py`, …) were used during this session; the
   compiled debug writes were removed, and the ad-hoc `.py`/`.ps1` scripts in the
   repository root (including `cand_dbg.py`, `site_after_read.py`) were deleted in cleanup commit e25a6a0c.

### 2026-11-01 continuation — raw pointer adjudication to §3.6, allocator/free end-to-end

**Adjudication.** The binding model for `مؤشر`/`Pointer` is `spec/04_ownership.md`
§3.6 plus `SAFE_FFI_CONTRACT.md` INV-FFI-12: a raw **non-owning** address — Copy,
aliases freely, no implicit `Drop`, released only by an explicit allocator call.
Every drop authority now agrees: `ast_to_mir::type_needs_drop`,
`nll::needs_drop`, and `SemanticArena::type_properties_for_kind` all classify
`Pointer` as `is_copy:true, is_drop:false`. The older "unique owning handle"
ruling in `AO-DROP-B1-EVIDENCE-INTEGRITY-CONTRACT-01.md` §12.7 is marked
**superseded in part** there; its remaining invariants (borrows never lower to
`Pointer`; no automatic free for borrow-derived values) stay in force.

**Gaps closed in the shipping (legacy `ast_to_mir`) and Arena frontends:**

1. **Allocator result typing.** `lower_call_expression`'s fallback for builtins
   lacked the `"pointer"` arm, so `حجز(8)` produced an i64 slot while the call
   returned `i8*`. Added the pointer arm (and the same arm in
   `infer_type_from_expression`, which types variable slots), so the MIR now
   contains `alloca i8*` / `call i8* @shahin_malloc(i64)`.
2. **Lexer-folded runtime names.** The lexer folds `أ|إ|آ→ا`, `ة→ه`, `ى→ي`;
   `ذاكرة_أرجع` reaches lowering as `ذاكره_ارجع`, which the canonical table did
   not match, so the release emitted a mangled user symbol and `llc` failed with
   `use of undefined value`. `builtin_runtime_name` now folds the input on both
   axes, and the memory-API entries list the normalised spellings explicitly
   (`ذاكره_احصل`, `ذاكره_ارجع`, `نسخ_ذكره`).
3. **Arena builtin dispatch.** A builtin identifier's value type is its return
   type, so the `حجز` callee hit the "call through a raw function pointer"
   guard and was rejected outside `unsafe`. `visit_call_expression` now resolves
   a direct builtin call from the registry signature; calling the allocator is
   safe, dereferencing/dereleasing the result is the unsafe act.
4. **ABI consistency (earlier in this session).** An extern with no return
   annotation defaults to `Void`; an opaque `مؤشر` lowers to `i8*` (LLVM
   rejects `void*`); allocator/free runtime aliases are registered as
   non-owning (`builtin_ownership_signatures`, `builtin_return_type_name`).

**Measurements (this host, local).**

| Check | Result |
| --- | --- |
| `cargo test --lib -- --test-threads=1` | **1855 passed / 0 failed / 7 ignored** |
| `cargo test --test ownership_ffi_pointer -- --test-threads=1` | **3 passed** (incl. new allocator ABI regression) |
| Gate on `compiler/combined.sha` (`--dump-gate-report --stop-after mir`) | 7/7 obligations **Satisfied**; 450 drop sites, 491 destruction sites, 41 moves, 4 borrow endpoints, 2 NLL; 0 gaps / 0 violations (identical to the pre-change baseline) |
| `.temp/alloc_probe.wtd`, legacy path | **Accept**, gate all Satisfied, 0 drop sites / 0 destruction sites; IR `alloca i8*`, `call i8* @shahin_malloc(i64)`, `call void @shahin_free(i8*)`; links, runs, exit 0 |
| `.temp/alloc_probe.wtd`, `--arena` | same verdict, gate, and IR; links, runs, exit 0 |
| `.temp/cast_probe.wtd` | compiles, links, prints `7` |
| qamar toolchain-discovery tests | 6/6 with `TEMP` outside the toolchain-bearing tree (the two failures under `A:\wtd\wtd` ancestry are environmental, not code) |

**Residuals (recorded, not claimed closed).**

* `ذاكرة_انسخ` is deliberately **unmapped**: its declared order is
  `(من, إلى, حجم)` while `shahin_copy_memory` is `(dest, src, size)`, so a
  direct alias would silently swap destination and source. `ذاكرة_إعادة`
  (realloc), `ذاكرة_امحح` (memset) and `ذاكرة_قارن` (memcmp) have no runtime
  symbol at all. Wiring these requires runtime entry points with matching
  argument semantics; none is used by the ownership gate.
* Explicit release of a raw pointer is **not** statically checked for
  exactly-once: by design (§3.6) raw pointers are not tracked as owning, so a
  user-written second release is unchecked UB. The gate proves only that the
  compiler never adds an implicit free (the FFI double-free path).
* A builtin whose registry return kind is `"unknown"` still falls back to
  `Number` in `ast_to_mir::infer_type_from_expression` (the shipping path's
  slot-typing fallback), while `SemanticArena::resolve_value_type_ast` keeps it
  unresolved on purpose: guessing a concrete type there could fabricate a Move
  fact for a Copy value. All registry-builtins with a declared return kind
  (`number`, `float`, `string`, `boolean`, `char`, `array<number>`, `pointer`)
  now resolve on both paths.

No git state was changed in this session; all edits are worktree-local.

### 2026-11-01 continuation 2 — builtin return typing on Path B, arena call-destination ownership

**Gap 1 (shipping path): no move fact for a builtin-initialized non-Copy local.**
The shipping frontend lowers with `ast_to_mir`, and the canonical move-fact
materializer (`SemanticArena::materialize_move_facts_ast`, "Path B") resolves
expression types with `resolve_value_type_ast`. That resolver looked the callee
up only in `function_registry`, which is populated by the Arena analysis walk
(`SemanticArena::analyze`). The legacy path uses `SemanticAnalyzer::
analyze_with_arena`, which never runs that walk, so every compiler builtin was
absent and a builtin-initialized binding resolved to no type. The move-fact
walk then classified the binding Copy, `ارجع س` lowered as a Copy with no move
and no anchored `MirMoveRecord`, and the gate rejected the (legal) program with
`OGA-DROP-MISSING-DROP` for the returned `نص` local.

Fix: `resolve_value_type_ast`'s `CallExpression` branch now consults the shared
`builtin_registry` SSOT (`is_builtin` + `builtin_return_type_name`) after the
function-registry miss, mapping a declared return kind through
`builtin_return_type_id`. An `"unknown"` builtin stays unresolved as before
(guessing a concrete type could fabricate a Move for a Copy value).

`tests/ownership_builtin_return_move.rs` pins the contract: the binding is
`ShahinType::Str`; the `Return` value is `Operand::Move` of that local; exactly
one move record exists and it carries an anchored `FactId`. End to end, the
probe (`ربط_نصوص` in an `انتاج` function returned to `اطبع_نص`) compiles, links,
prints `ab`, exits 0, and its IR has a single `shahin_free`.

**Gap 2 (experimental `--arena` path): call result had two owners.**
An expression-lowered call materialised a temporary local, and `متغير س =
<b call>` then copied that temporary into the binding. Both locals were
destroyed by the scope sweep (`drop_all_active_locals`), so one buffer had two
owners and the process died with `STATUS_HEAP_CORRUPTION` (exit `0xc0000374`)
after printing correct output. Emitting a synthetic Move instead was rejected
as an option: the canonical materializer anchors moves to source reads, and an
unanchored move is (correctly) an evidence gap (`OGA-UAM-UNRESOLVED`).

Fix: the Arena lowering now offers the binding's own place to a direct call
initialiser (`call_dest_hint: Option<(NodeId, LocalId)>`), mirroring the
already-closed legacy D3 "call destination" model. The call writes its result
straight into the binding slot; no temporary, no transfer, no second owner. The
hint is consumed only when the node id matches and the slot's MIR type equals
the call's return type. Applied to both `متغير` and `ثابت` bindings. The
experimental path remains non-shipping under owner disposition **U-2(a)**
(fail-closed, no production-safety claim); this fix is what makes its documented
call/return contract hold.

`arena_to_mir::tests::let_bound_call_result_is_the_calls_destination_not_a_temporary_owner`
pins it: the call destination local is the only Drop target for the returned
string, and only one `Str` local exists.

**Measurements (this host, local; supersedes the table above).**

| Check | Result |
| --- | --- |
| `cargo test --lib -- --test-threads=1` | **1856 passed / 0 failed / 7 ignored** (1855 baseline + the new arena unit test) |
| `cargo test --test ownership_builtin_return_move -- --test-threads=1` | **1 passed** (new: anchored return move for a builtin-initialized `نص`) |
| `cargo test --test ownership_ffi_pointer -- --test-threads=1` | **3 passed** (unchanged) |
| Gate on `compiler/combined.sha` (`--dump-gate-report --stop-after mir`) | verdict **Accept**; 7/7 obligations **Satisfied**; `moves_classified=42`, `drop_sites_checked=449`, `dblfree_sites_checked=491`, `borrows_checked=4`, `nll_checked=2`; `uam_unresolved=0`, `drop_gap=0`, `drop_violation=0`, `dblfree_gap=0`, `dblfree_violation=0` |
| `.temp/run_strret/probe.wtd` (builtin `نص` returned across functions) | compiles, links, **prints `ab`**, exit 0; IR: one `alloca i8*` per function and one `shahin_free` |
| `.temp/alloc_probe.wtd` | compiles, links, runs, exit 0 |
| `.temp/cast_probe.wtd` | compiles, links, **prints `7`**, exit 0 |

The gate delta against the pre-fix baseline is exactly the closed gap: moves
41→42 (one anchored Move for the returned `نص`), drop sites 450→449 (the
moved-out local no longer receives a post-move sweep Drop). Destruction sites
stay 491 because the retired site is still accounted for as a destruction site
(`OGA-DROP-RETIRED`); there are no new gaps or violations.

**Residuals (recorded, not claimed closed).**

* Arena array-literal lowering (`متغير م = [1, 2, 3]` under `--arena`) used to
  emit `%1 = alloca i64` while the runtime call read it as `i8*`, so
  `shahin_array_free` received a non-pointer and the process corrupted its heap.
  It now **fails closed** with `AO-ARENA-ARRAY-LITERAL` before LLVM IR
  generation (see continuation 3); array literals remain unsupported on the
  experimental path, which is a feature gap rather than a silent miscompile.
* Arena struct literals in a call-result/argument position still deep-copy
  fields (extra `strdup`s and matching frees). Correctness is unaffected;
  the extra churn is a recorded efficiency residual on the experimental path.
* A plain `رئيسية` (no definite article) is not recognised as the entry
  function by `ast_to_mir::lower_function` (only `الرئيسيه`/`الرئيسية`/`main`
  match). The `mir_to_ir` fallback then picks the first zero-argument
  non-method function, which in a multi-function probe selected the wrong
  function. Pre-existing entry-selection defect, outside ownership; probes use
  `الرئيسية` to avoid it.
* The `ذاكرة_انسخ` / `ذاكرة_إعادة` / `ذاكرة_امحح` / `ذاكرة_قارن` runtime
  wiring residual above remains open and is unrelated to these two fixes.

### 2026-11-01 continuation 3 — arena array fail-closed, borrow-holder evidence at the creation point

Two more memory-safety defects were found while running the full regression
sweep. Both are on the experimental Arena path; the shipping path is unchanged.

**Arena array literals failed OPEN.** `Node::ArrayLiteral` in `arena_to_mir`
typed the result local as `Number` and stored each element through a field
projection of that number. The MIR emitted `%1 = alloca i64`, the runtime call
then read it as `i8*`, and `shahin_array_free` received a non-pointer; the
process died with `STATUS_HEAP_CORRUPTION` (exit `0xc0000374`). This contradicts
the Arena's **fail-closed** disposition (U-2(a)). The arm now records
`AO-ARENA-ARRAY-LITERAL` and returns a placeholder operand, so the driver exits
1 before LLVM IR generation. The legacy path is untouched and still builds the
literal through `shahin_array_new`/`shahin_array_set`.

Evidence:
* `arena_to_mir::tests::test_arena_to_mir_array_literal_fails_closed` ->
  exactly one diagnostic carrying the code (renamed from the old
  "no errors" assertion, which pinned the miscompile).
* `.temp/run_arena_lit/a.wtd` under `--arena` -> exit **1**, diagnostic printed
  twice (Arena-to-MIR and MIR errors), no IR generated.
* The same file on the default path -> exit 0, prints **3**, exit 0.
* `.temp/run_arena_lit/s.wtd` (struct literal, no array) under `--arena` ->
  still compiles and prints `hi`.

**Borrow-holder evidence was probed at the end of the block.** The
`check_arena_borrow_conflicts` evidence gate required a holder to be present in
`holders_out` at the borrow's creation block, but the scope-exit `Drop` of the
borrowed root (which legitimately ends the borrow) clears the holder in that
same block. A valid `متغير ر = &mut ن.حقل` was therefore reported
`UNAVAILABLE: borrow with no identifiable reference holder` (exit 2). The check
now replays the deterministic holder transfer from the block's entry state up
to and including the creation statement and requires a non-empty holder set
there, which is exactly what validates the `BorrowData` place/kind/location
against the MIR assignment.

Evidence:
* `tests/arena_projected_borrow_boundary.rs` -> 2/2 pass (previously
  `arena_mutable_projected_borrow_oga_borrow_satisfied` failed with exit 2).
* Full Arena suite batch (`arena_nll_borrow_conflict`,
  `arena_projected_borrow_boundary`, `arena_projected_borrow_provenance`,
  `b6_arena_gate_report`, `d2_projected_operand_backend`) -> **10/10 pass**.
* `cargo test --lib -- --test-threads=1` -> **1856 passed / 0 failed / 7 ignored**.

**Final measurements after all changes.**

| Check | Result |
| --- | --- |
| `cargo test --lib -- --test-threads=1` | **1856 passed / 0 failed / 7 ignored** |
| Corpus gate (`compiler/combined.sha --stop-after mir --dump-gate-report`) | **Accept**, **7/7 Satisfied**; `moves_classified=42`, `drop_sites_checked=449`, `dblfree_sites_checked=491`, `borrows_checked=4`, `nll_checked=2`; all gap/violation counters 0 (unchanged from the continuation-2 run) |
| Arena integration batch | **10/10 pass** |
| `.temp/run_strret/probe.wtd` | prints `ab`, exit 0 (one `shahin_free`) |
| `.temp/alloc_probe.wtd` / `.temp/cast_probe.wtd` | exit 0 / prints `7`, exit 0 |

**Pre-existing integration reds, classified (not caused by this session; they
either contradict an accepted ADR or are documented residuals).**

* `ownership_gate_e2e_halt` (3): the driver prints a verdict only with
  `--dump-gate-report`, prints `[OWNERSHIP GATE] REJECT` (never `HARD REJECT`)
  and prints nothing on Accept; the backend marker in the source is the
  mojibake `4cï¸âƒ£`, so the test's `4c️` literal never matches. Also
  `b23_probe_field_borrow.sha` now Accepts under the accepted G4 parity policy
  (`ownership_gate::tests::b23_oga07_projected_field_borrow_with_fact_is_accepted`),
  so the "must reject" expectation is stale. The accepted fixture previously
  also surfaced the documented B3 projected-borrow codegen defect (duplicate
  `%8`, `store i8` into an `i8**` slot); **B3 is now closed** — see
  continuation 4 below.
* `ownership_r4_gates::{struct_of_copy_fields_copy, nested_struct_of_copy_copy}`
  and `ownership_edge_cases::edge_copy_type_in_struct`: they require an
  all-Copy struct to be Copy **without** the `نسخ_مباشر` opt-in, which
  contradicts the accepted `ADR-OWNERSHIP-COPY-AUTHORITY-01` (Option C:
  structural eligibility **and** opt-in, otherwise fail-closed Move). Stale
  tests; the shipping policy is verified by `test_ownership_regression`'s
  marker/all-move-field tests (green).
* `e2_references_nll::e2_c8_move_field_a_read_field_b`: the helper runs the
  Arena-only pipeline; the shipping CLI Accepts the same program (verified:
  OGA-UAM Satisfied, 0 use-after-move). The Arena rejection is the documented
  **B2** projected-move guard residual.
* `sh_ownsec_01_adversarial`: `ownsec_10` places an unconditional `اكسر` at
  the end of the loop body, so the body cannot run twice and acceptance is
  correct (the test comment assumes a second iteration); `ownsec_15`
  (`بعض` reuse) depends on the documented **enum Copy follow-up**;
  `ownsec_19`'s fixture uses obsolete struct syntax (no `:` / `,`) and fails
  to parse.
* `ownership_signature_key_cells` (untracked): both negatives **are** rejected
  (exit 1) with `E30010` (missing ownership signature), which proves the names
  were not silently merged; the test only whitelists `E20001`/`E30003`, so its
  expected code set is too narrow.
* `ownership_gate_identity_real_*`: assert `program.span.file.as_u32() > 0`
  while the fixture is parsed with `FileId::new()` (id 0) — a fixture/span
  assumption, not an ownership verdict.
* `ownership_r3b::r3b_b41_real_locations_flow_into_pass_engine`: expects
  `Location.seq == 0` but receives `1`; location-sequencing contract drift, not
  an ownership finding.
* `mfc_a4_array_literal_substitution` (3): `assert_no_typevar_leaks` reports
  TypeVars surviving into MIR for generic array-literal substitution; a
  type-inference residual, independent of the Arena lowering (the affected
  programs never reach `arena_to_mir::ArrayLiteral`).
* `test_arena_e2e::{test_arena_for_loop, test_arena_for_loop_exclusive_upper_bound}`
  (2): the emitted loop uses `icmp sle` where the tests require `icmp slt`
  (exclusive upper bound); a pre-existing Arena loop-condition lowering
  mismatch, untouched here.
* `e10_collection_contracts` does not compile against the current
  `ArenaTypeKind` (it matches removed `List`/`Map` variants) — stale test
  source, so it is excluded from the batch rather than counted as a runtime
  failure.
* Array/arena batch that does pass: `ao_post_audit_06_d2_arena_bitwise_typing`
  (8), `ao_post_audit_07_a1_arena_main_entry` (3), `c52_arrays` (11),
  `g9_array_parity_gates` (8), plus `test_arena_e2e` 43/45.

No git state was changed in this session; all edits are worktree-local.

### 2026-11-01 continuation 4 — B3 closed (projected field borrow codegen)

**Defect (B3).** `tests/b23_probe_field_borrow.sha` (`متغير ر = &ن.حقل`)
was gate-Accepted but `llc` rejected the module: the borrow lowering emitted a
duplicate SSA definition (`%8 = ptrtoint …` twice) and `store i8 %8, i8* %2`
into an `i8**` slot.

**Root cause.** In `mir_to_ir::generate_assign_ir`, `Rvalue::Borrow`:
1. `place_type.trim_end_matches('*')` strips **every** trailing `*`, so a
   `Ref(Str)` slot (`i8**`) was sliced to `i8`; the "pointer representation"
   branch then stored the *pointee* (`i8`) instead of the address (`i8**`).
2. The `ptrtoint` was emitted unconditionally and again inside each integer /
   pointer branch, producing duplicate `%N` definitions.
3. The `i32` branch re-typed `local_types` to `i64` without changing the
   already-emitted `alloca`, i.e. it could not produce valid IR when reached.

**Fix.** The arm now computes `place_type.strip_suffix('*')` (exactly one
level) and:
* `place_type == src_type + "*"` → one direct `store src_type* %src_addr,
  src_type** dest` (no integer round-trip); this is the projected-field case
  (`i8**` value into the `Ref(Str)` slot).
* `place_type == "i64"` → one `ptrtoint`, stored once (legacy integer-word
  representation).
* anything else (narrow integer slots, ambiguous pointee) → fail closed with
  `unsupported reference representation: source … to destination slot …`
  instead of emitting ill-typed IR.

**Test reconciliation (same defect class).** Three lib tests
(`test_end_to_end_closure_{call_struct_field_access, call_with_capture,
with_params_and_capture}`) generated MIR with one `SemanticArena` and then
generated IR with a **fresh** arena, so MIR `TypeId`s no longer resolved
(`local_types` fell back to `i32`) and the old `i32` re-type branch masked the
mismatch by emitting invalid IR text that no test verified. The tests now share
one arena between MIR and IR, as the production pipeline does; the same
closure programs compile, link, and run through the CLI (exit 0).

**Measurements (this host).**

| Check | Result |
| --- | --- |
| `cargo test --lib -- --test-threads=1` | **1857 passed / 0 failed / 7 ignored** (new B3 regression included) |
| `tests/b23_probe_field_borrow.sha` (legacy path) | compile → `llc` OK → links → runs, exit 0; IR: `store i8** %7, i8*** %2`, no duplicate SSA, `alloca i8**` |
| `.temp/closure_probe.wtd` | compiles, links, exit 0 |
| Gate on `compiler/combined.sha` (`--stop-after mir`) | **Accept**, 7/7 Satisfied; 42 moves, 4 borrow end-points, 2 NLL, 449 drop sites, 491 destruction sites; 0 gaps / 0 violations (unchanged) |

**B3 status: closed.** The unit test
`mir_to_ir::tests::projected_field_borrow_emits_typed_pointer_store_without_duplicate_ssa`
pins the IR shape (typed pointer store, no `ptrtoint`, no duplicate SSA name).

No git state was changed in this session; all edits are worktree-local.

### 2026-11-01 continuation 5 — Arena placeholder lowerings fail closed

The experimental Arena carrier (`--arena`) contained silent placeholder
lowerings that produced plausible-but-wrong programs. Each is now rejected
with a diagnostic that propagates to the CLI (`exit 1`):

| Site | Old behaviour | Now |
| --- | --- | --- |
| `Node::IndexExpression` | `a[i]` → `a + i` (number) | `AO-ARENA-INDEX` |
| `Node::MapLiteral` | all-zero `number` "opaque handle" | `AO-ARENA-MAP-LITERAL` |
| `DereferenceExpression` on an unbound identifier | silent `0` | `AO-ARENA-DEREF` |
| `DereferenceExpression` of a non-place operand | dummy pointer at local 0 | `AO-ARENA-DEREF` |
| `lower_expression` catch-all | silent `Constant::Int(0)` | `AO-ARENA-UNSUPPORTED-EXPR` (with node id + discriminant) |
| `lower_assignment` catch-all | silent `Constant::Int(0)` | `AO-ARENA-UNSUPPORTED-ASSIGN` (with node id + discriminant) |

Combined with the earlier `AO-ARENA-ARRAY-LITERAL`, the Arena frontend no
longer invents values for constructs it cannot represent. New regression:
`arena_to_mir::tests::test_arena_to_mir_index_expression_fails_closed`.

**Measurements.** `cargo test --lib` = **1858 passed / 0 failed / 7 ignored**;
all 12 arena integration suites green (`arena_nll_*`, `arena_projected_*`,
`b6_arena_gate_report`, `d2_projected_operand_backend`, `ao_post_audit_*`,
`ownership_provable_move_arena*`); `test_arena_e2e` = 43/45 with the same two
pre-existing for-loop `icmp sle`/`slt` reds (no new reds); CLI
`.temp/arena_index_probe.wtd --arena` exits 1 with `AO-ARENA-INDEX`.

No git state was changed in this session; all edits are worktree-local.

### 2026-11-01 continuation 6 — bare entry spelling, aggregate drop precision, Option/enum Copy parity

**Entry selection (default path).** `ast_to_mir::lower_function` recognised only
the definite-article spellings (`الرئيسية` / `الرئيسيه`) and Latin `main`. A
program whose entry is named bare `رئيسية` / `رئيسيه` therefore left every
function without `is_entry`, and `mir_to_ir::add_main_wrapper` fell through to
its "first zero-argument function" fallback, silently running an arbitrary
helper. The Arena path already accepted the bare form, so the two pipelines
disagreed about which function is the entry. Fixed with one shared predicate
`is_entry_function_name` (`src/ast_to_mir.rs`) used by both `lower_function`
(`is_entry`, `entry_priority = 1`) and `builtin_runtime_name_exact`
(`shahin_main` alias). Regression: `tests/ao_post_audit_07_a2_legacy_main_entry.rs`
(3 tests); the fixture declares a zero-argument helper *first*, asserts exactly
one entry, name `shahin_main`, priority 1, helper not entry, and that generated
IR contains `call i64 @shahin_main()`.

**Aggregate drop precision.** `semantic_arena` `TypeProperties` derived
`is_drop` from `is_move`, so every non-Copy aggregate demanded a destructor even
when no field owns — the gate then reported `OGA-DROP-MISSING-DROP` for a
move-only struct of Copy fields whose MIR correctly emitted no drop. `is_drop`
is now structural via `kind_needs_drop` (Optional/Result/Struct/Enum recurse
into their fields; an unknown field type fails closed to `true`). Unit test:
`semantic_arena::tests::move_only_aggregates_require_drop_only_when_a_field_owns`.

**Option/enum Copy parity.** Legacy `is_copy_for_move_inner` /
`is_copy_field_inner` now treat `Optional<T>` and structurally all-Copy enums as
Copy (spec §3.9); the Arena classifier already computed enum Copy structurally
and now covers `Optional`/`Result` payloads too. `nll::needs_drop*` treats
`Optional<T>` as owning exactly what `T` owns, matching `ast_to_mir`,
`drop_elaboration`, and `arena_to_mir`. Closes the `ownsec_15` regression;
`ownership_r8_gates` enum Copy tests stay green.

**Split-borrow default path.** `tests/codegen_field_string_owner.rs::s4_split_borrow_codegen_reads_distinct_projected_fields`
prints `1` then `2` and exits 0 — the default-path split-borrow codegen item is
closed (the arena counterpart B3 was already closed in continuation 4).

**Measurements (this host).**

| Check | Result |
| --- | --- |
| `cargo test --lib` | **1853 passed / 8 failed / 7 ignored**; the 8 are the known environment set (3 `diagnostics::report`, 5 `qamar::compile`), unchanged |
| `cargo test --test ao_post_audit_07_a2_legacy_main_entry` | **3 passed / 0 failed** |
| Gate on `compiler/combined.sha` (`--stop-after mir`) | **Accept**, 7/7 Satisfied; 42 moves, 449 drop sites, 491 destruction sites, 4 borrows, 2 NLL; 0 gaps / 0 violations (unchanged) |

**Still open (unchanged scope).** Wiring `ذاكرة_انسخ` / `ذاكرة_إعادة` /
`ذاكرة_امحح` / `ذاكرة_قارن` to runtime with correct argument order; unsafe/FFI
ownership contract; Arena B2/B4 residuals under U-2(a); witness Phase 0b D-6;
B-1 activation (`shahin_init_memory` has no caller); extra structural copies in
Arena struct literals. Enum Copy is now **decided and documented**: structural,
no marker requirement.

No git state was changed in this session; all edits are worktree-local.

### 2026-11-01 continuation 7 — memory API end-to-end, pointer-cast slot typing, raw-pointer parameter ownership, unsafe-gated pointer stores

**Memory API wired to runtime (argument order preserved).** `src/stdlib/ذاكرة.sha`
declares four entry points whose C counterparts either did not exist or disagree
about argument order, so mapping them onto the existing runtime would silently
swap destination and source. Each now has a dedicated runtime symbol:

| Shahin entry point | Runtime symbol | Notes |
| --- | --- | --- |
| `ذاكرة_انسخ(من, إلى, حجم)` | `shahin_memory_copy(void* src, void* dest, int64_t)` | source first, unlike `shahin_copy_memory` |
| `ذاكرة_إعادة(مؤشر, حجم)` | `shahin_realloc(void*, int64_t)` | keeps the leak-tracker block identity; NULL on an unknown handle |
| `ذاكرة_امحح(مؤشر, حجم)` | `shahin_zero_memory(void*, int64_t)` | zero-fill, not `memset`-with-byte |
| `ذاكرة_قارن(أ, ب, حجم)` | `shahin_memory_equal(void*, void*, int64_t)` | returns `i1`; empty range compares equal |

Lowering (`ast_to_mir::builtin_runtime_name_exact`) lists both the literal and the
lexer-folded spellings. `mir_to_ir::add_memory_api_declarations` emits the four
`declare`s lazily — only when a module actually calls the symbol — so the golden
IR surface and unused-ABI surface are unchanged. The symbols are registered in
`runtime_abi` (all parameters `ParamOwnership::Copy`) and exempted in
`name_sanitizer` / `qamar::utils`. `ذاكرة.sha` now documents zero-fill and
byte-equality semantics; the `بايت` parameter of `ذاكرة_امحح` was renamed to
`حجم` because it is a byte count, not a fill byte. Regression:
`tests/ownership_memory_api.rs` (2 tests) asserts call targets, argument order,
return types, declarations, and that no declaration is emitted when unused.
`.temp/memory_api_probe.wtd` compiles, links, prints "متساويان" twice, exit 0.

**Pointer-cast slot typing (default path).** `infer_type_from_expression` had no
`CastExpression` arm, so an unannotated binding
`متغير ع = س كـ_غير_آمن مؤشر` fell through to the numeric default: the slot was
`i64` while the cast operand was `i8*`, and the value reached an extern as
`call void @shahin_zero_memory(i64 ..., i64 8)` — ill-typed, and a pointer
truncation on 32-bit ABIs. The resolver now takes the cast's target type
(`resolve_type_identifier`); an unresolvable target falls back to the operand's
own type instead of guessing. Regression:
`tests/ownership_ffi_pointer.rs::unannotated_binding_takes_cast_target_type`.
`.temp/cast_ptr_probe.wtd` (alloc → cast to `عدد` → cast back → zero-fill → free)
generates `alloca i8*`, `ptrtoint i8* to i64`, `inttoptr i64 to i8*`,
`call void @shahin_zero_memory(i8* %11, i64 8)` and `call void @shahin_free(i8* %12)`,
links, prints `ok`, exit 0.

**Raw-pointer parameter ownership.** `derive_param_ownership_from_str` classified
`مؤشر` as `Move` because only scalar spellings were in the Copy list. Every
extern declared with a pointer parameter (and every user function) therefore
published a Move contract for a bitwise-copyable handle, contradicting §3.6.
`مؤشر` / `Pointer` / `pointer` are now `Copy`; unit test
`semantic::tests::raw_pointer_parameter_ownership_is_copy`. Behaviour was already
gated by `is_copy_for_move`, so no corpus verdict changes.

**Stores through a place now type-check like reads.** The assignment branch of
`analyze_infix_expression` analyzed only its right operand; a left operand that
was not a bare identifier was never visited. Two unsafe writes therefore passed
in safe code:

* `*p = 5` bypassed the read-side gate in `analyze_prefix_expression` and
  lowered to `store i64 5, i64* %2` — an unguarded raw-pointer write,
  contradicting §3.6 ("requires `unsafe` to deref").
* `p.س = 5` with `p: مؤشر` bypassed the field-access type check that rejects
  `اطبع_عدد(p.س)` ("لا يمكن الوصول لحقل") and lowered to a `store` through the
  pointer; the pass manager then flagged `Local 0 read before being assigned`.

The branch now analyzes every non-identifier left operand, so a store's place is
validated exactly as a read. Tests:
`semantic::tests::raw_pointer_store_requires_unsafe_block`,
`raw_pointer_store_is_allowed_inside_unsafe_block`, and
`pointer_field_store_is_rejected_like_a_read`. CLI: the safe deref store is
rejected with "Dereferencing a raw pointer requires an explicit unsafe block",
the pointer field store is rejected with the field-access error, and the
`غير_آمن` deref store compiles, links, prints `7`, exit 0.

**Measurements (this host, local).**

| Check | Result |
| --- | --- |
| `cargo test --lib` (default `TEMP`) | **1857 passed / 8 failed / 7 ignored** — the same known environment set (3 `diagnostics::report` file-creation denials, 5 `qamar::compile`); with `TEMP=A:\wtd\wtd\.temp\tmp`, **1863 passed / 2 failed** and both reds are `qamar` fixtures whose temp tree sits inside a directory that really contains a toolchain |
| `cargo test --lib semantic::tests` | **26 passed / 0 failed** |
| `cargo test --test ownership_ffi_pointer` | **4 passed / 0 failed** (incl. new cast regression) |
| `cargo test --test ownership_memory_api` | **2 passed / 0 failed** |
| Gate on `compiler/combined.sha` (`--dump-gate-report --stop-after mir`) | **Accept**, 7/7 Satisfied; 42 moves, 449 drop sites, 491 destruction sites, 4 borrows, 2 NLL; 0 gaps / 0 violations (unchanged) |

**Residuals (recorded, not claimed closed).**

* `ذاكرة.sha` is not in `STDLIB_FILES`; its externs exist only after
  `استورد "ذاكرة"` or a local declaration. An unqualified call reaches the
  deliberately ambiguous `E30010` ("no ownership signature for this name") rather
  than an unknown-function diagnostic — this is the documented limitation of
  call-site name resolution, not a new defect.
* `حجم_المتجه` remains unmapped: no runtime symbol exists for it.
* Explicit release of a raw pointer is still not statically checked for
  exactly-once (§3.6: raw pointers are not tracked as owning).
* Pre-existing golden drift: `golden_test::golden_regression_llvm_tests` remains
  red for its fixtures (missing `llvm.trap`, older array ABI declarations,
  removed stdlib wrapper definitions). The expectations were restored
  byte-identical from `.temp/golden_backup/`; nothing was regenerated.

No git state was changed in this session; all edits are worktree-local.

### 2026-11-01 continuation 8 — typed raw pointers (`مؤشر<T>`) with pointee-aware field access

**Goal.** A raw pointer without a pointee erases the layout the program reaches
through it: `مؤشر` is `Pointer(Void)`/`Pointer(Unknown)`, so `p.س` on a struct
handle had no field index and every field access was rejected. Typed pointers
let the spelling carry the pointee, making FFI struct handles usable while
keeping the §3.6 rules (Copy, non-owning, explicit release, `غير_آمن` to
dereference) unchanged.

**Changes (default path).**

1. **Parser — generic spellings survive.**
   * Cast targets: `parse_infix_expression` accepted only a single
     `Identifier`/`Type` token after `كـ`/`كـ_غير_آمن`, so
     `س كـ_غير_آمن مؤشر<نقطه>` consumed `مؤشر` and left `<نقطه>` to the
     expression grammar. The target now goes through `parse_type_name`, which
     already normalizes `[...]`/`<...>` and leaves the cursor on the type's last
     token.
   * Extern returns: `parse_extern_statement` read `-> مؤشر<نقطه>` as one
     identifier, leaving `<نقطه>` to the statement parser ("expected `{`, found
     `دالة`"). Extern returns now use `parse_type_name`; the accepted-token test
     is the same "has an identifier spelling" rule as
     `expect_peek_identifier`, so `-> فارغ` (lexed `Token::Null`) still works.
     Closure return types get the same treatment.
2. **MIR type resolution — pointer base + parameter.** The generic branch of
   `resolve_type_identifier` returned the base type for non-struct bases, so
   `مؤشر<نقطه>` collapsed to `Pointer(Void)`. A pointer base with one parameter
   now returns `Pointer(param)`; bare `مؤشر` keeps `Pointer(Void)`.
3. **Semantics — pointee field access.** `analyze_field_access` auto-dereferenced
   only `Ref`; it now also unwraps `Pointer(Struct)` after calling
   `require_unsafe_for_raw_pointer`. `p.س` therefore type-checks as `(*p).س` and
   needs `غير_آمن`, exactly like the explicit `*p` form. Because stores are
   analyzed as places (continuation 7), `p.س = v` takes the same gate.
4. **Codegen — projected store through a pointer local.** `emit_field_address`
   already loaded the pointer out of its slot before walking fields, but the
   `pending_pointer_pointee` branch rebuilt the loaded value from `next_reg`,
   i.e. a register not yet defined:
   `%19 = getelementptr { i64, i64 }, { i64, i64 }* %19, i32 0, i32 0`
   (llc: "Only PHI nodes may reference their own value!"). It now reuses the
   register it actually loaded (`ptr.clone()`). The field READ path was already
   correct: `lower_field_access` materializes an `Rvalue::Dereference` temporary,
   so the GEP walks the pointee and never the pointer slot.

Ownership is unchanged by construction: a typed pointer is still
`ShahinType::Pointer(_)` — Copy, non-owning, no automatic `Drop`, release is the
explicit allocator call. The corpus gate is therefore neutral.

**Verification.**

| Check | Result |
| --- | --- |
| `.temp/typed_ptr_probe.wtd` (alloc → cast to `مؤشر<نقطه>` and annotated `مؤشر<نقطه>` → field writes/read in `غير_آمن` → free) | compiles, links, prints `12` then `3`, exit 0; IR contains no self-referential GEP; both pointer locals are `{ i64, i64 }*` slots |
| `.temp/typed_ptr_safe_probe.wtd` (`أ.س = 5` outside `غير_آمن`) | rejected, exit 1, `E20004 Dereferencing a raw pointer requires an explicit unsafe block` |
| `.temp/typed_ptr_ffi_probe.wtd` (extern `-> مؤشر<نقطه>` return, `مؤشر<نقطه>` parameter, alloc → field writes/read → free) | compiles, links, prints `17`, exit 0; the allocator call carries `Pointer(Struct(نقطه))` in MIR |
| `cargo test --lib semantic::tests` | **29 passed / 0 failed** (+3: annotation parsing, read requires unsafe, store allowed in unsafe) |
| `cargo test --test ownership_ffi_pointer` | **6 passed / 0 failed** (+2: `typed_pointer_binding_keeps_pointee_type` pins `Pointer(Struct(نقطه))` for the cast and annotation spellings, the field projection on the pointer local, and no automatic Drop; `typed_pointer_extern_signature_keeps_pointee` pins the typed extern return at the MIR call) |
| `cargo test --lib` (workspace `TEMP`) | **1866 passed / 2 failed / 7 ignored** — same known environmental `qamar::compile` reds |
| Gate on `compiler/combined.sha` (`--dump-gate-report --stop-after mir`) | **Accept**, 7/7 Satisfied; 42 moves, 449 drops, 491 destructions, 4 borrows, 2 NLL; 0 gaps / 0 violations (unchanged) |

**Residuals.**

* Typed pointers were wired and measured on the default (legacy `ast_to_mir`)
  path only. The experimental arena path is not extended and remains fail-closed
  under U-2(a); this is not a claim of arena safety. Evidence: `--arena` on
  `.temp/typed_ptr_arena_probe.wtd` stops at the MIR verifier
  (`INV-TM2b: Operand TypeId(16) does not match local 2 TypeId(15)`, exit 1)
  instead of emitting a program.
* `مؤشر<T>` does not create provenance: a pointer derived from an integer cast
  or a foreign allocator is still indistinguishable from any other raw pointer,
  exactly-once release is still unchecked, and FFI ABI validation at the
  boundary is still open (queue item 5).
* Nested typed pointers (e.g. `مؤشر<مؤشر<عدد>>`) parse and resolve recursively,
  but have no dedicated end-to-end probe yet.

### 2026-11-01 continuation 9 — extern declarations are checked against the runtime ABI

**Goal.** An `خارجي` declaration is the program's claim about a C symbol, and
the compiler used it verbatim: `خارجي دالة ذاكرة_احصل(حجم: عدد) -> عدد`
retitled `shahin_malloc` as an integer-returning function, so codegen emitted
`call i64 @shahin_malloc(i64)` next to `declare i8* @shahin_malloc(i64)` and the
program printed a raw pointer as a number (exit 0). The runtime registry
(`runtime_abi::create_default_registry`) is the authority for that boundary;
the check was present only as `verify_extern_declarations` (parameter count,
string-typed) and was never called from semantic analysis.

**Changes.**

1. **Registry — ABI classes.** `LlvmType::abi_class()` groups types by calling
   convention (`Void`, `Integer` = i1/i32/i64, `Float`, `Pointer`).
   `LlvmType::abi_compatible(declared, expected)` requires the same class and,
   for floats, the same width (`float` vs `double`); integer widths stay one
   class because the runtime's boolean-ish entry points (`shahin_string_empty`,
   `shahin_str_compare`) are C `int64_t` functions while the language spells
   their result `منطقي` (i1).
2. **Registry — typed signature verifier.**
   `RuntimeAbiVerifier::verify_extern_signature(c_name, params, ret)` returns
   `AbiSignatureMismatch::{ParamCount, ParamType, ReturnType}` and skips
   positions whose declared spelling carries no ABI commitment (`None`).
3. **Semantic analysis — wired at declaration time.** `analyze_extern_statement`
   now calls `verify_extern_runtime_abi` before registering the function. The
   name is resolved through `ast_to_mir::builtin_runtime_name` (the single
   Arabic→C table, including lexer-folded spellings such as `ذاكره_…`) and then
   the registry; declared types are mapped to `LlvmType` with the same rules as
   `mir_to_ir::shahin_type_to_ir` (`عدد`/`حرف` → i64, every float spelling →
   double, `نص`/`مؤشر`/`&T`/`مصفوفة` → i8*). Mismatches emit
   `OWN_FFI_ABI_MISMATCH` (`E30011`) with the runtime symbol and the expected
   type.
4. **Scope — legacy array bit slots exempt.** `Array`/`Array2d` entries are not
   compared: their `void*` slots carry unboxed scalars (`.temp/arr_literal_probe`
   emits `call void @shahin_array_set(i8*, i64, i64)` and prints correctly), so
   the shipped integer-typed declarations (`مصفوفة_احصل -> عدد`,
   `مصفوفة_عين(…, قيمة: عدد)`) are correct at the language level while the
   registry's `i8*` names the slot. This is the E0.3.6 ABI-golden-drift item,
   tracked separately; the ownership boundary this check protects is the raw
   pointer itself.

**Verification.**

| Check | Result |
| --- | --- |
| `.temp/ffi_abi_mismatch_probe.wtd` (`ذاكرة_احصل -> عدد`, pointer used as a number) | rejected, exit 1, `[errorE30011] … 'ذاكره_احصل' لا يطابق ABI وقت التشغيل 'shahin_malloc': نوع الإرجاع المعلن 'i64' لكن وقت التشغيل يتوقع 'i8*'` |
| `.temp/memory_module_probe.wtd` (`استورد "ذاكرة"` + acquire/release through `غير_آمن`) | compiles, semantic success, exit 0 |
| `.temp/arr_literal_probe.wtd`, `.temp/typed_ptr_probe.wtd`, `.temp/typed_ptr_ffi_probe.wtd` | still compile and run (exit 0); no `E30011` from the 9-module prelude |
| `cargo test --lib runtime_abi` | **9 passed / 0 failed** (+4: return retyping, arity + param class, unregistered names, class compatibility) |
| `cargo test --lib semantic::` | **34 passed / 0 failed** (+5: return lie, accepted memory signatures, arity, pointer param lie, legacy-array exemption) |
| `cargo test --test ownership_ffi_pointer` | **7 passed / 0 failed** (+1: `extern_signature_that_lies_about_the_allocator_abi_is_rejected` drives the full analyzer with the stdlib header and asserts exactly one `E30011` naming `shahin_malloc`) |
| `cargo test --lib` | **1875 passed / 2 failed / 7 ignored** — same known environmental `qamar::compile` reds (toolchain ancestry); zero new failures |
| Stdlib-loading integration suites (`ownership_memory_api`, `ownership_builtin_return_move`, `test_ownership_regression`, `ao_post_audit_05_d1_type_propagation`, `ao_post_audit_07_a2_legacy_main_entry`, `b1_drop_uninit_probe`, `codegen_entry_null_init`, `mir_break_control_flow`) | all pass |
| Gate on `compiler/combined.sha` (`--dump-gate-report --stop-after mir`) | **Accept**, 7/7 Satisfied; 42 moves, 449 drops, 491 destructions, 4 borrows, 2 NLL; 0 gaps / 0 violations (unchanged) |

**Residuals.**

* Legacy array sections are exempt (above). Enabling them requires reconciling
  the array ABI itself — `shahin_array_get` is `i8*` in the registry and C while
  the source API (and the compiler's literal lowering) treats elements as i64
  slots.
* Integer widths are one ABI class, so a `منطقي` declaration over an `int64_t`
  return (`shahin_string_empty`) is accepted. Exact-width checking needs the
  runtime boolean-ish entry points and their declarations reconciled first.
* Types with no mappable ABI spelling (`بايت` → i8, aggregates, unresolved
  `Unknown`) skip that position; the arity check still applies.
* Duplicate declarations of one symbol are each validated against the registry,
  but two modules may still declare the same unmapped extern differently (the
  registry has no verdict for unmapped names). `حجم_المتجه` remains unmapped.
* Raw-pointer provenance/lifetime, aliases across all callable-value paths, and
  exactly-once release remain open (queue item 5). Release is closed in
  continuation 10; the other two remain open there.

### 2026-11-01 continuation 10 — the explicit-release surface: memory intrinsics and exactly-once release

**Goal.** `حجز` / `تحرير` compiled, but the rest of the memory API
(`ذاكرة_احصل`, `ذاكرة_أرجع`, `ذاكرة_إعادة`, `نسخ_ذاكرة`, `ذاكرة_انسخ`,
`ذاكرة_امحح`, `ذاكرة_قارن`) was unusable: it had no canonical ownership
signature, so the gate's signature lookup reported `E30010` (deliberately
ambiguous "unknown ownership signature") instead of lowering it. And even where
the API was reachable, OGA-DBLFREE accepted `تحرير(ع); تحرير(ع)`; the compiled
probes crashed at runtime with `0xc0000374` (heap corruption). Raw pointers are
Copy and outside the scheduled-drop place machine (§3.6), so no obligation was
judging the only destruction event they have.

**Changes.**

1. **Canonical intrinsic signatures and return types** (`src/builtin_registry.rs`).
   `builtin_ownership_signatures` now covers the whole memory module in canonical
   AND lexer-folded spellings (the lexer folds `ة→ه`, `أ|إ|آ→ا`, `ى→ي`):
   `ذاكرة_احصل`/`ذاكره_احصل` → `[Copy]` returning `pointer`;
   `ذاكرة_أرجع`/`ذاكره_ارجع`/`تحرير`/`حرر_ذاكرة` → `[Copy]` returning `void`;
   `ذاكرة_إعادة`/`ذاكره_اعاده` → `[Copy, Copy]` returning `pointer`;
   `نسخ_ذاكرة`/`نسخ_ذاكره`/`ذاكرة_انسخ`/`ذاكره_انسخ` → `[Copy, Copy, Copy]`
   returning `void`; `ذاكرة_امحح`/`ذاكره_امحح` → `[Copy, Copy]` returning
   `void`; `ذاكرة_قارن`/`ذاكره_قارن` → `[Copy, Copy, Copy]` returning
   `boolean`. Every parameter is Copy: a raw pointer is non-owning, so no
   intrinsic may claim ownership of a handle it merely observes.
2. **OGA-DBLFREE release axis** (`src/ownership_gate.rs`). New constant
   `OGA_DB_FREE_RELEASE_R1` and two symbol sets —
   `DBLFREE_ALLOC_SYMBOLS = ["shahin_malloc", "shahin_realloc"]`,
   `DBLFREE_RELEASE_SYMBOLS = ["shahin_free"]` (every Arabic acquire/release
   spelling lowers to one of these). The analysis is a forward powerset
   fixpoint over the SHIPPING `MirCfg`:
   * **Token identity** is the allocator call site `(BlockId, statement index)`,
     the static analogue of a `DropId`.
   * **Minting** happens on the normal-return call edge: if a block's terminator
     is an allocator call with a simple-local `destination` and `dest_block ==
     successor`, the successor's edge state replaces that local with one fresh
     token.
   * **Flow**: a whole-local `Assign` of a `Copy`/`Move`/`Cast` from a simple
     local clones the source token map (aliases share the token); any other
     whole-local write erases it (unknown provenance); a projection write does
     not replace the allocation the root holds.
   * **Judgement**: `shahin_free(arg)` judges every token `arg` may carry on a
     reaching path. A token with RELEASED set is `DBLFREE-RELEASE-R1`. The
     release fact is then marked on EVERY local whose map holds that token, so
     an alias created before the release (`ص = ع; تحرير(ع); تحرير(ص)`) is
     caught exactly like one created after it.
   * **Realloc** (`shahin_realloc(ptr, n)`) consumes the argument's tokens (it
     frees the old block) and gives its destination a fresh token; releasing
     the stale handle afterwards is counter-evidence, releasing the new handle
     is clean.
   * **Scope, stated precisely**: a handle with no allocator token — a function
     parameter, a field load, a foreign allocator, or an untracked callee
     result — is never judged and never counted. The obligation does not
     fabricate a verdict for a value whose provenance it does not know.
   * **Block seeding** uses "any predecessor has an out-state", not "the merged
     state is non-empty": an empty state is a legitimate state, and a loop body
     whose allocator mints from it must still be analysed. The production probe
     found this: before the fix the loop-body release was skipped
     (`dblfree_sites_checked=0`) even though it was correct.
   * **Why not an eighth obligation**: contract §1.11 fixes seven slots (the
     tests assert exactly seven). Release is the destruction event of the SAME
     exactly-once obligation, so it reuses OGA-DBLFREE's verdict, diagnostics,
     coverage and counters instead of widening the contract.
3. **Tests.** Eight release-axis unit fixtures (double release, alias after
   release, alias before release, single release clean, realloc consume+fresh,
   untracked parameter, per-iteration allocation in a loop, hoisted allocation
   in a loop) plus five production-pipeline integration tests (intrinsic
   registration/lowering, double release rejected, pre-release alias rejected,
   loop-body release judged clean, release → reassign → release accepted).

**Verification.** Gate probes run with `--dump-gate-report --stop-after mir`:

| Probe | Verdict | `dblfree_sites_checked` | `dblfree_violation` |
| --- | --- | --- | --- |
| `.temp/double_free_probe.wtd` (`حجز` then two `تحرير`) | Reject, `DBLFREE-RELEASE-R1` at block 2 statement 0 | 2 | 1 |
| `.temp/double_free_alias_probe.wtd` (alias after release) | Reject, `DBLFREE-RELEASE-R1` | 2 | 1 |
| `.temp/alias_before_release.wtd` (alias before release) | Reject, `DBLFREE-RELEASE-R1` | 2 | 1 |
| `.temp/release_loop_hoisted.wtd` (allocation before the loop, release inside) | Reject, `DBLFREE-RELEASE-R1` | 1 | 1 |
| `.temp/release_legal_reassign.wtd` | Accept | 2 | 0 |
| `.temp/release_legal_realloc.wtd` | Accept | 2 | 0 |
| `.temp/release_loop_fresh.wtd` (allocation + release inside the loop) | Accept | 1 | 0 |
| `.temp/release_both_branches.wtd` (one release on each branch) | Accept | 1 | 0 |

| Check | Result |
| --- | --- |
| `cargo test --lib ownership_gate` | **159 passed / 0 failed** (includes the release battery and the seeding/alias regressions) |
| `cargo test --test ownership_ffi_pointer` | **12 passed / 0 failed** (+5 production-pipeline tests) |
| `cargo test --lib` | **1883 passed / 2 failed / 7 ignored** — the same two known environmental `qamar::compile` toolchain-search reds; zero new failures |
| `ownership_memory_api` / `ownership_memory_safety` / `ownership_builtin_return_move` | 2 / 28 / 1 passed, 0 failed |
| `b6_arena_gate_report` / `ownership_r8_gates` / `ownership_stress_tests` | 3 / 4 / 18 passed, 0 failed |
| All `tests/ownership_*.rs` (26 binaries) | 19 green; the 7 red binaries are exactly the pre-existing/test-file issues in the row below — no allocator or release fixture among them |
| Gate on `compiler/combined.sha` (`--dump-gate-report --stop-after mir`) | **Accept**, 7/7 Satisfied; 42 moves, 449 drops, 491 destructions, 4 borrows, 2 NLL; 0 gaps / 0 violations (unchanged) |
| Known pre-existing reds (not regressions) | `qamar::compile` ×2 (environmental); `e032_differential_parity::authority_architecture_guard` (the banned pattern exists in HEAD at `src/lib.rs:474`); `ownership_edge_cases::edge_copy_type_in_struct` and `ownership_r4_gates` ×2 (all-Copy struct policy, documented stale family); `ownership_gate_identity_real_tests` / `_mapping_tests` (real-program `span.file` is 0); `ownership_r3b` (pass-engine `Location.seq` 1 vs 0); `ownership_gate_e2e_halt` ×4 (documented); `ownership_signature_key_cells` ×2 (untracked test expecting `E20001`/`E30003` for a name miss, while the current contract deliberately reports `E30010` per `AO-E30003-DIAGNOSTIC-CONTRACT-01`) |
| Test-host note | `TMP` and `TEMP` must BOTH point at a writable directory. Setting only one leaves `tempfile` tests (qamar toolchain search, diagnostics report) failing with `PermissionDenied` on `A:\Temp`; that failure is environmental, not compiler behaviour. |

**Residuals.**

* Release linearity is intraprocedural. Passing a pointer to another function,
  returning one, or receiving one as a parameter ends its token: cross-function
  release balance, including `تحرير` on a pointer produced by an FFI function
  outside the registry, stays unjudged.
* Aliases are tracked only through whole-local `Copy`/`Move`/`Cast`. Storing a
  pointer into a struct field and loading it back yields an untracked value
  (missed violation, never a fabricated one).
* A local's map is a set of possible tokens, not a per-token correlation with
  each alias: at a join a local may hold two tokens while an alias holds one,
  and releasing the union marks the alias released even on a path where it was
  not. Like the loop case this over-reports (fail-closed), never misses a
  release.
* Token identity is a static call site, so loop iterations share one token. A
  per-iteration allocation is re-minted and stays clean, but an alias that
  outlives its iteration can make a later legitimate release look like a repeat
  release (fail-closed over-report; no feasibility solver).
* Non-simple argument places (e.g. a release of `p.field`) are not judged, and
  indirect callees (function values) carry no symbol for the allocator/release
  comparison.
* `حجم_المتجه` remains unmapped in `builtin_runtime_name`; `ذاكرة.sha` remains
  outside `STDLIB_FILES`; exact integer widths and the legacy array ABI
  (E0.3.6) remain open as recorded in continuation 9.

### 2026-11-01 continuation 11 — use-after-release and the untyped-pointer false reject

**Goal.** Continuation 10 judged RELEASE linearity only. Two measured defects
remained:

1. **Use-after-release was accepted.** `.temp/uar_typed_probe.wtd`
   (`مؤشر<عدد>`, write+read, `تحرير(ع)`, read again) compiled with
   `verdict=Accept`. The token was marked RELEASED and then never consulted
   again: nothing judged a memory ACCESS.
2. **Untyped raw-pointer reads were falsely rejected.** `حجز` returns
   `Pointer(Unknown)`; a dereference temp is typed `Unknown`, which the
   classifier conservatively calls `Drop`. The missing-drop sweep then required
   a scope drop the backend never emits, so `.temp/uar_probe.wtd` was Reject
   with `OGA-DROP-MISSING-DROP` for its two read temporaries — the wrong
   reason, and a false reject for legal read-only raw-memory code.

**Changes.**

1. **`DBLFREE-RELEASE-U1` (use-after-release)** — a third release-axis
   diagnostic under the same OGA-DBLFREE obligation (still exactly seven
   obligation slots). `DBLFREE_ACCESS_SYMBOLS` names the runtime intrinsics that
   read/write through their pointer arguments (`shahin_copy_memory`,
   `shahin_memory_copy`, `shahin_zero_memory`, `shahin_memory_equal`,
   `shahin_strdup`). `analyze_release_linearity` now judges, against the state
   BEFORE each statement/terminator:
   * an `Assign` whose destination projects through `Deref` (a write `*p = …`),
     via `dereferenced_pointer(dest)`;
   * every dereference the rvalue reads (`Rvalue::Dereference`, and any operand
     or borrowed place whose FIRST projection is `Deref`), via
     `rvalue_access_locals`;
   * every simple-local pointer argument of an access intrinsic.
   `judge_released_access` skips handles with no allocator token (untracked
   provenance is never judged), counts each `(block, statement, local)` judged
   site once in `dblfree_sites_checked`, and records `DBLFREE-RELEASE-U1` when
   any carried token has RELEASED on a reaching path. `OGA-DBLFREE`'s
   Failed/Satisfied reasons now name U1 and the access-site count.
2. **Dereference-loaded temporaries are borrowed views, not owners**
   (`is_deref_initialized_view`). A local whose ONLY whole-value
   initializations are `Rvalue::Dereference` loads is exempt from the
   missing-drop sweep: the raw pointer does not convey ownership of the pointee
   (§3.6, INV-FFI-12), the load is a shallow read, and the shipping lowering
   emits no drop for it. The exemption is withheld when the local is a
   parameter, receives a call result, has a non-dereference whole-local write,
   or has any drop/move/emission/alias record — a genuine owner can never hide
   behind it.

**Verification.** Gate probes (`--dump-gate-report --stop-after mir`):

| Probe | Verdict | `dblfree_sites_checked` | `dblfree_violation` |
| --- | --- | --- | --- |
| `.temp/uar_typed_probe.wtd` (typed pointer read after release) | Reject, `DBLFREE-RELEASE-U1` block 3 stmt 0 | 4 | 1 |
| `.temp/uar_probe.wtd` (untyped pointer read after release) | Reject, `DBLFREE-RELEASE-U1` block 3 stmt 0 (was Reject for the wrong reason, `OGA-DROP-MISSING-DROP`; OGA-DROP is now Satisfied) | 4 | 1 |
| `.temp/uar_intrinsic_probe.wtd` (`ذاكرة_امحح` after `تحرير`) | Reject, `DBLFREE-RELEASE-U1` block 2 stmt 0 | 2 | 1 |
| `.temp/uar_legal_probe.wtd` (untyped write+read BEFORE release) | Accept, OGA-DROP Satisfied | 3 | 0 |
| release probes from continuation 10 (double, alias×2, hoisted loop, legal×4) | unchanged (Reject×4 / Accept×4) | unchanged | unchanged |

| Check | Result |
| --- | --- |
| `cargo test --lib ownership_gate` | **164 passed / 0 failed** (+5 UAR unit fixtures: read-after-release, write-after-release, intrinsic-after-release, read-before-release clean, untracked-deref not judged) |
| `cargo test --test ownership_ffi_pointer` | **15 passed / 0 failed** (+3 production tests: typed UAR Reject with U1, read-before-release Accept with 3 judged sites, untyped read-before-release is not a missing drop) |
| `cargo test --lib` | **1888 passed / 2 failed / 7 ignored** — same two known environmental `qamar::compile` reds; zero new failures |
| All `tests/ownership_*.rs` (29 binaries incl. loop-cells, goldens, regression) | 22 green; the same 7 red binaries as continuation 10, with the same failing cells (all-Copy struct policy ×3, `span.file` ×2, `Location.seq` ×1, e2e halt drivers ×4, `E30010` contract ×2) — no allocator, release, or dereference fixture among them |
| Gate on `compiler/combined.sha` | **Accept**, 7/7 Satisfied; 42 moves / 449 drops / 491 destructions / 4 borrows / 2 NLL; 0 gaps / 0 violations (byte-identical counters) |
| Scratch cleanup | `tests/_scratch_type_dump.rs` (type-table probe) deleted |

**Residuals.**

* Access judgement inherits every release-axis scope limit: intraprocedural,
  whole-local Copy/Move/Cast aliases only, static call-site token identity, and
  untracked provenance is never judged. A pointer passed to a user function
  that dereferences it inside is not (yet) a use-after-release.
* Only the five named memory intrinsics are known ACCESS symbols. A foreign
  function that touches the pointee carries no symbol and is not judged.
* A dereference through a place whose first projection is not `Deref` (e.g. a
  pointer loaded from a struct field) is untracked by construction.
* A pointer cast to an integer and back loses its token; the tracked
  representation is the pointer value itself.
* The borrowed-view exemption trusts the shipping lowering's choice not to drop
  dereference-loaded temporaries. If that lowering ever emits an owned copy of
  a Drop pointee, this exemption must be revisited with it.

### 2026-11-01 continuation 12 — interprocedural release ownership

**Goal.** Continuations 10–11 judged release/access linearity inside ONE
function. A caller that released a handle already released by a callee, or a
callee that read a handle the caller had freed, was invisible:
`.temp/interproc_callee_release.wtd` (callee `تحرير(p)`, caller `تحرير(p)` again)
compiled with `verdict=Accept`. The next package extends the SAME OGA-DBLFREE
obligation across direct calls without adding an eighth obligation slot.

**Design.** Parameter slots are seeded at entry with
`TokenId::Param(index)` ("the caller's allocation arrived here"). Each function
contributes a monotone summary `CalleeSummary { accessed_params,
consumed_params, returns_owned }`, produced by re-running the identical
intraprocedural fixpoint with `emit = false`; `compute_release_summaries`
iterates functions to a call-graph fixpoint. Termination is structural: the
summary is a triple of finite sets that only grows, so recursion converges
instead of inlining. At a direct `Terminator::Call` the summary is applied
against the pre-call state:

* `consumed_params[i]` → `judge_release` on the i-th argument, so a caller
  release after a callee release is `DBLFREE-RELEASE-R1` and consumes the token;
* `accessed_params[i]` → `judge_released_access` on the i-th argument, so a
  caller memory access after a callee release is `DBLFREE-RELEASE-U1`;
* the call destination mints a fresh `TokenId::Site` iff the callee is an
  allocator builtin or `returns_owned`, making a maker function's result the
  caller's allocation (releasable exactly once).

`Terminator::Return` now judges the escape itself: returning a value carrying a
RELEASED `Site` token is `DBLFREE-RELEASE-U1`, and returning a value carrying a
LIVE `Site` token sets `returns_owned` for that summary round. A returned
`Param` token never mints ownership — returning a borrowed parameter is not an
allocation. Escape records no "accessed" fact (otherwise identity functions
would advertise their parameters as accessed and inflate every caller site).

**Changes (single file, `src/ownership_gate.rs`).**

1. `TokenId::{Site, Param}`; `ReleaseState::seed_parameter`; access/escape facts
   in `ReleaseFacts`; `CalleeSummary::{from_facts, union}`.
2. `ReleaseCtx` carries the function name, summary table, and per-function
   dedup sets so a site is counted once even across fixpoint rounds.
3. `analyze_release_linearity(func, summaries, emit, …)` returns
   `ReleaseFacts`; `evaluate_dblfree` computes summaries once, then re-runs each
   function with diagnostics enabled.
4. New reason strings name R1/U1 and count destruction/release/access/escape
   sites.
5. Doctrine comment updated to state the interprocedural model and the precise
   remaining scope.

**Verification.** Gate probes:

| Probe | Verdict |
| --- | --- |
| `.temp/interproc_callee_release.wtd` (callee frees, caller frees again) | Reject, `DBLFREE-RELEASE-R1` (was Accept) |
| `.temp/interproc_clean.wtd` (only the callee frees) | Accept |
| `.temp/interproc_access_after_release.wtd` (caller frees, then callee accesses) | Reject, `DBLFREE-RELEASE-U1` |
| `.temp/interproc_callee_uar.wtd` (callee frees the caller's handle, then reads it inside the callee) | Reject, `DBLFREE-RELEASE-U1` inside the callee (`function=w_x633x64ax626x647`) |
| `.temp/interproc_maker.wtd` (callee returns an allocation, caller frees twice) | Reject, `DBLFREE-RELEASE-R1` |
| `.temp/interproc_maker_clean.wtd` (same maker, caller frees once) | Accept |
| `.temp/interproc_transitive.wtd` (release composed through two levels) | Reject, `DBLFREE-RELEASE-R1` |
| continuation 10/11 release and UAR probes | unchanged |

| Check | Result |
| --- | --- |
| `cargo test --lib ownership_gate` | **174 passed / 0 failed** (+10 interprocedural unit fixtures: callee-release R1, callee-only clean, callee-access U1, callee-internal UAR, owned return tracked, owned return released once, returning a parameter does not mint, transitive summaries, recursive summary fixpoint, returning a released allocation is U1) |
| `cargo test --test ownership_ffi_pointer` | **21 passed / 0 failed** (+6 production tests: callee release → caller R1, callee-only release Accept, callee access U1, callee use-after-release Reject, owned callee return tracked at the call site, transitive composition) |
| `cargo test --lib` | **1898 passed / 2 failed / 7 ignored** — the same two known environmental `qamar::compile` reds; zero new failures |
| Ownership integration binaries | same 7 red binaries and the same 13 failing cells as continuation 11 (all-Copy struct policy ×3, `span.file` ×2, `Location.seq` ×1, e2e halt drivers ×4, `E30010` contract ×2); no allocator/release fixture among them |
| Gate on `compiler/combined.sha` | **Accept**, 7/7 Satisfied; 42 moves / 449 drops / **502** destructions / 4 borrows / 2 NLL; 0 gaps / 0 violations (count rises from 491 only because caller/callee argument sites are now anchored; verdict and violations unchanged) |

**Residuals.**

* Summaries exist for DIRECT calls only; an indirect call (function value) has
  no symbol and contributes nothing.
* A pointer reaching the analysis from a field load, a foreign allocator, or an
  extern declaration carries no token and is never judged (unchanged from
  continuation 10, now explicitly excluding only these sources).
* Summaries are path-insensitive (a set union over the callee's paths, Model A):
  a callee that frees a parameter on ONE path advertises it as consumed on all,
  so a caller release after a path where the callee did not free is
  R1 (fail-closed over-report, never under-report).
* Loop iterations still share a static site token; recursion is summarised, not
  unrolled, so a token released on one recursive path and again after return is
  R1 (Model A, possible-on-any-path), while a path-sensitive Accept is not
  attempted.
* Arena path remains unchanged and experimental under owner disposition U-2(a).

### 2026-11-01 continuation 13 — field-carried allocator tokens

**Goal.** Continuations 10–12 tracked allocator provenance through whole
locals, arguments, and (via summaries) direct calls. A pointer STORED INTO A
STRUCT FIELD and loaded back lost its token: `.temp/field_store_probe.wtd`
(`س.ع = حجز(8)`, `تحرير(س.ع)`, `تحرير(س.ع)`) compiled with `verdict=Accept`,
and the same held for a struct literal, a field-to-field copy, and a
use-after-release through a field. The release model was whole-local only.

**Design.** Tracked identity is now FIELD-QUALIFIED:

* `PlaceKey = (LocalId, Vec<String>)`, keyed by declaration-ordered field
  NAMES. Names, not numeric ids, because a store names its field by index
  (`Projection::Field`) while a load names it textually
  (`Rvalue::FieldAccess { field }`). `MirFunction::struct_layouts` (already
  materialised by `ast_to_mir::attach_struct_layouts`) is the bridge in both
  directions.
* Copy/Move/Cast, field store, field load, struct literal, and field-to-field
  copy all carry the exact token set. A write to a whole local clears every
  field subtree of that local; a write to a field clears exactly that subtree
  and leaves sibling fields untouched (subtree, not prefix, match).
* A place the layout cannot resolve (dynamic index, `Deref` root, enum
  downcast, unregistered type) yields no key and is untracked — never guessed.
  A simple local needs no layout, so hand-built MIR (and summary fixtures) keep
  working.
* `pointer_place` is the projection prefix before the first `Deref`:
  `*p → p`, `*س.ع → س.ع`. It is the place whose token is judged for an access,
  so field-carried reads and writes go through the same judge as whole-local
  ones.
* ACCESS is judged against the state BEFORE the statement, now including a
  WRITE through a field-carried handle (`*س.ع = v`). The previous ACCESS
  judgement already covered rvalue dereferences and intrinsic arguments.

**Changes.**

1. `src/ownership_gate.rs` — `PlaceKey`, layout-bridged `place_key`,
   `pointer_place`; token flow over field-qualified places (store, load,
   literal, field-to-field); subtree kills; field unit-test battery (7
   fixtures: field-store R1, field-load alias R1, literal R1, field-to-field
   R1, field read-after-release U1, two-fields-once-each clean, unknown layout
   not judged).
2. `src/mir_optimize.rs` — `copy_propagation` treated a field-projected
   destination as a whole-local alias, so a later whole-struct read could be
   retargeted to a torn value. It now removes only the projected destination
   key and invalidates whole-struct aliases that pointed at it, then continues.
   Regression test
   `copy_propagation_field_store_establishes_no_whole_local_alias` asserts the
   `FieldAccess` object local is unchanged and a later `Copy` still reads the
   original local.
3. `src/ast_to_mir.rs` — new `resolve_lvalue_place` resolves an lvalue
   expression (`Identifier`, `FieldAccess` chain, name-folded `ه/ة`) to a
   `(Place, TypeId)`; both deref-assignment branches
   (`DereferenceExpression` and prefix `*`) build the destination place from it
   and append `Projection::Deref`. Before this, `*س.ع = v` was read into a dead
   temporary and then removed by DCE — a silent dropped store.
4. `src/mir_to_ir.rs` — `emit_pointer_store` extracted from the simple-deref
   store path; a new `generate_assign_ir` branch handles a `Deref` at index
   `> 0` by computing the address of the pointer place (`س.ع`), loading it, and
   storing through it. The end-to-end fixture prints 42 and the IR contains
   `store i64 42`.
5. `tests/ownership_ffi_pointer.rs` — 8 production tests: field store R1,
   field load alias R1, struct literal R1, field-to-field copy R1, field read
   after release U1, two fields released once each Accept, field-carried write
   is a real store (IR assertion), field-carried write after release U1.

**Verification.** Gate probes (`--stop-after mir --dump-gate-report`):

| Probe | Verdict | `dblfree_sites_checked` |
| --- | --- | --- |
| `.temp/field_store_probe.wtd` (`س.ع = حجز(8)`, free twice) | Reject, `DBLFREE-RELEASE-R1` block 2 stmt 1 | 2 |
| `.temp/field_load_probe.wtd` (load field, free local and field) | Reject, `DBLFREE-RELEASE-R1` block 2 stmt 1 | 2 |
| `.temp/field_literal_probe.wtd` (struct literal carries the token) | Reject, `DBLFREE-RELEASE-R1` block 2 stmt 1 | 2 |
| `.temp/field_field_copy_probe.wtd` (`ق.ع = س.ع`, free both) | Reject, `DBLFREE-RELEASE-R1` block 2 stmt 1 | 2 |
| `.temp/field_uar_probe.wtd` (field-carried read after release) | Reject, `DBLFREE-RELEASE-U1` block 2 stmt 1 | 2 |
| `.temp/field_write_uar_probe.wtd` (`*س.ع = 7` after release) | Reject, `DBLFREE-RELEASE-U1` on `Local{0,[Field(0)]}` block 2 stmt 0 | 2 |
| `.temp/field_clean_probe.wtd` (single release through the field) | Accept | 1 |
| `.temp/field_two_probe.wtd` (two fields, once each) | Accept | 2 |
| `.temp/field_init_probe.wtd` / `field_init_ptr_probe.wtd` (init-only) | Accept | 0 |
| continuation 10–12 release/interproc probes | unchanged | unchanged |

| Check | Result |
| --- | --- |
| `cargo test --lib ownership_gate` | **181 passed / 0 failed** (+7 field fixtures) |
| `cargo test --test ownership_ffi_pointer` | **29 passed / 0 failed** (+8 field production tests) |
| `cargo test --lib` | **1906 passed / 2 failed / 7 ignored** — the same two known environmental `qamar::compile` reds; zero new failures |
| Ownership integration binaries | 31 binaries; the same 7 red binaries and **12** failing cells (all-Copy struct policy ×3, `span.file` ×2, `Location.seq` ×1, e2e halt drivers ×4, `E30010` contract ×2). Continuation 12 recorded "13"; the listed categories sum to 12 and the measured count is 12 — a counting slip, not a new red. No allocator/release/field fixture among them |
| Gate on `compiler/combined.sha` | **Accept**, 7/7 Satisfied; 42 moves / 449 drops / 502 release-axis sites / 4 borrows / 2 NLL; 0 gaps / 0 violations (byte-identical to continuation 12; no corpus function stores a pointer into a field yet) |
| End-to-end | `.temp/field_e2e_probe.wtd` prints `42`, exit 0; IR contains `store i64 42` |

**Residuals.**

* Token flow follows only NAMED, layout-resolvable field paths. A dynamic
  index, an enum downcast, a `Deref`-rooted place (a pointer loaded from
  `*p`), and an unregistered struct type are untracked.
* Source-level `(*p).f` is still not supported: the parenthesized dereference
  loses the pointee type in the front end (`E20004`), so the supported
  spellings are `p.f` (implicit dereference) and `*p = v` / `*س.ع = v`. This is
  a front-end typing gap, not a gate gap.
* A callee that returns an AGGREGATE containing an allocation does not mint a
  token for the inner field (summaries speak about the returned value's own
  token, and struct returns carry none).
* Struct-copy aliasing is a MOVE in the shipping front end; a by-value struct
  copy that has not moved a field-carried pointer is not judged (unchanged
  from continuation 10's whole-local rule).
* The arena path has no `struct_layouts` population and is not extended; it
  remains experimental/fail-closed under U-2(a).
* Everything from continuation 12's residual list still holds (indirect and
  extern calls, foreign allocators, path-insensitive summaries, static
  loop-site token identity, Model A over-reporting).

### 2026-11-01 continuation 14 — caller-visible pointee effects and exact coverage

**Goal.** A reference parameter names caller memory. Continuation 12 judged the
parameter *value* (the handle passed in), and continuation 13 judged named
fields of a struct held by the callee itself. Neither could judge what a callee
does beneath a reference: `ص.ع = هـ`, `تحرير(ص.ع)`, or reading `*ص.ع`. This
continuation makes those three effects caller-visible, and makes the coverage
counters exact while doing it.

**Mechanics.**

1. `ReleaseFacts` / `CalleeSummary` gained four effect sets keyed by
   `(param index, field path)`: `field_writes`
   (`BTreeMap<..., BTreeSet<FieldSource>>` with `FromParam(n)`,
   `FromPointeeField(n, path)`, `Fresh`), `field_unknown_writes`,
   `field_releases`, `field_accesses`. `union` merges all four; the summaries
   fixpoint is unchanged.
2. In the callee, the assignment handler computes `param_field_of` on the
   destination key and records the write (`record_field_write`) from the
   rvalue's tracked tokens: a pointer parameter contributes `FromParam`, a
   parameter field contributes `FromPointeeField`, and a `Site`/`Field` token
   (an allocation minted inside the frame or stored by an inner call)
   contributes `Fresh`. A literal store (`ص.ق = 5`) is not an evidence gap; an
   unnamed value is `field_unknown_writes`.
3. `judge_release_key` / `judge_released_access_key` still judge a
   parameter-field site locally when the callee itself minted the token there,
   but always record the fact so the call site can judge it where the pointee
   identity is known.
4. `apply_parameter_effects` at a direct call site: writes first (may-union;
   `Fresh` mints `TokenId::Field(block, statement, ordinal)`, kept distinct from
   `Site` so a returned allocation and a stored one at the same call are never
   conflated), then unknown writes (`forget` + `unknown-effective-value`
   coverage), then releases (R1/U1 via `judge_release_key`), then accesses
   (U1 via `judge_released_access_key`). The order serves store-then-free and
   free-then-read; `effect_targets` resolves the argument's address-of
   pointee may-set (`t = &س`, `ReleaseState::pointees`) extended by the effect
   path and validated against the caller's layout. When the pointee is
   unknown, `pass_through_field_key` re-exports the effect through an
   intermediate reference parameter so the contract composes over the call
   graph; otherwise the site is `unknown-pointee` coverage.
5. `collect_pointee_aliases` (new): the shipping lowering never dereferences a
   parameter field directly. It copies the whole pointee (`Local1 = *ص`) and
   reads `Local2 = Local1.ع`, so the parameter-root token model saw nothing. A
   forward may-analysis over `MirCfg` tracks `PointeeOrigin = (param, path)`
   for every copied value; a dereference or a release/access intrinsic call on
   a value with a non-empty origin path records the corresponding
   `(param, path)` fact. Copying a pointer is not an access.
6. Coverage exactness: the same pass returns the callee sites it reattributes;
   `judge_release_key` / `judge_released_access_key` skip the
   `no-allocator-anchor` record for a mirrored site, so the interprocedural
   judgement is not also counted as an evidence gap (the UAR probe previously
   produced 2 such entries). The `unresolved-place` reason was structurally
   unreachable at release/access call sites because `call_pointer_argument` and
   the access branch pre-filtered unresolvable places (`*p`, index,
   downcast); both extractors now return the raw place so the judgement
   records `unresolved-place` instead of dropping the site silently.

**Verification.**

| Probe (`--stop-after mir --dump-gate-report`) | Verdict | Site | `dblfree_unanchored` |
| --- | --- | --- | --- |
| `.temp/pointee_effect_probe.wtd` (`ص.ع = هـ`, free `هـ` then `س.ع`) | Reject, `DBLFREE-RELEASE-R1` block 3 stmt 1 | 2 | 0 |
| `.temp/pointee_accept_probe.wtd` (`ضع(&س, حجز(8)); تحرير(س.ع)`) | Accept | 1 | 0 |
| `.temp/pointee_uar_probe.wtd` (`ضع; تحرير(هـ); اقرأ(&س)` reads `*ص.ع`) | Reject, `DBLFREE-RELEASE-U1` block 3 stmt 3 | 3 | 0 |
| `.temp/pointee_transitive_probe.wtd` (main → نظف → حرر_العقدة frees `ص.ع`) | Reject, `DBLFREE-RELEASE-R1` block 3 stmt 1 | 4 | 0 |

| Check | Result |
| --- | --- |
| `cargo test --lib ownership_gate` | **194 passed / 0 failed** (+13 continuation-14 fixtures: `Fresh`/`FromParam`/`FromPointeeField` writes, callee field release R1/clean, mirrored read U1, pass-through, and one test per coverage reason) |
| `cargo test --test ownership_ffi_pointer` | **33 passed / 0 failed** (+4 production tests on the four probe programs) |
| `cargo test --lib` | **1919 passed / 2 failed / 7 ignored** — the same two known environmental `qamar::compile` reds; zero new failures |
| Ownership integration binaries (~30) | the same 7 red binaries / **12** failing cells as continuation 13 (all-Copy struct policy ×3, `span.file` ×2, `Location.seq` ×1, e2e halt drivers ×4, `E30010` contract ×2); no allocator/release/pointee fixture among them |
| Gate on `compiler/combined.sha` | **Accept**, 7/7 Satisfied; 42 moves / 449 drops / **502** release-axis sites / 4 borrows / 2 NLL; 0 gaps / 0 violations / `dblfree_unanchored=0` (byte-identical to continuation 13) |
| End-to-end | `.temp/field_e2e_probe.wtd` prints `42`, exit 0 |

**Residuals.**

* Pointee effects are NAMED-FIELD effects. A callee writing the whole pointee
  (`*ص = ...`), a dynamic index, a downcast, or a `Deref`-rooted alias stays
  coverage (never a guessed judgement).
* An effect reaches caller memory only through the address-of may-set. A
  reference obtained without a `Borrow` assignment (a foreign allocator or a
  pointer parameter of the caller) is `unknown-pointee` coverage.
* Summaries are path-insensitive; a store on one branch and a release on
  another are may-effects (Model A), which can only over-report.
* Everything from continuation 13's residual list still holds (aggregate
  returns, source-level `(*p).f`, extern/indirect callees, static loop-site
  token identity, arena path under U-2(a)).

### 2026-11-01 continuation 15 — owned heap-string provenance in the release axis

**Goal.** Continuations 10–14 gave allocator tokens to raw pointers, fields,
references and calls. A string in this language is also an owned heap handle,
but the release axis treated it as foreign: every `تحرير(نص)` on a string
literal-backed local was coverage, not a judgement. This continuation makes
the backend's actual string semantics visible to the gate, so a literal-backed
string is an allocation like any other and is judged exactly-once.

**Measured backend semantics (evidence, not assumption).**

1. A string literal stored into an owning slot is materialised with
   `shahin_strdup` (`mir_to_ir.rs`, string-literal stores); a struct literal's
   string fields each mint their own copy.
2. A `Str` place is freed at scope exit via `emit_heap_handle_drop(...,
   "shahin_free")` (`mir_to_ir.rs` ~2303).
3. A whole-local `Move` nulls the source; a `Copy` of a `Str` is a shallow
   pointer copy (a struct `Copy` deep-clones).
4. `shahin_free` (`qamar/runtime.c`) untracks then `free(ptr)` — it never
   nulls the slot and never retires the scheduled drop. So explicit
   `تحرير` plus scope drop on the same string place is a real double free.
5. A field read into an unnamed temp is a strdup duplicate while the field
   keeps its pointer; a named-destination field read is a move.
6. A function returning a string literal hands the caller a heap copy
   (strdup at the return).

**Mechanics.**

1. `TokenId::Literal(BlockId, usize, usize)` joins `Site`, `Param`, `Field`
   as a release-axis token identity. A literal store mints one; struct
   literals mint per-field ordinals; an unnamed field-read temp mints a
   duplicate on the same channel.
2. `DBLFREE_ALLOC_SYMBOLS` now includes `shahin_strdup` (mint, argument only
   read); `DBLFREE_CONSUMING_ALLOC_SYMBOLS` keeps `shahin_realloc` as the only
   consume-plus-mint allocator (`consumes_allocation()`).
3. `judge_scheduled_drop` consumes tokens at every scheduled `Drop` of a
   string-bearing place, recursing through `MirFunction::struct_layouts`; a
   drop of an already-released token is `DBLFREE-RELEASE-R1`. Parameters are
   excluded (a parameter handle is never minted by this frame). The place
   machine and the release axis share one `sites_checked` counter, so the
   drop judgement does not increment it — `seen_sites` dedupes across fixpoint
   rounds and the double count found by the unit battery is gone.
4. String `TypeId`s are derived program-wide (`program_string_types`): arena
   `TypeId`s are global, so a type one function shows bearing a string literal
   is a string type in every function — including a caller whose own MIR never
   spells a literal (a maker returns `نص`, the caller only calls it). Without
   the union, a returned owned string's scheduled drop went unrecognised.
5. A named-destination field read is a move: the source token is forgotten, so
   the destination owns it and no second release is judged.
6. `returns_owned` also covers a function returning a string constant (the
   backend strdups it at the return), so the call destination mints a fresh
   token.

**Verification.**

| Probe (`--stop-after mir --dump-gate-report`) | Verdict | Site | `dblfree_unanchored` |
| --- | --- | --- | --- |
| `.temp/probe_strdup_double_free.wtd` (literal local, explicit free + scope drop) | Reject, `DBLFREE-RELEASE-R1` block 2 stmt 0 | 2 | 0 |
| `.temp/probe_maker_literal.wtd` (maker returns a literal; free + drop) | Reject, `DBLFREE-RELEASE-R1` block 2 stmt 0 + block 3 stmt 0 | 3 | 0 |
| `.temp/probe_maker_free_once.wtd` (maker string; explicit free only) | Reject, `DBLFREE-RELEASE-R1` block 2 stmt 0 | 2 | 0 |
| `.temp/probe_string_field_literal.wtd` (`تحرير(س.محتوي)` twice) | Reject, 2× `DBLFREE-RELEASE-R1` (temp duplicates) | 5 | 0 |
| `.temp/probe_string_move_local.wtd` (owned string whole-local move) | Accept | 2 | 1 `unknown-callee` |
| `.temp/probe_string_move_struct.wtd` (owned string field move) | Accept | 3 | 1 |
| `.temp/probe_string_field_read.wtd` (field read into a named local) | Accept | 2 | 1 |
| `.temp/probe_string_free_once.wtd`, `.temp/probe_move_local_print.wtd` | Accept | — | — |

| Check | Result |
| --- | --- |
| `cargo test --lib ownership_gate` | **200 passed / 0 failed** (+6 continuation-15 unit tests: literal double release R1, move clears the source, temp duplicate R1 and field retention, temp bound to a named local is double-dropped, returned literal owned at the call site) |
| `cargo test --test ownership_ffi_pointer` | **39 passed / 0 failed** (+6 production tests: literal twice, maker once, maker twice, string struct field twice, owned-string move accepted, field-read-into-a-named-local accepted as a projected move) |
| `cargo test --lib` | **1927 passed / 0 failed / 7 ignored** (with `TEMP=A:\wtd\.shahin_tmp`; the two `qamar::compile` reds are a TEMP-placement artifact inside the worktree, not code) |
| Gate on `compiler/combined.sha` | **Accept**, 7/7 Satisfied; 42 moves / 449 drops / **502** release-axis sites / 4 borrows / 2 NLL; 0 gaps / 0 violations / `dblfree_unanchored=7` (`unknown-callee:7` — string handles now anchored to literal tokens and passed to the unsummarised stdlib externs `shahin_strlen`, `shahin_char_at`, `shahin_string_substring`, `shahin_string_concat`, `shahin_char_to_string`, `print_str`; coverage only, verdict unchanged) |
| Continuation-14 probes | unchanged: field/pointee/interproc positives Reject, the four clean/legal programs Accept |

**Residuals.**

* The carrier-less shape `متغير ل = س.محتوي` (a temp field read shallow-copied
  into the named local, with drops for both) is still rejected by the gate —
  correctly: a `Str` `Copy` is a shallow pointer copy. The shipping pipeline
  never produces it (the materialized move carrier turns the consuming read
  into a projected `Move`); only a harness that skips carrier materialization
  does. Continuation 16 made the integration harness faithful to `main.rs`
  and pinned the shape as a gate robustness case, so this is no longer a
  front-end residual.
* A handle from a foreign string allocator (`shahin_string_concat`,
  `shahin_string_substring`, `shahin_char_to_string`) carries no token and
  stays `unknown-callee` coverage.
* A string literal passed directly as a call argument mints no token; only a
  literal stored into an owning place does.
* Arrays and optionals of strings are not descended.
* String-type evidence is literal-driven: a type is a string type because some
  function shows it bearing a literal or the layout is `Str`; a foreign
  string-shaped handle in a program with no literal is coverage.
* Everything from continuation 14's residual list still holds (named-field
  pointee effects only, address-of may-set only, path-insensitive may-effects,
  aggregate returns, extern/indirect callees, static loop-site token identity,
  arena path unchanged under U-2(a)).

### 2026-11-01 continuation 16 — harness fidelity and the silent loop drop

**Goal.** Continuation 15 left one residual: a field read into a named local
appeared to double-drop on "raw MIR". The follow-up was to fix the front end.
It turned out the front end is correct: the integration harness was not the
shipping pipeline, and the difference was two missing preparation steps.

**What was actually happening.**

1. `main.rs` runs parse → `normalize_program` → `analyze_with_arena` →
   `materialize_move_facts_ast` + `materialize_borrow_facts_ast` →
   `generate_mir_from_program`. The integration harness stopped after the
   legacy `SemanticAnalyzer::analyze` and lowered with a fresh, empty arena.
2. Without a materialized move carrier, `lower_consuming_expression` has no
   canonical fact for `س.محتوي`, so the read stays a `Copy` through an unnamed
   `Rvalue::FieldAccess` temp with drops for both. A `Str` `Copy` is a shallow
   pointer copy, so that shape is a genuine double drop — which the gate
   rejects, exactly as it should.
3. With the carrier materialized, the same source lowers as a projected
   `Move`, the temp disappears, and the field's drop is retired. The shipping
   CLI has always produced this shape (verified with `--dump-before` and an
   instrumented fact lookup: `fact=true` on the CLI, `fact=false` in the
   harness).

**Mechanics.**

1. `tests/ownership_ffi_pointer.rs::lower_production` now mirrors `main.rs`:
   normalize for analysis, keep the parser AST for lowering (production
   analyzes the normalized tree but lowers the original), set the arena pool
   from the session interner, materialize both carriers on the lowered AST,
   and take struct/enum views from the arena.
2. `gate_report` builds the same transport `main.rs` builds: symbol strings,
   node-type ids, and the canonical borrow/move tables from the arena. The
   previous empty canonical tables made every provenance obligation vacuous
   in this harness; the release axis did not need them, but the move
   obligation did.
3. The former `..._is_rejected_on_raw_mir` test is now
   `a_string_field_read_into_a_named_local_is_a_move_and_is_accepted`
   (0 violations / 0 gaps / 1 `unknown-callee` at `اطبع`). The hand-built
   unit test in `ownership_gate` that pins the carrier-less shape stays: the
   gate must reject that MIR wherever it arrives.

**A real latent defect surfaced while isolating the difference.**
`normalize_program` rewrites `طالما` into a `LoopExpression`, and the legacy
AST→MIR lowering has no `LoopExpression` arm; its dispatcher falls through to
"skip for now", so lowering a NORMALIZED program silently erases every loop
body (measured: the whole `طالما` block vanished, leaving two blocks).
Production never hits it because it lowers the parser AST, but the in-crate
Path B gate harness (`path_b_drive`) does lower normalized MIR. The lowering
now emits a diagnostic when a `LoopExpression` reaches it instead of silently
dropping the body.

The same silent-drop pattern had a production-reachable instance: the parser
emits `RepeatExpression` for `كرر N { ... }`, and the lowering had no arm for
that either, so every `كرر` body vanished from compiled programs (measured on
the shipping CLI: two blocks, no print call). `lower_repeat_expression` now
lowers it like the for-loop scaffold — count evaluated once into a local, a
counter local, condition/body/increment/exit blocks, and break/continue
targets, with `continue` routed through the increment — and
`.temp/probe_repeat.wtd` prints `مرحبا` three times under `--verify`.

**Verification.**

| Check | Result |
| --- | --- |
| `cargo test --test ownership_ffi_pointer` | **39 passed / 0 failed** with the production-faithful harness |
| `cargo test --lib ownership_gate` | **200 passed / 0 failed** |
| `cargo test --lib` | **1929 passed / 0 failed / 7 ignored** (+2 `ast_to_mir` tests: `test_repeat_expression_body_is_lowered`, `test_normalized_loop_expression_is_refused_not_dropped`; `TEMP`/`TMP`/`TMPDIR` = `A:\wtd\.shahin_tmp`, set with three separate exports — the `export A=B=C=x` idiom leaves `TMP=/tmp` and makes `tempfile` fail) |
| Gate on `compiler/combined.sha` | **Accept**, 7/7 Satisfied; 42 moves / 449 drops / **502** release-axis sites / 4 borrows / 2 NLL; 0 gaps / 0 violations / `dblfree_unanchored=7` (byte-identical to continuation 15) |
| Probes | `probe_string_field_read` Accept (2 sites, 1 `unknown-callee`), `probe_strdup_double_free` and `probe_maker_free_once` Reject with one R1 each (unchanged) |
| `كرر` end-to-end | `.temp/probe_repeat.wtd` under `--verify` prints `مرحبا` three times; MIR is 7 blocks with one `SwitchInt` and one call (previously 2 blocks and no call) |

**Residuals.**

* The integration harness now matches `main.rs`, but the in-crate
  `path_b_drive` still lowers the normalized AST; its loop coverage is
  therefore limited by the diagnostic above rather than by lowering. If the
  arena-lowering path ever becomes production, `LoopExpression` lowering must
  be implemented in `ast_to_mir`.
* Everything from continuation 15's residual list still holds (foreign string
  allocators, literal call arguments, arrays/optionals of strings, aggregate
  returns, extern/indirect callees, static loop-site token identity, arena
  path unchanged under U-2(a)).

### 2026-11-01 continuation 17 — foreign string-allocator provenance and the loop transfer

**Goal.** Close continuation 15's first residual: a handle produced by a foreign
string allocator (`shahin_string_concat`, `shahin_string_substring`,
`shahin_char_to_string`, ...) carried no token and every use was
`unknown-callee` coverage. The job was provenance, not relaxation: the new
minting had to keep every genuine double free rejected.

**Mechanics (provenance).**

1. `DBLFREE_STRING_ALLOC_SYMBOLS` lists the string producers: concat,
   substring, char/number/bool_to_string, str_copy, string_replace, file_read,
   str_merge. A call to one mints a token for its result place, so the result
   is anchored like a literal store.
2. `string_allocator_read_args` gives the handle positions of each allocator;
   those arguments are judged as accesses, not as untracked releases. Passing a
   live handle to `شاهين_string_concat` no longer looks like an unanchored
   allocation or an escaped release.
3. `DBLFREE_CONSUMING_ALLOC_SYMBOLS = ["shahin_realloc", "shahin_str_merge"]`
   is the consume-plus-mint set: the consumed handle is released at the call
   and the result is fresh, judged by the same call-site logic as
   `shahin_realloc`.

**The defect the provenance exposed.** A concatenation inside a loop is a
genuine silent miscompile in the shipping legacy lowering. `س = س + "أ"`
lowers the call into an anonymous temp and then stores it into the binding with
`Rvalue::Use(Copy)`; for `Str` that is a shallow struct load/store, so the
temp's scope `Drop` frees the allocation the binding now owns. Iteration two
reads freed memory and scope exit double-frees. The release axis also poisoned
itself: the old-value `Drop` consumed the same static-mint token
(`TokenId::Site` re-mints at the same loop site each iteration) and
`copy_place` propagated the released bit back across the loop header. The
front-end drop suppression alone is not sufficient either, because
`nll::insert_automatic_drops` schedules a drop after the temp's last use and
cannot see `moved_locals`.

**Mechanics (fix, three parts).**

1. `ast_to_mir::consume_anonymous_string_temp` records the anonymous `Str` temp
   as moved when the assignment's destination is a named `Str` binding. The
   operand stays `Copy`: a `Move` without a canonical `MirMoveRecord` is a UAM
   false Move, and the transfer is real only in the release axis.
2. `nll::transfers_owned_string_into_binding` makes `insert_automatic_drops`
   skip that temp, so no late `Drop` reintroduces the double free.
3. `ReleaseState::transfer_place` copies the source's tokens into the
   destination as LIVE and forgets the source. It is gated on the source having
   no surviving scheduled `Drop` or drop record (`scheduled_drop_locals`), so a
   hand-built MIR that still drops the temp is rejected as the double free it
   is. Re-arming rather than re-keying preserves token identity: two
   destinations that both release the transferred allocation still produce the
   second-release R1.

**Verification.**

| Check | Result |
| --- | --- |
| Gate on `compiler/combined.sha` | **Accept**, 7/7 Satisfied; 42 moves / 442 drops / **504** release-axis sites / 4 borrows / 2 NLL; 0 gaps / 0 violations / `dblfree_unanchored=1` (all `no-allocator-anchor`; continuation 15's seven `unknown-callee` anchors are resolved by the registry) |
| `cargo test --lib` | **1932 passed / 0 failed / 7 ignored** (+3 tests: loop-transfer clean, `shahin_str_merge` consumes its first argument, NLL does not drop a transferred temp) |
| `cargo test --test ownership_ffi_pointer` | **39 passed / 0 failed** |
| Probes | `probe_concat_loop` Accept (no temp drop in MIR; 2 drops, 5 `dblfree` sites), `probe_literal_loop` Accept, `probe_concat_double_free` Reject with 2xR1, `probe_concat_uaf` Reject with U1+R1 |
| MIR shape | the fixed loop body stores the call result into the binding and schedules no drop of the temp (previously 3 drops, one of them the temp) |

**Residuals.**

* `نص_دمج` maps to `shahin_str_merge` in `builtin_runtime_name` but has no
  signature in `builtin_registry.rs`, so it is unreachable end-to-end (E30010,
  "توقيع الملكية مفقود"). Merge consume semantics are pinned by an
  `ownership_gate` unit test until the signature lands.
* A `Str` copy between two NAMED locals remains shallow-alias semantics (the
  transfer recognition is deliberately limited to anonymous temps); assigning
  from a literal or a call is covered, aliasing two named strings is open.
* Everything from continuation 15/16's residual lists still holds (string
  literals passed directly as call arguments mint no token, arrays/optionals of
  strings, literal-driven string-type evidence, `path_b_drive` normalized
  lowering, arena path under U-2(a)).

### 2026-11-01 continuation 18 — merge consumption end-to-end and string use-after-release

**Goal.** Close continuation 17's first residual: `نص_دمج` was mapped to
`shahin_str_merge` in lowering but had no ownership signature, so the consume
path was only gate-tested. Closing it exposed a second, larger hole: a released
string read through `اطبع`, `طول_نص`, `حرف_في_موضع`, ... was not judged at all.

**Mechanics (merge consumption, no fact-less Move).**

1. `builtin_registry.rs`: `نص_دمج` takes `(Copy, Copy)` and returns `string`.
   The handle is a pointer; the backend passes a non-literal argument by
   pointer, so the callee's `free(str1)` is physical. A `Move` parameter would
   require a canonical move fact the arena never records for a builtin, and a
   fact-less `Move` is a UAM false Move.
2. `ast_to_mir::mark_consumed_allocator_args`: for
   `DBLFREE_CONSUMING_ALLOC_SYMBOLS`, a whole-place `Str` first argument is
   recorded in `moved_locals`/`definitely_moved_locals`, so the front-end scope
   sweeps retire it. A later simple re-binding removes it again, restoring the
   scope drop (the reassignment shape).
3. `nll::consumed_by_consuming_allocator`: `insert_automatic_drops` skips a
   local that is the consumed argument, so no late `Drop` reintroduces the
   double free.
4. `nll::terminator_transfers_local`: the escape-drop pass now treats a
   consume-plus-mint `Copy` first argument as a transfer. Without this, the
   pass scheduled the stray `Drop` that made the literal-backed merge probe
   Reject.
5. `drop_elaboration`: the successor-edge state marks the consumed `Copy`
   argument moved (alongside real `Move` arguments), so a later path does not
   re-expand a drop for it.
6. `ownership_gate`: the DROP obligation exempts exactly the consumed position
   (`consumed_by_allocator` over reachable call terminators). The release axis
   is unchanged and still judges the consumption, so a `Drop` that survives
   next to a merge is R1.
7. `mir_canonicalize::handle_argument_is_pinned`: call-argument constant
   substitution no longer folds a string-handle `Copy` into the argument of ANY
   call. The backend `strdup`s a literal argument but passes a place's pointer
   directly, so the untouched fold handed the callee a different allocation.
   At the runtime symbols that made `تحرير(أ)` on a literal-bound local a free
   of a fresh duplicate (a semantic no-op that hid the source-level
   use-after-release). At a USER callee it was worse: a callee that frees its
   `نص` parameter released a duplicate, so its consumed-parameter summary never
   reached the caller's handle and `استهلك(أ); اطبع(أ)` was a false Accept.
   Non-string arguments (sizes, indices) still fold.

**Mechanics (string use-after-release).**

1. `DBLFREE_STRING_READER_SYMBOLS` is an index-gated list (strlen,
   string_empty, string_find, string_to_number, string_to_double, char_at,
   str_compare, file_write, file_exists, file_size, show_error). Only the handle
   positions are judged; an integer index argument carries no token and must
   not manufacture a coverage gap.
2. The `اطبع` intrinsic is `Constant::Int(-1)`, not a symbol. When its first
   argument is a string-typed place, the release axis judges it as an access
   (the string overload calls `@print_str`).
3. The reader judgement reuses U1, so a reader on a released handle is the same
   counter-evidence as a dereference: one code, one verdict.

**Verification.**

| Check | Result |
| --- | --- |
| Gate on `compiler/combined.sha` | **Accept**, 7/7 Satisfied; 42 moves / 442 drops / **550** release-axis sites / 4 borrows / 2 NLL; 0 gaps / 0 violations / `dblfree_unanchored=26` (all `no-allocator-anchor`; the new reader rule examines sites that were previously not examined at all — string fields read from a by-value struct parameter into a temp remain caller memory with no local anchor) |
| Gate on the same corpus with `SHAHIN_NO_MIR_OPT=1` | **Accept**; 450 drops / **558** release-axis sites / `dblfree_unanchored=30` / 0 gaps / 0 violations — no verdict depends on the optimizer |
| `cargo test --lib` | **1941 passed / 0 failed / 7 ignored** (+9: five gate tests — reader U1, reader index gating, print U1, merge consumption R1, merge consumption clean — one NLL test — the consumed argument gets no automatic drop — two canonicalizer tests — handle arguments pinned, non-string arguments still fold — and one release-axis test — a named-string Copy alias's second drop is R1) |
| `cargo test --test ownership_ffi_pointer` | **44 passed / 0 failed** (+5: merge transfer Accept, use-after-merge U1, reader-after-release U1, a callee that frees a string parameter releases the caller's handle (U1), a callee that only reads it keeps the handle live) |
| Probes | `probe_str_merge` Accept, `probe_str_merge_owned` Accept, `probe_str_merge_reassign` Accept, `probe_str_merge_loop` Accept, `probe_str_merge_after_use` Reject U1, `probe_str_merge_after_alias` Reject U1+R1, `probe_print_after_free` Reject U1+R1 (literal-bound `تحرير`), `probe_print_after_free_owned` Reject U1+R1, `probe_strlen_after_free` Reject U1+R1, `probe_strlen_literal` Accept, `probe_strlen_clean` Accept, `probe_str_param_free` Reject U1+R1 (user callee frees a string parameter), `probe_str_copy_then_use` Reject UAM, `probe_str_reassign` Reject UAM, `probe_field_assign_named` Reject UAM; identical under `SHAHIN_NO_MIR_OPT=1` |
| MIR shape | the merged binding's local has no `Drop` before the call, the scope drop is restored after a simple re-assignment, and a release/read/print argument stays a `Copy` of its local in both optimized and unoptimized MIR |

**Residuals.**

* **Closed in this continuation** (it was the first residual when the section
  was drafted): `تحرير(أ)` where `أ` holds a string literal used to be
  const-propagated to `shahin_free(<literal>)`, and the backend duplicates a
  literal call argument, so the explicit free became a semantic no-op and the
  source-level use-after-release was invisible in shipping MIR.
  `mir_canonicalize::handle_argument_is_pinned` now keeps a string handle
  argument a `Copy` of its local at EVERY call (runtime and user-defined);
  `probe_print_after_free` now Rejects with U1+R1 in both optimized and
  `SHAHIN_NO_MIR_OPT=1` MIR, a user callee that frees its `نص` parameter now
  releases the caller's handle (`probe_str_param_free` Reject U1+R1, pinned by
  two integration tests), `probe_strlen_literal` stays Accept, and two
  canonicalizer tests pin the behaviour.
* The 26 `no-allocator-anchor` gaps are string fields of a by-value struct
  parameter read into a temporary and then handed to a reader. They are caller
  memory; a local anchor would require modelling a by-value aggregate
  parameter's fields as caller-owned places, which is the same open work as
  named-to-named `Str` shallow-copy semantics.
* A `Str` assignment between two NAMED locals is not a copy: the front end
  emits `Operand::Move` for both `متغير ب = أ` and `ب = أ`, so a later read of
  the source is UAM (measured: `probe_str_copy_then_use`, `probe_str_reassign`,
  `probe_field_assign_named` all Reject UAM). If a Copy ever reaches MIR, the
  release axis copies the token to the alias and the second drop is R1
  (`dblfree_named_string_copy_alias_drop_is_release_r1`).
* A string literal passed directly as a call argument (`اطبع("س")`,
  `طول_نص("س")`) mints no token; the release axis has nothing to anchor, which
  is safe for a duplicated literal but means such a bare argument is not
  judged.
* Everything from continuation 17's residual list still holds (arrays/optionals
  of strings, `path_b_drive` normalized lowering, arena path under U-2(a)).

### 2026-11-01 continuation 19 — `مصفوفة<نص>`: duplicate in, duplicate out, and two silent miscompiles

**Goal.** Close continuation 18's first residual: an array of strings had no
ownership model at all. A read (`ش = أ[0]`) returned the raw element pointer, so
the binding and the array each dropped the same allocation; and the release axis
never examined either side. Making the read sound exposed two further defects,
one of them a silent miscompile.

**Contract adopted.** A string container is a deep-copy container: it owns its
own copy of every element, exactly like the struct field convention already in
the backend (`strdup` on field read, deep copy on whole-struct `Copy`).

* **Reads are non-destructive.** `shahin_array_get` returns the element's
  pointer; for an `i8*` result the backend stores a `shahin_strdup` of it, and
  the binding owns that duplicate while the array keeps its element.
* **Stores copy in.** `shahin_array_set` takes ownership of its own copy of a
  string value: literal arguments were already duplicated, a place argument is
  now duplicated at the call site, and a `Move` argument is a transfer (passed
  through and nulled afterwards). The source binding keeps its allocation.
* **Exactly-once follows.** The array's drop loop frees each element once, the
  binding frees its duplicate once, and the source binding frees its own
  allocation once.

**Mechanics.**

1. `ownership_gate`: `DBLFREE_STRING_ELEMENT_GET_SYMBOLS` (`shahin_array_get`)
   with `is_string_element_get`. The accessor's destination mints a token on the
   normal-return edge when the destination is an owned heap place (the same
   `is_owned_heap_place` rule as allocation calls). The accessor is skipped in
   the call chain (no string-allocator read handling): its array argument is an
   internal container handle, not a string allocation this frame tracks.
2. `mir_to_ir`: a `shahin_array_get` result of type `i8*` is duplicated before
   the store into the destination. Without it the binding and the array freed
   one allocation.
3. `ast_to_mir::infer_type_from_expression`: new `IndexExpression` arm. An
   indexed read has the array's element type; previously the arm was missing and
   an unannotated `متغير ش = أ[0]` fell through to `number_type()`, while
   `lower_index_expression` typed the call result with the element type. Result:
   an `i64` slot written by an `i8*` call (ill-typed IR, `load i64, i64*` over a
   string slot) and the integer print overload.
4. `ast_to_mir::lower_index_expression` takes an optional target place;
   `lower_variable` passes the binding's own slot for an `IndexExpression`
   initializer. The accessor writes the binding directly, so no compiler
   temporary owns a second copy (without this, the temp and the binding were two
   owners and a clean read was R1). This is the D3-A rule already used for a
   direct call result.
5. `ast_to_mir::lower_infix_expression`: `م[ف] = قيمة` now emits
   `shahin_array_set` directly. The previous path lowered the LHS through
   `lower_index_expression` (an element READ) and wrote the value into that dead
   temporary, so the store vanished for every element type (`أ[0] = 7` printed
   the old element).
6. `mir_to_ir`: for `shahin_array_set`, an `i8*` value argument that is a
   `Copy` place is duplicated (literal arguments were already duplicated; a
   `Move` passes through as a transfer). The container never shares an
   allocation with the source binding.
7. `ast_to_mir::resolve_type_identifier`: added the `مصفوفة<T>` arm (the
   annotation names the ELEMENT type) and the lexer-normalized `مصفوفه`
   spelling to the primitive table. Without both, a `مصفوفة<نص>` parameter was
   `Array<Unknown>`: the callee indexed a bare handle and the element
   destination carried the array type, so `probe_str_array_param` was a false
   OGA-DROP-MISSING-DROP Reject.

**Verification.**

| Check | Result |
| --- | --- |
| Gate on `compiler/combined.sha` | **Accept**, 7/7 Satisfied; 42 moves / 442 drops / **550** release-axis sites / 4 borrows / 2 NLL; 0 gaps / 0 violations / `dblfree_unanchored=26` — byte-identical to continuation 18 |
| Same corpus, `SHAHIN_NO_MIR_OPT=1` | **Accept**; 450 drops / **558** sites / `dblfree_unanchored=30` / 0 gaps / 0 violations |
| `cargo test --lib` | **1941 passed / 0 failed / 7 ignored** (unchanged) |
| `cargo test --test ownership_ffi_pointer` | **51 passed / 0 failed** (+7: element read Accept, read-after-release U1, store keeps the source live, string store MIR shape — `array_set` and the binding as the read destination — numeric store MIR shape, an array parameter keeps its element type, and an array-parameter element read is Accept) |
| Array/ownership integration targets | `c52_arrays` 11/11, `g9_array_parity_gates` 8/8, `ownership_memory_safety` 28/28, `ownership_type_safety` 32/32. `mfc_a4_array_literal_substitution` 7/10: the 3 reds are the pre-existing arena `assert_no_typevar_leaks` set (plan §1.2 note), not touched by this continuation |
| Probes (gate) | `probe_str_array` (direct element print) Accept, `probe_str_array_read` Accept, `probe_str_array_annotated` Accept, `probe_str_array_multi` Accept, `probe_str_array_reassign` Accept, `probe_str_array_store` Accept, `probe_str_array_param` Accept (callee reads an element of a `مصفوفة<نص>` parameter), `probe_num_array_param` Accept, `probe_num_array_store` Accept, `probe_str_array_uar` Reject U1+R1, `probe_str_array_store_free` Reject R1 (genuine: `تحرير` on an owning binding plus its scope drop), `probe_str_array_consume` Reject R1 (a callee frees the duplicate) |
| Runtime | `probe_str_array_store` prints `ب` then `ب` (source binding and stored element each print once), `probe_str_array_read` prints `س`, `probe_str_array_param` prints `س`, `probe_num_array_param` prints `10` then `20` (before the type fix the parameter was `Array<Unknown>`), `probe_num_array_store` prints `7` then `2` (before the fix the store vanished and it printed `2`, `2`); no heap corruption at teardown |
| IR | `%dup = call i8* @shahin_strdup(...)` into `shahin_array_set` for the store, `array_get` result duplicated before the binding store, and the array drop loop frees each element once |
| MIR shape | the `shahin_array_get` destination local for `متغير ش = أ[0]` is the binding `ش` itself (`an_indexed_store_calls_array_set_and_a_read_binds_in_place`); a `مصفوفة<نص>` parameter's local type is `Array(Str)` and its indexed read destination is `Str`, not the array (`an_array_parameter_keeps_its_element_type`) |

**Residuals.**

* Nested containers (`مصفوفة<مصفوفة<نص>>`) and dict/optional string containers
  are not modelled by the release axis yet.
* `shahin_array_set` overwrites an element without freeing the replaced one: a
  leak, not a safety violation (the runtime has no element type tag; freeing
  would need element-type knowledge at the call site).
* Element types other than `نص` and `عدد` are untested as container elements.
* A `مصفوفة<T>` annotation used to collapse to `Array<Unknown>`; the new arm
  covers the parameter and binding spellings, but a container type nested in a
  struct field is still resolved through the struct definition, which is the
  same open work as nested containers above.
* All continuation 18 residuals still hold (by-value struct parameter fields
  without a local anchor, named-to-named `Str` Move semantics, bare literal
  arguments, `path_b_drive`, arena path under U-2(a)).

### 2026-11-01 continuation 20 — by-value parameters are borrowed caller memory

**Goal.** Close continuation 18/19's first residual: a by-value `نص` or struct
parameter. The front end hands the callee a `Copy`, the caller keeps the
allocation and drops it at its own scope exit, yet the callee's bindings,
field stores and return values treated the parameter's strings as freestanding
and either crashed (`0xc0000005`, `0xc0000374`) or falsely Rejected
(`DBLFREE-R2`, `OGA-UAM-USE`). This continuation adopts and enforces one
contract for them.

**Contract adopted.** A by-value parameter is CALLER memory.

* The callee never nulls and never drops a parameter, whole or projected
  (`param_locals`; IR `Drop` emission is skipped for parameter locals).
* A "move" rooted in a parameter is a borrow, not a consumption: the gate
  skips parameter-rooted places in the R2 state machine and in the UAM scan,
  while the genuine `تحرير(س)` release remains U1/R1 counter-evidence.
* Every owning destination fed from a parameter receives its OWN duplicate: a
  `strdup` for `نص`, a deep copy of the owned strings for an owned aggregate.
  The caller's exactly-once drop therefore stays exactly-once while the callee
  can read, bind, store and return the borrowed value.

**Mechanics (backend, `mir_to_ir`).**

1. `Assign` from a projected parameter place (`متغير ص = س.محتوي`): `strdup`
   before the store.
2. `Assign` from a whole parameter (`متغير ص = س`, `متغير ص = س_هيكل`): `strdup`
   for `Str`, `clone_owned_strings_in_place` for an owned aggregate.
3. Field store `ص.محتوي = س.محتوي` (`generate_field_store_ir`): duplicate the
   borrowed string. The source register was also being loaded a second time and
   the loaded VALUE used as an address (`load i8*, i8** %loaded`), which is the
   `0xc0000005` crash; projected sources now reuse the already-materialized
   register.
4. `Rvalue::StructConstruct` field values taken from a parameter field.
5. Non-sret `Return` of a string parameter (`borrowed_string_return_reg`).
6. Sret `Return` of a struct parameter (`clone_owned_strings_in_place` on
   `%sret_ptr`), the `0xc0000374` heap-corruption crash.

**Mechanics (gate, `ownership_gate`).**

7. `DblfreeState::analyze` skips every move whose place is rooted in a
   parameter (a borrow). `scan_use_after_move_p` is skipped for the same
   records. Only non-parameter moves advance the consumed-representation
   state.
8. `OGA-DROP` missing-drop: a `Return` operand now counts as consumption even
   when it is a `Copy`. A named aggregate copied from a parameter (the backend
   duplicates its strings, so the callee's local owns them) is lowered with no
   move fact and returned by `Copy`; the callee must NOT drop it — the caller
   receives those pointers. The old expectation forced the callee to destroy a
   value it returned (use-after-return).

**Mechanics (drop scheduling, `nll`).**

9. `insert_escape_drops` only looked at *instruction* reads when choosing the
   "after the last read" site. A local whose last read was the block's
   terminator (`Return` of the local) therefore got a drop appended to the
   preceding read block — drop-then-return, `DBLFREE-R2` and a runtime
   use-after-return. Terminator reads are now part of the read set: a
   transferring terminator (`Return`/`Move` argument) is skipped, and a
   by-value call argument receives its drop at the start of the call's normal
   continuation (recorded as an escape site, so elaboration prunes paths that
   never initialized it).

**Verification.**

| Check | Result |
| --- | --- |
| Gate on `compiler/combined.sha` | **Accept**, 7/7 Satisfied; 42 moves / **350** drops / **458** release-axis sites / 4 borrows / 2 NLL; 0 gaps / 0 violations / `dblfree_unanchored=26` (`no-allocator-anchor:26`) |
| Same corpus, `SHAHIN_NO_MIR_OPT=1` | **Accept**, 7/7 Satisfied; 42 moves / 358 drops / 466 sites / 4 borrows / 2 NLL; 0 gaps / 0 violations / `dblfree_unanchored=30` |
| `cargo test --lib` | **1941 passed / 0 failed / 7 ignored**; the returned-aggregate fixture is now asserted as a transfer (named `Copy` return = consumption) |
| `cargo test --test ownership_ffi_pointer` | **57 passed / 0 failed** (+6: string-parameter bind duplication, string-parameter return duplication, sret struct-parameter deep copy, field-store duplication + no value-used-as-address, borrow-family Accept, returned local not dropped before `Return`) |
| Array/ownership integration targets | `c52_arrays` 11/11, `g9_array_parity_gates` 8/8, `ownership_memory_safety` 28/28, `ownership_type_safety` 32/32, `ownership_gate_real_traversal_tests` 1/1, `ownership_provable_move_arena_test` 1/1. `mfc_a4_array_literal_substitution` 7/10 — the 3 reds are the pre-existing arena `assert_no_typevar_leaks` set |
| Probes (gate + runtime) | `probe_param_field_bind`, `probe_param_field_store`, `probe_param_struct_bind`, `probe_param_struct_literal`, `probe_param_struct_return`, `probe_param_str_bind`, `probe_param_borrow_family`, `probe_param_field_then_read`, `probe_local_struct_return`, `probe_local_struct_return2` — all gate clean and runtime exit 0. The previously red `probe_param_field_then_read` and `probe_local_struct_return` (`DBLFREE-R2`) are now clean. Known pre-existing reds unchanged: `probe_whole_pointee` E40001, `probe_ref_field` E20004, `probe_str_copy_then_use` OGA-UAM-USE, `probe_maker_free_once` DBLFREE-RELEASE-R1 |
| IR | `@shahin_strdup` present for parameter bind, parameter return, sret aggregate return and the borrowed field store; no `i8*` load result is ever reused as a load address |

**Counter movement.** `drop_sites_checked` falls from 442 to 350 (optimized)
and 450 to 358 (`SHAHIN_NO_MIR_OPT=1`); the release-axis count falls by the
same 92/92. Every removed site was an `insert_escape_drops` drop scheduled for a
local whose last read was its own `Return` — i.e. a latent use-after-return in
the corpus, now correctly an ownership transfer. Verdicts and violation
counters do not move: both corpus runs are Accept with 0/0 gaps and 0/0
violations.

**Residuals.**

* A by-value struct-parameter field passed into a CONSUMING callee
  (`تحرير(س.محتوي)` inside the callee) is still not modelled: the release axis
  describes caller-owned fields but does not yet rewrite a callee-side release
  of a parameter field into a call-site effect.
* `clone_owned_strings_in_place` duplicates only owned strings inside borrowed
  aggregates. A borrowed aggregate containing an array or another non-cloneable
  container has no deep-copy implementation yet.
* Returning a nested aggregate FIELD of a parameter needs a projected sret
  copy; the current sret duplication requires an empty projection.
* Returning a whole array parameter, dict/optional string containers, nested
  `مصفوفة<مصفوفة<نص>>`, `shahin_array_set` overwrite leaks, and array element
  stores from a borrowed parameter string remain open (continuation 18/19
  residuals).
* A direct `Return Copy(local)` of an owning local is a transfer by convention
  (the callee must not drop); the release axis still does not flag an explicit
  callee-side drop paired with such a return, because it has no move event to
  anchor to.
* The arena path remains experimental and fail-closed under U-2(a); none of the
  guarantees above apply to it.

### 2026-11-01 continuation 21 — by-value field releases are judged on the duplicate

**Goal.** Close continuation 20's first residual: a by-value struct-parameter
field passed into a consuming call (`تحرير(س.محتوي)` inside the callee). The
release axis saw a read of caller memory with no anchored allocation, so the
site fell outside the evidence scope; the gate **Accepted** the program and it
died with `STATUS_HEAP_CORRUPTION` (`0xc0000374`).

**What the shipping MIR actually does.** The field read is materialised into an
anonymous temporary first, and the backend gives that temporary its OWN
duplicate (`Rvalue::FieldAccess` of a `Str` field always `strdup`s, whether the
source is an owned local or caller memory). The explicit release frees the
duplicate; the temporary's scope drop then frees it again. The double free is
real, but it is a double free of the DUPLICATE, not a release of caller memory.
The fix is therefore to anchor the duplicate, not to invent a call-site release
effect (which would claim a caller-visible consequence the backend never
performs).

**Mechanics (gate, `ownership_gate`).**

1. `Rvalue::Use` whose source is a parameter-rooted heap-string place mints a
   fresh `TokenId::Literal(block, statement, 0)` at the destination. The
   duplicate is a new allocation the caller's drop never sees.
2. `Rvalue::FieldAccess` whose destination is anonymous and whose source field
   is a heap-string type mints the same fresh token. Previously the fresh token
   was only minted when the source already carried a tracked token, which is
   exactly what caller memory does not have.
3. The release axis now anchors the by-value release site: `تحرير(س.محتوي)`
   followed by the temporary's drop is `DBLFREE-RELEASE-R1`, `dblfree_gap=0`.

**Mechanics (Polonius, `polonius`).**

4. `is_parameter_rooted_move` classifies a move out of a parameter local as a
   BORROW. Phase 1 no longer invalidates loans on it, and phase 3 no longer
   records the place as moved nor reports `E40001` (`MoveWhileBorrowed` for the
   same shape). Repeated reads of a by-value parameter's field are legal, which
   is what the continuation-20 contract already promised.

**Mechanics (backend, `mir_to_ir`).**

5. A whole-pointee copy (`Rvalue::Dereference` of a `&struct`, the lowering of
   every field read through a reference parameter) materialises the pointee as
   a shallow load. It now deep-copies its heap-string leaves into the copy
   (`clone_owned_strings_in_place`), the same non-destructive rule field reads
   use. Before this rule the copy's scope drop freed CALLER memory: a callee
   that only printed `س.محتوي` crashed at teardown.

**Mechanics (gate interprocedural model).**

6. `collect_pointee_aliases` no longer classifies a release intrinsic applied
   to a heap-string field read through a reference parameter as
   `field_releases`. That release frees the fresh duplicate, so it becomes a
   `field_accesses` fact instead (the read itself still counts, so a caller
   that freed the field before the call is still `DBLFREE-RELEASE-U1`). A
   non-cloneable owned field (raw pointer, array, ...) is still transferred to
   the callee by nulling the source, so it keeps the `field_releases` fact.

**Verification.**

| Check | Result |
| --- | --- |
| Gate on `compiler/combined.sha` | **Accept**, 7/7 Satisfied; 42 moves / 350 drops / **484** release-axis sites; 0 gaps / 0 violations / `dblfree_unanchored=0` |
| Same corpus, `SHAHIN_NO_MIR_OPT=1` | **Accept**; 42 moves / 358 drops / **496** sites; 0 gaps / 0 violations / `dblfree_unanchored=0` |
| `cargo test --lib` | **1942 passed / 0 failed / 7 ignored** |
| `cargo test --test ownership_ffi_pointer` | **61 passed / 0 failed** (+4: by-value field release R1, named field copy release R1, repeated by-value fields read clean, reference-pointee copy duplicates its strings) |
| Gate unit battery | **209 passed / 0 failed** (+1 hand-built `dblfree_by_value_parameter_field_release_is_r1`) |
| Array/ownership integration targets | `c52_arrays` 11/11, `g9_array_parity_gates` 8/8, `ownership_memory_safety` 28/28, `ownership_type_safety` 32/32, `ownership_gate_real_traversal_tests` 1/1, `ownership_provable_move_arena_test` 1/1. `mfc_a4_array_literal_substitution` 7/10 — the same 3 pre-existing arena TypeVar reds |
| Probes (gate + runtime) | `probe_param_field_free_clean`, `probe_param_field_free_named`, `probe_str_param_free`, `probe_str_param_move` → Reject `DBLFREE-RELEASE-R1` on the duplicate. `probe_param_field_read_twice`, `probe_param_field_bind`, `probe_param_field_bind2`, `probe_param_field_store`, `probe_param_field_then_read`, `probe_str_param_twice`, `probe_struct_field_twice`, `probe_param_borrow_family`, **`probe_ref_read_only`** → Accept, runtime exit 0. `probe_ref_param_field_free` → Reject with exactly one R1, attributed to the callee's duplicate. `probe_byval_ptr_field_free` → Accept, runtime exit 0 (the front end suppresses the caller's drop of a value moved into a by-value call, so the callee's release is exactly-once). Known pre-existing reds unchanged: `probe_whole_pointee` E40001, `probe_ref_field` E20004, `probe_str_copy_then_use` OGA-UAM-USE, `probe_maker_free_once` DBLFREE-RELEASE-R1 |

**Counter movement.** `dblfree_sites_checked` rises from 458 to **484**
(optimized) and from 466 to **496** (`SHAHIN_NO_MIR_OPT=1`): 26/30 formerly
unanchored release/access sites are now anchored duplicates. `dblfree_unanchored`
falls from 26 to **0** and from 30 to **0**. The verdict stays Accept and every
violation counter stays 0.

**Residuals.**

* `clone_owned_strings_in_place` still duplicates only heap-string leaves. A
  borrowed aggregate containing an array or another non-cloneable container has
  no deep copy, at any duplication site (field read, whole-parameter copy, and
  now the pointee copy). This is the next deep-copy task.
* Returning a nested aggregate FIELD of a parameter needs a projected sret copy;
  the current sret duplication requires an empty projection.
* Returning a whole array parameter, dict/optional string containers, nested
  `مصفوفة<مصفوفة<نص>>`, `shahin_array_set` overwrite leaks, and array element
  stores from a borrowed parameter string remain open (continuation 18/19
  residuals).
* String literals passed directly as call arguments mint no token; a literal
  stored through an interprocedural effect can still land outside the anchored
  scope.
* A direct `Return Copy(local)` of an owning local is a transfer by convention
  (the callee must not drop); the release axis still does not flag an explicit
  callee-side drop paired with such a return, because it has no move event to
  anchor to.
* The arena path remains experimental and fail-closed under U-2(a); none of the
  guarantees above apply to it.

### 2026-11-01 continuation 22 — arrays move, caller fields are borrowed, non-cloneable copies fail closed

**Goal.** Close the array-shaped remainder of the continuation 18–21 residuals.
`مصفوفة<T>` bindings reported no move fact, so an array binding copied into a
struct literal left two owners of one allocation and the program was **Accepted**
and crashed (`0xc0000374`). At the same time, a `مصفوفة` field read from a
by-value parameter was treated like owned callee memory and was deep-freed at
scope exit, i.e. the callee released CALLER memory. This continuation makes the
array type visible to the move authority, distinguishes caller-owned non-cloneable
fields from owned ones, and fails closed everywhere a deep copy would be required
but does not exist.

**Rules adopted.**

1. An array-valued initializer is a genuine `Move` when a move fact exists.
   `متغير أ = [...]` now receives a real `Array` `TypeId`; identifiers and
   fields of array type therefore carry real move facts and the consuming path
   flips `Copy` → `Move` on evidence, not on shape guessing.
2. A transfer out of a local is legal only from a place that is provably dead
   afterwards. Liveness is decided on the CFG (unnamed compiler temporary, no
   read on any forward-reachable path after the transfer), not by a global
   read count.
3. Caller memory is never owned. A non-cloneable field read out of a by-value
   parameter (array, enum, optional, raw pointer) is a borrow: no `strdup`-style
   duplication, no nulling, no drop. It cannot be installed into an owning
   destination or returned.
4. When a deep copy does not exist, the backend fails closed with an actionable
   error instead of manufacturing two owners. Arrays, enums and optionals are
   in this class; only owned strings (and aggregates built solely from them) are
   duplicated.

**Mechanics (semantic, `semantic_arena`).**

1. `resolve_value_type_ast` has an `ArrayLiteral` arm that interns
   `ArenaTypeKind::Array(elem_tid, None)`; the element type comes from the first
   element, an empty literal resolves to `Number`, and an unresolvable element
   type yields no type (fail-closed).

**Mechanics (lowering, `ast_to_mir`).**

2. `lower_consuming_expression` flips a call result or an array binding to
   `Operand::Move` only when the semantic layer produced a move fact for that
   canonical span; `مصفوفة_جديدة` remains the one constructor that is a move by
   definition. Ordinary arguments and non-field expression contexts cannot
   manufacture a move.

**Mechanics (backend, `mir_to_ir`).**

3. `LocalReadFacts` records every read of every local with its `(block, stmt)`
   position (a terminator read is recorded at `instructions.len()`), the
   successor relation for all terminator forms, and the set of unnamed
   temporaries. `local_is_dead_after_transfer` returns true only for an unnamed
   local with no read in the current block after the transfer and no read in any
   forward-reachable block. This replaces the earlier global read-count
   heuristic, which could not distinguish "two reads then transfer" from "read
   after transfer".
4. `caller_borrow_locals` holds temporaries that alias caller memory (a
   non-cloneable field of a by-value parameter). `Instruction::Drop` early-returns
   for them, so the callee never releases caller memory.
5. `Rvalue::Use` fails closed when copying a caller-borrow local, or a place
   rooted in a parameter whose type has a non-cloneable owned leaf, into an
   owning local ("cannot copy caller-owned value …").
6. `Terminator::Return` fails closed for the same shapes ("cannot return
   caller-owned value …").
7. `Rvalue::StructConstruct` judges the source at the field level. A dead
   unnamed temporary transfers and is nulled; a live local fails closed
   ("both would own the same heap value"); a by-value parameter struct
   duplicate-copies its owned strings in place after the field store
   (`param_struct_clone` + `clone_owned_strings_in_place`), while a parameter
   field with a non-cloneable owned leaf fails closed with "its type has no
   deep-copy implementation (array/enum/optional)".
8. Field reads from a parameter are borrows only for non-cloneable leaves; the
   existing `strdup` duplication of a borrowed string field is unchanged
   (continuation 20/21 contract).

**Verification.**

| Check | Result |
| --- | --- |
| Gate on `compiler/combined.sha` | **Accept**, 7/7 Satisfied; 42 moves / 350 drops / **484** release-axis sites; 0 gaps / 0 violations / `dblfree_unanchored=0` — byte-identical counters to continuation 21 (no verdict or counter movement) |
| Same corpus, `SHAHIN_NO_MIR_OPT=1` | **Accept**; 42 moves / 358 drops / **496** sites; 0 gaps / 0 violations / `dblfree_unanchored=0` |
| `cargo test --lib` | **1942 passed / 0 failed / 7 ignored** |
| `cargo test --test ownership_ffi_pointer` | **65 passed / 0 failed** (+4: an array binding transfer lowers to `Operand::Move` and emits exactly one `shahin_array_free`; using the array after moving it into a struct is `OGA-UAM-USE`; an array field of a by-value parameter is a borrow and the callee contains no `array_free`; copying a parameter aggregate with an array field fails closed with "deep-copy") |
| Array/ownership integration targets | `c52_arrays` 11/11, `g9_array_parity_gates` 8/8, `ownership_memory_safety` 28/28, `ownership_type_safety` 32/32. `mfc_a4_array_literal_substitution` 7/10 — the same 3 pre-existing arena `assert_no_typevar_leaks` reds |
| Probe sweep (gate + runtime) | `probe_byval_array_literal_copy` → **Reject** + backend error "cannot copy caller-owned value of local 0 into an owned local 1", rc=1 (was Accept + crash). `p2_lit_array_from_local` → Reject `OGA-UAM-USE`. `p2_byval_array_read` → Reject `OGA-DROP-MISSING-DROP` (pre-existing, see residuals). `p2_byval_array_read_lit`, `p2_array_copy`, `p3_array_field_dead_local`, `p3_return_array_literal`, `p3_array_param_read2`, `p3_param_struct_literal` → Accept, rc=0, no crash |
| Crash check | 9-probe sweep: no Accept+crash remains; the 7 Accept programs all exit 0 |

**Counter movement.** None. The corpus verdict, move/drop/site counts and every
gap/violation counter are identical to continuation 21. The change is
fail-closed surface: programs that were previously Accepted and crashed now
either Reject (`OGA-UAM-USE`) or stop at the backend with an explicit
no-deep-copy error.

**Residuals.**

* A non-cloneable owned leaf (array/enum/optional) inside an aggregate copied
  from a parameter has no deep copy at any duplication site (field read,
  whole-parameter copy, struct literal). It fails closed, which is safe but
  incomplete.
* An array literal placed directly in a struct-literal field fails closed (the
  temporary is not an owning binding); only a dead local binds.
* The front-end move checker is over-strict for a by-value array argument whose
  binding is reused after the call (semantic `OGA-UAM-USE` false reject).
* `p2_byval_array_read` is `OGA-DROP-MISSING-DROP`: a by-value array parameter
  read through `array_get` is still expected to be dropped by the callee, which
  contradicts the caller-memory contract; the gate's DROP obligation for array
  parameters needs the same parameter exclusion the double-free state machine
  has.
* The nested-field print path still reports `result_ty: TypeId(0)` and prints
  the pointer as an integer; a nested-field read lowered through a reference has
  no resolved aggregate type.
* The corpus still trips the pre-existing llc `'%19' defined with type 'i1' but
  expected 'i64'` error; unrelated to ownership and unchanged by this
  continuation.
* Returning a nested aggregate FIELD of a parameter needs a projected sret copy;
  returning a whole array parameter, dict/optional string containers, nested
  `مصفوفة<مصفوفة<نص>>`, `shahin_array_set` overwrite leaks, and array element
  stores from a borrowed parameter string remain open (continuations 18–21
  residuals).
* A direct `Return Copy(local)` of an owning local is a transfer by convention;
  the release axis still does not flag an explicit callee-side drop paired with
  such a return.
* The arena path remains experimental and fail-closed under U-2(a); none of the
  guarantees above apply to it.

### 2026-11-01 continuation 23 — caller-memory parameters are exempt from the DROP obligation

**Goal.** Close the parameter-shaped part of continuation 22's first residual.
The DROP obligation demanded a callee-side release for every drop-eligible
local, including by-value parameters. That contradicts the caller-memory
contract the backend already implements (continuations 20–22: the callee never
nulls, never drops, and never frees a parameter). The gate now judges a
parameter the same way the double-free state machine already did, while still
judging a parameter the callee actually overwrites.

**Rules adopted.**

1. A by-value parameter that the callee never writes is pure caller memory. Its
   absence of a callee-side drop is the correct shape, not missing
   counter-evidence.
2. A parameter the callee reassigns holds a callee-owned value after the write;
   its absent release is still a genuine missing drop and the exemption does not
   apply.
3. By-value arguments are `Move` at the front end. Golden
   `tests/golden/ownership/error_function_transfer.sha` encodes this
   intentionally (the caller's later use is `E30003`); the backend's
   caller-memory treatment is the conservative, sound counterpart, not a
   contradiction to be "fixed" in the signature table.

**Mechanics (`ownership_gate`).**

1. `evaluate_drop`'s missing-drop loop skips a local when
   `local_id < func.param_count` and `parameter_is_reassigned(...)` is false.
   The helper scans only reachable blocks for `Instruction::Assign(place, _)`
   or a `Terminator::Call { destination: Some((place, _)) }` rooted at that
   local. The exemption is local to the DROP obligation; UAM, NLL, move and
   release axes are untouched.

**Correction to continuation 22.** The residual calling the by-value argument
rule an "over-strict false reject" is withdrawn: the golden fixture is
authoritative and the temporary signature-table change that produced Accept was
reverted. The `p2_byval_array_read` residual is also re-diagnosed: the missing
drop is `shahin_main` local 0 (a struct initialized only through the projected
store `س.أسماء = temp_array`), not the callee parameter. The parameter
exemption is correct but does not reach that path.

**Verification.**

| Check | Result |
| --- | --- |
| Gate on `compiler/combined.sha` | **Accept**, 7/7 Satisfied; 42 moves / 350 drops / 484 release-axis sites; 0 gaps / 0 violations / `dblfree_unanchored=0` — identical counters to continuation 22 |
| Same corpus, `SHAHIN_NO_MIR_OPT=1` | **Accept**; 42 moves / 358 drops / 496 sites; 0 gaps / 0 violations / `dblfree_unanchored=0` |
| `cargo test --lib` | **1942 passed / 0 failed / 7 ignored** |
| `cargo test --test ownership_ffi_pointer` | **66 passed / 0 failed** (+`a_read_only_by_value_parameter_needs_no_callee_drop`: a struct passed by value and never written is not a missing drop; the test asserts gate Accept and zero drop/dblfree violations) |
| `cargo test --test test_golden_ownership` | **11 passed / 0 failed**, including `golden_error_function_transfer` (by-value = move remains the encoded semantics) |
| `cargo test --test e30003_diagnostic_cells` | **6 passed / 0 failed** |
| Probe `p2_byval_array_read` | Still **Reject** `OGA-DROP-MISSING-DROP` on `shahin_main` local 0 (field-store-initialized struct), confirming the parameter exemption is not the missing piece there |
| Probes `p4_byval_array_arg_reuse`, `p4b_byval_array_arg_only`, `p4c_byval_struct_arg_reuse`, `p4d_unused_byval_param` | The gate accepts the unused/reassigned-parameter shapes as designed; the front end still reports `E30003` on reuse after a by-value call, which is the golden-encoded rule |

**Counter movement.** None. Verdict and all counters on both corpus modes are
byte-identical to continuation 22. The change is a false-positive elimination
on parameter drop accounting, guarded by a regression test.

**Residuals.**

* Field-store initialization (`س.ف = temp`) still schedules no whole-struct
  drop (`nll::insert_escape_drops` requires `place.is_simple()` for "written"),
  and the temp alias means a naive whole-struct drop would double-free. This is
  the actual `p2_byval_array_read` gap.
* A non-cloneable owned leaf (array/enum/optional) inside an aggregate copied
  from a parameter has no deep copy at any duplication site; it fails closed.
* An array literal placed directly in a struct-literal field fails closed; only
  a dead local binds.
* The nested-field print path still reports `result_ty: TypeId(0)`.
* The corpus still trips the pre-existing llc `i1`/`i64` mismatch; unrelated to
  ownership.
* Returning a nested aggregate field or a whole array parameter, dict/optional
  string containers, nested `مصفوفة<مصفوفة<نص>>`, `shahin_array_set` overwrite
  leaks, and array element stores from a borrowed parameter string remain open.
* A direct `Return Copy(local)` paired with an explicit callee drop is still not
  flagged by the release axis.
* The arena path remains experimental and fail-closed under U-2(a).

### 2026-11-01 continuation 24 — array-literal transfer hosts: fact, carrier, schedule, gate

**Goal.** Close continuation 23's first two residuals: an array literal installed
into an owning destination (annotated assignment, struct-literal field, field
store) must transfer its handle exactly once. The pre-fix shape lowered the
literal into a temporary, `Copy`d the handle into the destination, and the scope
exit then destroyed BOTH the temporary and the destination (one handle, two
frees). The gate could not see it because the same missing transfer also produced
no canonical move fact.

**Semantics adopted.**

1. A fresh `[..]` is a temporary that owns its runtime handle. When the Path-B
   authority records a transfer fact for the host (Bind is excluded; Assign,
   StructField and Return are included), the carrier installs the temporary as
   `Operand::Move`, the emitter nulls the source, and the temporary is excluded
   from the scope drop. This is the same event↔execution 1:1 law every other
   move host follows.
2. A field store of a moved value installs ownership in the aggregate: the
   destination local is a destruction candidate even though it was never
   assigned as a whole. `nll::insert_escape_drops` now counts
   `Assign(projected, Use(_, Move(source)))` with `source.local() != local` as
   "written".
3. A whole-local drop of an aggregate assembled field-by-field is legal when the
   CFG proves every drop-relevant field was initialized. This is the DBLFREE-R3
   exemption: it is evidence of initialization (the schedule expands the drop
   into guarded per-field frees), never an assumption about the runtime. A field
   the program never wrote stays R3.

**Mechanics.**

1. `semantic_arena::maybe_record_move_fact_ast` gained an `ArrayLiteral` arm: the
   element type is resolved with the same rule as `lower_array_literal`; a Copy
   class records no fact, a Move/Unresolved class records one keyed by the
   literal's span. `kind == Bind` still returns early (a bound literal is
   installed by `lower_array_literal` with a destination hint; there is no
   temporary to move).
2. `ast_to_mir::lower_consuming_expression` flips a literal temp from `Copy` to
   `Move` only when a fact exists for that exact span, then records the
   `MirMoveRecord` and marks the temp local moved.
3. `nll::insert_escape_drops` widened the `written` predicate for projected
   stores of a `Move` (rule 2 above).
4. `ownership_gate::DblfreeState::analyze` precomputes, from
   `MirFunction::struct_layouts` and `TypePropertyMap::need_drop`, the
   drop-relevant field indices per local; `judge_drop` accepts a whole-local drop
   when all of them are `INIT`.
5. Two root causes surfaced by the adjacent probes:
   * `Parser::parse_array_literal` stamped every literal with
     `SourceSpan::default()`. Both literals of a two-literal program therefore
     shared one span key, the `contains_key` guard suppressed the second fact,
     and both carriers resolved to the first (`OGA-MOVE-FALSE-MOVE`, "FactId(0)
     executed 2 times"). The literal now carries the real `[`..`]` span.
   * The Path-B scope walk resolved variable/parameter annotations only through
     `lookup_type_id_by_name`, which does not understand generic forms such as
     `مصفوفة<نص>`. The binding had no type, `is_bound` was false, and the
     assignment recorded no fact. `resolve_annotation_text_id` now resolves the
     annotation text through the same `resolve_annotation_kind` the arena uses
     for declarations (vars and parameters).

**Verification.**

| Check | Result |
| --- | --- |
| Gate on `compiler/combined.sha` | **Accept**, 7/7 Satisfied; 42 moves / 350 drops / 484 release-axis sites; 0 gaps / 0 violations / `dblfree_unanchored=0` — identical counters to continuation 23 |
| Same corpus, `SHAHIN_NO_MIR_OPT=1` | **Accept**; 42 moves / 358 drops / 496 sites; 0 gaps / 0 violations |
| `cargo test --lib` | **1942 passed / 0 failed / 7 ignored** |
| `cargo test --test ownership_ffi_pointer` | **66 passed / 0 failed** |
| `cargo test --test test_golden_ownership` | **11 passed / 0 failed** |
| `cargo test --test e30003_diagnostic_cells` | **6 passed / 0 failed** |
| `cargo test --test ownership_array_literal_transfer` | **2 passed / 0 failed** (new: annotated binding assignment = one fact, one Move into the destination, moved temp not dropped; two literals = two distinct facts) |
| Probe `p8_assign_array_lit_simple` (`أ = ["س","ص"]`) | Pre-fix: gate Accept + `STATUS_HEAP_CORRUPTION 0xc0000374` with the temp never nulled. Post-fix: **Accept**, 1 move, prints `ص`, rc=0 |
| Probe `p9_assign_array_lit_after_move` (struct field literal, then field reassignment) | Pre-fix: Reject `OGA-MOVE-FALSE-MOVE` FactId(0) served twice. Post-fix: **Accept**, 2 distinct facts, 5 drop sites, prints `س` then `غ`, rc=0 |
| Probes `p2_byval_array_read`, `p5_array_field_store`, `p6_array_lit_struct_field`, `p7_return_array_lit` | **Accept**, correct output, rc=0 (the two formerly-Reject probes now pass the drop obligation) |

**Counter movement.** Corpus counters are byte-identical in both modes. The
changes move only the new probe class: three false Rejects (`p2`, `p5`, `p6`)
become Accepts, and two previously gate-invisible runtime double frees (`p8`,
`p9`) become gated single transfers. No diagnostic predicate was relaxed; the
new R3 exemption requires positive per-field initialization evidence.

**Residuals.**

* A non-cloneable owned leaf (array/enum/optional) inside an aggregate copied
  from a parameter has no deep copy at any duplication site; it fails closed.
* The nested-field print path still reports `result_ty: TypeId(0)`.
* The corpus still trips the pre-existing llc `i1`/`i64` mismatch; unrelated to
  ownership.
* Returning a nested aggregate field or a whole array parameter, dict/optional
  string containers, nested `مصفوفة<مصفوفة<نص>>`, `shahin_array_set` overwrite
  leaks, and array element stores from a borrowed parameter string remain open.
* A direct `Return Copy(local)` paired with an explicit callee drop is still not
  flagged by the release axis.
* The arena path remains experimental and fail-closed under U-2(a).

### 2026-11-01 continuation 25 — nested aggregate field reads: exact type + deep-copy release model

**Goal.** Close the `p3_nested_field_print` residual pair. The probe was
rejected by a false `DBLFREE-RELEASE-R1`, and its innermost string read was
never dropped. Neither was a runtime double free: generated IR showed the
struct-typed read temp's string duplicated with `shahin_strdup`
(`clone_owned_strings_in_place`), so the runtime frees distinct allocations. The
defects were one front-end typing gap and one gate modelling gap.

**Rules adopted.**

1. A field read's type is taken from the already-lowered object operand's
   `TypeId`, which is exact for chains (`ن.الحالة.المدخل`) and generic
   instantiations. The AST re-walk remains only a fallback.
2. A Struct-typed field read into an unnamed temporary is a deep copy in the
   backend: every string leaf is cloned into the destination and the source's
   strings stay readable. The release axis models the destination's string
   leaves as FRESH tokens instead of aliases of the source's tokens. Non-
   cloneable leaves are moved out of the source by the backend, but the release
   model tracks only heap strings.
3. The caller-memory (borrowed-view) case needs no special token handling:
   the destination is never dropped by the backend, so fresh destination tokens
   are never consumed and cannot manufacture a verdict.

**Mechanics.**

1. `ast_to_mir::get_field_type_from_expr` resolved only an identifier's struct
   (plus `*ptr` and `self`), so a nested read fell back to `Number`. The temp
   then had no drop obligation and leaked, and the gate lost the field's string
   identity. New `field_type_from_operand` reads the operand's `TypeId` and
   `lookup_field_in_type` resolves the field on a concrete or instantiated
   generic struct (substituting `TypeVar`); `lower_field_access` prefers it and
   falls back to the AST walk.
2. `ownership_gate`'s release-axis `Rvalue::FieldAccess` arm previously did
   `copy_place(dest, source)` for a Struct-typed field read, aliasing the
   source's string tokens. New `string_leaf_paths` mirrors the backend's
   `clone_owned_strings_in_place` walk (recursive over struct layouts, guarded
   against recursive types); an unnamed destination receives one fresh
   `TokenId::Literal` per string leaf. The string-field case (`shahin_strdup`)
   and the named-binding transfer case are unchanged.

**Verification.**

| Check | Result |
| --- | --- |
| Gate on `compiler/combined.sha` | **Accept**, 7/7 Satisfied; 42 moves / 351 drops / 485 release-axis sites; 0 gaps / 0 violations / `dblfree_unanchored=0` |
| Same corpus, `SHAHIN_NO_MIR_OPT=1` | **Accept**; 42 moves / 359 drops / 497 sites; 0 gaps / 0 violations / `dblfree_unanchored=0` |
| `cargo test --lib` | **1942 passed / 0 failed / 7 ignored** |
| `cargo test --test ownership_ffi_pointer` | **66 passed / 0 failed** |
| `cargo test --test test_golden_ownership` | **11 passed / 0 failed** |
| `cargo test --test e30003_diagnostic_cells` | **6 passed / 0 failed** |
| `cargo test --test ownership_array_literal_transfer` | **2 passed / 0 failed** |
| `cargo test --test ownership_nested_field_read` | **2 passed / 0 failed** (new: nested read is typed, dropped, accepted; field read bound to a named local is a single transfer and a single destroy) |
| Probe `p3_nested_field_print` | Pre-fix: Reject `DBLFREE-RELEASE-R1`. Post-fix: **Accept**, 4 drop sites, prints `مرحبا` then `تم`, rc=0 |
| Probe `p10_struct_field_read_bind` (`متغير ل = ن.الحالة`) | **Accept**, 8 release-axis sites, prints correctly, rc=0; MIR moves the projected field into the named binding and destroys it once |

**Counter movement.** Corpus drop sites +1 in both modes (350→351 optimized,
358→359 no-opt) and release-axis sites +1 (484→485, 496→497): exactly the
nested string temporary that previously leaked is now scheduled and judged.
Verdicts and all violation/gap counters are unchanged at zero. No diagnostic
predicate was relaxed; the release model now matches the backend's duplicate
instead of aliasing across a deep copy.

**Residuals.**

* A non-cloneable owned leaf (array/enum/optional) inside an aggregate copied
  from a parameter has no deep copy at any duplication site; it fails closed.
* The corpus still trips the pre-existing llc `i1`/`i64` mismatch; unrelated to
  ownership.
* Returning a nested aggregate field or a whole array parameter, dict/optional
  string containers, nested `مصفوفة<مصفوفة<نص>>`, `shahin_array_set` overwrite
  leaks, and array element stores from a borrowed parameter string remain open.
* A direct `Return Copy(local)` paired with an explicit callee drop is still not
  flagged by the release axis.
* The arena path remains experimental and fail-closed under U-2(a).

### 2026-11-01 continuation 26 — indexed string reads are duplicates, not transfers

**Goal.** Close `probe_str_array_reassign` (`متغير ش = أ[0]`), which the gate
rejected with `OGA-MOVE-FALSE-COPY`: the Path-B authority recorded a Bind move
fact for the indexed source, but the carrier lowered a Copy.

**Correction to the continuation-25 roadmap.** The roadmap said to "serve the
Bind fact" by flipping the read temp to `Move`. The backend evidence contradicts
that premise: `shahin_array_get` returns the stored pointer without copying, and
the call lowering `shahin_strdup`s the result into the destination for an `i8*`
return. An indexed string read is therefore a **non-destructive duplicate** —
the array keeps its own element — exactly the convention already applied to a
string field read. The carrier's Copy was the sound choice; the *fact* was the
false promise. The fix rectifies the authority rather than the carrier.

**Rules adopted.**

1. An IndexExpression source whose element type is a heap string is a value
   read, never a transfer host. No move fact is recorded, so no move record is
   demanded and the duplicate is owned by the destination alone.
2. The rule is type-scoped, not shape-scoped: a non-string Move element
   (`مصفوفة<ح>`, nested `مصفوفة<مصفوفة<نص>>`) keeps the move fact and stays
   fail-closed. The backend has no duplicate for those, so accepting them would
   alias one allocation across the array and the binding.
3. An indexed STORE (`أ[1] = ش`) already duplicates a string operand before
   `shahin_array_set`; the source binding keeps its ownership.

**Mechanics.** `semantic_arena::maybe_record_move_fact_ast` returns early for
an `IndexExpression` source whose `resolve_place_type_id_ast` element kind is
`ArenaTypeKind::Str`. This sits beside the existing `ReferenceExpression` and
cast-source exclusions: all three are value reads whose backend lowering does
not transfer ownership.

**Verification.**

| Check | Result |
| --- | --- |
| Gate on `compiler/combined.sha` | **Accept**, 7/7 Satisfied; 42 moves / 351 drops / 485 release-axis sites; 0 gaps / 0 violations — identical to continuation 25 |
| Same corpus, `SHAHIN_NO_MIR_OPT=1` | **Accept**; 42 moves / 359 drops / 497 sites; 0 gaps / 0 violations |
| `cargo test --lib` | **1942 passed / 0 failed / 7 ignored** |
| `cargo test --test ownership_ffi_pointer` | **66 passed / 0 failed** |
| `cargo test --test test_golden_ownership` | **11 passed / 0 failed** |
| `cargo test --test e30003_diagnostic_cells` | **6 passed / 0 failed** |
| `cargo test --test ownership_array_literal_transfer` | **2 passed / 0 failed** |
| `cargo test --test ownership_nested_field_read` | **2 passed / 0 failed** |
| `cargo test --test ownership_indexed_read_copy` | **2 passed / 0 failed** (new: string element read = 0 move records, duplicate binding destroyed once; non-string element read still Reject) |
| Probe `probe_str_array_reassign` | Pre-fix: Reject `OGA-MOVE-FALSE-COPY`. Post-fix: **Accept**, 0 move records, prints `س` then `س`, rc=0. IR: `array_get` → `strdup` into the binding; `array_set` ← `strdup` of the binding; teardown frees each allocation once |
| Probe `p11_struct_elem_read` (`مصفوفة<ح>`, struct element) | Still **Reject** `OGA-UAM-FALSE-COPY` — no duplicate exists, so the promise stays fail-closed |
| Probe `p12_nested_str_array_read` (`مصفوفة<مصفوفة<نص>>`) | Still **Reject** `OGA-UAM-FALSE-COPY` — same boundary |

**Counter movement.** None on the corpus: it contains no indexed-read transfer
host, so the removed fact was not represented in either mode. No verdict or
violation counter changed. The probe class moves from false-Reject to Accept
with a single owner per allocation; two adjacent shapes remain Reject by design.

**Residuals.** Unchanged from continuation 25, with these clarifications:

* Non-string Move elements read out of an array (`مصفوفة<ح>`,
  `مصفوفة<مصفوفة<نص>>`) remain fail-closed pending a deep-copy authority
  (task #27).
* `shahin_array_get` only supports pointer-sized elements; a struct element is
  an unsupported runtime shape behind that fail-closed verdict.
* Returning a nested aggregate field or a whole array parameter, dict/optional
  string containers, `shahin_array_set` overwrite leaks, and array element
  stores from a borrowed parameter string remain open.
* A direct `Return Copy(local)` paired with an explicit callee drop is still not
  flagged by the release axis.
* The corpus still trips the pre-existing llc `i1`/`i64` mismatch; unrelated to
  ownership.
* The arena path remains experimental and fail-closed under U-2(a).

### 2026-11-01 continuation 27 — deep-copy authority for owned arrays

**Goal.** Close continuation 26's first residual: a non-string Move element
read out of an array (`مصفوفة<مصفوفة<نص>>`) was fail-closed because the backend
had no duplicate for it, and an array field read out of an owned struct was a
destructive transfer that nulled the source field. Both shapes now have a real
deep copy, so they become value reads: the source keeps its handle, the
destination owns an independent one, and every owner is destroyed exactly once.

**Rules adopted.**

1. An array whose element type is itself duplicable is a duplicable value. A
   read of it (indexed element, struct field, struct-field-of-array, or a
   nested array literal element) is non-destructive: the backend allocates a
   fresh typed array and copies the elements in. Enums, optionals, results,
   futures, dicts and array-of-struct elements keep their fail-closed promise.
2. Field-read suppression is **array-scoped**, not general. A `نص` or
   struct field read bound to a named local keeps the continuation-25 contract
   (a single transfer, the drop schedule skips the moved field). Only the
   array shape changed, because it was the shape that could not be copied.
3. Caller memory is still never owned. A by-value parameter's array field is a
   borrowed view even though a deep copy now exists: the callee must not
   allocate-and-free a private clone merely to read one element of caller
   memory. A cloneable string leaf is still duplicated (continuation 20/21).
4. A compiler temporary that was shallow-copied into a named owning binding is
   dead after the store. Its scope-exit destructor is retired, for every owned
   type, not only `نص`.

**Mechanics.**

1. `semantic_arena::maybe_record_move_fact_ast` gains
   `arena_type_deep_duplicable` (`نص`, arrays of duplicable elements, structs
   of duplicable fields) and suppresses the move fact for (a) an
   `IndexExpression` whose element is a duplicable array (the `Str` arm stays)
   and (b) a `FieldAccess` whose type is an array of duplicable elements.
   Struct elements of arrays still record the fact (`p11` stays Reject).
2. `mir_to_ir::emit_array_handle_clone` stores the source handle in a slot,
   runs `emit_array_deep_clone` over it (typed allocate + element-wise
   `copy_in`, recursing per element type) and loads the fresh handle back. It
   is used (a) by `Rvalue::FieldAccess` through the existing
   `type_deep_cloneable` branch and (b) by `shahin_array_set` when the stored
   element is an array. The old `shahin_array_set` path `strdup`-ed any `i8*`
   element, which stored an array *descriptor* copy sharing `data` with the
   original; both handles then freed it (`STATUS_HEAP_CORRUPTION`).
3. `mir_to_ir`'s field-read path registers a caller-owned, non-cloneable-leaf
   field as a borrow **before** the deep-clone branch, restoring the
   continuation-22 rule for by-value parameters.
4. `nll::transfers_owned_value_into_binding` is generalized from `نص` to every
   owned type, and `insert_escape_drops` skips such temporaries. Previously the
   escape-drop pass re-created the destructor of a temporary that had already
   been copied into a named binding (`p16` remained Reject and `p12` crashed).
5. `ast_to_mir::lower_variable` retires the initializer's anonymous owning
   temporary after the store (`consume_anonymous_owned_temp`), now for arrays
   and structs as well.

**Verification.**

| Check | Result |
| --- | --- |
| Gate on `compiler/combined.sha` | **Accept**, 7/7 Satisfied; 42 moves / **324** drops / **458** release-axis sites; 0 gaps / 0 violations |
| Same corpus, `SHAHIN_NO_MIR_OPT=1` | **Accept**; 42 moves / **330** drops / **468** sites; 0 gaps / 0 violations |
| `cargo test --lib` | **1942 passed / 0 failed / 7 ignored** |
| `ownership_deep_copy_authority` (new) | **2 passed** — nested array element read: 0 move records, source and duplicate each destroyed once, IR has one typed clone per duplicate; array field read into a named local: no projected move, source struct and binding each destroyed once, both reads lower through `shahin_array_get` |
| `ownership_ffi_pointer` | 66 passed (still: a by-value array field is borrowed, the callee releases nothing) |
| `ownership_nested_field_read` / `ownership_indexed_read_copy` | 2 / 2 passed (struct-field transfer and element-duplicate contracts unchanged) |
| Remaining `ownership_*` binaries | adversarial 8, array_literal_transfer 2, borrow 5, builtin_return_move 1, concurrency 28, memory_api 2, memory_safety 28, move 3, edge_cases 31/1 (known `edge_copy_type_in_struct`), r3b6 21, r8_gates 4, stress 18, tests 8, type_safety 32, provable_move ×3, gate_real_* ×5, test_ownership_regression 9, test_golden_ownership 11 — all green |
| `c52_arrays` / `g9_array_parity_gates` / `e30003_diagnostic_cells` | 11 / 8 / 6 passed |
| Probe `p10_struct_field_read_bind` | **Accept**, prints `مرحبا`, `تم`, rc=0 (struct field transfer unchanged) |
| Probe `p11_struct_elem_read` (`مصفوفة<ح>`) | **Reject** `OGA-UAM-FALSE-COPY` — array-of-struct elements stay fail-closed |
| Probe `p12_nested_str_array_read` | Pre-fix crashed (`0xc0000374`) / Reject. Post-fix **Accept**, prints `أ`, rc=0 |
| Probe `p14_number_array_read` | **Accept**, prints `1`, rc=0 |
| Probe `p15_array_field_read` | **Accept**, prints `أ`, `ب`, rc=0 — the source field stays readable after the binding |
| Probe `p16_str_field_read_bind` | **Accept**, prints `أ`, rc=0 |
| Probe `p17_byval_array_field_read` (by-value parameter) | **Accept**, prints `س`, rc=0; the callee borrows the field and releases nothing |
| Probe `p18_nested_reread` (`م[0]` bound, then `م[0][1]`) | **Accept**, prints `أ`, `ب`, rc=0 |

**Counter movement.** Corpus drop sites and release-axis sites fall by 27 in
both modes (351→324 drops, 485→458 sites optimized; 359→330, 497→468 no-opt).
The removed sites are the redundant destructors of initializer temporaries that
had already been copied into a named owner; the gate reports `drop_gap=0` and
`drop_violation=0`, so no required destruction was lost. Verdicts, moves and
every violation/gap counter are unchanged.

**Residuals.**

* An array index whose base is an owned struct field (`س.أسماء[1]`) still
  materialises a deep clone of the whole array to read one element. It is
  sound but wasteful; a place-based index base would borrow the field. No such
  borrow lowering exists yet.
* `مصفوفة<ح>` elements remain fail-closed: arrays of structs still store a
  bare pointer (`element_size` 8) and have no element clone.
* Enums, optionals, results, futures and dict containers still have no deep
  copy at any duplication site and stay fail-closed.
* Returning a nested aggregate field or a whole array parameter, dict/optional
  string containers, `shahin_array_set` overwrite leaks, and array element
  stores from a borrowed parameter string remain open (task #28).
* A direct `Return Copy(local)` paired with an explicit callee drop is still not
  flagged by the release axis.
* The corpus still trips the pre-existing llc `i1`/`i64` mismatch; unrelated to
  ownership.
* The arena path remains experimental and fail-closed under U-2(a).

### 2026-11-01 continuation 28 — caller memory is never transferred; literal identity and the optimized literal-field alias

**Goal.** Continue task #28 (interprocedural and container ownership gaps) by
closing the authority defects measured while probing the continuation-27
surface: a whole-place read of a by-value parameter was still recorded as a
transfer, struct literals shared one `SourceSpan::default()` identity, and the
optimizer's copy propagation of a call-result temporary into a struct-literal
field produced an optimized-only `OGA-DROP-MISSING-DROP`.

**Rules adopted.**

1. Caller memory is never transferred. Any read rooted at a by-value parameter
   of a deep-duplicable type — a whole place (`متغير ت = ن`, `أرجع ن`) as much
   as a projection (`س.أسماء`, `س[0]`) — is a value read. The backend
   materialises an independent owner (strdup / typed array clone / in-place
   struct clone) or fails closed; the authority records no move fact.
2. A `StructLiteral` node needs a real span. `SourceSpan` is the move-fact map
   key, so two literals sharing the default span make the first literal's fact
   answer for the second (a nested payload literal's fact served to the outer
   call-argument literal emitted a `Move` at a site with no carrier record).
3. D4 (aggregate alias) covers the construct-field form. A whole aggregate
   temporary `Copy`-ed into a struct-literal field is an ALIAS representation,
   not a second owner, when the aggregate destination is destroyed in-frame or
   leaves the frame (returned local / returned struct temporary). An unnamed
   temporary is the only source the rule admits; a named local stays
   fail-closed because the backend refuses it as a second owner.

**Mechanics.**

1. `parser::parse_expression` (struct-literal branch) uses
   `span_between(expr_start)` instead of `SourceSpan::default()`, matching
   `parse_array_literal`.
2. `semantic_arena::maybe_record_move_fact_ast` suppresses the fact for every
   place rooted at a by-value parameter whose type is deep-duplicable (the
   continuation-23 projection-only suppression generalized).
3. `ownership_gate::evaluate_drop` computes the owner set
   `destroyed_owners` (dropped ∪ move-record locals, unchanged for the
   `Use(Copy)` D4 arm) and `destroyed_or_returned` (additionally returned locals
   and returned struct temporaries) for the new `StructConstruct` field arm,
   which exempts only whole-place unnamed temporaries.
4. The leftover `[DBG-CONS2]` diagnostic print in
   `ast_to_mir::consume_anonymous_owned_temp` is removed.

**Verification.**

| Check | Result |
| --- | --- |
| Gate on `compiler/combined.sha` | **Accept**, 7/7 Satisfied; 41 moves / 231 drop sites / 364 release-axis sites; 0 gaps / 0 violations / `dblfree_unanchored=0` |
| Same corpus, `SHAHIN_NO_MIR_OPT=1` | **Accept**; 41 moves / 237 drops / 374 sites; 0 gaps / 0 violations |
| `cargo test --lib` | **1942 passed / 0 failed / 7 ignored** |
| `ownership_deep_copy_authority` | **9 passed** (8 continuation-27 + `optimized_construct_field_from_a_returned_temp_is_not_a_missing_drop`). The new test lowers the `س = تقدم(س); رجع ناتج { الحالة: س }` shape, applies the shipping record-maintaining optimizer, asserts the field reads an unnamed temporary directly, that the temporary has no drop record and no emitted destructor, and that both gate modes Accept |
| `ownership_ffi_pointer` / `test_golden_ownership` / `e30003_diagnostic_cells` | 66 / 11 / 6 passed |
| `ownership_nested_field_read` / `ownership_indexed_read_copy` | 2 / 2 passed |
| `ownership_adversarial` / `ownership_array_literal_transfer` / `ownership_borrow` / `ownership_builtin_return_move` / `ownership_concurrency` | 8 / 2 / 5 / 1 / 28 passed |
| `ownership_memory_api` / `ownership_memory_safety` / `ownership_move` / `ownership_r3b6` / `ownership_r8_gates` / `ownership_stress_tests` / `ownership_tests` / `ownership_type_safety` | 2 / 28 / 3 / 21 / 4 / 18 / 8 / 32 passed |
| `ownership_provable_move_arena{,2,_smi_compare}_test` / `ownership_gate_real_{arena_traversal,comparison,transfer,traversal}_test{,s}` | 1 / 1 / 1 / 1 / 2 / 1 / 1 passed |
| `test_ownership_regression` / `c52_arrays` / `g9_array_parity_gates` | 9 (+7 ignored) / 11 / 8 passed |
| Known pre-existing reds | Unchanged counts: `ownership_edge_cases` 31/1 (`edge_copy_type_in_struct`), `ownership_r4_gates` 13/2, `ownership_r3b` 17/1, `ownership_signature_key_cells` 3/2, `ownership_gate_e2e_halt` 0/4, gate identity real/mapping 0/1 each, `mfc_a4_array_literal_substitution` 7/3 |
| Probe `p19b_return_struct_field` | **Accept**, prints `مرحبا`, rc=0 |
| Probe `p20b_return_array_field` | **Accept**, prints `أ`, `ب`, rc=0 |
| Probe `p21_return_array_param` | **Accept**, prints `أ`, rc=0 |
| Probe `p24_nested_struct_literal` | **Accept**, prints `مرحبا`, `تم`, rc=0 |
| Probe `p25_bind_param_str` | **Accept**, prints `مرحبا`, `مرحبا`, rc=0 — binding a by-value string parameter duplicates; the caller's string survives |
| Probe `p28_two_struct_literals` | **Accept**, prints `أ`, `ب`, rc=0 — two literals, two distinct facts |
| Probe `p29_opt_construct` (new) | **Accept**, prints `أ`, rc=0; 4 drop sites / 8 release sites, 0 gaps / 0 violations — the minimized `اقرأ_نص` shape |

**Counter movement.** Corpus moves 42 → 41: the `الحالة: س` field of
`نتيجة_اقرأ_نص` is now a value read of caller memory, not a transfer. Drop
sites 324 → 231 (optimized) and 330 → 237 (no-opt); release-axis sites 458 →
364 and 468 → 374. The removed destructors are anonymous initializer/call-result
temporaries that are shallow-copied into a named owner (the binding-transfer
alias model); every remaining drop-registered local still carries an emitted
drop or a recorded consumption, so the gate reports `drop_gap=0`,
`drop_violation=0` and `dblfree_violation=0` in both modes. Verdicts and every
false-copy / false-move / UAM counter are unchanged at zero.

**Residuals.**

* `مصفوفة<ح>` elements, enums, optionals, results, futures and dict containers
  still have no deep copy and stay fail-closed at every duplication site.
* Dict/optional string containers, `shahin_array_set` overwrite leaks, array
  element stores from a borrowed parameter string, and the index-base borrow
  optimisation (`س.أسماء[1]` deep-clones the whole array) remain open.
* The corpus still trips the pre-existing llc `i1`/`i64` mismatch; unrelated to
  ownership.
* The arena path remains experimental and fail-closed under U-2(a).

### 2026-11-01 continuation 29 — owned array-slot stores and the `مصفوفة_اضف` borrow result

**Goal.** Continue task #28 by closing two container defects measured in the
continuation-28 residual list: the overwriting `shahin_array_set` leaked the
previous element of every string array, and `مصفوفة_اضف` (array push) returned
the SAME descriptor it mutated, so binding its result created a second owner
and a double free at scope exit. Probing the push path then exposed a third,
independent defect: pushing a place-owned string stored an ALIAS of the
binding's buffer, so the binding's drop and the array's element sweep freed one
allocation (measured heap corruption, `0xc0000374`).

**Rules adopted.**

1. An array slot is an owner. Every store into a pointer-sized element slot
   releases the element it replaces. `shahin_array_set_owned` implements this
   release; the legacy `shahin_array_set` stays for scalar/other element kinds.
   The lowering duplicates a place-owned string before the store, but not a
   string literal, which the generic call-argument path has already duplicated
   (`strdup`), so neither path leaks an extra copy.
2. `مصفوفة_اضف` returns a borrow. The runtime returns the same descriptor; the
   call-result temporary is a VIEW of the first argument's allocation, never a
   second owner. `normalize_array_push_aliases` retires the scope-exit
   destruction of a discarded alias and rejects any value read of it
   fail-closed (`errorE40001`, Arabic diagnostic). The NLL escape pass
   (`nll::call_result_aliases_array_argument`) and the DROP audit
   (`ownership_gate::is_array_push_result_view`) apply the same view model so
   neither re-creates nor flags an alias destructor.
3. `مصفوفة_اضف` KEEPS the appended value. The runtime copies the
   pointer-sized element and the array's typed drop releases every element, so
   a string read from a place is duplicated before the push; the source keeps
   its own owner. Literals are already duplicated by the generic argument
   path. Only an unnamed temporary that merely carries the push result (an
   `إذا` block value) is discarded; a named binding, a projected store, a call
   argument, a borrow or a return observes the alias and is rejected.
4. A reference is not an array. `&مصفوفة<T>` is a pointer to the descriptor
   cell, not the descriptor; passing it to `مصفوفة_اضف` / `مصفوفة_عين` /
   `مصفوفة_احصل` / `مصفوفة_طول` used to reach the runtime and abort. The
   semantic layer rejects a `Ref` or `Pointer` first argument fail-closed.

**Mechanics.**

1. `src/qamar/runtime.c`: `shahin_array_set_owned` (line 1150) frees the old
   element through `shahin_free`; `shahin_array_new_typed` zero-initialises the
   buffer, so untouched slots read back as NULL and need no release.
2. `src/mir_to_ir.rs`: declares the helper (line 543) and retargets a
   `shahin_array_set` call to `@shahin_array_set_owned` when the element type is
   `Str` (line 6094), after duplicating only place-owned string operands.
3. `src/runtime_abi.rs`: registers the helper with `MutBorrow, Copy, Copy`
   (line 869); the verifier test fixture lists its declaration (line 1424), as
   INV-RT-05 requires every registered runtime function to be declared.
4. `src/ast_to_mir.rs`: `normalize_array_push_aliases` (line 8636) scans every
   block for a `shahin_array_push` destination whose array argument is a
   different place, carries the alias through unnamed copies to a fixed point
   (line 8678), retires the Drop of an unobserved alias, and returns the
   observed aliases; the per-function pipeline reports them (line 816) before
   `nll::insert_automatic_drops` runs.
5. `src/nll.rs`: `call_result_aliases_array_argument` (line 1520) exempts the
   alias from automatic and escape drops (lines 1742, 3089).
6. `src/ownership_gate.rs`: `is_array_push_result_view` (line 906) feeds
   `array_push_views` (line 6285) and the missing-drop exemption (line 6358).
7. `src/mir_to_ir.rs`: the push lowering duplicates a `Str` place operand
   before the call (line 6129); a literal is left to the generic duplicate.
8. `src/semantic/mod.rs`: the array builtins reject a `Ref`/`Pointer` first
   argument (line 6638).

**Verification.**

| Check | Result |
| --- | --- |
| Gate on `compiler/combined.sha` | **Accept**, 7/7 Satisfied; 41 moves / 231 drop sites / 364 release-axis sites; 0 gaps / 0 violations / `dblfree_unanchored=0` — counters unchanged (the corpus has no push use) |
| Same corpus, `SHAHIN_NO_MIR_OPT=1` | **Accept**; 41 moves / 237 drops / 374 sites; 0 gaps / 0 violations |
| `cargo test --lib` | **1942 passed / 0 failed / 7 ignored** |
| `c52_arrays` / `g9_array_parity_gates` | 11 / 8 passed |
| `ownership_deep_copy_authority` / `ownership_ffi_pointer` / `ownership_array_literal_transfer` | 9 / 66 / 2 passed |
| Probe `p22_array_set_overwrite` | **Accept**, prints `ج`, rc=0; IR emits `strdup` then `shahin_array_set_owned` for both the literal stores and the overwrite |
| Probe `p30_array_set_from_binding` | prints `ب`, `ب`, rc=0 |
| Probe `p31_array_set_in_loop` | prints `ج`, `ب`, rc=0 |
| Probe `p32_numeric_array_set` | prints `7`, rc=0; no owned stores (scalar element) |
| Probe `p33_push_str` (discarded push) | **Accept**, prints `س`, rc=0; pre-opt MIR drops only locals 0 and 2, never the push-result alias local 1 |
| Probe `p39_push_loop` (new) | prints `س`, `س`, rc=0 |
| Probe `p40_push_fresh_literal` (new) | **Accept**, prints `تم`, rc=0 — discarded push on a fresh literal temp |
| Probes `p34_push_self_assign`, `p35_push_two_bindings`, `p36_push_field_fresh` | **Reject**, rc=1, `errorE40001`: the push result is the array itself and cannot be used as an independent value |
| Probe `p45_push_owned_local` (new) | **Accept**, prints `7`, rc=0 — push is the trailing statement of an `إذا` block; the alias flows into the unnamed block value and is discarded. Before the duplication fix this shape compiled and corrupted the heap (`0xc0000374`) |
| Probe `p45b` (new) | **Accept**, prints `داخل`, `7`, rc=0 — same push followed by another statement |
| Probe `p46_push_then_use` (new) | **Accept**, prints `7`, `7`, rc=0 — the pushed local and the array slot own independent copies |
| Probe `p47_push_param_string` / `p48_ref_array_builtins` (new) | **Reject**, rc=1, `errorE20003`: a `&مصفوفة<T>` argument to the array builtins is rejected instead of aborting in the runtime |
| Probes `p41_return_after_release`, `p43_alias_release_return` | **Reject**, `DBLFREE-RELEASE-U1` — `Return` of a released allocation is already flagged by the release axis |
| Probes `p19b`, `p20b`, `p21`, `p24`, `p25`, `p28`, `p29` | Accept with unchanged output |
| Full `p*`/`probe_*` sweep (157 programs) | 0 heap-corruption and 0 access-violation crashes |

**Residuals.**

* Nested arrays (`مصفوفة<مصفوفة<...>>`) still take the legacy `array_set` path:
  overwriting an element descriptor leaks the replaced descriptor and its
  buffer. Pushing one descriptor into another (`مصفوفة_اضف` of an array) has no
  deep-clone decision yet and is not covered by the `Str` duplication rule.
* A pushed element whose type is a pointer-sized struct takes the legacy
  pointer-copy path with no field duplication.
* Array element stores from a borrowed parameter string use the owned path and
  duplicate, but there is no deeper containment model (dict / optional / result
  string containers) yet.
* Reference-to-array operations are unsupported: `مصفوفة_اضف`/`عين`/`احصل`/
  `طول` reject a `&مصفوفة<T>` argument, and `حجم`/indexing a reference fail
  type unification. Mutating a caller's array through a reference needs a
  dereference-lowering design (the descriptor itself is stable, so a loaded
  descriptor would be correct).
* Value-position use of a void call (`متغير ن = اطبع_عدد(1)`) still compiles and
  silently yields 0 instead of failing closed (the `p37`/`p38` probes).
* `مصفوفة<ح>` elements, enums, optionals, results and futures remain
  fail-closed at every duplication site.
* A direct `Return Copy(local)` paired with an explicit release is flagged by
  the release axis (`DBLFREE-RELEASE-U1`, probes `p41`/`p43`); the remaining
  case is a raw-pointer copy of a field from a local aggregate whose own drop
  frees it (probe `p44` is accepted because the aggregate has no destructor).
* The corpus still trips the pre-existing llc `i1`/`i64` mismatch; unrelated to
  ownership.
* The arena path remains experimental and fail-closed under U-2(a).

### 2026-11-01 continuation 30 — void calls can no longer masquerade as values

**Goal.** Close the last value-position hole measured in continuation 29: a call
that produces no value (`اطبع_عدد(1)`, `فراغ()`) could be bound, assigned,
printed or passed as an argument, and the lowering silently used 0 as the
"result". Probing exposed two layers — the four value positions themselves and
the unannotated-function return type that let a void call unify with any
expected type.

**Rules adopted.**

1. A `فارغ` expression is not a value. A variable initializer, an assignment
   right-hand side, a print operand and a call argument each reject a `Void`
   operand fail-closed (`errorE20003`, Arabic diagnostic) instead of compiling
   with a silent 0.
2. An unannotated function with no value-bearing `رجع` IS `فارغ`. The return
   type used to default to a fresh type variable, so `تأخذ(فراغ())` unified
   `فارغ` with the parameter type and escaped the argument check. The
   declaration now scans its own body (recursively through blocks, loops,
   switches, `إذا`, `اذا_اذا`, `بينما_اذا`, `حاول/امسك`, `طابق`, and block
   expressions, but never into a nested function) and only falls back to the
   inferring type variable when a value return exists.

**Mechanics.**

1. `src/semantic/mod.rs`: `function_returns_a_value` / `statement_returns_a_value`
   / `expression_returns_a_value` (line 5065) implement the AST scan;
   `analyze_function_statement` uses it for the return-type default
   (line 5249).
2. Same file: void checks in the variable initializer (line 4844), the
   assignment `=` branch (line 5996), the call-argument loop (line 6277) and
   the print statement (line 5043).

**Verification.**

| Check | Result |
| --- | --- |
| Gate on `compiler/combined.sha` | **Accept**, 7/7 Satisfied; 41 moves / 231 drop sites / 364 release-axis sites; 0 gaps / 0 violations / `dblfree_unanchored=0` — counters unchanged |
| Same corpus, `SHAHIN_NO_MIR_OPT=1` | **Accept**; 41 moves / 237 drops / 374 sites; 0 gaps / 0 violations |
| `cargo test --lib` | **1942 passed / 0 failed / 7 ignored** |
| `c52_arrays` / `g9_array_parity_gates` / `ownership_deep_copy_authority` / `ownership_ffi_pointer` / `ownership_array_literal_transfer` | 11 / 8 / 9 / 66 / 2 passed |
| Probes with a pre-existing red baseline (`ownership_edge_cases`, `ownership_r4_gates`, `ownership_r3b`, `ownership_signature_key_cells`, `ownership_gate_e2e_halt`, `mfc_a4_array_literal_substitution`) | Counts unchanged: 31/1, 13/2, 17/1, 3/2, 0/4, 7/3 |
| Probe `p37_void_assign` / `p38_void_assign2` | **Reject**, rc=1 — `لا يمكن تهيئة المتغير ... بنتيجة تعبير لا يُرجع قيمة (فارغ)` |
| Probe `p49_void_variants` | **Reject**, rc=1 — `لا يمكن إسناد نتيجة تعبير لا يُرجع قيمة (فارغ)` |
| Probe `p50_void_arg` | **Reject**, rc=1 — `لا يمكن طباعة تعبير لا يُرجع قيمة (فارغ)` (`اطبع` is a `PrintStatement`, not a call) |
| Probe `p51_void_userarg` | **Reject**, rc=1 — `المعامل 1 للدالة 'تاخذ' تعبير لا يُرجع قيمة (فارغ)`; the declaration prints `-> فارغ` |
| Full `p*`/`probe_*` sweep (211 programs) | 0 heap-corruption and 0 access-violation crashes |

**Residuals.**

* A void call in a `رجع` position of a value-returning function is already
  covered by the return-type unification; a void call as an index, condition
  or field receiver still relies on downstream unification rather than a
  dedicated diagnostic.
* The other residuals of continuation 29 (nested-array set/push, pointer-sized
  struct push, borrowed-container strings, reference-to-array mutation,
  `مصفوفة<ح>` lifting, the `p44` raw-pointer return) remain open.

### 2026-11-01 continuation 31 — nested containers overwrite cleanly; aggregates fail closed

**Goal.** Close continuation 29's first residual: nested containers
(`مصفوفة<مصفوفة<نص>>`, `مصفوفة<مصفوفة_نص>`) had two holes. Overwriting a slot
(`أ[0] = ب`) leaked the descriptor the slot used to own, and inserting a
nested container (`أضف` / slot store) copied the handle without cloning, so the
source binding and the container shared one descriptor and freed it twice.
Probing the same paths for aggregates exposed a silent miscompile instead.

**Contract adopted.**

* **Overwrite releases the replaced slot (recursively).** `a[i] = b` on a
  nested container first sweeps the elements the old descriptor owns and frees
  its buffer, then stores the new handle. This is the same teardown the
  array's own drop loop performs, applied to a single slot.
* **Insertion is copy-in.** When the inserted operand is a `Copy` place, a
  nested container value is deep-cloned before it is stored or pushed, so the
  container owns its own descriptor exactly like it owns its own string
  elements. A `Move` operand is a transfer and keeps the raw handle.
* **Owned aggregates fail closed.** `هيكل` / `عدّاد` / optional / result /
  user generic elements are not one word and have no heap-boxing model yet.
  Storing or pushing one is a hard compile error in the backend instead of
  emitting invalid IR or storing a stack pointer.
* **Semantic move stays stricter than the physical copy-in.** `أضف` and
  indexed stores mark a non-Copy right-hand side as moved (E30003 on later
  use) while MIR still emits a `Copy` and keeps the source's drop. This is
  sound — never a leak, never a double free — and deliberately unchanged:
  relaxing the stdlib ownership signature would move golden expectations and
  needs owner review.

**Mechanics.**

1. `src/mir_to_ir.rs`: `emit_array_slot_release` (line 2354) loads the old
   element pointer through `@shahin_array_element_ptr`, bitcasts to `i8**`,
   loads, null-checks, then in `aslot_release_<tag>` emits
   `emit_array_element_drops(old, element_type)` followed by
   `call void @shahin_array_free(i8* %old)`, branching to
   `aslot_skip_<tag>`.
2. Same file: `array_element_needs_boxing` (line 2404) classifies structs,
   enums, optionals and non-collection generics; `nested_container_element`
   (line 2419) extracts the inner element type of `مصفوفة<…>` and one-parameter
   builtin collections.
3. Same file: array-set rejects a boxed element kind before emitting any IR
   (line 6159, Arabic message), the `Array(inner)` set branch clones `Copy`
   operands and calls `emit_array_slot_release` (line 6191), and the
   one-parameter builtin-collection branch mirrors it.
4. Same file: the push path rejects boxed aggregates (line 6273) and clones
   `Copy` nested-container operands before `شاهين_مصفوفة_أضف`.
5. The legacy `shahin_array_set` is used after the explicit slot release, not
   `shahin_array_set_owned`: the slot is already empty, so the runtime must not
   free it a second time.

**Verification.**

| Check | Result |
| --- | --- |
| Gate on `compiler/combined.sha` | **Accept**, 7/7 Satisfied; 41 moves / 231 drop sites / 364 release-axis sites; 0 gaps / 0 violations / `dblfree_unanchored=0` |
| Same corpus, `SHAHIN_NO_MIR_OPT=1` | **Accept**; 41 moves / 237 drops / 374 sites; 0 gaps / 0 violations |
| `cargo test --lib` | **1942 passed / 0 failed / 7 ignored** |
| `c52_arrays` / `g9_array_parity_gates` / `ownership_deep_copy_authority` / `ownership_ffi_pointer` / `ownership_array_literal_transfer` | 11 / 8 / 9 / 66 / 2 passed |
| Pre-existing red baselines | Unchanged: 31/1, 13/2, 17/1, 3/2, 0/4, 7/3 |
| Probe `p52b_nested_array_move` | **Accept**, prints `ص`; IR has `aslot_release_40` / `aslot_skip_40` / `shahin_array_free(i8* %38)` |
| Probe `p53b_nested_push_move` | **Accept**, prints `س`; IR: `array_clone_alloc_18` precedes `shahin_array_push(i8* %12, i8* %32)` |
| Probe `p52_nested_array_set` / `p53_nested_array_push` | **Reject**, E30003 `استخدام متغير منقول` on post-use of the copied source (expected; the physical operation is copy-in) |
| Probe `p54_struct_array_set` | **Reject**, E30003 (semantic move precedes the backend) |
| Probe `p55_struct_fresh_push_set` | **Reject**, rc=1 — `لا يمكن إضافة قيمة من نوع 'صندوق' إلى مصفوفة: …` (backend fail-closed) |
| `p*` / `probe_*` sweep on the rebuilt binary | 2 entries were environment false positives (`Cannot create temporary file in A:\Temp`); both are rc=0 when `TEMP` is set |

**Residuals.**

* Array elements of `هيكل` / `عدّاد` / optional / result need a heap-boxing
  model before they can be stored; until then the backend rejects them.
* Semantic over-rejection of copy-in sources (`E30003` after `أضف`/`أ[i]=x`)
  is safe but stricter than necessary; relaxing it requires owner review of
  the stdlib ownership signature.
* The other residuals of continuation 29 (borrowed-container strings,
  reference-to-array mutation, `مصفوفة<ح>` lifting, the `p44` raw-pointer
  return) remain open.

### 2026-11-01 continuation 32 — a declaration without an initialiser starts defined

**Goal.** Close the safety hole the continuation-31 sweep surfaced. A source
declaration without an initialiser (`متغير س: صندوق`, `متغير س: نص`,
`متغير س: عدد`) lowered to `StorageLive` plus a bare `alloca`; nothing wrote
the slot. Reading it returned indeterminate bits: measured on
`field_init_ptr_probe`, `س.ع` loaded a garbage pointer that `تحرير` then
freed, and `p56_uninit_str` printed leftover heap bytes as if they were the
variable's string.

**Rule adopted.** A declaration without an initialiser is zero-initialised at
function entry: `0` for scalars, `null` for pointers/strings/containers, and
`zeroinitializer` for aggregates. Every read is defined, every null-checked
free is a no-op, and a null container handle is a defined state
(`مصفوفة_طول(null)` is 0; a mutating call on it aborts with the runtime's
fail-closed exit instead of touching memory). The rule is scoped: only source
locals that can be read before a dominating full write in the entry block pay
the store, so initialised declarations keep their previous prologue and the
LLVM golden fixtures are untouched.

**Mechanics.**

1. `src/mir_to_ir.rs`: `entry_zero_init_locals` (line 2802) scans the function
   for every read (rvalue operands, borrow/dereference places, drop places,
   virtual-call receiver/vtable/args, and terminator operands) and records each
   local's first event in the entry block — a full-place `Assign`/call
   destination is a write, anything else is a read. A named, non-parameter
   local that is read anywhere and whose first entry-block event is not a full
   write is selected. `س = س` records the read, because an assignment reads its
   right-hand side before writing the destination.
2. Same file: the prologue (line 2023) emits `store <ty> null` for pointer-like
   IR types and `store <ty> zeroinitializer` otherwise, after the alloca loop and
   before the existing S6/D2-A null-guard sweep. Neither path clobbers a
   parameter slot.
3. `tests/codegen_decl_zero_init.rs` (new): one cell asserts the
   `zeroinitializer` store for an uninitialised struct slot, one asserts an
   initialised declaration emits none.

**Verification.**

| Check | Result |
| --- | --- |
| Gate on `compiler/combined.sha` | **Accept**, 7/7 Satisfied; 41 moves / 231 drop sites / 364 release-axis sites; 0 gaps / 0 violations / `dblfree_unanchored=0` — counters unchanged |
| Same corpus, `SHAHIN_NO_MIR_OPT=1` | **Accept**; 41 moves / 237 drops / 374 sites; 0 gaps / 0 violations |
| `cargo test --lib` | **1942 passed / 0 failed / 7 ignored** |
| `codegen_decl_zero_init` | 2 passed |
| `codegen_entry_null_init` | 2 passed |
| `c52_arrays` / `g9_array_parity_gates` / `ownership_deep_copy_authority` / `ownership_ffi_pointer` / `ownership_array_literal_transfer` | 11 / 8 / 9 / 66 / 2 passed |
| Pre-existing red baselines | Unchanged: 31/1, 13/2, 17/1, 3/2, 0/4, 7/3 |
| Probe `field_init_ptr_probe` | **rc=0**, no output; IR: `store { i64* } zeroinitializer, { i64* }* %0` before the field load, so `تحرير` frees null |
| Probe `p58_uninit_int` | **rc=0**, prints `0` (was an indeterminate scalar) |
| Probe `p56_uninit_str` / `p57_uninit_struct_drop` | **rc=0**, empty output; `store i8* null` at entry, `print_str(null)` prints nothing |
| Probe `p59_conditional_init` | **rc=0**, prints `7`; a conditional assignment inside `إذا` does not disturb the entry zero store |
| Probes `p61_uninit_array_len` / `p62_uninit_array_push` | `مصفوفة_طول(null)` → `0`, rc=0; `مصفوفة_أضف` on the null handle exits through the runtime's fail-closed path, rc=1, no memory touched |
| Full `p*` / `probe_*` sweep (213 programs, 20s per program) | 0 abnormal exits and 0 heap/access-violation crashes; the single timeout (`release_legal_probe`) compiles (`--stop-after ir` rc=0) and is a long-running program |

**Residuals.**

* This adopts the defined-default model (C#-like), not Rust's definite-
  initialisation rejection (E0381). A read of a never-written slot is defined
  but meaningless; a later definite-assignment analysis can reject it without
  changing the memory-safety guarantee this rule provides.
* An enum slot zero-initialised to tag 0 selects whichever arm tag 0 denotes;
  the bits are defined, the choice is arbitrary. The same holds for a struct
  whose invariant is not the all-zero state.
* A mutating call on a never-initialised container aborts at runtime (exit 3)
  instead of failing the compile; `مصفوفة_طول` is null-safe.
* The final `llc` step of the full `combined.sha` corpus still stops on a
  boolean-lowering type mismatch (`or i64 %18, %19` with `%19` an `i1`). The
  gate report is produced before codegen and both gate modes agree; the failing
  operands are a comparison result and a numeric local, not on the entry
  prologue, so this is independent of the zero-init change.
* The residuals of continuations 29-31 remain open (heap-boxing for aggregate
  array elements, borrowed-container strings, reference-to-array mutation,
  `مصفوفة<ح>` lifting, the `p44` raw-pointer return).

### 2026-11-01 continuation 33 — a projected field store is a transfer host

**Goal.** Close the ownership hole on `هدف.حقل = تعبير`. The early field-store
path in `lower_infix` (`src/ast_to_mir.rs:6637`) lowered the RHS through
`lower_consuming_expression`, built the clone/allocation into an anonymous
owning temporary, then stored it into the field — but never retired the
temporary's scope-exit drop, never released the field's previous value, and
left the NLL and gate machinery treating the temporary as a free-standing
local. Measured consequences: `ب.أ = س.أ` (array field from a sibling field)
crashed with `STATUS_HEAP_CORRUPTION` (0xc0000374) because the slot was
released with the descriptor the field now owned; `t4` (`ب.اسم =
عدد_الي_نص(5)`) was falsely Rejected with a missing-drop; `t1` raised
OGA-UAM-FALSE-MOVE after the new release shifted the store's statement index.

**Rule adopted.** A store into an owned field of a named aggregate is a
transfer into that aggregate, exactly like a binding: the aggregate's own drop
releases the field later, so the materialisation temporary must not be dropped
and the field's prior value must be released immediately before the store.

**Mechanics.**

1. `src/ast_to_mir.rs` (early field-store path, line ~6637): the RHS move-record
   start is captured before lowering; `consume_anonymous_owned_temp` retires the
   materialisation temporary when the RHS produced one; the field type decides
   `field_needs_drop`; when true a `Drop(field_place)` is emitted before the
   `Assign(field_place, …)`, and the matching Move record's statement index is
   shifted by one so the inserted release does not orphan it (this is the t1
   false-move fix). `moved_locals`/`definitely_moved_locals` are cleared for the
   base local.
2. `src/ast_to_mir.rs` (struct-literal field loop, line ~5162): each field value
   is lowered through `lower_consuming_expression`, its temporary is consumed
   into the constructed aggregate, and the `Rvalue::StructConstruct` operand is
   recorded. Codegen nulls a temp slot once its handle is stored into the
   literal, so the previously scheduled exit drops were dead stores; consuming
   them removed 40 redundant drop/release sites from `compiler/combined.sha`
   without changing the verdict.
3. `src/nll.rs`: `transfers_owned_value_into_binding` became
   `transfers_owned_value_into_destination` (line ~1459). It now recognises a
   `Rvalue::StructConstruct` that carries the local as a simple field operand,
   and an `Assign` whose destination is a projected `Field` of a named owning
   aggregate, in addition to a simple destination. Without this arm NLL
   re-inserted a last-use drop for the transfer temporary (OGA-DROP-MISSING-DROP
   on `s8`/`s8b`).
4. `src/ownership_gate.rs` (D4 aliasing sweep, line ~6181): the
   `aliased_into_destroyed` exemption accepts a field store when the owning
   base is destroyed, not only a simple destination. This removes the false
   missing-drop on `t4` while leaving non-field projections (e.g. `Deref`, a
   copy-in) out of scope.
5. The general assignment branch (`src/ast_to_mir.rs:~6829`) keeps consuming
   only for empty projections: copy-in projected stores (dereference, index)
   still own their temporary, so retiring it there would be wrong.

**Verification.**

| Check | Result |
| --- | --- |
| Gate on `compiler/combined.sha` | **Accept**, 7/7 Satisfied; 41 moves / 191 drop sites / 324 release-axis sites; 0 gaps / 0 violations / `dblfree_unanchored=0` |
| Same corpus, `SHAHIN_NO_MIR_OPT=1` | **Accept**; 41 moves / 197 drops / 334 sites; 0 gaps / 0 violations |
| `cargo test --lib` | **1942 passed / 0 failed / 7 ignored** |
| `ownership_field_store` (new) | 4 passed (s8 transfer, t1 array literal, t3 string overwrite, s14 struct-literal temps) |
| `c52_arrays` / `g9_array_parity_gates` / `ownership_deep_copy_authority` / `ownership_ffi_pointer` / `ownership_array_literal_transfer` | 11 / 8 / 9 / 66 / 2 passed |
| `codegen_decl_zero_init` / `codegen_entry_null_init` | 2 / 2 passed |
| Pre-existing red baselines | Unchanged: 31/1, 13/2, 17/1, 3/2, 0/4, 7/3 |
| Probes `s8`, `s8b` | **rc=0**, print `أ`; no heap corruption after `ب.أ = س.أ` |
| Probe `t4` (`ب.اسم = عدد_الي_نص(5)`) | **rc=0**, prints `5`; gate Accept (was a false Reject) |
| Probe `t1` (`ب.أ = [س, ص]`) | **rc=0**, prints `س`; no OGA-UAM-FALSE-MOVE |
| Probe `t3` (string field overwrite) | **rc=0**, prints `ج`; old string released once |
| Probe `s9` (string field move) | **rc=0**, prints `أ` |
| Probes `s14`, `s16` | **rc=0**; struct-literal temps carry no drops, and a projected parameter-field store does not free caller memory (emitter `is_param` guard at `src/mir_to_ir.rs:2167` covers projections) |

**Residuals.**

* Nested field stores (`خ.د.اسم = …`) still follow the general assignment
  branch: the early path matches one `Field` projection only. They are
  conservative (the temp keeps its drop and would double-release), so this is
  the next hole to close.
* The release-site reduction (231→191 / 237→197) is real codegen work removed,
  not a verdict change; golden LLVM/MIR fixtures are untouched because the
  literal-field temps were already nulled on transfer.
* The residuals of continuations 29-32 remain open (heap-boxing for aggregate
  array elements, borrowed-container strings, reference-to-array mutation,
  `مصفوفة<ح>` lifting, definite-assignment rejection, enum tag invariants, the
  `p44` raw-pointer return).

### 2026-11-01 continuation 34 — nested paths and reference bases are field-store hosts

**Goal.** Close the two holes continuation 33 left open in the same path:

1. Nested field stores (`خ.د.اسم = …`) never reached the early field-store
   branch: it matched `FieldAccess` only when the object was an `Identifier`.
   The generic assignment then lowered the LHS to a read-only copy and wrote
   the value into that dead temporary. Measured: `خ.د.اسم = "ج"` compiled with
   rc=0 and kept printing `أ` — a silent miscompile, not just an ownership gap.
2. A reference base (`متغير ر = &خ; ر.د.اسم = …`) was not resolvable either:
   `resolve_lvalue_place` required the object type to be `Struct`, and
   `emit_field_address` stopped after the FIRST field on a pointer-backed base,
   so even a partial fix would have stored into the intermediate struct slot.

**Mechanics.**

1. `src/ast_to_mir.rs`: the inline field-store body moved into
   `lower_projected_field_store` (line ~5424), used by both the direct branch
   and a new nested branch (line ~6731). The nested branch resolves the LHS
   through the recursive `resolve_lvalue_place` and requires a final `Field`
   projection.
2. Same file: `resolve_lvalue_place` unwraps `Ref`/`Pointer` in the object type
   before field lookup (line ~5404). No `Deref` projection is added: the
   emitter's pointer-backed address path loads the pointer from the base slot
   itself, which is the representation the rest of the pipeline already uses.
3. `src/mir_to_ir.rs`: `emit_field_address`'s pointer-backed branch now walks
   the WHOLE projection chain on the pointee (line ~3931) instead of returning
   after one field. This also fixes single-level pointer places that happened
   to work only because their field was the last one.
4. `src/mir.rs`: `commit_drop_schedule` records the destroyed type of a
   projected place, resolving `Field` projections through `struct_layouts`
   (which aliases a pointer/reference type to its pointee layout), falling back
   to the root type when the walk cannot close. Before this, a drop of
   `ر.د.اسم` carried the reference type, `need_drop` classified it `NoDrop`, and
   the gate raised OGA-DROP-CLASS-DISAGREE / DBLFREE-CLASS-DISAGREE →
   verdict Unavailable.
5. `src/ast_to_mir.rs`: `attach_struct_layouts`/`attach_pointer_params` now run
   BEFORE the `S*` commit for user functions and closures (line ~876 and
   ~909). The commit needs the layouts to resolve a projected destroyed type;
   attaching them afterwards left the table empty at commit time.
6. `tests/ownership_field_store.rs`: three new cells (nested string overwrite,
   nested array-field transfer, nested aggregate overwrite) plus one for the
   reference base; 8 cells total.

**Verification.**

| Check | Result |
| --- | --- |
| Gate on `compiler/combined.sha` | **Accept**, 7/7 Satisfied; 41 moves / 191 drop sites / 324 release-axis sites; 0 gaps / 0 violations / `dblfree_unanchored=0` |
| Same corpus, `SHAHIN_NO_MIR_OPT=1` | **Accept**; 41 moves / 197 drops / 334 sites; 0 gaps / 0 violations |
| `cargo test --lib` | **1942 passed / 0 failed / 7 ignored** |
| `ownership_field_store` (new) | 8 passed |
| `c52_arrays` / `g9_array_parity_gates` / `ownership_deep_copy_authority` / `ownership_ffi_pointer` / `ownership_array_literal_transfer` | 11 / 8 / 9 / 66 / 2 passed |
| `codegen_decl_zero_init` / `codegen_entry_null_init` | 2 / 2 passed |
| Pre-existing red baselines | Unchanged: 31/1, 13/2, 17/1, 3/2, 0/4 (re-measured; an earlier 1/3 reading was a parallel-run fluke), 7/3 |
| Probe `t5` (`خ.د.اسم = "ج"`) | **rc=0**, prints `ج` (was `أ`, silent loss) |
| Probe `t6` (two nested overwrites) / `t7` (nested aggregate) | **rc=0**, print `ج`; old string released once |
| Probe `t8` (`ب.د.أ = س.د.أ`) | **rc=0**, prints `أ`; clone transferred, old descriptor released, no heap corruption |
| Probe `t9` (`خ.د.اسم = عدد_الي_نص(5)`) | **rc=0**, prints `5` |
| Probe `t10` (nested store in a by-value struct parameter) | **rc=0**, prints `ج` |
| Probe `t11` (reference base `ر.د.اسم = "ب"`) | **rc=0**, prints `ج`; gate Accept; the pointee's old string is freed and the slot takes the new allocation |
| Probe `t12` (`خ.د.أ = ["س"]`) | **rc=0**, prints `س` |
| Continuation-33 probes (`s8`, `s8b`, `t1`, `t3`, `s9`, `s14`, `s16`) + `field_init_ptr_probe` | All **rc=0**, outputs unchanged (`أ/أ/س/ج/أ/مرحبا/ج`, empty) |

**Residuals.**

* An lvalue whose object chain is not a pure identifier/field chain (an index
  expression, a call result, a dereference written as `*p.field`) still falls
  through to the generic path. Index elements of aggregate type are rejected by
  the backend today, so those shapes are not reachable for owned fields; the
  dereference spelling is the next reachable shape to route.
* A reference-based store is judged by the same ownership rules as a by-value
  field store: the pointee's old allocation is released through the borrow and
  the new value becomes the pointee's. Aliasing with a live second borrow is
  caught by the borrow obligation, not by the field-store path.
* The residuals of continuations 29-33 remain open (heap-boxing for aggregate
  array elements, borrowed-container strings, reference-to-array mutation,
  `مصفوفة<ح>` lifting, definite-assignment rejection, enum tag invariants, the
  `p44` raw-pointer return).

### 2026-11-01 continuation 35 — the explicit dereference spelling is the same field-store host

**Goal.** Route the remaining reachable spelling from continuation 34's
residual list: a field store whose base is written as an explicit dereference,
`(*ر).اسم = …` and `(*ر).د.اسم = …`. The recursive resolver only understood an
identifier or a field chain as the object, so the LHS lowered to a read-only
copy and the store vanished into the temporary. Measured with statement
semicolons: `(*ر).اسم = "ج"` compiled rc=0 and kept printing `أ`.

**Mechanics.**

1. `src/ast_to_mir.rs`: `resolve_lvalue_place` (line ~5406) resolves a
   `PrefixExpression("*")` and a `DereferenceExpression` to the inner place.
   No extra `Deref` projection is added: the emitter's pointer-backed field
   address path already loads the pointer out of the reference/pointer local,
   so the inner place is the same storage. Both the direct and nested
   field-store branches then reuse `lower_projected_field_store`.

**Note on statement separation.** A line starting with `*` is genuinely
ambiguous: the parser reads `&س` newline `*ر = 9` as the product `&س * ر`.
The dereference spelling therefore requires an explicit `;` (or a following
token that cannot continue an expression) after the preceding statement — the
same rule as multiplication-continuation in Rust. This is grammar behaviour,
not an ownership rule, and the semicolon form is the one the tests pin.

**Verification.**

| Check | Result |
| --- | --- |
| Gate on `compiler/combined.sha` | **Accept**, 7/7 Satisfied; 41 moves / 191 drop sites / 324 release-axis sites; 0 gaps / 0 violations |
| Same corpus, `SHAHIN_NO_MIR_OPT=1` | **Accept**; 41 moves / 197 drops / 334 sites; 0 gaps / 0 violations |
| `cargo test --lib` | **1942 passed / 0 failed / 7 ignored** |
| `ownership_field_store` | **10 passed** (added `deref_spelled_field_store_reaches_the_pointee`, `deref_spelled_nested_field_store_reaches_the_pointee`) |
| `c52_arrays` / `g9_array_parity_gates` / `ownership_deep_copy_authority` / `ownership_ffi_pointer` / `ownership_array_literal_transfer` | 11 / 8 / 9 / 66 / 2 passed |
| `codegen_decl_zero_init` / `codegen_entry_null_init` | 2 / 2 passed |
| Pre-existing red baselines | Unchanged: 31/1, 13/2, 17/1, 3/2, `ownership_gate_e2e_halt` 0/4–1/3 (environment-sensitive), 7/3 |
| Probe `t16a` (`*ر = 9;` on a ref to an integer) | **rc=0**, prints `9` (existing whole-place deref path) |
| Probe `t16b` (`(*ر).اسم = "ج";`) | **rc=0**, prints `ج` (was `أ`, silent loss) |
| Probe `t17` (`(*ر).د.اسم = "ج";`) | **rc=0**, prints `ج` |
| Continuation-33/34 probes (`t5`–`t12`, `s8`, `s8b`, `t1`, `t3`, `s9`, `s14`, `s16`, `field_init_ptr_probe`) | All **rc=0**, outputs unchanged |

**Residuals.**

* A pointer-typed *intermediate* field (`(*س.ع).اسم` where `س.ع` is
  `مؤشر<كلس>`) still needs a load between field levels; `emit_field_address`'s
  non-pointer branch returns `None` there, so the backend fails closed
  (hard compile error) rather than miscompiling. Routing that shape is the
  next address-computation step.
* An index-based lvalue (`م[0].اسم = …`) remains on the generic path; aggregate
  array elements are still rejected by the backend, so no owned field is
  reachable through it today.
* The residuals of continuations 29-34 remain open (heap-boxing for aggregate
  array elements, borrowed-container strings, reference-to-array mutation,
  `مصفوفة<ح>` lifting, definite-assignment rejection, enum tag invariants, the
  `p44` raw-pointer return).

### 2026-11-01 continuation 36 — pointer-typed intermediate fields carry the address walk through

**Goal.** Route the shape left open by continuation 35: a field store whose
path crosses a POINTER-typed intermediate field, `(*س.ع).س = 7` where `س.ع` is
`مؤشر<نقطه>`. `resolve_lvalue_place` already produced the place `[Field(ع),
Field(س)]`, but `emit_field_address`'s normal projection loop assumed every
intermediate level was an inline struct, so the second GEP used the pointer
slot as if it were the pointee and the backend failed closed (hard compile
error) instead of emitting a wrong store.

**Mechanics.**

1. `src/mir_to_ir.rs`: the normal projection loop in `emit_field_address`
   (line ~3999) now auto-dereferences an intermediate level whose Shahin type
   is `Pointer`/`Ref`: it emits `load <ptr_ty>, <ptr_ty>* <field_slot>`
   (opaque `i64` slots get `load i64` + `inttoptr`) and continues the GEP on the
   pointee struct type. The load runs only when a further field follows —
   `position + 1 < projection_depth` — because at the last level the slot
   address IS the store target (`خ.ع = ب` must overwrite the pointer, not write
   through it). Repeated pointer levels are unwrapped in the same loop.
2. `tests/ownership_field_store.rs` (new test,
   `pointer_typed_intermediate_field_store_reaches_the_pointee`): gate Accept,
   zero release violations, the MIR store targets the two-level place, and the
   owner schedules no drop (a raw-pointer field is not owned).
3. Measured IR for `(*خ.ع).س = 7`: `getelementptr {ptr}` → `load {struct}*` →
   `getelementptr {struct}` → `store i64 7`, i.e. exactly the load between the
   field GEP and the pointee GEP.

**Verification.**

| Check | Result |
| --- | --- |
| Gate on `compiler/combined.sha` | **Accept**, 7/7 Satisfied; 41 moves / 191 drop sites / 324 release-axis sites; 0 gaps / 0 violations |
| Same corpus, `SHAHIN_NO_MIR_OPT=1` | **Accept**; 41 moves / 197 drops / 334 sites; 0 gaps / 0 violations |
| `cargo test --lib` | **1942 passed / 0 failed / 7 ignored** |
| `ownership_field_store` | **11 passed** (added the pointer-intermediate test) |
| `ownership_tests` / `ownership_move` / `ownership_borrow` / `ownership_ffi_pointer` / `ownership_nested_field_read` / `ownership_deep_copy_authority` / `ownership_array_literal_transfer` / `ownership_indexed_read_copy` / `ownership_builtin_return_move` / `ownership_stress_tests` | 8 / 3 / 5 / 66 / 2 / 9 / 2 / 2 / 1 / 18 passed |
| `c52_arrays` / `g9_array_parity_gates` / `codegen_decl_zero_init` / `codegen_entry_null_init` | 11 / 8 / 2 / 2 passed |
| Pre-existing red baselines | Unchanged: 31/1, 13/2, 17/1, 3/2, `ownership_gate_e2e_halt` 1/3 this run (known 0/4–1/3 environment-sensitive), 7/3 |
| Probe `t18` (`(*خ.ع).س = 7; (*خ.ع).ص = 8`) | **rc=0**, prints `7` then `8` (previously a hard backend error) |
| Probe `t18b` (pointer field under a nested struct base, `(*خ.د.ع).س = 3`) | **rc=0**, prints `3` |
| Probe `t18d` (last-level pointer field store `خ.ع = ب`) | **rc=0**, stores the pointer into the field slot (no accidental write-through), prints `9` |
| Probe `t18e` (owned string field behind a pointer field, zeroed pointee) | **rc=0**, prints `ب`; the old `أ` allocation is released exactly once |
| Continuation-33/34/35 probes (`t5`–`t17` and earlier) | All **rc=0**, outputs unchanged |

**Residuals.**

* A raw-pointer-backed store into an owned field assumes the pointee is
  initialised. Uninitialised heap is UB under `غير_آمن`: the compiler-generated
  pre-store `Drop` reads and frees garbage (measured `t18e` without zeroing:
  `STATUS_HEAP_CORRUPTION` 0xc0000374; zeroing the pointee first is sound).
  This is the same contract as Rust; whether the language should make `حجز`
  zero-initialise, or the gate should demand a whole-pointee initialisation
  before the first owned-field store, is an open policy decision.
* A `مؤشر<مؤشر<T>>` field is not expressible through the reference cast
  (`&x كـ_غير_آمن مؤشر<مؤشر<T>>` keeps the `&` layer and is rejected by the
  type checker), so the repeated-unwrap path is structural only until a
  spelling exists.
* An index-based lvalue (`م[0].اسم = …`) remains on the generic path; aggregate
  array elements are still rejected by the backend, so no owned field is
  reachable through it today.
* The residuals of continuations 29-35 remain open (heap-boxing for aggregate
  array elements, borrowed-container strings, reference-to-array mutation,
  `مصفوفة<ح>` lifting, definite-assignment rejection, enum tag invariants, the
  `p44` raw-pointer return).

### 2026-11-01 continuation 37 — aggregate array elements travel in heap boxes

**Goal.** Close the container-layout gap left open since continuation 29: the
array runtime stores exactly one pointer-sized word per element, so a by-value
aggregate (`هيكل` / `نوع` / `اختياري`) could not be stored at all. The backend
now stores an **`i8*` box** per aggregate element and gives every owning field
inside the box its own copy. Structs, payload-free enums, optionals of
cloneable payloads, and nested arrays of those shapes are now legal array
elements; a payload-carrying enum keeps the fail-closed hard error.

**Mechanics.**

1. `src/mir_to_ir.rs`: `array_element_needs_boxing` (line 2469) selects the
   representation; `emit_aggregate_box` (2483) allocates `sizeof(T)` via
   `shahin_malloc`, stores the aggregate, and deep-clones every owning field
   into the box (`emit_clone_owned_value_inner`); `emit_array_box_slot_release`
   (2520) destroys the replaced slot's fields and frees the box (NULL slot
   skipped — the runtime buffer is zero-initialised). The array teardown loop
   (`aboxd_*`, line ~2341) applies the same release to every box on `Drop`.
2. Stores: the literal/`م[0] = …` setter boxes the incoming value and releases
   the replaced box before the plain `shahin_array_set`; `مصفوفة_اضف` boxes
   into `shahin_array_push` (`src/mir_to_ir.rs` ~6619 and ~6767). A boxed
   element the backend cannot deep-copy sets `backend_error` (hard compile
   error, rc=1) — never a shallow copy.
3. Reads: `boxed_read_target` (line 6975) treats `shahin_array_get` as
   returning `i8*`, null-guards the slot (zero-initialised destination when
   absent), loads the aggregate out of the box, and deep-clones its owning
   fields into the destination. The array keeps its box. Nested arrays of
   aggregates clone the inner container through the boxed branch of
   `emit_array_deep_clone` (line 3942), giving the destination fresh boxes.
4. `FieldAccess` on a temporary whose static struct type is `Unknown` now
   derives the layout from the operand's TypeId (IR type, field IR type and
   field index), instead of defaulting to `{ i32 }`. Without this the boxed
   read mis-typed the aggregate and the field clone was skipped, producing
   `STATUS_HEAP_CORRUPTION` 0xc0000374 on a duplicate of an owned string field.
5. `src/semantic_arena.rs`: the Path-B authority now matches the carrier.
   `arena_type_deep_duplicable` (line 5829) accepts `Enum`/`Optional` exactly
   when the value owns no heap payload (`!arena_type_needs_null`), mirroring
   `MirToIr::type_deep_cloneable`; the new `arena_type_needs_null` (5852)
   mirrors `MirToIr::type_needs_null`, including builtin collections (a
   `قائمة`/`خريطة` owns a buffer even with plain element types). The indexed-
   read exemption in `maybe_record_move_fact_ast` now returns early for ANY
   deep-duplicable element (`نص`, struct, nested array, payload-free enum /
   optional) instead of a hard-coded `Str`/`Array` list — a boxed read is a
   duplicate, so no Bind move fact is recorded and the gate no longer reports
   a false-Copy on a legal program.
6. Tests: `tests/ownership_indexed_read_copy.rs` — the struct element read is
   now pinned as a duplicate (Accept, zero move records, binding dropped once)
   and a payload-enum read is pinned as a backend fail-closed error.
   `tests/ownership_deep_copy_authority.rs` — five new tests pin boxing on
   literal construction, push, overwrite-release, deep-cloned nested push, and
   the payload-enum push fail-closed.

**Verification.**

| Check | Result |
| --- | --- |
| Gate on `compiler/combined.sha` | **Accept**, 41 moves / 191 drop sites / 324 release-axis sites; 0 gaps / 0 violations |
| Same corpus, `SHAHIN_NO_MIR_OPT=1` | **Accept**; 41 moves / 197 drops / 334 sites; 0 gaps / 0 violations |
| `cargo test --lib` | **1942 passed / 0 failed / 7 ignored** |
| Ownership-axis targets (35 binaries incl. golden ownership, deep-copy authority, indexed-read copy, field store, arrays) | **323 passed / 0 failed** |
| `ownership_indexed_read_copy` | **3 passed** (struct duplicate + payload-enum fail-closed added) |
| `ownership_deep_copy_authority` | **14 passed** (5 boxing tests added) |
| Known red baselines | Unchanged: 31/1, 13/2, 17/1, 3/2, `ownership_gate_e2e_halt` 1/3 (environment-sensitive), `e2_c8` arena-path partial move |
| Probes `t19`, `t19b`, `t19c`, `t19d`, `t19j2`, `t19k2` | **rc=0** — `أ/ب`, `أ`, `أ/أ`, `ج/ب/د`, `2/أ/ب`, `2/3` |
| Probes `t19l`, `t19n`, `t19o`, `t19p` | **rc=0** — unit enum array prints `2`; enum read `ز`; struct read `أ`; plain enum `ز` |
| Probes `t19m`, `t19q`, `t19q2` (payload enum) | **rc=1** — hard backend error, Arabic fail-closed message; never a shallow copy |
| Full test suite | 3627 passed / 131 failed; every failure is a pre-existing non-ownership red (arena-path generics/typing/pattern suites). No ownership-axis test outside the known baselines fails. |

**Residuals.**

* A `نوع` / `اختياري` carrying an owned payload (`رسالة::نصي(نص)`) still has no
  deep-copy helper, so it cannot be a boxed array element; reads and pushes
  fail closed with a hard backend error. Lifting this needs an enum/optional
  deep-clone emitter (tag switch + per-variant field clone).
* An index-based lvalue store (`م[0].اسم = …`) is still outside the resolved
  lvalue path; the aggregate array now exists, so this is the next reachable
  shape.
* A boxed read into a temporary copies the whole aggregate out of the box
  (correct, but one aggregate copy plus field clones per `م[0].field` read).
* The residuals of continuations 29-36 remain open (borrowed-container
  strings, reference-to-array mutation, `مصفوفة<ح>` lifting, definite-
  assignment rejection, enum tag invariants, uninitialised raw memory policy,
  the `p44` raw-pointer return).

### 2026-11-02 continuation 38 — U3 is an Accept witness under the parameter-borrow contract

**Adjudication.** `tests/cli_1b_c2_record_sync.rs` was red because witness U3
(`دالة foo(س: نص) { متغير ص = س; اطبع(س) }`) was still filed as a genuine
use-after-move. It is not one under the ratified contract of continuation 20
(2026-11-01): a by-value parameter is CALLER memory, so binding it to a local
duplicates the owned value (`strdup`) and reading the parameter afterwards is
legal. The gate implements exactly that carve-out on both axes —
`ownership_gate.rs` skips parameter-rooted records in the R2 double-free state
machine and in the use-after-move scan — and the backend duplicates at every
owning destination. The witness predates that contract; the checker is not
defective and no ownership semantics were changed here.

**Change (test only).**

| File | Change |
|---|---|
| `tests/cli_1b_c2_record_sync.rs` | The coupling test now covers the three owned-local witnesses (U2, C2, E1) and still requires `OGA-UAM=Failed`, `OGA-MOVE=Satisfied`, `false_move=0`, no `FALSE-MOVE`. New `c2_byval_parameter_move_is_a_borrow`: U3 must Accept with `OGA-UAM=Satisfied`, `OGA-MOVE=Satisfied`, `false_move=0`, and no `OGA-UAM-USE`/`FALSE-MOVE`, so a future change cannot silently reclassify a borrow as a consumption. |

**Evidence.**

| Check | Result |
|---|---|
| `cargo test --test cli_1b_c2_record_sync` | **4 passed / 0 failed** |
| U3 `--dump-gate-report` | `verdict=Accept`; `OGA-UAM ... status=Satisfied`; `OGA-MOVE ... status=Satisfied`; `false_move=0` |

### 2026-11-02 continuation 39 — one Copy/Move authority, arguments are reads, and the spec contradiction is adjudicated

**Goal.** Three defects shared one root: several passes decided ownership facts
independently, so a program could be rejected by one authority for a transfer no
other authority ever performed. This continuation closes that class and records
the contract decision it forced.

**WP-L1a — a function body is its own ownership namespace.** `LocalId`s were
keyed by variable name in a program-wide map, so a callee's parameter or local
collided with the caller's same-named binding: false `E30003` in the callee, and
a false Accept when a callee re-declared a name the caller had already moved. A
name declared inside a body now binds a fresh `LocalId`; outward resolution is
unchanged, so a closure capture and a reference to an enclosing binding keep
their identity.

**WP-L1a.2 — a by-value call argument is a READ (the residual half).** After
WP-L1a, `p_param` still reported `E30003`, and log ordering proved the read was
the *caller's*, not the callee's: the shipping front end recorded a caller-side
move for every non-Copy argument, while the canonical carrier
(`SemanticArena::materialize_move_facts_ast`) has **no Call host** — only
assignment, struct-literal field and return (`src/semantic_arena.rs:5170`,
`:5621-5627`) — and `ast_to_mir::lower_consuming_expression` flips an operand to
`Move` only where a fact exists (`src/ast_to_mir.rs:2690`). Two authorities
described one transfer differently, so the recorded move invalidated a variable
whose memory was never consumed. The `ParamOwnership::Move | Copy` arms are now
no-ops at the call site (`src/semantic/mod.rs:~6943`).

**WP-L1 — one Copy/Move predicate.** The front end answered "is this Copy?" from
four places: `is_copy_for_move_inner` (hand-rolled Struct/Optional/Enum arms),
`OwnershipSystem::copy_types` (a hardcoded name table), and two `is_primitive()`
guards that marked declaration initializers and parameters no-drop.
`is_primitive()` counts `نص` as primitive, so a heap string was registered as
needing no drop while spec §3.3 calls it Move. `is_copy_for_move` now delegates
to `is_copy_field_inner`, which matches
`SemanticArena::type_properties_for_kind` (ADR-OWNERSHIP-COPY-AUTHORITY-01,
Option C) exactly, and both `mark_no_drop` guards use that same predicate
(`src/semantic/mod.rs:~4880`, `~5309`). The hand-rolled arms were deleted.

**Adjudication (class C3) — the frozen contract contradicted the ratified
parameter model.** `spec/04_ownership.md` §4.1/§4.2 moved values "when assigned
**or passed as arguments**" / "Moved into function unless parameter is a
reference", and `tests/golden/ownership/error_function_transfer.sha` pinned that
wording (it went red under WP-L1a.2 — the test did its job). The wording cannot
hold under the calling convention, which hands the callee a copy of the caller's
representation: for an aggregate containing a `نص`, a copy of the pointer into
the caller's allocation. A callee that owned that argument would free caller
memory (`0xc0000005` / `0xc0000374`, continuations 18-19). Continuation 20
ratified the opposite rule and the carrier, the gate and the backend all
implement it. Decision: **a by-value argument is a read of caller memory.**
Spec §9.2 was followed — ADR `ADR-OWNERSHIP-ARGUMENT-TRANSFER-01.md`, class C3,
contract amended (§4.1, §4.2, new §12; `04_ownership_freeze.md` amendment 1.1),
LS version 1.0.0 → 1.1.0, regression tests added. The duplicate frozen document
was left in place (removing a reference file needs owner approval) but now
declares `04_ownership.md` the governing authority. **Every cited spec line
coordinate was preserved** — the amendments are appended, because other
contracts reference `04_ownership.md:28,335` and `04_ownership_freeze.md:53-57`.

**Changes.**

| File | Change |
|---|---|
| `src/semantic/mod.rs` | WP-L1a namespace binding; call-site `Move`/`Copy` arms are no-ops; `is_copy_for_move` delegates to `is_copy_field_inner`; both `mark_no_drop` guards use the unified predicate; `is_copy_for_move_inner` deleted. |
| `spec/04_ownership.md` | §4.1/§4.2 argument row corrected, new §12 amendment, header LS-1.1.0. |
| `spec/04_ownership_freeze.md` | §1.1 corrected in place, authority note, appended AMENDMENT 1.1 (line coordinates preserved). |
| `docs/compiler/decisions/ADR-OWNERSHIP-ARGUMENT-TRANSFER-01.md` | New ADR: evidence, options A/B/C, decision, invariant check, verification, follow-ups. |
| `tests/golden/ownership/error_function_transfer.sha` | Re-recorded: the call is a read **and** a later real assignment move is still `E30003` (expected code unchanged). |
| `tests/golden/ownership/argument_read_is_legal.sha` | New `ok` golden for the positive half. |
| `tests/ownsec_function_namespace.rs` | WP-L1a.2 cells: a struct/array argument does not move the caller local; a call does not suppress a real assignment move. |
| `tests/ownsec_copy_move_authority.rs` | New: the unified predicate per type shape, front-end/carrier agreement, drop-registration cells. |

**Evidence.**

| Category | Check | Result |
|---|---|---|
| Build | `cargo build`, `cargo check --lib` | clean — 109 pre-existing warnings, 0 errors |
| Unit | `cargo test --lib` | **1942 passed / 0 failed / 7 ignored** (unchanged) |
| Gate | `compiler/combined.sha --stop-after mir --dump-gate-report` | **`verdict=Accept`**; `moves_classified=41`, `uam_checked=41`, `false_move=0`, `false_copy=0`, `oga07=0`, `drop_sites_checked=191` `drop_gap=0` `drop_violation=0`, `dblfree_sites_checked=324` `dblfree_gap=0` `dblfree_violation=0` `dblfree_unanchored=0` — every counter unchanged; also **Accept** with `SHAHIN_NO_MIR_OPT=1` |
| Gate | post-WP-L1 log vs post-WP-L1a.2 log | **byte-identical** — the unified predicate changed no verdict and no count on the corpus |
| Runtime | `l1_str_param`, `p_param`, `p_struct_param`, `gA_arg_read`, `callee_binds_param_then_caller_uses` | Accept and run; the caller reads its own value after the call |
| Runtime | `l1_str_move` versus `l1_str_reassign`, `l1_str_merge_rebind`, `l1_str_loop_readonly`, `l1_str_field_copy`, `l1_str_elem_read`, `l1_num_loop` | `E30003` at the caller's read of a moved `نص` / the seven guards all Accept |
| Soundness | `callee_frees_param`, `callee_frees_param_field` | still **`[OWNERSHIP GATE] REJECT`** — `DBLFREE-RELEASE-U1` + `DBLFREE-RELEASE-R1` |
| Test | `cargo test --test test_golden_ownership` | **12 passed / 0 failed** (10/1 at the mid-session measurement, before the golden was re-recorded) |
| Test | `cargo test --test ownsec_function_namespace` | **7 passed / 0 failed** |
| Test | ownership axis, 63 targets | **row withdrawn — see continuation 40.** Measured from one combined `cargo test` log; cargo interleaves the `test result:` lines of parallel test binaries, so the attribution was wrong. Re-measured per target in isolation, WP-L1 had left **5 red targets / 8 cells** (see continuation 40 §1). |

**New findings opened here (not defects introduced).**

1. **WP-D1** — `l1_str_loop` (a `نص` moved inside a loop body) is caught only by
   the MIR/NLL pass and reported as
   `[errorE40001] Use of moved value: local 0 at Location { block: 2, statement: 1 }
   was moved at Location { block: 2, statement: 1 }` — English, no source span
   (`:0:0`), MIR internals leaked, and a *second code* for a condition the front
   end already owns (`E30003`). The front end does not model a loop-carried move
   at all.
2. **WP-L2** — spec §4.3 partial moves: `متغير ب = ع.اسم` for a `نص` field leaves
   `ع.اسم` readable (`l1_str_field_copy` Accepts) while the carrier records the
   `StructField` transfer host. §4.3 and INV-MOVE-01 stay authoritative; the front
   end is the outlier.
3. **Suite flakiness is real and measured.** Targets and probes share fixed
   scratch paths in the working directory (`output.exe.ll`, gate fixture files), so
   concurrent runs corrupt each other: `ownership_gate_e2e_halt` reported
   1 passed / 3 failed inside a parallel run and 0 passed / 4 failed alone, and a
   probe failed with an `llc` error over another run's IR. Every per-target number
   in this entry was re-measured in isolation.
4. **`ownership_gate_e2e_halt` (4 red) is a driver gap, not a test bug.** It
   asserts `stdout.contains("ACCEPT")`, but the driver prints only the REJECT and
   UNAVAILABLE verdicts, and to **stderr** (`src/main.rs:1665`, `:1672`, `:2247`,
   `:2266`). An accepted program emits no verdict line at all — silent acceptance,
   which the charter forbids. The fix belongs in the driver's verdict channel.

**Residuals.** Everything from continuations 29-38 stays open, plus: the 34 red
targets of the 2026-11-02 baseline (triaged as pre-existing — none caused by this
continuation), the `tests/e10_collection_contracts.rs` compile blocker that stops
`cargo test --tests`, the element-overwrite leak at `src/mir_to_ir.rs:6821-6838`
(the `_ =>` arm duplicates a replacement value but never releases the slot it
overwrote), and the legacy/arena path divergence.

---

## Continuation 40 — 2026-11-02: WP-L1 closed. The false-reject family the unified predicate exposed, the host rule, and the gate-instrument channel

### 40.1 What continuation 39 actually left broken

Continuation 39's line "ownership axis, 63 targets — 0 regressions" was measured
from a single combined `cargo test` log. Cargo runs test binaries in parallel and
their `Running …` / `test result:` lines interleave, so target attribution in that
log was wrong. Re-measured one target at a time, WP-L1 had introduced **five red
targets / eight cells**. All five were the same defect class: the front end claimed
a transfer where the canonical carrier (`materialize_move_facts_ast`) claims none.

| Target | Cells red | Program shape | Front end said | Carrier said |
|---|---|---|---|---|
| `ownership_ffi_pointer` | 1 | `أ[1] = ب` then `اطبع(ب)` (`نص`) | `E30003` use-after-move on `ب` | no fact — LHS is neither a bound identifier nor a field |
| `ownership_indexed_read_copy` | 1 | element store, same shape | `E30003` | no fact |
| `p0b_index_lvalue` | 1 | `م[0].اسم = س` then `اطبع(س)` | reject (correct), but the gate's English instrument line never printed | fact recorded — LHS **is** a field store |
| `cli_1b_c2_record_sync` | 1 | U2/C2/E1 witnesses | reject at the front end; `[GATE-REPORT]` absent | reject at the gate too |
| `ownership_adversarial` | 3 | R1/R4 use-after-move, R5 double move | reject with `E30003`; gate strings / `E40001` absent | same verdict, earlier instrument |

Plus a directly-measured false reject that no target had pinned:

```
دالة foo(س: نص) { متغير ص = س; اطبع_نص(س); }     →  errorE30003  (wrong)
```

That is continuation 20's ratified rule broken at the shipping front end — "**a
'move' rooted in a parameter is a borrow, not a consumption**" — enforced in the
gate (R2 state machine, UAM scan) and in the backend, but not where a `متغير`
declaration records a transfer. `ADR-OWNERSHIP-ARGUMENT-TRANSFER-01` §4 rules 2-3
say the destination fed from a parameter gets its own duplicate and the parameter
is never consumed.

### 40.2 Changes

| File | Change |
|---|---|
| `src/semantic/mod.rs` | New state `byval_param_local_ids: HashSet<LocalId>`, registered where a function's parameters enter the ownership namespace (`analyze_function_statement`). New query `is_byval_param(name)` resolves by `local_id_for` (never creates a `LocalId`). Declaration-initializer path (`analyze_var_statement`) skips the transfer for a parameter source. Assignment path skips the transfer for a parameter source **and** for a destination that is not a carrier host. |
| `src/main.rs` | The semantic-error halt honours `--force` (it already did for MIR/NLL errors at `:1934`); the "الكود سليم دلالياً" success line is now inside the `else`, so a halted build can never print it. Exit code stays 1. |
| `tests/ownership_adversarial.rs` | `run_cell_forced` / `run_cell_with`; `assert_reject_cell` now checks the default path never Accepts **and** the forced path rejects via `OGA-UAM`; `assert_early_reject_cell` takes the expected diagnostic code explicitly (`errorE30003` for the double move, `errorE40001` for the loop-carried move). |
| `tests/cli_1b_c2_record_sync.rs` | `run_forced` for the three genuine-UAM witnesses, plus a default-path "never Accepts" assertion per witness. |
| `tests/p0b_index_lvalue.rs` | `element_field_store_consumes_the_source_binding` asserts the canonical `[errorE30003]` instead of the gate's English phrase. |
| `tests/ownsec_copy_move_authority.rs` | Three cells had non-compiling Shahin source (`ك` is a keyword; MIR names are mangled); fixed. |

**The host rule, with its source.** The carrier records an `=` transfer only when
the destination is a bound identifier or a struct field
(`src/semantic_arena.rs:5583-5596`), and `أ[1] = ب` lowers to `shahin_array_set`,
which duplicates into the slot (`tests/ownership_ffi_pointer.rs:2012-2016`). So an
element store — and a store through a pointer, which the carrier also skips — is a
read of the source plus a duplicate into an owning destination, not a consumption.
The front end now asks the same question the carrier asks. The Copy/Move branch
that runs `can_use_variable` for Copy-typed sources is unchanged, so no read-state
check was lost.

**Why the `--force` change is not a weakening.** With the front end rejecting
straight-line moves, a CLI witness of the gate could no longer reach the gate at
all — the instrument became unreachable rather than the program becoming legal.
`--force` is the existing owner-level continue switch; the default path still
stops at the semantic error and still exits 1. The adversarial suite now runs
**both** paths per reject cell, so it grades front-end rejection and gate
rejection instead of only one.

### 40.3 Evidence (every line measured with no other cargo job running)

| Category | Check | Result |
|---|---|---|
| Build | `cargo build --lib`, `cargo build --bin shahin` | clean, 109 pre-existing warnings, 0 errors |
| Unit | `cargo test --lib` | **1942 passed / 0 failed / 7 ignored** (unchanged) |
| Test | `ownership_ffi_pointer` | **66 / 0** (was 65 / 1) |
| Test | `ownership_indexed_read_copy` | **3 / 0** (was 2 / 1) |
| Test | `p0b_index_lvalue` | **8 / 0** (was 7 / 1) |
| Test | `cli_1b_c2_record_sync` | **4 / 0** (was 3 / 1) |
| Test | `ownership_adversarial` | **8 / 0** (was 5 / 3) |
| Test | `ownsec_copy_move_authority` | **12 / 0** (first run of the battery; includes the two cells that pin `a_by_value_call_argument_lowers_to_no_move_operand` and `a_by_value_parameter_is_never_dropped_by_the_callee`) |
| Runtime | `p3/u3_param_bind` — `دالة foo(س: نص) { متغير ص = س; اطبع_نص(س); }` | Accept, `errorE30003` gone |
| Runtime | `p3/param_assign_chain` — `متغير ب = "ن"; ب = س; اطبع_نص(س)` | Accept |
| Runtime | `p3/element_store_keeps_source` — `أ[1] = ب; اطبع(ب); اطبع(أ[1])` | **`verdict=Accept`**, `false_move=0`, `dblfree_violation=0` |
| Runtime | `p3/real_move_still_rejected` — `متغير ب = أ; اطبع_نص(أ)` | **`[errorE30003]`** with the Arabic message and a real span |
| Runtime | `p3/element_field_store` — `م[0].اسم = س; اطبع(س)` | **`[errorE30003]`** (field store stays a transfer host) |
| Runtime | `p3/u2_witness` with `--dump-gate-report --force` | **`verdict=Reject`**, `OGA-UAM status=Failed`, `uam_checked=1`, `false_move=0`, exit code 1 |
| Suite | full isolated per-target run, 182 targets | see 40.5 |

### 40.4 New findings opened here

1. **WP-L1b — the front end still re-implements the carrier's *source* rules.**
   The recording door declines a transfer for a `&x` source, for an indexed read
   whose element is deep-duplicable, and for an array-typed field read
   (`src/semantic_arena.rs:5686-5724`). The front end reaches the same answers
   today only because it records transfers for *bare identifiers* — a shape those
   rules mostly exclude anyway. One query, one authority, is still not a fact: it
   needs a shared predicate both paths call, not two shape tests that agree by
   accident.
2. **Method bodies never register their parameters with the ownership system**
   (`src/semantic/mod.rs:4661-4670` defines them in the lexical scope only), so a
   method parameter has no `LocalId` declaration and no namespace entry — the new
   parameter carve-out cannot see it, and the closure-parameter path declares
   every closure parameter as `عدد` regardless of its real type
   (`src/semantic/mod.rs:~7722`). Both need their own cells before any claim about
   parameters is complete.
3. **`--force` now lowers programs that the front end rejected.** Consistent with
   what it already did to MIR/NLL errors, and the exit code stays non-zero, but it
   can reach codegen with semantic errors on the record. If the owner wants
   `--force` to be an *instrument-only* escape (gate report, no binary), that is a
   separate decision and a small change at the same site.
4. **WP-L1c — the declaration path swallows a failed transfer.** The assignment
   path reports `move_variable`'s error (`OWN_CANNOT_MOVE`, e.g. moving a borrowed
   variable), while the `متغير` initializer path calls it with `let _ =`
   (`src/semantic/mod.rs:4833`) and discards the reason. Same condition, two
   behaviours — and the silent one is the more common shape. Fixing it can turn
   previously-accepted programs red, so it needs its own measured pass rather than
   a change in the middle of this one's evidence.
5. **A parameter name and a local name collide on one `LocalId`.** `bind_local_id`
   returns the existing binding in the same function namespace, so
   `دالة foo(س: نص) { متغير س = … }` reuses the parameter's `LocalId` and the new
   local would inherit the parameter carve-out. The redeclaration is already
   rejected as `AlreadyDefined`, so nothing is accepted today; the carve-out needs
   a cell pinned to that shape before any redeclaration rule changes.

### 40.5 Full isolated suite

Every target run alone, one cargo job at a time (`tests/*.rs` minus
`e10_collection_contracts`, 182 targets):

| Measurement | Result |
|---|---|
| Totals | **1721 passed / 96 failed** over 181 completed targets |
| Red targets | 33 (the same families as the recorded baseline) |
| `quality_million_fuzz` | **interrupted** at ~20 min (fuzz harness, not an ownership gate); needs a bounded re-run |
| `certification_tests` | **name artifact** — the target is `certification` (see the build-env note); not a failure |
| **Cell-level delta vs the baseline log** | current failing cells **94**, baseline failing cells **94**, and the two sets are **identical** — `comm` reports no new cell and no fixed cell |

The cell-level comparison is the one that can be trusted from a combined baseline
log: cargo interleaves `test result:` lines, but a cell name appears on exactly one
`test <name> ... FAILED` line, so it stays attributable. Result: this continuation
introduced **zero new failing cells** and closed **zero baseline cells** — which
is the expected shape of a correction whose only new coverage is the five cells it
made green again plus the new batteries listed in 40.3.

**Red families, unchanged from the baseline:** `e15`-`e19` / `e1_*` /
`e3_g2`-`e3_g6` / `e3_type_*` (generics, inference, patterns), `mfc_a1`-`a4`,
`g6`/`g8` pattern gates, `ownership_edge_cases` (all-Copy struct policy),
`ownership_gate_e2e_halt` ×4 (driver verdict channel), `ownership_gate_identity_real_*`
(span.file), `ownership_r3b`, `ownership_r4_gates` ×2, `ownership_signature_key_cells`
×2 (`E30010` contract), `sh_ownsec_01_adversarial` ×2 (`ownsec_10` = the loop-carried
move the front end cannot see — WP-D1; `ownsec_19` = a cell whose source predates
the `اسم: نوع` field syntax, so it fails at parse time),
`e2_references_nll` (the documented B2 Arena projected-move guard residual), `test_arena_e2e` ×2, `quality_stress_projects`,
`sh_audit_e4_control_flow`, `dx2_lsp_gates`, `golden_test`.


---

## Continuation 41 — 2026-11-02: WP-D1 closed. One condition, one code, one wording, an honest span

### 41.1 What WP-D1 was

"Use after move" was reported through **four** independent channels, with two
error codes, four wordings, one fabricated span and two leaks of MIR internals:

| # | Channel | Code | Wording | Span |
|---|---|---|---|---|
| 1 | Front end (`src/semantic/mod.rs:5677-5684`) | `E30003` | Arabic, named place | none (honest) |
| 2 | `nll::validate_moves` whole-local fixpoint (`src/nll.rs:1112`, adapter `:1256`) | `E40001` (via `emit_diagnostic`) | `Use of moved value: local 3 at Location { block: 0, statement: 2 } was moved at …` | none |
| 3 | Polonius `UseAfterMove` (`src/polonius.rs:911`, `:1050`), surfaced twice — through `nll::validate_nll_with_db` as strings and through `borrow_check::run_polonius_analysis` | `E40001` twice | `استخدام بعد نقل: 'local_0' … في Location { … }` | none in the string channel; the borrow-check copy got the renderer's `file:0:0` caret |
| 4 | Lowering field access (`src/ast_to_mir.rs:5761`) | `E40001` with `Span::new(0,0)` | `Use of moved value: local 2 at field access 'اسم'` | **fabricated** `0:0` |

The two codes are the visible defect; the deeper one is that a reader of the
diagnostic cannot tell which *place* was moved (only `local_2`) and the
`Location { block: …, statement: … }` dump is a Rust `Debug` rendering of a MIR
coordinate, not a user-facing position.

### 41.2 Changes

| File | Change |
|---|---|
| `src/nll.rs` | New typed detector `MoveViolation { local, name, context, used_at, moved_at }` with `MoveUseContext::{Assignment, CallArgument, TailCallArgument}` and `message_ar()`. `validate_move_violations` merges the whole-local fixpoint (`dataflow_move_violations`, unchanged algorithm) with the Polonius projection-aware move state (`UseAfterMove` only), deduplicated by `(place, second-use site)` and sorted deterministically. Names resolve from `mir.locals[..].name`; an unnamed temporary is reported as such, never invented. `moved_at` is `Option`: the Polonius state records only the second use, and a self-referential site is worded as a loop-carried move instead of printing "moved at the same place". `validate_moves` is now only the `Vec<String>` adapter. |
| `src/nll.rs` (`validate_nll_with_db`) | Polonius `UseAfterMove` is filtered out of the generic string channel — that channel never carries this condition again. |
| `src/borrow_check.rs` | `run_polonius_analysis` skips `UseAfterMove`; the condition has one reporting channel. |
| `src/ast_to_mir.rs` | `emit_move_violation` emits `E30003` with **no** span and a note stating the position is a MIR position (MIR carries no source spans). The lowering-site field-access check (`emit_use_after_move_during_lowering`) now emits `E30003` too, in Arabic, with the place's source name and no fabricated `0:0`. |
| `src/main.rs` | The arena probe takes `nll::validate_moves` explicitly, since `validate_nll` no longer carries the condition. |
| `tests/ownership_adversarial.rs` | R6 (loop-carried move) now pins `errorE30003`, the same code as the straight-line cells. |
| `tests/cli_partial_move_verdict_cells.rs` | Cell (i) (whole read after a field move) now pins `[errorE30003]`; the rejection itself is unchanged. |

### 41.3 Evidence

Probes (default path, `.temp/lead/p2/`):

* `wp_d1_loop_move.wtd` — loop-carried move. Plain run: one
  `[errorE30003] خطأ ملكية: استخدام متغير منقول (Moved Value) 'س' — استُخدم في
  تعليمة إسناد في الكتلة 2/التعليمة 1، وهو الموضع نفسه الذي نُقل فيه في تكرار سابق
  من الحلقة`, no `-->` line, exit 1. With `--force`: the same single diagnostic,
  `[GATE-REPORT] verdict=Reject`, `OGA-UAM … status=Failed` and the witness line.
  No `E40001` anywhere.
* `wp_d1_whole_after_field.wtd` — move `ن.حقل`, then read the whole `ن`. Plain
  run: exactly one `[errorE30003] … 'ن' … بعد نقله سابقًا` (the Polonius channel;
  the whole-local map cannot see a projected move — pre-existing and documented
  in F-PMF3). With `--force`: gate `Reject`. The gate's `OGA-UAM` is
  `Satisfied` here because it grades emitted `Move` end-points, not reads — the
  read-after-partial-move case is not in its model (recorded under WP-L2).

Gates and counters:

* `cargo test --lib`: **1942 passed / 0 failed / 7 ignored** (unchanged count).
* Corpus gate `compiler/combined.sha --stop-after mir --dump-gate-report`:
  **Accept**, `moves_classified=41 uam_checked=41 false_move=0 false_copy=0
  drop_sites_checked=191 dblfree_sites_checked=324`, 0 gaps, 0 violations, and
  zero diagnostics. With `SHAHIN_NO_MIR_OPT=1`: **Accept**, 41 moves / 197 drops
  / 334 sites — both identical to continuation 40.
* Focused targets (isolated): `ownership_adversarial` 8/0,
  `cli_partial_move_verdict_cells` 3/0, `cli_1b_f_move2_drop_insertion` 3/0,
  `test_ownership_regression` 9/0/7, `cli_ownership_loop_cells` 5/0,
  `d1_unused_borrow_lifetime` 2/0, `test_golden_ownership` 12/0,
  `ownsec_copy_move_authority` 13/0, `ownership_ffi_pointer` 66/0,
  `ownership_indexed_read_copy` 3/0, `p0b_index_lvalue` 8/0,
  `cli_1b_c2_record_sync` 4/0, `cli_1b_f_move2_drop_insertion` 3/0.
* Full isolated suite (`.temp/lead/run_suite_41.sh`, one target per process,
  `timeout 900` each): **181 targets run, 35 target-level failures, 96 failing
  cells**. Compared cell-by-cell with `.temp/lead/baseline_cells_from_log.txt`
  (the unique `test … FAILED` set of the 2026-11-02 baseline log):
  **current ⊄ baseline = ∅, baseline ⊄ current = ∅** — the failing set is
  exactly the baseline set, so WP-D1 introduced no regression and closed no
  unrelated cell. `certification` (declared in `Cargo.toml` as target
  `certification` for `tests/certification_tests.rs`) passes 5/0; the first
  suite pass reported it as `NO RESULT` only because the runner used the file
  stem. `e10_collection_contracts` does not compile and `quality_million_fuzz`
  is unbounded; both stay outside the suite (the latter annotated as such).
  Note: `baseline_red_cells.txt` lists 94 cells but the baseline log contains
  96 unique failures — the missing two are
  `real_structure_mapping_tests::test_program_id_has_file_from_real_program`
  and `real_structure_tests::test_program_id_from_real_program`, which fail in
  the baseline log as well and are counted in the 96 above.

### 41.4 Residuals this pass opened or sharpened (live queue)

1. **WP-D1b — every other MIR diagnostic still fabricates `Span(0,0)`.** The
   UAM channel is honest now; `emit_diagnostic` (`src/ast_to_mir.rs:487`) still
   stamps `0:0` on every MIR invariant message, and the non-UAM Polonius kinds
   (`MoveWhileBorrowed`, `UseAfterDrop`, `BorrowConflict`) still carry
   `Location { … }` `Debug` dumps and `local_N` fallback names through
   `E40001`. Same class, different conditions.
2. **Double Polonius pass.** `validate_nll` and `validate_move_violations` each
   build a `FactDatabase` and run the engine. One pass can serve both channels
   once a combined API is defined (correctness first; the duplication is
   deterministic, not a behaviour risk).
3. **Gate UAM grades end-points only.** A read after a partial move is caught by
   the front end/MIR (`E30003`) but the gate's `OGA-UAM` stays `Satisfied`
   (`wp_d1_whole_after_field`, forced path). This is part of WP-L2's scope.
4. **`--force` repeats a straight-line move.** With `--force`, a use-after-move
   the front end already reported is reported again by the MIR detector (same
   code, same wording family, two diagnostics). The default path reports it
   once. Removing the echo needs the front end's findings to reach lowering;
   recorded, not silently suppressed (suppressing MIR UAM wholesale would drop
   the loop-carried evidence the front end cannot see).

---

## Continuation 42 — 2026-11-02: WP-D1b closed. No fabricated MIR span, no `Debug` dump, one report per condition

### 42.1 What WP-D1b was

WP-D1 made the use-after-move channel honest. Every *other* MIR diagnostic still
carried the defects WP-D1 removed from that one condition:

| # | Site | Defect |
|---|---|---|
| 1 | `ast_to_mir::emit_diagnostic` (15 call sites) and `emit_fatal_diagnostic` | every MIR invariant message stamped a fabricated `Span(0,0)`, so the renderer drew a caret at byte 0 of the source |
| 2 | `polonius.rs` `MoveWhileBorrowed`, `UseAfterDrop`, `BorrowConflict`, `DanglingReference` messages | Rust `Debug` dumps of `Location { block: …, statement: … }` and `BorrowKind`, plus fabricated `local_N` fallback names |
| 3 | `nll.rs` NLL-specific messages (8 sites) | `at {:?}` location dumps, raw `LocalId {}` and bare local ids |
| 4 | `nll::validate_nll` + `borrow_check::run_polonius_analysis` | each non-UAM Polonius condition was reported twice (observed: one move-while-borrowed produced two identical `E40001` diagnostics, one with suggestions and one without) |

### 42.2 Changes

| File | Change |
|---|---|
| `src/mir.rs` | `Location::describe_ar()` renders `الكتلة B/التعليمة S` (and names an orphaned location), never `Debug`. `local_subject_ar(name, id)` is the single wording for a place: `'name'` when recorded, else `قيمة مؤقتة للمترجم (#N)` — no fabricated identifier. |
| `src/ast_to_mir.rs` | `emit_diagnostic` and `emit_fatal_diagnostic` no longer attach a span; each carries the note "هذا التشخيص ناتج عن تحقق على MIR، وMIR لا يحمل مواضع مصدرية." The borrow-check error loop (function and closure) skips a message whose base wording (before the NLL `اقتراحات:` suffix) was already reported by the NLL channel. |
| `src/polonius.rs` | All seven diagnostic message sites use `describe_ar`, `borrow_kind_ar` (Arabic instead of `BorrowKind` `Debug`) and `local_subject_ar`. |
| `src/nll.rs` | Eight NLL message sites use `describe_ar`/`local_subject_ar`; borrow-conflict, drop-while-borrowed, use-after-drop and dangling-reference messages no longer contain `Location { … }`, `LocalId` or bare numeric locals. |
| `src/borrow_check.rs` | The returned-reference message and the five arena-conflict messages use `describe_ar`; no `at {:?}` remains in a user-facing message. |
| `src/main.rs` | `[ARENA BORROW CONFLICT]` prints `describe_ar()` instead of `{:?}`. |

`borrow_check` deliberately still runs the Polonius engine: it is a public API
with direct tests that assert it detects borrow conflicts. The duplicate is
removed at the one place where both channels meet (lowering), by exact base
wording — not by suppressing a whole condition.

### 42.3 Evidence

* `cargo build --lib --bins`: green (pre-existing unused-import warnings only).
* `cargo test --lib`: **1942 passed / 0 failed / 7 ignored** (unchanged).
* Probe `wp_d1b_move_while_borrowed.wtd` (plain path): exit 1, exactly **one**
  `[errorE40001] نقل أثناء استعارة: … في الكتلة 0/التعليمة 5`, zero
  `Location {`, zero `local_N`, zero `-->`. With `--force` the same single
  diagnostic is emitted and the gate accepts this shape (it has no move/drop
  obligation for a borrow conflict — recorded, not claimed as coverage).
* Probe `wp_d1b_borrow_conflict.wtd`: the front end rejects it first with
  `E30002` and real spans (`2:1`, `3:1`), so it never reaches MIR.
* Corpus gate `compiler/combined.sha --stop-after mir --dump-gate-report`:
  **Accept**, `moves_classified=41 uam_checked=41 false_move=0 false_copy=0
  drop_sites_checked=191 dblfree_sites_checked=324`, **zero diagnostics**.
  With `SHAHIN_NO_MIR_OPT=1`: **Accept**, 41 moves / 197 drops / 334 sites.
  Both identical to continuation 41.
* Focused targets, identical to the baseline:
  `e2_references_nll` 26/1 (`e2_c8_move_field_a_read_field_b`),
  `ownership_r3b` 17/1 (`r3b_b41_real_locations_flow_into_pass_engine`),
  `ownership_edge_cases` 31/1 (`edge_copy_type_in_struct`),
  `ownership_r4_gates` 13/2 (`nested_struct_of_copy_copy`,
  `struct_of_copy_fields_copy`); `d1_unused_borrow_lifetime` 2/0,
  `cli_1b_f_move2_drop_insertion` 3/0, `cli_partial_move_verdict_cells` 3/0,
  `ownership_adversarial` 8/0, `test_ownership_regression` 9/0/7,
  `ownsec_copy_move_authority` 13/0.
* Full isolated suite (`.temp/lead/run_suite_42.sh`, one target per process,
  `timeout 900` each): **181 targets run, 35 target-level failures, 96 failing
  cells**. The failing-cell set, from a per-target rerun of those 35 targets, is
  **identical** to the baseline log's 96 (`comm` reports no new cell and no fixed
  cell). `certification` passes 5/0 now that the runner maps the declared target
  name. Observation: the suite pass recorded `ownership_gate_e2e_halt` as
  1 passed / 3 failed, while the immediate isolated rerun of that target has all
  four baseline cells failing — a within-target flake consistent with the
  shared-scratch-path hygiene item (queue 9). The cell comparison uses the
  rerun, which matches the baseline.

### 42.4 Residuals this pass opened or sharpened (live queue)

1. **Front-end fabricated spans remain.** `semantic/mod.rs:4761` and `:4773`
   report duplicate/conflicting enum discriminants with `Span::new(0, 0)`
   although the AST carries a variant span; wire the real span instead.
2. **`ownership.rs:3687`** fabricates `Span::new(0, 0)` as a loop-exit
   `BorrowConflict::second_borrow`. The loop's own span is not available at that
   point; either thread it through or stop rendering a position for that side.
3. **Arena conflict messages are still English** (`drop conflicts with live
   borrow …`). The `Debug` dump is gone; wording parity is not claimed.
4. **MIR diagnostics keep a generic note.** Every `E40001` now carries the
   "MIR has no source spans" note, including English invariant messages
   (`break outside loop`). Wording parity between the two languages remains
   partial.
5. **Duplicate suppression is wording-based.** The pipeline compares the base
   message string; a typed "already reported" channel (condition id + MIR
   location) would make the contract structural instead of textual.

---

## Continuation 43 — 2026-11-02: WP-L1b closed. One source-transfer predicate, every door

### 43.1 What WP-L1b was

A transfer host (binding, assignment, struct-field value, return) may move a
value out of a source place only when the source expression actually names that
place. Three source shapes are value READS instead:

| Shape | Why it is a read |
|---|---|
| `&x` | binds a non-owning pointer; ownership never transfers |
| `م[i]` | the backend deep-duplicates the element; the array keeps its own element |
| `س.أسماء` | an array-typed field read the backend deep-duplicates |

The rule lived as a **separate shape test at each door**: the canonical AST
carrier (`SemanticArena::materialize_move_facts_ast`) declined all three; the
arena-node materializer (`SemanticArena::materialize_move_fact`) declined only
`&x` (by accident — a reference has no place root) and still promised a
transfer for the two duplicable reads; the front end (`semantic/mod.rs`) agreed
with the carrier only because its map records transfers for *bare identifiers*,
a shape the declines mostly exclude anyway. Three tests that agreed, with no
shared authority.

### 43.2 Changes

| File | Change |
|---|---|
| `src/transfer_source.rs` (new) | `SourceShape` (`Reference`/`Index`/`Field`/`Other`), `ValueReadReason` with Arabic wording, `classify_value_read_shape` — THE predicate — and the AST adapter `classify_value_read_source`. The type-dependent half stays with the caller's type authority as `Option<bool>`: `duplicates_element`, `duplicates_array_field`; `None` (unresolved) keeps the transfer promise (fail-closed), never silently downgrades it to a read. 5 unit tests pin the shape × answer matrix. |
| `src/lib.rs` | `pub mod transfer_source;` |
| `src/semantic_arena.rs` (`maybe_record_move_fact_ast`, Path B) | The three decline blocks are replaced by one call to the shared predicate; this path supplies both type answers from `resolve_place_type_id_ast` + `arena_type_deep_duplicable`. Behaviour is unchanged (the same inputs produce the same declines). |
| `src/semantic_arena.rs` (`maybe_record_move_fact`, Path A) | **Real behaviour fix**: the arena-node materializer now calls the same predicate, supplying `type_of(source)` + `arena_type_deep_duplicable`. It no longer records a move fact for an indexed or array-field read whose element the backend deep-duplicates. Unit test `arena_materializer_and_carrier_share_the_source_decline_rule` pins one identifier move + one duplicable indexed read → exactly **1** fact. |
| `src/semantic/mod.rs` (declaration and assignment doors) | Both doors consult `classify_value_read_source` before recording a transfer. Their answers are unchanged: the front-end map tracks whole locals, so the door is a bare identifier and the extra gate only makes the agreement explicit. |

### 43.3 The honest limit of the front-end call

The front end passes `None` for both type-dependent questions. It has no
canonical deep-duplicability oracle of its own, and inventing a `ShahinType`
mirror would create a third copy of a rule that already has one authority
(`arena_type_deep_duplicable`, mirroring `MirToIr::type_deep_cloneable`). For
`&x` the shared predicate alone answers (shape-only). For `م[i]` / `س.أسماء`
the front end's agreement still rests on its whole-place restriction: it cannot
represent a projected transfer at all (that is WP-L2's partial-move scope).
This is stated rather than papered over: the predicate is one authority for the
rule, and the front end's door is a strict subset of the shapes it asks about.

### 43.4 Evidence

| Measurement | Result |
|---|---|
| Compile | `cargo check --lib` clean (`Finished`, 0 errors) |
| Unit | `cargo test --lib` **1948 passed / 0 failed / 7 ignored** (baseline 1942 + 5 predicate + 1 Path-A pin) |
| Format | `cargo fmt --check` exit 0 |
| Corpus gate, default | `compiler/combined.sha --stop-after mir --dump-gate-report` → **Accept**; 41 emitted Move end-points, 191 drop sites, 324 destruction sites; 0 UAM, 0 false-Move, 0 false-Copy, 0 gaps, 0 violations — **identical to continuation 42** |
| Corpus gate, `SHAHIN_NO_MIR_OPT=1` | **Accept**; 41 moves, 197 drops, 334 sites — **identical to continuation 42** |
| Focused targets | `ownership_indexed_read_copy` 3/0, `ownsec_copy_move_authority` 13/0, `ownership_adversarial` 8/0, `p0b_index_lvalue` 8/0, `cli_1b_c2_record_sync` 4/0, `test_ownership_regression` 9/0/7, `arena_nll_borrow_conflict` 2/0, `arena_projected_borrow_boundary` 2/0, `arena_projected_borrow_provenance` 1/0, `b6_arena_gate_report` 3/0, `d2_projected_operand_backend` 2/0, `ao_post_audit_05_d1_type_propagation` 8/0 — all match baseline |
| Probes (default path) | `p3/real_move_still_rejected` → `[errorE30003]`; `p3/element_store_keeps_source` → `verdict=Accept`, `false_move=0`; `p3/param_assign_chain` → `verdict=Accept` |
| Probe (`--arena`) | `.temp/lead/p3/arena_index_read_copy.wtd` → the experimental path rejects any indexed expression (`AO-ARENA-INDEX`) and any array literal (`AO-ARENA-ARRAY-LITERAL`) before lowering, so the Path-A alignment is measured by the unit test only; no runtime path reaches it |
| Isolated suite (continuation 43) | **181/181 targets reported** (182 test targets: `quality_million_fuzz` bounded-excluded, `e10_collection_contracts` excluded as non-compiling); **34 failing targets — exactly the suite-42 set, 0 target-level divergences** |

### 43.5 Residuals (unchanged, tracked)

1. WP-L2 — partial moves: the front end cannot represent a projected transfer,
   and the gate's `OGA-UAM` grades emitted Move end-points only.
2. WP-L1c — the `متغير` initializer still discards `move_variable`'s error.
3. Method and closure parameters remain outside the ownership namespace.
4. No runtime execution was measured (the host still denies a writable temp
   root, so link/run is unavailable); the evidence above is source, unit,
   gate and probe evidence.

---

## Continuation 44 — 2026-11-02: WP-L1a.3 closed. Methods and closures are function bodies too

### 44.1 What the defect was

WP-L1a made a free-function body its own ownership namespace
(`var_local_id_scopes`). Two other function bodies were left in the enclosing
namespace:

| Body | Before | Consequence (measured pre-fix) |
|---|---|---|
| Struct method | Parameters were defined lexically only (`semantic/mod.rs:4661-4670`); the body ran inside the program namespace | `دالة نقل(س: نص) { متغير ص = س; اطبع(س); }` → **false `E30003`** (the parameter was treated as the caller's moved local); a first method's move leaked into a second method's same-named parameter → **false `E30003`** |
| Closure | Parameters used `get_or_create_local_id`, so a parameter named like an enclosing local **reused its `LocalId`**, and `declare_variable_with_type` cleared the enclosing binding's moved state | `متغير س = "ن"; متغير ت = س; متغير ع = |س| { ... }; اطبع(س);` → **false Accept** at the front end (the gate still rejected it, so the verdict was sound but the layers disagreed); a declaration inside the body laundered the same way |

Five cells were added to `tests/ownsec_function_namespace.rs` **before** the
fix and run against the unmodified analyzer: all five failed exactly as
predicted (three `E30003` false rejects, two empty-code false accepts). The
same five pass after the fix; the other seven cells of that target are
unchanged.

### 44.2 Changes

| File | Change |
|---|---|
| `src/semantic/mod.rs` (struct method block) | Each method body pushes/pops its own `var_local_id_scopes` entry (`:4589`, `:4725`). The receiver is bound in that namespace (both `ذات` and `هذا` map to one binding), registered as a by-value parameter, and declared with the struct's type name; `Copy` receivers are marked no-drop. Parameters mirror the free-function path exactly (`bind_local_id`, `byval_param_local_ids.insert`, `declare_variable_with_type` with the real type name, `mark_no_drop` when Copy). |
| `src/semantic/mod.rs` (closure block) | The closure body pushes/pops its own namespace (`:7819`, `:7902`). Parameters bind fresh (`bind_local_id`), are registered as caller memory, and are declared with the honest type name (`ShahinType::Unknown`) instead of the previously fabricated `"عدد"`. Reads of enclosing locals still resolve outward, so captures keep their identity. |
| `tests/ownsec_function_namespace.rs` | Five WP-L1a.3 cells (12 total in the target). |

No carrier change: the canonical MIR carrier already scoped parameters per
function (WP-L1a). This package only removes the second, disagreeing map in the
AST front end.

### 44.3 The honest limit

`analyze_impl_statement` (`semantic/mod.rs:4283`) registers method signatures only
and never analyzes `تطبيق` bodies; `analyze_struct_statement` is the only path
that walks a method body. So the namespace fix covers struct-internal methods
and closures, while an impl method body's ownership bookkeeping does not exist
in the front end at all — MIR lowering is its only analyzer. This is a
structural coverage gap (recorded in the queue, not silently absorbed here).
Runtime behavior is unchanged either way: the front-end map does not emit MIR
facts; the carrier does.

### 44.4 Evidence

| Measurement | Result |
|---|---|
| Compile | `cargo check --lib` clean (`Finished`, 0 errors) |
| Unit | `cargo test --lib` **1948 passed / 0 failed / 7 ignored** (unchanged) |
| Format | `cargo fmt --check` exit 0 after formatting the three files touched in continuations 43–44 |
| Cells, pre-fix | `ownsec_function_namespace` (12 cells): **7 passed / 5 failed** — `method_parameter_is_caller_memory_not_a_move` `["E30003"]`, `method_parameter_does_not_inherit_a_previous_methods_moved_local` `["E30003"]`, `closure_parameter_is_caller_memory_not_a_move` `["E30003"]`, `closure_parameter_does_not_clear_the_enclosing_moved_state` `[]`, `closure_body_declaration_does_not_erase_the_enclosing_moved_state` `[]` |
| Cells, post-fix | `ownsec_function_namespace` **12 passed / 0 failed** |
| Corpus gate, default | **Accept**; 41 moves, 191 drop sites, 324 destruction sites; 0 UAM / false-Move / false-Copy / gaps / violations — **identical to continuation 43** |
| Corpus gate, `SHAHIN_NO_MIR_OPT=1` | **Accept**; 41 moves, 197 drops, 334 sites — **identical to continuation 43** |
| Focused targets | `c56_closures` 4/0, `dx3_closure_gates` 18/0, `c34_super_traits_methods` 13/0, `codegen_method_return_type` 1/0, `ownership_indexed_read_copy` 3/0, `ownsec_copy_move_authority` 13/0, `e30003_diagnostic_cells` 6/0; baseline-red unchanged: `e3_type_safety_closure` 33/4, `ownership_edge_cases` 31/1, `e2_references_nll` 26/1, `sh_ownsec_01_adversarial` 34/2, `ownership_r4_gates` 13/2, `golden_test` 1/2 |
| Probes (default path) | `p3/closure_param_shadows_moved` → front end now reports `[errorE30003]` (pre-fix only the gate rejected it); `p1/callee_frees_param` → `verdict=Reject`, `OGA-DBLFREE Failed` (DBLFREE-RELEASE-U1/R1); `p3/real_move_still_rejected` → `[errorE30003]`; `p3/element_store_keeps_source` → `verdict=Accept`; `p3/method_param_bind` (impl body) → `verdict=Accept` |
| Isolated suite (continuation 44) | **181/181 targets reported** (182 targets: `quality_million_fuzz` bounded-excluded, `e10_collection_contracts` non-compiling). The **only** delta vs suite 43 is `ownsec_function_namespace` **7 → 12 cells**; **34 failing targets — exactly the suite-43 set, 0 other target-level divergences** |

### 44.5 Residuals / queue delta

1. WP-L2 — partial moves (unchanged).
2. WP-L1c — the `متغير` initializer still discards `move_variable`'s error.
3. **NEW:** `تطبيق` method bodies are outside the semantic front end entirely
   (`analyze_impl_statement` registers signatures only). Their ownership is
   graded by the carrier/MIR only; a body-level type error there is not a
   front-end diagnostic.
4. No runtime execution was measured (host still denies a writable temp root).

---

## Continuation 46 — 2026-11-02: WP-L1c re-adjudicated (one move-while-borrowed authority)

### 46.1 Measurement that overruled continuation 45

Continuation 45 surfaced `move_variable`'s rejection at the `متغير`
declaration door. The isolated suite exposed the consequence: the legal golden
`ownership/mut_borrow_move` (mutable borrow, `م.قيمة = 100`, then
`متغير ب = أ`) was rejected at the front end with `E30001` at a fabricated
`2:1-2:1`. The genuinely illegal shape was already rejected by the canonical
MIR/NLL channel (`E40001`). The front-end ownership oracle has no real source
positions (`Span::new(self.current_line, 1)`, `current_line` frozen after
pre-registration) and sees only uses that precede the transfer, so it cannot
prove a borrow has ended. Any second liveness implementation reproduces the
same disagreement.

### 46.2 Adjudication

Move-while-borrowed has **one** authority: the MIR/NLL channel. Both AST
transfer doors (declaration, assignment) still run the transfer state machine
(marking the source moved) but do not surface `MoveWhileBorrowed`; other
transfer errors (`UseAfterMove`, `UseAfterDrop`) are still reported. No error
is hidden — the pipeline reports `E40001` for the illegal shapes.

### 46.3 Defects fixed in the canonical channel

1. **A store through the holder was not a holder use.**
   `FactDatabase::build_from_mir` Phase 2 scanned rvalue operands only, so
   `م.قيمة = 100` (MIR destination = holder local, rvalue = constant) was
   invisible; the holder looked unused, the loan never ended, and the legal move
   was rejected. `instruction_uses_local` now counts an `Assign` destination.
2. **The defining assignment must not end its own loan.** Phase 2 is now
   computed per borrow and excludes the borrow's origin point; otherwise two
   conflicting `&mut` borrows and a dangling reference were missed (both pinned
   by library unit tests, which returned to 1948/0/7).
3. **`E40001` named a compiler temporary.** `db.var_names` was never populated;
   it is now filled from `mir.locals[*].name`, so the diagnostic names `'س'`.

### 46.4 Evidence

| Measurement | Result |
|---|---|
| Unit | `cargo test --lib` **1948 passed / 0 failed / 7 ignored** |
| Format | `cargo fmt --check` exit 0 |
| Cells | `ownsec_copy_move_authority` **15/0** (14 → 15; two production-binary cells pin reject and accept); `test_golden_ownership` **12/0**; `d1_unused_borrow_lifetime` 2/0 |
| Baseline-red unchanged | `e2_references_nll` 26/1 (c8 partial move, WP-L2), `golden_test` 1/2, `sh_ownsec_01_adversarial` 34/2 |
| Probes | legal `mut_borrow_move` exit 0; legal `assign_after_borrow` exit 0; illegal live-borrow declaration move exit 1 + `E40001 … 'س'`; illegal assignment variant exit 1 + `E40001` |
| Corpus gate | **Accept**; 41 moves, 191 drop sites, 324 destruction sites — identical to continuation 44 |
| Isolated suite (continuation 47, final code) | **181/181 targets reported; 34 failing targets** — the suite-46 set with `ownership_gate_e2e_halt` at 0/4 instead of 1/3; continuation 47 traced that flip to the shared `output.exe` race, not to a gate change |

### 46.5 Residuals

1. **WP-L2** — projection-aware partial moves on the default path (largest
   remaining ownership item).
2. `تطبيق` method bodies remain outside the semantic front end.
3. Front-end fabricated spans remain the reason the front end does not
   adjudicate borrow liveness.
4. No runtime execution was measured (host still denies a writable temp root).

## Continuation 47 — 2026-11-02: stale enforcement-E2E target re-adjudicated

### 47.1 Symptom that opened this continuation

Suite 47 showed one new red target versus suite 46:

| Target | Suite 46 | Suite 47 |
|---|---|---|
| `ownership_gate_e2e_halt` | FAILED — 1 passed; 3 failed | FAILED — 0 passed; 4 failed |

The reopened cell was
`unavailable_exit_2_is_driver_level_and_honestly_unheld_by_real_fixtures`,
which asserted `b23_probe_field_borrow.sha` exits 1. It exited 0.

### 47.2 Root cause — two independent, measured facts

1. **The exit-1 expectation was never a gate verdict.** The driver prints the
   phase-4 banner at `src/main.rs:1545` and evaluates the gate at `:1604`. The
   old e2e tests ran without `--stop-after mir`, so every run wrote the
   CWD-relative `output.exe` (`src/main.rs:1733`, `:2363`) in the shared
   project root; four tests in one binary raced on it. A lost race made the
   linker fail (exit 1), which coincidentally satisfied the old assertion. The
   same behavior is already recorded as defect D4 in
   `AO-SH-OWNSEC-S6-CLOSURE-RECONCILIATION-01.md:204` ("its exit-1
   expectations were coincidentally satisfied by a backend failure at
   baseline").
2. **The fixture is a legal Accept, not a Reject.** `b23_probe_field_borrow.sha`
   (`&ن.حقل`, unused) produces a borrow record with an anchored `FactId`; the
   gate reports `OGA-PROV Satisfied` with **0 OGA-07 violations** and
   `verdict=Accept`. This is exactly what the unit test
   `b23_oga07_projected_field_borrow_with_fact_is_accepted`
   (`src/ownership_gate.rs:15581`) has pinned. The old comment claiming
   "OGA-07 strictness catches this as Failed" describes the fact-less variant,
   not this fixture.

The Phase 2 refinement is **not** the cause: OGA-07 reads only
`func.borrows` and the canonical `borrow_facts` / `borrow_fact_ids` tables
(`src/ownership_gate.rs:6748-6840`); `FactDatabase::build_from_mir` is not on
that path.

### 47.3 Re-adjudication

`tests/ownership_gate_e2e_halt.rs` is rewritten against measured driver
contracts:

| Verdict | Measured contract | Cells |
|---|---|---|
| ACCEPT | stderr `[GATE-REPORT] verdict=Accept`; stdout `[STOP-AFTER mir]`; exit 0 | `b23_probe_borrow`, `b23_probe_field_borrow`, `simple_test` |
| REJECT | stderr `[GATE-REPORT] verdict=Reject` + `[OWNERSHIP GATE] REJECT` + `OGA-DBLFREE status=Failed`; no `[STOP-AFTER mir]`; exit 1 | new `tests/gate_reject_double_release.sha` |
| UNAVAILABLE | exit 2 is unit-pinned (`pipeline_decision`, `src/ownership_gate.rs:1475`, tests `:7892`); no real fixture reaches it — asserted as an honest negative | all four fixtures |

The new Reject fixture is a real source program (a callee releases a by-value
`نص`, the caller reads it) whose front end accepts and whose gate evidence
fails. It is demonstrated with natural enforcement only: `--force` is never
used.

Subprocesses are serialized with an in-process mutex and run with
`--stop-after mir --dump-gate-report` from the project root (the driver needs
`src/stdlib` discovery, `src/stdlib_loader.rs:63`). This removes the
`output.exe` race: the target passed 5/5 three times under parallel test
threads.

The phase-4 emoji in the driver source is double-encoded mojibake, so the test
keys on the stable ASCII banner text `LLVM IR`; the emoji defect itself is
recorded, not fixed here.

### 47.4 Evidence

| Measurement | Result |
|---|---|
| `cargo fmt --check` | exit 0 (pre-existing `build.rs` escaped-newline warnings only) |
| `cargo test --lib` | **1948 passed / 0 failed / 7 ignored** |
| `ownership_gate_e2e_halt` | **5 passed / 0 failed**, three consecutive parallel runs |
| `ownsec_copy_move_authority` | 15 / 0 |
| `test_golden_ownership` | 12 / 0 |
| `d1_unused_borrow_lifetime` | 2 / 0 |
| Corpus gate | **Accept**; 41 moves, 191 drop sites, 324 destruction sites; 0 violations — identical to continuation 44/46 |
| Isolated suite (continuation 48) | **181/181 targets reported; 33 failing targets** — vs suite 47's 34, the ONLY delta is `ownership_gate_e2e_halt` FAILED 0/4 → ok 5/5. `quality_million_fuzz` bounded-excluded; `e10_collection_contracts` non-compiling. |

### 47.5 Queue delta

- The stale enforcement-E2E evidence gap (D4) is closed; the target is now
  green and measures the real driver contract.
- The broader suite-hygiene item remains: any other subprocess target that
  links without an isolated `output.exe` can still race. This target is immune;
  the general fix (unique workdir or driver flag) is still open.
- The driver-source mojibake for the phase-4 emoji is a cosmetic defect, now
  documented.
- Next: **WP-L2** — projection-aware partial moves on the default path.
---

## Continuation 48 — 2026-11-02: WP-L2 closed. Projection-aware partial moves on the default path

### 48.1 The holes (measured before the change)

| Probe | Shape | Before | After |
|---|---|---|---|
| `partial_then_read_moved_field.wtd` | move `س.أ`, then read `س.أ` | **Accept** (gate 0 UAM) | `E30003` at the read; with `--force`, gate `OGA-UAM Failed` |
| `partial_then_read_other_field.wtd` | read `س.ب` | Accept (correct) | Accept (no false positive) |
| `partial_then_move_whole.wtd` | whole move after field move | `E30003`, but `OGA-UAM Satisfied` | `E30003`; gate `OGA-UAM Failed` under `--force` |
| `partial_then_pass.wtd` | pass `س` by value after field move | **Accept** | `E30003` (call argument) |
| `partial_then_return.wtd` | `ارجع س` after field move | **no `E30003`**; gate Reject with UAM Satisfied | `E30003` (return value) |
| `partial_then_whole_print.wtd` | sibling read + moved-field read | **Accept** | `E30003` |

### 48.2 One place-query authority, two detectors

* **`src/mir.rs`** now owns the single definition of "what does this
  instruction read / move":
  `operand_place`, `rvalue_read_places(func, rv)` (projection-aware: a
  `FieldAccess` reads `object + Field(index)` through `struct_layouts`; an
  unknown layout/field is **omitted**, never widened to the whole object),
  `rvalue_move_places`, `instruction_read_places`, `terminator_read_places`,
  `terminator_move_places`.
* **`src/polonius.rs`** — `detect_use_after_move` gained the read side: every
  rvalue read and every terminator read is compared against the moved set with
  `places_conflict_mir(Deep, Overlap)`. Parameter-rooted reads are skipped
  (caller memory), and the places this instruction itself transfers are skipped
  (the move side already grades them, and `record_error` dedups by site).
  A `Return` of a partially moved aggregate is the shape the move side could
  not see; it is now flagged.
* **`src/nll.rs`** — `MoveUseContext::ReturnValue` (`"أُعيد كقيمة إرجاع"`), so a
  return-hosted second use is named honestly instead of being reported as an
  assignment.
* **`src/ownership_gate.rs`** — the three private read-place helpers are gone:
  the UAM scan calls the shared `mir::` queries and grades with symmetric
  `dbl_overlaps(a, b) = dbl_covers(a, b) || dbl_covers(b, a)`, so a whole read
  after a field move fails too. `is_returned_struct_temporary` keeps its
  deliberately local-level coarse check (`rvalue_mentions_local` /
  `terminator_mentions_local`): it asks "does anything mention this local",
  which is a different question from "which place is read".

### 48.3 Defect found while validating — layouts attached after the validator

The `E30003` channel still missed `اطبع_نص(س.أ)` after the move: the
`FieldAccess` read needs `struct_layouts` to resolve `"أ"` to `Field(0)`, and
`ast_to_mir` attached that table only just before `commit_drop_schedule`,
**after** `nll::validate_move_violations` had already run. The lowering now
attaches `struct_layouts` / `pointer_params` before the ownership validators
(also for closure functions), which is still before the schedule commit the
comment requires. Effect: the call-argument shape now reports `E30003` at
lowering instead of reaching the gate silently.

### 48.4 Evidence

| Measurement | Result |
|---|---|
| `cargo fmt --check` | exit 0 (pre-existing `build.rs` escaped-newline warnings only) |
| `cargo test --lib` | **1949 passed / 0 failed / 7 ignored** (+1 gate unit test: whole read after a field move) |
| `tests/partial_move.rs` | **21 passed / 0 failed** (15 arena `OwnershipPass` cells + 6 default-path cells) |
| `ownership_gate_e2e_halt` | 5 / 0 |
| Focused targets | `ownsec_copy_move_authority` 15/0, `test_golden_ownership` 12/0, `cli_partial_move_verdict_cells` 3/0, `cli_drop_partial_move_multi_field` 5/0, `ownership_indexed_read_copy` 3/0, `c56_closures` 4/0, `dx3_closure_gates` 18/0 |
| Baseline-red unchanged | `e2_references_nll` 26/1 (`e2_c8` — arena path, owner U-2(a)), `ownership_edge_cases` 31/1, `sh_ownsec_01_adversarial` 34/2, `ownership_r4_gates` 13/2, `e3_type_safety_closure` 33/4, `golden_test` 1/2 |
| Corpus gate, default | **Accept**; 41 moves, 191 drop sites, 324 destruction sites; 0 UAM / false-Move / false-Copy / gaps / violations — identical to continuation 44/46/47 |
| Corpus gate, `SHAHIN_NO_MIR_OPT=1` | **Accept**; 41 / 197 / 334 — identical to the recorded baseline |
| Isolated suite (suite 50) | 182 target names; **33 failing targets** — identical red set to suite 48 (zero deltas; result lines differ only by durations) |

The default-path tests assert that the lowering's own `E30003` diagnostics and
`nll::validate_move_violations` on the returned MIR are **byte-identical** — one
channel, not two.

### 48.5 Residuals

1. **Arena path** — `e2_c8_move_field_a_read_field_b` remains red: `OwnershipPass`
   / `ArenaToMir` still reject partial moves as unsupported (owner U-2(a)). WP-L2
   deliberately leaves that authority untouched; the arena path stays
   fail-closed and experimental.
2. **`--force`** now shows both channels for the same program (front end
   `E30003`, then gate `OGA-UAM Failed`); the owner decision on `--force` scope
   (queue #8) is still open.
3. No runtime execution was measured (host still denies a writable temp root).
---

## Continuation 49 — 2026-11-02: WP-L3 closed. `تنفيذ` / `تطبيق` method bodies enter the front end

### 49.1 The hole (measured before the change)

`analyze_impl_statement` registered method signatures only, and
`analyze_impl_trait_statement` validated signatures against the trait only.
Neither called `analyze_block_statement`, so a method body was first seen by MIR
lowering — never by the front end.

| Probe | Shape | Before | After |
|---|---|---|---|
| `.temp/lead/p6/impl_undefined.wtd` | undefined name in a `تنفيذ` body | **exit 0** (silent accept) | `[errorE20001]` undefined name, exit 1 |
| `.temp/lead/p6/trait_simple3.wtd` | undefined name in a `تطبيق` body (valid `لـ` syntax, no return annotation) | **exit 0** (silent accept) | `[errorE20001]` undefined name, exit 1 |
| `.temp/lead/p6/impl_uam_local.wtd` | local moved then used in a `تنفيذ` body | no front-end diagnostic | `E30003` + `E30001`, byte-identical to the same program as a free function |
| `.temp/lead/p6/impl_valid.wtd` | receiver field read `ذات.قيمة` | accept | accept (no false positive) |

### 49.2 The fix — one body analyzer, two callers

`analyze_impl_method_body` (`src/semantic/mod.rs`) treats a method body exactly
like a free-function body and mirrors the receiver rule of MIR lowering
(`lower_impl_method` / `lower_trait_method`):

* pushes a scope **and** a fresh `var_local_id_scopes` namespace, so the body is
  its own ownership namespace (WP-L1a) and cannot launder an outer binding;
* binds method type parameters, then every parameter; the first parameter named
  `ذات` or `هذا` is the receiver and binds under the normalized name `ذات`, with
  the struct as its ownership type (MIR defines exactly that one name);
* every parameter is caller memory (`byval_param_local_ids`), never a transfer
  source (ADR-OWNERSHIP-ARGUMENT-TRANSFER-01);
* installs the return type, `in_async`, restores `var_type_overrides`, and resets
  `unsafe_depth` like a nested function body (a nested body must not inherit a
  lexical unsafe permission).

It is called after signature registration in both `analyze_impl_statement`
(`تنفيذ`) and `analyze_impl_trait_statement` (`تطبيق`).

### 49.3 Test realignment — implicit `self` was never a feature

`interaction_tests::test_traits_ownership_reproducer` asserted that a `تطبيق`
method with **no receiver parameter** could read `self.قيمة`. That only passed
because the body was never analyzed. The spec (`docs/spec/SPEC_HISTORY.md`)
defines the method form as `دالة <name>#<method>(ذات)`, and MIR's receiver
detection requires the explicit first parameter — an implicit English `self` is
not a Shahin binding. The reproducer now uses `دالة معالجة(ذات)` /
`اطبع(ذات.قيمة)`; nothing in the corpus used the implicit form.

### 49.4 Evidence

| Measurement | Result |
|---|---|
| `cargo fmt --check` | exit 0 (pre-existing `build.rs` escaped-newline warnings only) |
| `cargo test --lib` | **1949 passed / 0 failed / 7 ignored** (same totals as continuation 48; the realigned reproducer replaces one now-invalid expectation) |
| `tests/impl_method_bodies.rs` (new) | **4 passed / 0 failed** — `تنفيذ` undefined name, valid receiver+parameter scope, `تطبيق` undefined name, local use-after-move |
| `tests/partial_move.rs` | 21 / 0 (unchanged) |
| Corpus gate, default | **Accept**; 41 moves, 191 drop sites, 324 destruction sites; 0 UAM / false-Move / false-Copy / gaps / violations — identical to continuations 44/46/47/48 |
| Corpus gate, `SHAHIN_NO_MIR_OPT=1` | **Accept**; 41 / 197 / 334 — identical |
| Isolated suite (suite 51) | 182 target names; **33 failing targets — zero deltas** against suite 50 (normalized line diff empty) |

### 49.5 New defect found while validating — receiver borrow has no provenance

A spec-shaped, front-end-clean program

```shahin
صفة قابل_للوصف { دالة معالجة(ذات) }
هيكل بيانات { قيمة: عدد }
تطبيق قابل_للوصف لـ بيانات { دالة معالجة(ذات) { اطبع(ذات.قيمة) } }
```

now passes semantic analysis and MIR lowering, but the gate rejects it:

```
[OWNERSHIP GATE] REJECT
  - [OGA-07] borrow record (MIR block 0 stmt 2 place Local { local: 0, projection: [] } kind Shared) has NO canonical provenance — missing (BorrowData.fact is None)
  - [OGA-BORROW-FALSE-RECORD] ... carries NO canonical FactId — no golden BorrowFact backs this borrow (false record)
```

The same field read through a free function's reference parameter is **accepted**
(probe `free_ref_field.wtd`, exit 0), so this is specific to the receiver
auto-borrow of an impl/trait-impl method — the G3 receiver-borrow class recorded
in `AO-G4-PROJECTED-BORROW-FACT-PARITY-*`. Pre-existing (the old front end never
blocked these programs); now reachable through a semantic-clean program and
queued as the next owner-safety item.

### 49.6 Residuals

1. **Receiver borrow provenance** — the defect above (new queue item).
2. **Dispatcher `--force` scope** and **argument-transfer adjudication** remain
   owner decisions (queue 3 and 5).
3. **Trait-definition parsing** — `صفة X { دالة m(ذات) -> عدد }` fails at the
   `Arrow` token in a plain program (`trait_simple2.wtd`), even though goldens
   G-030/G-065 use that form. Not touched here; recorded because the trait-impl
   probes had to avoid return annotations to parse.
4. No runtime execution was measured (host still denies a writable temp root).

## Continuation 52 — 2026-11-02: item 13 closed. Tail-expression returns are *transfers*, and the void keyword they exposed

### 52.1 The defect and the hazard the obvious fix created

`lower_function` / `finish_method_body` discarded the operand
`lower_block_statement` already produced for a trailing expression, so once the
fabricated return became `E40006` (continuation 51) every declared non-Void body
ending in a value reported a missing return it did not have.

Returning that operand was **not** sufficient, and the wrong version failed
silently. Measured with `.temp/lead/p7/tail_moved_local.wtd`
(`دالة ف() -> مصفوفة<عدد> { متغير ص = [1, 2, 3] ص`):

| Observation | Wrong implementation |
|---|---|
| tail operand | `Operand::Copy(Local(ص))` — a read, because no authority recorded a transfer |
| scope-exit sweep | excluded `ص`, but the frame's own drop still released the buffer |
| caller | read the dangling handle back: `مصفوفة_طول` printed **0** |
| Gate | **Accept**, 2 drop sites — a double release behind a false `Copy` |

### 52.2 Semantics adopted

* **Block-as-value** (unchanged decision, `decisions/M1_VOID_ABI_ROOT_CAUSE_R0.md`
  §1): a body's value is its trailing expression's value — the model the
  `اذا`/`طابق` arms already use.
* **Declared non-Void only**; an omitted `->` stays `Void` (M1-ABI-AUTHORITY A.2),
  and so does an explicit void annotation (§52.4).
* **A void expression is not a value**: `-> عدد { اطبع(1) }` keeps `E40006`.
* **Terminated blocks have no tail** (`ارجع` / `رمّ` / `اكسر`).
* **A tail value must be transferred, not merely read.** A tail that names a local
  this block destroys, with no canonical transfer behind it, is refused.

### 52.3 Implementation — one door for `ارجع` and for the tail

| Site | Change |
|---|---|
| `src/semantic_arena.rs` `walk_ast_function_body` (new) | the trailing expression of a value-returning body is recorded as a `MoveTransferClass::Return` host through `maybe_record_move_fact_ast` — the same single door as `ارجع`, so a `Copy` tail records nothing, a caller-memory tail is refused, and an unresolved type yields no fact rather than a guess |
| `src/semantic_arena.rs` `returns_value_annotation` (new) | the tail host follows the return-**type** rule, not the presence of an annotation |
| `src/ast_to_mir.rs` `tail_return_host_depth` | only the function/method body block is the return position; `lower_block_statement` consumes and restores the flag so an `اذا` arm, a loop body, or a closure never takes the tail door |
| `src/ast_to_mir.rs` `lower_block_statement` | in a return body the last statement is lowered with `lower_consuming_expression(…, terminal = true)` — the door `ارجع <expr>` uses |
| `src/ast_to_mir.rs` tail guard | the tail operand names a local created before the last statement, inside this block's local range, not marked moved, initialized at scope exit, needing drop → the transfer did not happen: `E40008`, no value returned, generic `E40006` suppressed |
| `src/ast_to_mir.rs` `lower_function` / `finish_method_body` | tail → `drop_all_active_locals(exclude tail)` → `Return { value: Some(tail) }`, still gated on `block_reachable_from_entry` |
| `src/diagnostic.rs` | `MIR_TAIL_RETURN_NOT_TRANSFERRED` (E40008) |

No new move record is fabricated: the carrier's record exists only when the front
end's canonical fact exists.

### 52.4 The void keyword gap (independent of returns, surfaced by them)

The lexer's void **type** keyword is `فراغ` (`src/lexer.rs:411`, alias
`فارغ_نوع` → `فراغ`) and the spec spells void `فارغ`
(`docs/spec/FEATURE_REGISTRY.md:333`, `:372`). No type-text table recognised
`فراغ`, so `دالة ف() -> فراغ` resolved to `Unknown` — the analyzer printed
`ف : دالة() -> غير معروف` — and a void-annotated body was treated as
value-returning. Probe `.temp/lead/p9/void_tail_array.wtd` measured the effect
before the fix: the array was returned, the call allocated a destination in
`shahin_main`, and the Gate **rejected** with
`[OGA-DROP-MISSING-DROP] … local 0 … dropped NOWHERE and moved NOWHERE`. The
keyword now maps to `Void` in every arm that reads type text (lowering
`src/ast_to_mir.rs`, arena `type_name_to_kind`, analyzer `mod.rs` ×2, param
ownership), so both authorities answer the same question.

### 52.5 Evidence

| Measurement | Result |
|---|---|
| `cargo fmt --check` | 0 diffs (pre-existing `build.rs` escaped-newline warnings only) |
| `cargo test --lib` | **1949 / 0 / 7** — unchanged |
| `tests/tail_expression_return.rs` (new) | **10 / 0** — tail literal, tail `اذا`, method tail, struct-literal tail, void-call → E40006, tail-owned-local returned as `Move` and dropped zero times in its frame, unbacked tail → E40008 without E40006, omitted `->` clean, explicit `-> فراغ` clean with the local destroyed in-frame, declared value return installs the fact |
| `method_call_type_inference` / `ownership_receiver_borrow_provenance` / `ownership_gate_e2e_halt` / `partial_move` / `cli_partial_move_verdict_cells` / `impl_method_bodies` / `ownership_builtin_return_move` | 5/0 · 4/0 · 5/0 · 21/0 · 3/0 · 4/0 · 1/0 |
| Corpus gate, default | **Accept**; 41 moves / 191 drop sites / 324 destruction sites; every gap and violation counter 0 — identical to continuations 44–51 |
| Corpus gate, `SHAHIN_NO_MIR_OPT=1` | **Accept**; 41 / 197 / 334 — identical |
| E40006/7/8 sweep, `tests/**/*.wtd` | 217 programs → 2 E40006 (the two known-invalid `test_optional_simple2` copies), **0 E40007, 0 E40008** |
| Same sweep, `compiler/*.sha` + `stdlib/*.sha` | 14 programs → 0 hits |
| Isolated suite **57** | 186 lines: 151 green, 34 FAILED + 1 EXCLUDED. Non-green name set **identical to `baseline_51_red.txt`** except `codegen_field_string_owner`, which failed in-suite on a missing scratch directory (`target\split_borrow_test_tmp\…`) and passed **4/0 three consecutive times** run alone → environmental (queue item 8), not a semantic delta |
| Runtime probes (each compiled from its own directory so `output.exe` cannot be reused) | `tail_moved_local`, `tail_owned_array`, `tail_free_literal`, `ret_free_local` → Accept, `moves=1 drop_sites=1`, print `3`; `tail_method` → `42`; `tail_struct` → `7`; `tail_match` → `20`; `tail_mixed` → `2`,`1`; `tail_param` / `tail_param_alias` → Accept and no aliasing with the caller's argument (`3 3 1`); `void_tail_array` → Accept, `drop_sites=1`, prints `1` |
| Negative controls | `tail_void_call` → `E40006`; `tail_method_local` → `E40008`; `method_explicit_return` / `ret_method_local` → Gate **UNAVAILABLE** (INV-D-I-7) — fail-closed, never a silent accept |

### 52.6 Residuals

1. **Method bodies are outside the move-fact walk** (new queue item 14) — no arm
   for `هيكل` / `تنفيذ` / `تطبيق` in `walk_ast_statement`, so a method tail is
   refused (E40008) and an explicit `ارجع ص` in a method is `UNAVAILABLE`.
2. **Owned locals in `اذا` / `طابق` arm tails** (queue item 15) — the tail host is
   consumed by the body block only, so an arm ending in an owned local reports
   E40001 instead of transferring.
3. **A by-value parameter tail returns without a canonical fact** (queue item 16)
   — parameters are caller memory so the door records nothing, yet the value is
   returned; runtime and Gate are clean, provenance is not anchored.
4. `test_optional_simple2*.wtd` remain invalid programs (the tail `اختر(أ / ب)` is
   a parse error); their E40006 is correct and they need repair-or-retire
   adjudication.
5. Trait-definition methods still cannot declare `->` (goldens G-030/G-065).
6. The driver still writes `output.exe` into the CWD (queue item 8); this run
   isolated probes by directory rather than fixing the channel.

## Continuation 53 — 2026-11-03: the arena became an authority, the drop sweep became path-sensitive, and the MIR validator stopped being quadratic

### 53.1 What was closed

The `architecture` target was red on four cells (INV-08, INV-14, E0.3.2-C,
E0.3.3). Making it green meant implementing what the guards describe rather than
editing them, and once the guards were satisfied the pipeline caught real
ownership defects in the arena path.

| Guard | Change |
|---|---|
| INV-14 | `src/ownership_gate.rs` imports `TypeId` from `semantic_arena` instead of spelling the path at the use site. |
| INV-08 | The unrelated `node_types` field of the new type engine (`src/type_inference/constraint_gen.rs`, `pipeline_bridge.rs`, `integration_gates.rs`) is renamed `inferred_types`. The guard forbids reaching into the ARENA's type cache; the rename removes the false positive without touching behaviour. |
| E0.3.2-C | `src/lib.rs::check()` runs `semantic_arena.analyze(` first, routes every arena diagnostic through `session.diagnostics.push_message(` (never `eprintln!`), and returns `Err(arena_error_messages)` as the authority. The legacy analyzer runs second as `legacy_analyzer.analyze(`, so its diagnostics still surface for shapes the arena has not taken over yet. |
| E0.3.3 | `ArenaToMir::generate_mir` calls `validate_all_mir` before returning and pushes one `MIR validation error in <fn>: <message>` per failure. Invalid MIR is now a compile error in the arena pipeline, never a silently accepted function. |

### 53.2 Defects the wiring exposed (fixed, not suppressed)

1. **The drop sweep destroyed caller memory.** `drop_all_active_locals` emitted
   `Drop`/`StorageDead` for parameter slots. Under continuation 20 a by-value
   parameter is the CALLER's, so the sweep now needs evidence the callee owns
   the slot: a whole-place write on a block that reaches the drop point.
2. **The drop sweep was path-blind.** It scanned every block of the function for
   writes, so a temporary written only in a sibling branch was destroyed at the
   end of a block that cannot be reached from it. Concretely, in
   `دالة قسمة(…) -> نتيجه<عدد, نص>` the `فشل(…)` arm constructs its value in
   one block and returns it there, yet the `نجاح(…)` block ended with
   `Drop(3)` — a read of a local that path never assigned
   (`Local 3 read before being assigned at b1:2`, e19_02/04/06). The sweep now
   computes the blocks that can reach the drop point over the CFG — using the
   validator's own `terminator_targets`, so the two can never disagree about the
   shape of the graph — and treats a slot as holding a value only when a
   reaching block writes it (any projection) or opens it with `StorageLive`.
   This removes spurious drops; it does not add any: a slot with no reaching
   write has nothing to destroy.
3. **The validator did not model the defined-default contract.** Continuation 32
   zero-initialises *named* locals in the IR prologue, but
   `check_values_defined_before_use` still demanded an explicit assignment, so
   dropping a declared-but-uninitialised local looked like a use-before-assign.
   The validator now seeds named, non-parameter locals as defined at entry;
   unnamed compiler temporaries keep the strict rule.
4. **Arena source locals were anonymous**, so the validator could not tell a
   source binding from a temporary. `fresh_local_typed_named` records the
   binding name, and `LetStatement` uses it.
5. **A type annotation was lowered as a value.** An annotated declaration with
   no initialiser carries its `Node::TypeAnnotation` as the declaration's value.
   The lowerer now emits `StorageLive` and stops — no RHS to lower, no value to
   materialise, and no fabricated default: the slot stays uninitialised and the
   defined-default prologue supplies the zero.
6. **The missing-return analysis was shape-blind.** `body_guarantees_return_value`
   only looked at top-level statements, so a `رجع` inside `غير_آمن`, a nested
   block, or both arms of `إذا`/`وإلا` was invisible and the self-hosted lexer
   functions were rejected as non-returning. It now recurses through those
   shapes (and switch arms) and deliberately stops at loops: a loop may run zero
   times, so a `return` inside it is not a guarantee for the function.

### 53.3 Performance: the MIR validator was quadratic

Wiring `validate_all_mir` into the arena pipeline made stress project
`P2-DeepFlow` (200 nested conditionals) take **42.8 s** against a 20 s budget:
the definite-assignment fixpoint rebuilt every block's successor list inside the
loop — O(passes × blocks²) with an allocation per pair. Predecessor edges are
now built once, the lattice is a per-block bitset union, and blocks are
traversed in reverse post-order. Same verdicts, and `P2-DeepFlow` now compiles
in **35 ms**; `P1-FnGraph` 520→419 ms, `P5-MultiFeature` 283→135 ms, and the
whole stress target 42.9 s→0.42 s.

### 53.4 A systemic harness defect: the backend was handed a throwaway arena

`cargo test --tests` was then aborted by a compile error in an untracked target
(`tests/tail_expression_return.rs` matched `Rvalue::BinaryOp` with 3 fields; the
variant has 4 — `(TypeId, op, lhs, rhs)`). Repairing that pattern made the whole
suite buildable again, and the evidence run turned up a failure in
`certification`: two golden programs (G-046/G-115, the `نتيجة<عدد, نص>` return)
ICEd with

```
M1-ABI-AUTHORITY: canonical return type TypeId(14) for function Some("قسمه")
does not resolve to a semantic type. Refusing to fall back to a guessed type.
```

The panic is correct; the caller was wrong. `src/certification.rs` built the MIR
with one `SemanticArena` and then handed the backend a **fresh, empty** one, so
`TypeId(14)` — an index into the first arena's table — was looked up in an
unrelated table. `type_id_to_shahin_type_opt` only answers "out of range", so the
first symptom was a panic on the largest indices and **silently wrong types** for
every index that happened to fall inside the fresh table's primitives. The same
pattern existed in three more harnesses. `main.rs` was already correct (it passes
the analyzing arena), which is why the shipping path never showed this.

| Site | Before | Now |
|---|---|---|
| `src/certification.rs` (legacy + arena branches) | `let mut type_arena = SemanticArena::new();` | reuses the arena that produced the MIR (`semantic` / `sema`) |
| `src/determinism.rs` | fresh `type_arena` | reuses `semantic` |
| `src/fuzzer.rs` (legacy branch) | fresh `fuzz_arena`, lowering arena dropped at the end of its block | `semantic` hoisted out of the block and reused |
| `src/regression_harness.rs` | fresh `arena` shadow in both branches | reuses `semantic` / `sema` |
| `src/lib.rs` unit tests | 23 lowering calls passed an inline `SemanticArena::new()` temporary, 18 IR calls passed a second one | one `mir_sema` per test, shared by lowering and backend |

One more hazard surfaced while doing this: `regression_harness.rs` called
`sema.take_pool()` before the backend, and `take_pool` replaces the arena's pool
with a new one — the arena keeps its type table but goes **name-blind**, so the
struct/field lookups in `mir_to_ir` would read empty symbols. That call was
removed; its result was discarded anyway. The shipping paths are safe: `main.rs`
takes the pool only at analysis-only exits, after the backend has run.

This is the same class the E0.3.2-C guard is about — one authority, no invisible
second one — and it is now written as a rule: **the arena that interns a
`TypeId` is the only arena allowed to read it back.**

### 53.5 The raw element-access guard moved into the arena

`SH-DIAG-ARENA-ARRAYS-SHA-01` §3.3 (Debt-002) required that `مصفوفة_احصل` /
`مصفوفة_عين` — raw element reads/writes that neither borrow nor drop — be
admissible only when the element type is known AND provably owns nothing (and,
for `مصفوفة_عين`, the stored value too), failing closed when the element cannot
be resolved. The legacy analyzer enforced it; the arena did not, so `--arena` was
a **weaker gate than the shipping path**: it accepted an untyped `مصفوفة` element
silently. Once `check()` became arena-authoritative the hole was one step from
production.

The rule now lives in `visit_call_expression`, inside the `ArenaTypeKind::
UnsafeFunction` arm — i.e. it fires on the extern builtins themselves, never on a
user function that happens to share a name (legacy matches on name alone). The
element is read through the new `raw_collection_element` (`مصفوفة<ت،حجم>`, or a
pointer/reference to one); `Unknown`, `TypeVar`, a non-array collection and an
uninterned id all classify as *unresolved*, and the diagnostic says which of the
two evidence states it is, exactly as Debt-002 demands.

Verified against the arena alone (`--arena`, no legacy pass in the loop):

```
أخطاء التحليل الدلالي (Arena):
  - لا يمكن استخدام 'مصفوفة_عين': نوع عنصر المجموعة غير معروف، لذا لا يمكن
    إثبات أمان الوصول الخام. صرّح نوع العنصر صراحة في التصريح الخارجي
```

Three new unit tests pin it: untyped element → reject with the unresolved
wording; declared `مصفوفة<عدد>` → accept (the guard is not a blanket ban);
declared owning element `مصفوفة<نص>` → reject with the owning-element wording.

### 53.6 Fixtures re-adjudicated

* Three `lib` array tests called `مصفوفة_احصل`/`مصفوفة_عين` outside `غير_آمن`.
  They still assert the same unknown-element-type verdict; only the wrapping
  changed, matching the convention already used by `test_array_length` and
  `test_array_extern_declarations_check` and recorded in the unsafe-boundary
  continuations.
* `test_array_with_loop` asserted that a loop writing into a **raw, untyped**
  FFI array compiles — the exact shape that
  `test_array_set_get_without_element_type_is_rejected` asserts must be
  rejected. The two fixtures contradicted each other, and only the legacy
  inference had been hiding it. The fixture now declares the element type on all
  three externs (`مصفوفة<عدد>`), which is the fix its own diagnostic prescribes,
  and it still tests what it meant to test: a loop that writes and reads array
  elements through the FFI contract compiles.

### 53.7 Evidence

| Check | Result |
|---|---|
| `cargo test --test architecture` | **35 passed / 0 failed** |
| `cargo test --test e10_collection_contracts` | **9 passed / 0 failed** |
| `cargo test --test e19_option_result_contract` | **9 passed / 0 failed** (was 5/4 before the drop-path fix) |
| `cargo test --test cli_1b_c2_record_sync` | **4 passed / 0 failed** |
| `cargo test --test certification` | **5 passed / 0 failed** (was 4/1 on the M1-ABI-AUTHORITY ICE) |
| `cargo test --test c_comprehensive` | **9 passed / 0 failed** |
| `cargo test --test e032_differential_parity` | **9 passed / 0 failed** |
| `cargo test --test e13_type_engine_authority` | **15 passed / 0 failed** |
| `cargo test --test foundation_audit` | **41 passed / 0 failed** |
| `cargo test --test quality_stress_projects` | **5 passed / 0 failed**; P2 42 835 ms → 35 ms |
| `cargo test --lib` | **1957 passed / 0 failed / 7 ignored** (1952 + the 5 arena guard/typing tests landed in continuation 54) |
| Full suite, every target measured separately | **191 entries (190 test targets + lib): 3751 passed / 87 failed / 23 ignored; 31 failing targets** — same red set as the 31-target baseline, no newly-red after flake re-runs (`.temp/suite55/`, runner `.temp/run_suite_39.sh`, aggregate `.temp/agg54.py`) |

Measurement note (continuation 54): the earlier full-suite row reported
"5692 passed" because the aggregate counted `lib.log` in its per-target loop and
then added the lib total again. Recounting the same logs once each gives the
baseline 3740 passed / 87 failed / 21 ignored over 189 entries (188 targets +
lib), and continuation 54's run 3749 / 89 / 23 over 191 entries. The two extra
failures were environmental and were re-run green individually (54.8):
`arena_nll_partial_drop_coverage` (shared-CWD `output.exe` race, now fixed by
running each case in its own directory) and `codegen_field_string_owner`
(transient `A:\Temp` tempdir creation failure). The adjusted total after those
re-runs is **3751 passed / 87 failed / 23 ignored, 31 red — the baseline red
set exactly**.

Against the 36-target red baseline this window closes`architecture`, `cli_1b_c2_record_sync`, `e032_differential_parity`,
`g7_unknown_concat_gates`, `ownership_gate_e2e_halt` and `certification`.
The full-suite pass makes that claim attributable rather than inferred: the run
measured every `tests/*.rs` target on its own (a `cargo test --tests` invocation
aborts with zero results if any single target fails to compile, which is how the
suite went unmeasured for so long), and the diff against the recorded baseline
set reports **newly red = none**, newly green = the five baseline targets named
above. `certification` is the sixth closure and does not appear in the baseline
because it broke and was fixed inside this window (the throwaway-arena
M1-ABI-AUTHORITY ICE). The 87 remaining failures sit in 31 pre-existing red
targets, all of them generic/monomorphisation (`e15`–`e18`, `mfc_a1`–`a4`),
pattern-matching (`g6`, `g8`, `e3_g4`–`e3_g6`), golden-IR (`golden_test`) or an
already-adjudicated ownership family (`ownership_edge_cases` 31/1,
`test_arena_e2e` 43/2, `e2_references_nll` 26/1, `e1_or_adv` 26/1/2 ignored).
`dx2_lsp_gates` is 11/1 (`type_mismatch_code`) and was red before this window.

### 53.8 Residuals and queue

* The arena still infers less than the legacy analyzer about raw collections: it
  will not *deduce* an element type from usage the way legacy does, it demands
  the declaration. That is the fail-closed direction, so it stands, but the
  divergence is now a known accept/reject difference between the two engines and
  must be re-checked when the legacy path is retired (task #28).
* The arena's extern signature check compares `&مصفوفة<ت>` with the argument's
  array type without an auto-ref step; a value passed where a reference is
  declared is a type conflict rather than a borrow. Legacy never checked
  reference-ness here, so this strictness is new. Whether auto-ref at the extern
  boundary is a language feature or the caller must write the reference
  explicitly needs a decision before more typed-collection programs appear.
* The defined-default seeding is still name-based: a source binding is trusted to
  be zero-initialised because the IR prologue keys off the local's name.
  Temporaries stay strict. Making the prologue's decision an explicit MIR fact
  rather than a naming convention is the durable fix.
* The drop sweep recomputes the reaching-block set per sweep. It is linear and
  cheap next to the validator's old quadratic cost, but a cached per-function CFG
  is the right shape once the arena pipeline is the shipping one.
* Harnesses that build a `SemanticArena` must now be reviewed whenever a new
  backend call site appears; the rule ("interning arena == reading arena") is
  enforced by review, not by the type system. Encoding it in the API — e.g. a
  typed `ArenaTypes` token handed out by the analyzer — would make the throwaway
  arena impossible to construct.

## Continuation 54 — 2026-11-03: the raw-access guard was ported to the wrong arm, container elements resolved to `Unknown`, and one call site spoke twice

### 54.1 The hole, measured before the fix

Continuation 53 ported the Debt-002 raw-element-access guard into the arena and
pinned it with three unit tests. The tests passed. The gate did not fire on a real
program.

Probes in `.temp/probe54/`, run through the shipped CLI on both pipelines:

| probe | program | legacy | arena (before) |
|---|---|---|---|
| p5 | `متغير أ: مصفوفة<نص>` + `مصفوفة_احصل(أ, 0)` | REJECT — "مع عناصر تملك موارد" | **PASS** — "التحليل الدلالي (Arena) ناجح" |
| p6 | `متغير أ: مصفوفة<نص>` + `مصفوفة_عين(أ, 0, "س")` | REJECT — same wording | **PASS** |
| p7 | `متغير أ: مصفوفة` + `مصفوفة_احصل(أ, 0)` | REJECT — "نوع عنصر المجموعة غير معروف" | **PASS** |

The arena accepted every program the shipping path rejects. Continuation 53 closed
one class of "an authority that is not the authority"; this is the second class: an
authority that stays *silent* exactly where the legacy gate speaks.

### 54.2 Root cause one: the guard lived in the extern arm

The judgement was inserted inside the `ArenaTypeKind::UnsafeFunction(params,
ret_tid)` arm of `visit_call_expression`, on the reasoning that a user function
which happens to borrow the name must not be judged. Two measured facts break it:

* `SemanticArena` does not register the stdlib. `src/stdlib/مصفوفة.sha` declares
  `خارجي دالة مصفوفة_احصل(...)` / `مصفوفة_عين(...)`, the differential report prints
  `[UNSUPPORTED: new engine does not extract this fact] fn:مصفوفه_احصل`, the arena
  resolves the callee to `Unknown`, the arm never runs — for the only spelling of
  these calls that real programs use.
* In this language the *name* is the authority for what a call is.
  `ast_to_mir::builtin_runtime_name` maps `"مصفوفة_عين" | "مصفوفه_عين"` to
  `shahin_array_set` (and the read to `shahin_array_get`) by name alone, and the
  legacy gate this mirrors (`semantic::analyze_call_expression`, line 6871) matches
  the same normalized names. A call becomes raw element access if and only if the
  name matches, whatever the callee is declared to be — so judging it only in the
  extern arm misses every call the backend will still lower to raw access.

`normalize_arabic_name` folds `ه` (U+0647) into `ة` (U+0629), so both spellings
compare equal against the guard's literals; that was never the problem.

The guard is now `SemanticArena::check_raw_element_access_guard`, called in
`visit_call_expression` immediately after `arg_types` is collected — before the
callee's declared type is consulted. The evidence model is unchanged: an element
that is absent, `Unknown`, or a `TypeVar` is UNRESOLVED and is rejected *as
unresolved* (no violation claimed); a proven owning element is rejected with the
legacy sentence verbatim, so the two gates cannot disagree about the reason.

### 54.3 Root cause two: a container element could not name a user type

Hoisting the guard exposed a deeper defect immediately. `resolve_element_kind` —
the function that types the inside of `مصفوفة<..>`, `خيار<..>`, `نتيجه<..>` and
every collection annotation — ended in

```rust
Self::type_name_to_kind(elem.trim())
```

which is a static primitive table (`عدد`, `نص`, `منطق`, …). Any *user* type came
back `Unknown`, so `مصفوفة<نقطة>` — with `نقطة` declared two lines earlier — had no
element identity at all. That breaks acceptance in both directions: `Unknown` is
compatible with everything in `check_type_compatible`, so a wrong element type is
accepted silently, and a gate that fails closed on an unresolved element rejects a
program the shipping path accepts. Measured: p9 (`مصفوفة<نقطة>` + `مصفوفة_عين`) was
reported as "نوع عنصر المجموعة غير معروف" while legacy accepted it.

The fix consults the registry first, exactly as a bare annotation does through
`resolve_annotation_kind` → `resolve_named_type` (named types, then the type-param
scope, then the primitive table), and tries the normalized spelling too so a struct
declared with one ة/ه spelling resolves from the other. A name nothing has declared
still falls through to `Unknown`, which is the fail-closed answer.

With that in place the guard's element recursion is real: p10 (`هيكل شخص { اسم: نص }`
inside `مصفوفة<شخص>`) is now REJECTED because the element is a *proven* owning
struct, not because the arena is blind to it — and p9 (a struct of numbers only) is
accepted. That is the distinction the whole program has been chasing: judgement, not
ignorance, in either direction.

### 54.4 Root cause three: one call site, two identical sentences

`arena_diagnostics` reported the guard's message twice for a single call expression
— the analyzer's walk reaches the same node in more than one phase. The legacy
contract AO-E30003-DIAGNOSTIC-CONTRACT-01 exists precisely because per-call-site
duplication makes a diagnostic uncountable. `SemanticArena` now carries
`raw_access_guarded: HashSet<NodeId>` and emits once per site; measured after the
change, p5/p6/p7 each print one line.

### 54.5 Verdict matrix after the fix

| probe | shape | expected | arena (after) |
|---|---|---|---|
| p5 | `مصفوفة<نص>` raw read | REJECT, owning element | **REJECT**, one diagnostic |
| p6 | `مصفوفة<نص>` raw store | REJECT, owning element | **REJECT**, one diagnostic |
| p7 | bare `مصفوفة` raw read | REJECT, unresolved element | **REJECT**, one diagnostic |
| p10 | `مصفوفة<شخص>` (struct holds `نص`) | REJECT, owning element | **REJECT** |
| p9 | `مصفوفة<نقطة>` (struct of numbers) | ACCEPT at the guard | **guard silent** (see 54.7) |
| p8 | `مصفوفة<عدد>` typed read/write | ACCEPT | see 54.6 |

### 54.6 What p8 exposes: the declaration and the signature table disagree

p8 (a typed `مصفوفة<عدد>`, store then read) is accepted by legacy and rejected by
the arena with `UseAfterMove` on the array local. Neither verdict comes from the
guard. The stdlib declares `خارجي دالة مصفوفة_عين(م: مصفوفة, ...)` — **by value** —
while `builtin_registry::builtin_ownership_signatures()` registers the same name as
`[MutBorrow, Copy, Copy]`. The arena reads the declaration literally, so passing the
array moves it and the second use is a real use-after-move; legacy reads the
registry, which overrides the declaration. One of the two is wrong, and the honest
reading is that the *stdlib declaration* is the wrong one (`م` should be
`&مصفوفة`), with the registry quietly papering over it. This is the concrete cost of
task #40: the arena has no ownership-signature axis at all — `semantic_arena.rs`
contains zero references to `ParamOwnership`, `function_signatures`, or
`OwnershipSignatureMissing`, while every legacy call is judged through
`FunctionOwnershipSignature`. Until that is ported, the engine named "authority" by
E0.3.2-C models no call effects whatsoever.

### 54.7 Two divergences adjudicated as correct, not as bugs

* p6/p9 also reach `DBLFREE-R3` — a drop scheduled on storage the CFG proves was
  never initialized, because the array local is declared and never assigned. The
  runtime would survive it (`shahin_array_free(NULL)` returns; `free(NULL)` is a
  no-op) and the IR prologue zero-initializes named locals under continuation 32,
  so this is not a false reject of an unsafe program: the gate's own comment is the
  ruling — "the exemption is evidence of initialization, never an assumption about
  the runtime". Rust rejects the same program. Where the shipping path used to
  accept it, the stricter engine is right.
* p11 (`مصفوفة<نقطة> = مصفوفة_جديدة(4)`) is rejected by both paths, for different
  reasons: legacy maps a bare `مصفوفة` to `Array(Number)` while the arena makes it
  `Unknown`, because the stdlib allocator returns an *untyped* array. Same verdict,
  two different facts — and the arena's sentence prints `Array(TypeId(0), None)` to
  the user. The type-id leak and the bare-`مصفوفة` default are recorded as
  residuals; neither is a soundness hole.

### 54.8 What the full-suite sweep found: legacy never checked loop bodies

The post-fix suite (`.temp/suite54`, run per target) showed three regressions
against `.temp/suite53baseline`: `c_comprehensive` 9/0 → 7/2
(`c_comprehensive_06_sort_search`, `c_comprehensive_09_full_program`) and
`arena_nll_partial_drop_coverage` 3/0 → 2/1. They are not the same defect.

The two `c_comprehensive` failures are **not** false rejects. Their fixtures
declare `دالة فرز_اختياري(مصفوفة: مصفوفة)` and call `مصفوفة_احصل`/`عين` inside
`بينما`. Normalization turns `بينما` into `LoopExpression`, and the legacy
analyzer's entire handling of it is:

```rust
fn analyze_loop_expression(&mut self, _expr: &crate::ast::LoopExpression) -> ShahinType {
    ShahinType::Unknown
}
```

— the body is never visited. Measured directly: the same statement at function
top level is REJECTED by legacy (p21/p22), inside a `بينما` body it is accepted
(p23/p25/p26). The fixtures were green because the code was unchecked, not
because it was safe; the arena conversion keeps structured loop bodies and
checks them, which is exactly the authority E0.3.2-C asks for. The fixtures now
declare `مصفوفة<عدد>` on the array parameter (p27: both paths ACCEPT), which is
the truthful program: the sort operates on numbers.

`arena_nll_partial_drop_coverage` fails on a different assertion —
`branch_maybeinit_controlled_rejection` asserts that no fresh `output.exe`
exists in the CWD (`mtime < now − 5s`). That is the known shared-CWD/mtime
flake, not this axis: the MaybeInit verdict and exit code assertions that
precede it pass. Re-run in isolation to confirm.

### 54.9 The store guard then exposed a missing typing rule

With the element declared, `مصفوفة_عين(م, خ1, مصفوفة_احصل(م, أصغر))` was still
rejected as "مع عناصر تملك موارد". Cause: `builtin_return_type_name("مصفوفة_احصل")`
is `unknown` (the element is not in the name), so the nested read's node type
was Unknown and the store guard fails closed on the value — even though the
read provably produces the `عدد` element.

`infer_raw_read_result_type` now gives a raw read the collection's element
type, limited to elements that own nothing (`kind_needs_drop_at_id == false`).
That is the builtin's contract (`shahin_array_get` returns the slot); under a
Copy element the typed result cannot introduce drop semantics raw access does
not have. Unknown/owning elements stay Unknown for the guard to judge.

### 54.10 Residuals

1. Task #40: port the ownership-signature call axis (`ParamOwnership` / E30010) into
   the arena. Nothing else in this area can be finished coherently before it,
   because the engine cannot yet express what a call does to its arguments.
2. Task #39: stdlib extern authority. Imported `خارجي` declarations are not externs
   in the importing scope on *either* path, so `مصفوفة_عين` is callable outside
   `غير_آمن` everywhere, and the stdlib's own parameter types (`م: مصفوفة`, bare)
   arrive as `Unknown`. The sound half of the fix (unsafe across imports) has a
   corpus-wide blast radius and needs safe wrappers in the stdlib first.
3. Dictionary ownership: the runtime owns its values (`shahin_dict_add_owned`
   consumes; `shahin_dict_get` returns an interior pointer; `shahin_dict_delete`
   drops the value), `builtin_registry` has no `قاموس_*` rows, and `ownership_gate.rs`
   has zero references to `shahin_dict`. On the shipping path any user extern of
   these names stops at E30010 (fail-closed, but the surface is unusable); on the
   arena path it passes unjudged. Registering `قاموس_احصل` as returning an owned `نص`
   would be a lie — it needs the borrowed-result authority that
   `shahin_array_element_handle` already provides for arrays.
4. Diagnostic quality: zeroed spans inside `UseAfterMove { … Span { line: 0 } … }`
   sentences, and `Array(TypeId(0), None)` printed to users.
5. The arena still models no stdlib fact (functions and trait impls are MISSING in
   the differential report), which is the same registration gap as 54.6.

### 54.11 Why the stdlib gap exists at all (measured, for task #39)

`stdlib_loader::load_stdlib` returns `combined_source = user_source`: the library
files are checked for existence and listed ("تم تحميل: …"), but **not merged**.
The only channel that carries stdlib declarations into an analyzer is
`get_stdlib_header` → `SemanticAnalyzer::with_stdlib(stdlib_header)`, which the
arena path never calls. So on the arena path the prelude exists only as the
builtin name table in `builtin_registry`, with no declarations, no signatures and
no ownership modes — which is exactly why the guard's `UnsafeFunction` arm was
dead (54.2) and why the arena cannot type a raw read (54.9). Any decision about
the `غير_آمن` boundary across imports must first put the stdlib declarations on
the arena's input path, and that is a separate, measurable change: it will move
verdicts wherever a stdlib signature is stricter than the builtin table.

## Continuation 55 — 2026-11-03: the arena learned what a call does to its arguments

### 55.1 The hole, measured on both sides

Continuation 54 ended with p8 as the concrete witness of the missing axis: a
typed `مصفوفة<عدد>` written with `مصفوفة_عين` and read with `مصفوفة_احصل` was
accepted by legacy and rejected by the arena with two `UseAfterMove` sentences
on `ا` (`.temp/probe54/p8_arena.txt`). The cause was structural: the arena had
no ownership-signature axis at all, so `OwnershipPass` moved every non-Copy
call argument. `مصفوفة_عين` is `[MutBorrow, Copy, Copy]` in the shared builtin
registry; the arena never read that table at the call site.

After this continuation, the same program through `--arena --stop-after mir`:

```
✅ التحليل الدلالي (Arena) ناجح!
✅ تم توليد 1 دالة MIR من Arena
```

— zero ownership diagnostics (`.temp/probe55/p8.arena.out`). The link step is
the known `A:\Temp` environmental failure, not a verdict.

Silence alone would not prove a real axis. A second probe holds a shared borrow
of `أ` live and calls a `&متحرك` parameter:

```
- لا يمكن الاستعارة المتغيرة: MutBorrowWhileSharedBorrow { variable: "ا", ... }
```

(`.temp/probe55/mut_conflict.arena.out`). The axis creates genuine borrows, not
a blanket "do nothing".

### 55.2 One derivation rule, two consumers

The legacy rule lived in `SemanticAnalyzer::derive_param_ownership_from_str`.
It now lives once, as `ParamOwnership::from_type_annotation` in
`src/ownership.rs`; the legacy function delegates to it and the arena calls the
same function. `&mut ` / `&متحرك ` → MutBorrow, `&` → Borrow, a primitive /
`نص` / `مؤشر` name → Copy, anything else → Move.

The spellings `فراغ`, `مؤشر`, `Pointer` and `pointer` are classified Copy. This
is metadata only: Move and Copy have the same (no-op) argument effect under
ADR-OWNERSHIP-ARGUMENT-TRANSFER-01, so no verdict moved. Two unit tests in
`semantic::tests` pin the pointer spellings.

### 55.3 The axis, end to end

`SemanticArena` now owns the table:

* `ownership_signatures: HashMap<SymbolId, Vec<ParamOwnership>>` — populated
  for every builtin from `builtin_registry::builtin_ownership_signatures()`
  (the SSOT; `all_builtins()` is derived from it, so a callable without a mode
  list cannot exist), and for every top-level `FunctionDeclaration` (generics
  included) and `ExternStatement` from the parameter annotation text.
* `declared_function_symbols` + `ownership_signature_reported` +
  `validate_ownership_signatures()` — the whole-program registration check.
  A declared name without a signature would be `E30010`
  (`error_codes::OWN_MISSING_SIGNATURE`) with the exact legacy sentence,
  once per name (`AO-E30003-DIAGNOSTIC-CONTRACT-01`). It is a structural
  guard: registration is unconditional, so a valid program cannot fire it; the
  invariant test (55.6) pins coverage instead.
* `pub fn ownership_signature(&self, name) -> Option<&[ParamOwnership]>`.

`OwnershipPass` consumes it through `set_ownership_signatures`. The CLI
(`main.rs`, the `--arena` phase) and the LSP (`lsp/lint.rs`) wire it from
`sema.ownership_signatures.clone()`. `None` (the default) preserves the
historical move-everything behavior for harnesses that construct the pass
directly.

At a call site the pass visits the callee and every argument first (reads),
then, when the callee has a signature:

* `Borrow` / `MutBorrow` — for a bare `Identifier` argument only, create the
  shared / mutable borrow, remember the `borrow_id`, and after the argument
  loop end exactly those ids at the call's location. A holder's own borrow is
  never ended by a call that merely borrows the same local.
* `Move` / `Copy` — no effect. A by-value argument is a read of caller memory
  and the lowered operand stays `Copy` (ADR-OWNERSHIP-ARGUMENT-TRANSFER-01).
* No entry for the callee — no invented effect. The whole-program check owns
  the missing-signature report; the call site stays silent.

### 55.4 What the axis deliberately does not claim

* **By-value is a read.** Passing a struct/array to a `Move` parameter never
  consumes the caller's local; the later real assignment does.
* **Compound arguments are their own visit.** `&س` and `ن.ح` are not judged
  again at the call site, matching the legacy contract byte-for-byte.
* **Unwired harnesses keep pre-axis behaviour.** 30+ integration targets and
  the frozen-contract guardrail `ownership_guard` construct the pass without
  the axis. Their expectations are unchanged by design; the certification gap
  that implies is recorded in 55.7.
* **No return ownership.** Legacy sets `Move` only on extern returns and never
  consults it for arguments; the arena models exactly the same surface.

### 55.5 Evidence

| Check | Result |
|---|---|
| p8 through `--arena` | arena semantic OK, **0 ownership diagnostics** (was 2 `UseAfterMove`) |
| `&متحرك` call vs live shared borrow | **rejected** — `MutBorrowWhileSharedBorrow { variable: "ا" }` |
| `cargo test --lib` | **1957 passed / 0 failed / 7 ignored** |
| `tests/ownership_signature_axis.rs` | **9 passed / 0 failed** (new) |
| 29 OwnershipPass-constructing targets | all unchanged; the 7 red targets are **identical to the continuation-54 baseline** (`new = base` in `.temp/agg55.txt`: `e1_or_adv` 26/1/2, `sh_ownsec_01_adversarial` 34/2, `sh_audit_e4_control_flow` 1/1, `ownership_r4_gates` 13/2, `ownership_r3b` 17/1, `ownership_edge_cases` 31/1, `e2_references_nll` 26/1) |
| Corpus gate (`compiler/combined.sha --stop-after mir --dump-gate-report`) | **Accept**, `moves_classified=41 false_move=0 false_copy=0 drop_sites_checked=191 dblfree_sites_checked=324`, all gap/violation counters 0 — identical to continuation 41/54 |
| Full isolated suite | `.temp/suite56`; see 55.8 |

### 55.6 The test cells

`tests/ownership_signature_axis.rs` mirrors production wiring and pins both
sides of the fence:

1. `p8_mut_borrow_builtin_does_not_move_the_array` — wired: accepted.
2. `p8_unwired_axis_keeps_the_historical_move` — sensitivity guard: the
   pre-axis path still produces `UseAfterMove`, so cell 1 is testing the axis
   and not a vacuous harness.
3. `by_value_struct_argument_is_a_read_on_the_arena_path`.
4. `by_value_argument_does_not_block_a_later_real_move`.
5. `mut_borrow_parameter_conflicts_with_a_live_shared_borrow` — the axis
   creates a real borrow.
6. `shared_borrow_parameter_coexists_with_a_live_shared_borrow`.
7. `call_scoped_borrow_ends_at_the_call` — a later `&متحرك` call is legal, so
   the borrow does not leak past its call.
8. `declared_functions_are_all_registered` — no `E30010` for declared
   functions.
9. `every_builtin_has_an_ownership_signature` — builtin-table SSOT.

### 55.7 Residuals and queue

1. **Task #39 — stdlib extern authority.** `مصفوفة_عين` is still declared
   `(م: مصفوفة, ...)` by value in `src/stdlib/مصفوفة.sha`; the axis follows the
   builtin registry (as legacy does), so the declaration and the registry still
   disagree in text. The declaration fix and the `غير_آمن` boundary across
   imports are one change and need safe wrappers first.
2. **The certification guardrail is not on the axis.** `ownership_guard`
   (`#[cfg(test)]`, frozen-contract INV-* cells) builds the pass without
   signatures. Wiring it would flip expectations from the pre-axis contract
   and needs adjudication against ADR-OWNERSHIP-ARGUMENT-TRANSFER-01; until
   then its certificate covers the engine minus call effects.
3. **`--arena` does not fail closed on phase errors (pre-existing).** The CLI
   prints `OwnershipPass` diagnostics and `arena_to_mir` errors but only gates
   on MIR validation / `--verify`. The default (legacy) path enforces. This is
   a fail-open in the experimental arena CLI, recorded for the fail-closed
   queue rather than patched here (it changes the exit contract of every
   `--arena` invocation).
4. **`E30010` is structural today.** Every top-level declaration is registered
   in the same pass that records the name, so the check cannot fire without a
   private-API break; cell 8 pins the invariant. The sentence and the once-per-
   name set remain in place for the day a new declaration host is added.
5. **Compound call arguments.** `&س` / `ن.ح` are left to their expression
   visits (legacy parity); a borrowed *field* passed to a borrow parameter is
   not separately judged at the call site.
6. **Dictionary ownership** and **diagnostic span quality** remain as recorded
   in 54.10 (items 3 and 4).

### 55.8 Full-suite A/B (`.temp/suite56` vs `.temp/suite55`, per target, isolated)

| Metric | Baseline (`.temp/suite55`) | After (`.temp/suite56`) |
|---|---|---|
| entries with a result | 192 (191 targets + lib) | 192 |
| passed | 3751 (raw 3749, plus the two documented flakes re-run green) | **3760** (+9 = the new axis cells) |
| failed | 87 (raw 89) | **87** |
| ignored | 23 | 23 |
| failing targets | 31 | **31** |
| newly red | — | **none** |
| newly green | — | `arena_nll_partial_drop_coverage`, `codegen_field_string_owner` (the two continuation-54 environmental flakes) |
| missing targets | — | none |

Every still-red target has an identical count to the baseline (`dx2_lsp_gates`
11/1, the `e15`–`e18` generic/monomorphisation family, `e3_g*` pattern family,
`golden_test` 1/2, `mfc_a1`–`a4`, `test_arena_e2e` 43/2, the ownership family
`edge_cases` 31/1, `r3b` 17/1, `r4_gates` 13/2, `sh_ownsec_01` 34/2,
`sh_audit_e4` 1/1, `ownership_signature_key_cells` 3/2). No target changed
verdict in either direction except the two environmental recoveries.

Raw aggregate: `.temp/agg56.txt`.

### 55.9 Queue after 55

1. **Task #39** (stdlib extern authority / `غير_آمن` across imports) is now the
   only item that blocks stdlib-level soundness; 55.7.1 explains why the axis
   did not close it.
2. **Task #36** (P1 benchmark harness) is unchanged.
3. **Task #28** (interprocedural / container ownership) continues; its call
   facts can now rely on a real call axis instead of assuming every argument
   is a transfer.
4. The fail-closed gap in 55.7.3 (`--arena` prints but does not stop on
   ownership/MIR-generation errors) is queued as a separate exit-contract
   change; the default path already fails closed.

## Continuation 56 — 2026-11-03: `--arena` stops when the ownership phase stops

### 56.1 The hole, measured

Continuation 55 wired the call axis into `OwnershipPass` and made the arena
the semantic authority, but left one asymmetry with the default pipeline:
`main.rs` printed the ownership diagnostics and then continued. The gate that
follows (`check_arena_borrow_conflicts`) does not carry every call-scoped
borrow, so the two instruments disagreed and the weaker one won.

Measured (`.temp/probe55/mut_conflict.sha`, a `&متحرك عدد` call while a shared
borrow of the same local is live):

```
⚠️  نتائج تحليل الملكية:
  - لا يمكن الاستعارة المتغيرة: MutBorrowWhileSharedBorrow { variable: "ا", ... }
```

and then the compiler continued to MIR, LLVM and the link step. The same
program on the default path exits 1 in the analyzer. `--arena` accepted a
program the borrow checker had just rejected.

### 56.2 The exit contract

`src/main.rs`, `--arena` path, after the ownership diagnostics print:

```rust
// AO-ARENA-OWNERSHIP-FAIL-CLOSED-01
if !ownership.valid() && !use_force {
    eprintln!("❌ فشل تحليل الملكية (Arena). استخدم --force للتجاهل والاستمرار.");
    std::process::exit(1);
}
```

and after the Arena-AST → MIR error report:

```rust
// AO-ARENA-OWNERSHIP-FAIL-CLOSED-01
if !arena_mir_errors.is_empty() && !use_force {
    eprintln!("❌ فشل تحويل Arena AST إلى MIR. استخدم --force للتجاهل والاستمرار.");
    std::process::exit(1);
}
```

The second gate closes the sibling hole: a generation error means the MIR
handed to the gate and the backend is incomplete. `--force` keeps the
pre-existing diagnostic-only behaviour, matching every other gate.

### 56.3 Adjudicated test contract

`tests/arena_nll_borrow_conflict.rs::arena_double_mutable_borrow_fails_nll`
asserted on the later arena-NLL sentence (`NLL validation failed`). The
ownership phase is the borrow checker and now stops first, so that sentence is
not reached for a double mutable borrow. The cell was renamed
`arena_double_mutable_borrow_fails_borrow_check`; its contract is now "a
borrow-check rejection, never a gate/backend misclassification", accepting
either sentence and still forbidding `Backend error`. No assertion was
weakened: the exit code must still be non-zero.

### 56.4 Evidence

| Level | Evidence | Result |
|---|---|---|
| CLI (legacy) | `.temp/probe56/p8.sha`, `arg_read.sha` | reach codegen; the only failure is the `A:\Temp` environment |
| CLI (arena) | `mut_conflict.sha`, `double_mut.sha` | exit 1 with the fail-closed sentence before MIR |
| Test | `arena_nll_borrow_conflict` | 2 passed |
| Test | `arena_projected_borrow_boundary`, `..._provenance`, `b6_arena_gate_report`, `d2_projected_operand_backend` | 2/1/3/2 passed |
| Test | `e2e_execution_sweep` | 3 passed, 2 ignored |
| Test | `ownership_signature_axis` | 9 passed |
| Suite A/B | `.temp/suite56` → `.temp/suite57`, 193 targets | 3760 passed / 87 failed / 23 ignored, **identical**; `NEWLY_RED=[]` |

`suite56` was the pre-change baseline; the run is the same isolated
one-target-at-a-time harness used for Continuation 55, including
`quality_million_fuzz` (10M programs, no ICE).

### 56.5 Residuals

1. `--stop-after mir` is still ignored on the `--arena` path (pre-existing;
   only the legacy path honours it). It is not a correctness gate — the
   pass gates above run before codegen — but it makes arena probes link.
2. The arena still ignores `ImportStatement` (see 56.7). A program that calls
   an imported symbol fails closed with `متغير غير معرّف`, which is safe but
   the wrong diagnosis.
3. The `ownership_guard` frozen-contract harness still builds `OwnershipPass`
   without the signature axis (documented in 55.7).

### 56.6 Handoff measurement for Task #39 (stdlib extern authority)

Read-only classification of the nine auto-loaded stdlib files
(`.temp/probe57/extern_authority.txt`), with lexer folding applied:

* **128** `خارجي` declarations in total.
* **17** are already registered builtins.
* **27** have BOTH a lowering mapping (`ast_to_mir::builtin_runtime_name`) and a
  definition in `src/qamar/runtime.c`, but **no ownership signature** — the
  legacy path rejects every call with E30010 and the arena reports
  `متغير غير معرّف`. Measured with `رياضيات_جيب` and `نص_ابحث`.
* **84** have no lowering mapping at all (`مصفوفة_كبر`, `مصفوفة_أزل`,
  `نص_تقسيم`, …). They are not executable by the current backend, so
  registering them would promise an operation that cannot be delivered.

Of the 27, 20 are safe to authorize now (strings, math, time, random) and 7
are deliberately excluded: `نص_حرر` / `مصفوفة_حرر` (release entry points with
no front-end release model — registering them would turn E30010 into a
potential silent use-after-free if the MIR release axis stopped recognising
the symbol) and the five `قاموس_*` entry points (no lowering for
`قاموس_حرر`; a registered dictionary API would leak by construction until
Task #28/D models the container).

Also measured: an imported `خارجي` loses its unsafe boundary. A two-file
program (`.temp/probe57/imp/`) calling an extern declared in the imported
module compiles with exit 0, while the same extern in the same file is
rejected with E20004. The import copy carries `(name, params, return)` but
re-types the callee as a plain `Function` and does not add the name to
`extern_functions`.

### 56.7 Queue after 56

1. **Task #39, first slice** — register the 20 runtime-backed stdlib functions
   in the shared registry (ownership signatures + return types; legacy and
   arena read the same table), pin them with a new test file, and carry
   extern-ness across imports so the `غير_آمن` boundary survives.
2. **Task #39, second slice** — the unsupported boundary: the 84 declarations
   have no backend. Either implement the missing runtime entry points or stop
   advertising the declarations; do not register names the backend cannot
   lower.
3. **Task #28 / plan D** — dictionary ownership, including its release
   entry point, after which the five `قاموس_*` names can be authorized.
4. **Task #36** (P1 benchmark harness) is unchanged.
5. Arena import support (or an explicit fail-closed diagnostic) remains a
   documented residual; it is not an ownership gate.

## Continuation 57 — 2026-11-03: the safe stdlib call surface and the module boundary

### 57.0 The gap

Continuation 56.6 measured 128 `خارجي` declarations in the nine auto-loaded
stdlib files. 27 of them had BOTH a lowering mapping
(`ast_to_mir::builtin_runtime_name`) and a real definition in
`src/qamar/runtime.c`, yet **every one was unusable**:

* legacy pipeline: `E30010` — "توقيع الملكية مفقود للدالة ...";
* arena pipeline: `متغير غير معرّف: ...`.

The front end could not distinguish "caller typo" from "stdlib operation the
backend can execute". The same measurement found that an imported `خارجي`
lost its `غير_آمن` boundary: the import copy carried `(name, params, return)`
and re-typed the callee as a plain `Function`; the module boundary silently
removed a safety requirement (measured exit 0 in `.temp/probe57/imp/`).

### 57.1 Change A2 — one authority for the safe half

`src/builtin_registry.rs` now registers 20 runtime-backed stdlib functions in
the same tables the front end already treats as SSOT:

* ownership signatures (`builtin_ownership_signatures`): string readers and
  transforms are `Copy` (a by-value call is a READ, ADR-OWNERSHIP-ARGUMENT-
  TRANSFER-01); math/random/time arities match `runtime.c`;
* return types (`builtin_return_type_name`), including the folded spellings the
  lexer emits (`رياضيات_ادني`, `نص_الي_عشري`, `عشوائي_بذره`, …).

A new lowering alias in `src/ast_to_mir.rs` makes `نص_إلى_عشري` reachable:
the table previously carried only the canonical hamza spelling, but the lexer
folds call sites to `نص_الي_عشري`, so the canonical-only entry could never
match (`builtin_runtime_name_exact`). The test
`stdlib_authority_axis::folded_spellings_resolve_too` pins both directions.

Deliberately excluded from registration, with the measured rationale in the
registry comment:

* `نص_حرر` / `مصفوفة_حرر` — release entry points; the front end has no release
  model, so registering them as ordinary calls could turn a rejection into a
  use-after-free;
* the five `قاموس_*` names — no container ownership / release model yet
  (Task #28).

### 57.2 Change A4 — the extern boundary survives imports

The first attempt tried to copy extern-ness inside the
`for_each_function` loop. That loop can never see an extern:
`analyze_extern_statement` registers the return type, the `UnsafeFunction`
scope entry and the `extern_functions` name, but NOT a function-registry
entry (an extern has no body), so `for_each_function` iterates only real
functions. The fix copies the boundary explicitly:

1. collect `import_analyzer.extern_functions` ∩ `public_symbols`;
2. mark each name in `self.extern_functions` (the set the call gate at
   `analyze_call_expression` consults);
3. re-`define` the callee as `UnsafeFunction(params, return)` and copy its
   return type, so arity/return typing match the declaration.

The imported source is parsed with the stdlib header prepended, so that set
also contains every stdlib prelude extern. Copying them all would make ANY
import silently require `غير_آمن` for ordinary stdlib calls — measured
`E20004` on `نص_ابحث` in `.temp/probe58/main_after_import.sha`. The fix
therefore re-parses only the imported file's own text and intersects:
only the module's OWN `خارجي` declarations cross the boundary.

### 57.3 Evidence

| Level | Witness | Result |
|---|---|---|
| Registry axis | `stdlib_authority_axis` (6 cells) | 6 passed |
| Import boundary | `extern_import_boundary` (5 cells) | 5 passed |
| `--arena` fail-closed | `arena_nll_borrow_conflict` (3 cells) | 3 passed |
| CLI legacy | `.temp/probe58/stdlib_runtime.sha` | prints `4`, `0.000000`, `2.500000` |
| CLI arena | same file, `--arena` | identical output |
| Import boundary reject | `.temp/probe58/main_ext.sha` (prelude present) | exit 1, E20004 |
| Import boundary accept | `extern_import_boundary::imported_extern_call_inside_unsafe_is_accepted` | exit 0 |
| Prelude stays safe | `.temp/probe58/main_after_import.sha` | exit 0, no E20004 |
| Return typing | `.temp/probe58/main_ret.sha` (`-> عشري`) | `call double`, exit 0 |
| Same-file extern | `.temp/probe57/imp/same.sha` | exit 1, E20004 (unchanged) |
| Arena import | `.temp/probe58/main_ret.sha --arena` | fail-closed `متغير غير معرّف` |
| Suite A/B | `.temp/suite57` → `.temp/suite58`, 194 targets + lib | 3772 passed / 87 failed / 23 ignored vs base 3760 / 87 / 23; `NEWLY_RED=[]`, `NEWLY_GREEN=[]`, `MISSING_IN_NEW=[]`, 31 red targets = the baseline red set |

The +12 passed are this slice's new axis cells (`stdlib_authority_axis` 6,
`extern_import_boundary` 5, `arena_nll_borrow_conflict` +1); every pre-existing
red kept its exact pass/fail counts, and the only target whose totals moved is
`arena_nll_borrow_conflict` (2 → 3, the added cell).

The runtime probe is the end-to-end witness that the registry entry, the
lowering mapping and `runtime.c` agree: `نص_ابحث("مرحبا", "ح")` returns the
byte index 4 in both pipelines.

### 57.4 Residuals

1. `--stop-after mir` is still ignored on `--arena` (pre-existing).
2. The arena still ignores imports; an imported symbol fails closed with
   `متغير غير معرّف`. Safe, but the wrong diagnosis (see 57.5).
3. The second #39 slice is still open: the remaining 91 declarations
   (84 with no lowering + 7 deliberately unregistered) report `E30010`
   (legacy) or `متغير غير معرّف` (arena). Both are fail-closed, but neither
   says "this stdlib operation is not supported by this build". Measured:
   `.temp/probe58/no_runtime/repeat.sha` → legacy E30010, arena undefined.
4. **Newly measured hole after the import fix**: the import copy of ownership
   signatures still takes every public signature from the prepended stdlib
   header, not just the imported file's own declarations. After ANY import,
   the 91 unauthorized names therefore HAVE a signature and the E30010
   boundary stops firing: `.temp/probe58/no_runtime/repeat_after_import.sha`
   compiles with exit 0 and emits `call i8* @w_x646x635_...` — a mangled
   symbol with no definition (late linker failure). `نص_حرر` after an import
   is caught by the MIR release axis (`DBLFREE-RELEASE-R1`) instead of the
   authorization boundary, which is defence in depth but the wrong gate.
   The fix must restrict the signature/return-type copy to the file's own
   declarations, exactly like the extern-name copy above.
   Re-measured on a hermetic prelude for the second slice (`نص_ابحث` /
   `نص_كرر` / `نص_حرر` declared, one plain public import): exit **0**, and
   `.temp/probe59/out_before.txt:189` emits
   `call i8* @w_x646x635_x643x631x631(i8* %strdup_arg_1, i64 3)` — the folded
   codepoint mangling of `نص_كرر`, with no definition in `runtime.c`. The
   surface count recomputed from the nine auto-loaded files and the registry
   table agrees with 57.0: **128** declared externs, **37** registered
   (`builtin_registry::is_builtin`), **91** unsupported — 7 of them lowerable
   (`قاموس_*` ×5, `مصفوفة_حرر`, `نص_حرر`) and held back until #28 gives them a
   release model, 84 with no lowering at all.
5. Import paths still resolve relative to the process CWD, not the importing
   file (pre-existing; it made the first probe of 57.2 misleading and is now
   recorded).

### 57.5 Queue

1. **#39 second slice** — truthful unsupported-operation boundary, including
   the import-authority leak measured in 57.4.4. Design: the authority is
   `builtin_registry::is_builtin` itself; every declared stdlib extern that is
   not registered is unsupported by this build. Report it with a dedicated
   coded diagnostic on both pipelines instead of E30010 / undefined, and copy
   only the imported file's OWN signatures/return types. No hardcoded 84-name
   list, so the boundary cannot drift.
2. **#28 / plan D** — dictionary ownership and release; then the five
   `قاموس_*` names can be registered.
3. **Plan C** — `ownership_guard` on the axis; **plan E** — real spans.
4. **#36** — P1 benchmark harness.

## Continuation 58 — 2026-11-03: an import handed the main unit the whole prelude, and 91 unimplemented stdlib declarations finally said what they are

### 58.0 The two gaps

57.4.4 recorded a hole opened by the first #39 slice: the imported file is
analyzed **on top of the stdlib prelude**, and the import path copied the
sub-analyzer's ownership-signature and return-type tables wholesale into the
main unit. Consequence: after any `استورد`, all 128 prelude declarations had a
signature, so the boundary that rejects an unauthorized call stopped firing for
the 91 names this build does not implement.

Re-measured on a hermetic prelude (`نص_ابحث` registered, `نص_كرر` and `نص_حرر`
declared but not implemented, one plain public import):

| Witness | Before | After |
|---|---|---|
| `.temp/probe59/main.sha` (import + `نص_كرر`) | **exit 0**, IR emits `call i8* @w_x646x635_x643x631x631(i8* %strdup_arg_1, i64 3)` (`out_before.txt:189`) — a symbol with no definition, deferred to the linker | **exit 1**, rejected before lowering |
| `.temp/probe59/nomain.sha` (no import, legacy) | exit 1 but `E30010 توقيع الملكية مفقود` — claims a compiler registration bug | exit 1, `E20024` |
| same, `--arena` | exit 1 but `متغير غير معرّف: نص_كرر` — claims the name does not exist | exit 1, `[E20024]` same sentence as legacy |

The surface was then counted rather than assumed: **128** `خارجي` declarations
across the nine auto-loaded files, **37** of them registered in
`builtin_registry`, **91** unsupported. Of the 91, exactly **6** already have
both a lowering mapping and a `shahin_*` definition in `src/qamar/runtime.c`
(`قاموس_جديد`, `قاموس_احصل`, `قاموس_احذف`, `قاموس_موجود`, `قاموس_عدد`,
`مصفوفة_حرر`), and they are held back until #28 gives containers and releases an
ownership model; the remaining **85** have no lowering at all
(`.temp/probe59/classification_v2.txt`, `.temp/probe59/candidates_v2.txt`).
A spelling divergence found on the way: the prelude declares `قاموس_أدرج` while
the lowering only knows `قاموس_أضف`, so the declared name matches no Rust site at
all — the honest classification reports it unsupported, which is correct today
but will need reconciling when #28 registers the dictionary surface.

### 58.1 Change B1 — the import boundary is the file's own declarations

`SemanticAnalyzer::file_declared_names` (`src/semantic/mod.rs`) parses the
imported source **without** the prepended header and returns the names the file
declares itself (extern, function, struct, enum, trait, type alias) plus the
extern subset. Every copy loop in `analyze_import_statement` is now filtered by
that set: the function registry, the extern/`غير_آمن` surface, ownership
signatures, structs, enums, generic functions, generic structs, struct methods
and return types.

The `AO-IMPORT-AUTHORITY-SCOPE-01` comment records why the filter cannot be
dropped: the sub-analyzer's tables are not the module's surface, they are the
module **plus** the prelude, and the two are indistinguishable inside it.

### 58.2 Change B2 — the unsupported half gets its own code

`src/stdlib_authority.rs` (new, wired in `src/lib.rs`) derives the unsupported
set from two authorities that already exist: the loaded prelude text and
`builtin_registry::is_builtin`. Registering a function therefore moves it to the
supported half in the same edit that gives it a lowering and a runtime
definition — no name list to drift.

* New code `SEM_UNSUPPORTED_STDLIB = ErrorCode::semantic(24)` → renders
  **E20024** (first unused number in the E2xxxx space: semantic 1-14, 18, 20-23
  and type_error 1-17, 100-164 are taken).
* New `SemanticErrorType::UnsupportedStdlibOperation`, mapped in `add_error` and
  given an entry in `error_reporter` (`E024`, "عملية غير مدعومة من المكتبة
  القياسية").
* Legacy: the per-call missing-signature branch now asks
  `is_unsupported_stdlib_name` first. A name the prelude declares gets E20024;
  a name nothing declares keeps the documented `E30010` contract from
  `AO-E30003-DIAGNOSTIC-CONTRACT-01`, and the whole-program
  `validate_ownership_signatures` site is untouched.
* Arena: `SemanticArena::set_stdlib_prelude(header)` + `error_coded`; both
  undefined-identifier arms of `visit_identifier` classify first, so the arena
  and the legacy path emit the same sentence for the same name.
* Wiring: `src/main.rs` hands the header to the arena at both construction
  sites (the shadow/arena engine and the production legacy+arena pair), cloning
  it before `with_stdlib` consumes it.

The arena pipeline still does not analyze imports (residual), and it ignores
`--stop-after`: `--arena` on a *valid* program runs to completion and the
process exit code becomes the program's own (`نص_ابحث("abc","b")` → 1). That is
pre-existing behaviour, recorded in 57.4.1, and the new test cells assert
rejections rather than exit-0 on the arena path.

### 58.3 Evidence

| Level | Witness | Result |
|---|---|---|
| Unsupported boundary | `stdlib_unsupported_boundary` (7 cells, new) | 7 passed |
| Authority derivation | `shahin --lib` unit cells in `stdlib_authority` | 2 passed |
| Import boundary (slice 1) | `extern_import_boundary` (5) | 5 passed |
| Registry axis (slice 1) | `stdlib_authority_axis` (6) | 6 passed |
| `--arena` fail-closed (slice 1) | `arena_nll_borrow_conflict` (3) | 3 passed |
| IDE/name-resolution targets | `dx5_definition_probes` 17, `dx6_reference_probes` 17, `dx7_rename_probes` 16, `audit_independent` 1 | 51 passed |
| Leak witness, after | `.temp/probe59/out_after_leakfix.txt` | exit 1, E30010 restored, no `@w_x646x635` |
| Legacy diagnosis | `.temp/probe59/out_unsup_legacy.txt` | exit 1, `[errorE20024]` |
| Legacy + import diagnosis | `.temp/probe59/out_unsup_import.txt` | exit 1, `[errorE20024]` |
| Arena diagnosis | `.temp/probe59/out_unsup_arena.txt` | exit 1, `[E20024]`, no `متغير غير معرّف` |
| Unknown name preserved | `.temp/probe59/out_unk.txt` | exit 1, `E30010`, no E20024 |
| Registered name preserved | `.temp/probe59/out_reg.txt` | exit 0, no E20024 |
| Suite A/B (slice 2) | `.temp/suite58` → `.temp/suite59`, 195 targets + lib | 3781 passed / 87 failed / 23 ignored vs base 3772 / 87 / 23; `NEWLY_RED=[]`, `NEWLY_GREEN=[]`, `MISSING_IN_NEW=[]`; the 31 red targets are exactly the baseline red set; `+9 passed` = the 7 new boundary cells + 2 `stdlib_authority` lib cells |

### 58.4 Residuals

1. The 85 stdlib declarations with no lowering remain unsupported. Authorizing
   them is a runtime implementation effort, not an ownership-model gap; the
   boundary now says so instead of failing them closed under a wrong diagnosis.
2. The 6 names that are already implemented end to end (`قاموس_*` ×5,
   `مصفوفة_حرر`) stay unregistered until #28 gives containers and releases an
   ownership model.
3. The arena still ignores `استورد` (fail-closed) and ignores `--stop-after`.
4. `stdlib_authority::unsupported_declarations` re-parses the header once per
   analyzer; the result is cached in the analyzer, so the cost is one parse, but
   the arena and the legacy analyzer each hold their own copy.
5. Import paths still resolve against the process CWD (57.4.5).

### 58.5 Queue

1. **#28 / plan D** — container and release ownership; then register the six
   names that are already implemented end to end (`قاموس_*` ×5, `مصفوفة_حرر`),
   each with a test that runs the program, not just compiles it, and with the
   `قاموس_أدرج` / `قاموس_أضف` spelling split resolved.
2. **Plan C** — `ownership_guard` on the axis.
3. **Plan E** — real spans: both new E20024 sites pass `None` for the span, so
   the diagnostic has no line number yet.
4. **#36** — P1 benchmark harness.

## Continuation 59 — 2026-11-03: the analyzer had never looked inside a loop body, on either pipeline

### 59.0 The gap

The repair slice started from the measured red list of `.temp/suite59`, taking
the ownership families first:

| Target (`.temp/suite59`) | Result |
|---|---|
| `sh_ownsec_01_adversarial` | FAILED. 34 passed; 2 failed |
| `test_arena_e2e` | FAILED. 43 passed; 2 failed |
| `ownership_r4_gates` | FAILED. 13 passed; 2 failed |
| `ownership_signature_key_cells` | FAILED. 3 passed; 2 failed |
| `ownership_edge_cases` | FAILED. 31 passed; 1 failed |
| `ownership_r3b` | FAILED. 17 passed; 1 failed |
| `ownership_gate_identity_real_tests` | FAILED. 0 passed; 1 failed |
| `ownership_gate_identity_real_mapping_tests` | FAILED. 0 passed; 1 failed |

The first of those two failures — `ownsec_10_move_in_loop_body_rejected` — is the
one the audit had already graded `ACCEPT_INVALID`: a string moved inside a loop
body was accepted. Fixing it on the arena path is a small rule. The discovery
that came with it is not: **the legacy pipeline, the one the default CLI actually
runs, had never analysed a loop body at all.**

Every one of the twelve red cells in those ownership families was then graded on
the merits before anything was changed:

| Cell | What it actually was | Disposition |
|---|---|---|
| `ownsec_10_move_in_loop_body_rejected` | a real fail-open: no loop-iteration model | fixed — AO-LOOP-MOVE-01, both pipelines (59.2) |
| `ownsec_19_struct_copy_field_reuse_accepted` | fixture outside the grammar; never reached an engine | adjudicated, pinned by a new target (59.6) |
| `nested_struct_of_copy_copy`, `struct_of_copy_fields_copy`, `edge_copy_type_in_struct` | arena Copy authority ignored a method-less `نسخ_مباشر` impl | fixed — A1 (59.1) |
| `test_arena_for_loop`, `test_arena_for_loop_exclusive_upper_bound` | cells demanded an exclusive bound; §14.1 and the runtime say inclusive | restated against the contract (59.6) |
| `negative_different_last_letter_is_not_the_same_function`, `negative_suffix_variant_does_not_resolve_to_the_longer_builtin` | cells expected "unknown function"; the ratified contract is `E30010` at the call site | restated against the contract (59.6) |
| `r3b_b41_real_locations_flow_into_pass_engine` | cell asserted the `(0,0, seq 0)` sentinel survives; `OwnershipContext::stamp` rewrites `seq` by design | restated against documented behaviour (59.5) |
| `ownership_gate_identity_real_tests`, `ownership_gate_identity_real_mapping_tests` | the root node carried the forbidden sentinel span | fixed — AO-PROGRAM-SPAN-01 (59.5) |

Six cells were genuine defects, and the six are fixed in the engine. Four cells
contradicted a frozen contract or a documented behaviour, and they are restated
against the specification with the measurement that decides written into the cell
— no expectation was softened to fit an implementation.

### 59.1 A1 — the arena recognised a `نسخ_مباشر` impl only if it had methods

`ADR-OWNERSHIP-COPY-AUTHORITY-01` (Option C, ACCEPTED) makes Copy authority
conjunctive: structural eligibility **and** the explicit `نسخ_مباشر` opt-in. The
legacy pipeline implemented that; the arena recorded the marker inside
`register_trait_impl`, and the recording path was reached only for impls that
carried methods. An empty impl block — the normal form of a marker — therefore
left the arena deriving a marked, all-Copy struct as **Move**, so the two
pipelines disagreed about the same program.

`src/semantic_arena.rs:3082` now records the marker unconditionally and refreshes
the property map, and `:1804` derives `is_copy` as
`struct_implements_copy_marker(sym) && all fields Copy`. The negative half is
unchanged: a `نص` field still blocks Copy, because the marker cannot buy back an
owning buffer (`tests/arena_copy_marker_parity.rs`, new target, 4 cells: marked
all-Copy copies, unmarked rejects as Move, marked-but-owning stays Move, both
pipelines agree).

### 59.2 A2 — AO-LOOP-MOVE-01: a whole-local move inside a body is a use-after-move on the next iteration

Front-end walks visit a loop body once, so the second iteration was never
modelled. The rule compares the ownership state at loop entry with the state the
body leaves behind and reports every local that (a) already owned a value at loop
entry and (b) the body moved.

Arena side (`src/ownership_pass.rs`): `push_loop_body` / `pop_loop_body`
(lines 194, 200) maintain a stack of exemption sets — nested bodies merge upward,
because a non-transfer inside an inner body is inside every enclosing body — and
`check_loop_body_moves` (line 219) applies the entry/post diff. Two families of
moves are exempted because they do not repeat: a `ارجع` leaves the function, and
a by-value call argument is a *read* under
`ADR-OWNERSHIP-ARGUMENT-TRANSFER-01`, not a transfer.

Legacy side (`src/semantic/mod.rs:2681`): the same diff against
`OwnershipSnapshot`, wired at the five parser-AST body sites —
`analyze_while_expression`, `analyze_for_statement`, `analyze_c_for_statement`,
`analyze_while_let_expression`, `analyze_repeat_expression` — and at the sixth
site, the normalized `LoopExpression` node, once that node was actually walked
(59.3). That pipeline needs no exemption set: it duplicates the source for a
call-argument read, and `ارجع` does not mark a move there.

The rule is deliberately conservative in one direction it is honest about: an
unconditional `اكسر` makes the back-edge unreachable, and Rust would accept such
a program. This pass does not prove exit reachability, and the charter forbids
accepting under uncertainty, so the move is reported anyway (see 59.8.1).

### 59.3 AO-LOOP-BODY-BLIND-SPOT-01 — the default path's loop bodies were invisible

`normalize_program` rewrites `WhileExpression`/`RepeatExpression` into
`LoopExpression` (`while_to_loop`/`repeat_to_loop`), and `main.rs` feeds the
**normalized** program to semantic analysis while the MIR lowering receives the
**original** one. `analyze_loop_expression` was a stub that returned `Unknown`
without walking anything, so every statement inside a `طالما`/`بينما`/`كرر` body
was invisible to type checking, scope checking and the ownership engine on the
default CLI. Measured before the fix: `س = "نص" + 5` (type error) and a move both
compiled clean without `--arena` (`.temp/probe61/typeerr_in_body.shahin`,
`.temp/probe61/loopmove.shahin`).

`src/semantic/mod.rs:6342` now analyses the condition (both `LoopKind` variants),
runs `validate_loop_borrow`, opens a scope with `in_loop = true`, walks the body,
and applies AO-LOOP-MOVE-01. The node still returns `ShahinType::Unknown` on
purpose — `طالما` is used as a statement, and changing the lattice value it
contributes would perturb inference for unrelated programs. What was missing was
the walk, not the type.

The blind spot was wider than the rule it hid: closing it is what surfaced the
pre-existing false reject in 59.4 and the `ownership_edge_cases` /
`ownership_r4_gates` cells that are now green.

### 59.4 A2b — AO-RAW-READ-ELEMENT-TYPE-01: the exposed false reject was fixed on the merits

With bodies finally analysed, `c_comprehensive` went 9/0 → 7/2. Root cause was
**pre-existing**, not new: a raw array read (`مصفوفة_احصل`) typed as `Unknown`,
and `needs_drop_for_collection_access` fails closed on `Unknown`/`TypeVar`
(`src/semantic/mod.rs:685`), so the store guard rejected the program with
"عناصر تملك موارد". The blind spot had simply never shown it.

The fix mirrors the arena rather than loosening anything
(`src/semantic/mod.rs:7524`): when the collection's element type is concrete and
does not need drop, the read yields that element type. `مصفوفة<نص>` still fails
closed — an owning element is still an owning element — and `c_comprehensive` is
back to 9/0.

### 59.5 A3 — AO-PROGRAM-SPAN-01: the root node carried the `(0,0)` sentinel

`parse_program` ended with `program.span = SourceSpan::default()`, i.e. the
sentinel the type documents as "must never reach display/snippet/Diagnostics".
Every consumer of the root position therefore saw file 0 / byte 0.
`src/parser.rs:534` now stamps the real file and the consumed byte range.

Witnesses: `ownership_gate_identity_real_tests` and
`ownership_gate_identity_real_mapping_tests` went 0/1 → 1 passed each.

`ownership_r3b::r3b_b41_real_locations_flow_into_pass_engine` asserted the
opposite of the engine's documented behaviour. `OwnershipContext::stamp`
(`src/ownership_context.rs:68`) rewrites the untouched `(0,0, seq 0)` sentinel
with `visit_seq` so that repeated dummy positions stay ordered — that is the
design, and the cell now pins it: position equals the dummy's `(line, column)`
and `seq > 0`. The cell was restated against that documented behaviour rather
than the sentinel being laundered back into the pass.

### 59.6 A4 / A5 — three cells that contradicted the contract were adjudicated by measurement

**The `لـ` for-loop bound is inclusive.** `spec/contract.md` §14.1 (frozen by
AO-POST-AUDIT-01/02) states `من 0 إلى 3` runs four iterations. The runtime agrees:
`.temp/probe61/range.shahin` prints 0,1,2,3, and `.temp/probe61/forloop.shahin`
lowers to `2 add i64` / `2 icmp sle`. Two cells in `tests/test_arena_e2e.rs`
demanded `slt` (exclusive). They are restated, not deleted: `test_arena_for_loop`
asserts `icmp sle`, and the exclusive-bound cell is renamed
`test_arena_for_loop_inclusive_upper_bound`, asserting `sle` **and** the absence
of `slt`. `test_arena_e2e` 43/2 → 45 passed, 0 failed.

**`ownsec_19` is a grammar violation, not an ownership verdict.** The audit
fixture writes struct fields without separators
(`هيكل نقطة { س عدد ص عدد }`), which is not the declared grammar — `field_decl ::=
IDENTIFIER ':' type (',' IDENTIFIER ':' type)*` in `spec/02_syntax.md`. The test file `tests/sh_ownsec_01_adversarial.rs` declares
itself not modifiable by production-code changes, so the fixture stays as it is
and `tests/ownsec19_grammar_adjudication.rs` (new) pins the two halves of the
truth: the conformant spelling `هيكل نقطة { س: عدد, ص: عدد }` is accepted by
**both** pipelines (the second cell also checks the marker-free reads twice,
`اطبع(ن.س); اطبع(ن.ص)`), and the colon-less fixture is a **parse error** — it
never reaches an ownership decision. `sh_ownsec_01_adversarial` is 35 passed / 1 failed with
`ownsec_19` as the documented out-of-grammar cell.

**A missing ownership signature is `E30010`, not "unknown function".** Per
`AO-E30003-DIAGNOSTIC-CONTRACT-01`, both negative cells in
`tests/ownership_signature_key_cells.rs` accept the contract code; measured
output is `[errorE30010] توقيع الملكية مفقود للدالة 'تحيه'` and `'مصفوفه_جديد'`.
5 passed / 0 failed.

### 59.7 Evidence

| Level | Witness | Result |
|---|---|---|
| AO-LOOP-MOVE-01, both pipelines | `ownership_loop_move` (6 cells, new) | 6 passed |
| The rule on the default CLI | `.temp/probe61/out_loopmove.txt` (`شاهين loopmove.shahin --stop-after mir`) | exit 1, `[errorE30003] نقل داخل جسم حلقة … 'س'` |
| AO-LOOP-BODY-BLIND-SPOT-01 closed | `.temp/probe61/out_typeerr_in_body.txt` | exit 1, `[errorE20003] تضارب في الأنواع: نص لا يتطابق مع عدد` — the same source compiled clean before 59.3 |
| Second move in one body | `.temp/probe61/out_double_in_loop.txt` | exit 1; both the loop rule and `E30001` use-after-move |
| Undeclared name inside a body | `ownership_loop_move::legacy_reports_an_undeclared_name_inside_a_loop_body` | passed (invisible before 59.3) |
| Call arguments are reads, not transfers | `.temp/probe61/out_calltwice.txt` | exit 0 — passing the same owner twice is not a loop move |
| A2b false reject removed | `.temp/probe61/out_sort.txt`, `c_comprehensive` | exit 0 for the selection-sort over `مصفوفة<عدد>`; 9 passed / 0 failed |
| A2b fail-closed retained | `.temp/probe61/out_owning_arr.txt` | exit 1, `E20004 … عناصر تملك موارد` for `مصفوفة<نص>` |
| A1 copy authority | `arena_copy_marker_parity` (4 cells, new) | 4 passed |
| A3 root span | `ownership_gate_identity_real_tests`, `ownership_gate_identity_real_mapping_tests` | 1/0 each (was 0/1 each) |
| A3 stamp | `ownership_r3b` | 18 passed / 0 failed (was 17/1) |
| A4 inclusive bound, engine | `test_arena_e2e` | 45 passed / 0 failed (was 43/2) |
| A4 inclusive bound, measurement | `.temp/probe61/range.shahin`, `.temp/probe61/forloop.shahin` | prints 0,1,2,3; IR has `2 add i64` and `2 icmp sle`, no `slt` |
| A5 signature-key contract | `ownership_signature_key_cells` | 5 passed / 0 failed (was 3/2) |
| A5 grammar adjudication | `ownsec19_grammar_adjudication` (2 cells, new) | 2 passed |
| A5 audit family | `sh_ownsec_01_adversarial` | 35 passed / 1 failed — `ownsec_19` only, per 59.6 |
| Suite gate | `.temp/suite59` → `.temp/suite61`, 198 targets + lib | 3804 passed / 76 failed / 23 ignored vs base 3781 / 87 / 23; `NEWLY_RED=[]`, `MISSING_IN_NEW=[]`; `NEWLY_GREEN` = the seven ownership targets of 59.0; lib unchanged at 1959 passed; `+23 passed` = 12 new cells (6+4+2) + the 11 restored red cells, the twelfth (`ownsec_19`) staying red by adjudication |

### 59.8 Residuals

1. **`ownsec_10` is accepted as a conservative rejection, and a review says it
   should be accepted.** `SH-OWNSEC-SCOPE2-REVIEW-ADDENDUM-01` argues that the
   fixture's `اكسر` is unconditional, so the back-edge is unreachable and the
   move happens exactly once — under back-edge-precise analysis the program is
   safe, and that document's recommendation 1 is to re-ratify the cell as
   ACCEPT. AO-LOOP-MOVE-01 does not prove exit reachability and fails closed, so
   the in-tree expectation (`assert_rejected`) is what passes today. This is an
   open adjudication for the owner, not a resolved one: the rule and the review
   disagree, and the disagreement is about a program that is safe for a reason the
   pass does not yet model.
2. AO-LOOP-MOVE-01 covers **whole-local** moves taken from the entry/post
   snapshot diff. A partial move of a field, or a move through a projection,
   inside a body is not in that diff — it lands with the projection work
   (`e2_c8`, 59.9.2).
3. Loop-body diagnostics — AO-LOOP-MOVE-01, the `مؤشر معلق` DanglingDeref site in
   `analyze_loop_expression`, and the E20024 sites from 58.2 — all pass `None`
   for the span, so they name the problem without a line number (plan E).
4. The arena still ignores `استورد` (fail-closed) and `--stop-after`, so an
   `--arena` run executes the program and the process exit code becomes the
   program's own; the new cells assert rejections rather than exit 0. Import paths
   still resolve against the process CWD.
5. `ownsec_19` stays red in `sh_ownsec_01_adversarial` as a documented
   out-of-grammar fixture (59.6). Either the audit file changes its source to the
   declared grammar or its expectation becomes a parse-error expectation; that is
   the audit team's file, so it was not touched here.
   *(Resolved by the first of the two authorised options, measured and recorded in
   62.6: the audit fixture now carries `س: عدد, ص: عدد`, the cell is green, and the
   comma-less case stays pinned and rejecting in
   `ownsec19_grammar_adjudication` / `sh_soundness_audit` / `audit_independent`.)*
6. The non-ownership red families carried from the baseline are untouched by this
   slice (`e15`–`e18`, `e1_*`, `e3_*`, `g6`/`g8`, `dx2_lsp_gates`, `mfc_a1`–`a4`,
   `golden_test`). The ownership-adjacent residue among them is
   `e3_g3_f03_scope_lifecycle` (4 failed: `multiple_bindings_lifecycle`,
   `narrowing_preserved_within_arm`, `nested_match_scope`,
   `non_pattern_arms_untouched`), which is match-arm binding lifecycle rather than
   the loop/move axis this slice touched.

### 59.9 Queue

1. **Back-edge-precise loop exit analysis** — reachability from the body to the
   continue edge, which is what turns AO-LOOP-MOVE-01 from conservative to exact
   and is the precondition for ratifying `ownsec_10` in either direction.
2. **`e2_c8_move_field_a_read_field_b`** — the partial (projected) move in
   MIR + drop, superseding `AO-SH-OWNSEC-S6-PROJECTION-GUARD-01` Option A;
   together with residual 2 this closes field-level transfers inside bodies. It is
   the only red cell in `e2_references_nll`, so it is the ownership half of that
   family (26 passed / 1 failed at baseline).
3. **`sh_audit_cfor_continue_semantics`** — the only cell in
   `sh_audit_e4_control_flow` (1 passed / 1 failed at baseline), and the C-style
   `استمر` semantics the normalized loop node now walks.
4. **#28 / plan D** — container and release ownership, then register the six
   implemented names (`قاموس_*` ×5, `مصفوفة_حرر`) and resolve the `قاموس_أدرج` /
   `قاموس_أضف` split.
5. **Plan C** — `ownership_guard` on the axis.
6. **Plan E** — real spans (residual 3).
7. **#36** — P1 benchmark harness.


## Continuation 60 — 2026-11-03: the arena path stopped losing source, and a projected move became real MIR

### 60.0 The gap

Continuation 59 closed the loop-body blind spot on **both** pipelines and left
one ownership red cell in the queue (59.9.2 — the projected move). Starting this
slice by measuring the `--arena` path rather than trusting its green tests, four
structural problems showed, in descending order of how much they hid:

| Shape on `--arena` | Measured before this slice | What it actually was |
|---|---|---|
| `لكل (متغير س = 0; س < 3; س = س + 1) { اطبع_عدد(س) }` | exit **0**, output **empty** | the C-style loop node had no lowering arm; the statements were dropped and the program still linked (`.temp/probe62/cfor.shahin`, `.temp/probe62/out_arena.txt`) |
| any statement kind not armed by the MIR dispatch | no diagnostic, no MIR | the dispatch default arm returned silently — source loss presented as success |
| a depth-1 projected move (`رجع ن.حقل`) | fatal lowering error, text containing `projection move` | projection-guard Option A: the carrier emitted no move record for a projected origin, so the gate had no evidence to grade |
| `e2_references_nll` | 26 passed / **1 failed** | the one failure was `e2_c8_move_field_a_read_field_b`, the same carrier gap |

All four are fixed in the engine. Nothing here is a test-side softening: one
library cell (`wpd_d12`) and one CLI target (`d2_projected_operand_backend`) were
restated because the behaviour they pinned was **authorized to change** by their
own comments, and each restatement was written against a measurement taken
first.

### 60.1 B0 — AO-ARENA-LOWER-SILENT-DROP-01: un-armed statements are now an error

`src/arena_to_mir.rs:4302`-`:4315`: the statement dispatch default arm emits a
lowering diagnostic naming the node kind and the node id instead of returning
silently. That diagnostic is fatal before executable generation (`main.rs:1233`,
then the unconditional exit at `:1254`-`:1263`, which `--force` does not
bypass), so "compiled successfully" can no longer mean "part of your source was
ignored". This is the charter no-silent-data-loss rule applied to the back half:
the arena previously failed *open* here — the worst failure mode, because an
empty program is indistinguishable from a correct one by exit code alone.

### 60.2 B1 — the C-style loop is lowered, not lost

`src/arena_to_mir.rs:3964` implements `Node::CStyleForStatement` (initialiser →
condition block → body → update block, with `استمر` targeting the update block so
the header increment runs) on the same shape the legacy path produces. The
witness is the 60.0 first row: the identical source now prints `0`, `1`, `2`
(`.temp/probe62/out_arena_after.txt`) where it printed nothing before. Pinned by
`sh_audit_e4_control_flow::sh_audit_cfor_continue_semantics` (that target went
1 passed / 1 failed → **2 passed / 0 failed** in this slice); the same file also
carries `c8_6` nested-C-for and `c8_7` C-for-inside-if entries in its probe
table (`:488`, `:494`) and documents the authority chain at `:447`-`:450`.

### 60.3 B2 — AO-PROJECTION-MOVE-CARRIER-01: a projected move resolves against its origin place

The rejection text that Option A carried (`arena_to_mir.rs:975`-`:995` preserves
the original reason as written) was that flipping the operand would record and
null the *materialised temp* rather than the projected origin, leaving the root
drop to re-destroy a live sub-place. The carrier now answers that instead of
routing around it:

* the transfer resolves through `borrow_target_place`, the same projection
  builder the borrow path already uses for `&ن.حقل`, giving `ن` + `[Field(i)]`
  (`:1029`-`:1039`);
* the move record carries **that** place (`:1061`-`:1073`), so the gate grades
  the identical path codegen walked;
* `null_moved_place` already walks an all-`Field` projection and zeroes the
  owning cell (`mir_to_ir.rs:3481`-`:3547`), so the root drop frees a null
  pointer and the materialised temp is simply dead.

What is still refused, refused *at the transfer with its reason* rather than by a
blanket guard: an element projection (`IndexExpression`, `:1017`/`:1021` — the
backend nulls `Field` paths only, an indexed cell needs the runtime element
lvalue), and a projection deeper than one field (`:1052`-`:1059` — drop
elaboration tracks a partial move at the **root** field granularity,
`drop_elaboration::PointState::fields` keyed `(LocalId, FieldId)`, so for
`ن.داخلي.حقل` the intermediate `ن.داخلي` stays `Init` and its per-field drop is a
covering destroy of the moved cell: a real R2). A projected origin that resolves
to no place still fails closed with the original error.

`AO-SH-OWNSEC-S6-PROJECTION-GUARD-01` is therefore **narrowed**, not deleted: it
now governs the nested and element shapes, and its cells say so.

### 60.4 AO-DROP-ELAB-ARENA-01 — the arena ships the elaborated schedule

`main.rs:1291` runs, on the arena path, `attach_struct_layouts_from_arena` →
`elaborate_drops` → `commit_drop_schedule`, the same post-lowering sequence the
legacy path has always run, and `arena_to_mir.rs:7656` exposes it for the unit
drive (`golden_drive_elaborated`, `src/ownership_gate.rs:7198`). Without it the
gate saw the covering whole-root destroy of a partially-moved aggregate and was
obliged to reject it. The DBLFREE state table itself did **not** move:
`Initialized → projection Move → Consumed(partial)`, and
`Consumed(partial) → Drop(covering place) → R2` with no exemption
(`ownership_gate.rs:240`-`:309`) is still what the raw lowering produces and is
still asserted verbatim. What changed is that the schedule the CLI ships rewrites
that covering destroy into residual per-field/guarded drops, so the program the
gate finally sees is the program that actually runs.

### 60.5 AO-ARENA-AGGREGATE-COPY-CLONE-01 — the release axis reads a struct copy as the deep copy it is

A whole-struct local read as `Operand::Copy` was modelled as a shallow alias, so
`copy_place` gave the two places one token and the two scheduled drops — both
freeing a distinct buffer — surfaced as `DBLFREE-RELEASE-R1`. The backend is the
authority: `mir_to_ir.rs:4874`-`:4901` emits `clone_owned_strings_in_place`
(gated on `ShahinType::Struct` + needs-null), making every string leaf of the
destination a fresh `shahin_strdup` while the source keeps its own buffer. The
axis (`ownership_gate.rs:4156`/`:4213`) now forgets the destination and gives each
leaf a fresh literal token. This is the arena half of the same truth the legacy
path had already been given.

### 60.6 AO-FIELD-STORE-DEAD-READ-01 — a field store must not read the cell it overwrites

With a carrier in place, a field read followed by a store to that same field
began to report `OGA-UAM-USE`: "moved at block 0 stmt 5 is READ at block 0
stmt 6". The read was fabricated by the lowering itself: the store materialised a
temp, filled it with `FieldAccess { object: س }`, then wrote that temp over the
cell — a live read of a place that had just been moved out.
`src/arena_to_mir.rs:6511` now resolves the projected destination and stores the
right-hand side through it directly. Pinned positionally, not by a count, in
`projection_move_then_reinit_field_is_accepted_and_the_root_destroy_is_retained`
(`ownership_gate.rs:11206`/`:11258`): a `windows(2)` scan asserts no
`Assign(temp, FieldAccess { field })` immediately precedes a projected store —
which is what distinguishes this from the legitimate initialiser read that the
same shape performs once.

### 60.7 Cells restated, and why each was allowed to move

| Cell | Was | Now | Authorization |
|---|---|---|---|
| `dblfree_projection_move_then_root_drop_is_r2_no_exemption` | root drop of a partially-moved struct is R2 | unchanged rule; the record is now asserted to be a depth-1 `Field` path, raw destroy present / elaborated absent | the rule is the invariant; only the carrier grew |
| `projection_move_then_use_remaining_field_is_accepted_after_elaboration` (was `…_is_rejected`) | Reject | raw Reject (verbatim `DBLFREE-R2`), elaborated **Accept**, plus zero `mir_validator` errors on the elaborated function | B2 stated purpose |
| `projection_move_then_reinit_field_is_accepted_and_the_root_destroy_is_retained` (was `…_is_rejected`) | Reject | **Accept** at both stages, `dfv == 0`, no use-after-move text, root destroy retained, plus the 60.6 dead-read scan | B2 + 60.6 |
| `projection_move_nested_is_rejected` | rejected | still rejected, and now must cite the reason (the message is required to carry both the nested and the depth words) instead of a blanket | `:1052` |
| `element_projection_move_is_still_rejected_at_the_transfer` | expected a gate Reject | rejected at the transfer; asserts the measured channel (`نقل من حقل` / `AO-ARENA-INDEX`), `move_records == []`, and that the driver aborts before codegen — its doc states that a `verdict == Accept` there is **not** evidence of support | measured, then written |
| `wpd_d12_partial_move_missing_carrier_fails_closed` | 3 fixtures must never Accept | `wpd_d12_partial_move_carrier_matrix`: table-driven per stage, requires a `Field`-path carrier and `false_copy == move_false_copy == 0` in every case, and demands every rejection cite a ratified row or a fatal lowering error | the cell own comment ("must be updated to assert the healthy evidence when the arena path is completed") |
| `d2_arena_still_rejects_projected_move` | `--arena` must fail with a projection-move message | `d2_arena_accepts_projected_move_without_a_leaked_token`: exit **0** (compiled *and* run), no rejection text on either stream, no `.[Field(` token | B2 supersedes Option A on this path; the legacy half of that target is untouched and still asserts the token never leaks |

### 60.8 Runtime and IR witness — the acceptance is not a linting trick

`--arena` executes the program it builds, so an exit code is runtime evidence (a
real double free on this host aborts with `STATUS_HEAP_CORRUPTION`,
`0xc0000374`, not a clean exit). Measured on the projected-move shapes:
`.temp/probe63/proj_move.sha`, `both_fields.sha`, `store_live.sha`, `nomove.sha`,
`loop_nomove.sha` and `b23_probe_move.sha` all exit **0**. The IR witness is
`.temp/probe63/partial_move.ll`: three guarded frees on three **distinct**
addresses (`%31` from the moved cell, `%36` from the sibling, `%41` from the
struct slot), each preceded by `icmp eq i8* …, null` and followed by
`store i8* null` — null-store-after-free, so no path can free the same buffer
twice — with four `shahin_strdup` calls confirming the aggregate copy and the
field-read temp are deep copies rather than aliases.

**Scope of that claim, corrected the same day.** Exit 0 is soundness evidence (a
double free aborts, it does not exit 0); it is **not** evidence that the arena
program prints the right thing. Measuring the printed bytes rather than the exit
code found a separate, pre-existing arena defect: the same source on `--arena`
prints the buffer **address** where the legacy path prints the text. The IR
witness is one line — `.temp/probe63/printdir/output.exe.ll` for
`اطبع("مرحبا")` contains

```
  %strdup_arg_1 = call i8* @shahin_strdup(i8* %str_arg_1)
  call void @print_i64(i8* %strdup_arg_1)
```

so the text argument reaches the **integer** print. It is not specific to a
projected move, and not introduced by this slice: a literal (`.temp/probe63/p_lit.sha`),
a plain local (`p_local.sha`), a struct field (`r3_move_print.sha`) and a by-value
parameter (`p_param.sha`) all print a number on `--arena` and the correct text on
the default path. Filed as `AO-ARENA-TEXT-PRINT-I64-01` (60.10.7). Nothing in
60.3-60.8 depends on it: the projected-move acceptance is graded on the gate,
the MIR validator and the free/clone shape of the IR, and the runtime probe is
cited for the *absence of a double free*, which is all it can show.

Why no green test saw it: every stdout golden in
`tests/e2e_execution_sweep.rs::SMOKE_CELLS` prints **numbers** only
(`print_ok.sha` is `اطبع(أ + ب)`, `struct_fields.sha` is `اطبع(ن.س)` /
`اطبع(ن.ص)`), so the text-printing arena path has no committed output golden at
all. The fix must come with a golden that prints text on both paths, or the class
stays uncovered after the code is right.

### 60.9 Evidence

| Level | Witness | Result |
|---|---|---|
| B1: the C-loop is executed, not dropped | `.temp/probe62/cfor.shahin` before/after | empty output → `0`,`1`,`2` |
| B2 on the gate, raw stage | `assert_partial_move_supported_after_elaboration` | lowering errors empty; `dfv >= 1`; verbatim `OGA_DB_FREE_R2`; Reject |
| B2 on the gate, elaborated stage | same drive | **Accept**; `dfv == 0` |
| Projected-move family | `arena_projection_move` (5 cells) | 5 passed / 0 failed |
| The cell 59.9.2 named | `e2_references_nll` | **27 passed / 0 failed** (was 26/1) |
| MIR structural soundness of the elaborated function | `mir_validator::validate_all_mir`, asserted inside the sibling-read cell | zero `errors` |
| Carrier matrix | `cargo test --lib wpd_d12` | 1 passed / 0 failed |
| Projected-operand CLI, both pipelines | `d2_projected_operand_backend` | **2 passed / 0 failed** after the restatement (legacy cell unchanged; arena cell now asserts exit 0) |
| Full lib suite | `.temp/suite62/lib.log` | **1959 passed / 0 failed / 7 ignored** |
| 59 rules unregressed | `arena_copy_marker_parity` 4/0, `ownership_loop_move` 6/0, `c_comprehensive` 9/0 | green |
| **Suite A/B gate** | `.temp/suite61` → `.temp/suite62` (199 targets + lib) | **3811 passed / 74 failed / 23 ignored** vs base 3804 / 76 / 23; `NEWLY_RED = []`, `MISSING_IN_NEW = []`; `NEWLY_GREEN` = `e2_references_nll` 26/1 → **27/0** (the cell 59.9.2 named) and `sh_audit_e4_control_flow` 1/1 → **2/0** (60.2); lib unchanged at 1959/0; the `+7 passed` is exactly the 2 restored cells plus the 5 cells of the new `arena_projection_move` target |

Measurement caveat recorded so the next A/B does not lose half an hour: a
`ls tests/*.rs` target list and the cargo target list are **not** the same set —
`tests/certification_tests.rs` is registered under the name `certification`
(`Cargo.toml:95`-`:97`, alongside `lang_validation` → `tests/lang_validation/mod.rs`),
so a per-file diff against a per-target summary reports a phantom uncovered
target. The two sweeps use the same list and agree; nothing is skipped.

### 60.10 Residuals

1. **`AO-ARENA-FIELD-REINIT-01` (task #52), opened by 60.3.** The *analysis* pass
   does not clear its moved-field state when a store re-initialises the field
   that was moved out: `src/ownership_pass.rs:1085` inserts on the partial move,
   and the use checks at `:1059`, `:1334`, `:1460`, `:1512` then refuse the
   program for the rest of the function. The write path
   (`visit_infix_expression`, `:1229` and the place branch at `:1235`-`:1248`)
   visits the left-hand place — which is correct for borrow killing — without
   ever revisiting that state. Consequence measured end-to-end: `--arena` on the
   field-move-then-reassign fixture exits **1** (`.temp/probe63/reinit.sha`)
   while the gate accepts the same shape at the elaborated stage (60.7, third
   row). A safe false reject, on the experimental path, with the fix site
   identified: clear the field entry for a `FieldAccess { object: Identifier }`
   store and the whole set for an identifier store.
2. **`AO-ARENA-LOOP-SCOPE-01`, filed, not fixed.** `ArenaToMir::exit_scope`
   (`arena_to_mir.rs:681`-`:683`) pops the variable map and emits **no** drop,
   unlike the legacy context (`ownership.rs:1104`, which returns the LIFO drop
   list). A local declared in a loop body therefore has no destruction site
   inside that body. The per-iteration leak follows from the code as read; the
   gate-level consequence (`DBLFREE-R3` on a covering destroy) came from an
   earlier measurement and was **not** re-verified in this slice. This is
   pre-existing and orthogonal to 60.3 — the projected-move work only made the
   arena path reach these shapes at all.
3. **60.1 has no positive witness.** After 60.2 every statement kind the front
   end currently produces for a body is armed, so the new default-arm diagnostic
   is defensive and untested — recorded so nobody later mistakes it for a covered
   path. It will acquire a cell the next time a node kind is added without a
   lowering arm.
4. **Depth and element projections remain refused** (60.3). Lifting the depth
   limit needs the destruction schedule to track partial moves at sub-place
   granularity, not only at the root field level.
5. **The borrow half of the carrier filing is still open.**
   `ArenaToMir` produces move records; it still does not produce borrow records,
   which is the other half of what `WP-D-PARTIAL-MOVE-MATRIX-01` §4.1 filed. The
   arena borrow families are green today (`arena_nll_borrow_conflict` 3/0,
   `arena_nll_original_mir_immutability` 2/0, `arena_nll_partial_drop_coverage`
   3/0, `arena_projected_borrow_boundary` 2/0, `arena_projected_borrow_provenance`
   1/0), so the gap is no longer expressible as a count of red fixtures — it is
   an absent producer, with the borrowed-value model carried by the canonical
   borrow table instead.
6. **`ownsec_10` ratification is still unsigned** (59.8.1 unchanged): AO-LOOP-MOVE-01
   fails closed on an unconditional `اكسر`; the review addendum wants it accepted.
   The back-edge-precise analysis is the precondition either way.
7. **`AO-ARENA-TEXT-PRINT-I64-01` — the arena prints text as a pointer** (60.8
   correction). A program that compiles, links, runs and exits 0 on `--arena`
   prints the *address* of the string instead of the string, because the text
   argument of `اطبع` reaches the codegen print dispatch typed as an integer and
   selects `print_i64` (`src/mir_to_ir.rs:6443`-`:6456` is the branch that chooses
   between `print_i64` and `print_str`). Measured on four shapes, default path
   correct in all four. This is a **fail-open of the worst kind** — no diagnostic
   anywhere — and it is not an ownership defect: the value is freed correctly, it
   is simply printed wrong. It is recorded here because every runtime claim in
   this program must state what it does and does not prove, and because the arena
   path cannot be called a shipping alternative while it corrupts program output.
   Corrected in 61.4, and the correction matters: the mechanism is *not* a lost
   argument type in the dispatch. `src/convert.rs:292` rewrites `PrintStatement`
   into a call on the bare name `اطبع`, the arena resolves that name through
   `ast_to_mir::get_c_runtime_name`, whose sanitized table hard-wires `اطبع` to
   `print_i64`, so the callee is frozen in MIR before any dispatch runs and the
   sentinel the legacy `lower_print_statement` uses is never built. The defect is
   therefore every non-integer generic print, not only text — a `عشري` prints `1`
   where the default path prints `2.500000` (`.temp/probe63/pd2.sha`). Renamed
   `AO-ARENA-GENERIC-PRINT-01`; the filed ID above is kept for traceability.

### 60.11 Queue

1. **`AO-ARENA-GENERIC-PRINT-01`** (residual 7, renamed from
   `AO-ARENA-TEXT-PRINT-I64-01` in 61.4) — the arena's generic `اطبع` is hard-wired
   to `print_i64`, so text prints as an address and a float prints as `1`.
   Promoted above the ownership queue: it is a silent wrong-output
   fail-open on the path this program keeps certifying, and its fix is small but
   must carry a stdout golden that prints **text and a float** on both paths,
   otherwise the class stays untested after the code is right.
2. ~~**`AO-ARENA-FIELD-REINIT-01`**~~ — **taken immediately after this slice**;
   see Continuation 61.
3. **`AO-ARENA-LOOP-SCOPE-01`** — residual 2; scope-exit drop emission on the
   arena path, then re-measure the loop families for R3 and for leaks.
4. **Back-edge-precise loop exit analysis** (59.9.1) — precondition for settling
   `ownsec_10`.
5. **Sub-place drop granularity** (residual 4) — then nested projections.
6. **#28 / plan D** — containers and release ownership, register the six
   implemented stdlib names, resolve the `قاموس_أدرج` / `قاموس_أضف` split.
7. **Plan C** — `ownership_guard` on the axis. **Plan E** — real spans (59.8.3).
8. ~~**`sh_audit_cfor_continue_semantics`**~~ — **closed by 60.2**: the target is
   2 passed / 0 failed in this slice A/B (was 1/1). Nothing further for it.
9. **#36** — P1 benchmark harness.

## Continuation 61 — 2026-11-03: a store re-initialises the cell it writes, and the arena's generic print was found to be frozen on `print_i64`

### 61.0 The gap

Continuation 60 made a projected move *representable* in the arena MIR, and the
first end-to-end consequence showed immediately: the fixture that moves a field
and then assigns to that same field was still refused by the compiler, exiting 1
before codegen (`.temp/probe63/reinit.sha`). The gate accepted the shape
(60.7, third row); the **analysis pass** refused it, because its moved-field fact
has no notion of being undone by a store.

Measured, this slice:

| Fixture | Before 61.1 | After 61.1 | Reading |
|---|---|---|---|
| `reinit.sha` — move `س.الاسم`, then `س.الاسم = "…"` | exit **1** | exit **0** | the false reject is gone |
| `r2_noreinit.sha` — move, then read the same field, no store | (not measured separately) | exit **1**, message contains "منقول" | the rule still fires when nothing revived the cell |
| `r2_otherfield.sha` — move, store the **sibling** field, read the moved one | — | exit **1** | the clear is keyed to the written cell, not to the holder |
| `r2_whole_after_reinit.sha` — move, re-init, then move the whole struct | — | exit **0** | the holder is whole again (WP-D D5) |
| `r2_whole_assign.sha` — move, then overwrite the whole variable | — | exit **0** | a whole-variable store clears every field fact |

The four fixtures on the right are the **positive and negative halves of the same
rule**, which is the point: a fix that only makes things pass is not a rule.

While measuring them, two more things surfaced. The arena path corrupts the output
of every generic non-integer `اطبع` while exiting `0`, and no test in the
repository could see it (61.4). And a sound loop — a `نص` declared inside a
`بينما` body — is refused on the arena by a *correct* `DBLFREE-R3`, because the
arena anchors the body local's destroy on the exit edge that never ran the body,
while the default path compiles and runs the same source (61.5). The second is an
ownership defect with a false reject attached; the first is a silent wrong-output
fail-open. Both are filed, measured, and queued ahead of the remaining plan work.

### 61.1 AO-ARENA-FIELD-REINIT-01 — the state change the store was owed

`src/ownership_pass.rs`, the `=` arm of `visit_infix_expression`:

* **whole-variable store** (`س = …`): `moved_fields.remove(name)` runs before
  `resolve_and_assign`. Overwriting the variable overwrites every field of it, so
  no field of `س` can still be described as moved out of it.
* **projected store** (`س.حقل = …`): the branch that already validates the write
  (`check_access(Write)`, then `kill_borrows_on_access`) now captures that verdict
  as `write_accepted`, and **only when the write passed** removes exactly the field
  the store targets from `moved_fields` for the object identifier. This keeps the
  discipline the block already states — *state changes only on a passing access* —
  so a rejected write leaves the moved fact and its diagnosis intact.
* **ordering is load-bearing**: the right-hand side is visited *before* this arm
  runs, so a self-move (`س.حقل = س.حقل`) still reads a moved cell and is still
  refused. The clear cannot launder a use of the value it is about to overwrite.
* The fix is deliberately narrow: it clears a *field* fact for a *field* store and
  *all* field facts for a whole-variable store. It does not touch the borrow
  machinery, the `ref_holders` relations or the dangling checks.

### 61.2 Cells

`tests/arena_projection_move.rs` grows from 5 to **10 cells**, all driving the
real pipeline (parse → normalize → convert → `SemanticArena` → `OwnershipPass` →
`ArenaToMir` → layouts → elaborate → commit → gate). The struct now also carries
`analysis_errors` from `OwnershipPass::diagnostics()`, because this defect lived
in the pass and the gate verdict alone could not see it:

* `reinitializing_a_moved_field_clears_its_moved_fact` — no moved-field
  diagnostic, no lowering or elaboration error, gate `Accept`.
* `reassigning_the_whole_variable_clears_every_moved_field` — the whole-variable
  store half.
* `the_holder_is_whole_again_after_the_field_is_reinitialized` — then moving the
  whole holder is accepted by the pass *and* the gate.
* `using_a_moved_field_without_reinitializing_is_still_refused` — negative
  control: the guard must not be lost.
* `storing_a_sibling_field_does_not_revive_the_moved_one` — negative control:
  the clear is keyed to the place written.

`cargo test --test arena_projection_move` → **10 passed / 0 failed**.
`cargo test --lib` → **1959 passed / 0 failed** (unchanged).

### 61.3 A test-hygiene defect that produced false reds

`tests/d2_projected_operand_backend.rs` measured 2/0, then 1/1, then 0/2, then
2/0 — with **no source change between the runs**. The cause is the rule the E2E
sweep already documents: the compiler writes `output.exe`, `output.exe.ll` and
`output.exe_runtime.obj` into its **CWD**, and the two cells of that target, plus
my own manual probes, were all writing into the repository root concurrently.
`run()` now pins each compile to its own `tempdir` (`cmd.current_dir(&dir)`), and
three consecutive runs are 2 passed / 0 failed.

Recorded because the failure mode matters more than the file: a flaky cell trains
everyone to re-run rather than to read, and a false red is how a real one gets
ignored. Root artifacts were deleted, and the same trap is still live — audited
the same day, `grep` over the files that invoke `CARGO_BIN_EXE_shahin`: **26 test
targets drive the compiler CLI, and 18 of them contain no `current_dir` call at
all**, so each of their cells writes `output.exe*` into whatever CWD cargo gave
them — the repository root, shared with every other cell running at the same
moment. The count is a *screen*, not a verdict: a target may be safe because it
only asserts on stderr, or unsafe for a different reason, so each of the 18 needs
its own reading before the fix is written.

The 18 (call sites in parentheses): `arena_nll_borrow_conflict` (1),
`arena_projected_borrow_boundary` (1), `arena_projected_borrow_provenance` (1),
`b6_arena_gate_report` (1), `cli_1b_c2_record_sync` (1),
`cli_1b_f_move2_drop_insertion` (1), `cli_drop_loss_injection` (1),
`cli_drop_partial_move_multi_field` (1), `cli_ownership_loop_cells` (2),
`cli_partial_move_verdict_cells` (1), `codegen_enum_payload_owner` (1),
`codegen_method_return_type` (1), `d1_unused_borrow_lifetime` (1),
`dump_mir_s1_debug` (2), `e30003_diagnostic_cells` (1), `ownership_adversarial` (2),
`ownership_signature_key_cells` (1), `ownsec_copy_move_authority` (1).
Eight targets already isolate (`arena_nll_partial_drop_coverage`,
`codegen_field_string_owner`, `d2_projected_operand_backend`,
`e2e_execution_sweep`, `extern_import_boundary`, `ownership_gate_e2e_halt`,
`p0b_index_lvalue`, `stdlib_unsupported_boundary`), which is why the rule is not
theoretical — the isolation exists precisely where someone was bitten.

Most of the 18 assert on *diagnostics* rather than on the produced binary, so the
race usually shows up as a missing file or a stale `output.exe`, not as a wrong
verdict — but the `--arena` cells that run the program are exposed exactly like
`d2` was. Queue item 8 below is the mechanical fix (per-cell temp dir + one env
line), and it should land as its own commit so no ownership result is ever again
shadowed by a filesystem race.

### 61.4 AO-ARENA-GENERIC-PRINT-01 — the arena's generic `اطبع` is hard-wired to `print_i64` (found, not fixed)

Filed as `AO-ARENA-TEXT-PRINT-I64-01` when it surfaced in 60.8, where the guess
was a lost `local_types` entry. Measured today the root cause is different, and
broader: the arena never builds the print sentinel at all. One program, eight
generic and typed display calls, both pipelines, both exit `0` — the fixture is
now the committed `tests/e2e/fixtures/print_generic_display.sha`, run from
`.temp/probe63/gd` (default-path stdout `leg2.txt`, arena stdout `ar2.out`;
the golden is the default path's bytes):

| call | default path | `--arena` (before B3) |
|---|---|---|
| `اطبع(س)` — `س = "مرحبا شاهين"` | `مرحبا شاهين` | `1762355454976` (the heap address) |
| `اطبع_نص(س)` | `مرحبا شاهين` | `مرحبا شاهين` |
| `اطبع("نص مباشر")` — a literal | `نص مباشر` | `1762355455056` |
| `اطبع(د)` — `د = 2.5` | `2.500000` | `0` |
| `اطبع_عشري(د)` | `2.500000` | `2.500000` |
| `اطبع(أ)` — `أ = 7` | `7` | `7` |
| `اطبع_عدد(أ)` | `7` | `7` |
| `اطبع(م)` — `م = صحيح` | `1` | `1` |

Three of the eight are wrong on the arena and every one of them is a *generic*
call with a non-integer argument; no typed form is wrong, and no integer or
boolean form is wrong. The float row is not even stable: the same call printed
`1` in the earlier probe (`.temp/probe63/pd2.sha` / `pd2_out.txt`) and `0` here —
which is what reading a `double`'s bits as an `i64` and passing the result to
`%d` looks like. Literals
 behave the same as locals (`.temp/probe63/gd/disp_forms.sha`, three calls;
default `df_leg.txt` vs arena `df_ar.txt`, both exit `0`): `اطبع(صحيح)` → `1` and
`1` (right by accident, an `i1` in an `i64` slot), `اطبع("مباشر")` → `مباشر` vs
`2169837069312`, `اطبع(3.25)` → `3.250000` vs `0`. So the defect is not
text-specific and not a projected-move side effect: the **generic display call is
wrong for every non-integer argument**, and only the explicitly typed forms work.
The probe set
covers a literal (`p_lit.sha`), a plain local (`p_local.sha`), a struct field
(`r3_move_print.sha`) and a by-value parameter (`p_param.sha`); none of them
contains a move.

The mechanism, measured rather than inferred. `src/convert.rs:292` rewrites every
`PrintStatement` into a `CallExpression` whose callee is the interned bare name
`اطبع`. The arena then lowers that call through
`src/arena_to_mir.rs:5380`/`:5387`, whose fallback is
`crate::ast_to_mir::get_c_runtime_name(&fn_str)` — and that sanitized table
hard-wires the *generic* name:

```
w_x627x637x628x639  (اطبع)    -> "print_i64"
w_x637x628x627x639x647 (طباعة) -> "print_str"
```

so the MIR carries a fixed callee before any argument type is consulted:

```
"terminator": Call(func=String("print_i64"), args=[copy(0)], target=1)
```

(`.temp/probe63/pr_arena.mir:531`). The legacy path keeps `PrintStatement` and
lowers it in `ast_to_mir::lower_print_statement` (`:3730`, sentinel at `:3749`) to
`Operand::Constant(_, Constant::Int(-1))`, which is the *only* route that lets
codegen dispatch on the argument (`src/mir_to_ir.rs:6442`-`:6457`: `i8*` →
`@print_str`, `double` → `@print_double`, else `@print_i64`). The backend then
emits an argument whose type it knows — `%3 = load i8*` — against a callee it was
told to use:

```
  %3 = load i8*, i8** %0
  call void @print_i64(i8* %3)
```

an `i8*` passed to a function declared `void @print_i64(i64)`. llc accepts the
mismatch, the call reads the pointer as an integer, and the program prints an
address while returning `0`. The earlier hypothesis (a `local_types` miss making
`operand_to_type`, `:8101`-`:8124`, default to `"i64"`) is **falsified** by this
dump: the local type is present and correct; the callee name was already frozen
in MIR. `operand_to_type`'s `"i64"` default is still a latent second instance of
the same class — an operand whose local has no entry is guessed rather than
taken from the `TypeId` the operand already carries — so it belongs in the fix,
but it is not this bug's cause.

The fix (B3) has three parts, in that order:
1. in the arena `Node::Identifier` call arm, recognise the *generic* print names
   (`اطبع`, `طباعة`, plus the folded spellings) before the `get_c_runtime_name`
   fallback and emit the `Int(-1)` sentinel, so the single existing dispatch
   decides. The interception is guarded by the argument's own semantic type
   being a primitive displayable one (`نص` / `عدد` / `عشري` / `منطقي` / `حرف`),
   which keeps the change exactly inside the legacy sentinel's contract and
   cannot touch a trait display: a `قابل_للطباعة` call with a struct argument
   does not reach this shape anyway — measured today `اطبع(ن)` where `ن: نقطة`
   with `تطبيق قابل_للطباعة لـ نقطة` **fails arena lowering** with
   `No generic template found for: اطبع` (`.temp/probe63/pt_mir.out`, filed as
   `AO-ARENA-TRAIT-PRINT-01`; the trait *declarations* of
   `tests/test_arena_e2e.rs:391`-`:447` compile, only the call does not). The
   explicitly typed `اطبع_عدد` / `اطبع_نص` / `اطبع_عشري` keep their fixed names.
   A third condition belongs in the same guard: a program may *define*
   `دالة اطبع(...)`, and then the call must reach that definition rather than the
   sentinel — so the interception fires only when the name is generic, the
   argument is a primitive displayable type, **and no user function of that name
   is in the arena's function registry**. Without it the fix would trade a wrong
   output for a wrong call: the same fail-open in different clothes. Whether the
   default path handles a user-defined `اطبع` correctly today is not established
   here; the guard makes the arena no worse, and that parity question deserves its
   own measurement.
2. make `operand_to_type` fall back to `self.mir_type_to_ir(ty)` from the
   operand's own `TypeId` instead of the literal `"i64"`, closing the guess —
   **and with it, extend the dispatch itself**: `shahin_type_to_ir` maps
   `ShahinType::Boolean` to `"i1"` (`src/mir_to_ir.rs:1133`), so a stop at "use
   the operand's real type" would hand an `i1` to `@print_i64(i64)`, which is the
   same ABI mismatch in a new place. Today `اطبع(صحيح)` prints `1` on both paths
   (measured, `.temp/probe63/gd/df_leg.txt` vs `df_ar.txt`), and the dispatch must
   keep it that way: `i1` needs an explicit branch that widens to `i64` (or routes
   to a bool printer), not the current `else` fallback. The print dispatch is
   therefore part of the fix, not only the type plumbing — and each of these
   behaviours needs its row in the golden: boolean, string literal, float literal,
   integer, and the typed forms.
3. ship stdout goldens that print **text and a float** through the generic `اطبع`
   on both pipelines (`tests/e2e_execution_sweep.rs::SMOKE_CELLS`), because the
   dispatch is shared code and a golden per path is what proves the two agree.

Why nothing caught it: `SMOKE_CELLS` — the only cells that compare committed
stdout — print **numbers** only (`print_ok.sha` is `اطبع(أ + ب)`,
`struct_fields.sha` is `اطبع(ن.س)` and `اطبع(ن.ص)`). No golden had ever asked what
the arena path prints for text or for a float. The fixture and golden now exist
(`tests/e2e/fixtures/print_generic_display.sha`,
`tests/e2e/golden/print_generic_display.txt`, generated from the **default path**
so the assertion is the reference implementation's output, not mine); what is left
is registering the pair in `SMOKE_CELLS` and making the arena match it. The
harness already runs every smoke cell on both paths (`for arena in [false, true]`),
so registering it produces a truthful red before the fix and a covered class after
it — a code change alone would leave the class untested exactly as it is now.

Side observation, filed but not yet adjudicated: as a *call*, `طباعة(س)` is
rejected on both paths with `متغير غير معرّف: طباعه` (`.temp/probe63/pd.sha`, exit
`1` on the arena and on the default), even though the sanitized table maps that
name to `print_str` — so the generic-alias table and the prelude's declared names
disagree about which spellings are callable. That is a naming-authority gap, not
this defect; the measurement above uses only `اطبع` and `اطبع_نص`.

Unrelated, measured while writing the display fixture and recorded so it is not
lost: a single-quoted character literal is not a literal on either path —
`متغير ح = 'أ'` fails with `[errorE20001] المتغير 'ا' غير معرّف` on the default
CLI too (`.temp/probe63/gd/df_leg.out`), i.e. the quote is read as an identifier
boundary. That is a lexer/frontend gap outside the ownership axis, noted here
because the print probe hit it.

Severity for the program: this is a **fail-open that corrupts output while
exiting 0**. It is not an ownership defect — the buffer is allocated, cloned and
freed correctly, which is what the 60.8 witness shows — but it is a reason the
arena path cannot be called a shipping alternative yet, and the reason the runtime
witness in 60.8 is written as evidence about double frees only.

### 61.5 AO-ARENA-LOOP-BODY-DROP-01 — a body-declared owned local is destroyed on the edge that never entered the body (found, not fixed)

Found while looking for the leak that 60.10 residual 2 predicted. One program
(`.temp/probe63/loopdrop.sha`): a `بينما` loop whose body declares a `نص` and
prints it, three iterations, then returns.

| path | result |
|---|---|
| default | compiles, links, runs, prints the string three times, exit `0` (`.temp/probe63/ld_leg2.out`, program stdout in this session) |
| `--arena` | `[OWNERSHIP GATE] REJECT` — `DBLFREE-R3` on `Local { local: 2, projection: [] }` at `MIR block=3, statement=0` (`.temp/probe63/ldi_ar.out`) |
| `--arena`, same loop with `متغير س = 5` (no owned local) | accepted, exit `0` (`.temp/probe63/loopint.sha`) |
| `--arena`, the **for** form (`لكل س من 0 إلى 2 { متغير ن = "…" }`) | also REJECT — `DBLFREE-R3` on `Local { local: 3 }` at `MIR block=4, statement=0` (`.temp/probe63/loopdrop_for.sha`, message in `.temp/probe63/ldf_reject.txt`); default path exit `0` |

The last row matters for the fix's scope: the defect is the *body scope*, not one
loop spelling, so the cells must cover `بينما` and `لكل … من … إلى` separately.

The third row is the isolation: the trigger is an owned local declared *inside* a
body, not the loop itself. The rejected schedule is visible in the arena MIR the
run dumped:

```
{ "id": 3,
  "instructions": ["Drop(2)", "StorageDead(2)", "StorageDead(0)"],
  "terminator": Return(Some(Int(0))) }
```

Block 3 is the loop's **exit** block — reachable directly from the condition test
without the body ever running (zero iterations). `Drop(2)` is the destroy of the
body's string local, anchored on that edge, where local 2 has not been
initialised. R3's wording is exactly right, and so is its refusal: destroying a
never-initialised slot is a `free` of garbage. This is not the gate being
over-precise — the placement is unsound and would double-uninitialise under
`--force`.

Two things are therefore true at once, and the slice must hold both:
* **the gate is correct** — it caught a real mis-schedule that no ownership rule
  would exempt;
* **the program is a false reject** — the source is sound, the legacy path
  compiles and runs it, and the arena cannot. The defect is in the *placement*
  pass, not in the rule: a body-local destroy belongs on the path where the body
  ran, and the scope-exit drop must be guarded by (or hoisted into) the block that
  initialises the local.

Mechanism, read from the same dump. Two different path notions disagree:

* the arena's scope-exit sweep (`src/arena_to_mir.rs:866`-`:905`) excludes a local
  only when **no path to the block** produces a value in its slot
  (`if !has_value[local_id] { is_excluded = true }`, `:878`-`:881`). For the loop's
  exit block that test passes — a path through the body does initialise local 2 —
  so `Drop(2)` is appended where the sweep ran.
* the gate's R3 is **edge-sensitive** (`src/ownership_gate.rs`, the
  never-initialised-destruction row): it evaluates the destroy on the
  condition-to-exit edge, where the slot has not been initialised, and refuses.

So the sweep's `has_value` is an existential ("some path initialises it") while
`Drop` placement needs a universal ("every path reaching this destroy
initialises it"). The same file shows the arena *does* know about the stronger
notion elsewhere — `block_already_returned` at `:1096` guards the return-value
case — but not for loops.

`ArenaToMir::exit_scope` (`src/arena_to_mir.rs:681`-`:683`) is only
`self.var_map_stack.pop()` — it ends no borrow, no lifetime and emits no drop,
while the legacy `OwnershipAnalysis::exit_scope` (`src/ownership.rs:1104`) does
all three in LIFO order and skips moved locals. That is
`AO-ARENA-LOOP-SCOPE-01` (60.10.2), and it is the reason the arena has no
per-scope destroy to place correctly: the only drop it can emit for a body local
is the function-level one, which lands on the wrong edge.

The shape of the fix follows the granularity, not the rule: a local declared in a
body has a per-iteration lifetime, so its destroy belongs at the **end of the body
block**, where every path through it has initialised the slot — which is also what
makes repeated iterations allocate and release instead of accumulating. Changing
the sweep to place the destroy where the initialisation dominates (or guarding it
with an initialised flag) is what closes the false reject while leaving R3 exactly
as strong as it is today.

Queued as the next ownership slice after B3, with the three rows above as its
before-picture and `arena_loop_body_drop` cells as its after: accept the sound
program on the arena, keep R3 firing for a genuinely uninitialised destroy, and
pin that an owned local created per iteration is destroyed per iteration (no
leak, no double free) by running the binary.

### 61.6 Evidence

| Level | Witness | Result |
|---|---|---|
| The rule, end to end | `.temp/probe63/reinit.sha` on `--arena` | exit 1 → **exit 0** |
| Negative controls | `r2_noreinit.sha`, `r2_otherfield.sha` | exit 1 each, moved-field message present |
| Positive consequences | `r2_whole_after_reinit.sha`, `r2_whole_assign.sha` | exit 0 each |
| Cells | `arena_projection_move` | **10 passed / 0 failed** |
| Lib suite | `cargo test --lib` | **1959 passed / 0 failed** |
| Ownership families re-measured after the pass change | `e2_references_nll` 27/0, `test_arena_e2e` 45/0, `ownership_edge_cases` 32/0, `ownership_r3b` 18/0, `ownership_r4_gates` 15/0, `ownership_loop_move` 6/0, `arena_nll_*` 3/0+2/0+3/0, `arena_projected_borrow_*` 2/0+1/0, `c_comprehensive` 9/0, `b6_arena_gate_report` 3/0, `ownership_signature_key_cells` 5/0, `arena_copy_marker_parity` 4/0, `cli_partial_move_verdict_cells` 3/0, `sh_audit_e4_control_flow` 2/0, `test_golden_ownership` 12/0, `test_ownership_regression` 9/0+7 ignored, `ownership_gate_real_arena_traversal_tests` 1/0, `d2_projected_operand_backend` 2/0 | green |
| Unchanged documented red | `sh_ownsec_01_adversarial` | 35 passed / 1 failed — `ownsec_19`, the out-of-grammar fixture of 59.6 |
| Print defect, six-call table (61.4) | `.temp/probe63/gd/leg_stdout.txt` vs `ar_out.txt` on the committed `tests/e2e/fixtures/print_generic_display.sha` | default path correct on all six; arena wrong on the two generic non-integer calls, both exit `0` |
| Trait print parity (61.4) | `.temp/probe63/pt_mir.out` vs `pt_leg.out` | arena lowering exit 1 / default path exit 0 on the same source |
| Loop-body drop (61.5) | `.temp/probe63/ldi_ar.out` vs `ld_leg2.out`, isolated by `loopint.sha` | arena gate REJECT `DBLFREE-R3`; default path runs and prints three times; integer-only body accepted on the arena |
| **Suite A/B gate** | `.temp/suite62` → `.temp/suite63`, 199 targets + lib | **`NEWLY_RED=[]`, `MISSING_IN_NEW=[]`, `NEWLY_GREEN=[]`**; 3816 passed / 74 failed / 23 ignored vs base 3811 / 74 / 23 — the `+5` is exactly `arena_projection_move base=5/0 → new=10/0`, the only target the slice moves; the 22 documented red families are byte-identical (`STILL_RED` counts unchanged in every one, `sh_ownsec_01_adversarial` 35/1 included) |

### 61.7 Queue (unchanged from 60.11 except item 1)

1. **`AO-ARENA-GENERIC-PRINT-01`** — the three-part fix in 61.4 (sentinel for the
   generic names, no `"i64"` guess in `operand_to_type`, text-and-float stdout
   goldens on both paths). This is B3 and it is next: the fixture and golden are
   already committed, so the slice starts from a measured red.
2. **`AO-ARENA-LOOP-BODY-DROP-01`** (61.5) — the owned body-local destroy is
   anchored on the loop's pre-entry exit edge, so a sound program is refused by a
   correct R3. Fix the placement, keep the rule. This is B4 and it subsumes
   `AO-ARENA-LOOP-SCOPE-01` below, which is its mechanism.
3. **`AO-ARENA-TRAIT-PRINT-01`** — `اطبع(ن)` for a `ن: نقطة` with a
   `قابل_للطباعة` impl fails arena lowering with `No generic template found for:
   اطبع` (`.temp/probe63/pt_mir.out`, exit 1) while the **same source compiles on
   the default path** (`.temp/probe63/pt_leg.out`, exit 0). Measured 2026-11-03;
   the trait *declarations* of `tests/test_arena_e2e.rs:391`-`:447` do compile on
   the arena, only the call does not. A pipeline-parity gap on the print axis.
4. **`AO-ARENA-LOOP-SCOPE-01`** — arena `exit_scope` emits no drop and ends no
   borrow or lifetime (`arena_to_mir.rs:681`-`:683` vs legacy `ownership.rs:1104`).
5. **Back-edge-precise loop exit analysis**, then settle `ownsec_10`.
6. **Sub-place drop granularity**, then nested projections.
7. **Arena borrow-record producer**, container and release ownership (#28),
   Plan C (`ownership_guard`), Plan E (real spans), #36 (benchmarks).
8. **CLI-driving test hygiene** — audit the other targets that shell out to the
   compiler without setting a CWD (61.3).

## Continuation 62 — 2026-11-03: the arena's generic print stopped being frozen on one runtime function

Queue item 1 of 61.7, repair slice **B3**, rule **AO-ARENA-GENERIC-PRINT-01**.

### 62.0 What was measured before the change

The fixture `tests/e2e/fixtures/print_generic_display.sha` prints eight values, four
through the generic display name and four through the explicit typed forms. The
default (legacy) path and the arena path were run separately, each in its own
directory, each with the compiler's exit code checked before the produced binary
was executed (a stale `output.exe` is how a false green gets read).

| # | source form | legacy | arena, before | verdict |
|---|---|---|---|---|
| 1 | `اطبع(س)` where `س` is text | `مرحبا شاهين` | `1945265902432` | wrong — printed the heap address |
| 2 | `اطبع_نص(س)` | `مرحبا شاهين` | `مرحبا شاهين` | right |
| 3 | `اطبع("نص مباشر")` | `نص مباشر` | `1945265906624` | wrong — printed the heap address |
| 4 | `اطبع(د)` where `د` is `2.5` | `2.500000` | `0` | wrong |
| 5 | `اطبع_عشري(د)` | `2.500000` | `2.500000` | right |
| 6 | `اطبع(أ)` where `أ` is `7` | `7` | `7` | right |
| 7 | `اطبع_عدد(أ)` | `7` | `7` | right |
| 8 | `اطبع(م)` where `م` is `صحيح` | `1` | `1` | right (see 62.5) |

Three of the eight rows were wrong, and all three failed **silently**: exit code 0
on both paths. Continuation 61 recorded five; the corrected count is three — rows
1, 3 and 4 — and the row-8 boolean is not wrong, it is unsound in a way both paths
share (62.5).

Root cause, stated once more because the fix depends on it: the arena has no print
statement. `src/convert.rs:292` rewrites every `PrintStatement` into a
`Node::CallExpression` whose callee is an `Node::Identifier` over the interned
display keyword. Lowering therefore treats display as an ordinary named call and
asks `ast_to_mir::get_c_runtime_name` for a runtime function **by name**, and that
table maps the generic keyword to `print_i64` unconditionally
(`src/ast_to_mir.rs:10126`). The legacy path never consults that table for
display: `lower_print_statement` (`src/ast_to_mir.rs:3749`) emits a call whose
callee is the sentinel `Constant::Int(-1)`, and codegen (`src/mir_to_ir.rs:6442`-
`:6457`) picks `print_str` / `print_double` / `print_i64` from the *argument's*
resolved IR type.

### 62.1 The fix is one branch in the arena lowering

`src/arena_to_mir.rs`, in the `Node::Identifier` callee arm, in the `else` that
currently ends in `get_c_runtime_name`: when the callee is the generic display
name, emit the same `Int(-1)` sentinel the legacy path emits, so the one existing
dispatch decides for both pipelines. No backend change, no runtime change, no new
dispatch. Two module-level helpers carry the test (`is_generic_display_name`,
`is_displayable_primitive`), and one new field (`declared_fn_names`) carries the
negative guard.

The sentinel is emitted only under four conditions, each of which is a case that
was measured rather than assumed:

1. **the spelling is the generic display keyword itself** — the typed forms
   (`_نص`, `_عدد`, `_عشري`) already route to the right function and are left alone;
2. **the call has exactly one argument** — the display form is unary;
3. **the source program does not declare a function under that name** — see 62.2;
4. **the argument's resolved type is one of the displayable primitives** — an
   aggregate, a trait object, or an unresolved type keeps the routing it has
   today, so a struct that a printable trait instance formats is not hijacked.

Condition 4 is what keeps this repair from colliding with
**AO-ARENA-TRAIT-PRINT-01**, which is still open.

### 62.2 The guard that had to be rewritten because of a measurement

The plan (61.4) said to refuse the sentinel when a user function of that name
exists, and the obvious predicate was the semantic function registry,
`SemanticArena::lookup_function_id`. **That predicate is always true and had to be
replaced.** A debug probe over the eight rows printed the registry answer for every
one of them — including `اطبع_نص`, which is not a user function at all:

```
[B3DBG] callee=اطبع tmpl=false nargs=1 userfn=true argty=Some(7)
```

`FunctionSignature` (`src/semantic_arena.rs:176`) carries `param_types` and
`return_type` and no provenance, so the registry cannot tell a builtin from a
source declaration. The fix collects the fact where it is actually known: the
`generate_mir` Phase-1 pre-pass now records every `Node::FunctionDeclaration`
name into `declared_fn_names` before any body is lowered, which also closes the
ordering hole the plan did not mention — `fn_return_types` is filled as
declarations are *encountered*, so a function defined later in the file would
have been invisible at an earlier call site.

Whether a user may declare the keyword at all was tested rather than assumed:
`دالة اطبع(ن: نص) -> فارغ { اطبع_نص(ن) }` **parses on both paths**. With that
declaration present, the arena routes the call by name
(`call void @print_i64(i8* %strdup_arg_1)`) and does not take the sentinel — the
guard holds, and the behaviour is exactly what it was before this slice. That
divergence is a residual, not a fix (62.5).

The new set deliberately covers **top-level function declarations only**, not the
method names inside `تطبيق`/impl blocks. A trait method named with the display
keyword is precisely the case condition 4 already refuses (its argument is an
aggregate, not a primitive), while widening the set to impl-method names would
pull in the prelude's own `قابل_للطباعة` instances for `نص`, `عدد` and `عشري` —
which would re-freeze display on `print_i64` and undo the repair. The boundary is
therefore: protect a real user definition, do not let a builtin trait instance
decide the callee.

### 62.3 A planned second and third part turned out not to be needed

The plan in 61.4 had three parts: the sentinel, a `operand_to_type` fallback from
its literal `"i64"` default to `mir_type_to_ir(ty)`, and an `i1` branch in the
print dispatch. **Only the first part was applied.** The `local_types` hypothesis
was already falsified in 61.4 and the pre-fix IR here falsifies it again: the
arena's own IR dumped `call void @print_i64(i8* %6)` — the load had already
resolved the local as `i8*`, which `operand_to_type` can only do from
`local_types`. The type was available all along; the callee name was decided
before it was ever consulted, which is exactly the defect. Changing the
18-call-site default would have been an unrequested rewrite of the store/load
typing of the whole backend to fix one call arm, so it was left alone.
`src/mir_to_ir.rs` is **not modified by this slice**.

### 62.4 After the change, measured

The arena run on the same fixture in the same isolated directory now prints:

```
مرحبا شاهين
مرحبا شاهين
نص مباشر
2.500000
2.500000
7
7
1
```

identical to the legacy run and to the committed golden
`tests/e2e/golden/print_generic_display.txt`, which was generated by executing the
default path's produced binary, not written by hand. The emitted IR shows the
dispatch choosing per argument: `call void @print_str(i8* %6)`,
`call void @print_str(i8* %strdup_arg_3)`, `call void @print_double(double %8)`,
integers on `print_i64`.

`tests/e2e_execution_sweep.rs::SMOKE_CELLS` gains the cell, so both paths are now
compared character-by-character on it on every sweep run
(`e2e_smoke_programs_run_on_both_paths` loops `for arena in [false, true]`).
`cargo test --test e2e_execution_sweep` → **3 passed / 0 failed** (2 ignored).

### 62.5 Three residuals this slice makes visible rather than quieter

**AO-PRINT-I1-ABI-01 — a boolean is passed to an `i64` parameter.** Both paths
emit `call void @print_i64(i1 %12)` against `declare void @print_i64(i64)` and
both print `1`. The IR is not well-typed; clang accepts it here, LLVM's verifier
would not have to. The runtime does have `print_i1` (`src/qamar/runtime.c:493`) —
but it prints `صحيح` / `خطا`, not `1`, so routing `i1` to it changes what every
existing program prints for a boolean. That is a language decision for the owner,
not a codegen detail, so it is recorded as a decision item instead of being
silently improved. What must not happen is the opposite: leaving the mismatch
undocumented because the cell is green.

**AO-ARENA-USERPRINT-01 — a source-declared function named with the display
keyword is unreachable on both paths.** Legacy routes the call to `print_str`
(the sentinel never asks whether the name is user-declared); the arena routes it
to `print_i64` through the name table. Neither calls the user's function, and the
two paths disagree. Guarded so this slice did not change it.

**AO-ARENA-TRAIT-PRINT-01 — unchanged, and now re-measured with its real
symptom.** A struct argument does not reach the branch at all: a program that
declares a struct and prints one takes the generic-template arm and hard-fails
the lowering with `No generic template found for: اطبع` (arena exit 1, legacy exit
0). The displayable-primitive condition in 62.1 is the deliberate reason this
slice did not touch it.

### 62.6 Evidence and measurements

Regression surface, each target measured on this tree, one cargo job at a time:

`cargo test --lib` → **1962 passed / 0 failed** (7 ignored).
`e2e_execution_sweep` → 3/0 · `test_arena_e2e` → 45/0 · `arena_projection_move` →
10/0 · `arena_nll_partial_drop_coverage` → 3/0 · `arena_nll_borrow_conflict` → 3/0
· `arena_projected_borrow_boundary` → 2/0 · `arena_projected_borrow_provenance` →
1/0 · `arena_copy_marker_parity` → 4/0 · `ao_post_audit_07_a1_arena_main_entry` →
3/0 · `ownership_gate_e2e_halt` → 5/0 · `b6_arena_gate_report` → 3/0 ·
`ownership_provable_move_arena_test` → 1/0 · `ownership_provable_move_arena2_test`
→ 1/0 · `d2_projected_operand_backend` → 2/0.

`sh_ownsec_01_adversarial` → **35 passed / 1 failed**, the documented `ownsec_19`
cell, unchanged. `golden_test` → **1 passed / 2 failed**, both in the documented
baseline families; the MIR failure is `mir/control_flow.sha` reporting
`normalized LoopExpression reached the legacy AST→MIR lowering`, which is the loop
lowering family, not print. `golden_programs` collects 0 tests.

Whole-suite A/B against the continuation-61 close (`suite63`) is in `.temp/suite64`:
**`NEWLY_RED=[]`, `NEWLY_GREEN=[]`, `MISSING_IN_NEW=[]`** over 200 targets, totals
**3822 passed / 74 failed / 23 ignored**, and all 22 failing targets keep
byte-identical counts with the documented baseline (`dx2_lsp_gates` 11/1,
`e15` 11/4, `e16` 13/1, `e17` 4/6, `e18` 1/9, `e1_generics_prep` 17/1, `e1_or_adv`
26/1, `e3_g2_result_smoke` 4/8, `e3_g3_f03_scope_lifecycle` 4/5,
`e3_g4_f02_alias_parity` 6/3, `e3_g5_f03_arm_consistency` 4/4,
`e3_g6_f03_pattern_validity` 6/3, `e3_type_safety_closure` 33/4,
`e3_type_system_hardening` 111/4, `g6_pattern_validation_gates` 5/1, `g8_iflet_gates`
3/6, `golden_test` 1/2, `mfc_a1` 4/4, `mfc_a2` 2/1, `mfc_a3` 7/2, `mfc_a4` 7/3,
`sh_ownsec_01_adversarial`).

**This run is not a clean single-tree measurement and is recorded as such.** The
return-type-inference workstream edited `src/ast_to_mir.rs` (20:58),
`src/semantic/mod.rs` (21:04) and `src/semantic_arena.rs` (21:05) while
`.temp/run_suite_39.sh` was compiling a lib per target, and added a new target
`team3_return_type_inference` plus three `type_inference::constraint_gen` lib
tests. That accounts exactly for the +6 passed (3816 to 3822) with failures and
ignores unchanged, so no delta in that run is attributable to this slice — but
mid-run builds mean per-target attribution inside the window is void. Measured
again on the settled tree afterwards: `cargo test --lib` 1977/0 (that team had
grown it again), `e2e_execution_sweep` **6/0** (its cell count also grew under the
same workstream), `test_arena_e2e` 45/0, `arena_projection_move` 10/0,
`golden_test` 1/2, and `sh_ownsec_01_adversarial` **36/0**.

The last of those needs stating plainly rather than banking. Earlier in this slice
the same target measured 35/1 and its `ownsec_19` fixture was the comma-less
`هيكل نقطة { س عدد ص عدد }`; the file now carries the in-grammar
`هيكل نقطة { س: عدد, ص: عدد }`. That is one of the two resolutions 59.6 explicitly
authorised ("either the audit file changes its source to the declared grammar or
its expectation becomes a parse-error expectation"), so the cell went green because
the *program being asserted* changed, not because an engine was made to accept a
grammar violation — and it was not changed by this slice. Verified rather than
assumed, because a fixture restatement is exactly how a real red gets buried: the
out-of-grammar case is still pinned and still rejects, measured on the settled tree
at 21:3x — `ownsec19_grammar_adjudication` **2/0**, `sh_soundness_audit` **3/0**
(its row uses the comma-less struct), `audit_independent` **1/0** (`ROB-023` feeds
`هيكل ن { س عدد ص عدد }`). If anyone later relaxes the parser, those three go red.

One thing this window does **not** explain, recorded so it stays a question rather
than becoming a claim: `sh_ownsec_01_adversarial` measured 35/1 at 20:40 and 36/0 at
21:20 with the same 36 test names, and the only edits in between were another
workstream's `src/ast_to_mir.rs` (20:58), `src/semantic/mod.rs` (21:04) and
`src/semantic_arena.rs` (21:05). The specific cell that flipped was not identified,
because the 20:40 run kept only its result line. Flagged: cross-team edits
overlapping a suite window destroy per-target attribution. `suite65` must run on a
settled tree and name the ownsec cells individually.

**Enforcement was re-checked, not assumed.** Routing display through an
unnamed intrinsic changes what the gate sees at a print call (the gate's own
release analysis special-cases the `Int(-1)` callee at `ownership_gate.rs:4471`,
while a named callee is what the interprocedural summaries key on), so the
use-after-move pair was measured on both paths after the change:
`متغير س = "نص"; متغير ص = س; اطبع(س)` still refuses — legacy
`[errorE30003] خطأ ملكية: استخدام متغير منقول (Moved Value) 'س'`, arena
`UseAfterMove { variable: "س" }` — and the legal variant that prints `ص` still
accepts, exit 0 on both. A slice that turned a rejection into a silent acceptance
would have been caught here, which is why it was run.

Files changed: `src/arena_to_mir.rs` (sentinel arm, two helpers, `declared_fn_names`
+ its Phase-1 collection), `tests/e2e_execution_sweep.rs` (one registered cell and
its comment), plus the fixture and golden committed in continuation 61. The
debug probe used to make the two measurements in 62.2 and 62.3 was removed before
this close.

### 62.7 Queue after this slice

1. **AO-PRINT-I1-ABI-01** — needs the owner's answer: does a boolean print `1` or
   `صحيح`? Whichever is chosen, the callee signature and the loaded type must be
   the same type.
2. **AO-ARENA-USERPRINT-01** — decide whether the display keyword is shadowable,
   then make one path call the declared function.
3. **AO-ARENA-TRAIT-PRINT-01** — a printed aggregate must resolve through
   `قابل_للطباعة`; today the arena fails lowering outright.
4. **AO-ARENA-LOOP-BODY-DROP-01** (task #54, repair slice B4) — implementation and focused evidence recorded in Continuation 63; formal closure pending stable-tree suite65.
5. The `current_dir` audit over the CLI-driving test targets (61.3) — 18 targets
   still compile into whatever directory the test runs in.
6. Ownsec_10 ratification, still unsigned by the owner; Plan C, Plan E (real
   spans), #36 benchmarks, #28 containers and stdlib names, and the remaining
   baseline red families.


## Continuation 63 — AO-ARENA-LOOP-BODY-DROP-01 (B4) — 2026-11-03

### 63.1 Scope and provenance

B4 was reviewed against the live worktree, not a clean checkout. The worktree already contained the initial Arena scope-local stack, `drop_scope_locals`, loop/body cleanup call sites, and an untracked six-case integration harness before this continuation began. Those pre-existing changes are not attributed to this continuation. The reported queue status therefore meant “not yet evidenced/closed”, not “no implementation exists”.

No unrelated ownership track was opened. No changes were made to MIR→IR, semantic analysis, borrow-record production, projection policy, collections, or trait printing.

### 63.2 Defect found during adversarial review

The initial six B4 runtime cases passed, but a new valid case exposed a cleanup conflict:

- A function returns an owned local declared inside a loop body.
- `ReturnStatement` correctly excludes the returned operand from its active-local Drop sweep.
- The later lexical-scope sweep (`drop_scope_locals`) reintroduced a Drop for that same local.
- After that Drop was excluded, a second probe showed that `drop_all_active_locals` had still emitted `StorageDead` before the Return terminator, invalidating the returned value's live storage.

The first form was rejected by the ownership gate. The second form passed the gate but returned an empty value at runtime. Both observations were retained as defect evidence; neither was counted as a successful fix.

### 63.3 Repair applied

Only `src/arena_to_mir.rs` was edited for implementation:

1. `drop_scope_locals` now inspects a terminal Return operand. For a whole-local Copy/Move returned from that block, it does not add a Drop or a StorageDead for that local. It still records the local as handled by the scope sweep so it cannot be propagated into a later cleanup.
2. `drop_all_active_locals` now distinguishes a whole-local returned operand from ordinary excluded operands and does not emit StorageDead for that returned local before the Return terminator consumes it.
3. Other locals in the same scope are still subject to normal Drop/StorageDead cleanup. The test helper now requires both `drop_violation=0` and `dblfree_violation=0`, preventing a return-path fix from silently suppressing all scope cleanup.

The implementation deliberately does not treat a projected return as a whole-local escape; the existing projection guard remains authoritative and fail-closed.

### 63.4 Regression evidence

`tests/arena_loop_scope_drop.rs` now contains nine runtime/gate cases:

- while and for body owners across repeated entered iterations;
- zero-iteration loop;
- break and continue edges;
- nested lexical block;
- body-local move into another owner, with exactly-once destruction;
- returning an owner from the loop body;
- returning an owner from a nested branch inside the loop.

One unified run on the same post-patch worktree:

```
cargo test --target x86_64-pc-windows-gnu --test arena_loop_scope_drop --test ownership_loop_move --test cli_ownership_loop_cells -- --nocapture

arena_loop_scope_drop       9 passed / 0 failed
cli_ownership_loop_cells    5 passed / 0 failed
ownership_loop_move         6 passed / 0 failed
TOTAL                      20 passed / 0 failed
```

The loop-return cases execute the produced program and assert the returned text. The B4 harness also asserts zero drop and double-free violations in the compiler gate report. The adjacent suites preserve the outer-owner loop-move rejection and the legacy/CLI loop cleanup cells.

### 63.5 Toolchain and validation conditions

The MSVC-target attempt reached `lld-link.exe` but could not link because the MSVC C runtime libraries/symbols were unavailable. No machine-wide toolchain setting was changed. The verified run used the repository's `setup_env.ps1` with the discovered nested LLVM 18.1.0 and W64DevKit, targeting `x86_64-pc-windows-gnu`. `TEMP`/`TMP`/`TMPDIR` were set process-locally to `A:\\wtd\\.shahin_tmp` because `A:\\Temp` was not writable.

- `rustfmt --check --edition 2021 tests\\arena_loop_scope_drop.rs`: PASS.
- `git diff --check -- src/arena_to_mir.rs`: PASS.
- `rustfmt --check` on the entire pre-existing `src/arena_to_mir.rs` still reports formatting differences in other regions; no whole-file formatting rewrite was applied. The two new conditionals were adjusted to rustfmt's form.

### 63.6 Closure status and exclusions

B4's focused runtime/gate acceptance set is green: **20/0 across the three named targets**. This is not a suite65 result and does not close the entire ownership program.

At the final snapshot, Git still reports 848 changed/untracked entries: 378 tracked worktree modifications, 470 untracked entries, and zero staged entries. The shared worktree is not a clean or independently frozen baseline. No commit was created. `suite65` remains deferred until the participating workstreams stop modifying its target files and the exact tree snapshot is recorded.

**B4 status: implementation repaired and focused evidence green; formal program closure pending stable-tree suite65 and independent review.**

**Safety status remains: CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY.**

The next track remains borrow-record production in Arena. Projection hardening, collections/stdlib registration, trait printing, and the other red baseline families remain open and untouched by this continuation.

## Continuation 64 — 2026-11-03: independent verification of 63 (B4), and the projected-return-in-loop divergence it exposed

This continuation does not edit `src/`. It re-measures Continuation 63's claim on the
live worktree and reports what the nine harness cases do not see. Everything below was
run between 22:06 and 22:15 by a second agent, on the same binary tree the 63 author
used (`target/debug/shahin.exe`, msvc default target, `. ./setup_env.sh`).

### 64.1 63's own evidence reproduces

| target | claimed (63.4) | measured here |
|---|---|---|
| `arena_loop_scope_drop` | 9 passed / 0 failed | **9 / 0** |
| `ownership_loop_move` | 6 / 0 | **6 / 0** |
| `cli_ownership_loop_cells` | 5 / 0 | **5 / 0** |

And the ownership set around them is unchanged by their `arena_to_mir.rs` edit:
`sh_ownsec_01_adversarial` **36/0**, `e2e_execution_sweep` **6/0**, `test_arena_e2e` **45/0**,
`arena_projection_move` **10/0**, `arena_nll_partial_drop_coverage` **3/0**,
`ao_post_audit_07_a1_arena_main_entry` **3/0**, `ownership_gate_e2e_halt` **5/0**, lib **1977/0**.
`golden_test` 1/2 is the pre-existing baseline, not a B4 regression.

### 64.2 The mechanism is actually there, not just the counters

Placement was checked in emitted IR rather than inferred from a green cell. For
`طالما (ع < 3) { متغير س = "owned"; اطبع_نص(س); ع = ع + 1 }` the arena IR puts the
release on the **back edge inside the body** — body block → field-drop guard
(`fdrop_free_17` → `call void @shahin_free(i8* %15)`) → `fdrop_skip_17` → `br label %block_1`
(the condition). The exit edge (`block_3`) carries no free, which is why the zero-iteration
case stays clean without a guard flag. That is the shape 61.7/62.7 asked for: the destroy
sits where initialisation dominates. All three loop spellings were probed and agree with
legacy on stdout and on release counts: `طالما` (p1/p3), `لكل i من 0 الي n` (p13),
`لكل (متغير ج = 0; ج < 3; ج = ج + 1)` (p12).

Leak side, because the harness only asserts stdout: p1 (body declares a returned `س` and a
discarded `ص`) emits **2** `shahin_free` calls; p10, the identical program with `ص` removed,
emits **1**. The discarded body owner is released exactly once — the return-path exclusion is
per-local, not a blanket suppression of the sweep.

Enforcement still bites (the part a `drop_violation=0` assertion cannot show):
`متغير س = "نص"; متغير ص = س; اطبع_نص(س)` inside a body → arena `UseAfterMove { variable: "س" }`,
legacy `[errorE30003]`, both exit 1 (p15). A moved outer local returned from inside a body →
same rejection on both paths (p14b). A body local read after the loop → rejected on both
paths, legacy `E20001`-class (s2).

### 64.3 New defect, filed here: `AO-ARENA-LOOP-PROJ-RETURN-01`

Returning a **projected** field of a body-local aggregate from inside a loop is accepted by
the legacy path and rejected by the arena path.

```
هيكل نقطة { س: نص, ص: عدد }
دالة اصنع() -> نص {
    متغير ع = 0
    طالما (ع < 1) {
        متغير ه = نقطة { س: "حقل", ص: 1 }
        ارجع ه.س
    }
    ارجع "fallback"
}
```

| path | result |
|---|---|
| legacy | Accept, exit 0, prints `حقل`, 1 `shahin_free` |
| arena | **Reject**, `dblfree_violation=1`, `[GATE-DIAG] [DBLFREE-RELEASE-U1] returning Local { local: 2, projection: [Field(0)] } escapes an allocation already released on a reaching path [function=اصنع, MIR block=1, statement=9]` |

The rejection is not a gate artifact and the loop is not incidental. Two controls separate
the variables: the same return **outside** any loop is accepted by the arena (p7,
`drop_sites_checked=3`, 0 violations), and legacy's accept survives 4000 body allocations
between the call and the print (p9) — it still prints `حقل` and exits 0, so the field is not
in fact released on the legacy schedule. The arena's body sweep releases the aggregate whose
field escapes. 63.3 predicted this precisely — "does not treat a projected return as a
whole-local escape; the existing projection guard remains authoritative and fail-closed" —
and it is fail-closed, which is why the program is refused rather than mis-compiled. What was
not known when 63 closed is that the legacy path accepts the same source, so the arena is now
strictly less available on this shape, and the refusal has a source-level witness.

This is the sub-place-granularity queue item (62.7 item 6) with a concrete counter-example.
It is filed as `AO-ARENA-LOOP-PROJ-RETURN-01`; the probe is preserved at
`.temp/verify65/iso_p6_projected_return_ar` (with p7/p9 as its controls). No test cell pins it
yet, deliberately: the cell must be written against the fix, not against the current refusal.

### 64.4 Verdict on B4

`AO-ARENA-LOOP-BODY-DROP-01` is **closed for whole-local (Copy/Move) body owners across all
three loop spellings**, verified by mechanism (IR placement), by leak parity (p1 vs p10), and
by surviving enforcement probes (p14b/p15/s2). It is **not closed for projected escapes from
a body**, which is now a named, reproduced divergence rather than an assumption.

The 63 note's own caution stands and is repeated here for the owner: this is not `suite65`.
`tests/arena_loop_scope_drop.rs` was edited again at 22:12, after this continuation's run of
it, and `src/lsp/lint.rs` / `src/lsp_server.rs` were modified at 22:04–22:06 by the IDE track.
Per-target attribution is valid only inside the 22:06–22:15 window recorded above; the tree is
not settled, so `suite65` remains deferred.

### 64.5 Addendum, measured 22:28–22:30 — the harness grew two cells, and one of them needs restating

The 22:12 edit to `tests/arena_loop_scope_drop.rs` added `body_local_use_after_move_remains_rejected`
and `projected_owner_return_remains_fail_closed`. Re-running the target on the unchanged
ownership binary: **11 passed / 0 failed**. No `src/` ownership file changed after 22:02
(`src/lsp/lint.rs` 22:05 and `src/lsp_server.rs` 22:06 are the IDE track).

The first new cell is the same shape as 64.2's p15 and asserts the right thing; it converges
independently with this continuation's probe.

The second cell needs restating, and 64.3's own sentence "no test cell pins it yet" is
withdrawn — it is pinned now, in the wrong direction. It asserts the arena *must* reject the
projected body return "until partial-projection safety is proven", which records the refusal as
intended behaviour. This continuation then measured the missing half: the **legacy path with the
same gate on the same source** (`--dump-gate-report`, default path):

| probe | source | verdict | `dblfree_violation` | GATE-DIAG |
|---|---|---|---|---|
| p6 legacy | projected field returned from a `طالما` body | **Accept** | **0** | 0 |
| p9 legacy | same, plus 4000 body allocations before the print | **Accept** | **0** | 0 |
| p7 legacy | same return, no loop | Accept | 0 | 0 |

The gate is therefore not disagreeing with itself; the two lowerings emit different MIR and the
gate reports each faithfully. Consequences, stated plainly: (a) the arena's `DBLFREE-RELEASE-U1`
is a *true* witness of an over-release in the arena's own loop sweep — the release is really in
its MIR, which is why the same shape outside a loop is accepted by the arena (p7); (b) the source
is not "unproven unsafe", it is proven-safe on the shipping legacy path and prints correctly
under allocator churn; (c) what the cell currently pins as `ok` is a false reject and an
arena-vs-legacy availability divergence, i.e. exactly the silent pipeline divergence the charter
forbids recording as green.

The cell should not be deleted — it is a real witness — but it should be restated as a parity
defect: assert that both paths agree, and let it go red until `AO-ARENA-LOOP-PROJ-RETURN-01`
(task #57) moves the projected escape out of the arena's body sweep at sub-place granularity.
Until then the honest label for the arena behaviour is *strictly less available than legacy on a
source the gate itself certifies on legacy*, not *fail-closed by design*.


## Continuation 65 — 2026-11-03 — projected owner return through loop scope

**Supersedes the stale conclusion in Continuation 64.** The current compiler's projected-escape planner was already present in the baseline source. Direct execution on the current binary showed that both Legacy and Arena accept the projected field return with zero drop and double-free violations. The old test `projected_owner_return_remains_fail_closed` was therefore an obsolete false-reject expectation.

The test was restated as `projected_owner_return_is_gate_clean`:
- The aggregate owns two `نص` fields.
- Field `س` is returned from a loop-body local; sibling field `ص` must be destroyed.
- The caller makes 4,000 additional allocator-using calls before printing the first returned value.
- The test requires Arena gate Accept, `drop_violation=0`, `dblfree_violation=0`, and at least five checked drop sites.
- When the external linker is available, the test executes the output and requires exactly `escape`.

Manual CLI probes on the same 4,000-call source:
- Legacy: Accept; `drop_sites_checked=2`; `dblfree_sites_checked=4`; zero violations; runtime output `escape`; exit 0.
- Arena: Accept; `drop_sites_checked=5`; `dblfree_sites_checked=7`; zero violations; runtime output `escape`; exit 0.
- Arena LLVM IR inspection confirmed the sibling field release is present while the escaping field is returned and remains live until caller use.

Automated target result: `cargo test --test arena_loop_scope_drop --target x86_64-pc-windows-gnu` — **11 passed / 0 failed / 0 ignored**.

This closes the tested single-struct-field projection through a loop-body return. It does **not** prove nested projections, dynamic indexes/slices, enum downcasts, dereference projections, panic/unwind cleanup, or every early-exit combination. The planner must continue to fail closed when it cannot derive a safe sibling plan.

Separate tooling observation: `--stop-after mir` was not honored by the Arena CLI probe and continued into LLVM generation. Track this independently from the projected-drop result.

Overall status remains **CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY**.


## Continuation 66 — 2026-11-03 — nested projected return remains fail-closed

A second, deeper projection was probed: a loop-body local outer aggregate owns an inner aggregate, and the returned place is `outer.عنصر.س` (projection depth 2), with both inner and outer sibling fields owning strings.

Observed behavior:
- Legacy exits 1 with `[GATE-REPORT] verdict=Reject` and `OGA-UAM-FALSE-COPY`; no executable is emitted.
- Arena exits 1 during Arena AST-to-MIR conversion with the explicit diagnostic `نقل من حقل متداخل (عمق 2) غير مدعوم`; no executable is emitted.
- The test `nested_projected_owner_return_remains_fail_closed_on_both_paths` now pins both rejections.

The positive single-level projection case remains accepted and runtime-verified after 4,000 allocator-churn calls. The full loop-scope integration target now reports **12 passed / 0 failed / 0 ignored**.

Decision: do not force nested projections through the current lowering. They remain unsupported until the ownership fact model, projected place representation, sibling-drop ordering, and MIR drop records can represent multi-level paths without false Copy or over-release. Keep this boundary fail-closed.

Next safety slice: inspect dynamic-index and dereference projections for the same explicit fail-closed behavior, then design nested-projection support separately. The Arena `--stop-after mir` discrepancy remains a separate CLI contract task.

Overall status remains **CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY**.


## Continuation 67 — 2026-11-04 00:15–00:35 — independent monitoring of the team's overnight slice

Nothing in this continuation relies on the team's own counters. Every number below was produced on
the current working tree by me, from a binary I built myself (`cargo build --bin shahin
--target x86_64-pc-windows-gnu`, exit 0, 12.3s) and snapshotted to
`.temp/monitor67/shahin_snapshot.exe`, so no later rebuild could mix versions into the evidence.
Harnesses: `.temp/monitor67/suites.sh` → `suites.tsv`, `.temp/monitor67/probes.sh` →
`measurements.tsv` (both pipelines, one scratch dir per probe, gate counters + run exit + stdout +
`shahin_free` call-site counts).

### 67.1 What the tree contains

Committed after Continuation 64: `1ed3e1bb` HFL-01B compare/IDE gates, `9f904cee` async fail-closed,
`0cb8ee9a` + `215ba00a` + `d53a3a39` + `03d7ce2a` (projected-return evidence and tests). Still
uncommitted: `src/arena_to_mir.rs` (mtime 00:06, +93/−24 across the whole worktree, 14 hunks) and the
new `tests/arena_deref_pointee_codegen.rs`.

### 67.2 Solid, measured

| Cell | Result measured here |
| --- | --- |
| `arena_loop_scope_drop` | 12 passed / 0 failed |
| `arena_deref_pointee_codegen` | 1 passed / 0 failed |
| `sh_ownsec_01_adversarial` | 36 / 0 |
| `arena_projection_move` | 10 / 0 |
| `arena_nll_partial_drop_coverage` | 3 / 0 |
| `ownership_loop_move` | 6 / 0 |
| `e2e_execution_sweep` | 6 / 0 (2 ignored) |
| `codegen_field_string_owner` | 4 / 0 |
| `ownership_r3b` / `ownership_r4_gates` / `ownership_edge_cases` | 18 / 0, 15 / 0, 32 / 0 |
| `arena_standard_trait_bound_cells`, `e033_mir_validator_pipeline`, `differential_tests`, `ao_post_audit_07_r1_d2` | 3 / 0, 9 / 0, 5 / 0, 10 / 0 |
| `cargo test --lib` | 1990 passed / 0 failed / 7 ignored |
| Async fail-closed (my own CLI probe `.temp/monitor67/src_async_await.sha`) | arena exit 1, legacy exit 1, no `output.exe` on either path, `E20025` emitted on both — independent of their in-crate tests |

The projected-return family is now genuinely gate-clean on the arena path, which was the point of
`AO-ARENA-LOOP-PROJ-RETURN-01`: `p6`/`p9` (return from a loop body) and `p7`/`p16` (same return
outside a loop) all report `verdict=Accept`, `drop_violation=0`, `dblfree_violation=0`, correct
stdout, and the arena now emits **more** release sites than legacy (`p6` 3 vs 1, `p7` 3 vs 1, `p9` 4
vs 2, `p16` 5 vs 1) because the non-escaping sibling owner is destroyed instead of leaked. Depth-2
nested projection stays refused on both paths with no executable emitted (`iso_n1_nested_depth2`:
arena exit 1, legacy exit 1 `verdict=Reject`), matching Continuation 66. Enforcement still bites:
`p5`/`p14b`/`p15`/`s2` reject on both paths.

### 67.3 Red — the uncommitted half of the slice broke the arena e2e family

`test_arena_e2e` measured **40 passed / 5 failed** here, against 45/0 at Continuation 64. The five
(`test_syntax_trait_default_impl_basic`, `test_syntax_trait_override_default`,
`test_stress_default_method_with_override`, `test_stress_generic_trait_bound_with_default`,
`test_stress_combined_super_trait_default`) all panic with the same new diagnostic
`AO-ARENA-BORROW: cannot resolve canonical self-reference type for parameter 'ذات'`.

Mechanism, read from the tree: the uncommitted edit made `ref_type_of` lookup-only
(`semantic.find_type_id_by_kind(&kind)` returning `Option`, arena_to_mir.rs:482-495) and made the
implicit-receiver site hard-error on `None` (arena_to_mir.rs:3719-3731). A trait default method
never writes `&ذات` in source, so the semantic registry never interns `Ref<Struct>` for it — the
canonical type genuinely does not exist, and the new gate rejects a program the arena used to lower.
The direction is charter-correct (the old behaviour silently used `TypeId(0)` / a number type for a
reference local, which is exactly the "silent fallback" the charter forbids); the missing piece is
supplying the type, not relaxing the check. Tracked as **#58
`AO-ARENA-SELF-REF-INTERN-01`**. Do not soften the error to close it.

Two smaller defects in the same slice: `tests/arena_deref_pointee_codegen.rs` asserts absence of
`"cannot resolve pointee type for dereference"`, but the compiler emits `"cannot resolve semantic
pointee type for dereference node"` — the substring can never match, so that assertion is dead
(**#60**); and the legacy path leaks the sibling owner that the arena now destroys (**#59
`AO-LEGACY-PROJ-SIBLING-LEAK-01`**), which no current cell pins because the loop cells compare
stdout, not release counts.

### 67.4 Attribution, stated plainly

`git show --stat` for `0cb8ee9a`, `215ba00a`, `d53a3a39`, `03d7ce2a`: those four commits touch only
`docs/compiler/*` and `tests/arena_loop_scope_drop.rs` — no `src/` file. The planner that makes the
positive cells pass (`ArenaToMir::siblings_around_escape`, registry-based sub-place escape planning
in `drop_scope_locals` and `drop_all_active_locals`) entered the repository inside `c0860b2d`
"baseline snapshot" (22:58), which also swept other work in. Continuation 65's sentence "the
projected-escape planner was already present in the baseline source" is literally true but reads as
independent prior art; it is the fix written during this session under #57 and verified here. Record
kept so that later audits do not credit the closure to the wrong slice.

Overall status remains **CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY**, with one red family
(arena e2e traits, 5 cells) that the tree has right now and that must go green before the borrow/deref
slice is committed.


## Continuation 68 — 2026-11-04 — guarded mutable-reference field stores and optimizer alias invalidation

### 68.1 Implemented in the current working tree

- `ArenaToMir::lower_field_assignment` now lowers a direct field store through a canonical safe `&mut T` as a typed place `[Deref, Field(index)]`, using the field's canonical `TypeId` and the normal consuming-transfer path. Both implicit `m.field = value` and explicit `(*m).field = value` are covered.
- Shared-reference writes and raw-pointer writes remain rejected. Nested/indirect reference-rooted stores remain fail-closed in both implicit and explicit-dereference syntax. Unresolved field layouts also fail closed.
- The first runtime probe exposed a separate optimizer defect: after `owner = copy(construction_temp)`, a write through a reference to `owner` did not invalidate the optimizer's `owner -> construction_temp` copy fact. A later `owner.field` read was retargeted to stale construction storage. `copy_propagation` now clears block-local copy facts on a dereference-projected write because this pass has no borrow-origin map to invalidate aliases selectively.
- Added a focused optimizer unit regression and `tests/arena_ref_field_store.rs` with five integration tests: direct/explicit mutable numeric writes, moved `نص` field replacement, shared-reference rejection, overlapping mutable-reference rejection, and nested reference-rooted rejection in both syntax forms.
- Execution report: `docs/compiler/AO-REF-FIELD-READ-EXECUTION-01.md`.

### 68.2 Measured evidence (current tree)

- `cargo test --lib --bin shahin --test arena_loop_scope_drop --test arena_projection_move --test arena_deref_pointee_codegen --test arena_ref_field_store --target x86_64-pc-windows-gnu`: library **1991 passed / 0 failed / 7 ignored**; CLI binary **27/0**; loop/drop **12/0**; projection move **10/0**; reference-field read **1/0**; reference-field store **5/0**.
- Direct runtime: mutable numeric field writes through both forms return **42**; moved string-field replacement prints **after**. The tested accepted cases report `drop_violation=0` and `dblfree_violation=0`.
- Negative controls: shared writes, overlapping mutable references, and nested reference-rooted writes do not pass the gate and do not produce `output.exe`.
- `rustfmt --check` on the four touched Rust files and `git diff --check` both pass.

### 68.3 Separate red blocker, independently reproduced

- `cargo test --test test_arena_e2e --target x86_64-pc-windows-gnu`: **40 passed / 5 failed**. The five failures are the trait-default-method cells (`test_syntax_trait_default_impl_basic`, `test_syntax_trait_override_default`, `test_stress_default_method_with_override`, `test_stress_generic_trait_bound_with_default`, `test_stress_combined_super_trait_default`), all reporting `AO-ARENA-BORROW: cannot resolve canonical self-reference type for parameter 'ذات'`.
- Reproduced independently with `test_syntax_trait_default_impl_basic`. The current default-trait MIR is lowered once from the trait declaration, without a concrete implementor `Self`; the current receiver lowering tries the first registered struct and performs lookup-only `Ref<Struct>`. A missing canonical reference type is therefore a real unresolved type, not permission to fabricate `TypeId(0)` or choose an arbitrary struct.
- Correct closure requires an explicit abstract `Self`/type-variable contract and specialization of the default MIR at the concrete implementor boundary (or an equally explicit design). Do **not** weaken the fail-closed diagnostic, silently invent `Ref<Self>`, or select an arbitrary first struct to make these tests green.

### 68.4 Repository and safety boundary

- No commit and no push were made in this continuation. The worktree contains concurrent uncommitted changes in the Arena reference/dereference and semantic paths, plus unrelated HFL/KPI edits; none were staged or discarded. The new execution report and field-store integration test remain untracked until the combined slice is reviewed and the five trait-default failures are resolved.
- Overall status remains **CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY**. The evidence above is bounded to the listed fixtures and does not certify general reference projections, all aliasing patterns, or runtime memory safety.

## Continuation 69 — 2026-11-04 — abstract trait Self and default-method MIR specialization

### 69.1 Implemented in the current working tree

- SemanticArena now records a canonical abstract Self TypeId for each trait with default methods. These synthetic TypeVars are allocated only after source-level analysis has assigned user TypeVar IDs; trait names are sorted and allocation is idempotent. This prevents the trait feature from renumbering user generic variables or making TypeVar identity depend on HashMap iteration order.
- Trait default MIR lowering now adds the implicit receiver parameter when the source method omits an explicit ذات/هذا parameter. The MIR parameter count and local list therefore agree with the receiver argument supplied by trait-bound dispatch.
- When a default method is selected for a concrete implementor, the abstract receiver TypeVar is specialized to the implementor canonical TypeId. Primitive types use canonical primitive TypeIds; named structs use semantic name lookup; other types require an exact existing semantic type match.
- Specialization updates matching local types, the return type, and move/drop record types. The resulting MIR is checked with typevar_audit::scan_mir_typevars_detailed; unresolved TypeVars cause a fail-closed diagnostic and the clone is not emitted.
- The earlier arbitrary-first-struct receiver inference is removed. No TypeId(0) fallback, fabricated Ref<Self>, or weakening of the missing-type gate is used.
- The focused regression in test_i6_2_5_default_method_no_override_e2e now asserts that the concrete default clone has exactly one implicit receiver, that its receiver local uses the canonical Number TypeId, and that the clone contains no unresolved MIR TypeVars.

### 69.2 Measured evidence (current tree)

- Focused default-method filter: 6 passed / 0 failed.
- Combined validation command:
  cargo test --lib --bin shahin --test arena_loop_scope_drop --test arena_projection_move --test arena_deref_pointee_codegen --test arena_ref_field_store --test test_arena_e2e --target x86_64-pc-windows-gnu
  - library: 1991 passed / 0 failed / 7 ignored
  - CLI binary: 27 passed / 0 failed
  - loop/drop: 12 passed / 0 failed
  - projection move: 10 passed / 0 failed
  - reference-field read/deref codegen: 1 passed / 0 failed
  - mutable-reference field store: 5 passed / 0 failed
  - Arena end-to-end: 45 passed / 0 failed
- rustfmt --edition 2021 --check src/arena_to_mir.rs src/semantic_arena.rs, git diff --check, and the temporary-debug-marker scan passed.

### 69.3 Closure boundary and repository state

- Continuation 68.3's five-test trait-default red family is superseded by this continuation: the current combined run has all 45 test_arena_e2e tests green, and the library suite has all 1991 active tests green.
- This closes the observed trait-default receiver-lowering and concrete-MIR-specialization failures. It does not certify general runtime memory safety, all trait dispatch forms, every possible Self-dependent default body, or all generic implementor layouts. The ownership/security program remains CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY.
- HEAD remains 03d7ce2a on milestone/i9.3. No commit, stage, reset, or push was performed. The working tree still contains concurrent edits in the Arena/semantic/MIR paths and unrelated HFL/KPI changes; those changes remain untouched and must be reviewed as one combined slice before any commit.
## Continuation 70 - 2026-11-04 - empty default-trait impl registration and struct Self specialization

### 70.1 Newly discovered defect and correction

- Extending the abstract-Self regression from a primitive implementor to a user-defined struct exposed an earlier semantic registration defect. An empty concrete تطبيق Trait لـ Struct { } was not inserted into the concrete trait implementation registry unless it had explicit methods or was the Copy marker. That is incorrect for a trait with default methods: the empty impl is the explicit opt-in and the default body is the implementation.
- The concrete impl registration condition now also accepts an empty impl when the normalized trait is registered with has_default_impl. This preserves the explicit opt-in boundary; it does not infer or invent a trait implementation for a type that has no impl block.
- The new regression test_i6_2_5_default_method_specializes_struct_self uses a user-defined نقطة struct, an empty impl of a trait with a default method, and a generic bounded call. It checks that the bound is satisfied, the concrete default clone is emitted, its implicit receiver is exactly the canonical نقطة TypeId, and no unresolved MIR TypeVars remain.
- The regression first exposed the missing impl registration (bound false); after the narrow registration fix, the bound became true and the concrete clone was emitted. The test also accounts for canonical Arabic-name normalization (نقطة -> نقطه) when checking the emitted symbol.

### 70.2 Combined measured evidence (current tree)

- cargo test --lib --bin shahin --test arena_loop_scope_drop --test arena_projection_move --test arena_deref_pointee_codegen --test arena_ref_field_store --test test_arena_e2e --target x86_64-pc-windows-gnu
  - library: 1992 passed / 0 failed / 7 ignored
  - CLI: 27 passed / 0 failed
  - Arena loop/drop: 12 passed / 0 failed
  - projection move: 10 passed / 0 failed
  - dereference/reference field-read: 1 passed / 0 failed
  - mutable-reference field-store: 5 passed / 0 failed
  - Arena E2E: 45 passed / 0 failed
- Focused struct-Self regression: 1 passed / 0 failed.
- The reference field-read and field-store integration tests were also run independently with --nocapture; 1 + 5 passed, including their runtime branches where the compiler produced executables.
- Prior formatting/diff checks remain required after this continuation; no commit or push is authorized by this record.

### 70.3 Safety and repository boundary

- The newly closed defect was an explicit empty-impl registration gap for default-method traits. It does not certify all generic trait dispatch, all Self-dependent default bodies, or runtime memory safety.
- Overall status remains CAUTION - OWNERSHIP/SECURITY NOT PRODUCTION-READY.
- HEAD remains 03d7ce2a on milestone/i9.3 unless a concurrent actor has advanced it. No stage, commit, reset, or push was performed. Concurrent HFL/KPI and Arena/MIR worktree changes remain uncommitted and must be reviewed together before any commit.

## Continuation 71 - 2026-11-04 - generic call return contract and concrete Drop evidence

### 71.1 Defect isolated

- A new Arena probe used a generic function with an omitted return annotation, a non-Copy نص parameter, and a local Move of that parameter. The specialized callee MIR was already correct: it moved the parameter into a concrete local and emitted one Drop for that local.
- The caller MIR nevertheless contained an unused owning Str local while the generic call had no result destination. The ownership gate rejected this as OGA-DROP-MISSING-DROP on shahin_main.
- An otherwise identical -> فارغ control passed. This isolated the defect to resolving the result type of an explicitly generic call whose declaration omits a return annotation; it was not evidence that the specialized callee's local Drop was missing.

### 71.2 Correction and regression pins

- The explicit generic-call semantic path now resolves an annotated return TypeVar through the call's explicit substitution. When the return annotation is omitted, it derives the result from the already-visited body: a concrete body result is retained, a returned TypeVar is substituted, and a body with no value result is Void.
- If the generic body has not been visited or a returned TypeVar cannot be concretized, the call is rejected through the generic soundness barrier rather than receiving a guessed result type.
- Added tests/gen_drop_01.rs:
  - void generic consumer: the caller no longer receives a phantom owning result; the specialized نص local has one concrete Drop record; the ownership gate Accepts.
  - unannotated generic identity: the returned TypeVar specializes to نص, the callee moves the parameter out, and the caller drops the returned owner exactly once.
  - Optional<Number> control: the recognized خيار<عدد> alias passes with zero Drop sites.
  - Optional<Str> control: خيار<نص> passes with exactly one caller-side Drop record.
- The inferred-generic single-parameter compatibility fallback was restored after an experimental removal caused two existing library tests to fail. It is retained unchanged in the final patch; this continuation does not redesign inferred-generic return inference.
- Full library execution initially reported two Qamar toolchain-discovery failures because TEMP was nested under the checkout and the ancestor search found the repository's own LLVM/w64devkit. Running the same test executable with TEMP/TMP outside the checkout removed that environment contamination.

### 71.3 Final measured evidence

- Full library test executable, with isolated TEMP/TMP outside the checkout and toolchain-discovery variables cleared: 1996 passed / 0 failed / 7 ignored.
- cargo test --target x86_64-pc-windows-gnu --test gen_drop_01 -- --nocapture: 4 passed / 0 failed.
- cargo test --target x86_64-pc-windows-gnu --test e15_generic_function_semantics -- --nocapture: 17 passed / 0 failed.
- cargo test --target x86_64-pc-windows-gnu --test gen_sound_legacy -- --nocapture: 5 passed / 0 failed.
- rustfmt --check tests/gen_drop_01.rs: PASS.
- git diff --check: PASS.
- Detailed contract and evidence: docs/compiler/GEN-DROP-01-GENERIC-RETURN-DROP-CONTRACT.md.

### 71.4 Closure boundary

- This closes the reproduced phantom-result defect for explicit generic calls with omitted return annotations, and pins both the void-consumer and value-returning identity cases.
- The old optional probe test_optional_angular_v2.wtd uses اختر<عدد>, which is not a registered Optional type base; it also returns a bare عدد from an Optional-returning function. The valid Arena controls خيار<عدد> (zero Drop) and خيار<نص> (one caller Drop) both pass. Do not apply blanket Candidate B1c drops or weaken the gate based on that stale fixture; re-sweep the RC-1 corpus with valid aliases first.
- The legacy analyzer separately rejects خيار<T> against canonical اختياري[T] with E20003. This is an Optional alias/parity defect, not a missing-Drop defect; track it separately rather than changing the ownership gate.
- It does not certify generic aggregate Drop, every nested control-flow return shape, unwind cleanup, all-target/release behavior, or full ownership/security.
- Overall status remains CAUTION - OWNERSHIP/SECURITY NOT PRODUCTION-READY.
- No stage, commit, push, reset, clean, stash, or branch switch was performed. The shared worktree and other teams' uncommitted files remain untouched; the combined tree still requires a changed-file ownership review before any commit.
## Continuation 72 - 2026-11-08 - D-8 element inventory, and the element-borrow silence is closed

### 72.1 Measured inventory

- Extended the 11-witness D-8 memo to 22 element/array shapes on both routes (Windows, HEAD `79f275bf`). Raw: `.temp/verify_d8/RESULTS_elements.tsv` and `RESULTS_elements2.tsv`.
- Confirmed `n_Index_proj = 0` in every served legacy MIR and the arena's lowering refusals (`AO-ARENA-ARRAY-LITERAL`, `AO-ARENA-INDEX`, `AO-ARENA-UNSUPPORTED-ASSIGN`): no element place exists on either route, so no element ownership verdict is possible yet.
- Element reads are value reads with deep duplication (safe); element stores duplicate then `shahin_array_set_owned` releases the old slot (safe, one avoidable copy); whole-array moves are tracked on both routes (E30003 vs walk reject). Bounded by fixtures e1-e18 in `.temp/verify_d8/`.
- Inventory and boundaries: docs/compiler/AO-ELEMENT-PLACE-01-INVENTORY.md.

### 72.2 Defect found and closed fail-closed

- `&م[i]` (string, numeric, struct-field-of-element, parenthesised mutable, and argument position) compiled on the legacy route and either segfaulted (rc=139 / 0xc0000005) or silently became the integer 0.
- Root cause was two lowering silences in src/ast_to_mir.rs: `lower_variable` handled only `&identifier` and `&obj.field` and otherwise left the binding unassigned (MIR `StorageLive` with no `Assign`, then a load through null); `lower_expression` returned `Constant::Int(0)` for every other borrow target with no diagnostic.
- Fix: new `MIR_UNSUPPORTED_BORROW_PLACE` (E40009) emitted as a FATAL `AO-LEGACY-BORROW-PLACE-UNSUPPORTED-01` from both sites. `--force` cannot bypass it. The arena already failed closed with `AO-ARENA-BORROW-PLACE-UNNAMEABLE-01`; both supported forms (`&var`, `&obj.field`) are untouched.
- Re-measured in `.temp/verify_d8/RESULTS_borrow.tsv`: all five element-borrow shapes now rc=1 with no artifact on both routes; controls `&ج` and `&ج.قيمة` still produce artifacts and return 7 / 9 with `borrows_checked=2`.

### 72.3 Verification

- `cargo test --lib`: 2034 passed / 0 failed / 7 ignored.
- New `tests/legacy_borrow_place_unsupported.rs`: 4 passed / 0 failed.
- Neighbouring targets (`arena_borrow_place_unnameable`, `ao_arena_autoref_arg_borrow`, `ao_arena_ref_annotation`, `ao_projected_copy_field`, `tail_expression_return`): 36 passed / 0 failed (2 ignored).
- Default D-8 matrix re-run matches the documented baseline (no regressions).
- Record: docs/compiler/AO-LEGACY-BORROW-PLACE-UNSUPPORTED-01.md.

### 72.4 Boundary

- This closes a memory-safety silence; it does not implement element borrows, an element place, or an element ownership verdict. D-8's element-place contract (Projection::Index in served MIR + element move/borrow facts + one gate verdict) remains open.
- Out-of-scope gaps recorded in the inventory: `مصفوفة<خيار<نص>>` vs `اختياري[نص]` type-name identity (E20003), and `&متحرك م[0]` parse error E10005 unless parenthesised.
- Overall status remains CAUTION - OWNERSHIP/SECURITY NOT PRODUCTION-READY. No push was performed.

## Continuation 73 - 2026-11-08 - post-fix G2/G3 re-measurement, and the D-8 element-place contract

### 73.1 G2 and G3 after the borrow barrier

- G2 (146 rows, `--compare`): 136 AGREE / 10 SAME_VERDICT_DIFF_SET / 0 split, 0 UNPARSED, `G2 RESULT: TABLE BYTE-IDENTICAL`. No corpus verdict moved because `&m[i]` does not occur in the 146-program corpus.
- G3 (146 rows, runtime parity): **145 MATCH / 1 MISMATCH**, the single row being `compiler/combined.sha` (`legacy CODEGEN-LLC` vs `arena CLEAN-RUN`) — the known mismatch, unchanged. The fresh table is **byte-identical** to every historical aggregate (`ALL_ROWS.post147.txt`, `ALL_ROWS.pre132.txt`, `ALL_ROWS.post86.txt`, `ALL_ROWS.post88.txt`, `ALL_ROWS.new.txt`, `ALL_ROWS.txt`).
- Raw: `.temp/uni_parity/g3_post/tranche_*.log` plus the 13 fresh `sh_uni01_runtime_parity_146_<start>_<end>.txt` files.

### 73.2 Tooling defect found while measuring G3

- `run_g3_windows.sh` prepends `/c/Users/user/.cargo/bin` to PATH; on this host cargo lives under `A:\CData\dot\.cargo\bin`, so **all 13 windows aborted with rc=127 (`cargo: command not found`) before running a single program**. The wrapper still returned exit 0 and the old record files were still on disk, which is exactly the failure mode the script's own header warns about (an unmeasured run reading as a measurement).
- Added `.temp/run_g3_ps.ps1`: correct toolchain env, deletes each record before the run, and copies a window aside only when the harness printed its summary line AND the record is newer than that window's start. It reported `ALL WINDOWS DONE (every window freshly measured)`.
- `g3_post/sh_uni01_runtime_parity_146_000_146.txt` is a stale single-process capture (spawn exhaustion near row 110) and must not be used for comparison.

### 73.3 D-8 element-place contract

- Written: docs/compiler/SH-UNIFICATION-01-CONTRACT-D8-ELEMENT-PLACE.md. It fixes the place shape (`Place { local: <array local>, projection: [Index(idx_local)] }`), the fact/verdict split (D-6/D-8, mirroring `MirDerefStoreFact` / `OGA-DEREF-STORE`), the per-layer requirements (nine files, named), the runtime contract (take / replace_move / set_owned / element_ptr / free), and four stages:
  - **M1** analysis plumbing with no emission (no behavior change),
  - **M2** element borrow through `element_ref`, removing `E40009` only once the borrow runs (Accept + correct output),
  - **M3** element move/store (gated on the language decision in contract §7 and a 146-program impact measurement),
  - **M4** arena parity (replacing `AO-ARENA-INDEX`).
- Verified for the contract: zeroed element slots are already tolerated by `emit_array_element_drops` (`src/mir_to_ir.rs:2404`) and the string path's null check; nested-container slot release already exists (`emit_array_slot_release`, `:2534`).

### 73.4 Boundary

- Nothing in `src/` changed in this continuation; the fix and its tests remain commit `7c518bf7`.
- The element *move* semantics (take vs deep copy) is an explicit open language decision (contract §7): `متغير س = م[0]` is a measured deep copy today, and switching it to a move would reject corpus programs that read an element twice. It is not enabled until measured and ruled on.
- Overall status remains CAUTION - OWNERSHIP/SECURITY NOT PRODUCTION-READY. No push was performed.

## Continuation 74 - 2026-11-08 - D-8 M2: the element borrow is a served place and it runs

### 74.1 What changed

- `src/ast_to_mir.rs`: `lower_element_borrow` lowers `&م[i]` / `&متحرك (م[i])` / `&س.عناصر[i]`
  to `Place { local, projection: [Field*, Index(index_local)] }` and hands the binding a reference
  local, exactly like `&x` and `&s.f`. Called from `lower_variable` and `lower_expression` before
  the D-8 barrier, so the barrier now only sees shapes outside contract §2.1.
- `src/mir_to_ir.rs`: `element_place_type` + `emit_element_address`; `Rvalue::Borrow` prefers the
  element address over `emit_field_address` when the place ends in `Index`.
- `src/qamar/runtime.c` + `src/runtime_abi.rs` + `src/name_sanitizer.rs`:
  `shahin_array_element_ref(i8*, i64)`. It validates the descriptor and the bounds itself (a
  borrow that cannot name storage is a DEFINED FAILURE, never a NULL referent) and returns the
  slot address.
- `src/semantic_arena.rs`: `&م[i]` is a borrow target in `collect_borrow_facts_expr`, so its
  canonical fact exists under the same span.
- `src/mir_optimize.rs`: **`get_place_locals` now includes the `Index` projection local.** Without
  it DCE deleted the `Assign` that materialised the index (the borrow place "did not use" it),
  and the backend loaded an uninitialised slot: measured as
  `array index out of bounds: 11 (length: 2)` from garbage.

### 74.2 A second defect found by e8b: a store through a reference aliased the heap

- e8b (`&متحرك (م[0])` then `*س = "ت"`) became reachable once the element place was served, and
  it died at teardown with `STATUS_HEAP_CORRUPTION` (0xc0000374) after printing the right text.
  The same program with a plain string variable (`متغير س = &متحرك (ن)`) corrupted the heap too,
  so this was a pre-existing `*p = value` defect, not an element defect.
- `emit_pointer_store` wrote the literal's static global pointer into a slot whose destructor
  free()s it. It now installs a heap copy (`shahin_strdup`) whenever the referent owns a `نص`,
  except for a `Move` out of storage this function owns (that transfers the handle and nulls the
  source). `place_referent_owns_string` peels `Ref`/`Pointer` to read the referent type.
- Pinned by `tests/contract_133_deref_store.rs::a6_...` (plain variable) and
  `tests/element_borrow_place.rs::a_string_written_through_an_element_borrow_is_owned_by_the_slot`
  (element). Both assert exit status 0, not only stdout, because the defect was at teardown.

### 74.3 Gate measurements (Windows, 2026-11-08)

- e7/e7b/e7c/e8b on the legacy route: Accept, artifact, `n_Index_proj=2`, run 0 / 4 / 0 / 0
  (`e7b` returns the element 4 by design; `e8b` prints `ت/`). Arena: unchanged refusal (M4).
- `cargo test --lib`: 2034 passed / 0 failed / 7 ignored.
- `tests/element_borrow_place.rs` 9/0, `tests/legacy_borrow_place_unsupported.rs` 4/0 (now only
  `&*مؤشر`, `م[0][1]`, `&نقاط[0].قيمة`), `tests/contract_133_deref_store.rs` 8/0.
- Eight neighbouring targets, 62 tests, 0 failed (`arena_deref_store`, `arena_deref_pointee_codegen`,
  `arena_ref_field_store`, `p0a_assignment_target_gate`, `arena_borrow_place_unnameable`,
  `ao_arena_autoref_arg_borrow`, `ao_arena_ref_annotation`, `tail_expression_return`).
- G2: 136 AGREE / 10 SAME_VERDICT_DIFF_SET / 0 split (146 rows) - identical.
- G3: 145 MATCH / 1 MISMATCH, 146 rows from 13 fresh windows, the row being `compiler/combined.sha`
  (`legacy CODEGEN-LLC` vs `arena CLEAN-RUN`) - identical. The stale
  `sh_uni01_runtime_parity_146_000_146.txt` (2026-11-05) was again excluded.

### 74.4 Boundary

- Arena lowering is untouched: `AO-ARENA-BORROW-PLACE-UNNAMEABLE-01` still refuses these shapes
  until M4 replaces `AO-ARENA-INDEX` with a real place.
- M3 (element move/store via `take`/`replace_move`) remains blocked on the contract §7 language
  decision and the 146-program impact measurement. `e8b` still reports `drop_gap=1`: the element
  store overwrites the old value without dropping it. The gate reports that as `Unavailable`,
  never silently, and no verdict changes.
- Record: docs/compiler/SH-UNIFICATION-01-CONTRACT-D8-ELEMENT-PLACE.md §6 (M2),
  docs/compiler/AO-ELEMENT-PLACE-01-INVENTORY.md, docs/compiler/AO-LEGACY-BORROW-PLACE-UNSUPPORTED-01.md §7.
- Overall status remains CAUTION - OWNERSHIP/SECURITY NOT PRODUCTION-READY. No push was performed.

## Continuation 75 — 2026-12-17: name-free anchoring of an external string result

Scope: replace the brittle registry entry for the wrapped external string call with
provenance-based anchoring in `src/ownership_gate.rs`. `returns_owned` is now inferred
when a function returns a value copied from an unknown external call typed as a string
(`external_string_value_locals`); no user-function name is listed as an allocator.

The real extern `قيمة_نص_المفردة` is registered as the string producer. In the Arena
route, an assignment from a call temporary now keeps the temporary out of the return
drop sweep; the wrapper MIR has no `Drop` of that temporary.

Measured on `compiler/self_host.sha` (`--dump-gate-report`), before -> after this
change:

| Route | `dblfree_unanchored` | `dblfree_sites_checked` | `dblfree_violation` | Verdict |
| --- | --- | --- | --- | --- |
| Legacy (default) | 1 -> 0 | 518 -> 519 | 0 -> 0 | Accept -> Accept |
| Arena (`--arena`) | 89 -> 89 (`no-allocator-anchor:89`) | 726 -> 712 | 0 -> 0 | Accept -> Accept |

- `cargo test --lib ownership_gate` and `arena_to_mir`: pass (exit 0).
- `cargo build --bin shahin`: pass.
- B25B is not closed by this entry; its status is unchanged.

## Continuation 76 — 2026-12-17: reference parameters and caller-memory aliases on the Arena release axis

Two gaps in the Arena MIR caused all 89 remaining `no-allocator-anchor` sites on
`compiler/self_host.sha`:

- `src/arena_to_mir.rs` did not record `MirFunction::pointer_params`, so the release
  gate treated every reference parameter like a by-value struct. `attach_pointer_params`
  now mirrors `ast_to_mir::attach_pointer_params` for functions and methods.
- In `src/ownership_gate.rs`, a call argument that mirrors a field of one of this
  function's own reference parameters is caller memory. The whole-parameter access
  judgement is skipped for it; the function summary already carries the parameter
  access from reading the field.

Measured on `compiler/self_host.sha` (`--dump-gate-report`), before -> after:

| Route | `dblfree_unanchored` | `dblfree_sites_checked` | `dblfree_violation` | Verdict |
| --- | --- | --- | --- | --- |
| Legacy (default) | 0 -> 0 | 519 -> 519 | 0 -> 0 | Accept -> Accept |
| Arena (`--arena`) | 89 -> 0 (`no-allocator-anchor:89` -> none) | 712 -> 637 | 0 -> 0 | Accept -> Accept |

Measured on `compiler/combined_self_host.sha` (`--dump-gate-report`), both routes:

| Route | `dblfree_unanchored` | `dblfree_sites_checked` | `dblfree_violation` | Verdict |
| --- | --- | --- | --- | --- |
| Legacy (default) | 0 | 600 | 0 | Accept |
| Arena (`--arena`) | 0 | 728 | 0 | Accept |

- `cargo test --lib ownership_gate`: 217 passed.
- `cargo test --lib arena_to_mir`: 111 passed.
- `cargo test --test arena_nll_partial_drop_coverage`: 9 passed, 1 ignored.
- `cargo build --bin shahin`: pass.
- B25B is not closed by this entry; its status is unchanged.

## Continuation 77 — 2026-12-17: pre-registration only (alias effect pass-through)

- Wrote `AO-DBLFREE-ALIAS-EFFECT-PASSTHROUGH-PREREG-01.md` before any code change.
  It records a measured silent gap: a released handle accessed through a callee
  argument that copies a field of the caller's reference parameter is neither
  judged nor counted (`dblfree_violation=0`, `dblfree_unanchored=0`).
- Frozen baseline in the pre-registration: `self_host.sha` default 519 / Arena 637
  sites, `combined_self_host.sha` default 600 / Arena 728 sites; all four runs
  `verdict=Accept`, `dblfree_unanchored=0`, `dblfree_violation=0`.
- The naive summary-widening attempt was measured and rejected (Arena
  `dblfree_unanchored` 0 -> 50, sites 637 -> 712) and reverted.
- New controls:
  - `arena_pointer_params_records_reference_parameters` (`arena_to_mir`): records
    `pointer_params = [0]` for `&متحرك` and `&` parameters and none for a
    by-value parameter.
  - `dblfree_aliased_parameter_field_argument_skips_whole_param_access_gap`
    (`ownership_gate`): an argument copying a reference-parameter field adds no
    `no-allocator-anchor` site and no violation.
  - `dblfree_released_handle_accessed_via_aliased_field_argument_is_release_u1`
    (`ownership_gate`): a released handle accessed through the same reference
    parameter still Rejects with `DBLFREE-RELEASE-U1` and `dblfree_unanchored=0`.
- Gate after the controls (`--dump-gate-report`): `compiler/self_host.sha`
  default Accept (`dblfree_sites_checked=519`, `dblfree_unanchored=0`,
  `dblfree_violation=0`) and Arena Accept (637, 0, 0);
  `compiler/combined_self_host.sha` default Accept (600, 0, 0) and Arena Accept
  (728, 0, 0).
- Tests: `ownership_gate` 220 passed, `arena_to_mir` 112 passed,
  `arena_nll_partial_drop_coverage` 9 passed / 1 ignored.
- B25B remains tracked and not closed.

## Continuation 78 — 2026-12-17: aliased field effect pass-through (AO-DBLFREE-ALIAS-EFFECT-PASSTHROUGH-01)

- Added the negative control first:
  `dblfree_released_handle_accessed_through_passed_aliased_field_is_release_u1`
  (`ownership_gate`), the pre-registered probe `main` (release `س.ع`, call
  `اقرأ(&س)`) → `اقرأ` (`ل = *ص; م = ل.ع; استعمل(م)`) → `استعمل` (reads through
  its parameter). Before the fix it failed with `dblfree_violation_count = 0`.
- Added the positive control
  `dblfree_live_handle_accessed_through_passed_aliased_field_is_accept`: the same
  chain without the release stays Accept with 0 violations and 0 unanchored.
- Gate change in `src/ownership_gate.rs` only:
  - When a whole-parameter access is skipped for an argument that copies a
    non-empty field of a reference parameter, that field path is recorded in the
    function summary (`field_accesses`) instead of being dropped.
  - `alias_passed_field_keys` re-exports a callee effect through a local that
    still aliases a reference-parameter field (`ل = *ص; م = ل.ع; call(م)`).
  - `pass_through_field_key` accepts a reference parameter passed straight
    through (empty field path) without a caller-side struct lookup; Arena MIR
    types that local as a reference, not the struct.
- Measured gate (`--dump-gate-report`), frozen baseline unchanged:
  `compiler/self_host.sha` Legacy Accept (519 sites, 0 unanchored, 0 violations)
  and Arena Accept (637, 0, 0); `compiler/combined_self_host.sha` Legacy Accept
  (600, 0, 0) and Arena Accept (728, 0, 0). No `unknown-pointee` or
  `no-allocator-anchor` sites were added.
- Tests: `ownership_gate` 222 passed, `arena_to_mir` 112 passed,
  `arena_nll_partial_drop_coverage` 9 passed / 1 ignored.
- No change to `DBLFREE_STRING_ALLOC_SYMBOLS`, no new registry name, no threshold
  change, no Arena lowering/runtime change. B25B remains tracked and not closed.

## Continuation 79 — 2026-12-17: B25B review-findings pre-registration (AO-B25B-REVIEW-FINDINGS-01)

- Pre-registration only: `docs/compiler/AO-B25B-REVIEW-FINDINGS-PREREG-01.md` created,
  frozen before any code. No code changes.
- Identified gap: the B25B review-findings document is missing from the repository;
  earlier continuations noted no review-findings document was located and no code
  changes were applied from it.
- Current B25B state measured: 19/19 controls pass, gate 211/211, lib 2068/0/7,
  full chain 278/4436/45/17 red_set_identical, mutations M1–M25 all detected.
- Next safe step: locate or author the review-findings document, apply only
  measurement-supported findings, re-run the full chain, freeze, and do NOT claim
  closure. B25B remains tracked and not closed. P1 stays open.

## Continuation 80 — 2026-12-17: B25B review-findings slice executed (AO-B25B-REVIEW-FINDINGS-01)

- Review-findings document authored: `docs/compiler/B25B-REVIEW-FINDINGS.md`.
- No code changes applied (all findings by design or already handled).
- Full chain re-run:
  - `b25b_numeric_move_append_controls`: 19/19 pass.
  - `b25a_append_alias_controls`: 13/13 pass.
  - `b26_remaining_obstacles_controls`: 14/14 pass.
  - `b28_ownership_defects_controls`: 10/10 pass.
  - `cargo test --lib`: 2079 passed, 0 failed, 7 ignored.
- No unanchored sites added, no threshold change, no gate weakening.
- `src/semantic_arena.rs` not touched.
- B25B remains tracked and **not closed**. P1 stays open.
