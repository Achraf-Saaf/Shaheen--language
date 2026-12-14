# SH-OWNSEC-NESTED-PROJECTED-BORROW-05 — Borrow Enforcement Contract and Repair Design

## 1. Baseline

- **Branch:** `milestone/i9.3`
- **HEAD:** `df1efa21163294ed85ada81906b8ae34d5020691`
- **Working tree:** 323 modified/untracked files (pre-existing changes preserved; no Git mutations performed)

## 2. Design Alternatives

### Option A — Adapt UnifiedBorrowChecker for Arena MIR

**Feasibility:** PARTIALLY VERIFIED.

- **MIR type compatibility:** Both paths use `MirFunction`, `Place`, `Projection`, `BorrowData`. Types are identical. No conversion needed.
- **BorrowData preservation:** Arena MIR BorrowData rows carry `place` (with full projection), `kind`, `location`, `fact`. These match the fields UnifiedBorrowChecker reads.
- **Risk:** UnifiedBorrowChecker also runs drop elaboration (line 1744), NLL (line 1747), combined dataflow (line 1750). Running these on arena MIR could produce different results than on ast_to_mir MIR, leading to conflicting diagnostics.
- **Double-checking risk:** If both paths run, diagnostics may conflict. The checker must be run on only one MIR instance.
- **Projection preservation:** Verified — `check_place_overwrites` reads `borrow.place` which carries the full projection. No information loss.
- **Liveness:** UnifiedBorrowChecker uses `mir.blocks` and `mir.borrows` for liveness. Arena MIR has both. Should work.
- **Effort:** Medium — requires ensuring the checker doesn't interfere with arena-specific constructs.

### Option B — Dedicated conflict pass on Arena MIR

**Feasibility:** VERIFIED WITHIN TESTED SCOPE.

- **Source of live borrows:** `mir.borrows` (BorrowData rows) and `Rvalue::Borrow` instructions.
- **Write/move detection:** `Instruction::Assign(place, rvalue)` where place is not a borrow. Moves via `Operand::Move`.
- **Nested projections:** Reuse `polonius::borrow_place_conflicts` (already handles multi-element projections lockstep).
- **Prefix conflicts:** Already handled by `borrow_place_conflicts` (one path is prefix of the other).
- **Disjoint siblings:** Already handled (different fields → no conflict).
- **Lifetime/non-overlapping:** Requires liveness/region information. The pass would need to track borrow lifetimes, not just presence.
- **Risk:** If lifetime tracking is simplified, could produce false positives (rejecting valid code) or false negatives.
- **Effort:** Low for conflict detection, medium for lifetime-aware checking.

### Option C — Fix AST-to-MIR nested-borrow lowering

**Feasibility:** PARTIALLY VERIFIED.

- **Impact on codegen:** None. ast_to_mir MIR is not used for codegen. Fixing the fallback would only affect diagnostics.
- **Impact on borrow checking:** If nested borrows are registered in ast_to_mir, borrow_check would run on them. But borrow_check runs on ast_to_mir MIR, not arena MIR. So arena MIR would still lack conflict checking.
- **Conclusion:** This is a complementary fix, not sufficient alone. Arena MIR still needs enforcement.

## 3. Recommendation

**Primary: Option B (Dedicated conflict pass on Arena MIR).**

Rationale:
1. Targets the MIR used for codegen directly.
2. Can reuse `polonius::borrow_place_conflicts` (consistent logic, no duplication).
3. Can be designed to run before codegen and produce a hard Reject.
4. Does not require merging two MIR pipelines (Option A's risk).
5. Complementary to Option C (fix ast_to_mir fallback for diagnostics).

**Complementary: Option C (fix ast_to_mir fallback).** This ensures diagnostics are correct but does not alone fix arena enforcement.

## 4. Enforcement Invariant

```
Before codegen:
  1. Run conflict pass on arena MIR.
  2. If any conflict → Reject (exit 1), no codegen.
  3. If check cannot run (Unavailable) → Reject (exit 1) or exit(2), no codegen.
  4. Only if check passes (no conflicts) → proceed to codegen.
```

Unavailable must never become Accept. The gate must treat `Unavailable` as a hard stop (exit 2), not a warning.

## 5. Acceptance Test Contract

### 5.1 Conflict fixture

```rust
// struct with nested fields
struct د { حقل: نص }
struct م { حقل: د }
fn foo() {
    let ن = م { حقل: د { حقل: "ق" } };
    let ر = &ن.حقل.حقل;  // borrow nested field
    ن.حقل.حقل = "خ";      // conflicting write → must Reject
}
```

Expected: gate/program rejects before codegen. Evidence: exit code 1, diagnostic mentions borrow conflict.

### 5.2 Sibling disjointness fixture

```rust
fn foo() {
    let ن = م { حقل: د { حقل: "ق" } };
    let ر = &ن.حقل.حقل;  // borrow nested field
    ن.حقل.حقل2 = "خ";    // write to sibling field → no conflict
}
```

Expected: Accept (no conflict). Evidence: exit code 0, no borrow conflict diagnostic.

### 5.3 Prefix conflict fixture

```rust
fn foo() {
    let ن = م { حقل: د { حقل: "ق" } };
    let ر = &ن.حقل.حقل;  // borrow nested field
    ن.حقل = د { حقل: "خ" };  // write to parent → conflict (prefix)
}
```

Expected: Reject. Evidence: exit code 1.

### 5.4 Non-overlapping lifetime fixture

```rust
fn foo() {
    let ن = م { حقل: د { حقل: "ق" } };
    {
        let ر = &ن.حقل.حقل;
    }  // borrow ends
    ن.حقل.حقل = "خ";  // write after borrow ends → no conflict
}
```

Expected: Accept (no conflict). Evidence: exit code 0.

### 5.5 Existing regressions

- `arena_projected_borrow_boundary` (all tests)
- `cli_drop_partial_move_multi_field` (all tests)
- `arena_nll_partial_drop_coverage` (all tests)
- `cli_drop_loss_injection` (all tests)

## 6. Files Expected in Future Implementation

| File | Reason |
|------|--------|
| `src/ownership_gate.rs` | Add conflict checking to borrow evaluation, or add new obligation |
| `src/polonius.rs` | Reuse `borrow_place_conflicts` (already handles projections) |
| `src/main.rs` | Ensure gate Reject prevents codegen (already does) |
| `src/ast_to_mir.rs` | Fix constant-zero fallback (complementary) |
| `src/mir.rs` | May need BorrowData to carry liveness (if lifetime-aware) |

## 7. Risks and Unresolved Questions

1. **Lifetime tracking:** The conflict pass needs to know when a borrow is live. Arena MIR has no explicit lifetime markers. May need to derive from scope or region inference.
2. **Shared vs mutable:** Shared borrows allow certain writes (through the parent). The pass must respect borrow kind.
3. **Performance:** Running conflict checking on all arena MIR functions adds overhead. Must be measured.
4. **False positives:** If lifetime tracking is imprecise, valid code may be rejected.

## 8. Evidence Classifications

| Claim | Classification |
|-------|---------------|
| Option A feasible (types compatible) | PARTIALLY VERIFIED (types match, but double-check risk) |
| Option B feasible (reuse polonius conflict logic) | VERIFIED WITHIN TESTED SCOPE (polonius::borrow_place_conflicts handles projections) |
| Option C sufficient alone | FAILED (arena MIR still lacks enforcement) |
| Enforcement invariant (Reject before codegen) | PARTIALLY VERIFIED (gate already exits on Reject) |
| Test fixtures executable | UNAVAILABLE (no test seam for internal MIR structures) |

## 9. Conclusion

**Recommendation: Option B (dedicated conflict pass on Arena MIR), complementary Option C.**

Option B directly targets the MIR used for codegen, reuses existing conflict logic, and can be designed to reject before codegen. Option C is complementary for diagnostics but insufficient alone.

No production changes made. Design only. Stop for architectural review.
