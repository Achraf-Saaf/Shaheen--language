# SH-OWNSEC-LIVE-BORROW-DROP-02 — MIR-Level Testability Assessment (Read-Only)

## 1. Baseline
- Branch: `milestone/i9.3`, HEAD `df1efa2` (pre-existing modifications preserved; no Git operations; no builds/tests).

## 2. Answers

### Q1: Can a test construct a valid MIR function with a borrow whose holder is used after a candidate automatic-drop point?
- Yes, via the existing e2 harness (`lower_production` in `tests/ao_post_audit_05_d1_type_propagation.rs`), which produces `Vec<MirFunction>` + `SemanticArena` from source. A test could then clone a function and call `nll::insert_automatic_drops` + `nll::validate_nll` on it, as `tests/arena_nll_original_mir_immutability.rs` already does. However, controlling the drop point independently of the borrow's last use is not possible through source alone.

### Q2: Does the MIR model permit representing the relevant drop point without adding syntax or changing production code?
- Yes. `MirFunction` is `Clone`-able and `Instruction::Drop(Place, DropId)` can be pushed at any statement index in any block. A synthetic test (using the e2 harness) could mutate the clone's instruction list to insert a `Drop` before the borrow's last use. But that would be testing the validator against artificially malformed MIR, not a source-reachable program.

### Q3: Can insert_automatic_drops create a drop before the borrow's actual last use, or does the implementation prevent it by construction?
- By construction it cannot: `insert_automatic_drops` (src/nll.rs:1448) computes `last_use` from liveness, and the borrow instruction counts as a use of the base (collect_rvalue_uses for Rvalue::Borrow). Thus the base's last use >= borrow creation, and the drop is inserted after last_use (statement+1). The drop can never precede the borrow's creation, let alone its last use. (PROVEN BY SOURCE.)

### Q4: What exact MIR instruction sequence would distinguish correct behavior from premature drop placement?
- A sequence where `Drop(local_base)` appears at statement S while a borrow of `local_base` is still live (borrow_end > S). The validator's drop-while-borrowed check (`validate_borrows`) would fire E40001. Correct behavior: no such sequence is ever produced by `insert_automatic_drops`.

### Q5: Is that sequence reachable from Shahin source, or only a synthetic MIR-level test?
- Only synthetic MIR-level. The source language has no explicit drop statement that would place a drop before a borrow's last use; automatic drops are always placed after last use by construction. (PROVEN BY SOURCE: insert_automatic_drops.)

### Q6: Does NLL validation reject the invalid sequence for the intended reason, or can gate/backend obscure it?
- If an invalid sequence were present, `validate_nll` → `validate_borrows` would produce an E40001 diagnostic. On the arena path, the adapter collects these into `nll_errors` and exits 1 before the gate/backend. So the result is not obscured. (PROVEN BY SOURCE.)

## 3. Classification
STRUCTURALLY ENFORCED BUT NOT DIRECTLY TESTED

The invariant (a live borrow remains valid through its actual last use, and automatic drops cannot invalidate it prematurely) is enforced by construction of `insert_automatic_drops` + liveness, and verified by code inspection. No executable test directly exercises it, and no source-level test can (the language cannot express the invalid sequence). The existing tests (cli_1b_f_move2_drop_insertion, arena_nll_borrow_conflict) cover adjacent concerns (drop coordinates, borrow conflicts) but not this specific invariant.
