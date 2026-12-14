# SH-OWNSEC-ARENA-DROP-FREEZE — Scope and Guarantees

## 1. Baseline

- **Branch:** `milestone/i9.3`
- **HEAD:** `df1efa21163294ed85ada81906b8ae34d5020691`
- **Working tree:** 333 modified/untracked files (pre-existing changes preserved; no Git mutations performed)

## 2. Drop Conflict Check Location

- **File:** `src/borrow_check.rs`
- **Function:** `check_arena_borrow_conflicts()` (line 2525)
- **Drop handling:** Inside `check_arena_instr_conflict3()` (line ~2912) and main loop (line ~2814).
- **Integration:** `src/main.rs` line ~1890, before ownership gate and codegen.
- **Barrier:** CONFLICT → exit(1), UNAVAILABLE → exit(2), PASS → gate + codegen.

## 3. Tri-State Outcomes

| Outcome | Condition | Exit Code | Codegen Reached? |
|---------|-----------|-----------|------------------|
| CONFLICT | Drop conflicts with a live borrow (ref holder in `local_live`) | 1 | No |
| UNAVAILABLE | Liveness undetermined (no ref holder tracked, or loop block) | 2 | No |
| PASS | No conflict detected (borrow dead or no place overlap) | 0 (proceeds) | Yes (if gate Accepts) |

## 4. Liveness Algorithm

### 4.1 Current Implementation

1. **Per-block backward LocalId liveness:**
   - `live_out[block_id]` computed via fixed-point (Step 2, lines ~2542-2580).
   - Propagates through CFG successors via `cfg.successors()`.
   - Converges via iterative fixed-point (max `num_blocks * num_blocks + 10` iterations).

2. **Per-instruction backward scan (in Drop handling):**
   - Starts with `live_out[block_id]` (LocalId set).
   - Scans backward from block end to the Drop instruction.
   - Kills defs, adds uses (standard backward liveness).
   - At Drop instruction, checks if ref holder is in `local_live`.

3. **Ref holder tracking:**
   - `ref_holders: Vec<HashSet<LocalId>>` — one set per borrow.
   - Populated by scanning all blocks for `Assign(place, Rvalue::Borrow(...))`.
   - Extended by tracking copies (`Operand::Copy/Move`) across all blocks.
   - If no holder found → UNAVAILABLE (fail-closed).

4. **Loop handling:**
   - Blocks in loops (back-edge detected via BFS) with borrows created later in the same block → UNAVAILABLE.
   - Conservative: treats all loop-related ambiguity as fail-closed.

### 4.2 What is NOT implemented

- **Per-instruction NLL liveness:** The backward scan is per-block, not per-instruction across blocks. Cross-block liveness is via `live_out` (fixed-point), but the backward scan within a block doesn't account for partial block execution.
- **Per-path liveness:** A single `local_live` set per instruction, not per-execution-path. Branches are handled by union (may-analysis), not by path-sensitive analysis.
- **Ref holder copy tracking across branches:** Copies in one branch may not be tracked in another branch.
- **Holder overwrite semantics:** Overwriting a holder is tracked (new local added), but the old holder's death is not precisely tracked.

### 4.3 Difference from full NLL

| Aspect | Current Implementation | Full NLL |
|--------|----------------------|----------|
| Liveness granularity | Per-block (backward scan within block) | Per-program-point (instruction-level) |
| Cross-block propagation | Fixed-point (may-analysis, union) | Path-sensitive (must-analysis for conflicts) |
| Branch handling | Union at joins (conservative) | Per-path tracking |
| Loop handling | UNAVAILABLE (fail-closed) | Fixed-point with convergence proof |
| Holder tracking | Copy propagation (may miss paths) | Full def-use chains |
| Lifetime semantics | Creation-order + backward liveness (hybrid) | Region-based with subtyping |

## 5. Evidence Summary

### Source Evidence
- `src/borrow_check.rs:2525`: `check_arena_borrow_conflicts()` function.
- `src/borrow_check.rs:2912`: Drop handling in `check_arena_instr_conflict3()`.
- `src/borrow_check.rs:2814-2860`: Main loop with Drop handling and backward scan.
- `src/main.rs:1890-1905`: Integration point (before gate, before codegen).
- `src/polonius.rs:2121`: `borrow_place_conflicts()` (place-overlap rules).

### Test Evidence
| Test | Result | Exit Code | Codegen Reached? |
|------|--------|-----------|------------------|
| arena_projected_borrow_boundary (2 tests) | PASS | 0 | N/A (unit test) |
| arena_nll_partial_drop_coverage (3 tests) | PASS | 0 | N/A (unit test) |
| cli_drop_partial_move_multi_field (5 tests) | PASS | 0 | N/A (unit test) |
| Drop conflict (mutable borrow + Drop) | CONFLICT | 1 | No |
| Drop non-conflict (unused borrow + Drop) | PASS (gate Accept) | 0 | Yes (gate Accepts) |
| Loop back-edge | UNAVAILABLE | 2 | No |

### Source vs Execution Evidence
- **Source evidence:** Function definitions, integration point, place-overlap rules.
- **Execution evidence:** Test results, exit codes, absence of codegen output.
- **Gap:** No independent proof that liveness is sound across all CFG paths.

## 6. Remaining Limitations

### False Positive Risks
1. **Unused borrow considered dead:** A borrow whose ref holder is not in `local_live` is treated as dead. If the liveness analysis is imprecise (e.g., misses a use across a block boundary), a live borrow might be considered dead → false negative (missed conflict).
2. **Per-block backward scan:** The backward scan within a block may not correctly track liveness if the block has complex control flow (e.g., mid-block branches).

### False Negative Risks
1. **Holder not tracked:** If ref holder tracking misses a copy (e.g., copy in a different block), the borrow's liveness might be under-approximated → borrow considered dead when live → missed conflict.
2. **Loop blocks:** Treated as UNAVAILABLE (fail-closed), so no false negatives, but also no positive results.

### Unsupported Cases
1. **Per-instruction NLL:** Not implemented. Liveness is per-block backward scan.
2. **Path-sensitive analysis:** Not implemented. Uses may-analysis (union at joins).
3. **Holder overwrite semantics:** Partially tracked (new local added, old not removed).
4. **Cross-function borrows:** Not applicable (single-function analysis).
5. **Nested projections in Drop:** Place-overlap handles projections, but liveness is per-local.

## 7. Contract

### Guaranteed (within tested scope)
- A Drop that conflicts with a provably live borrow (ref holder in `local_live`) is rejected (CONFLICT, exit 1, no codegen).
- A Drop where liveness cannot be determined (no ref holder, or loop block) is rejected (UNAVAILABLE, exit 2, no codegen).
- A Drop where the borrow is provably dead (ref holder not in `local_live`) is allowed (PASS).
- All existing tests pass (10 tests, exit 0).

### NOT Guaranteed
- Soundness of liveness across all CFG paths (per-block analysis, not per-instruction).
- Correctness of ref holder tracking for all copy/move patterns.
- Absence of false positives (a live borrow might be considered dead).
- Absence of false negatives (a dead borrow might be considered live).
- Production readiness.

## 8. Files Changed

- `src/borrow_check.rs`: ArenaBorrowConflictResult enum + check_arena_borrow_conflicts() + CFG reachability + loop detection + Drop checking with backward liveness.
- `src/main.rs`: Conflict check before gate and codegen (fail-closed).
- `tests/arena_projected_borrow_boundary.rs`: Updated test expectation (Drop now checked).

## 9. Test Commands and Results

```
cargo test --test arena_projected_borrow_boundary  → 2 passed, exit 0
cargo test --test arena_nll_partial_drop_coverage  → 3 passed, exit 0
cargo test --test cli_drop_partial_move_multi_field → 5 passed, exit 0
cargo build                                         → exit 0
```

## 10. Final Classification

**PARTIALLY VERIFIED**

The Arena Drop conflict check is implemented and fail-closed, but liveness analysis is per-block backward scan (not per-instruction NLL). Cross-block propagation uses fixed-point may-analysis. Loop blocks are fail-closed (UNAVAILABLE). Ref holder tracking is basic. No production readiness claimed.
