# SH-OWNSEC-ARENA-HOLDER-SOUNDNESS — Design Evidence Report

## 1. Baseline

- **Branch:** `milestone/i9.3`
- **HEAD:** `df1efa21163294ed85ada81906b8ae34d5020691`
- **Working tree:** 334 modified/untracked files (pre-existing changes preserved; no Git mutations performed)

## 2. Ref Holder Tracking: Source Analysis

### 2.1 Creation (lines 2604-2618)

```rust
for (borrow_id, borrow) in mir.borrows.iter().enumerate() {
    for (block_id, block) in mir.blocks.iter().enumerate() {
        for (stmt_idx, instr) in block.instructions.iter().enumerate() {
            if let Instruction::Assign(place, rvalue) = instr {
                if let Rvalue::Borrow(_, _, borrowed_place) = rvalue {
                    if *borrowed_place == borrow.place
                        && borrow.location.block == block_id
                        && borrow.location.statement == stmt_idx
                    {
                        ref_holders[borrow_id].insert(place.local());
                    }
                }
            }
        }
    }
}
```

**Soundness:** Matches borrow by place AND location. Correct for well-formed MIR. If two borrows have the same place and location (shouldn't happen), both would get the same holder.

### 2.2 Copy/Move Propagation (lines 2620-2645)

```rust
let mut changed_holders = true;
while changed_holders {
    changed_holders = false;
    for block in &mir.blocks {
        for instr in &block.instructions {
            if let Instruction::Assign(place, rvalue) = instr {
                if let Rvalue::Use(_, op) = rvalue {
                    let src = match op {
                        Operand::Copy(_, p) | Operand::Move(_, p) => Some(p.local()),
                        _ => None,
                    };
                    if let Some(src_local) = src {
                        for bid in 0..mir.borrows.len() {
                            if ref_holders[bid].contains(&src_local)
                                && !ref_holders[bid].contains(&place.local())
                            {
                                ref_holders[bid].insert(place.local());
                                changed_holders = true;
                            }
                        }
                    }
                }
            }
        }
    }
}
```

**Issues identified:**

1. **Move not distinguished from Copy:** `Operand::Move` and `Operand::Copy` are treated identically. After a move, the source holder should be killed (ownership transferred). But both source and destination remain in `ref_holders`. This can cause:
   - **False positive:** A borrow considered live through a moved (dead) holder.
   - **Not a false negative:** The destination is tracked, so the borrow is still tracked.

2. **Holder overwrite not tracked:** If `r = &x; r = 5;` (overwrite holder with non-reference), `r` remains in `ref_holders`. The borrow is still considered live through `r` even though `r` no longer holds a reference. This can cause **false positives** (borrow considered live when dead).

3. **No kill on overwrite:** When a holder is overwritten, the old holder should be removed from `ref_holders`. But the code only adds, never removes. This is a soundness gap.

4. **Cross-block propagation:** The fixpoint loop scans all blocks repeatedly, so cross-block copies are tracked. But the fixpoint only adds, never removes. So stale holders persist.

### 2.3 Liveness at Drop (lines 2814-2870)

```rust
let mut local_live: HashSet<LocalId> = live_out[block_id].clone();
for j in (stmt_idx + 1..block.instructions.len()).rev() {
    match &block.instructions[j] {
        Instruction::Assign(p, rv) => {
            local_live.remove(&p.local());
            let mut uses = HashSet::new();
            collect_rvalue_uses_arena(rv, &mut uses);
            for u in uses { local_live.insert(u); }
        }
        Instruction::Drop(p, _) => { local_live.insert(p.local()); }
        _ => {}
    }
}
```

**Issues:**
1. **Per-block only:** The backward scan is within a single block. `live_out[block_id]` is the fixed-point result (cross-block), but the backward scan doesn't account for instructions in predecessor blocks.
2. **Holder overwrite not reflected:** If a holder is overwritten within the block, the backward scan correctly removes the def and adds uses. But if the overwrite is in a predecessor block, the backward scan in this block doesn't see it.
3. **Move not reflected:** A move kills the source, but the backward scan treats Move like Copy (adds source to uses). This can cause false positives.

### 2.4 Soundness Gap Summary

| Gap | Direction | Impact | Fix Complexity |
|-----|-----------|--------|----------------|
| Move treated as Copy | False positive (borrow live through dead holder) | Medium |
| Holder overwrite not tracked | False positive (stale holder) | Medium |
| No kill on overwrite | False positive (stale holder) | Medium |
| Per-block backward scan | May miss cross-block uses | Low (live_out is cross-block) |
| Copy in one branch not tracked in another | May miss holder in one branch | Low (fixpoint scans all blocks) |

### 2.5 Can a missing holder lead to PASS?

**No.** The code returns UNAVAILABLE if any borrow has no holder:
```rust
for holders in &ref_holders {
    if holders.is_empty() {
        return ArenaBorrowConflictResult::Unavailable { ... };
    }
}
```

But a **stale** holder (tracked incorrectly) can lead to:
- **False positive:** Borrow considered live when actually dead → Drop rejected (CONFLICT or UNAVAILABLE).
- **False negative:** Borrow considered dead when actually live → Drop allowed (PASS). This happens if the ref holder is removed from `local_live` by a kill that shouldn't have applied (e.g., an overwrite that didn't actually kill the borrow).

### 2.6 Smallest Sound Correction

The smallest correction that addresses the main soundness gap (holder overwrite) is:

1. **Track holder overwrites:** When `Assign(holder, rvalue)` where `rvalue` is NOT a Borrow or a Copy/Move from a tracked holder, remove `holder` from `ref_holders`. This means the holder no longer tracks the borrow.

2. **Distinguish Move from Copy:** On `Move`, remove the source holder from `ref_holders` (ownership transferred). On `Copy`, keep both.

3. **Track kills in backward scan:** When a holder is overwritten, the backward scan should remove the holder from `local_live` (which it already does via `local_live.remove(&p.local())`).

The fix is to also update `ref_holders` when a holder is overwritten or moved from. This requires scanning for overwrites in the ref_holder propagation loop.

### 2.7 Required Tests

1. **Holder overwrite:** `r = &x; r = 5; drop(x)` → borrow should be dead → PASS (or UNAVAILABLE if can't prove).
2. **Holder move:** `r2 = move r; drop(x)` → borrow should be tracked through `r2` only.
3. **Multiple holders:** `r2 = copy r; r = 5; drop(x)` → borrow still live through `r2` → CONFLICT.
4. **Cross-block holder:** borrow in block 0, holder used in block 1, Drop in block 1 → CONFLICT.

### 2.8 Risks and Unresolved Questions

1. **Shahin's holder semantics:** Does Shahin track holder liveness via NLL or lexical scoping? The existing tests suggest a hybrid. This ambiguity affects whether the fix is correct.
2. **Move semantics in MIR:** Does `Operand::Move` actually transfer ownership in Shahin's MIR? If not, treating it as a kill is wrong.
3. **Overwrite detection:** Detecting overwrites requires knowing if the RHS is a reference. If the RHS is a complex expression, we can't easily determine this.

### 2.9 Recommendation

**Implement holder overwrite tracking and Move/Copy distinction as a bounded correction.** This addresses the main soundness gap (stale holders) without requiring full NLL.

The fix:
1. In the ref_holder propagation loop, when `Assign(place, rvalue)` where `rvalue` is NOT `Borrow` or `Copy/Move` from a tracked holder, remove `place.local()` from all `ref_holders` sets (holder overwritten).
2. Distinguish `Move` from `Copy`: on `Move`, remove the source from `ref_holders` (ownership transferred).

This is a small, targeted change that improves soundness without changing the overall architecture.

## 3. Evidence Classifications

| Claim | Classification |
|-------|---------------|
| ref_holders created by scanning Borrow instructions | VERIFIED WITHIN TESTED SCOPE (source) |
| Copy propagation via fixpoint | VERIFIED WITHIN TESTED SCOPE (source) |
| Move treated same as Copy | VERIFIED WITHIN TESTED SCOPE (source) |
| Holder overwrite not tracked | VERIFIED WITHIN TESTED SCOPE (source: only adds, never removes) |
| Stale holder can cause false positive | PARTIALLY VERIFIED (analysis, not tested) |
| Stale holder can cause false negative | UNAVAILABLE (not tested) |
| Missing holder → UNAVAILABLE | VERIFIED WITHIN TESTED SCOPE (source) |
| Cross-block holder tracking limited | VERIFIED WITHIN TESTED SCOPE (source: fixpoint scans all blocks) |

## 4. Final Classification

**PARTIALLY VERIFIED**

The ref_holder tracking has confirmed soundness gaps (Move/Copy not distinguished, holder overwrites not tracked). The smallest correction is to add holder-kill tracking for overwrites and moves. This is implementable as a bounded fix without full NLL.

No production changes made. Design evidence only. Stop for architectural review.
