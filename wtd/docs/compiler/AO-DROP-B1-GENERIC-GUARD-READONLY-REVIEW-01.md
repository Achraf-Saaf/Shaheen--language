# AO-DROP-B1 — Read-Only Review: Generic Whole-Block-Removal Retirement Guard

**Status:** read-only review, per owner ruling (provisional acceptance of the
generic hardening, closure conditional on this review). The review found the
guard sound on the production path and surfaced one latent gap (**G1**), now
**closed** — see §P2 and the *Closure change* note at the end.
**Scope:** the generic guard only (`drop_block_map` /
`retire_whole_block_removals` + the `PassManager` executor wrap), extended to
cover the second executor during G1 closure.
**Method:** direct source citations (`file:line`) + named tests. The review
itself modified no source, test, or spec file; the small G1/R-A fix was applied
*after* the review (see the closing attestation).

The review answers the three owner questions:
- **P1 — Site identity:** is `DropId` stable and unique, never reused after a
  site is removed?
- **P2 — Snapshot boundaries:** is the snapshot taken from the correct state
  before each pass, and is the guard invoked after every exit path from the
  executor (including failing / skipped passes)?
- **P3 — Over-retirement:** the guard proves the *kind* of removal (whole block
  gone), not the *legality* of the transform.

---

## 1. P1 — Site identity (`DropId`)

### 1.1 What a `DropId` is
- `pub type DropId = usize;` — `src/mir.rs:23`.
- Placeholder for pre-`S*` construction: `DROP_ID_UNASSIGNED = usize::MAX`
  (`src/mir.rs:29`). Every construction site that precedes `S*`
  (`ast_to_mir.rs:1874, 3197, 5147, 5170, 6647`, `drop_elaboration.rs`, `nll.rs`)
  plants this placeholder; it is never authoritative.

**Minting (`S*`)** — `MirFunction::commit_drop_schedule`, `mir.rs:837-866`:
- `next_id: DropId = 0`; iterate blocks in order, and for every
  `Instruction::Drop(place, id)`: `*id = minted; next_id += 1;` and push a
  `MirDropRecord { id: minted, place, .. }` (mir.rs:845–861).
- `self.drop_records = records;` (mir.rs:865) — the schedule is *replaced*, so
  the committed record set and the emitted instructions carry the same ids by
  construction.

### P1 evidence — uniqueness & no reuse
1. **Minted exactly once per function.** Production callers are exactly
   ast_to_mir.rs:628 (`func`, the main lowering loop) and ast_to_mir.rs:658
   (`closure_func`). A repo-wide search for `commit_drop_schedule(` finds no
   other production caller (only test callers, e.g. ownership_gate.rs:5620,
   5699, 5866, 5881). Because it is never called a second time on a shipping
   function, `next_id` is never reset and no id is re-minted.
2. **Retirement never frees or recycles an id.** `retire_drops`
   (mir.rs:930–936) only sets `rec.retired = Some(reason)` when it is `None`; it
   never removes a record and never reissues an id. `retire_whole_block_removals`
   (mir.rs:907–921) delegates to it.
3. **Uniqueness is audited by the gate itself.** `evaluate_drop`
   (ownership_gate.rs:2655) keys both sides by `DropId` and, at (c),
   rejects any duplicated id on either side with `OGA_DROP_RECORD_GAP`:
   emitted side ownership_gate.rs:2750–2764, record side 2765–2779. So a reused
   identity cannot pass silently.
4. **Id scheme is per-function by design, which is correct.** The gate evaluates
   per function (`for func in mir_functions`, ownership_gate.rs:2661) and
   collects emissions per function (`collect_emitted_drops(func)`,
   ownership_gate.rs:895). Ids restart at 0 in every function; cross-function
   collisions are irrelevant because matching is function-local.
5. **The `--arena` path uses the same scheme.** arena_to_mir.rs:974
   `let drop_id = mir.drop_records.len();` → instruction id and
   `MirDropRecord { id: drop_id, .., retired: None }` (arena_to_mir.rs:976–998).
   Same "id == record index, minted in emission order" contract.

**P1 verdict: Satisfied.** Stable, unique per function, minted at a single `S*`,
never reused by retirement. Residual note R-D (below) records the one soft spot:
uniqueness rests on the single-commit convention, not on the type system.

---

## P2 — Snapshot boundaries and pass-executor exit paths

### The guard is now a single shared choke point (G1 closed)
The guard lives on `PassContext` (context.rs): `snapshot_drop_sites()` before a
pass and `retire_whole_block_removals(&before)` after. Every executor calls the
same two methods, so no entry point can omit it:
- `PassManager::run_pass_internal` (manager.rs) — snapshot then guard.
- `Pipeline::run` (pipeline.rs:67–73) — snapshot then guard (added to close G1).

`PassContext::snapshot_drop_sites` wraps `MirFunction::drop_block_map()`
(mir.rs:888); `PassContext::retire_whole_block_removals` wraps
`MirFunction::retire_whole_block_removals` (mir.rs:907).

### Call sites of the guard
| Caller | Site | Guarded? |
|---|---|---|
| `PassManager::run_pass` (public) | manager.rs:85 → `run_pass_internal` | **yes** |
| `PassManager::run_pipeline` | manager.rs:66 → `run_pass_internal` | **yes** |
| `Pipeline::run` | pipeline.rs:67–73 (direct) | **yes** (G1 closed) |

### The actual production path
`main.rs` runs every MIR pass through the guarded `run_pass`:
`canonicalize` (main.rs:2235), `mir-validate` (2251), `constant-fold` (2265),
`dce` (2273), `copy-propagation` (2281), `gvn` (2293), `licm` (2301),
`mir-validate` (2313). `PassManager::new` at main.rs:2209. Default path is the
AST path (`generate_mir_from_program`, main.rs:2137); the `arena` path is
opt-in (`if use_arena`, main.rs:1305 / `--arena` main.rs:785) and does not
change the pass-manager calls that follow.

### Exit-path analysis (P2 core)
Inside `run_pass_internal` (manager.rs:117–161), between the snapshot and the
guard there is **no early return and no `?`** — only the pass call
(131–135) and an elapsed-time assignment (136). Therefore:
1. **Pass succeeds or fails** → `pass.run_pass` returns a `PassResult`
   normally → the guard at 138–144 **always runs**. Pass success/failure is not
   consulted; the guard is unconditional.
2. **Pass "changes nothing"** (`changed == false`) → the guard still runs; the
   post-snapshot diff finds no vanished ids, so it is a no-op. Analyses are
   invalidated afterwards at 147–149, after the guard.
3. **`--stop-after`** is *not* handled in `run_pass_internal`; it is only checked
   in `Pipeline::run` (pipeline.rs:90–93). On the production path (`run_pass` per
   pass) there is therefore no early `break` that could skip the guard. (Since
   G1 is closed, `Pipeline::run` itself now also runs the guard, before its
   `break`/error checks.)
4. **Stop-on-error** likewise lives in `Pipeline::run` (pipeline.rs:96–98), not
   in `run_pass_internal`; on the production path errors never short-circuit
   before the guard.
5. **Panic:** if `pass.run_pass` panics, unwinding skips the guard (138–144).
   This aborts compilation; no post-panic MIR is consumed by the gate. Recorded
   as residual R-B (fail-closed, not a gap).

### Function-index alignment (why the `zip` is sound)
The guard zips `ctx.mir_functions.iter_mut()` with `drop_before.iter()` by index
(manager.rs:140), so it is valid only if no pass changes the *number or order*
of functions. Verified:
- All factories iterate in place and never push/pop/reorder functions:
  `mir-validate` (mod.rs:22–55), `constant-fold` (58–77), `dce` (80–115),
  `copy-propagation` (118–139), `canonicalize` (142–160), `gvn` (172–202),
  `licm` (206–228).
- `gvn` operates on a **clone** (`let mut funcs = ctx.mir_functions.clone();`,
  mod.rs:179) and never writes back — a no-op on the context, so no change.
- `mir-to-ir` is a marker that returns `PassResult::ok()` (mod.rs:163–169).
- `run_analysis` (manager.rs:164–238) does not mutate `mir_functions`.

### G1 — CLOSED (was: a second, unguarded execution path)
At review time `Pipeline::run` (pipeline.rs:30–102) executed passes at
pipeline.rs:69 with **no snapshot and no guard**. It was unreachable in
production (a repo-wide search found **no caller** of `Pipeline::run`, and
`PassManager::run_pipeline` was likewise never called), so the exposure was
latent: any future switch to `Pipeline::run` would silently have dropped the
guard.

**Closed.** The guard was moved onto `PassContext` (context.rs:
`snapshot_drop_sites` / `retire_whole_block_removals`) and `Pipeline::run` now
invokes the same two methods as `run_pass_internal`. Discriminating regression:
`pipeline_run_applies_whole_block_removal_guard` (pass_manager/pipeline.rs
`mod tests`) runs a pass through `Pipeline::run` that removes an unreachable
block *without* retiring anything itself; the committed record can therefore be
retired **only** by the executor's guard, so the test fails if the guard is
omitted from that entry point.

**P2 verdict: Satisfied.** Both pass-execution entry points apply one shared
guard; the only prior unguarded path (G1) is closed. One fail-closed residual
remains (R-B, panic).

---

## P3 — Over-retirement: the guard certifies the *kind*, not the *legality*

### The condition
`retire_whole_block_removals` (mir.rs:907–921) retires id `i` **iff**:
```
i ∉ after_ids   AND   blk(i) ∉ after_blocks
```
i.e. the site's identity vanished **and** its block id vanished in the same pass.

### What it can and cannot attest
- It establishes *that a whole-block removal occurred*, with the site carried
  away by it. It does **not** establish that the removal was semantically legal.
- If a (buggy) pass removed a **reachable** block, the guard would retire the
  contained `Drop` as `DropRetireReason::Unreachable`, and the gate would then
  see a self-consistent schedule → **`Accept`**. `DropRetireReason::Unreachable`
  (mir.rs:364–367) is a *claimed* reason; nothing re-derives reachability to
  verify the claim. **Owner point P3 is confirmed as a real limitation.**

### Why the risk is nevertheless bounded (fail-closed direction)
1. **Only whole-block removal qualifies.** An intra-block `Drop` deletion — the
   dangerous silent case — leaves the block present, so `blk ∈ after_blocks` and
   the site is **not** retired. It therefore remains an active record with no
   emission and is reported as `OGA_DROP_RECORD_GAP` (`Unavailable`).
2. **Block-id reuse can only *prevent* retirement, never fabricate it.**
   Over-retirement needs `blk ∉ after_blocks`. If a later block reused the same
   `BlockId`, the guard's `after_blocks.contains(blk)` is true → it **declines**
   to retire → the site becomes a gap (`Unavailable`). The guard therefore errs
   toward gaps, never toward a false `Accept`.
3. **No current pass deletes a `Drop` intra-block.** DCE Phase 2 keeps
   `Instruction::Drop`; `dead_code_elimination_reporting` collects removed drop
   ids only from removed unreachable blocks (mir_optimize.rs:19–34 and its
   Phase-2 drop-preserving code path). The explicit DCE retirement
   (mod.rs:88–100) and the `optimize_mir` retirement (ast_to_mir.rs:6744–6761)
   are both whole-block-driven.
4. **Compound residual (documented, not reachable today):** if, within a *single*
   pass, a pass both (a) deleted a `Drop` intra-block *and* (b) removed that
   block, the guard would retire it — because it observes only the end state.
   This is a genuine blind spot of a diff-based guard, but no present pass
   performs (a). It should be named in the contract as the exact boundary of the
   guard's authority.

**P3 verdict: Confirmed limitation, as the owner stated.** The guard proves the
*kind* of removal (whole-block), not its legality; the residual is bounded by
(a) the whole-block precondition, (b) the fail-closed block-id-reuse behaviour,
and (c) the absence of any current intra-block `Drop` remover.

---

## Test adequacy — does the test fail if a `Drop` is lost within a remaining block?

Primary test: `rg_generic_whole_block_guard_retires_only_block_removals`
(ownership_gate.rs:5854–5906). It constructs both cases:
- **(a) whole-block removal** (5857–5873): after dropping block 1,
  `retired == [1]`; `drop_records[1].retired.is_some()`;
  `drop_records[0].retired.is_none()`.
- **(b) intra-block loss** (5877–5891): the `Drop` is removed but block 0
  survives; `retire_whole_block_removals` returns **empty** (assert
  5887–5890) and the record stays active (5891).
- **(c) gate outcome** (5893–5905): evaluating `f2` yields
  `ObligationStatus::Unavailable` **and** an `OGA_DROP_RECORD_GAP` diagnostic.

**Failure-on-misbehaviour (the owner's explicit ask).** If the guard's
condition were relaxed to id-only — `i ∉ after_ids` without the block clause —
then in case (b) `retired2` would contain `0`, and the assertion
`retired2.is_empty()` (5887–5890) would **fail**. The test therefore
discriminates exactly the property under review: it cannot pass while an
intra-block loss is being retired.

Independent corroboration:
- `r7_injected_silent_loss_is_detected` (ownership_gate.rs:5769–5787) injects an
  intra-block silent loss (the `Drop` instruction is retained-filtered out of an
  existing block, ownership_gate.rs:5773–5776) and asserts
  `Unavailable` + `OGA_DROP_RECORD_GAP`.
- `r2_unreachable_block_removal_is_retired_not_silent` (5611–5653) shows the two
  controls: silent loss → gap; explicit retirement → no gap.
- `r8_injected_unscheduled_drop_is_unavailable` (5791), `r9_…` (5808),
  `p2_displaced_location_with_intact_identity_is_not_a_gap` (5552) round out the
  battery.
- `pipeline_run_applies_whole_block_removal_guard` (pass_manager/pipeline.rs
  `mod tests`) — regression for G1: a pass run through `Pipeline::run` removes an
  unreachable block without explicit retirement; the record is retired only if
  that entry point applies the guard. It fails if the guard is omitted there.

**Caveat — now addressed (follow-up delivered).** The tests above are unit-level
on a constructed `MirFunction`. The CLI-level non-vacuity harness now exists:
`tests/cli_drop_loss_injection.rs` compiles real programs through the full
pipeline and, via the test-only hook `inject_drop_loss_for_test`
(`SHAHIN_INJECT_DROP_LOSS`, compiled in both debug and release profiles since
2026-12-27, inert unless that env var is set),
injects a silent loss in one of two modes:

- `intra-block` — an emitted `Instruction::Drop` is deleted from a **surviving**
  block while its committed `MirDropRecord` stays;
- `whole-block` — a whole Drop-bearing block is removed (guarded to an
  unreachable candidate so the CFG stays well-formed).

End-to-end result (both modes): baseline `verdict=Accept` (no gap) → injected
`verdict=Unavailable` + `OGA-DROP-RECORD-GAP` (`… (identity 0) is served by NO
emitted Drop (INV-D-I-3)`) + exit 2. `cargo test --test cli_drop_loss_injection`
→ 2 passed. This proves the drop-evidence check fires on a real compiled program,
not only a fixture.

---

## Summary of findings

| Question | Finding | Status |
|---|---|---|
| **P1** identity stable/unique, no reuse | single `S*` commit (ast_to_mir.rs:628/658); `retire_drops` never recycles (mir.rs:930); gate rejects duplicate ids (ownership_gate.rs:2750–2779); per-function scope is correct | **Satisfied** |
| **P2** correct snapshot / all exit paths | guard is a single `PassContext` source of truth invoked by both executors (`PassManager::run_pass_internal`, `Pipeline::run`); runs on every normal return (success/failure/no-change); index alignment sound (factories never resize) | **Satisfied (G1 closed)** |
| **P3** over-retirement | guard certifies *kind* (whole-block), not *legality*; unbounded in principle, bounded in practice (fail-closed direction; no intra-block Drop remover) | **Confirmed limitation** |

**Residual items recorded (no new defect claimed):**
- **R-A / G1 — CLOSED.** `Pipeline::run` now applies the same `PassContext` guard
  as `run_pass_internal`; regression test
  `pipeline_run_applies_whole_block_removal_guard`. Convention going forward: the
  guard is defined once on `PassContext`; any new executor must call the two
  methods.
- **R-B — closed by regression.** A panic inside a pass (`manager.rs:129`) skips
  the guard call at `manager.rs:135`; the record stays active and the process
  aborts → fail-closed (no fabricated `Accept`). Locked by
  `panic_in_pass_leaves_lost_drop_active_fail_closed` and recorded
  contractually (§12.3 of the contract addendum).
- **R-C — recorded as a binding authority boundary** (contract §12.2):
  `DropRetireReason::Unreachable` is a *claimed* reason; the guard does not
  re-derive reachability to verify legality of the block removal (owner P3).
- **R-D — hardened to a checked post-condition + convention.** `commit_drop_schedule`
  now asserts (debug builds) that every emitted `Drop` is served by exactly one
  record and that committed ids are contiguous `0..n`, unique — after any commit,
  including a legitimate re-commit. Tests: `commit_assigns_unique_contiguous_ids`,
  `recommit_rebuilds_schedule_consistently` (`src/mir.rs`). Recorded in contract
  §12.4.

**Read-only attestation:** the review above was produced without modifying any
source (`.rs`), test, or spec (`spec/`) file.

**Closure change (applied after the review).** G1/R-A were closed by a small,
behavior-preserving change: the guard was moved onto `PassContext`
(`context.rs`) and `Pipeline::run` was made to invoke it, with the regression
test `pipeline_run_applies_whole_block_removal_guard`. Post-change
verification: `cargo test --lib` = **1696 passed / 29 failed** (was 1695/29;
+1 new test), **0 regressions** (identical failure set), and the seven-witness
matrix is **unchanged** (all `Accept`, zero gaps, identical retirement counts).
No staging, no commit.
