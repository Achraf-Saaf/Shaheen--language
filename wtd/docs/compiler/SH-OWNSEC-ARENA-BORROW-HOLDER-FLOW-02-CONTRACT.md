# SH-OWNSEC-ARENA-BORROW-HOLDER-FLOW-02-CONTRACT.md

# SH-OWNSEC-ARENA-BORROW-HOLDER-FLOW-02 — Architectural Contract

**Branch:** `milestone/i9.3` | **HEAD:** `df1efa21163294ed85ada81906b8ae34d5020691`
**Status:** DESIGN ONLY — No implementation authorized
**Review date:** 2026-10-30

---

## 1. Summary of Findings

### 1.1 Current Implementation (Source-Verified)

The current borrow-holder tracking lives in `src/borrow_check.rs`, function `check_arena_borrow_conflicts`. Key data structures:

**`ref_holders: Vec<HashSet<LocalId>>`** (line 2689)
- One `HashSet<LocalId>` per borrow ID
- Populated by scanning ALL blocks for `Assign(place, Rvalue::Borrow(_, _, borrowed_place))` where `borrowed_place == borrow.place && borrow.location == current_location`
- Propagated via fixpoint: for each `Assign(place, Rvalue::Use(_, op))`, if `src_local` is in `ref_holders[bid]`, add `dest.local()` to `ref_holders[bid]`
- **CRITICAL FLAW:** Overwrite (`Assign(dest, Rvalue::Use(_, _))` where `op` is NOT `Copy`/`Move` from a tracked holder) does NOT remove `dest` from `ref_holders[bid]`. Move also does NOT remove source. Holders only accumulate, never die.

**`borrow_live_in` / `borrow_live_out`** (lines 2772-2792):
- Computed via forward CFG fixed-point dataflow
- `borrow_live_in[block] = ⋃ borrow_live_out[pred] for all predecessors`
- Gen: borrows created in this block (identified by `borrow.location.block == i && borrow.location.statement == stmt_idx`)
- Kill: **none** — code comment says "For simplicity, we don't kill (conservative)"
- `borrow_live_out[block] = borrow_live_in[block] ∪ {borrows created in block}`

**`local_live`** (lines 2939-2955):
- Computed per-block by backward scan from `live_out[block_id]`:
  ```rust
  let mut local_live: HashSet<LocalId> = live_out[block_id].clone();
  for j in (stmt_idx + 1..block.instructions.len()).rev() {
      match &block.instructions[j] {
          Instruction::Assign(p, rv) => {
              local_live.remove(&p.local());
              // add uses of rvalue operands
          }
          Instruction::Drop(p, _) => { local_live.insert(p.local()); }
          _ => {}
      }
  }
  ```
- `local_live` contains `LocalId`s that are live at the current instruction point

**Drop conflict check** (lines 2951-2987):
```rust
let holders = &ref_holders[bid];
if holders.is_empty() {
    return UNAVAILABLE; // fail-closed
}
let mut is_live = false;
for h in holders {
    if local_live.contains(h) {
        is_live = true;
        break;
    }
}
if is_live {
    return CONFLICT;
}
```

### 2.4 Critical Defects Identified

| Defect | Location | Impact |
|--------|----------|--------|
| **Global `ref_holders[bid]`** | `src/borrow_check.rs:2689` | A holder added in block A remains in the set for ALL blocks. If `r` is overwritten in block B but was a holder in block A, `r` is still considered a holder at drops in block C. |
| **Move treated as Copy** | `src/borrow_check.rs:2733-2734` | `Operand::Copy(_, p) \| Operand::Move(_, p) => Some(p.local())`. Source holder is NOT removed on move. `r = &mut n.p; r2 = move r; drop(n.p)` → `r` still in `ref_holders[bid]`, so if `r` is live at drop → false CONFLICT (borrow is actually held by `r2`). |
| **Overwrite not tracked** | `src/borrow_check.rs:2744-2749` | `_ => { // Overwrite: do NOT remove destination }`. `r = &mut n.p; r = 5; drop(n.p)` → `r` still in `ref_holders[bid]`, so if `r` is live at drop → FALSE CONFLICT. |
| `local_live` vs holder confusion | `src/borrow_check.rs:2940-2970` | `local_live` contains `LocalId`s that are live. Checking `local_live.contains(h)` only tells us holder `h` is live as a variable, NOT that `h` holds this borrow at this point. If `r` was overwritten but is still live for another use, `local_live.contains(r)` is true but `r` does not hold `borrow`. |
| Borrow liveness vs local liveness conflated | `src/borrow_check.rs:2940-2970` | `local_live` tracks local liveness, not borrow liveness. A local can be live while holding a different value than the borrow. |

### 4.2 Architectural Principle

The contract adopts a **per-point, per-borrow holder state** model:
- A borrow `b` is **live** at program point `P` iff there exists a holder `h` such that `h` holds `b` at `P` AND `h` is live at `P`.
- A borrow is **dead** at `P` iff for all holders `h` of `b`, `h` is not live at `P`.
- `UNAVAILABLE` is returned when holder liveness cannot be determined soundly.

---

## 5. Data Model

### 5.1 Borrow-Holder State

```rust
/// For each borrow, track which locals hold it at each program point.
/// borrow_holder_state[bid][block_id] = set of LocalIds that hold borrow `bid`
/// at the END of block `block_id`.
borrow_holders: Vec<Vec<HashSet<LocalId>>>
```

**Initialization:** `borrow_holders[bid][block_id] = HashSet::new()` for all `bid`, all blocks.

### 3.2 Transfer Function (Per Instruction)

Processed within each block, statement by statement:

| MIR Instruction | Effect on `ref_holders[bid]` |
|-----------------|------------------------------|
| `Assign(dest, Rvalue::Borrow(_, _, borrowed_place))` where `borrowed_place == borrow.place` | `borrow_holders[bid][block].insert(dest.local())` |
| `Assign(dest, Rvalue::Use(_, Operand::Copy(_, src)))` | If `src.local()` holds `bid`, add `dest.local()` as holder. Source retains holding. |
| `Assign(dest, Rvalue::Use(_, Operand::Move(_, src)))` | If `src.local()` holds `bid`: **remove** `src.local()` from holders, add `dest.local()` as holder. |
| `Assign(dest, Rvalue::Use(_, Operand::Constant(_)))` | If `dest.local()` was a holder, remove it from all `borrow_holders[bid][block]`. |
| `Assign(dest, Rvalue::StructConstruct { fields, .. })` | For each `Operand::Move(_, p)` in fields: treat as Move from `p.local()`. |
| `Instruction::Drop(place, _)` | If `place.local()` holds `bid`: remove `place.local()` from `borrow_holders[bid][block]`. |
| `Instruction::Drop(place, _)` where `place.projection()` is non-empty (projected drop) | If `place.local()` holds `bid` AND `field_idx` matches borrowed field: remove `place.local()` from holders. Otherwise no change. |
| All other instructions | No change to holder state. |

**Order of operations within an instruction:**
1. First: kill any holder status of `dest.local()` (it is being overwritten).
2. Then: if the RValue creates/transfers a borrow, add the new holder.

### 3.4 CFG Join Semantics

At each block entry:
```
borrow_holders[bid][block_id] = ⋃ borrow_holders[bid][pred]
    for all predecessors pred of block_id
```

Union (may-analysis): if a holder is live on ANY incoming path, it is live at the join point. This is conservative (may cause false positives) but sound (no false negatives).

**Initialization:** `borrow_holders[bid][entry_block] = HashSet::new()` (no holders at function entry).

### 3.5 Fixed-Point Iteration

Iterate over all blocks until `borrow_holders` stabilizes:
1. For each block `B` in forward CFG order:
   - Compute `holder_in[B] = ⋃ borrow_holders[bid][pred]` for all predecessors `pred`
   - `current_holders = holder_in[B].clone()`
   - Walk instructions in order, applying transfer function
   - `borrow_holders[bid][B] = current_holders` after processing all instructions
2. Repeat until no changes.

Termination: Each `borrow_holders[bid][block]` is a subset of `LocalId` (finite). The transfer function is monotone (additions only grow sets, removals only happen when a holder is definitively replaced). Fixed point reached in at most `O(|borrows| × |locals| × |blocks|)` iterations.

## 6. Drop Conflict Check (Revised)

For each `Instruction::Drop(place, _)` at `(block_id, stmt_idx)`:

### 6.1 Determine Holder Liveness at Drop Point

Perform a **backward scan** from statement `stmt_idx` to the beginning of the block:

```
let mut local_live: HashSet<LocalId> = live_out[block_id].clone();
// Walk BACKWARD from stmt_idx-1 down to 0
for j in (0..stmt_idx).rev() {
    match &block.instructions[j] {
        Instruction::Assign(p, rv) => {
            local_live.remove(&p.local());
            collect_rvalue_uses_arena(rv, &mut local_live);
        }
        Instruction::Drop(p, _) => {
            local_live.insert(p.local());
        }
        _ => {}
    }
}
// Now local_live = set of LocalIds live at the start of stmt_idx
```

**Note:** This is per-instruction liveness, not per-block. It correctly handles cases where a holder is overwritten earlier in the same block.

### 6.2 Conflict Check

For each `borrow` in `mir.borrows`:
- If `borrow.place.local() != drop_local`: skip (not dropping this place)
- If `!borrow_place_conflicts(&borrow.place, place, borrow.kind)`: skip (disjoint fields)
- `holders = borrow_holders[bid][block_id]` (holders at block end — conservative)
- If `holders.is_empty()` → `UNAVAILABLE` (cannot determine liveness)
- If any `h ∈ holders` AND `local_live.contains(h)` → `CONFLICT` (borrow is live at this drop point)
- Otherwise: borrow is dead at this point → no conflict for this borrow

### 3.6 Error Handling

- **`UNAVAILABLE`**: When `ref_holders[bid][block_id]` is empty (no holder ever tracked for this borrow in this block), return `UNAVAILABLE` immediately. Do not guess.
- **`CONFLICT`**: When a live holder conflicts with the drop place.
- **`Pass`**: If no borrow conflicts with the drop place.

---

## 7. Test Matrix

| # | Source (simplified Shahin) | Expected | Exit | Codegen? |
|---|---------------------------|----------|------|----------|
| T1 | `let r = &mut n.p; n.p = "x"` | CONFLICT | 1 | No |
| T2 | `let r = &mut n.p; r = 5; drop(n.p)` | PASS | 0 | Yes |
| T3 | `let r2 = &mut n.p; let r2 = r; r = 5; drop(n.p)` | CONFLICT | 1 | No |
| T4 | `if c { r = &mut n.p } else { r = 5 }; n.p = "x"` | CONFLICT | 1 | No |
| T5 | `if c { r = &mut n.p } else { r = 5 }; r = 5; drop(n.p)` | PASS | 0 | Yes |
| T6 | `let r1 = &mut n.p; let r2 = r1; r1 = 5; drop(n.p)` | CONFLICT | 1 | No |
| T7 | `if c { r = &mut n.p } else { r = 5 }; r = 5; drop(n.p)` | PASS | 0 | Yes |
| T8 | `struct S { p: Text, q: Text }` `let n = M { p: D { p: "q" } }` `let r = &mut n.p; n.p.q = "x"` | CONFLICT | 1 | No |
| T9 | `let r = &mut n.p; { r = 5; } drop(n.p)` | PASS | 0 | Yes |
| T10 | `let r = &mut n.p;` (unreachable block) `drop(n.p)` | UNAVAILABLE | 2 | No |
| T11 | `let r = &mut n.p; r = &mut n.q; drop(n.p)` | CONFLICT | 1 | No |
| T12 | `let r1 = &mut n.p; let r2 = r1; r1 = 5; n.p = "x"` | CONFLICT | 1 | No |
| T13 | `let r = &mut n.p; let r2 = r; r = 5; drop(n.p)` | CONFLICT | 1 | No |
| T14 | `let r = &mut n.p; { r = 5; } drop(n.p)` | PASS | 0 | Yes |

**Definitions:**
- **CONFLICT**: A live borrow conflicts with the write/drop. Compiler exits 1, no codegen.
- **PASS**: No conflict found. Exit 0, codegen proceeds.
- **UNAVAILABLE**: Liveness cannot be determined soundly. Exit 2, no codegen.

## 6. Limitations

1. **Per-block, not per-instruction holder state:** `borrow_holders[bid][block_id]` represents holders at block END. Within a block, backward scan handles per-instruction liveness, but holder transfers within a block are assumed to apply from the point of the assignment onward. This is sound (over-approximates liveness) but may cause false positives when a holder is overwritten and then re-created within the same block before the drop.

2. **No per-path tracking within a block:** If `r` holds the borrow, then `r = 5` (overwrite), then `r = &mut n.p` again — `r` is added back to holders. This is correct. But if `r` is overwritten with a non-borrow and never used again as a holder, `r` remains in the set until overwritten again with a borrow. This is conservative but sound.

3. **Projection tracking:** Field-level borrows (`&mut n.p`) track `n` as the holder. If `n` itself is reassigned (`n = M { p: ... }`), `n` is removed from holders. This is correct because the old borrow is dead.

## 9. Open Questions / Future Work

- **Per-instruction holder tracking:** Current design tracks holders per-block. Within a block, if `r` is overwritten and then re-assigned as a borrow, the holder tracking handles this correctly (remove on overwrite, add on new borrow). However, if `r` holds borrow B1, is overwritten with `r = &mut x.q` (borrow B2), then `r` should no longer hold B1 but should hold B2. The current design handles this correctly because overwrite removes `r` from ALL holder sets, then the new borrow adds `r` to B2's holder set.

- **Nested projections:** `&mut n.p.q` — `r` holds borrow of `n.p`. If `n.p` is reassigned (`n.p = D { q: ... }`), `n` is removed as holder (whole local reassigned), but `r` might still hold a reference to the old `n.p`. This is a limitation of place-based tracking vs. value-based tracking.

## 10. Final Classification

**CONTRACT DESIGN COMPLETE — READY FOR IMPLEMENTATION AUTHORIZATION**

The design separates holder association from borrow liveness, uses per-block CFG-aware tracking, handles all transfer semantics explicitly, and fails closed on uncertainty.
