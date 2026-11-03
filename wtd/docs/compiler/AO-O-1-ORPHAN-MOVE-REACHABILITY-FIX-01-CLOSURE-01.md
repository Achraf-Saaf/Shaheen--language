# AO-O-1-ORPHAN-MOVE-REACHABILITY-FIX-01 -- CLOSURE

Status: CLOSED (implemented, tested, verified).

Owner authorization:

* Design **G** (gate-time reachability in `src/ownership_gate.rs` only), the
  bounded scope of `AO-O-1-ORPHAN-MOVE-REACHABILITY-FIX-01-SCOPE-01.md`.
* Extended by the owner's ruling **(ii)**: an anchor block that is ABSENT from
  the shipping MIR is a PROVABLE dead-code removal when the record itself
  carries DCE's explicit removal mark (`ORPHAN_SENTINEL`).
* Audit that raised the defect: `AO-O-1-ORPHAN-MOVE-SCOPE-READONLY-01.md`.

Line numbers below are as of this closure record.

---------------------------------------------------------------------------

## 1. What the defect was

A valid program with a `move` (or a borrow) in code after `return` was Rejected
with a hard false Move:

1. Lowering creates a non-terminal `MirMoveRecord` (or `BorrowData`) anchored in
   the continuation block produced for the unreachable code.
2. DCE removes the block. `apply_dce_index_shifts` (`src/mir.rs:437-473`) marks
   the record's statement `ORPHAN_SENTINEL = usize::MAX`; when the block itself
   is gone the record is left at that mark with no block to resolve against.
3. The gate's served-check is false -> `false_move_count += 1` ->
   `OGA_MOVE_FALSE_MOVE` -> `OGA-MOVE Failed` -> overall **Reject**.

The record is dead code itself and can never be a false Move. The Reject is a
false Reject. The drop audit had already adjudicated the identical shape
(`OGA_DROP_RETIRED`, `retire_drops`, `DropRetireReason::Unreachable`); the move
and borrow audits had no equivalent. O-1 is a missing parity, not a new
semantic decision.

## 2. The fix (Design G + ruling (ii))

Single file: `src/ownership_gate.rs`.

### 2.1 New additive reporting codes

* `OGA_MOVE_RETIRED` (`:151`) -- mirror of `OGA_DROP_RETIRED`.
* `OGA_BORROW_RETIRED` (`:174`).

Both are REPORT records, not findings. A silent exemption was rejected: it would
violate the adjudicated no-silent-loss invariant. Each retirement is printed as
`[GATE-DIAG]`; the diagnostic is present on programs the gate ACCEPTS, exactly
like `OGA-DROP-RETIRED`.

### 2.2 Classifier

* `enum AnchorReach` (`:815`): `Reachable`, `Unreachable`, `DceRemoved`,
  `Unknown`.
* `reachable_blocks_from_entry(func)` (`:834`): DFS from `MirFunction.entry`
  through `mir_cfg::terminator_targets`. Reachability is computed from the
  shipping MIR, not assumed.
* `anchor_reachability(func, reachable, block, dce_removed)` (`:857`):

```rust
if !func.blocks.iter().any(|bb| bb.id == block) {
    if dce_removed { AnchorReach::DceRemoved } else { AnchorReach::Unknown }
} else if reachable.contains(&block) {
    AnchorReach::Reachable
} else {
    AnchorReach::Unreachable
}
```

`dce_removed` is `record.location.statement == ORPHAN_SENTINEL`, i.e. the
record itself carries DCE's removal mark. An absent block WITHOUT that mark
stays `Unknown` -- the state is unprovable and is reported as an evidence gap,
never as a fabricated verdict. This is the owner's precondition, encoded.

### 2.3 Classification matrix (the complete contract)

| anchor block | record mark | classification | effect on the audit |
|---|---|---|---|
| present, reachable from entry | any | `Reachable` | UNCHANGED hard false Move / false Record (still Reject) |
| present, unreachable | any | `Unreachable` (form a) | `OGA_*_RETIRED`, reported, excluded from counts |
| absent | `ORPHAN_SENTINEL` | `DceRemoved` (form b) | `OGA_*_RETIRED`, reported, excluded from counts |
| absent | not marked | `Unknown` | `OGA_*_UNRESOLVED` + `unresolved_count += 1` -> Unavailable |

### 2.4 Call sites

* Move orphan arm, `fn evaluate_move`: match head `:2265`; arms
  `Unreachable :2271`, `Reachable :2284`, `DceRemoved :2297`, `Unknown :2311`.
* Borrow mirror: match head `:2686`; arms `Unreachable :2692`,
  `Reachable :2703`, `DceRemoved :2716`, `Unknown :2727`.

The `Reachable` arms are byte-unchanged from before the fix: they are the
negative control that keeps genuine record loss failing hard.

## 3. Why the classification is sound

Form (a): a record anchored in a block that cannot be reached from
`MirFunction.entry` can never execute, so it cannot be a false Move/Record.

Form (b): the record carries DCE's own removal mark AND its block is gone. DCE
sets that mark only when it removes the serving instruction, and block removal
only removes blocks DCE proved dead. The record therefore cannot execute. The
two forms are two views of one removal on the real pipeline: the same record is
`Unreachable` in the pre-optimize MIR (block still present) and `DceRemoved` in
the shipping MIR (block gone, mark set).

Neither form weakens the `Unavailable` contract: an absent, unmarked anchor is
still an evidence gap. Nothing was exempted silently; reachable-anchor orphans
still fail hard.

## 4. What was deliberately NOT changed

* `Accept` / `Reject` / `Unavailable` semantics, the `Unavailable` cap, and
  verdict precedence.
* Gate obligation and diagnostic formats (only additive RETIRED records).
* `false_copy_count`, `unresolved_count` initialisation, Direction A ordering.
* The drop audit, `retire_drops`, `DropRetireReason`, `drop_style_at`.
* `src/mir.rs` and `src/mir_optimize.rs` (no new record field: Design R,
  retire-parity plumbing, was not chosen).
* Foreign files (`ast_to_mir.rs`, `arena_to_mir.rs`, `mir_to_ir.rs`, `main.rs`,
  `semantic/*`, `error_reporter.rs`, `diagnostic.rs`).
* No Git operation of any kind. All work is uncommitted.

## 5. Verification

### 5.1 Unit tests (8, the full matrix, both families)

`src/ownership_gate.rs` test module:

| test | pins |
|---|---|
| `o1_move_record_in_unreachable_block_is_retired_not_false_move` (:5918) | form (a), move |
| `o1_move_record_in_reachable_block_is_still_hard_false_move` (:5961) | negative control |
| `o1_move_record_with_absent_anchor_is_evidence_gap_not_retired` (:5992) | absent + unmarked -> Unavailable |
| `o1_borrow_row_in_unreachable_block_is_retired_not_false_record` (:6031) | form (a), borrow |
| `o1_borrow_row_in_reachable_block_is_still_hard_false_record` (:6066) | negative control |
| `o1_borrow_row_with_absent_anchor_is_evidence_gap_not_retired` (:6092) | absent + unmarked -> Unavailable |
| `o1_move_record_with_dce_removed_anchor_is_retired` (:6126) | form (b), move |
| `o1_borrow_row_with_dce_removed_anchor_is_retired` (:6167) | form (b), borrow |

Each retirement test asserts BOTH that the counter stays 0 AND that the RETIRED
diagnostic was emitted (no silent path), and that the obligation is `Satisfied`.

```text
cargo test --lib o1_
test result: ok. 8 passed; 0 failed; 0 ignored
```

### 5.2 Full library suite (no regression)

```text
cargo test --lib
test result: ok. 1813 passed; 0 failed; 7 ignored
```

1813 = the 1811 pre-O-1 composition plus the 2 form-(b) tests.

### 5.3 O-1 reproduction program (p6), end to end

`A:\opencode_tmp\mc\probe\p6_early_return_then_dead_move.sha`:

```text
gloss (source is Arabic, lowers to `w_foo`): function foo() -> number { var s = "a"  return 1  var p = s  return 0 }
```

| build | verdict | `OGA-MOVE` | diag | `move_false_move` |
|---|---|---|---|---|
| pre-O-1 (`ab_A_pre_o1.exe`) | Reject | Failed | `OGA-MOVE-FALSE-MOVE` | 1 |
| with O-1 (`ab_B_o1.exe`) | **Accept** | Satisfied | `OGA-MOVE-RETIRED` | **0** |

With O-1 all seven obligations are `Satisfied` and the emitted line is:

```text
[GATE-DIAG] [OGA-MOVE-RETIRED] move record (block 1 stmt 18446744073709551615
place Local { local: 0, projection: [] }) was DCE-removed with its dead block -
retired, excluded from the false-Move audit (O-1)
```

`SHAHIN_NO_MIR_OPT=1` gives the identical verdict and the identical diagnostic:
the fix is stable under the A/B lever built for the drop family.

### 5.4 CFG evidence (both proof forms on the same record)

Pre-optimize MIR (`SHAHIN_DUMP_MIR_BEFORE`), function `w_foo`, `entry: 0`:

* block 0 (entry): `StorageLive(0)`, `Assign(l0 <- "a")`, `Drop(l0)`,
  `StorageDead(0)`, **`Return`**;
* block 1: `StorageLive(1)`, **`Assign(l1 <- Move(l0))`** (the move record is
  anchored here at statement 1), drops, `StorageDead x4`, `Return`;
* block 2: `Goto(3)`;
* block 3: drops, `Return`.

Block 0 ends in `Return`, so there is NO edge from the entry to blocks 1/2/3:
the anchor is unreachable (form a). In the shipping (post-DCE) MIR block 1 is
absent entirely and the record carries `stmt = 18446744073709551615 =
ORPHAN_SENTINEL` (form b). Both views classify RETIRED.

### 5.5 Corpus A/B (two binaries differing ONLY by O-1)

Both binaries were built from the same source tree; the only difference is
`src/ownership_gate.rs` (current tree + the byte-exact pre-O-1 backup of the
gate). 442 `.sha` fixtures were run with `--dump-gate-report` (all of
`tests/`, `examples/`, `compiler/`, `src/stdlib`, `fuzz/`, plus the audit probe
set at `A:\opencode_tmp\mc\probe`); the comparison keys are verdict, obligation
statuses, diagnostic-code multiset, and the full `[GATE-STATS]` line.

```text
fixtures: 442 (265 reach the gate)
verdict A (pre-O-1): Accept 258 / Reject 7
verdict B (O-1):     Accept 259 / Reject 6
CHANGED: exactly 1
  p6_early_return_then_dead_move.sha  Reject -> Accept
  diag OGA-MOVE-FALSE-MOVE -> OGA-MOVE-RETIRED
  stats differ only in move_false_move 1 -> 0
```

No other fixture changed in any field: no new Reject, no new Unavailable, no
count changed anywhere else.

The 6 fixtures that still Reject Reject IDENTICALLY in both builds; they are
pre-existing, distinct defects that this scope does not touch:

| fixture | failing obligation | diagnostic |
|---|---|---|
| `compiler/combined.sha` | DBLFREE (+ others) | `OGA-DBLFREE-R2/R3` |
| `compiler/lexer_state.sha` | PROV, BORROW, NLL, DROP | `OGA-07`, `OGA-BORROW-FALSE-RECORD`, `OGA-DROP-MISSING-DROP` |
| `compiler/token_stream.sha` | DBLFREE | `OGA-DBLFREE-R3` (4) |
| `examples/e01b_string_concat.sha` | DROP | `OGA-DROP-MISSING-DROP` |
| `tests/basics/test_minimal_kaf.sha` | DROP | `OGA-DROP-MISSING-DROP` |
| `tests/reproducers/array_recursion.sha` | DROP | `OGA-DROP-MISSING-DROP` |

Items 4-6 share one mechanism (a drop-owning local whose drop is absent) and are
recorded here as a NEW, unadjudicated family -- see section 7.

### 5.6 Encoding integrity

`src/ownership_gate.rs` stayed CRLF-only with an unchanged non-ASCII character
count (2260, identical to the pre-O-1 backup); all inserted code and comments
are ASCII-only. No BOM.

## 6. Outcome

* Defect O-1 (orphan move/borrow record anchored in unreachable or DCE-removed
  code): **FIXED**.
* The false Reject of a valid program is gone; the retirement is reported, not
  silent.
* Exactly one corpus fixture changed, and the change is a false Reject removed.

## 7. Residual, explicitly out of this scope

1. Absent anchor WITHOUT a DCE mark stays `Unavailable` with an evidence gap.
   This is the owner's precondition working as intended, not a defect.
2. An orphan in a *reachable* block stays a hard false Move/Record. No such case
   is currently known.
3. A record whose statement was removed by DCE while its block SURVIVES still
   classifies as `Reachable`. Not changed (outside the authorized width).
4. The `OGA-DROP-MISSING-DROP` Rejects of section 5.5 items 4-6 need their own
   read-only audit and a bounded scope before any code.
