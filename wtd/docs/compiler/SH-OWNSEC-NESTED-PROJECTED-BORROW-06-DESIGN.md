# SH-OWNSEC-NESTED-PROJECTED-BORROW-06 — Liveness and Conflict Contract Closure

## 1. Baseline

- **Branch:** `milestone/i9.3`
- **HEAD:** `df1efa21163294ed85ada81906b8ae34d5020691`
- **Working tree:** 323 modified/untracked files (pre-existing changes preserved; no Git mutations performed)

## 2. Borrow Liveness on Arena MIR

### 2.1 Available liveness/region infrastructure

**GateStateSnapshot (dataflow.rs, lines 788-830):**

```rust
pub fn from_mir(mir_functions: &[MirFunction]) -> GateStateSnapshot {
    let analysis = OwnershipAnalysis;
    for func in mir_functions {
        let cfg = func.build_cfg();
        let states = DataflowSolver::new(OwnershipAnalysis).solve(func, &cfg);
        // Function-level "may" summary: lattice JOIN over every block's IN and OUT
        ...
    }
}
```

This computes per-block borrow states (`BorrowState::Shared/Mutable/Expired/NotBorrowed`) via CFG fixpoint. It is used by the ownership gate for the snapshot, NOT for conflict checking.

**BorrowStateMap (dataflow.rs, lines 367-371):**

Projection-aware borrow-state tree. Tracks `BorrowState` per place projection. Used in the dataflow analysis, not directly queried by any conflict checker.

**BorrowData.location (mir.rs):**

Each `BorrowData` row has a `location: Location { block, statement }` pointing to the instruction that created the borrow. This is the creation point, not the liveness range.

**BorrowData.region (mir.rs):**

Each `BorrowData` has a `region: usize` (region index). This is set during borrow_check (ast_to_mir path) as `mir.borrows.len()` at creation time — a counter, not a computed lifetime.

### 2.2 Is there an authoritative liveness source?

**Partially.** The dataflow analysis computes borrow states per block, but there is no per-instruction "is this borrow live here" query API. The `BorrowState` at a block's entry/exit is a "may" summary, not a precise liveness.

**BorrowData.location** gives the creation point. To determine if a borrow is live at a write instruction, one would need to:
1. Check if the write instruction is in the same function as the borrow.
2. Check if the borrow's place conflicts with the write place (projection check).
3. Check if the borrow is still live (not expired/killed) at the write point.

Step 3 requires liveness information that is NOT directly available as a query API.

### 2.3 How branches and joins are handled

The dataflow uses CFG fixpoint with lattice join (`join_borrow`). At join points, borrow states are joined conservatively (Shared + Mutable → Mutable). Loops are handled via fixpoint iteration.

### 2.4 What happens when lifetime info is absent

If no liveness info is available, a conservative checker would assume all borrows are live (worst case). This could produce false positives (rejecting valid code where the borrow actually expired). The current system does not have this check at all.

## 3. Complete Conflict Surface

### 3.1 Operations that modify a place

| MIR Operation | Representation | Detection | Currently Covered? |
|---------------|---------------|-----------|-------------------|
| Assign to a place | `Instruction::Assign(place, rvalue)` | place is destination | No (no checker on arena MIR) |
| Move from a place | `Rvalue::Use(_, Operand::Move(_, p))` | p is source | No |
| Drop | `Instruction::Drop(place, _)` | place is destroyed | No |
| Struct construct | `Rvalue::StructConstruct { fields, .. }` | fields may move from places | No |

### 3.2 Operations that do NOT modify (reads)

| MIR Operation | Representation | Conflict? |
|---------------|---------------|-----------|
| Copy | `Rvalue::Use(_, Operand::Copy(_, p))` | No (read only) |
| Field access | `Rvalue::FieldAccess { object, .. }` | No (read only) |
| Borrow | `Rvalue::Borrow(_, _, place)` | Creates borrow, not a write |

### 3.3 Current conflict rule (polonius::borrow_place_conflicts)

File: `src/polonius.rs`, lines 2121-2160.

Handles:
- Same local required (different locals → no conflict).
- Empty projection → conflict (whole place).
- Lockstep field comparison → different fields → no conflict.
- Prefix → shared borrow + deeper write → no conflict; otherwise conflict.
- Conservative for derefs/indices → conflict.

## 4. Shared and Mutable Borrow Semantics

### 4.1 From source evidence

**BorrowKind (mir.rs):**
- `Shared`: `&` — allows reads, conflicts with writes to same place.
- `Mutable`: `&mut` — exclusive, conflicts with any access to same place.

**polonius::borrow_place_conflicts (polonius.rs:2121):**
- Shared borrow + write to same place → conflict (returns true).
- Shared borrow + write to deeper path → no conflict (returns false).
- Mutable borrow + any access to same or deeper path → conflict (returns true).
- Multiple shared borrows → compatible (no conflict between them).
- Shared + mutable → conflict.

**BorrowState join (dataflow.rs:267):**
- Shared + Mutable → Mutable (conservative).

### 4.2 Unresolved semantics

- Whether `&mut` borrows can be "downgraded" to shared after last use: UNAVAILABLE (no source evidence).
- Whether nested field borrows of the same parent are independent: PARTIALLY VERIFIED (polonius handles field-level, but gate evidence is per-place).

## 5. Corrected Acceptance Fixtures

### 5.1 Conflict fixture (corrected)

```rust
struct د { حقل: نص }
struct م { حقل: د }
دالة foo() -> عدد {
    متغير ن = م { حقل: د { حقل: "ق" } }
    متغير ر = &ن.حقل.حقل  // borrow nested field (must be live)
    ن.حقل.حقل = "خ"       // conflicting write while borrow is live
    return 0
}
```

**Expected:** Reject before codegen.
**Evidence:** exit code 1, diagnostic mentions borrow conflict, no output.exe produced.
**Proof of rejection cause:** The diagnostic must reference the borrow conflict, not a parse/type/gate error.

### 5.2 Sibling disjointness fixture (corrected)

```rust
struct د { حقل: نص, حقل2: نص }
struct م { حقل: د }
دالة foo() -> عدد {
    متغير ن = م { حقل: د { حقل: "ق", حقل2: "ر" } }
    متغير ر = &ن.حقل.حقل  // borrow nested field
    ن.حقل.حقل2 = "خ"      // write to sibling field → no conflict
    return 0
}
```

**Expected:** Accept.
**Evidence:** exit code 0, no borrow conflict diagnostic.

### 5.3 Prefix conflict fixture (corrected)

```rust
struct د { حقل: نص }
struct م { حقل: د }
دالة foo() -> عدد {
    متغير ن = م { حقل: د { حقل: "ق" } }
    متغير ر = &ن.حقل.حقل  // borrow nested field
    ن.حقل = د { حقل: "خ" }  // write to parent → prefix conflict
    return 0
}
```

**Expected:** Reject.
**Evidence:** exit code 1, diagnostic mentions borrow conflict.

### 5.4 Non-overlapping lifetime fixture (corrected)

```rust
struct د { حقل: نص }
struct م { حقل: د }
دالة foo() -> عدد {
    متغير ن = م { حقل: د { حقل: "ق" } }
    {
        متغير ر = &ن.حقل.حقل  // borrow in inner scope
    }  // borrow ends
    ن.حقل.حقل = "خ"  // write after borrow ends → no conflict
    return 0
}
```

**Expected:** Accept.
**Evidence:** exit code 0, no borrow conflict diagnostic.
**Note:** This requires accurate liveness tracking. If liveness is unavailable, the checker must not reject valid code (no false positives).

## 6. Failure and Unavailable Contract

### 6.1 Three outcomes

| Outcome | Meaning | Compiler action |
|---------|---------|----------------|
| Pass | Check completed, no conflict found | Proceed to codegen |
| Conflict | Check completed, conflict found | Reject (exit 1), no codegen |
| Unavailable | Check could not be completed | Reject (exit 2) or exit(1), no codegen |

### 6.2 Mapping to compiler decisions

```
if conflict_pass_result == Pass:
    proceed to codegen
elif conflict_pass_result == Conflict:
    emit diagnostic, exit(1)
elif conflict_pass_result == Unavailable:
    emit diagnostic "borrow conflict check unavailable", exit(2)
```

`Unavailable` must NEVER become `Accept`. The gate already treats `Unavailable` as exit(2). The conflict pass must follow the same pattern.

## 7. Architectural Recommendation

### Re-evaluation of Option B

**Can a correct checker be implemented by reusing existing structure?**

**Partially.** The conflict logic (`polonius::borrow_place_conflicts`) already handles nested projections, sibling fields, and prefix conflicts. The missing piece is **liveness tracking**: determining whether a borrow is live at a given instruction.

**Minimum additional structure needed:**
1. A per-instruction borrow liveness map: `HashMap<Location, HashSet<BorrowId>>` indicating which borrows are live at each instruction.
2. This can be derived from `BorrowData.location` (creation point) and scope/region information.
3. If scope/region info is insufficient, the checker must be conservative (assume all borrows live) → potential false positives.

**What stays out of scope:**
- Region inference changes.
- NLL integration changes.
- Unknown-type projected borrows.

## 8. Evidence Classifications

| Claim | Classification |
|-------|---------------|
| GateStateSnapshot computes borrow states per block | VERIFIED WITHIN TESTED SCOPE (source) |
| No per-instruction liveness query API exists | VERIFIED WITHIN TESTED SCOPE (source search) |
| polonius::borrow_place_conflicts handles nested projections | VERIFIED WITHIN TESTED SCOPE (source) |
| Shared/mutable borrow semantics from polonius | VERIFIED WITHIN TESTED SCOPE (source) |
| Liveness tracking for non-overlapping lifetimes | UNAVAILABLE (no per-instruction liveness API) |
| Conflict pass can be implemented with existing structure | PARTIALLY VERIFIED (conflict logic yes, liveness no) |
| Fixtures are executable | UNAVAILABLE (no test seam for internal MIR structures) |
| Fail-closed contract (Unavailable → no codegen) | VERIFIED WITHIN TESTED SCOPE (gate already does this) |

## 9. Conclusion

The conflict logic exists (`polonius::borrow_place_conflicts`), but **liveness tracking is the missing piece**. Without per-instruction borrow liveness, a conflict checker would need to be conservative (assume all borrows live), risking false positives. The minimum fix requires adding borrow liveness tracking to Arena MIR, which is a non-trivial architectural change.

No production changes made. Design only. Stop for architectural review.
