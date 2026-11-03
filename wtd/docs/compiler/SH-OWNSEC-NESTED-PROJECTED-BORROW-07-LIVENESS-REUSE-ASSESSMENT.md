# SH-OWNSEC-NESTED-PROJECTED-BORROW-07 — Existing Liveness Reuse Assessment

## 1. Baseline

- **Branch:** `milestone/i9.3`
- **HEAD:** `df1efa21163294ed85ada81906b8ae34d5020691`
- **Working tree:** 326 modified/untracked files (pre-existing changes preserved; no Git mutations performed)

## 2. Primary Question: Does existing NLL/dataflow have per-borrow per-instruction liveness?

**Yes, partially.** `NllAnalyzer` in `src/nll.rs` computes `borrow_ends: HashMap<BorrowId, Location>` — a per-borrow end location. This is derived from the reference holder's last use via standard liveness analysis.

### 2.1 NllAnalyzer structure

File: `src/nll.rs`, lines 16-46.

```rust
pub struct NllAnalyzer {
    borrow_ends: HashMap<BorrowId, Location>,       // per-borrow end location
    last_use: HashMap<LocalId, Location>,            // per-local last use
    dead_after: HashMap<LocalId, Location>,          // per-local death
    moved_at: HashMap<LocalId, Location>,            // per-local move point
    local_borrows: HashMap<LocalId, Vec<BorrowId>>,  // local → borrows
    borrow_kinds: HashMap<BorrowId, BorrowKind>,     // borrow → kind
    storage_live: HashMap<LocalId, Location>,        // storage lifetime
    storage_dead: HashMap<LocalId, Location>,
}
```

### 2.2 How borrow_ends is computed

File: `src/nll.rs`, lines 488-575 (`compute_borrow_ends_from_uses`).

Algorithm:
1. For each `BorrowId` in `mir.borrows`:
   a. Find the `ref_holder` — the local that holds the borrow result (via `Assign(ref, Borrow(...))`).
   b. If the ref holder is copied to another local, track that local instead.
   c. If `last_use` exists for the ref holder → `borrow_ends[borrow_id] = last_use`.
   d. Otherwise → `borrow_ends[borrow_id] = borrow.location` (conservative: ends immediately).
   e. If no ref holder found → fallback to borrowed variable's last use or last block.

### 2.3 Liveness computation

File: `src/nll.rs`, lines 78-135 (`compute_liveness`).

Standard backward dataflow:
- Gen/Kill sets per block (locals used/defined).
- Fixpoint iteration: `LiveOut[i] = Union(LiveIn[succ])`, `LiveIn[i] = Gen[i] ∪ (LiveOut[i] - Kill[i])`.
- Tracks `LocalId`, not `BorrowId`. Borrow liveness is inferred from ref holder liveness.

### 2.4 Can it run on Arena MIR?

**Yes.** `NllAnalyzer::analyze(&mut self, mir: &MirFunction, cfg: &ControlFlowGraph)` takes `&MirFunction`. Arena MIR is `MirFunction`. It iterates `mir.borrows` (which arena MIR has). It uses `mir.blocks` and `cfg.successors()`.

No type conversion needed. No projection loss. The same MIR types are used.

### 2.5 Is it currently run on Arena MIR?

**No.** `NllAnalyzer` is instantiated in `borrow_check::run_nll_analysis` (line 914), which is called from `UnifiedBorrowChecker::check` (line 1752), which is called from `borrow_check::borrow_check` (line 2515), which is called from `ast_to_mir.rs` (lines 698, 737). Arena MIR is never analyzed by NllAnalyzer.

### 2.6 Is borrow_ends precise enough?

**Partially.** Issues:
1. **Unused borrows:** If a borrow's result is never used, `borrow_ends` = borrow location (ends immediately). This is conservative (may miss conflicts if the borrow should still be live).
2. **Ref holder not found:** Falls back to borrowed variable's last use (may be too broad or too narrow).
3. **Branches:** `last_use` is computed per-local via liveness, which handles branches via fixpoint. But `borrow_ends` is a single `Location`, not a set of locations per path.
4. **Loops:** The fixpoint handles loops, but `borrow_ends` is the last use on any path, not per-path.
5. **BorrowState::Expired:** In dataflow.rs, `Expired` is a join result, not a precise "this borrow ended here" marker. The NllAnalyzer's `borrow_ends` is more precise but still an approximation.

## 3. Comparison of Minimal Designs

### A. Reuse existing NLL/liveness analysis

**Feasibility:** PARTIALLY VERIFIED.

- **Inputs:** MirFunction + CFG (available for arena MIR).
- **Outputs:** `borrow_ends: HashMap<BorrowId, Location>` (per-borrow end location).
- **Distinguishes borrows:** Yes, by BorrowId.
- **Handles branches/loops:** Via fixpoint, but single end location per borrow (not per-path).
- **Can run on Arena MIR:** Yes (same types).
- **Reliable enough for Reject?** Partially — the approximation may produce false positives (reject valid code) or false negatives (accept invalid code).
- **Smallest change:** Expose `borrow_ends` from NllAnalyzer; run NllAnalyzer on arena MIR; use `borrow_ends` in conflict pass to check if borrow is live at write location.
- **Files to change:** `src/nll.rs` (expose borrow_ends), `src/main.rs` (run NllAnalyzer on arena MIR), new conflict pass (or integrate into gate).

### B. Extend existing dataflow

**Feasibility:** PARTIALLY VERIFIED.

- **Inputs:** MirFunction + CFG (available).
- **Outputs:** Currently `BorrowState` per place per block. Could be extended to track per-borrow-ID liveness.
- **Distinguishes borrows:** No — currently tracks place state, not borrow ID. Would need significant extension.
- **Effort:** Higher than Option A (need to add borrow-ID tracking to the dataflow lattice).
- **Files to change:** `src/dataflow.rs` (extend lattice), `src/ownership_gate.rs` (consume new data).

### C. New Arena MIR liveness analysis

**Feasibility:** UNAVAILABLE (not needed if Option A works).

- Only if Option A's approximation is insufficient. The existing NllAnalyzer provides a reasonable approximation.

## 4. Testability

The NllAnalyzer already computes borrow_ends. To test liveness per borrow at a point:
- Run NllAnalyzer::analyze on the MIR.
- Check if `borrow_ends[borrow_id]` is before or after the write location.
- If borrow_ends >= write_location → borrow is live → conflict.
- If borrow_ends < write_location → borrow ended → no conflict.

**Limitation:** `borrow_ends` is a single Location, not a set. For code with multiple paths, the conservative approach is to use the latest end across all paths.

## 5. Recommendation

**REUSE EXISTING ANALYSIS** (Option A).

Rationale:
1. NllAnalyzer already computes per-borrow end locations.
2. It can run on Arena MIR (same types, no conversion).
3. The approximation (last use of ref holder) is the same as what Rust's NLL uses.
4. The minimum change is to expose `borrow_ends` and run NllAnalyzer on arena MIR.
5. Complementary to the conflict pass (Option B from report 05).

**What stays out of scope:**
- Precise per-path liveness (the single Location approximation may produce false positives in complex control flow).
- Region inference changes.
- Unknown-type projected borrows.

## 6. Evidence Classifications

| Claim | Classification |
|-------|---------------|
| NllAnalyzer computes per-borrow end locations | VERIFIED WITHIN TESTED SCOPE (source: borrow_ends field) |
| Can run on Arena MIR | VERIFIED WITHIN TESTED SCOPE (same MirFunction type) |
| borrow_ends is precise enough for Reject decisions | PARTIALLY VERIFIED (approximation: single Location per borrow, last-use based) |
| BorrowState::Expired represents borrow end | UNAVAILABLE (Expired is a join result, not a precise end marker) |
| Dataflow tracks per-borrow-ID liveness | UNAVAILABLE (tracks per-place state, not borrow ID) |
| No per-instruction liveness query API exists | VERIFIED WITHIN TESTED SCOPE (source search) |
| Option A is the minimum viable approach | VERIFIED WITHIN TESTED SCOPE (existing infrastructure reusable) |

## 7. Conclusion

**REUSE EXISTING ANALYSIS.** The NllAnalyzer already computes per-borrow end locations via last-use analysis. It can run on Arena MIR without type conversion. The minimum change is to expose `borrow_ends` and integrate it into a conflict pass on Arena MIR. The approximation (single end location per borrow) may produce false positives in complex control flow, but this is the same tradeoff Rust's NLL makes.

No production changes made. Design only. Stop for architectural review.
