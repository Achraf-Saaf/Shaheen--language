# MIR Record⇄Location Sync — Stage 1A Implementation & Closure Evidence

**Order:** AO-MIR-RECORD-LOCATION-SYNC-1A
**Contract:** `MIR-RECORD-LOCATION-SYNC-CONTRACT-01.md` Rev 01 (owner-accepted architectural basis)
**Branch / HEAD:** `milestone/i9.3` @ `df1efa21163294ed85ada81906b8ae34d5020691`
**Status:** Implementation complete. **Report only** — no Stage 1B, no commit (tree left uncommitted).

---

## 0. Scope actually executed (strict 1A only)

Stage 1A = *DCE emits an explicit per-block instruction-index shift map, applied
to every location-keyed record; a record whose serving instruction was removed
becomes an explicit orphan (fail-closed, never rebound).*

**Not touched (per order):** `canonicalize` semantics, `BlockId` identity/index
unification, `renumber_blocks`, `block_falls_through`/drop contract, GVN/LICM,
`Accept`/`Reject`/`Unavailable` precedence, the `Unavailable` cap, gate
obligation/diagnostic formats, no `BorrowId`/`MoveId`/`MirInst`.

### 0.1 Preflight result (mandatory check)
* `canonicalize` is a **no-op** for the `array_borrow` reproducer (block 1
  instruction list is unchanged by it) ⇒ **Stage 1A does NOT require modifying
  `canonicalize` or `BlockId` semantics.** No STOP condition was triggered.
* DCE writes nothing to `borrows`/`move_records`; it only retires/removes drops.
  All three record vectors were nevertheless covered (borrows, moves, drops) so
  the remap is total.
* Shipping pipeline order (main.rs): `canonicalize → mir-validate →
  constant-fold → **dce** → copy-propagation → gvn → licm → mir-validate →
  gate.evaluate`. DCE runs **once**.

---

## 1. Implementation

### 1.1 `src/mir.rs`
* `pub const ORPHAN_SENTINEL: usize = usize::MAX;` — a statement value that can
  never name a live instruction.
* `impl MirFunction::apply_dce_index_shifts(&mut self, shifts: &[(BlockId, Vec<usize>)])`
  — for each location-keyed record (`borrows`, non-terminal `move_records`,
  non-terminal `drop_records`):
  * statement **survived** → decremented by the number of removed indices
    strictly below it (order-preserving shift);
  * statement **was removed** → `statement = ORPHAN_SENTINEL` (explicit orphan;
    never rebound; never auto-accepted);
  * records are neither created, cloned, nor substituted.

### 1.2 `src/mir_optimize.rs`
* `dead_code_elimination_reporting` now delegates to a new
  `dead_code_elimination_reporting_indexed(...) -> (usize, Vec<DropId>, Vec<(BlockId, Vec<usize>)>)`,
  preserving the original 2-tuple signature for all existing callers.
* The DCE inner loop (`for (old_idx, instr) in block.instructions.iter().enumerate().rev()`)
  records each **survivor's old index** and derives the exact removed-index list
  per changed block (exact even with duplicate instructions).

### 1.3 `src/pass_manager/mod.rs`
* The DCE pass wrapper calls the `_indexed` variant and, when the shift map is
  non-empty, calls `func.apply_dce_index_shifts(&index_shifts)`.

### 1.4 `src/ownership_gate.rs` — Direction B (orphan detection, §B.5 / O7)
Both directions of the record↔execution bijection are now enforced:
* **borrows** (`evaluate_borrow`): every `BorrowData` must be served by an
  emitted `Rvalue::Borrow` at its exact `(place, kind)`; an unserved row
  increments `false_record_count` with an explicit `OGA-BORROW-FALSE-RECORD`
  diagnostic ("NO serving Rvalue::Borrow … orphan").
* **moves** (`evaluate_move`): every `MirMoveRecord` must be served by an emitted
  `Operand::Move` at its effective `(location, place)`; an unserved row
  increments `false_move_count` with an explicit `OGA-MOVE-FALSE-MOVE`
  diagnostic ("NO serving Operand::Move … orphan").
* This is deliberately **not** a literal reuse of the drop mechanism.

### 1.5 Integration defect found by the new tests (and fixed)
The orphan sentinel flows into the UAM scanner, which computed
`start.statement + 1`. With `usize::MAX` that **overflow-panicked in debug**
(and would wrap in release). Fixes:
* `scan_use_after_move_p`: `terminator_start = start.statement.saturating_add(1)`.
* `evaluate_uam`: an orphaned record (`statement == ORPHAN_SENTINEL`) is skipped
  as a UAM start point — it is not a valid move point; the MOVE obligation
  reports it.
This was a genuine shipping risk introduced by the sentinel; the mandatory
orphan test surfaced it before it could ship.

---

## 2. Acceptance evidence (D.1–D.7)

### D.1 — `array_borrow` Reject → correct verdict, with cause
`tests/reproducers/array_borrow.sha`

| | verdict | OGA-PROV | OGA-BORROW |
|---|---|---|---|
| baseline `df1efa2` | `Reject` | Failed (`1 borrow end-point(s) lack canonical…`) | Failed (`0 authentic`) |
| after Stage 1A | **`Accept`** | **Satisfied** (`2 borrow end-points cross-checked, OGA-07`) | **Satisfied** (`1 authentic`) |

Root cause: DCE removed old block-1 index 0 (`Assign(0, use(copy(1)))`); the
borrow record stayed at the stale statement 4 while the emitted borrow moved to
3 ⇒ `[OGA-07] … block 1 stmt 3 has NO matching` / `[OGA-BORROW-FALSE-RECORD]`.
The remap shifts the record 4 → 3; it now binds to its exact instruction.

### D.2 — removing instructions before a Borrow does not leave a stale index
* Unit test `mir::tests::test_apply_dce_index_shifts_moves_records_and_orphans_removed_sites`
  (passes): a borrow at old index 2 shifts to 1 after removal of index 0; a
  record at the removed index becomes `ORPHAN_SENTINEL`; no substitute record.
* `array_borrow` end-to-end (D.1) exercises the same path through the shipping
  DCE pass.

### D.3 — loss of a borrow/move record cannot pass silently or bind wrongly
* `ownership_gate::tests::stage1a_borrow_record_with_no_serving_instruction_is_orphan_reject`
  (passes): a `BorrowData` with no serving instruction ⇒ OGA-BORROW **Failed**,
  explicit `OGA-BORROW-FALSE-RECORD` "NO serving Rvalue::Borrow", verdict
  **Reject**; the sentinel location gives the same fail-closed outcome.
* `ownership_gate::tests::stage1a_move_record_with_no_serving_instruction_is_orphan_reject`
  (passes): a `MirMoveRecord` with no serving instruction ⇒ OGA-MOVE **Failed**,
  explicit "NO serving Operand::Move", verdict **Reject**; sentinel same.
* Non-regression of the previously *served* case is covered by the existing
  `path_b_move_carrier_fails_closed_never_accepts_fabrication` (c), which still
  yields `Unavailable` (never `Accept`) — Direction B correctly does not fire
  when a record **is** served.

### D.4 — existing drop-record tests do not regress
Full library suite failing set is byte-for-byte the same as the documented
baseline (see D.6); no drop/dblfree/NLL test changed state.

### D.5 — differential over the full baseline witness set
Replayed the **exact 459-file set** from
`corpus/corpus_sweep.blockfix.csv`, comparing each new verdict to its recorded
baseline verdict (same root, `A:\wtd\wtd`, `--dump-gate-report`):

```
same=458  missing=0  flips=1
Reject -> Accept   tests\reproducers\array_borrow.sha
```

* Exactly **one** flip, the intended one.
* **Zero** `Accept → Reject`.
* **Zero** `Unavailable` changes.

### D.6 — `cargo test --lib`, explicit baseline comparison
| run | passed | failed | ignored |
|---|---|---|---|
| documented baseline | 1699 | 29 | 7 |
| after Stage 1A | **1702** | **29** | 7 |

* +3 = the three new Stage 1A tests (all green): one in `mir::tests`, two in
  `ownership_gate::tests`.
* The 29 failures are the documented pre-existing set. Proven unchanged by a
  controlled experiment: disabling **all** Stage 1A effects (remap + both
  Direction-B blocks) and re-running yields the **identical 29 failing test
  names** and the same 1699/29/7 counts. Therefore Stage 1A altered zero
  lib-test outcomes.

### D.7 — hygiene / change surface
* `git diff --check` → **exit 0** (no whitespace/conflict-marker errors; only
  pre-existing LF→CRLF notices).
* Stage-1A source files touched: `src/mir.rs`, `src/mir_optimize.rs`,
  `src/pass_manager/mod.rs`, `src/ownership_gate.rs` (plus this doc and the new
  tests). No git writes were performed; the tree remains uncommitted.
* New doc: `docs/compiler/MIR-RECORD-LOCATION-SYNC-STAGE-1A-CLOSURE-01.md`.

---

## 3. Non-scope / open items (not done here, by order)
* **Stage 1B** (`block.id` vs `func.blocks` index separation; block
  removal/merge migration; `renumber_blocks`) — **not started**. The gate still
  treats `Location.block` as a block index in a few comparators
  (`collect_emitted_moves`, `effective_*_location`), which is only safe while
  id==index holds. This is the 1B deliverable.
* GVN/LICM latent staleness — documented, unchanged (GVN discards its clone;
  LICM is a stub).
* `BorrowId`/`MoveId`/`MirInst` — **not introduced**; not proven necessary for
  1A.

## 4. Residual risk
* The orphan sentinel now participates in gate scans; the only arithmetic on a
  record statement (`scan_use_after_move_p`) is `saturating_add`-guarded and the
  UAM scan skips sentinels. Other consumers key/compare on the location only
  (`HashMap` keys, `.get()`), which is sentinel-safe.
* Direction B is additive (stricter). It changed no corpus verdict and no test
  outcome, i.e. it closes the silent-loss hole without over-reaching on the
  current witness set.
