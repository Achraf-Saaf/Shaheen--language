# SH-OWNSEC-NESTED-PROJECTED-BORROW-10 — Liveness Contract Correction and Executable Evidence Plan

## 1. Baseline and Preservation

- **Branch:** `milestone/i9.3`
- **HEAD:** `df1efa21163294ed85ada81906b8ae34d5020691`
- **Working tree:** 327 modified/untracked files (pre-existing changes preserved; no Git mutations performed)

## 2. Corrected Semantic Contract

### 2.1 Reference-holder liveness at each MIR program point

A reference holder `h` of type `LocalId` is live at program point `p` if and only if `p` is in the liveness set of `h` according to the backward dataflow analysis (standard liveness: `h ∈ LiveIn[p]` or `h ∈ LiveOut[p]` depending on instruction position).

This is distinct from borrow liveness. A holder being live does not automatically mean the borrow is live, but a borrow cannot be live unless at least one holder is live.

### 2.2 Borrow identity and holder association

Each `BorrowData` row in `mir.borrows` has:
- `place`: the borrowed place (including projections).
- `kind`: Shared or Mutable.
- `location`: the instruction that created the borrow.
- `fact`: golden BorrowFact (None for projected borrows).

The `BorrowId` is the index into `mir.borrows`. The reference holder is the destination of the `Rvalue::Borrow` instruction at `borrow.location`.

**Critical:** The association between a holder and its BorrowId is established by matching `borrowed_place == borrow.place` AND `borrow.location == instruction location`. If multiple borrows have the same place and location (should not happen in well-formed MIR), the mapping is ambiguous.

### 2.3 Borrow validity while holders remain live

A borrow `b` is valid (live) at point `p` if at least one of its holders is live at `p`. The borrow is dead at `p` only if ALL holders are dead on ALL paths reaching `p`.

### 2.4 Conflict predicate

A conflict exists at point `p` if:
1. There is an operation at `p` that writes, moves, or drops a place `w`.
2. There is a borrow `b` such that `BorrowLiveAt(b, p)` is true.
3. `polonius::borrow_place_conflicts(&b.place, &w, b.kind)` returns true.

The operation is evaluated against the borrow state **before** the operation takes effect. A write does not kill the borrow before the conflict check.

### 2.5 Conditions for proving no holder keeps a borrow live

A borrow is proven dead at `p` if:
- All holders are dead on all paths reaching `p` (via liveness analysis), AND
- No copy of any holder is live at `p` (requires tracking all copies), AND
- The borrow's scope/region has ended (if region info is available).

If any of these cannot be proven, the result is UNAVAILABLE, not PASS.

## 3. CFG and Loop Semantics

### 3.1 Dataflow model

**Transfer function (per instruction):**
- `Gen`: locals used in the instruction's rvalue.
- `Kill`: the destination local (if Assign).
- For `Borrow` instructions: the borrowed place's local is added to Gen (the borrow uses the place).
- For `Drop` instructions: the dropped place's local is added to Gen.

**Merge operator (join at block entry):**
- `LiveIn[block] = Gen[block] ∪ (LiveOut[block] - Kill[block])`
- `LiveOut[block] = Union(LiveIn[succ] for all successors)`

**Initialization:**
- Entry block: `LiveIn[entry] = parameters` (locals 0..param_count).
- Other blocks: `LiveIn = ∅` initially, computed via fixpoint.

**Convergence:** Finite-height lattice (sets of locals, bounded by total locals). Fixpoint terminates.

**Per-borrow liveness:**
- A borrow is live at block `B` if its ref holder is in `LiveIn[B]` or `LiveOut[B]`.
- At a join point, a borrow is live if live on any incoming path (union).
- In a loop, a borrow is live if live on any iteration (fixpoint handles this).

### 3.2 Corrected fixture 7.6 (loop case)

Report 09 fixture 7.6 assumed that using a reference inside a loop makes it live at a write after the loop. This is INCORRECT without proof.

**Corrected analysis:**
- If the borrow is used in the loop body, the ref holder is live in the loop body.
- At the loop exit, the borrow is live only if the ref holder is live on the exit path.
- If the loop always uses the reference and exits, the borrow may be live at the exit.
- If the loop condition can be false on first iteration (no execution), the borrow may not be live.
- **Determination:** The borrow is live at the write after the loop if and only if there exists a path through the loop where the ref holder is live at the exit, AND the write is reachable from that path.

This requires precise per-path liveness, which the current `borrow_ends` (single Location) cannot provide.

## 4. Holder Propagation and Unsupported MIR

### 4.1 Arena MIR representation

| Operation | MIR Representation | Supported? |
|-----------|-------------------|------------|
| Borrow creation | `Assign(ref, Rvalue::Borrow(ty, kind, place))` | Yes |
| Ref holder copy | `Assign(new, Rvalue::Use(ty, Operand::Copy/Move(ty, ref_place)))` | Partially (only same-block tracking) |
| Ref holder move | `Assign(new, Rvalue::Use(ty, Operand::Move(ty, ref_place)))` | Partially |
| Ref holder overwrite | `Assign(ref_holder, Rvalue::...)` | Kill (ref holder dies) |
| Multiple copies | Multiple `Assign` with `Copy` from ref holder | Not tracked (only first copy) |
| Branch copy | Copy in one branch only | Not tracked (only same block) |
| Unsupported instruction | Any instruction not in the above | UNAVAILABLE for that case |

### 4.2 Missing evidence

If the MIR representation cannot distinguish a required case (e.g., ref holder copied in a different block), the analysis must return UNAVAILABLE for that borrow at that point. It must NOT assume the borrow ended.

## 5. Conflict Contract

### 5.1 Operation-by-operation boundary

| Operation | Conflict check? | How |
|-----------|----------------|-----|
| `Assign(w, Rvalue::...)` where w is not a borrow | Yes | Check all live borrows against w via `polonius::borrow_place_conflicts` |
| `Assign(w, Rvalue::Borrow(...))` | Yes (new borrow vs existing) | Check new borrow's place against all live borrows |
| `Assign(w, Rvalue::Use(_, Move(p)))` | Yes | Move from p — check if p conflicts with live borrows |
| `Drop(w, _)` | Yes | Drop destroys w — check if w conflicts with live borrows |
| `Assign(w, Rvalue::StructConstruct { fields })` | Yes | Each field move source may conflict |

### 5.2 Reuse of polonius::borrow_place_conflicts

`polonius::borrow_place_conflicts(borrow_place, write_place, borrow_kind)` checks place overlap. It does NOT check liveness. The conflict pass must:
1. Determine liveness (is borrow live at this point?).
2. If live, call `borrow_place_conflicts` to check place overlap.
3. If both true → CONFLICT.

Place overlap alone is NOT sufficient. Liveness must be established first.

### 5.3 Unresolved semantics

- Whether a shared borrow conflicts with a write to a parent place: the current polonius logic says shared + deeper write → no conflict. This is derived from Rust semantics but has not been verified against Shahin's language contract.
- Whether mutable borrow conflicts with reads (not just writes): currently conflicts with any access. This may be too conservative.

## 6. Tri-State Decision and Codegen Barrier

### 6.1 Outcomes

- **PASS:** Analysis completed. No conflict found. All borrow liveness was determinable.
- **CONFLICT:** A prohibited operation was proven to conflict with a live borrow.
- **UNAVAILABLE:** Analysis could not soundly establish either outcome.

### 6.2 Codegen barrier

```
if outcome == PASS:     proceed to codegen
if outcome == CONFLICT: emit diagnostic, exit(1), NO codegen
if outcome == UNAVAILABLE: emit diagnostic, exit(2), NO codegen
```

### 6.3 Currently verified vs intended

- **Currently verified:** The ownership gate already implements Accept/Reject/Unavailable with exit codes. The gate runs on Arena MIR.
- **Currently NOT verified:** The gate does not perform conflict checking. It only checks evidence. The conflict pass does not exist yet.
- **Intended (not yet implemented):** A conflict pass on Arena MIR that returns PASS/CONFLICT/UNAVAILABLE, integrated before codegen.

## 7. Executable Evidence Plan

### 7.1 Case 1: Nested conflict

- **Source:** `&ن.حقل.حقل` then `ن.حقل.حقل = "خ"`
- **Expected:** CONFLICT, exit 1
- **Diagnostic category:** borrow conflict (not parse/type/gate)
- **Evidence MIR reached:** BorrowData row with projection [Field(0), Field(0)]
- **Evidence checker produced result:** conflict pass, not gate
- **Evidence codegen not entered:** no output.exe, no LLVM IR
- **Status:** Source-inspected (not yet executable — no test seam)

### 7.2 Case 2: Disjoint sibling

- **Source:** `&ن.حقل.حقل` then `ن.حقل.حقل2 = "خ"`
- **Expected:** PASS, exit 0
- **Status:** Source-inspected

### 7.3 Case 3: Parent-prefix conflict

- **Source:** `&ن.حقل.حقل` then `ن.حقل = د { حقل: "خ" }`
- **Expected:** CONFLICT, exit 1
- **Status:** Source-inspected

### 7.4 Case 4: Non-overlapping lifetime

- **Source:** borrow in inner scope, write after scope ends
- **Expected:** PASS, exit 0 (if liveness proven) or UNAVAILABLE (if not)
- **Status:** Source-inspected

### 7.5 Case 5: Cross-block ref holder copy

- **Source:** `متغير س = ر` then use س, then write
- **Expected:** CONFLICT (borrow live via copy)
- **Status:** Source-inspected

### 7.6 Case 6: Branch/join

- **Source:** borrow in one branch, write in another branch, join
- **Expected:** Depends on whether borrow is live on the write's path
- **Status:** Source-inspected

### 7.7 Case 7: Loop exit

- **Source:** borrow used in loop, write after loop
- **Expected:** CONFLICT if borrow live on exit path, PASS if proven dead, UNAVAILABLE if unprovable
- **Status:** Source-inspected

## 8. Conclusion

**CONTRACT INCOMPLETE — FURTHER DESIGN REQUIRED**

The contract is well-defined (BorrowLiveAt, tri-state outcomes, fail-closed rules), but the following are not yet proven:

1. Per-instruction liveness can be computed on Arena MIR without false positives.
2. Ref holder tracking across blocks is implementable without missing copies.
3. The NllAnalyzer's approximation can be extended to provide sound per-path liveness.
4. Test fixtures can be executed without bypassing semantic validation.

The minimum next authorized implementation scope is:
1. Expose `borrow_ends` from NllAnalyzer (read-only, no logic change).
2. Add a per-instruction liveness query API.
3. Implement ref holder tracking across all blocks.
4. Add a conflict pass that uses liveness + `polonius::borrow_place_conflicts`.
5. Integrate before codegen with tri-state outcomes.

No production changes made. Design only. Stop for architectural review.
