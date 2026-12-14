# AO-DROP-SCHEDULE-FIX-CONTRACT-01

**Authority:** Architectural review
**Status:** CONTRACT-ONLY AUTHORIZED — **IMPLEMENTATION NOT AUTHORIZED**
**Subject:** Repair contract for the Path B drop-schedule defect (`StorageDead` mis-treated as a move).
**Companion evidence:** `docs/compiler/AO-DROP-SCHEDULE-AUDIT-01-EVIDENCE-REPORT.md`

This document defines the semantics the repair must satisfy. It contains **no source changes, no test changes, no spec/acceptance changes**, and performs no git operations. Implementation begins only after architectural review of this contract and an explicit implementation authorization.

---

## 0. Evidence discipline (reading guide)

Every statement below is tagged:

| Tag | Meaning |
|-----|---------|
| **[PROVEN]** | Established by the audit with positional evidence (`AO-DROP-SCHEDULE-AUDIT-01-EVIDENCE-REPORT.md`); quoted code anchors are exact. |
| **[PROPOSED]** | A semantic change this contract asks architecture to adopt. Not yet implemented. |
| **[OPEN]** | An unresolved assumption or decision that requires an architectural ruling before or during implementation. |
| **[EXCLUDED]** | Explicitly out of scope for this increment (or for the fix altogether). |

Line anchors are `file:line` against the current working tree (branch `milestone/i9.3`, HEAD `7642a68`, all changes uncommitted). They are anchors, not authoritative line numbers; implementation must re-locate by symbol.

---

## 1. Proven facts (this contract's input)

These are **inputs**, reproduced only as needed; the audit report is the source of record.

- **[PROVEN] F1 — the defect is in drop *elaboration*, not the schedule emitter.** `ast_to_mir::lower_block_statement` emits a `Drop` on the *body* block for a still-live scope local, and `ast_to_mir::drop_all_active_locals` emits a *second* `Drop` for the same local on the dedicated cleanup/return block. Both are legitimate emissions; the schedule is internally duplicated, not missing.
  - body-block sweep: `src/ast_to_mir.rs:1861–1890`
  - cleanup sweep: `src/ast_to_mir.rs:6623–6661`, invoked from `lower_return` (`src/ast_to_mir.rs:4220–4222`) and the implicit-return path (`src/ast_to_mir.rs:1803–1814`)

- **[PROVEN] F2 — `StorageDead` is treated as a move in two places.**
  - `move_tracking::MoveData::build_from_mir` sets `MovePath::is_moved = true` on `Instruction::StorageDead(local)` — `src/move_tracking.rs:171–178`.
  - `drop_elaboration::collect_init_states` re-reads that final `is_moved` snapshot at `Instruction::StorageDead(local)` and calls `mark_uninitialized(local)` — `src/drop_elaboration.rs:406–415` → `src/drop_elaboration.rs:435–438`.

- **[PROVEN] F3 — the deciding state is a single global final snapshot, not per-program-point.** `collect_init_states` (`src/drop_elaboration.rs:340–432`) walks blocks in vector order and keeps exactly one `InitState` per local in `self.init_states`; `drop_style` (`src/drop_elaboration.rs:125–143`) reads only that map. Consequently any `StorageDead` *anywhere* (or any later move) overwrites the state used to judge an *earlier* `Drop`.

- **[PROVEN] F3b — `MoveData` likewise exposes only a final snapshot.** `is_moved` (`src/move_tracking.rs:278–280`) reads the `MovePath::is_moved` flag after the whole linear scan; the per-location event lists `location_to_moves` / `location_to_inits` (exposed by `moves_at` `src/move_tracking.rs:258` and `inits_at` `src/move_tracking.rs:268`) exist but are **not** consumed by elaboration for the pruning decision.

- **[PROVEN] F3c — `Drop` is treated as a *move* by `MoveData`.** `build_from_mir`'s `Instruction::Drop` arm pushes a `MoveOut` and sets `is_moved = true` (`src/move_tracking.rs:157–170`). This makes a drop look like a consumption to `MoveData`, but `collect_init_states` uses only the final snapshot, so the effect on the *needed* `Drop` is a global kill rather than a per-point transition.

- **[PROVEN] F4 — the observed failure on the audit subject.** Program:
  ```
  هيكل شخص { اسم: نص }
  دالة الرئيسيه() {
      متغير ش1 = شخص { اسم: "بيكل" }
      متغير ش2 = ش1
  }
  ```
  - Stage A (post-lowering): body block carries `Drop(local1)` before `StorageDead(1)`; cleanup block carries `Drop(local1)`; plus `StorageDead(1)`, `StorageDead(0)`.
  - Stage B (post-`nll::insert_automatic_drops`, `src/nll.rs:1411`): 4 drops — `Drop(local0)` (spurious; `local0` was moved into `local1`), two `Drop(local1)` (body + cleanup), all with `StorageDead` markers.
  - Stage C (post-`elaborate_drops`): **0 drops**, `drop_records = []`. Every `Drop` was classified `DropStyle::Dead` because the final `is_moved` snapshot for both locals is `true` (from the moved `local0` and the `StorageDead` markers).
  - Stage D (shipping `optimize_mir`, `src/ast_to_mir.rs:6748–6757`): DCE removes both dead `Assign`s.
  - Gate: `OGA-DROP = Failed` (`OGA-DROP-MISSING-DROP`: `local1` registered `is_drop`, dropped/moved nowhere) → verdict `Reject`. `OGA-DBLFREE = Satisfied` under `SHAHIN_NO_MIR_OPT`, **`Failed`** under shipping opt with a spurious `DBLFREE-R3` (move record at stale pre-opt location `(0,3)` judged against the post-DCE MIR where `local0` is `Uninit`).

- **[PROVEN] F5 — the gate verdict is correct *given* the MIR.** The gate is not at fault: it fails closed because the MIR genuinely lost a required destruction. Fixing the MIR does **not** require any gate change.

- **[PROVEN] F6 — DCE preserves destruction instructions.** `optimize_mir::dead_code_elimination` (`src/mir_optimize.rs:20`) retains `Instruction::Drop` (`:89–91`) and `Instruction::StorageLive` / `Instruction::StorageDead` (`:96–98`); it removes only dead `Assign`s/uses. Consequence: the **structural set** of surviving drops is stable across optimization; only `statement` indices shift when earlier instructions are removed.

- **[PROVEN] F7 — the existing narrow test pins the defect.** `src/drop_elaboration.rs::tests::storage_dead_marks_path_moved_and_prunes_scheduled_drop` (`:1100`) asserts the buggy outcome (`count_drops == 0`) plus a no-`StorageDead` control that keeps the drop. `src/ownership_gate.rs::tests::path_b_struct_bind_transfer_materializes_but_surfaces_preexisting_drop_defect` (`:7365`) asserts `OGA-DROP == Failed` and `verdict == Reject`. Both are **defect-pinning** and must be flipped by the authorized fix (see §4.6).

---

## 2. Required semantic model

### 2.1 Three kinds of state (deliverable requirement 1)

**[PROPOSED]** The repair must make explicit three distinct notions and must forbid conflation:

1. **Program-point state** `S(p, l)` — for local `l` at program point `p`, the value-availability of `l` upon *every* CFG path reaching `p`, joined together. This is the only admissible input to a per-`Drop` pruning decision.
2. **Scope-exit state** `S_exit(l)` — the program-point state at the scope-exit point of `l`. In the current lowering, `l`'s scope-exit point is the cleanup-block sweep (or the body-block sweep when the block falls through). `S_exit` is therefore `S(p, l)` evaluated *at the sweep site*, not a separate global value.
3. **Final snapshot** `S_final(l)` — a single value per local after a linear pass. It is a *summary*, not a state. It is admissible only as a conservative upper bound (`Init` ⇒ never prune; `MaybeInit` ⇒ keep guarded); it is **never** admissible to prune a drop (`Uninit` ⇒ remove) unless it is exactly the join `S(p, l)` at that drop's point.

Rationale: the current code computes `S_final` (`collect_init_states`) and applies it at every point (`drop_style`), which is case (i) of the defect (drop missing from the final MIR, §1 F4).

### 2.2 Required initialization state at every scheduled `Drop` (requirement 2)

**[PROPOSED]** For each `Instruction::Drop(place)` occurring at program point `p = (block B, statement k)`:

```
S(p, l) = ⊔ { value-state of l at end of path P | P reaches p }
```
where `l = place.local()` and the value-state domain is `⊥ ⊑ Uninit ⊑ MaybeInit ⊑ Init` with join:

| ⊔ | `Uninit` | `MaybeInit` | `Init` |
|---|---|---|---|
| `Uninit` | `Uninit` | `MaybeInit` | `MaybeInit` |
| `MaybeInit` | `MaybeInit` | `MaybeInit` | `MaybeInit` |
| `Init` | `MaybeInit` | `MaybeInit` | `Init` |

and `⊥` (no path) is the identity. The transfer function (forward, in program order) is:

| Instruction | Effect on `S` |
|---|---|
| `StorageLive(l)` | none (liveness only) |
| `Assign(l, rv)` | `l := Init`; for every operand moved by `rv` (`Operand::Move`), the moved place `:= Uninit`; projected writes set only the written field |
| `Drop(place)` | the dropped place `:= Uninit` (destruction consumes — see §2.3 I3) |
| `StorageDead(l)` | **none — must NOT change `S`** (§2.3 I1) |
| move-out (recorded) | the moved place `:= Uninit` |

Then:

| `S(p, l)` | `DropStyle` | Required action |
|---|---|---|
| `Init` | `Static` | keep `Drop(l)` unconditionally |
| `Uninit` | `Dead` | prune `Drop(l)` |
| `MaybeInit` | `Conditional` | keep `Drop(l)` guarded by a drop flag |
| `⊥` (unreachable point) | n/a | unreachable code; must not influence reachable drops |

**[OPEN] O1 — `Drop`-consumes semantics.** Whether `Drop` itself sets the place `Uninit` (invariant §2.3 I3) is a decision. It is *required* to prevent double-drops once the under-pruning is fixed (the audit subject legitimately schedules two drops of `local1` on one path: body + cleanup). If rejected, the equivalent must be achieved another way (see §4.1 S3 and decision **D1** in §8).

### 2.3 The invariant tying `StorageDead`, move facts, init state and pruning (requirement 3)

**[PROPOSED] INV-DROP-SCHED.** All five clauses are required to hold at `elaborate_drops` time and after:

- **I1 — `StorageDead` is a storage-liveness marker, not a move.** `StorageDead(l)` ends the *validity interval* of `l`'s storage from that point on; it does **not** change the value-availability of `l` at any point at or before it. Consequently neither `MoveData::is_moved` nor `DropElaboration::init_states` may become `Uninit` *solely* because a `StorageDead(l)` exists. (`src/move_tracking.rs:171–178` and `src/drop_elaboration.rs:406–415` violate I1 today.)
- **I2 — move facts uninitialize exactly their place.** A canonical move of `x` — evidenced by `Operand::Move(x)` in the MIR (`src/move_tracking.rs:137–153`) and, where present, an anchored `MirMoveRecord` — makes `x` `Uninit` at that point and thereafter on that path, until re-initialized by `Assign`. `MoveData` and elaboration must not disagree about *which* place moved. In particular, an `Instruction::Drop(place)` must not be recorded as a move of `place`'s value for the purpose of deciding whether `place` was already moved (see §4.1 S3).
- **I3 — a destruction consumes its place.** After `Drop(place)` executes on a path, `place` is `Uninit` on that path until re-initialized. (This collapses the body/cleanup duplicate to exactly one surviving destruction per path.)
- **I4 — pruning is per-point and only from `S(p, l)`.** A scheduled `Drop(l)` at `p` is removed **iff** `S(p, l) = Uninit`; it is retained unconditionally iff `S(p, l) = Init`, and retained guarded iff `S(p, l) = MaybeInit`. No pruning decision may derive from `S_final`, from a `StorageDead` on another block/path, or from the mere existence of *some* move of `l` somewhere in the function.
- **I5 — reachability/evidence safety.** If `S(p, l)` cannot be established (unreachable block, missing CFG edge data, unsupported `Rvalue` shape), the state must default to `MaybeInit` **or** be surfaced as an evidence gap — never `Uninit`. Pruning is only ever justified by a *complete* join of `Uninit` over all reaching paths.

### 2.4 Cleanup behavior across body and cleanup blocks (requirement 4)

**[PROPOSED]** The body-block sweep and the cleanup-block sweep must both be preserved as *emission* sites, and elaboration must reconcile them to **exactly one** destruction per local per path:

- A local still live on all paths reaching the cleanup block is destroyed **exactly once** (either at the body sweep or the cleanup sweep, never both, never neither).
- A local already moved into another value (the `ش1`/`ش2` case) is **not** destroyed on that path.
- A path that reaches the cleanup block *without* passing the body-block sweep (e.g., an earlier `return` that jumps directly to cleanup) must still destroy the local.
- If some paths destroyed the local and others did not, the surviving destruction must be `Conditional` (`MaybeInit`), guarded by a drop flag; not pruned, not made unconditional.

### 2.4a Relationship to the existing drop-flag machinery (prospective, not authorized)

The representation already carries `drop_flags`, `field_drop_flags`, `needs_flag`, `insert_drop_flag_inits` (`src/drop_elaboration.rs:169–196`, `:591–641`) and `DropStyle::Conditional` emission (`:495–512`). **[PROPOSED]** The repair must reuse this machinery for `MaybeInit`; intact flag semantics are required for the multi-path fixture (§5 FIX-5). **[OPEN]** whether the current flag update points are complete for all paths (flagged as decision **D2**).

---

## 3. Required post-fix behavior (acceptance of the repair)

**[PROPOSED]** After the fix, for the audit subject (§1 F4) and the fixtures in §5:

1. `Drop(local1)` survives **exactly once** on the executable path (body block *or* cleanup block, not both); the surviving instruction appears in the final MIR after `optimize_mir`.
2. `Drop(local0)` is pruned (`local0` was moved into `local1`; `S = Uninit`).
3. `OGA-DROP` reaches `Satisfied` for the subject — no missing destruction, no double destruction.
4. `OGA-MOVE` / `OGA-UAM` remain `Satisfied`; the move carrier is untouched.
5. No existing *passing* obligation or verdict regresses. In particular number-typed programs (no drops) and the represented-transfer positive fixture must remain `Accept`.
6. The gate remains **unchanged** (§7).

---

## 4. Proposed changes and their exact surfaces (NOT authorized)

Each item states: the existing code path, the failing pre-fix fixture, the expected post-fix MIR, the distinguishing regression test, and compatibility risk (requirement 8 evidence discipline).

### 4.1 S1 — `StorageDead` must not mark a path moved  *(fixes case (i) root cause)*

- **Existing code paths:** `src/move_tracking.rs:171–178`; `src/drop_elaboration.rs:406–415` (and its callee `mark_uninitialized`, `:435–438`).
- **Change:** remove `StorageDead` from the set of *value-uninitializing* events. `StorageDead`/`StorageLive` may still be recorded for liveness, but must not affect `MovePath::is_moved` or `init_states`.
- **Failing pre-fix fixture:** FIX-1, FIX-2 (§5).
- **Expected post-fix MIR:** the `Drop` before `StorageDead` (FIX-1) survives; the cleanup `Drop` in FIX-2 survives (as the single survivor under I3).
- **Distinguishing test:** `storage_dead_marks_path_moved_and_prunes_scheduled_drop` (`src/drop_elaboration.rs:1100`) is **inverted** to assert the drop survives; the no-`StorageDead` control remains as the equivalence witness.
- **Compatibility risk:** low; only the `StorageDead` arm changes. Programs with no `StorageDead` are unaffected.

### 4.2 S2 — per-program-point initialization state (CFG dataflow)  *(fixes the global-final-state conflation)*

- **Existing code path:** `src/drop_elaboration.rs:340–432` (`collect_init_states`, single linear scan) feeding `drop_style:125–143`, consumed by `elaborate_drops_in_mir:478–588`. Supporting per-location data already exists: `MoveData::location_to_moves` / `location_to_inits` (`src/move_tracking.rs:258,268`), and branch-merge logic exists but is only used by unit tests: `merge_branches` (`src/drop_elaboration.rs:253–324`).
- **Proposed change:** replace the single final `init_states` map with a forward CFG dataflow producing the `in`-state at each program point (join per §2.2), and have `elaborate_drops_in_mir` consult `S(p, l)` at each `Drop`'s exact point. The dataflow must be **deterministic** (stable block ordering; join is commutative/associative).
- **Failing pre-fix fixture:** FIX-5 (multi-path) and FIX-2 (the cleanup drop is on a different block than the body `StorageDead`).
- **Expected post-fix MIR:** FIX-2 keeps one drop; FIX-5 keeps a guarded drop.
- **Distinguishing regression test:** FIX-5 fixture must fail pre-fix (wrong status) and pass post-fix; monitored by assertion on `Drop` and drop-flag presence.
- **Compatibility risk:** medium. This changes the elaboration engine; all existing `drop_elaboration::tests` (12 behavior tests, §4.6) must be re-validated. Determinism is a hard requirement.

### 4.3 S3 — destruction consumes (per-point transition)  *(prevents double-drop once S1/S2 land)*

- **Existing code path:** `MoveData` `Instruction::Drop` arm currently records a `MoveOut` + `is_moved = true` (`src/move_tracking.rs:157–170`); elaboration's `Drop` arm only sets `needs_flag`/`mark_field_moved` (`src/drop_elaboration.rs:416–428`).
- **Proposed change:** model `Drop(place)` as a transition `place := Uninit` at that point (I3), so a *subsequent* drop of the same place on the same path is `Dead` and pruned. **Two admissible implementations (decision D1, §8):**
  - **(a)** In the elaboration dataflow, apply `place := Uninit` after each `Drop`; keep `MoveData` a pure move/init tracker (drop no longer injects a `MoveOut`).
  - **(b)** Keep `MoveData`'s drop-as-move for the *source-order* kill, and additionally make elaboration consume; this is more invasive and risks confusing move facts with deaths.
- **Failing pre-fix fixture:** FIX-2 (body + cleanup drop on one path) — without S3 (given S1+S2) both drops survive and `OGA-DROP` would report a double drop.
- **Expected post-fix MIR:** exactly one `Drop(local1)` on the path.
- **Distinguishing regression test:** FIX-2 asserts `count_drops(local1) == 1` in the final MIR.
- **Compatibility risk:** medium; interacts with `OGA-DBLFREE`'s whole-local sweep model (the gate already treats a second drop of a moved whole local as a legal no-op — the MIR must not present it as a genuine double free).

### 4.4 S4 — drop-record snapshot ordering  ⛔ **EXCLUDED from this contract** (see §6)

### 4.5 What must NOT change

- Gate logic, acceptance policy, obligation codes, verdict rules (`src/ownership_gate.rs`).
- The move carrier and its fact-gated flip (`src/semantic_arena.rs` materializer; `move_records` emission).
- Borrow-table handling, closure capture, control loops.
- `DropStyle::Open` semantics for partial moves (must be *preserved and made per-point correct*, not removed).

### 4.6 Blast radius / compatibility (requirement 8, last bullet)

**[PROVEN]** Two tests currently *pin the defect* and must be flipped by the authorized fix:

| Test | Location | Current assertion | Required post-fix assertion |
|---|---|---|---|
| `storage_dead_marks_path_moved_and_prunes_scheduled_drop` | `src/drop_elaboration.rs:1100` | `count_drops == 0` (defect) + control keeps drop | defect case keeps **exactly one** drop; control unchanged |
| `path_b_struct_bind_transfer_materializes_but_surfaces_preexisting_drop_defect` | `src/ownership_gate.rs:7365` | `OGA-DROP == Failed`, `verdict == Reject` | `OGA-DROP == Satisfied`, `verdict == Accept` |

**[PROVEN]** The remaining `drop_elaboration::tests` behavior tests are: `test_drop_style_{static,dead,conditional,open,open_not_partial}`, `test_merge_branches_{both_init,one_init_one_uninit,field_level_partial,field_reinit_one_branch,field_reinit_both_branches}`, `test_snapshot_and_merge`, `test_find_field_index`, `test_open_expand_all_fields`, `test_partial_reinit_{single_field,multiple_fields}`, `test_partial_reinit_from_collect_init_states`, `test_type_needs_drop`. Under S1–S3 (particularly S2) **all** must be re-run and any that encode the global-final-state assumption must be re-derived, not merely adjusted to pass.

**[PROVEN]** Path B gate tests that must **not** regress: `path_b_unmaterialized_move_carrier_is_unavailable_never_satisfied` (`:7044`), `path_b_ast_materializes_and_represents_real_struct_field_move` (`:7804`), `path_b_positive_no_transfer_program_accepts` (`:7269`), `path_b_positive_represented_transfer_accepts` (`:7307`), `path_b_move_carrier_fails_closed_never_accepts_fabrication` (`:7437`).

> UPDATE: the second test was renamed from `path_b_ast_materializes_real_struct_field_move_and_rejects_unrepresented_transfer` and its expectation inverted from the negative (`OGA-MOVE` Failed / `Reject`) to the positive (`OGA-MOVE` Satisfied / `Accept`). Reason: option 3 (`AO-F-PMF3-STRUCTFIELD-HOST-SCOPE-01`) now executes the `StructField` host in the shipping MIR, so the transfer is represented and the program is legal. See `AO-F-PMF3-STRUCTFIELD-HOST-TEST-REALIGNMENT-01.md`. The parenthesised line numbers in this paragraph are the historical ones; the renamed test now lives at `:7804`.

**[PROVEN]** Baseline to beat (recorded in the audit): `cargo check --bin shahin` exit 0; `drop_elaboration::tests` 18/0; `ownership_gate::tests::path_b` 6/0; `ast_to_mir::tests` 2/0; `ownership_gate::tests` **82 passed / 25 pre-existing failures** (borrow-table analog, out of scope). The fix must not increase the 25.

---

## 5. Regression fixtures (deliverable requirement 5)

**[PROPOSED]** All new tests must be **unit tests under `src/`** (integration crates cannot link in this environment). Each fixture is defined by (a) a program or hand-built MIR, (b) the pre-fix observable, (c) the required post-fix MIR. `S` denotes the per-point state of §2.2.

| ID | Shape | Pre-fix (bug) | Required post-fix | Covers requirement |
|---|---|---|---|---|
| **FIX-1** | `Drop(l)` immediately **before** `StorageDead(l)`, same block, straight-line | `Drop(l)` pruned | `Drop(l)` **kept**; `S(l)=Init` at the drop | "`Drop` before `StorageDead`" |
| **FIX-2** | `StorageDead(l)` on **body** block; `Drop(l)` on **cleanup** block (audit subject) | all drops pruned | **exactly one** `Drop(l)` on the path; `Drop(local0)` pruned | "`StorageDead` on body block, `Drop` on cleanup block" |
| **FIX-3** | value genuinely **moved** (`ش1 → ش2`); a scheduled `Drop(moved)` exists | pruned (for the *wrong* reason: global `Uninit`) | still pruned — but because `S(moved)=Uninit` at its point, **not** because of a distant `StorageDead` | "genuinely moved value must not be dropped" |
| **FIX-3′ (control)** | FIX-2 with **no** `StorageDead` anywhere | drop kept (already correct) | unchanged | isolates `StorageDead` as trigger |
| **FIX-4** | struct with one field moved out (FieldAccess/`Operand::Move`), then struct `Drop` | whole drop pruned or over-dropped | `DropStyle::Open`: moved field **not** dropped; remaining drop-needing fields dropped | "partially initialized / partially moved place" |
| **FIX-5** | `if` merge: one arm initializes `l`, other does not; `Drop(l)` in join block | pruned or unconditional (wrong) | `S(l)=MaybeInit` → **Conditional** guarded drop (flag present) | "multiple control-flow paths with different initialization states" |
| **FIX-5b** | `if` where **both** branches initialize `l` → merge | — | `S(l)=Init` → **Static** unconditional drop | same, positive control |
| **FIX-5c** | `if` where one branch moves `l` out, the other does not → merge | — | `S(l)=MaybeInit` → **Conditional** (or `Open` if a field moved) | same, partial-move control |

**[OPEN] Assumption A1 (partial move representation).** FIX-5c and FIX-2's field variant assume `DropStyle::Open` + `field_init_states` correctly track partial moves under the per-point engine. If the per-point engine cannot yet soundly represent field-level joins, FIX-5c must be **fail-closed** (`MaybeInit` → `Conditional`/`Open`, never pruned) rather than asserted as `Open`-correct. This is decision **D2** (§8).

---

## 6. Assertions over intermediate and final MIR (deliverable requirement 6)

**[PROPOSED]** For each fixture, assert at **both** stages, deterministically:

**Intermediate (immediately after `elaborate_drops`, before `optimize_mir`):**
- the multiset of surviving `Instruction::Drop` keyed by `(block.id, place)` equals the expected set;
- no expected `Drop` was pruned; no unexpected `Drop` remains (catches both under- and over-pruning);
- where `Conditional` is required, the guarded sequence (flag read → `Drop` → flag clear) is present and a drop flag was created (`needs_drop_flag`/`drop_flags`).

**Final (after `optimize_mir`):**
- the **structural** set of `Drop` instructions is unchanged from the intermediate stage (justified by F6: DCE retains `Drop`/`StorageLive`/`StorageDead`, `src/mir_optimize.rs:89–98`);
- `StorageDead` markers are neither the cause of any pruning nor themselves removed in a way that resurrects a pruned drop.

**Drop records:**
- assert `MirDropRecord`s snapshot for the function match the surviving emitted drops **1:1** at the post-elaboration snapshot (`src/ast_to_mir.rs:592–616`) by `(block, statement, place)` and carry the correct type id;
- **[EXCLUDED]** exact `statement`-index stability of records *across* `optimize_mir` is **not** asserted here — it is the tracked follow-up (§6/tracked, below) and must not be conflated with the drop-schedule fix.

**Gate-level (only where the fixture is a full program):**
- FIX-2 as a program: `OGA-DROP == Satisfied`; assert the gate is otherwise unchanged.
- Because the move-record/optimization desync (tracked follow-up) can perturb `OGA-DBLFREE` under shipping opt, drop-schedule fixtures must assert on the **MIR drop set** as the primary signal and treat the gate verdict as secondary; a drop-schedule fixture must not be made to pass by weakening `OGA-DBLFREE`.

---

## 7. Tracked follow-up — move-record optimization/desync (deliverable requirement 7)

**[EXCLUDED from this contract; explicitly tracked as its own future work.]**

- **Follow-up FU-1 — snapshot/eff-location ordering.** `MirDropRecord`/`MirMoveRecord` snapshot after elaboration but before `optimize_mir` (`src/ast_to_mir.rs:592–616`, `:6748–6757`). Under DCE, statement indices shift, so `effective_record_location` / `effective_drop_location` (`src/ownership_gate.rs:751–776`) can judge a record against a reindexed MIR → the observed spurious `OGA-DBLFREE` `DBLFREE-R3` (audit §1 F4, stage D). Fix candidate: snapshot records *after* `optimize_mir`, or make `effective_*_location` robust to reindex/`retain`.
- **Why separate:** this is a *record-location* defect, not a drop-*schedule* defect. The drop fix must not depend on it, and this contract must not silently absorb it. It requires its own evidence and its own fix contract. **[PROPOSED]** It is explicitly out of scope for AO-DROP-SCHEDULE-FIX-01.
- Also recorded and out of scope: the borrow-table analog of the same desync, and the closure-capture host.

---

## 8. Fail-closed preservation (deliverable requirement 8)

**[PROPOSED]** The repair must preserve, and may not weaken, ownership-gate fail-closed behavior:

- **No gate edits.** The fix is confined to the MIR producers (S1–S3). `src/ownership_gate.rs` acceptance/verdict logic is untouched.
- **Uncertainty resolves to `MaybeInit`, not `Uninit`.** An unknown/unreachable state keeps the drop guarded or surfaces an evidence gap → the gate may return `Unavailable`/`Failed`, never `Satisfied`.
- **Never turn `Reject`/`Unavailable` into `Accept` via MIR massaging.** The fix must not fabricate initialization to satisfy `OGA-DROP`; it must restore the *evidence* (a real scheduled destruction whose per-point state is `Init`).
- **Move-carrier integrity remains.** A genuine Move-class transfer that the MIR does not represent must still fail closed; S1–S3 must not interact with carrier fact-gating.

---

## 9. Explicit exclusions

- No source changes; no test changes; no specification changes; no acceptance-policy changes.
- No borrow-table changes; no closure-capture changes; no control-loop changes.
- No LLVM end-to-end run; no end-to-end correctness claim.
- No git staging, commit, push, merge, rebase, reset, clean, or stash.
- S4 (drop-record snapshot reordering) and the move-record desync are **out** (§7).
- Partial-move soundness beyond what the fixtures force is out (§8 A1/D2).
- The 25 pre-existing `ownership_gate::tests` failures (borrow-table analog) are out.

---

## 10. Open decisions required before implementation

| ID | Decision | Options | Impact |
|---|---|---|---|
| **D1** | S3 semantics — does `Drop` consume the place? | (a) elaboration applies `:= Uninit` on drop and `MoveData` stops injecting a `MoveOut` for drops; (b) other | Determines whether FIX-2 yields exactly-one drop or a double-drop. |
| **D2** | Multi-path / partial-move soundness | full CFG join incl. field-level, vs. conservative `Conditional`/`Open` fallback when field joins are not sound | Bounds FIX-5c, FIX-2 field variant, and the size of the S2 rework. |
| **D3** | Dataflow engine shape | a proper `MaybeInitializedPlaces` lattice (recommended, cf. `merge_branches`) vs. a lighter per-location event replay | Correctness, determinism, and review cost of S2. |
| **D4** | Cutover of defect-pinning tests | flip in the same change (recommended) vs. add new tests and leave old ones | F7 tests must not remain asserting the bug. |

**[OPEN] Unresolved assumptions (recorded, not settled):**
- A1 — partial-move representation is per-point-correct as-is (see D2).
- A2 — drop-flag update points are complete for all `MaybeInit` paths (see D2).
- A3 — the per-point dataflow is deterministic under the block ordering used by `MirFunction` (must be validated; D3).

---

## 11. Evidence checklist (deliverable requirement: evidence per semantic change)

Before implementation is authorized to land, each proposed change (S1, S2, S3) must have, in the implementation report:

1. the exact existing code path (file:line) it replaces; ✅ mapped in §4;
- the failing pre-fix fixture (FIX-x) with the currently-observed value;
- the expected post-fix MIR (drop set and, where applicable, flag sequence);
- the regression test that distinguishes correct from current behavior;
- the list of existing tests touched by the change and their disposition (`unchanged` / `re-derived` / **flipped**, per §4.6).

---

**STOP.** This contract awaits architectural review. No implementation is authorized by this document. No file other than `docs/compiler/AO-DROP-SCHEDULE-FIX-CONTRACT-01.md` was created or modified; no test, spec, gate, or repository state was changed.
