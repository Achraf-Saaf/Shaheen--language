# AO-DROP-B1-EVIDENCE-INTEGRITY — Closure Report

**Audit ID:** AO-DROP-B1-EVIDENCE-INTEGRITY-CLOSURE-01
**Subject:** Close `AO-DROP-B1-GATE-OBLIGATION-EVIDENCE-01` by implementing the
approved **Design B** of `AO-DROP-B1-EVIDENCE-INTEGRITY-CONTRACT-01`: commit the
destruction schedule once at `S*`, carry a stable `DropId` on every emitted
`Instruction::Drop`, and make the ownership gate match records ↔ emissions **by
identity** so that relocation cannot fabricate a gap and silent loss cannot hide.
**Authority:** Architecture owner — *P0–P3 implementation authorization* (write),
scoped to the evidence-integrity repair.
**Status:** IMPLEMENTED — VERIFIED (focused) — UNAPPROVED for production.
**Reviewer:** Big Pickle (AI, implementation track)
**Date:** Tue Oct 13 2026 → Wed Oct 14 2026
**Repo toplevel:** `A:/wtd` • **CWD:** `A:/wtd/wtd` • **Branch:** `milestone/i9.3`
**Baseline HEAD:** `df1efa21163294ed85ada81906b8ae34d5020691`

**Scope executed:** implementation, focused verification, and this report. STOP
after the report. The working tree is **left uncommitted** (no staging/commit/
reset/stash/cleanup). Nothing here is a production-readiness claim.

---

## 1. Authorized scope and what was touched

| Surface | File | Kind |
|---|---|---|
| `DropId`, `DROP_ID_UNASSIGNED`, `DropRetireReason`, `Instruction::Drop(Place, DropId)`, `MirDropRecord{.id,.retired}`, `commit_drop_schedule`, `retire_drops`, `emitted_drop_ids` | `src/mir.rs` | production |
| `S*` commit (main + closures) + `optimize_mir` retirement loop | `src/ast_to_mir.rs` | production |
| `dead_code_elimination_reporting` returns removed drop ids | `src/mir_optimize.rs` | production |
| DCE pass retires removed drop ids | `src/pass_manager/mod.rs` | production |
| Generic whole-block-removal guard (`drop_block_map`, `retire_whole_block_removals`) | `src/mir.rs` | production |
| Pass executor wraps **every** pass with the guard | `src/pass_manager/manager.rs` | production |
| Guard test `rg_generic_whole_block_guard_retires_only_block_removals` | `src/ownership_gate.rs` (`mod tests`) | test-only |
| Shared guard on `PassContext` (`snapshot_drop_sites`, `retire_whole_block_removals`) | `src/pass_manager/context.rs` | production |
| `Pipeline::run` applies the shared guard (G1 closure) | `src/pass_manager/pipeline.rs` | production |
| Guard test `pipeline_run_applies_whole_block_removal_guard` | `src/pass_manager/pipeline.rs` (`mod tests`) | test-only |
| Identity-based emission collection, identity 1:1 audit, `sites_checked` = emissions, id-keyed DBLFREE, new diagnostic codes | `src/ownership_gate.rs` | production |
| Per-drop `drop_id` assignment (golden-fixture path) | `src/arena_to_mir.rs` | production |
| R-battery R-1…R-9 + `p2_*` | `src/ownership_gate.rs` (`mod tests`) | test-only |

No spec, no gate-policy, and no `Unavailable`/verdict-precedence rule was changed.
`Unavailable` remains "never a fabricated verdict".

---

## 2. Root causes (recap) and the implemented repair

The gate produced false `Unavailable`s because the destruction schedule it
audited was **not the schedule the shipping MIR executes**.

- **M-A — stale schedule.** Records were snapshotted before the *second*
  `elaborate_drops` (inside `borrow_check`) and never refreshed; block/statement
  coordinates pointed at sites that no longer exist (`t2`: 3 records at blocks
  `0,2,2` vs 1 shipping site; record blocks `6`/`5` never existed in the
  gate-visible MIR).
- **M-B — index vs id confusion.** `collect_emitted_drops` enumerated emitted
  drops by **array index**, while records were keyed by **block id**; when the
  block list was non-dense (`g1`/`p3`: `idx 2 → id 3`) the two sides could never
  match, and a `--dump-before canonicalize` relocation (merge/renumber) moved
  the site.
- **M-C — misleading `class == None` label.** `Some(Unresolved) | None` shared
  one arm labelled "unregistered dropped type", conflating a *coordinate miss*
  with a *genuine classifier gap*; `drops_at` also used `insert`
  (last-write-wins), collapsing duplicate records.

### 2.1 The stage model in the contract was one pass short (measured)

The contract (§2.1) defines `S*` = "immediately after the final
`elaborate_drops`, before the PassManager", and treats the PassManager (stage 6,
`main.rs:2213-2313`) as the only post-`S*` transform. **Measurement contradicts
the completeness of that stage list:** `mir_optimize::optimize_mir` is called by
`generate_mir_from_program` (`ast_to_mir.rs:6741`) *after* MIR construction and
*before* the PassManager, and its `dead_code_elimination` removes unreachable,
drop-bearing blocks.

Consequence, measured:

- Committing at `S*` **and not retiring `optimize_mir`'s removals** leaves `t2`
  with **2** `OGA-DROP-RECORD-GAP`s (`Unavailable`) — see §5, intermediate run.
- Closing the defect therefore required retiring the ids `optimize_mir` removes,
  exactly as owner condition 3 / contract R-2 requires for any whole-block
  removal between `S*` and `V`.

**Design decision recorded:** keep `S*` = immediately after `borrow_check`
(the literal contract placement — it is "the last stage that may *create or
intentionally remove* a destruction site"), and treat `optimize_mir` (an
*incidental*, unreachable-only remover) as a post-`S*` transform that must
**retire** what it removes. This preserves the maximal audited interval
`S* → V` and keeps `S` independent of the shipping MIR (non-vacuity, §6). The
alternative (re-point `S*` to after `optimize_mir`) also yields `Accept` but
shrinks the audited interval; it was rejected as weaker.

### 2.2 The repair (Design B)

1. **`DropId` on the instruction.** `Instruction::Drop(Place, DropId)`; a
   pre-`S*` placeholder `DROP_ID_UNASSIGNED = usize::MAX`. The id travels *with*
   the instruction, so any relocation (merge, renumber, statement shift)
   preserves identity for free (kills M-B at the root).
2. **Commit once at `S*`.** `MirFunction::commit_drop_schedule(fallback_ty)`
   mints ids `0,1,2,…` in block/statement order over the *current* emitted drops
   and freezes `MirDropRecord { id, place, ty, location, retired }`. Called for
   every main and closure function at the end of the construction loop, after
   `borrow_check` (`ast_to_mir.rs`). The commit is **never re-derived at `V`**.
3. **Explicit retirement.** `DropRetireReason::Unreachable`; every transform
   between `S*` and `V` that removes a whole block identifies the ids it removed
   and calls `MirFunction::retire_drops(&ids, Unreachable)`:
   - `optimize_mir` (via `emitted_drop_ids()` before/after diff in
     `generate_mir_from_program`), and
   - the PassManager `dce` (via `dead_code_elimination_reporting`).
   A site that vanishes **without** retirement keeps `retired == None` and is
   still reported as an orphan gap — silent loss is never legitimate.
4. **Gate audit by identity.**
   `collect_emitted_drops` returns `Vec<(DropId, Location, Place)>` keyed on
   `block.id`; the 1:1 audit matches records↔emissions by `DropId` (both
   directions + duplicate-identity); `sites_checked` counts **emissions**, not
   records; `OGA-DBLFREE` uses a `HashMap<DropId, MirDropRecord>`; retired
   records are excluded but reported as `OGA-DROP-RETIRED`.
   New codes: `OGA_DROP_RETIRED`, `OGA_DB_FREE_EVIDENCE_COVERAGE`,
   `OGA_DB_FREE_CLASS-UNRESOLVED`, `OGA_DB_FREE_CLASS-DISAGREE`.

---

## 3. Witness verification method

Real CLI pipeline (`main.rs` → `generate_mir_from_program` → PassManager → gate)
on the seven witnesses in `AO-DROP-B1-GATE-OBLIGATION-EVIDENCE-01` §5, rebuilt
`target/debug/shahin.exe`, invoked with the **additive** observation flags
`--dump-gate-report --dump-gate-records`. $0 of gate logic is bypassed. Source
cases: `t1_trivial`, `t2_str_decl`, `a2_decl_branch_unused_extra`,
`b4_move_then_early_return2`, `g1_if_move_else_reinit`, `p3_struct_if_move`,
`p5_struct_branch_move`.

---

## 4. Before → after witness matrix

**Before** = `AO-DROP-B1-GATE-OBLIGATION-EVIDENCE-01` §9.2 (baseline `df1efa2`).
**After** = this closure (measured on the rebuilt binary).

| W | before exit | before overall | before `OGA-DROP` | before `OGA-DBLFREE` | after exit | after overall | after `OGA-DROP` (sites) | after `OGA-DBLFREE` |
|---|---|---|---|---|---|---|---|---|
| `t1_trivial` | 1 | Accept | Satisfied (0) | Satisfied (0) | 1 | **Accept** | Satisfied (0) | Satisfied (0) |
| `t2_str_decl` | 2 | Unavailable | Unavailable (2 gaps) | Satisfied (1) | 1 | **Accept** | **Satisfied (1)** | Satisfied (1) |
| `a2…unused_extra` | 2 | Unavailable | Unavailable (4 gaps) | Unavailable (1 gap) | 1 | **Accept** | **Satisfied (1)** | **Satisfied (1)** |
| `b4…early_return2` | 2 | Unavailable | Unavailable (4 gaps) | Unavailable (1 gap) | 1 | **Accept** | **Satisfied (1)** | **Satisfied (2)** |
| `g1_if_move_else_reinit` | 2 | Unavailable | Unavailable (6 gaps) | Satisfied (2) | 1 | **Accept** | **Satisfied (2)** | Satisfied (2) |
| `p3_struct_if_move` | 2 | Unavailable | Unavailable (10 gaps) | Satisfied (2) | 1 | **Accept** | **Satisfied (3)** | Satisfied (2) |
| `p5_struct_branch_move` | 2 | Unavailable | Unavailable (4 gaps) | Unavailable (1 gap) | 1 | **Accept** | **Satisfied (1)** | **Satisfied (2)** |

Retired (reported `OGA-DROP-RETIRED`, never a gap) on the `Accept` runs:

| W | retired ids (place) |
|---|---|
| `t2` | 1, 2 (Local 0) |
| `a2` | 1, 2 (Local 1) |
| `b4` | 1, 2 (Local 2) |
| `g1` | 2, 3 (Local 2) · 4, 5 (Local 0) |
| `p3` | 3, 4 (Local 4) · 5, 6 (Local 2) · 7, 8 (Local 0) |
| `p5` | 1, 2 (Local 2) |

> **Exit code.** `Accept` still exits `1` here because the pre-existing CLI runs
> the post-gate cent → codegen path (dummy LLVM); this is the baseline convention
> (`…EVIDENCE-01` §9.2 note) and is **not** a gate status. `Reject`/`Unavailable`
> remain `exit 1`/`2` respectively and fire only at the gate.

### 4.1 Every verdict change, explained

No witness changed in the *wrong* direction, and no obligation moved from
`Satisfied`/`Failed` to a fabricated `Satisfied`:

- **`t2` (control) — the M-A proof case.** Before: 3 committed records
  (`(0,2)`, `(2,0)`, `(2,1)`) vs 1 shipping site ⇒ 2 orphan records →
  `Unavailable`. After: the schedule is committed *once* at `S*`; the 2 sites in
  cleanup blocks were removed with their unreachable blocks by `optimize_mir`
  and are **retired** (`Unreachable`); the surviving site (id 0, block 0) matches
  the single emission by identity → `Satisfied`.
- `a2` / `b4` / `p5`: pre-fix the record coordinate (`3,1`/`2,1`) did not equal
  the relocated emission (`2,1`) → `OGA-DROP-RECORD-GAP`; additionally the
  `OGA-DBLFREE` `drops_at` lookup returned `None` and was **mislabeled** as an
  "unregistered dropped type" (M-C). Post-fix: identity match; the transient
  cleanup sites are retired; `OGA-DBLFREE` resolves the class by `DropId` →
  both Satisfied. The dropped types (`ty=7/17`) were always `is_drop`; the
  pre-fix labels were false.
- `g1` / `p3`: pre-fix the block list is non-dense (`idx 2 → id 3`); the
  emitted-drop enumeration used the **array index** while records used the
  **block id** (M-B), producing 6/10 gaps. Post-fix both sides speak `DropId`
  and `block.id`; 4/6 transient sites retired; the rest match → Satisfied.
- `t1`: no drops; unchanged.

**No `Reject` appeared anywhere, and the pre-fix prediction ("a matching record
would drive `OGA-DBLFREE` to R3 → `Failed` → `Reject`, §4.4/§5.2 of the evidence
report) remains corrected:** where records match by id, `OGA-DBLFREE` is
**Satisfied with no R3** (consistent with §9.2's `g1`/`p3` observation).

> **Exit-code note.** All seven now `Accept` (exit 1 = post-gate codegen, the
> baseline CLI convention); no witness exits `2` any more because there is no
> remaining evidence gap.

---

## 5. Intermediate finding (kept for the record)

With the commit placed at `S*` but **without** the `optimize_mir` retirement,
`t2` remained `Unavailable` (2 gaps: record ids 1,2 at block 2, which
`optimize_mir` had already removed). This is the measurement that exposed the
stage-model gap in §2.1. It is recorded here so the final closure is not read as
if "commit after `borrow_check`" alone were sufficient.

---

## 5b. Non-vacuity control (`S := E` is not the case)

`S` is frozen at `S*` from the emitter's own MIR and is **never** recomputed at
`V`; the gate compares the frozen schedule against the shipping MIR. The
decisive control is **R-7** (below): a reachable `Drop` deleted *without*
retirement still produces `Unavailable` + `OGA-DROP-RECORD-GAP`. If the gate had
become vacuous (`S := E`), R-7 would return `Satisfied`.

---

## 5-bis. Intermediate measurement (kept for provenance)

When the first P0 shape (commit at `S*`, **no** `optimize_mir` retirement) was
measured, `t2` still reported `OGA-DROP` Unavailable with **2**
`OGA-DROP-RECORD-GAP`s (`identity 1`, `identity 2`, `Local 0`) while
`OGA-DBLFREE` was Satisfied. This is the observation that exposed the
`optimize_mir` hole in the contract's stage table (§2.1); it is preserved here so
the closure does not overclaim that "commit at `S*` alone" was sufficient.

---

## 5. R-battery evidence (contract §9)

All tests are in `src/ownership_gate.rs` (`mod tests`) and **pass**:

| R | Test | Pinned outcome |
|---|---|---|
| R-1 | `r1_renumbering_does_not_create_a_drop_gap` | `canonicalize` renumber/merge ⇒ gap count unchanged, no `OGA-DROP-RECORD-GAP` |
| R-2 | `r2_unreachable_block_removal_is_retired_not_silent` | **CONTROL A** (record left active → silent loss) → `Unavailable` + `OGA-DROP-RECORD-GAP`; **CONTROL B** (retired `Unreachable`) → **no** gap and `OGA_DROP_RETIRED` reported; `drop_gap_count == 0` |
| R-3 | `r3_dead_assign_removal_shifting_a_drop_is_not_a_gap` | dead-`Assign` removal shifts the drop; identity survives → no gap |
| R-4 | `r4_commit_after_final_elaboration_leaves_no_ghost_record` | re-commit at the new `S*` mirrors the final drop set; the removed site leaves no ghost record |
| R-6 | `r6_two_sites_same_place_distinct_tokens_preserved` | two sites, same place, distinct ids both match (no fabricated duplicate-identity gap) |
| **R-7** | `r7_injected_silent_loss_is_detected` | **NON-VACUITY** — a silently lost reachable `Drop` (no retirement) → `Unavailable` + `OGA_DROP_RECORD_GAP` |
| R-8 | `r8_injected_unscheduled_drop_is_unavailable` | an emitted `Drop` with no schedule entry → orphan → `Unavailable` |
| R-9 | `r9_duplicate_record_coordinates_preserve_multiplicity` | two records at one coordinate, distinct ids, both audited (`sites_checked == 2`), no collapse |
| P2 | `p2_displaced_location_with_intact_identity_is_not_a_gap` | a relocated but identity-intact record is **not** a gap |
| P2’ | `ac_drop_i_6_ii_*_both_directions_unavailable` (Direction B) | breaking **identity** (not coordinate) still yields a gap |

**R-7** is the decisive control: it proves the post-fix `Accept`s are not the
vacuous `S := E`; the audit still fails closed on real loss. **R-2 CONTROL A/B**
is the decisive control for the retirement rule: silent loss stays a gap, while a
legitimately retired site is reported and excluded.

---

## 5’. Regression evidence

- `cargo build --bin shahin` → exit 0.
- `cargo test --lib` → **1694 passed; 29 failed; 7 ignored** (2.04s).
- Baseline (`df1efa2`): **31** lib failures. Working tree: **29**.
  **Zero regressions** (working-only failure set = ∅).
- The 2 baseline failures that now pass are the **documented prior-track
  test replacements**, not caused by P0–P3:
  - `drop_elaboration::tests::storage_dead_marks_path_moved_and_prunes_scheduled_drop`
    (replaced by AO-DROP-SCHEDULE-FIX-01),
  - `ownership_gate::tests::path_b_struct_bind_transfer_materializes_but_surfaces_preexisting_drop_defect`
    (renamed/expectations flipped, test-only).
- The 29 remaining failures are **pre-existing at baseline** (lexer-audit Arabic,
  borrow/NLL/UAM golden fixtures, etc.) and are explicitly **out of scope**.
- 8 net-new passing tests (R-1…R-9 minus R-5, plus `p2_*`) account for
  1686 → 1694.

---

## 6. Non-vacuity, and what is / is not claimed

**Claimed.**
- The gate now audits the committed schedule against the shipping MIR **by
  identity**, so relocation (merge / renumber / statement shift) and
  non-dense block ids can no longer fabricate a gap.
- Silent loss of a reachable `Drop` is still detected (R-7).
- Whole-block removal between `S*` and `V` is **explicitly retired and
  reported** (`optimize_mir` and the PassManager `dce`), never silent (R-2).
- `sites_checked` counts emissions; duplicates at one coordinate survive (R-9).
- `S` is committed at `S*` and never re-derived at `V`; the audit is non-vacuous.

**Not claimed.**
- No runtime-safety statement (no claim a real invalid free occurred or was
  prevented); this is evidence integrity only.
- No production-readiness or spec change.
- The `arena_to_mir` producer (`arena_to_mir.rs:982`) now stamps per-drop ids
  for its (non-default) path; it was not the CLI path measured here and its
  behaviour is unchanged other than carrying ids.
- `exit 1` on `Accept` is pre-existing CLI behavior (post-gate codegen), not a
  gate status.

---

## 7. Files and artifacts

| Artifact | Path |
|---|---|
| Contract (Design B, R-1…R-9) | `docs/compiler/AO-DROP-B1-EVIDENCE-INTEGRITY-CONTRACT-01.md` |
| Pre-fix evidence (§9.2/§9.3) | `docs/compiler/AO-DROP-B1-GATE-OBLIGATION-EVIDENCE-01.md` |
| This closure | `docs/compiler/AO-DROP-B1-EVIDENCE-INTEGRITY-CLOSURE-01.md` |
| Post-fix gate dumps | `%TEMP%/opencode/b1w15/*` (rebuild + matrix) |

## 8. Hardening addendum — generic whole-block-removal guard (implemented)

After the witness verification, the retirement rule was made **structural**
rather than point-hooked, to close the contract's §6 open item ("whether a
*future* pass can remove a reachable `Drop`").

- `pass_manager/manager.rs` / `pass_manager/pipeline.rs`: the guard lives on
  `PassContext` (context.rs) — `snapshot_drop_sites()` before a pass and
  `retire_whole_block_removals(&before)` after. **Every** pass-execution entry
  point calls the same two methods, so no executor can omit it (G1 closure,
  §8.1). `snapshot_drop_sites` wraps `MirFunction::drop_block_map`; the retire
  method wraps `MirFunction::retire_whole_block_removals`.
- The guard retires a site **iff its identity vanished AND its block also
  vanished** — the only legitimate removal category between `S*` and `V`. An
  **intra-block** loss (block still present, instruction gone) is *not* retired,
  so it still fails closed as an evidence gap.
- Effect: every present or future block-removing pass is covered uniformly; the
  "enumeration" caveat becomes a structural property instead of a per-pass
  promise.
- Idempotent with the explicit hooks (`optimize_mir`, `dce`): the seven-witness
  matrix is **unchanged** (same verdicts and the same retirement counts below).
- Non-vacuity preserved by construction and by test
  `rg_generic_whole_block_guard_retires_only_block_removals` — it asserts the
  guard retires a whole-block removal, leaves an intra-block loss active, and
  that the intra-block loss still yields `Unavailable` + `OGA_DROP_RECORD_GAP`.

### 8.1 G1 closure — one guard for every executor

A read-only review (`AO-DROP-B1-GENERIC-GUARD-READONLY-REVIEW-01`) found a
second pass executor, `Pipeline::run` (`pipeline.rs`), that ran passes **without**
the guard (dead in production, but latent). G1 was closed by moving the guard
onto `PassContext` and invoking it from **both** executors. Regression:
`pipeline_run_applies_whole_block_removal_guard` (pass_manager/pipeline.rs
`mod tests`) drives a pass that removes an unreachable block **without** explicit
retirement and asserts the record is retired — it fails if that entry point omits
the guard.

Re-measured after the guard landed (identical to §4):

| W | verdict | `OGA-DROP` | `OGA-DBLFREE` | retired | gaps |
|---|---|---|---|---|---|
| `t1` | Accept | Satisfied (0) | Satisfied (0) | 0 | 0 |
| `t2` | Accept | Satisfied (1) | Satisfied (1) | 2 | 0 |
| `a2` | Accept | Satisfied (1) | Satisfied (1) | 2 | 0 |
| `b4` | Accept | Satisfied (1) | Satisfied (2) | 2 | 0 |
| `g1` | Accept | Satisfied (2) | Satisfied (2) | 4 | 0 |
| `p3` | Accept | Satisfied (3) | Satisfied (2) | 6 | 0 |
| `p5` | Accept | Satisfied (1) | Satisfied (2) | 2 | 0 |

Regression after the guard: `cargo test --lib` → **1695 passed; 29 failed**
(was 1694/29; +1 = the new guard test), **0 regressions versus baseline**.

---

Post-hardening regression: `cargo test --lib` = **1699 passed / 29 failed**
(baseline `df1efa2` = 31 failed), **0 regressions** (identical failure set). The
added tests are `rg_generic_whole_block_guard_retires_only_block_removals`,
`pipeline_run_applies_whole_block_removal_guard`,
`panic_in_pass_leaves_lost_drop_active_fail_closed` (R-B),
`commit_assigns_unique_contiguous_ids` + `recommit_rebuilds_schedule_consistently`
(R-D), and the two CLI cases in `tests/cli_drop_loss_injection.rs`.

### 8.2 CLI non-vacuity injection (end-to-end)

The unit batteries above build a `MirFunction` by hand. The read-only review
named the missing piece: an **end-to-end** proof that the drop-evidence check
fires on a real compiled program. Added:

- `tests/cli_drop_loss_injection.rs` — compiles two real programs through the
  full pipeline via the `shahin` binary, then re-runs each with a test-only
  hook (compiled in debug and release): a single-block program `دالة main() -> عدد { متغير س = "نص"; ارجع 0 }`
  (exactly one emitted Drop) and a branchy one
  `دالة main() -> عدد { إذا (1 == 1) { متغير س = "نص"; اطبع_عدد(1) } ارجع 0 }`.
- `src/main.rs`: `inject_drop_loss_for_test` (called in all profiles) — inert
  unless `SHAHIN_INJECT_DROP_LOSS` names a mode; two modes, each a silent loss
  where the committed `MirDropRecord` stays:
  - `intra-block` — deletes an emitted `Instruction::Drop` from a **surviving**
    block;
  - `whole-block` — removes a whole Drop-bearing block (guarded to an
    unreachable candidate so the CFG stays well-formed).
  Compiled in both debug and release builds since 2026-12-27, so the CLI tests
  also run in release; the release binary contains this hook, and it is inert
  unless `SHAHIN_INJECT_DROP_LOSS` is set.

Observed end-to-end:

| program | run | `[GATE-REPORT]` | `OGA-DROP-RECORD-GAP` | exit |
|---|---|---|---|---|
| `t2_str_decl` | baseline | `Accept` (1 drop site verified) | no | 1 (post-gate codegen, pre-existing) |
| `t2_str_decl` | `…=intra-block` | `Unavailable` (0 drop sites checked) | **yes** — `schedule record … (identity 0) is served by NO emitted Drop (INV-D-I-3)` | 2 |
| `a2_decl_branch_unused_extra` | baseline | `Accept` | no | 1 |
| `a2_decl_branch_unused_extra` | `…=whole-block` | `Unavailable` | **yes** (identity 0 unserved) | 2 |

`cargo test --test cli_drop_loss_injection` → **2 passed**. This closes the
review's caveat: the gate demonstrably fails closed on a real lost Drop — both an
intra-block deletion and a whole-block removal — not only on a constructed
fixture.

### 8.3 Residual hardening (R-B / R-D)

- **R-B (panic skips the guard → fail-closed).** The guard runs only on the normal
  return of `pass.run_pass`; a panic skips it and leaves the affected record
  `active`, and compilation aborts → no fabricated `Accept`. Locked by
  `panic_in_pass_leaves_lost_drop_active_fail_closed` (`pass_manager/pipeline.rs`).
- **R-D (id uniqueness is a checked post-condition).** `commit_drop_schedule`
  (`src/mir.rs`) now `debug_assert!`s, after **any** commit, that every emitted
  `Drop` is served by exactly one record and committed ids are contiguous `0..n`,
  unique. Tests `commit_assigns_unique_contiguous_ids` +
  `recommit_rebuilds_schedule_consistently` cover a re-commit (which R-4 exercises
  legitimately). All seven witnesses still `Accept` with the assertions live, so
  no real compile violates the invariant.

### 8.4 Contract promotion

The authority contract `AO-DROP-B1-EVIDENCE-INTEGRITY-CONTRACT-01` gained a
binding implementation addendum (§12) recording: the executor obligation that
**every pass-execution entry point must run the guard** (§12.1); the guard's
authority boundary, R-C (§12.2); R-B fail-closed (§12.3); R-D committed
post-condition (§12.4); and the non-vacuity evidence (§12.5). This edits only the
contract document; `Unavailable`/verdict precedence is unchanged.

**STOP.**
