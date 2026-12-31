# AO-F-MOVE2 - NLL drop-insertion coordinate defect - Scope - 01

*Stage:* ownership false-reject family (`F-MOVE2`: "two moves in one block").
*Classification:* SCOPE / PROPOSAL (docs-only). No source, test, MIR, gate, or Git change.
*Status:* **APPROVED and EXECUTED (2026-10-18)** - closure record at
`AO-F-MOVE2-NLL-DROP-INSERTION-CLOSURE-01.md`.
*Prepared:* 2026-10-18.
*Predecessors:*
`AO-MIR-RECORD-LOCATION-SYNC-1B-C2-E1-ADJUDICATION-01.md` (RATIFIED; its `V3`/`V4`
cross-checks are the first record of this shape),
`AO-DROP-SCHEDULE-FIX-01-CLOSURE-REPORT.md` (per-point init states; closed),
`AO-DROP-SCHEDULE-AUDIT-01-EVIDENCE-REPORT.md`,
`AO-DROP-B1-REMEDIATION-CONTRACT-01.md`.

---

## 1. Objective

Eliminate a **false `Reject`** of a valid program that contains **two moves in one basic
block**. The defect is a bounded coordinate/aliasing bug in the drop-insertion loop of
`nll::insert_automatic_drops` (`src/nll.rs:1449-1476`). This scope pins:

1. the measured symptom and the minimal repro;
2. the root cause, proven from the MIR;
3. the bounded, single-function fix;
4. the test + corpus evidence required before it may close.

**Docs-only.** No source, test, MIR, gate, or Git change is made by this document.

---

## 2. Symptom (measured)

### 2.1 Minimal repro `v_d` - two moves in one function

Probe `v_d` (Arabic identifiers are given as Rust `\u{...}` escapes; the byte sequence is
the exact content of `A:\opencode_tmp\mc\v_d_two_moves.sha`):

```text
\u{62f}\u{627}\u{644}\u{629} foo() -> \u{639}\u{62f}\u{62f} {
    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{633} = "\u{623}"
    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{635} = \u{633}
    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{639} = "\u{628}"
    \u{645}\u{62a}\u{63a}\u{64a}\u{631} \u{642} = \u{639}
    \u{631}\u{62c}\u{639} 0
}
```

In English: `foo` declares four locals - `L0`, `L1`, `L2`, `L3` - bound to `"A"`,
`move(L0)`, `"B"`, `move(L2)`, then `return 0`. Two owned locals are each moved exactly
once into another local (`L0 -> L1` and `L2 -> L3`); nothing is read after a move,
nothing is dropped twice, nothing is read uninitialized.

**Current verdict: `Reject`**, with three diagnostics and **no `[GATE-REPORT]`** (the
abort is in front of the gate):

```text
[errorE40001] <use-after-drop: 'local_2' was dropped but is used at
               Location { block: 0, statement: 8 }>          (src/polonius.rs:1217)
[errorE40001] <ownership error: variable '2' used after its drop at
               Location { block: 0, statement: 8 }>          (src/nll.rs)
[errorE40001] <use of an uninitialized variable: L2>          (src/borrow_check.rs:1312)
```

`E40001` is `error_codes::MIR_INVALID_BLOCK` (`src/diagnostic.rs:469`), reused here for
NLL/ownership errors - the already-recorded `diagnostics-quality` item; it is **not**
part of this scope.

**The correct result is `Accept`.**

### 2.2 Controls (same binary, same session)

| probe | shape | moves | verdict | gate evidence |
|---|---|---|---|---|
| `v_a` | one move into a fresh local | 1 | **Accept** | `false_move=0`, `uam_checked=1` |
| `v_b` | move, then an unrelated const local | 1 | **Accept** | `false_move=0`, `uam_checked=1` |
| `v_c` | const local, then a move | 1 | **Accept** | `false_move=0`, `uam_checked=1` |
| `v_d` | **two** moves in the same function | 2 | **Reject** | no `[GATE-REPORT]` (front-of-gate abort, `E40001`) |

Measured this pass with `A:\opencode_tmp\shahin_t2\debug\shahin.exe` (`--dump-gate-report`),
2026-10-18. One caveat: that binary (06:11) predates the concurrent
`AO-E30003-DIAGNOSTIC-*` source edits (07:53-08:10) that are also in the working tree, so
after a rebuild the diagnostic **code** reported for `v_d` may change (that is the separate
`diagnostics-quality` item). The **verdict** defect is unaffected: it lives in
`src/nll.rs`, which is unchanged since 05:54 and is included in that binary.

The discriminator is the **number of moves in one basic block**, not the presence of a
move, a constant, or a named local.

---

## 3. Root cause (proven from the MIR)

### 3.1 The evidence

MIR as produced immediately after `nll::insert_automatic_drops` + `elaborate_drops`
(captured with `SHAHIN_DUMP_MIR_BEFORE`, `src/ast_to_mir.rs:7215`). Function `foo`,
**block 0**:

```text
idx  0  StorageLive(0)
idx  1  Assign(0, Constant "A")
idx  2  StorageLive(1)
idx  3  Assign(1, Move(0))        <- move #1: L0 -> L1
idx  4  StorageLive(2)
idx  5  Assign(2, Constant "B")
idx  6  StorageLive(3)
idx  7  Drop(2, id 0)             <- DROP OF A LIVE VALUE (local 2 = L2)
idx  8  Assign(3, Move(2))        <- move #2: L2 -> L3 ; this USES local 2
idx  9  Drop(3, id 1)
...
terminator  Return { value: Some(Constant 0) }
```

`Drop(local 2)` sits **immediately before** the very move that consumes `local 2`. The
move therefore reads a dropped place, and that is exactly what the three checks report
(all at `Location { block: 0, statement: 8 }`, the move). Because the drop stands at a
point where `local 2` is still initialized, `drop_style_at` returns `Init` ->
`DropStyle::Static` (`src/drop_elaboration.rs:197`, `:219`) and the drop is **kept**
rather than pruned as `Dead` (`src/drop_elaboration.rs:792`).

The control `v_a` block 0 is correct - the drop lands after the move:

```text
idx 0 StorageLive(0) | idx 1 Assign(0, "A") | idx 2 StorageLive(1)
idx 3 Assign(1, Move(0))      <- move
idx 4 Drop(1, id 0)           <- correct: after the last use
idx 5 StorageDead(1) | idx 6 StorageDead(0) ...
```

### 3.2 The mechanism

`insert_automatic_drops` (`src/nll.rs:1427`):

1. `analyzer.last_use` is computed **once**, on the **pre-insert** MIR
   (`find_last_uses_from_liveness`, `src/nll.rs:280-298`). Every `last_use.statement`
   is therefore an **original** coordinate.
2. A `pos` map is built at that moment: `pos[b][o]` = "current index of the instruction
   that was originally at index `o` of block `b`" (`src/nll.rs:1436-1440`).
3. The insertion loop walks the locals in order and, for each, inserts one instruction
   into the block that is being mutated:

   ```rust
   let drop_location = Location { block: last_use.block, statement: last_use.statement + 1 };
   ...
   let insert_idx = drop_location.statement.min(block.instructions.len());
   block.instructions.insert(insert_idx, drop_instr);
   ```

   `insert_idx` uses the **original** coordinate **untranslated**. Every earlier insert
   in the same block has shifted all later instructions down by one, so a later insert
   lands **too early** - by exactly the number of prior inserts at or before its anchor.
4. `pos` is already maintained after each insert (`src/nll.rs:1472-1476`) - but it is
   used only for the record re-anchor at the end (`apply_statement_remap`,
   `src/nll.rs:1493-1499`), **never for the insertion index itself**. The mechanism that
   would prevent the bug is right there, unused.

### 3.3 Step-by-step for `v_d`

Pre-insert block 0 has 8 instructions; the moves are at original indices **3** and **7**;
`last_use` = { local 0: 3, local 2: 7 }; locals 1 and 3 have no last use.

1. `local 0` (L0): anchor 3 -> insert `Drop(0)` at 4. **Correct** (first insert, fresh
   coordinates). Everything from index 4 on shifts down by one, so the move at 7 is now
   at 8.
2. `local 1` (L1): no last use -> fallback appends `Drop(1)` at the block tail. An append
   shifts nothing.
3. `local 2` (L2): anchor 7 -> **stale** index 8. Since step 1 moved the move from 7 to
   8, index 8 **is** the move `Assign(3, Move(2))`; `Drop(2)` is inserted on top of it
   and the move is pushed to 9.
4. `elaborate_drops` then prunes `Drop(0)` - `local 0` is moved, so its style is `Dead`
   (`src/drop_elaboration.rs:792`) - **but the shift it caused persists**. The final block
   therefore reads `idx 7 = Drop(2)`, `idx 8 = Assign(3, Move(2))`.

The sharp part: the shift that misplaces the second drop is caused by a drop that is
itself afterwards **deleted**.

=> This is a **coordinate/aliasing bug in the insertion loop**, not a policy, a drop
style, or an init-state bug. It triggers whenever **two or more locals need a mid-block
`Drop` insertion in the same block** (equivalently: two or more moves in one block).

---

## 4. Non-goals (explicitly not this defect)

- Not the closed per-program-point init-state defect (`AO-DROP-SCHEDULE-FIX-01`,
  `compute_point_states`); `drop_style_at` is behaving correctly here **given the wrong
  position** it is asked about.
- No change to `drop_style_at`, `DropStyle`, `collect_init_states`, `mark_field_moved`,
  or Fix A/B drop semantics.
- Not the record <-> location staleness family (`1B`/C2).
- Not the `E40001` code reuse (`diagnostics-quality`).
- Not the "no last use" fallback failing to consult moved-locals
  (`AO-DROP-B1-REMEDIATION-CONTRACT-01` section 1.1 item 2): adjacent, same function,
  **separate** defect; the fallback is left unchanged here.
- Not the spurious duplicate `StorageDead` in the block-0 tail, nor the duplicate `Drop`
  in cleanup block 2 (which ends `Return { value: None }`). Both appear **identically in
  the accepting control `v_a`**, so they do not participate in this false reject. They are
  recorded as an observation in section 7.

---

## 5. Bounded fix (approved and executed)

One function: `nll::insert_automatic_drops`, `src/nll.rs:1449-1477`. Two edits:

1. **Guard on the original width** (replaces the guard at `src/nll.rs:1452-1455`):

   ```rust
   if last_use.statement >= pos[last_use.block].len() { continue; }
   ```

   The existing guard compares against `mir.blocks[..].instructions.len()`, which is the
   **current** length. Once the block has grown, that comparison no longer detects a
   last use that sits in the terminator, and the position would also index `pos` out of
   range.

2. **Translate the anchor into current coordinates before inserting** (replaces
   `src/nll.rs:1468`):

   ```rust
   let insert_idx = (pos[drop_location.block][last_use.statement] + 1)
       .min(mir.blocks[drop_location.block].instructions.len());
   ```

Unchanged: the `pos` maintenance at `src/nll.rs:1470-1476`, the `apply_statement_remap`
call at `src/nll.rs:1493-1499`, and the "no last use" append fallback at
`src/nll.rs:1478-1489` (an append shifts nothing).

**Traced effect on `v_d`:** `Drop(2)` is inserted at the current index of the move + 1
(after it). `drop_style_at(local 2, after-move)` is then `Dead`, `elaborate_drops` prunes
the drop, the move is the last use, and the verdict is `Accept`.

**Safety argument:** the change only moves a `Drop` **later**, to the position it was
always meant to have ("immediately after the last use"). It never inserts an extra drop,
never removes one, and does not touch any drop-style or init-state logic.

---

## 6. Verification plan (required before closure)

1. **Unit test** in `src/nll.rs` `mod tests`: build the `v_d` shape, run
   `insert_automatic_drops`, assert `Drop(L)` is positioned **after** `L`'s last use.
   Add the `v_a` control (drop after the single move). Existing tests in this module
   assert analyzer results, not insertion positions, and the `drop_elaboration` tests
   assert **counts**, not positions - so no existing assertion pins the buggy index.
2. **End-to-end regression test** for `v_d`: verdict `Accept` and **zero** `E40001`.
   Fixture placement must respect the earlier location map (nothing reads
   `tests/ownership/move/`; the C2 test file is `tests/cli_1b_c2_record_sync.rs`).
3. **Full lib suite**: the **same 28** pre-existing failures, no new failure.
4. **C3 in-range checker** (`A:\opencode_tmp\c2_move_inrange.ps1`) before/after:
   `STALE=0`, `OOR=0`, and `OGA-MOVE`/`OGA-UAM` classification unchanged except that
   `v_d` goes `Reject` -> `Accept`.
5. **A/B**: default and `SHAHIN_NO_MIR_OPT=1` must agree.
6. **Negative control**: revert the two edits -> the new tests must fail.

---

## 7. Observation (recorded, out of scope)

The `v_d` dump also shows a duplicated `StorageDead` tail in block 0 and duplicated
`Drop`s in a cleanup block 2 that ends with `Return { value: None }`. The accepting
control `v_a` shows the same duplication, so it is pre-existing and orthogonal to this
false reject. It is noted here only so that a future pass can decide whether the
cleanup-block duplication matters.

---

## 8. Provenance / authorization

Docs-only. No source, test, MIR, gate, or Git change. Implementation requires explicit
owner approval of this scope. Read-only Git only; no commit, no branch operation.

*Owner approved this scope on 2026-10-18; the fix and its tests were then executed and
verified. Evidence: `AO-F-MOVE2-NLL-DROP-INSERTION-CLOSURE-01.md`.*
