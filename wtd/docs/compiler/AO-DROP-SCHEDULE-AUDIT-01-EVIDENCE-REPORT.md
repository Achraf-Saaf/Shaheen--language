# AO-DROP-SCHEDULE-AUDIT-01 — Path B Drop-Schedule Defect: Audit & Evidence Report

- **Date:** 2026-10-13
- **Order:** ARCHITECTURAL ORDER — AO-DROP-SCHEDULE-AUDIT-01 ("CONTRACT AND EVIDENCE FIRST").
- **Scope:** diagnose the drop-schedule defect reported in the Path B positive-transfer
  case. **No fix.** No spec change. No gate acceptance change.
- **Status:** AUDIT COMPLETE — defect **reproduced and root-caused** with positional
  evidence; a narrow deterministic unit test pins it; the focused suite is re-run and
  the baseline recorded. A full-program trace, the two evidence cases, and the
  resulting `OGA-DROP` / `OGA-DBLFREE` conclusions are given below.
- **Disposition:** **OPEN / BLOCKING FOR THE AFFECTED POSITIVE-TRANSFER CASE.** No
  repair started (per order: 4. architectural review before any fix).
- **Hygiene:** no git stage/commit/push/merge/rebase/reset/clean/stash. No leftover
  instrumentation (temporary tracing removed; `grep` for the audit markers returns
  nothing). No spec / borrow-table / closure-capture / control-loop changes. No
  end-to-end LLVM run attempted (impossible in this environment).
- **Verification limit:** all evidence below is from the unit runtime over the
  shipping MIR pipeline (`ast_to_mir::generate_mir` → `generate_mir_from_program`).
  No LLVM-driven binary execution is claimed.

---

## 1. Subject under audit

The mandated positive-transfer program (`depth/gate`-level test
`ownership_gate::tests::path_b_struct_bind_transfer_materializes_but_surfaces_preexisting_drop_defect`):

```shahin
هيكل شخص { اسم: نص }
دالة الرئيسيه() {
    متغير ش1 = شخص { اسم: "بيكل" };
    متغير ش2 = ش1;
}
```

Two locals, both of struct type `شخص` (`TypeId(17)`, registered `is_drop` via
`TypePropertyMap`). `ش2 = ش1` is a `Bind` (E1) transfer: `ش1` is consumed into `ش2`,
so `ش1` needs **no** drop and `ش2` needs **one** drop at scope exit. The Gate reports
`OGA-DROP = Failed` ("missing drop") and the overall verdict is `Reject`, even though
`OGA-MOVE` / `OGA-UAM` are `Satisfied` (the reviewed move carrier is correct).

## 2. Method

A temporary, env-gated trace (`SHAHIN_DROP_AUDIT=1`) dumped `shahin_main`'s
`drop_records`, `drop_instr_locations`, `locals`, per-block instruction lists and
terminators at each pipeline stage:

| stage | where |
|---|---|
| `A-pre-nll` | post-lowering, before `nll::insert_automatic_drops` |
| `B-post-nll` | after `nll::insert_automatic_drops` |
| `C-post-elab` | after `drop_elaboration::elaborate_drops` (== the moment `drop_records` is snapshotted) |
| `D-post-opt` | after `mir_optimize::optimize_mir` (shipping config only) |

The trace was removed before this report (verified: no `DROP-AUDIT` / `drop_audit_dump`
residue in `src/`).

## 3. The evidence chain (positional)

`local0 = ش1`, `local1 = ش2`.

### 3.1 Stage A — post-lowering (before NLL)

```
block[0] = [StorageLive(0),
            Assign(0, StructConstruct{ result_ty: TypeId(0), struct_type:"شخص",
                                       fields:[("اسم", Constant(TypeId(7), String("بيكل")))] }),
            StorageLive(1),
            Assign(1, Use(TypeId(17), Move(TypeId(17), local0))),
            Drop(local1), StorageDead(1), StorageDead(0)]           term = Goto(1)
block[1] = [Drop(local1), StorageDead(1), StorageDead(0)]           term = Return
```

Already at lowering there are **two** `Drop(local1)`:

- `block[0]` index 4 — emitted by `lower_block_statement`'s scope-exit sweep on the
  **body** block, immediately followed by `StorageDead(1)`.
- `block[1]` index 0 — emitted by `drop_all_active_locals` on the dedicated **cleanup**
  block created for the implicit return.

`StorageDead` creation points: `ast_to_mir.rs` body scope-exit
(`src/ast_to_mir.rs:1875–1882`, the `(locals_before..locals_after).rev()` sweep) and the
cleanup sweep (`drop_all_active_locals`, `src/ast_to_mir.rs:6623–6680`). The body-block
`Drop(local1)` at index 4 is the direct consequence of the body-block
`StorageDead(1)` being placed **before** the cleanup-block `Drop`.

### 3.2 Stage B — after `nll::insert_automatic_drops`

```
drop_instr_locations = [(0,4), (0,5), (1,0), (1,1)]

block[0] = [StorageLive(0), Assign(0, StructConstruct{...}), StorageLive(1),
            Assign(1, Move(local0)),
            Drop(local0),            <-- NLL: local0's "last use" is the Move at idx 3
            Drop(local1), StorageDead(1), StorageDead(0)]           term = Goto(1)
block[1] = [Drop(local1),
            Drop(local1),            <-- NLL: local1 has no read -> drop at block tail
            StorageDead(1), StorageDead(0)]                          term = Return
```

`insert_automatic_drops` (`src/nll.rs:1411–1460`) *adds* drops (four total). Note it also
adds `Drop(local0)` even though `local0`'s value was moved into `local1` — a latent
double-drop candidate; elaboration removes it too (below).

### 3.3 Stage C — after `drop_elaboration::elaborate_drops` (snapshot moment)

```
drop_instr_locations = []
drop_records         = []

block[0] = [StorageLive(0), Assign(0, StructConstruct{...}), StorageLive(1),
            Assign(1, Move(local0)), StorageDead(1), StorageDead(0)]  term = Goto(1)
block[1] = [StorageDead(1), StorageDead(0)]                           term = Return
```

**All four `Drop` instructions are deleted by elaboration**, including the needed
`Drop(local1)` and the body-block `Drop(local1)` that *preceded* `StorageDead(1)`.

### 3.4 Stage D — after `optimize_mir` (shipping)

```
SHAHIN_NO_MIR_OPT=1 : block[0] unchanged from C (4-instruction tail not present);
                      block[1] = [StorageDead(1), StorageDead(0)]
shipping (opt ON)   : block[0] = [StorageLive(0), StorageLive(1),
                                  StorageDead(1), StorageDead(0)]    term = Goto(1)
                      DCE removed both `Assign` statements (their dests are dead).
```

## 4. Root cause (exact mechanism)

1. **`StorageDead` is (mis)treated as a move.** `move_tracking::MoveData::build_from_mir`
   marks a path `is_moved = true` on **any** `StorageDead(local)`
   (`src/move_tracking.rs:171–178`) and on any `Drop` (`:157–169`). This is a **final
   snapshot keyed by path, not location-ordered.**
2. **`collect_init_states` reads the snapshot at each `StorageDead`.** On encountering
   `StorageDead(local)`, if the path is marked moved it calls `mark_uninitialized`
   (`src/drop_elaboration.rs:406–414` → `435–438`), so the local's single **final**
   `init_states` entry becomes `Uninit`.
2. **The init state is a single global final state, not a per-program-point state.**
   `elaborate_function` runs `collect_init_states` fully first, then
   `elaborate_drops_in_mir` (`src/drop_elaboration.rs:340`/`478–490`); phase 2 calls
   `drop_style(local)` once per Drop site but uses the **final** `init_states` entry.
   Because a `StorageDead(local1)` exists anywhere, the final state is `Uninit` →
   `drop_style == Dead` → **every** `Drop(local1)` is skipped, including the one that
   precedes the `StorageDead`.

Equivalently: `lower_block_statement` places the scope-exit `StorageDead` on the body
block while the scheduled `Drop` lives on the cleanup block; a *global, final* init-state
computation cannot distinguish "still initialized at the cleanup Drop" from "dead after
the body `StorageDead`", so it prunes the drop.

This is **orthogonal to the move carrier** (the reviewed increment) and **pre-existing**
in `drop_elaboration` / `move_tracking` / `nll` scheduling.

## 5. Resulting Gate conclusions (requirement 3 — cases separated)

The Gate is unchanged (acceptance criteria untouched). For the subject program:

### Case (i) — **Drop missing from the final MIR** (OBSERVED)

- `OGA-DROP = Failed`:
  `1 drop-scheduling violation(s): double-drop or missing-drop concrete counter-evidence (0 drop site(s) checked, 0 evidence gap(s))`
  - diagnostic `OGA-DROP-MISSING-DROP`: *"missing drop: local 1 (type id 17, registered is_drop) is dropped NOWHERE and moved NOWHERE in the function (AC-DROP-I-5 / OAD-D-5b)"*.
  - `local0` is exempt (its fact-anchored move record serves the represented transfer); `local1` is not moved and not dropped.
- Overall verdict: `Reject` (any `Failed` → `Reject`).
- Safety note: the failure is **fail-closed** — a needed drop being absent never converts to `Accept`. The codegen consequence (leak of `ش2`) is out of scope for this audit.

### Case (ii) — **Record desynced with the MIR** (mechanism proven; OBSERVED on the move carrier)

The drop/move records are snapshotted **after elaboration but before `optimize_mir`**
(`src/ast_to_mir.rs:592–616` snapshot; `src/ast_to_mir.rs:6748–6757` optimization).
`optimize_mir` (`dead_code_elimination` first, `src/mir_optimize.rs:1318–1330`) removes
statements and can `retain`-delete blocks, so a record's stored `Location` is
invalidated. `effective_record_location` / `effective_drop_location`
(`src/ownership_gate.rs:751–776`) return the stored location unchanged for non-terminal
records (no re-anchoring to surviving instructions).

This is directly **observed** on the **move** record in the same program:

- **no optimization** → `OGA-DBLFREE = Satisfied` (1 destruction site; the move record at
  `(0,3)` is judged against the un-optimized MIR where `Assign(1, Move(local0))` still
  exists, so `local0` is `Initialized`).
- **shipping (opt ON)** → `OGA-DBLFREE = Failed`:
  `1 exactly-once-destruction violation(s) ... (1 destruction site(s) checked, 0 evidence gap(s))`,
  diagnostic `DBLFREE-R3`: *"move of place Local{local:0} executes on storage the CFG
  proves was never initialized on this path (never-initialized move, R3)"*.
  DCE removed both `Assign`s, so at the record's stored location `local0` is `Uninit` →
  `judge_move` (`src/ownership_gate.rs:1382–1390`) reports a **spurious R3**.

For **drop** records this branch is currently **latent** (not reachable), because case
(i) deletes every drop before the snapshot — hence `drop_records == []` and OGA-DROP
never sees an orphan record today. If a scheduled `Drop` ever survives elaboration, the
identical snapshot-ordering defect will desync its record against the post-optimization
MIR (`OGA-DROP` orphan emitted-Drop / orphan record → `Unavailable` evidence gap).

### Case (iii) — conclusions summary

| case | evidence | `OGA-DROP` | `OGA-DBLFREE` | overall |
|---|---|---|---|---|
| (i) missing drop | emitted Drops pruned; `drop_records==[]` | **Failed** (missing-drop) | Satisfied (no opt) / Failed (opt, see (ii)) | **Reject** |
| (ii) record desync | pre-opt snapshot vs post-DCE MIR | — (dormant: no drops survive) | — | — |
| (ii) on move record | pre-opt `move_records` vs post-DCE MIR | Satisfied | **Failed** (false R3, shipping) | **Reject** |

Both are fail-closed; neither turns a genuine `Reject`/`Unavailable` into `Accept`.

## 6. Narrow test (requirement 4)

Added (unit test under `src/`, no acceptance/gate change):

`src/drop_elaboration.rs::tests::storage_dead_marks_path_moved_and_prunes_scheduled_drop`

It builds the exact two-block shape (body-block `StorageDead` + cleanup-block `Drop`),
runs the real `nll::insert_automatic_drops` + `elaborate_drops`, and asserts the
scheduled `Drop` is pruned. A **control** fixture (identical schedule, **no**
`StorageDead`) keeps the `Drop`, isolating the `StorageDead` marker as the trigger.
It does not lower acceptance criteria, does not disable the gate, and does not depend on
LLVM.

## 7. Focused re-runs (baseline recorded)

Recipe: `SHAHIN_LLVM_PREFIX` stub + `RUSTFLAGS` rust-lld/stub objects (workdir `A:\wtd\wtd`).

| command | result |
|---|---|
| `cargo check --bin shahin` | **exit 0** |
| `cargo test --lib drop_elaboration::tests` | **18 passed / 0 failed** (baseline 17 → +1 new) |
| `cargo test --lib drop_elaboration::tests::storage_dead_marks_path_moved_and_prunes_scheduled_drop` | **1 passed / 0 failed** |
| `cargo test --lib ownership_gate::tests::path_b` | **6 passed / 0 failed** |
| `cargo test --lib ast_to_mir::tests` | **2 passed / 0 failed** |
| `cargo test --lib ownership_gate::tests` | **82 passed / 25 failed** — the **same** pre-existing 25 (borrow-table analog); **no new failures** |

Pre-existing 25 failures (unchanged, out of scope): the `ac_borrow_*`, `b1_borrow_*`,
`b23_oga07_*`, `ac_nll_*`, `ac_uam_*`, `contract_12_*`,
`double_free_clean_fixture_resolves_satisfied_after_closure`,
`e_*`/`oga07`/`force` family listed in the run log. (These are the borrow-table analog
defect; the order forbids touching it this increment.)

## 8. Boundaries & what this audit does NOT claim

- **No fix.** This is CONTRACT/EVIDENCE FIRST; repair awaits architectural review and an
  approved fix contract.
- No change to the ownership spec, to `OGA-DROP`/`OGA-DBLFREE` acceptance, to the borrow
  table, closure capture, or control-flow loops.
- No end-to-end/LLVM verification (unavailable in this environment); no binary-run claim.
- The move-carrier increment is neither implicated nor re-scoped: `OGA-MOVE`/`OGA-UAM`
  remain `Satisfied` on the represented transfer; the blocking failure is the drop
  schedule.
- Overall ownership security remains **not production-approved**: this increment does not
  prove full safety and does not close the double-free / loop-analysis gaps.

## 9. Follow-ups (recorded, NOT started)

1. **Fix contract (primary):** make `drop_elaboration` location-aware — i.e. a per-program-
   point init-state (or a move/`StorageDead`-ordered transfer) so the cleanup-block `Drop`
   is judged at the point it executes, not against a single global final state; and/or stop
   `move_tracking::MoveData::build_from_mir` from marking a path moved on bare `StorageDead`.
   Alternative: align the body-block `StorageDead` with the cleanup `Drop`.
2. **Snapshot ordering:** take the `drop_records` (and reconsider `move_records`) snapshot
   *after* `optimize_mir`, or make `effective_*_location` robust to statement reindexing /
   block `retain`, to remove the case-(ii) desync (currently a spurious `OGA-DBLFREE`
   false-R3 under shipping optimization).
3. Borrow-table analog (the 25 pre-existing `ownership_gate::tests` failures).
4. Closure-capture host in `lower_call_expression` (`src/ast_to_mir.rs:5274`).

---

**STOP.** No repair is started; awaiting architectural review of this report and adoption
of a fix contract.
