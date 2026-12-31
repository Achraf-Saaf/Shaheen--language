# AO-DROP-SCHEDULE-FIX-01 — Closure Report

**Status:** IMPLEMENTED — VERIFIED (focused) — UNAPPROVED for production.

**Authority:** Architectural review of `AO-DROP-SCHEDULE-FIX-CONTRACT-01` →
*AO-DROP-SCHEDULE-REPAIR — IMPLEMENTATION AUTHORIZATION (narrow repair only)*.

**Scope executed:** STOP after implementation and evidence collection. This
report separates **implemented**, **verified**, **unresolved**, and **excluded**
items. Nothing here is a production-readiness claim.

---

## 1. Authorized scope and what was touched

| Surface | File | Kind |
|---|---|---|
| S1 — stop treating `StorageDead` as a move | `src/move_tracking.rs` | production |
| S1 — stop `StorageDead` from uninitializing (global) | `src/drop_elaboration.rs` | production |
| S2 — control-flow-correct per-point initialization | `src/drop_elaboration.rs` | production |
| S3 — destruction consumes the place | `src/drop_elaboration.rs` (transfer) | production |
| Regression tests FIX-1…FIX-5c | `src/drop_elaboration.rs` (`mod tests`) | test-only |
| Defect-pinning flip (move tracking) | `src/move_tracking.rs` (`mod tests`) | test-only |
| Defect-pinning flip (gate observation) | `src/ownership_gate.rs` (`mod tests`) | test-only |

**Expansion beyond the two authorized production files (justified, test-only).**
`src/ownership_gate.rs` was edited **only inside its `#[cfg(test)]` module** —
the test `path_b_struct_bind_transfer_materializes_but_…` was renamed and its
expectations flipped. No gate logic, obligation, acceptance policy, or
production path was changed. The contract (`AO-DROP-SCHEDULE-FIX-CONTRACT-01`
§4.6) *mandates* flipping this defect-pinning test as part of the repair, and
the authorization requires "existing ownership-gate regression results, with
every failure classified against the baseline." This is reported as a
justification; the edit is test-only.

---

## 2. Root cause (recap) and the implemented repair

The proven defect: `StorageDead` was treated as a **move**.

1. `MoveData::build_from_mir` set `is_moved = true` for any `StorageDead(local)`
   path (a **final** snapshot, not location-ordered).
2. `drop_elaboration::collect_init_states` then marked that local `Uninit` at
   the `StorageDead`.
3. A single **global final** state drove `drop_style`, so **every** `Drop` for
   that local was deleted — including a `Drop` that *precedes* the
   `StorageDead` or lives on a cleanup block.

### S1 — stop treating `StorageDead` as a move

- `src/move_tracking.rs:171` — the `StorageDead` arm now only registers the
  path (`get_or_create_path`); it **no longer** sets `is_moved`.
- `src/drop_elaboration.rs` (`collect_init_states`, `StorageDead(_)` arm) — now
  a no-op; it no longer calls `mark_uninitialized`.

### S2 — control-flow-correct per-point initialization state

New self-contained forward dataflow in `src/drop_elaboration.rs`:

- `PointState` (`:81`) — whole-local `HashMap<LocalId, InitState>` at a program point.
- `join_init_state` / `join_point_state` (`:87`, `:97`) — lattice join; a local
  missing on one side is treated as `Init` (**keep, never prune**).
- `entry_state` (`:227`): parameters `0..param_count` → `Init`; every other
  local → `Uninit`.
- `transfer_instr` (`:241`), `apply_rvalue_moves` (`:263`),
  `transfer_block` (`:314`), `compute_point_states` (`:324`) — worklist
  fixpoint over `mir.build_cfg()`, then records the before-state at every
  `(block, statement)`.
- `drop_style_at` (`:197`) — authoritative style at the **actual** drop point.
  `partially_moved_locals` → `Open` (unchanged, final-state); else whole-local
  point state → `Static`/`Dead`/`Conditional`; unknown/unreachable →
  fall back to conservative `drop_style` (never prunes).
- `state_at` (`:215`) — test accessor.
- `elaborate_function` now runs `collect_init_states` → `compute_point_states`
  → `elaborate_drops_in_mir`.
- `elaborate_drops_in_mir` now calls `drop_style_at(local, Location{block, stmt})`.

### S3 — destruction consumes its place

`transfer_instr`'s `Drop(place)` arm sets `place.local := Uninit` **after** the
drop point. On a straight-line body→cleanup path this makes the first surviving
`Drop` consume the value, so a duplicate scheduled `Drop` becomes `Dead` —
yielding **exactly one** destruction.

### Invariants enforced

- **I1** storage markers (`StorageLive`/`StorageDead`) change no value state.
- **I2** a `Move` uninitializes exactly its whole place; an `Assign`
  (re)initializes its whole destination.
- **I3** `Drop` consumes its place.
- **I4** the CFG join of differing states is `MaybeInit` (⇒ conservative
  `Conditional`, keep).
- **I5** no knowledge ⇒ no pruning (fail-closed).

---

## 3. Regression tests (implemented + verified)

Added/replaced in `src/drop_elaboration.rs` (`mod tests`). Each asserts
**per-point state/style** *and* the post-elaboration drop count.

| Fixture | Shape | Point state / style at the drop | Post-elaboration |
|---|---|---|---|
| FIX-1 | `Drop` immediately before `StorageDead` | `Init` / `Static` | 1 drop (was pruned) |
| FIX-2 | body `StorageDead` + cleanup `Drop` (audit subject) | `Init` / `Static` | exactly 1 drop |
| FIX-2 control | same, no `StorageDead` | `Init` / `Static` | 1 drop |
| FIX-3 | value genuinely moved into another local | moved: `Uninit`/`Dead`; init: `Init`/`Static` | 1 (only the live local) |
| FIX-5 | one branch assigns, the other doesn't | `MaybeInit` / `Conditional` | 1 drop retained |
| FIX-5b | both branches assign | `Init` / `Static` | 1 drop |
| FIX-5c | one branch moves out | `MaybeInit` / `Conditional` | kept (conservative) |
| Open-disposition | struct field moved out | `Open` (unchanged) | documents the limitation |

The two defect-pinning tests were flipped:

- `src/drop_elaboration.rs` — the old
  `storage_dead_marks_path_moved_and_prunes_scheduled_drop` (asserted
  `count_drops == 0`) is **replaced** by FIX-1/FIX-2/FIX-3/FIX-5/5b/5c +
  control.
- `src/ownership_gate.rs:7365` —
  `path_b_struct_bind_transfer_materializes_but_surfaces_preexisting_drop_defect`
  renamed to `…_materializes_and_drop_schedule_repaired`; now asserts
  `OGA-DROP == Satisfied` and `verdict == Accept`.

### Focused results

| Suite | Result | Baseline |
|---|---|---|
| `move_tracking::tests` | **10 passed / 0 failed** | 10 (2 tests flipped) |
| `drop_elaboration::tests` | **25 passed / 0 failed** | 18 → +8 new −1 replaced |
| `ownership_gate::tests::path_b` | **6 passed / 0 failed** | 6 / 0 |
| `ast_to_mir::tests` | 2 passed / 0 failed | 2/0 |
| `cargo check --bin shahin` | **exit 0** | exit 0 |

---

## 4. Before/after MIR evidence (subject program)

Subject (`path_b_drive`):
```
هيكل شخص { اسم: نص }
دالة الرئيسيه() {
    متغير ش1 = شخص { اسم: "بيكل" }
    متغير ش2 = ش1
}
```

| Stage | Before (audit record) | After (this run, post-fix) |
|---|---|---|
| Lowering | body `Drop(local1)` before `StorageDead(1)`; cleanup `Drop(local1)` | unchanged |
| Post-NLL | 4 drops incl. spurious `Drop(local0)` | (elaborated below) |
| **Post-elaboration** | **0 drops; `drop_records=[]`** | **1 drop** |
| **Post-optimization** | DCE removed the `Assign`s | **1 drop** (optimizer changed nothing here) |

**Measured shipping MIR (post-elaboration == post-optimization for this
function):**

```
block 0:
  [0] StorageLive(0)
  [1] Assign(local0, StructConstruct { نوع: شخص, fields: [اسم = Constant("بيكل")] })
  [2] StorageLive(1)
  [3] Assign(local1, Use(Move(local0)))
  [4] Drop(local1)            <-- the repaired scheduled drop
  [5] StorageDead(1)
  [6] StorageDead(0)
  terminator: Goto(1)
block 1:
  [0] StorageDead(1)
  [1] StorageDead(0)
  terminator: Return { value: None }
```

`SHAHIN_NO_MIR_OPT=1` (diagnostic) produces a byte-identical block/instruction
dump here, i.e. `optimize_mir` made **0** changes for this function, so the
post-elaboration and post-optimization drop sets are the same.

**Note (observed, not claimed as fixed):** before the repair, once the drop was
deleted, `local1` became dead and DCE removed the `Assign`s. After the repair
the surviving `Drop(local1)` keeps `local1` live, so the `Assign`s are retained.
This is a consequence of the fix, not a separate change.

---

## 4a. Drop-record consistency against the final MIR

`func.drop_records` is snapshotted by `ast_to_mir` *after* elaboration and
*before* `optimize_mir`. Final observed:

```
drop_records = [ MirDropRecord { place: local1, ty: TypeId(17),
                                 location: (block 0, statement 4), terminal: false, fact: None } ]
move_records = [ MirMoveRecord { place: local0, ty: TypeId(17),
                                 location: (block 0, statement 3), terminal: false, fact: Some(FactId(0)) } ]
```

- Exactly **one** `drop_record`, matching the single surviving `Drop` at
  `(0, 4)` — pre-fix this was empty.
- Because `optimize_mir` changed nothing for this function, the record set is
  trivially consistent with the **final** (optimized) MIR.
- The gate's gate-level consequence on the audit subject: `OGA-DROP`
  **Satisfied**, `OGA-DBLFREE` **Satisfied**, overall **Accept** (previously
  `OGA-DROP Failed` ⇒ `Reject`).

> The move-record / `optimize_mir` desync issue (record locations going stale
> when optimization *does* rewrite a function) remains **out of scope** and is
> tracked as a separate follow-up, unchanged.

---

## 5. Test-suite evidence and failure classification

### 5.1 Focused (changed modules)

| Suite | Result |
|---|---|
| `move_tracking::tests` | 10 passed / 0 failed |
| `drop_elaboration::tests` | 25 passed / 0 failed |
| `ownership_gate::tests::path_b` | 6 passed / 0 failed |
| `ast_to_mir::tests` | 2 passed / 0 failed |
| `cargo check --bin shahin` | exit 0 |

### 5.2 Full `ownership_gate::tests`

**82 passed / 25 failed** — the count and (verified) the identities are
**identical to the pre-fix baseline**. No new failure, and none of the 25 is a
drop-schedule obligation. Groups:

| Group | Count | Examples |
|---|---|---|
| AC-BORROW (borrow-table analog) | 9 | `ac_borrow_canonical_borrow_is_bound_and_satisfied`, `ac_borrow_never_reverses_the_move_verdict`, … |
| AC-NLL | 3 | `ac_nll_missing_markers_is_unavailable_not_satisfied`, … |
| AC-UAM | 2 | `ac_uam_empty_golden_table_is_valid_authority_input`, … |
| B1-BORROW | 2 | `b1_borrow_field_with_no_exact_row_is_gap_not_false_record`, … |
| OGA-07 / gate fixtures / DBLFREE closure | 9 | `b23_oga07_strict_unification_field_borrow_is_reject`, `contract_12_obligation_surface_is_explicit`, `e5_borrow_has_canonical_provenance`, `e8_oga_07_diagnostic_carries_hierarchy_and_location`, `invalid_fact_id_hard_rejects_oga_07`, `stripped_provenance_hard_rejects_oga_07`, `pristine_fixture_accept_is_fully_detector_verified`, `double_free_clean_fixture_resolves_satisfied_after_closure`, `run_pass_accept_maps_to_success_after_dblfree_closure` |

*All 25 are pre-existing and unrelated to the drop schedule; they are the
borrow-table / gate-fixture analog failures recorded in the baseline. This
increment neither fixes nor worsens them.*

---

## 6. Explicit disposition — partial-move (`Open`) case

Per authorization item 5 ("handle partially moved places only to the extent
supported by the representation; do not claim unsupported soundness"):

- The **whole-local** state is now control-flow-correct (this fix).
- **Partial (field-level) moves are unchanged**: the `Open` decision still
  reads the existing final-state `partially_moved_locals`, and the field
  expansion still uses the existing `field_init_states`.
- Therefore **per-point partial-move soundness is NOT claimed.** A
  field that is maybe-moved at a drop point is still treated by the final-state
  field machinery, exactly as before this repair.
- This is not a regression: the behavior is identical to the pre-fix `Open`
  path. It is a documented, deferred limitation (`PointState` currently models
  the whole local only).
- A test, `open_partial_move_not_per_point_refined`, pins the `Open` outcome so
  the limitation is explicit rather than incidental.

---

## 7. Implemented / Verified / Unresolved / Excluded

### Implemented
- S1: `StorageDead` is no longer a move (`move_tracking.rs:171`;
  `drop_elaboration.rs` `collect_init_states`).
- S2: per-point CFG initialization analysis authoritative for pruning
  (`compute_point_states`, `transfer_*`, `join_*`, `entry_state`,
  `drop_style_at`, `state_at`).
- `elaborate_drops_in_mir` uses the point at the drop, not a global final.
- S3: destruction consumes the place (collapses the body/cleanup duplicate to
  one).
- FIX-1, FIX-2, FIX-2-control, FIX-3, FIX-5, FIX-5b, FIX-5c regression tests.
- Flipped the two defect-pinning tests.

### Verified
- All focused suites green; `cargo check --bin shahin` exit 0.
- Full `ownership_gate::tests` = 82/25, identical to baseline.
- Before/after MIR and `drop_records` consistency recorded (§4, §4a).
- The audit subject program now: `OGA-DROP Satisfied`, `OGA-DBLFREE Satisfied`,
  verdict `Accept` (was `Reject`).

### Unresolved
- **Partial-move per-point soundness** — not implemented, not claimed (§6).
- **`Conditional` has no true runtime guard.** `MaybeInit` maps to
  `DropStyle::Conditional`, but production never calls
  `get_or_create_drop_flag`, so `drop_flags` is empty and the `Conditional` arm
  falls back to keeping the `Drop` **unconditionally**. This is the
  representation's existing limit; the fix is conservative (retains, never
  prunes) and does not invent a guard.
- **Move-record / `optimize_mir` desync** — out of scope, tracked follow-up
  (§4a).
- **No LLVM end-to-end binary run** — impossible in this environment; not
  attempted; no end-to-end claim.
- **25 pre-existing `ownership_gate::tests` failures** — unchanged, unrelated.

### Excluded (not done)
- No specification or acceptance-rule changes.
- No gate-weakening or acceptance-policy change.
- No borrow-table / closure-capture / control-loop work.
- No unrelated refactoring.
- No staging, commit, push, merge, rebase, reset, clean, or stash.
- No LLVM end-to-end run; no production-readiness claim.

---

## 8. Files changed (summary)

| File | Change |
|---|---|
| `src/move_tracking.rs` | `build_from_mir` `StorageDead` arm no longer sets `is_moved` (`:171`); two tests flipped to assert `!is_moved`. |
| `src/drop_elaboration.rs` | `PointState`/join/entry/transfer/`compute_point_states`/`drop_style_at`/`state_at`; `StorageDead` arm no-op; `elaborate_function` sequencing; `elaborate_drops_in_mir` uses `drop_style_at`; 8 regression tests; `mark_uninitialized` retained `#[allow(dead_code)]`. |
| `src/ownership_gate.rs` | Test-only: renamed + flipped the defect-pinning test to expect `OGA-DROP Satisfied` / `Accept`. |

## 9. Next step

**STOP.** Return for architectural closure review.
No implementation authorization is assumed beyond this repair.
