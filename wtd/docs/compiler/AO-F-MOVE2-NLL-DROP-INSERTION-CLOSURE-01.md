# AO-F-MOVE2 - NLL drop-insertion coordinate fix - Closure - 01

*Stage:* ownership false-reject family (`F-MOVE2`: "two moves in one block").
*Classification:* CLOSURE (executed). Source + test changes are limited to the approved
scope.
*Status:* **DONE** (2026-10-18).
*Scope:* `AO-F-MOVE2-NLL-DROP-INSERTION-SCOPE-01.md` (owner-approved 2026-10-18).

---

## 1. What changed

Exactly the bounded fix the scope proposed, plus its tests.

1. `src/nll.rs`, `insert_automatic_drops` - **the terminator guard now compares against
   the ORIGINAL block width** (`pos[last_use.block].len()`), so a last use that sits in
   the terminator is still skipped once the block has grown.
2. `src/nll.rs`, `insert_automatic_drops` - **the insertion index is now translated into
   current coordinates** through the `pos` map that the function already maintains
   (`pos[block][last_use.statement] + 1`) instead of using the stale pre-insert
   coordinate `last_use.statement + 1` directly.
3. `src/nll.rs` `mod tests` - new regression
   `f_move2_drop_of_second_move_is_not_scheduled_before_it`, plus the helper
   `instr_uses_local`.
4. `tests/cli_1b_f_move2_drop_insertion.rs` - new end-to-end test file (3 tests).

Unchanged: the `pos` maintenance, `apply_statement_remap`, and the "no last use" append
fallback.

## 2. Why (summary)

`last_use` is computed once on the **pre-insert** MIR, so its coordinates are original
coordinates, but the insertion loop mutates the same block. With two mid-block insertions
the first insert shifted the block and the second drop landed one slot early - on top of
the very instruction that was its last use (the consuming `Move`). `drop_style_at` then
saw the local as still initialised, kept the drop, and the following move was reported as
a use-after-drop, aborting before the gate. Full derivation: scope document section 3.

## 3. Evidence

### 3.1 Unit regression (and its negative control)

```
cargo test --lib f_move2_
```

* With the fix: `test nll::tests::f_move2_drop_of_second_move_is_not_scheduled_before_it ... ok`.
* **Negative control** (the insertion line temporarily restored to the old form): the same
  test FAILS with
  `F-MOVE2: Drop(local 2) at index 6 is scheduled BEFORE a later use`.
  The test therefore discriminates; it is not vacuous.

### 3.2 End-to-end CLI

```
cargo test --test cli_1b_f_move2_drop_insertion
```

`3 passed`:
`f_move2_two_moves_in_one_block_accepts`,
`f_move2_ab_lever_does_not_change_verdict`,
`f_move2_one_move_control_accepts`.

The embedded sources were checked byte-identical to the probes
(`v_d_two_moves.sha` 100 chars, `v_a_one_move.sha` 66 chars).

### 3.3 Verdict before / after

`A:\opencode_tmp\shahin_t2\debug\shahin.exe --dump-gate-report`:

| probe | before | after |
|---|---|---|
| `v_d` (two moves) | `Reject` - `[errorE40001]` use-after-drop of `local_2` at `Location { block: 0, statement: 8 }`, no `[GATE-REPORT]` | **`Accept`**, `false_move=0`, `uam_checked=2`, no error |
| `v_a` (one move) | `Accept`, `uam_checked=1` | `Accept`, `uam_checked=1` (unchanged) |
| `v_b` (move + const) | `Accept`, `uam_checked=1` | `Accept`, `uam_checked=1` (unchanged) |
| `v_c` (const + move) | `Accept`, `uam_checked=1` | `Accept`, `uam_checked=1` (unchanged) |

### 3.4 Non-regression

* `cargo test --lib` = **1776 passed / 28 failed / 7 ignored**. The 28 are the
  pre-existing set (25 `ownership_gate::tests::*` + 2 `lexer_audit::*` +
  `arena_to_mir::tests::test_i8_3_trait_bound_accepts_valid_impl`); no new failure, and no
  `nll::` test fails.
* C3 in-range corpus checker (`A:\opencode_tmp\c2_move_inrange.ps1`):
  `MOVE-INRANGE files_with_move_records=5 checks=6 (nonterminal=4 terminal=2) STALE=0 OOR=0`
  - identical to the C2 closure baseline, so the record <-> location coupling is intact.
* A/B: the `SHAHIN_NO_MIR_OPT` lever does not change `v_d`'s verdict or `[GATE-STATS]`
  (pinned by `f_move2_ab_lever_does_not_change_verdict`).

## 4. Files touched

* `wtd/src/nll.rs` - 2 edits in `insert_automatic_drops`, 1 new unit test + helper.
* `wtd/tests/cli_1b_f_move2_drop_insertion.rs` - new (3 tests).
* `wtd/docs/compiler/AO-F-MOVE2-NLL-DROP-INSERTION-SCOPE-01.md` - status updated.
* `wtd/docs/compiler/AO-F-MOVE2-NLL-DROP-INSERTION-CLOSURE-01.md` - this record (new).
* `wtd/docs/compiler/AO-OWNERSHIP-PROGRAM-01-STATE-AND-PLAN.md` - F-MOVE2 row updated.

## 5. Not changed (explicit)

`drop_style_at`, `DropStyle`, `collect_init_states`, `mark_field_moved`, the drop
semantics of Fix A/B, the gate's obligation/diagnostic surfaces, verdict precedence, and
the `Unavailable` cap are all untouched. The fix only moves a `Drop` to the position it
was always meant to have ("immediately after the last use"); it never adds or removes a
drop.

## 6. Environment caveat

The build used `CARGO_TARGET_DIR=A:\opencode_tmp\shahin_t2` with
`SHAHIN_LLVM_PREFIX=C:\llvm\dummy_llvm`. The working tree also contains a concurrent
diagnostics workstream (`AO-E30003-DIAGNOSTIC-*`); the binary used here includes those
edits. That workstream can change the diagnostic *code* reported for this shape, but not
the verdict defect, which lived in `src/nll.rs`.

## 7. Provenance

No `git add/commit/reset/clean/stash`; `HEAD` remains `df1efa2` on `milestone/i9.3`.
