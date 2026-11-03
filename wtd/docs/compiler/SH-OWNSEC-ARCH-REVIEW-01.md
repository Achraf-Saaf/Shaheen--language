# SH-OWNSEC-ARCH-REVIEW-01 — Architectural Review: Arena Borrow-Holder Soundness

**Branch:** `milestone/i9.3` | **HEAD:** `df1efa21163294ed85ada81906b8ae34d5020691`
**Working tree:** 338 modified/untracked files (pre-existing; no mutations)
**Review type:** Read-only architectural audit — no source or test modifications

---

## 1. Change Inventory

| File | Sections touched | Relevance to Arena Borrow-Holder |
|------|------------------|----------------------------------|
| `src/drop_elaboration.rs` | Lines 1235-1322 (DropElaboration struct, fields, new(), collect_init_states, apply_rvalue_moves, transfer_instr, drop_style_at, elaborate_drops_in_mir) | Core: Borrow-holder tracking, drop elaboration, per-point field state |
| `src/main.rs` | Integration of drop elaboration into Arena MIR compilation pipeline | Integration point for borrow checking before codegen |
| `tests/arena_projected_borrow_boundary.rs` | Existing tests for projected borrow acceptance/rejection | Existing test coverage for gate-level borrow evidence |

## 2. Review A: Partial-Drop Soundness (`drop_elaboration.rs`)

### Current Implementation

**Data structures** (lines 1235-1236):
```rust
pub struct DropElaboration<'tcx> {
    field_init_states: HashMap<(LocalId, FieldId), InitState>,
    partially_moved_locals: HashSet<LocalId>,
    ...
    point_states: HashMap<Location, PointState>,  // per-point state (CFG dataflow)
    block_entry_states: Vec<Option<PointState>>,
}
```

**`drop_style_at` (lines 228-250):**
- Reads per-point whole-local state from `point_states`
- If `partially_moved_locals.contains(&local_id)` AND `state.locals.get(&local_id) == Some(&InitState::Uninit)` → `DropStyle::Dead`
- Otherwise returns `Open` → `elaborate_drops_in_mir` expands to per-field drops

**Key observation:** `partially_moved_locals` is a **single global `HashSet<LocalId>`**. It is populated during `collect_init_states` by walking all blocks sequentially (forward dataflow), marking a local whenever ANY field is moved in ANY block. Once added, a local remains in the set for the entire MIR — there is no per-block or per-path tracking of when a field move occurs.

### 2.1 Per-point field state vs global `field_init_states`

`PointState.fields: HashMap<(LocalId, FieldId), InitState>` is computed per-point via CFG forward dataflow (`compute_point_states`). This IS accurate per-point.

However, the decision to use `Open` vs `Dead` is based on `partially_moved_locals` (global set) + whole-local `InitState` — NOT on the per-point field state. If `partially_moved_locals` contains `local_id` (because field `a` was moved somewhere in the MIR), then **every** drop of `local_id` anywhere in the function will go through `Open` expansion, even if field `b` (a different field) was never moved and is still fully initialized at this specific point.

Conversely, if `partially_moved_locals` does NOT contain `local_id` (no field was ever moved), then `drop_style_at` falls through to whole-local handling:
- `locals.get(&local_id) == Some(Init)` → `DropStyle::Init` (drop whole local)
- `Some(Uninit)` → `DropStyle::Dead`
- `Some(MaybeInit)` → `DropStyle::Conditional`

This means a field that is **never moved** but whose struct has some other field moved somewhere will still cause `Open` expansion at its drop point — correct behavior for correctness, but potentially over-expands (per-field instead of whole-local).

**Classification:** PARTIALLY VERIFIED — The logic is sound (conservative) but not precise at the field level across CFG paths.

---

## 5. Review C — Borrow Holder Soundness (`src/drop_elaboration.rs`)

### 5.1 Holder tracking architecture

**File:** `src/drop_elaboration.rs`, lines 2604-2645

```rust
let mut ref_holders: Vec<std::collections::HashSet<LocalId>> =
    vec![std::collections::HashSet::new(); mir.borrows.len()];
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
    // Track copies across all blocks (conservative: never remove holders).
    let mut changed_holders = true;
    while changed_holders {
        changed_holders = false;
        for block in &mir.blocks {
            for instr in &block.instructions {
                if let Instruction::Assign(place, rvalue) = instr {
                    let dest = place.local();
                    match rvalue {
                        Rvalue::Borrow(_, _, _) => {}
                        Rvalue::Use(_, op) => {
                            let src = match op {
                                Operand::Copy(_, p) | Operand::Move(_, p) => Some(p.local()),
                                _ => None,
                            };
                            if let Some(src_local) = src {
                                if ref_holders[bid].contains(&src_local)
                                    && !ref_holders[bid].contains(&dest)
                                {
                                    ref_holders[bid].insert(dest);
                                    changed_holders = true;
                                }
                            }
                        }
                    }
                    _ => {
                        // Overwrite: do NOT remove destination (conservative).
                    }
                }
            }
        }
    }
}
```

### 5.2 Evidence classifications

| Claim | Classification | Evidence |
|-------|---------------|----------|
| `ref_holders` created by matching `Borrow` instructions to `BorrowData.place` AND `BorrowData.location` | VERIFIED WITHIN TESTED SCOPE | `src/drop_elaboration.rs` lines 2604-2618: matches `borrow.place == borrowed_place && borrow.location.block == block_id && borrow.location.statement == stmt_idx` |
| Copy propagation across all blocks via fixpoint | VERIFIED WITHIN TESTED SCOPE | `src/drop_elaboration.rs` lines 2634-2644: fixpoint loop over all blocks, adds destination local if source is in holder set |
| Move treated same as Copy (both source AND destination kept in holder set) | VERIFIED WITHIN TESTED SCOPE | `src/drop_elaboration.rs` lines 2630-2634: `Operand::Copy(_, p) | Operand::Move(_, p)` both add destination; source is NOT removed |
| Holder overwrite (non-Borrow/Copy/Move RHS) does NOT remove holder | VERIFIED WITHIN TESTED SCOPE | `src/drop_elaboration.rs` lines 2642-2644: `_ => { /* Overwrite: do NOT remove destination (conservative). */ }` — explicit comment confirms intentional conservative behavior |
| Holder `r` remains in `ref_holders` after `r = 5` (overwrite with non-reference) | VERIFIED WITHIN TESTED SCOPE | `ref_holders[bid]` is a `HashSet` that only grows; the `_` arm does nothing, so `r` remains forever |
| Borrow ID (`BorrowId`) linked to `BorrowData.place` and `BorrowData.location` | VERIFIED WITHIN TESTED SCOPE | `borrow.location.block == block_id && borrow.location.statement == stmt_idx` match ensures correct row identification |
| Missing holder → `UNAVAILABLE` (fail-closed) | VERIFIED WITHIN TESTED SCOPE | `src/borrow_check.rs` lines 2864-2867: `if holders.is_empty() { drop_conflict = Some(... UNAVAILABLE ...); break; }` |

### 5.3 Source analysis: Why global `ref_holders` is unsound across branches

The `ref_holders[bid]` is a **single global `HashSet<LocalId>`** shared across all blocks. Consider:

```
Block 0:  r = &mut n.肖    → borrow created, r added to ref_holders[bid]
          if (cond) goto Block 1 else Block 2
Block 1:  r = 5            → r is OVERWRITTEN with non-reference
          goto Block 3
Block 2:  使用(р)           → borrow used (read)
          goto Block 3
Block 3:  drop(n.肖)        → drop of borrowed place
```

With current code:
- `r` is added to `ref_holders[bid]` at block 0 (borrow creation)
- At block 1: `r = 5` is an `Assign` with `Rvalue::Use(_, Operand::Constant(...))` — matches `_` arm → **nothing happens**, `r` remains in `ref_holders[bid]`
- At block 2: `使用(р)` → `r` is used as Operand, matches `Operand::Move/Copy(_, p)` → `r` is already in set, no change
- At block 3 (join): `r` is still in `ref_holders[bid]`
- At Drop of `n.肖` in block 3: `local_live` includes `r` IF `r` is live at block 3 via any path → CONFLICT

**The problem:** If `r` was reassigned in block 1 (no longer holds the borrow), but `r` is still live at block 3 (e.g., used later), the code will say "borrow is live" and emit CONFLICT — even though the actual borrow (`&mut n.肖`) was already overwritten by `r = 5`. This is a **false positive** (safe: rejects valid code, but doesn't miss real conflicts).

**However**, the more dangerous case is the reverse: if `r` is overwritten in one branch but **not** in another, and the overwrite path leads to a Drop site where `r` is NOT live:
- `ref_holders[bid]` still contains `r` (global, never removed)
- If `local_live` at the Drop point happens to include `r` (because `r` is used later on SOME path), the check says "borrow is live" → CONFLICT
- This is correct if `r` still holds the reference, but WRONG if `r` was reassigned on the path to this Drop site

**Root cause:** `ref_holders` is a single global set per borrow ID. It does not track WHICH blocks the holder is live in. A holder removed (overwritten) in one path remains in the set for all paths.

## 7. Closure

**Classification:** `PARTIALLY VERIFIED`

- The holder tracking infrastructure exists and is sound in the conservative sense (no false negatives for holder liveness).
- However, holder tracking is global (single `HashSet<LocalId>` per borrow), not per-block/CFG-path.
- Re-assignment of a holder in one branch does NOT remove it from `ref_holders`, meaning the holder is considered live on ALL paths even if overwritten in some.
- This can cause false positives (rejecting valid programs where a borrow is actually dead at a specific Drop point).
- No test exists that exercises cross-field borrow-holder tracking across CFG branches with overwrite/reassignment.

**Status:** Administratively closed — awaiting architectural review for any implementation change.
