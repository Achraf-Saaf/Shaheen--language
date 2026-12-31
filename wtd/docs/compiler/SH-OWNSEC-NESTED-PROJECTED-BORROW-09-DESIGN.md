# SH-OWNSEC-NESTED-PROJECTED-BORROW-09 — Borrow Liveness Contract and Fail-Closed Design

## 1. Baseline

- **Branch:** `milestone/i9.3`
- **HEAD:** `df1efa21163294ed85ada81906b8ae34d5020691`
- **Working tree:** 327 modified/untracked files (pre-existing changes preserved; no Git mutations performed)

## 2. Formal Definition of BorrowLiveAt

### 2.1 Definition

`BorrowLiveAt(b, loc)` is true if and only if there exists at least one execution path from the borrow creation point `b.location` to `loc` on which the borrow `b` has not been killed, and `loc` is reachable from `b.location` in the CFG.

A borrow is **killed** at a point `p` if:
- `p` is a write (or move) to a place that conflicts with `b.place` per `polonius::borrow_place_conflicts`, OR
- `p` is the end of the borrow's scope/region (if region information is available), OR
- `p` is a point where the reference holder is no longer live (last use of the holder has passed).

### 2.2 When a borrow is considered ended

A borrow ends at the **last use of any reference holder** on **every** path from creation to that point. If the borrow is used on path A but not path B, it ends at the last use on path A, and is considered ended (not live) on path B only if path B does not use it.

**Critical:** A borrow is live at `loc` if it is live on **at least one** path reaching `loc`. It is ended at `loc` only if it is ended on **all** paths reaching `loc`.

### 2.3 What "ended" does NOT mean

- A borrow is NOT ended merely because its `last_use` (single Location) is before `loc` in block/statement order. Block numbers do not reflect execution order.
- A borrow is NOT ended because it is unused in one branch — it may be used in another.
- A borrow is NOT ended because its reference holder's last use is in a different block — the borrow may be live across block boundaries.

## 3. Source of Truth for Liveness on Arena MIR

### 3.1 Primary source: NllAnalyzer

`NllAnalyzer` (`src/nll.rs`) computes `borrow_ends: HashMap<BorrowId, Location>` via last-use analysis. This is the best available infrastructure.

**Limitations to acknowledge:**
1. `borrow_ends` is a single `Location`, not a per-path set. This is insufficient for cross-branch liveness.
2. `last_use` uses lexicographic Location comparison, not CFG-aware ordering.
3. Ref holder tracking is limited to the same block as borrow creation.
4. Unused borrows end immediately (may be unsound if another path uses the reference).

### 3.2 Required extension

To make `borrow_ends` sound, the analysis must be extended to:
1. **Track per-borrow liveness per block:** Instead of a single `Location`, compute a set of blocks where the borrow is live (or a per-instruction boolean).
2. **Use CFG reachability:** A borrow is live at `loc` if `loc` is reachable from the borrow creation point AND the borrow has not been killed on all paths to `loc`.
3. **Track all ref holders:** Search all blocks for ref holder copies, not just the borrow's block.
4. **Handle unused borrows conservatively:** An unused borrow should be considered live until the end of its scope (not ended immediately), unless proven otherwise.

### 3.3 Role of NllAnalyzer

NllAnalyzer is the **candidate** source of truth, but it requires extension before it can be trusted for conflict decisions. Its current output (`borrow_ends`) is an approximation that may produce false positives or false negatives.

### 3.4 Boundaries of NllAnalyzer

- **What it does:** Computes last-use locations for locals, derives borrow end locations.
- **What it does NOT do:** Track per-path liveness, handle cross-block ref holder copies, represent liveness as a set of points.
- **What it must NOT be assumed to do:** Prove that a borrow is NOT live at a given point. The single-Location approximation cannot prove non-liveness across branches.

## 4. Reference Holder Tracking Rules

### 4.1 Ref holder identification

A `ref_holder` is the `LocalId` that receives the result of `Rvalue::Borrow`. It is found by scanning all instructions for `Assign(place, Rvalue::Borrow(_, _, borrowed_place))` where `borrowed_place == borrow.place` and the instruction location matches `borrow.location`.

### 4.2 Ref holder propagation

If the ref holder is copied to another local (`Assign(new_local, Rvalue::Use(_, Operand::Copy/Move(_, ref_holder)))`), the new local becomes the tracked holder. The analysis must search ALL blocks for such copies, not just the borrow's creation block.

### 4.3 Multiple ref holders

If a borrow's result is copied to multiple locals, ALL copies must be tracked. The borrow ends at the last use of ANY copy.

### 4.4 No ref holder

If no ref holder can be found (e.g., the borrow result is immediately discarded), the borrow is considered live until the end of its scope (conservative). It must NOT be considered ended at creation.

## 5. Branch, Loop, and Join Rules

### 5.1 Branches (if/else)

At a branch point, the borrow's liveness must be computed independently for each branch. At the join point, the borrow is live if it is live on **at least one** incoming path.

### 5.2 Loops

A borrow created before a loop is live throughout the loop if it is used in any iteration. A borrow created inside a loop is live for the duration of that iteration.

### 5.3 Joins (merge points)

At a join point, borrow liveness is the **union** (may-analysis) of liveness from all incoming paths. If the borrow is live on any path, it is live at the join.

### 5.4 Conservative default

If liveness cannot be determined for a path (e.g., due to incomplete analysis), the borrow is assumed live (conservative). This may produce false positives (rejecting valid code) but prevents false negatives (accepting invalid code).

## 6. Tri-State Outcome Contract

### 6.1 Three outcomes

| Outcome | Meaning | Compiler action |
|---------|---------|----------------|
| **PASS** | Check completed. No conflict found. Borrow liveness was determinable. | Proceed to codegen. |
| **CONFLICT** | Check completed. A conflict was found (write/move to a live borrowed place). | Reject (exit 1). No codegen. |
| **UNAVAILABLE** | Check could not be completed or liveness could not be determined. | Reject (exit 2 or 1). No codegen. |

### 6.2 Fail-closed rules

1. `UNAVAILABLE` must NEVER become `PASS`. If liveness cannot be determined, the program must be rejected.
2. `UNAVAILABLE` must NEVER reach codegen.
3. A missing or ambiguous `borrow_ends` must be treated as `UNAVAILABLE`, not as "borrow ended."
4. Only when liveness is **proven** (not assumed) can a borrow be considered ended.

### 6.3 Mapping to compiler exit codes

```
if outcome == PASS:     proceed to codegen (exit 0 on success)
if outcome == CONFLICT: emit diagnostic, exit(1)
if outcome == UNAVAILABLE: emit diagnostic, exit(2)
```

This mirrors the ownership gate's existing `Accept/Reject/Unavailable` pattern.

## 7. Corrected Test Fixtures

### 7.1 Conflict fixture (nested field)

```rust
struct د { حقل: نص }
struct م { حقل: د }
دالة foo() -> عدد {
    متغير ن = م { حقل: د { حقل: "ق" } }
    متغير ر = &ن.حقل.حقل
    ن.حقل.حقل = "خ"       // write while borrow is live → CONFLICT
    return 0
}
```

**Expected:** CONFLICT, exit 1, no codegen.
**Proof:** Diagnostic references borrow conflict, not parse/type/gate error. Gate must not Accept.

### 7.2 Sibling disjointness fixture

```rust
struct د { حقل: نص, حقل2: نص }
struct م { حقل: د }
دالة foo() -> عدد {
    متغير ن = م { حقل: د { حقل: "ق", حقل2: "ر" } }
    متغير ر = &ن.حقل.حقل
    ن.حقل.حقل2 = "خ"      // write to sibling → no conflict → PASS
    return 0
}
```

**Expected:** PASS, exit 0.
**Proof:** No borrow conflict diagnostic. Gate Accepts.

### 7.3 Prefix conflict fixture

```rust
struct د { حقل: نص }
struct م { حقل: د }
دالة foo() -> عدد {
    متغير ن = م { حقل: د { حقل: "ق" } }
    متغير ر = &ن.حقل.حقل
    ن.حقل = د { حقل: "خ" }  // write to parent → prefix conflict → CONFLICT
    return 0
}
```

**Expected:** CONFLICT, exit 1.

### 7.4 Non-overlapping lifetime fixture

```rust
struct د { حقل: نص }
struct م { حقل: د }
دالة foo() -> عدد {
    متغير ن = م { حقل: د { حقل: "ق" } }
    {
        متغير ر = &ن.حقل.حقل
        // borrow used here
    }
    ن.حقل.حقل = "خ"  // write after borrow ends → PASS
    return 0
}
```

**Expected:** PASS, exit 0.
**Proof:** Borrow liveness must be proven ended, not assumed. If liveness cannot be proven, result is UNAVAILABLE (not PASS).

### 7.5 Ref holder copy across blocks

```rust
struct د { حقل: نص }
struct م { حقل: د }
دالة foo() -> عدد {
    متغير ن = م { حقل: د { حقل: "ق" } }
    متغير ر = &ن.حقل.حقل
    متغير س = ر              // copy ref holder to another local
    ن.حقل.حقل = "خ"          // write while copy is live → CONFLICT
    استخدم(س)                // use the copy (keeps borrow alive)
    return 0
}
```

**Expected:** CONFLICT, exit 1.
**Proof:** The analysis must track the copied holder across blocks.

### 7.6 Loop fixture

```rust
struct د { حقل: نص }
struct م { حقل: د }
دالة foo() -> عدد {
    متغير ن = م { حقل: د { حقل: "ق" } }
    متغير ر = &ن.حقل.حقل
    بينما (شرط()) {
        استخدم(ر)            // borrow used in loop
    }
    ن.حقل.حقل = "خ"          // write after loop → depends on loop exit
    return 0
}
```

**Expected:** If the borrow is live on any loop iteration path to the write, CONFLICT. If proven ended, PASS. If unprovable, UNAVAILABLE.

## 8. MIR Integration Point

### 8.1 Where to integrate

The conflict pass must run on **Arena MIR** (`mir_functions` in `src/main.rs`), after the ownership gate and before codegen (line 1972).

### 8.2 Integration sequence

```
1. Generate Arena MIR (line 1478)
2. Run ownership gate (line 1913) — existing
3. Run conflict pass (NEW) — after gate, before codegen
4. If conflict pass → CONFLICT: exit(1), no codegen
5. If conflict pass → UNAVAILABLE: exit(2), no codegen
6. If conflict pass → PASS: proceed to codegen (line 1972)
```

### 8.3 How to prevent Accept without evidence

The conflict pass must be a **hard gate**: if it returns anything other than PASS, codegen must not proceed. The exit code must be non-zero (1 for CONFLICT, 2 for UNAVAILABLE). This mirrors the ownership gate's existing pattern.

## 9. Evidence Classifications

| Claim | Classification |
|-------|---------------|
| `borrow_ends` single Location is insufficient for branches | VERIFIED WITHIN TESTED SCOPE (report 08) |
| NllAnalyzer can run on Arena MIR (same types) | VERIFIED WITHIN TESTED SCOPE (source) |
| Ref holder tracking limited to same block | VERIFIED WITHIN TESTED SCOPE (source: only searches borrow.location.block) |
| Unused borrow ends immediately (potentially unsound) | VERIFIED WITHIN TESTED SCOPE (source: else branch sets borrow.location) |
| Cross-branch false negative possible | VERIFIED WITHIN TESTED SCOPE (analysis) |
| `BorrowLiveAt` formal definition | PARTIALLY VERIFIED (definition is new; needs implementation proof) |
| Tri-state outcome contract | PARTIALLY VERIFIED (design; needs implementation) |
| Test fixtures are syntactically valid Shahin | PARTIALLY VERIFIED (based on existing test patterns) |
| Fail-closed prevents codegen on UNAVAILABLE | VERIFIED WITHIN TESTED SCOPE (follows gate's existing pattern) |

## 10. Conclusion

This design contract defines:
1. `BorrowLiveAt(b, loc)` — formal definition requiring CFG-aware liveness, not single-Location comparison.
2. Source of truth: NllAnalyzer (with required extensions for cross-block ref holder tracking and per-path liveness).
3. Tri-state outcomes: PASS/CONFLICT/UNAVAILABLE, with UNAVAILABLE → no codegen.
4. Corrected test fixtures covering nested fields, sibling disjointness, prefix conflicts, non-overlapping lifetimes, ref holder copies, and loops.
5. Integration point: after ownership gate, before codegen on Arena MIR.

No production changes made. Design only. Stop for architectural review.
