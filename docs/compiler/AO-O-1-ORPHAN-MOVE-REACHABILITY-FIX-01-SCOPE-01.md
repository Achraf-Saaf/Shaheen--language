# AO-O-1-ORPHAN-MOVE-REACHABILITY-FIX-01-SCOPE-01

**Package:** O-1 bounded fix scope - move/borrow records orphaned by DCE on an
unreachable anchor falsely Rejecting a valid program.  
**Mode:** BOUNDED CHANGE - PROPOSED. **No code until the owner approves this
scope.**  
**Base:** `df1efa2` (shared tree).  
**Evidence:** `AO-O-1-ORPHAN-MOVE-SCOPE-READONLY-01.md` (read-only audit,
mechanism proven).  
**Status:** PROPOSED - awaiting owner ruling on D-1a / D-1b / D-1c below.

---

## 1. Proven defect (recap)

A valid program with a move in unreachable code after `return` is Rejected with
`OGA-MOVE-FALSE-MOVE`. Mechanism (audit):

1. Lowering creates a non-terminal `MirMoveRecord` anchored in the continuation
   block created for code after `return`.
2. That block is unreachable; DCE removes its instruction and
   `apply_dce_index_shifts` (`src/mir.rs:437-473`) sets the record's
   `statement = ORPHAN_SENTINEL`.
3. `ownership_gate.rs:2175` `served = eff.statement != ORPHAN_SENTINEL && ...`
   is false -> `false_move_count += 1` -> `OGA_MOVE_FALSE_MOVE`.
4. `ownership_gate.rs:2263` `failed = false_move_count > 0` ->
   `ObligationStatus::Failed` -> overall **Reject**.

The record is dead code itself and can never be a false Move. The Reject is a
false Reject.

## 2. Root cause: a parity gap with the drop audit

The **drop** audit already encounters the identical shape and resolves it
correctly, by adjudication:

* `src/mir.rs:1080` `rec.retired = Some(reason);` (set by
  `retire_drops(&removed, DropRetireReason::Unreachable)`).
* `ownership_gate.rs:2773-2784`: a `retired` site is reported as
  `OGA_DROP_RETIRED` and **excluded** from the 1:1 audit - never a gap.
* `ownership_gate.rs:5723` `r2_unreachable_block_removal_is_retired_not_silent`
  pins both controls: a *silently* orphaned site -> `OGA_DROP_RECORD_GAP` +
  `Unavailable`; a site *retired with its unreachable block* -> reported,
  **not** a gap.

The move audit (`ownership_gate.rs:2171-2193`, in `fn evaluate_move` head
`1925`) and the borrow mirror (`ownership_gate.rs:2517-2552`) have **no**
equivalent: every orphan is unconditionally a false Move / false Borrow. O-1 is
therefore not a new semantic decision; it is a **missing parity** with an
already-adjudicated rule.

## 3. Exact change sites (for whichever design is chosen)

* `ownership_gate.rs:2171-2193` - move record served check (`false_move_count`).
* `ownership_gate.rs:2517-2552` - borrow row served check (`false_record_count`,
  `OGA_BORROW_FALSE_RECORD`).
* (No change to Direction A orders, to `false_copy_count`, to
  `unresolved_count`, or to the drop audit.)

Reachability is computable from the shipping MIR: `MirFunction.entry` exists;
helpers already exist (`mir_validator.rs:376 compute_reachable_blocks`,
`verifier.rs:667`, `mir_cfg.rs:91 compute_reachable`). No new machinery is
needed.

## 4. Two candidate designs (owner chooses)

### Design G - gate-time reachability (RECOMMENDED)

In the orphan check only, compute the reachable block set of `func` (DFS from
`func.entry`). For an unserved record:

* anchor block **unreachable** in the shipping MIR -> the record was removed
  *together with* its dead block: report a retirement diagnostic and do **not**
  increment `false_move_count` / `false_record_count`;
* anchor block **reachable** -> unchanged current behaviour (hard false Move /
  false Borrow).

*Surface:* `ownership_gate.rs` only. Smallest possible change that removes the
proven false Reject.
*Soundness:* a record whose anchor block is unreachable can never execute, so it
cannot be a false Move; reachable-anchor orphans (a genuine record-loss defect)
keep failing hard. Nothing else moves.

### Design R - retire-parity plumbed through DCE

Give `MirMoveRecord` (and `BorrowData`) a `retired` field, mark it at DCE time
next to `retire_drops` (`src/mir.rs:1080`), and have the gate exclude retired
records.

*Surface:* `mir.rs`, `mir_optimize.rs`, `ownership_gate.rs` (larger).
*Pro:* exactly mirrors the drop mechanism; retirement is decided where removal
happens.
*Con:* larger surface for the same verdict outcome; adds fields to shipping
records.

**Recommendation: Design G** - equal verdict outcome, materially smaller
surface, touches only the sole verdict authority.

## 5. Explicit decisions requiring an owner ruling

* **D-1a (design).** Design G (recommended) or Design R?
* **D-1b (reporting).** The drop precedent requires retirement to be *reported*,
  never silent (`r2_unreachable_block_removal_is_retired_not_silent`). Options:
  (i) add `OGA_MOVE_RETIRED` / `OGA_BORROW_RETIRED` (additive, mirrors
  `OGA_DROP_RETIRED`) - RECOMMENDED; (ii) silent exemption (rejected: violates
  the adjudicated no-silent-loss invariant); (iii) reuse an existing code
  (rejected: wrong semantics).
* **D-1c (scope width).** Include the borrow mirror in the same bounded change
  (same defect class, near-identical edit), or move records only?

## 6. Non-goals / invariants preserved

* `Accept` / `Reject` / `Unavailable` semantics, the `Unavailable` cap, verdict
  precedence - unchanged.
* Gate obligation and diagnostic formats - unchanged except the additive
  retirement code in D-1b(i).
* Drop semantics, `drop_style_at`, `collect_init_states`, Fix A/B, and the D-1
  guard - untouched.
* Reachable-anchor orphans keep failing hard.
* Foreign files (`ast_to_mir.rs`, `arena_to_mir.rs`, `mir_to_ir.rs`, `main.rs`,
  `semantic/*`, `error_reporter.rs`, `diagnostic.rs`) - untouched.

## 7. Verification plan (on implementation)

1. New unit test in `ownership_gate.rs` mirroring
   `r2_unreachable_block_removal_is_retired_not_silent`: a move record in an
   unreachable block must **not** produce `OGA_MOVE_FALSE_MOVE` (and, per D-1b,
   must be reported as retired); the *same* record in a reachable block must
   still produce it (negative control - the guard must not become a blanket
   exemption).
2. Reproduce the audit's O-1 program (p6): verdict Reject -> Accept (or
   Unavailable only if an unrelated gap remains).
3. `cargo test --lib` must hold the baseline composition (1777 passed / 28
   pre-existing failures / 7 ignored).
4. Corpus A/B (the 104-file set used for D-1): only files whose sole rejection
   was this orphan class may change; record any change.
5. Encoding: ASCII-only, LF, no BOM for new code/comments/tests.

## 8. Files expected to change

* `src/ownership_gate.rs` (orphan checks + new unit test).
* `tests/` - one CLI/integration test pinning the O-1 fix (name TBD).
* `docs/compiler/` - a closure record on completion.

## Notes

* Bounded-change discipline: this document is the scope of record; no code is
  written until the owner rules on D-1a / D-1b / D-1c.
* ASCII only, LF endings.
