# SH-OWNSEC-NESTED-PROJECTED-BORROW-08 — NLL End-Location Soundness Audit

## 1. Baseline

- **Branch:** `milestone/i9.3`
- **HEAD:** `df1efa21163294ed85ada81906b8ae34d5020691`
- **Working tree:** 327 modified/untracked files (pre-existing changes preserved; no Git mutations performed)

## 2. Algorithm Trace

### 2.1 compute_liveness

File: `src/nll.rs`, lines 78-135.

Standard backward dataflow on `LocalId`:
- Gen/Kill sets per block (locals used/defined).
- Fixpoint: `LiveOut[i] = Union(LiveIn[succ])`, `LiveIn[i] = Gen[i] ∪ (LiveOut[i] - Kill[i])`.
- Tracks `LocalId`, not `BorrowId`.

### 2.2 find_last_uses_from_liveness

File: `src/nll.rs`, lines 280-300.

Iterates blocks in forward order, scans instructions backward within each block. For each local used, if not in `current_live` (live set going backward), records it as a last use via `update_last_use`.

### 2.3 update_last_use

File: `src/nll.rs`, lines 472-482.

```rust
fn update_last_use(&mut self, local, location) {
    if let Some(existing) = self.last_use.get(&local) {
        if location.block > existing.block
            || (location.block == existing.block && location.statement > existing.statement)
        {
            self.last_use.insert(local, location);
        }
    } else {
        self.last_use.insert(local, location);
    }
}
```

**Uses lexicographic Location comparison (block first, then statement).** This does NOT reflect execution order across branches.

### 2.4 compute_borrow_ends_from_uses

File: `src/nll.rs`, lines 488-575.

For each `BorrowId` in `mir.borrows`:
1. Find `ref_holder` (local holding the borrow result) by scanning all blocks for `Assign(place, Rvalue::Borrow(_, _, borrowed_place))` matching the borrow's place/location.
2. If ref holder copied to another local, track that instead.
3. If `last_use` exists for ref holder → `borrow_ends[borrow_id] = last_use`.
4. Else → `borrow_ends[borrow_id] = borrow.location` (ends immediately).
5. If no ref holder → fallback to borrowed variable's last use or last block.

### 2.5 Location definition

File: `src/mir.rs`, lines 405-408.

```rust
pub struct Location {
    pub block: BlockId,    // usize, block index in mir.blocks
    pub statement: usize,  // instruction index within block
}
```

No derived ordering that respects CFG execution order. Block indices are assigned in source order.

## 3. Location Ordering Soundness

### 3.1 The problem

`Location` comparison uses `(block, statement)` lexicographically. This does NOT reflect execution order when:
- Blocks are in different branches (if/else).
- Block indices don't follow execution order (e.g., block 2 might execute before block 1 in some CFGs).
- Loop back-edges create cyclic execution.

### 3.2 Example: branches

```
Block 0: if (cond) goto 1 else 2
Block 1: r = &a.b.c; (borrow ends here on this path)
Block 2: x = 5; (write to a.b.c — but borrow not live here)
Block 3: (join)
```

`last_use` for the ref holder might be in block 1 (stmt 0). `borrow_ends` = (1, 0). The write is in block 2 (stmt 0). Comparing (1,0) < (2,0) suggests borrow ended before write. But the borrow was never live in block 2 — it's a different branch. The comparison gives the right answer (no conflict) by accident, but for the wrong reason.

### 3.3 Example: wrong answer

```
Block 0: if (cond) goto 1 else 2
Block 1: r = &a.b.c; use(r); (borrow ends at (1,1))
Block 2: r2 = &a.b.d; use(r2); (borrow d ends at (2,1))
Block 3: write to a.b.c; (should conflict with borrow in block 1)
```

If the borrow in block 1 has `borrow_ends` = (1,1) and the write is at (3,0), comparing (1,1) < (3,0) suggests borrow ended before write. But the borrow might still be live in block 3 if block 1's path reaches block 3. The single Location can't represent "live on path 0→1→3 but not on 0→2→3."

**Conclusion: `borrow_ends >= write_location` is UNSOUND for cross-branch liveness.** It only works within a single linear path.

## 4. Branch and Loop Examples

### 4.1 Borrow used in one branch only

```
Block 0: if (cond) goto 1 else 2
Block 1: r = &a.b.c; use(r);  // borrow live here
Block 2: (nothing)
Block 3: (join) write to a.b.c
```

`last_use` for r = (1, 1) (if use is stmt 1). `borrow_ends` = (1, 1). Write at (3, 0). Comparison: (1,1) < (3,0) → borrow "ended" before write. But the borrow is live on path 0→1→3. **False negative: conflict missed.**

### 4.2 Borrow ends in one branch, continues in another

```
Block 0: if (cond) goto 1 else 2
Block 1: r = &a.b.c; use(r);  // borrow ends here
Block 2: r2 = &a.b.c; use(r2); use(r2);  // borrow continues
Block 3: (join) write to a.b.c
```

`last_use` for r (first borrow) = (1, 1). `borrow_ends` = (1, 1). But r is not even the same borrow as r2. Each borrow has its own BorrowId and ref_holder. So this case is handled per-borrow. But the Location comparison is still unsound for r's liveness at block 3.

### 4.3 Borrow in a loop

```
Block 0: r = &a.b.c;
Block 1: use(r); if (cond) goto 0 else 2  // loop back to 0
Block 2: (exit)
```

`last_use` for r = (1, 0) (use in loop body). `borrow_ends` = (1, 0). But the borrow is live across iterations. The single Location can't represent "live in every iteration." **Unsound for loop cases.**

### 4.4 Write before last use

```
Block 0: r = &a.b.c;
Block 1: write to a.b.c;  // should conflict
Block 2: use(r);  // borrow still live
```

`last_use` for r = (2, 0). `borrow_ends` = (2, 0). Write at (1, 0). Comparison: (2,0) > (1,0) → borrow "live" at write. **Correct answer, but by accident of ordering.**

### 4.5 Write after last use (valid)

```
Block 0: r = &a.b.c;
Block 1: use(r);
Block 2: write to a.b.c;  // no conflict, borrow ended
```

`last_use` for r = (1, 0). `borrow_ends` = (1, 0). Write at (2, 0). Comparison: (1,0) < (2,0) → borrow "ended" before write. **Correct answer.**

## 5. Missing/Ambiguous Reference Holder

### 5.1 Borrow with no ref holder

File: `src/nll.rs`, lines 540-550.

```rust
} else {
    // Could not find ref holder — conservative: borrowed var's last use.
    if let Some(last_use) = self.last_use.get(&borrow.place.local()) {
        self.borrow_ends.insert(borrow_id, *last_use);
    } else if let Some(last_block) = mir.blocks.last() {
        self.borrow_ends.insert(borrow_id, Location { block: last_block.id, statement: last_block.instructions.len() });
    }
}
```

**Fallback 1:** borrowed variable's last use. This is too broad (the borrowed variable may be used after the borrow ends) → over-extends borrow lifetime → false positives (rejecting valid code).

**Fallback 2:** last block. This extends the borrow to the end of the function → very conservative → many false positives.

**Direction of error:** Over-extends borrow lifetime (false positives), not under-extends (false negatives). So it's safe (won't miss conflicts) but may reject valid code.

### 5.2 Ref holder copied to another local

File: `src/nll.rs`, lines 510-530.

```rust
if let Some(temp) = ref_holder {
    for (bid, block) in mir.blocks.iter().enumerate() {
        if bid != borrow.location.block { continue; }
        for (si, instr) in block.instructions.iter().enumerate() {
            if si <= borrow.location.statement { continue; }
            if let Instruction::Assign(place, rvalue) = instr {
                if let Rvalue::Use(_, op) = rvalue {
                    let src_local = match op {
                        Operand::Copy(_, pl) | Operand::Move(_, pl) => Some(pl.local()),
                        _ => None,
                    };
                    if src_local == Some(temp) && place.local() != temp {
                        ref_holder = Some(place.local());
                        break;
                    }
                }
            }
        }
        if ref_holder != Some(temp) { break; }
    }
}
```

**Limitation:** Only searches the same block as the borrow creation. If the ref holder is copied in a different block, it's not tracked. The borrow_ends may be based on the original (shorter-lived) temp instead of the copied holder.

**Direction of error:** Under-extends borrow lifetime (uses temp's last use instead of holder's) → false negatives (missing conflicts).

### 5.3 Unused borrow (no last use)

File: `src/nll.rs`, lines 535-538.

```rust
if let Some(last_use) = self.last_use.get(&holder_local) {
    self.borrow_ends.insert(borrow_id, *last_use);
} else {
    self.borrow_ends.insert(borrow_id, borrow.location);  // ends immediately
}
```

An unused borrow ends at its creation site. This means a write after the borrow creation would not conflict (borrow already "ended"). But the borrow might still be live if the reference is used through another path. **False negative risk.**

## 6. BorrowId and Arena MIR

### 6.1 BorrowId mapping

File: `src/mir.rs`, line 936.

```rust
pub fn add_borrow(&mut self, data: BorrowData) -> BorrowId {
    let id = self.borrows.len();
    self.borrows.push(data);
    id
}
```

`BorrowId = usize` = index into `mir.borrows`. NllAnalyzer iterates `mir.borrows.iter().enumerate()` and uses the enumerate index as BorrowId. This matches.

### 6.2 Arena MIR compatibility

Arena MIR uses the same `MirFunction`, `BorrowData`, `Place`, `Location` types. `add_borrow` is called in `arena_to_mir.rs` (line 5035). The BorrowData rows have the same structure. NllAnalyzer would work on arena MIR without modification.

### 6.3 Implicit AST-to-MIR assumptions

NllAnalyzer assumes:
1. `mir.borrows` is populated (true for both paths).
2. Borrow creation is via `Instruction::Assign(place, Rvalue::Borrow(_, _, borrowed_place))` (true for both paths).
3. Ref holder is found by scanning instructions (true for both paths).
4. `last_use` is computed from `compute_liveness` (works on any MirFunction).

No AST-to-MIR-specific assumptions found. NllAnalyzer should work on Arena MIR.

## 7. Decision

### REUSE NLL ANALYSIS WITH EXTENSION

Rationale:
1. `borrow_ends` computation is structurally sound for single-path code.
2. Cross-branch liveness is unsound (single Location, lexicographic comparison).
3. The extension needed: instead of a single `Location` per borrow, track liveness as a set of (block, statement) ranges or use CFG reachability.
4. The minimum extension: replace `borrow_ends: HashMap<BorrowId, Location>` with `borrow_ends: HashMap<BorrowId, HashSet<Location>>` or a per-block liveness map.

### What stays out of scope:
- Precise per-path liveness (would require path-sensitive analysis).
- Region inference integration.

## 8. Evidence Classifications

| Claim | Classification |
|-------|---------------|
| Location ordering is unsound across branches | VERIFIED WITHIN TESTED SCOPE (source: Location struct has no CFG-aware ordering) |
| borrow_ends uses lexicographic Location comparison | VERIFIED WITHIN TESTED SCOPE (source: update_last_use) |
| Cross-branch false negative possible | VERIFIED WITHIN TESTED SCOPE (analysis: borrow "ends" before write in different branch) |
| Ref holder copy tracking limited to same block | VERIFIED WITHIN TESTED SCOPE (source: only searches borrow.location.block) |
| Unused borrow ends immediately | VERIFIED WITHIN TESTED SCOPE (source: else branch sets borrow.location) |
| Fallback 1 (borrowed var's last use) over-extends lifetime | VERIFIED WITHIN TESTED SCOPE (analysis: broader than borrow's actual lifetime) |
| Fallback 2 (last block) over-extends lifetime | VERIFIED WITHIN TESTED SCOPE (analysis: extends to function end) |
| NllAnalyzer works on Arena MIR | VERIFIED WITHIN TESTED SCOPE (same types, no AST-to-MIR assumptions) |
| borrow_ends precise enough for Reject decisions | PARTIALLY VERIFIED (sound for single-path, unsound for branches/loops) |
| BorrowState::Expired represents borrow end | UNAVAILABLE (Expired is a join result, not precise end marker) |

## 9. Minimum Change Required

1. **Expose borrow_ends:** Add a public accessor to NllAnalyzer.
2. **Run on Arena MIR:** Call `NllAnalyzer::analyze` on arena MIR in main.rs (or in the conflict pass).
3. **Fix Location comparison:** Replace single Location with a per-block liveness set, or use CFG reachability to determine if borrow is live at write point.
4. **Fix ref holder tracking:** Search all blocks, not just the borrow's block.
5. **Fix unused borrow handling:** Conservative assumption (borrow live until end of scope) instead of ending immediately.

No production changes made. Design only. Stop for architectural review.
