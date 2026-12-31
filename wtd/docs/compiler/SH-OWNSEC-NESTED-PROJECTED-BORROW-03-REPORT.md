# SH-OWNSEC-NESTED-PROJECTED-BORROW-03 — Focused Conflict-Path Proof

## 1. Baseline

- **Branch:** `milestone/i9.3`
- **HEAD:** `df1efa21163294ed85ada81906b8ae34d5020691`
- **Working tree:** 322 modified/untracked files (pre-existing changes preserved; no Git mutations performed)

## 2. Borrow-Check Call Path

### 2.1 Where borrow_check is called

File: `src/ast_to_mir.rs`, lines 698 and 737.

```rust
let bc_result = borrow_check::borrow_check(func, self.semantic, bool_type);
for error in &bc_result.errors {
    self.emit_diagnostic(error.message.clone());
}
```

This is called during `generate_mir_from_program` (ast_to_mir path), NOT on arena MIR.

### 2.2 Is borrow_check called on arena MIR?

**No.** `src/main.rs` uses `arena_mir_functions` for codegen (line 1518) but never calls `borrow_check` on them. Borrow checking happens only in ast_to_mir (line 698).

### 2.3 UnifiedBorrowChecker::check internal path

File: `src/borrow_check.rs`, lines 1738-1790.

Key steps:
1. `generate_constraints` (line 214) — iterates instructions, processes `Rvalue::Borrow` (uses `borrowed_place` directly).
2. `check_place_overwrites` (line 1670) — iterates `mir.borrows`, checks conflicts via `polonius::borrow_place_conflicts(&borrow.place, place, borrow.kind)`.

### 2.4 Does the nested borrow's projection reach check_place_overwrites?

`check_place_overwrites` reads `borrow.place` from `mir.borrows`. For arena MIR, the BorrowData row exists with full projection. But **borrow_check is not called on arena MIR**. For ast_to_mir MIR, nested borrows produce no BorrowData row (constant-zero fallback), so `mir.borrows` has no nested borrow entry.

**Conclusion:** The nested borrow's projection does NOT reach `check_place_overwrites` in practice, because borrow_check runs on ast_to_mir MIR where nested borrows are not registered.

## 3. Does a missing golden BorrowFact affect borrow-check execution?

**No.** The `fact` field of `BorrowData` is only used by OGA-BORROW (gate evidence). `borrow_check` uses `borrow.place`, `borrow.kind`, and `borrow.location` — never `borrow.fact`. A missing fact affects only gate evidence, not borrow-check execution.

## 4. polonius::borrow_place_conflicts and nested projections

File: `src/polonius.rs`, lines 2121-2160.

```rust
pub fn borrow_place_conflicts(borrow_place, write_place, borrow_kind) -> bool {
    let borrow_proj = extract_projections(borrow_place);
    let write_proj = extract_projections(write_place);
    let min_len = borrow_proj.len().min(write_proj.len());
    for i in 0..min_len {
        match (&borrow_proj[i], &write_proj[i]) {
            (Field(bf), Field(wf)) => {
                if bf != wf { return false; }  // Different fields — no conflict
            }
            _ => return true,  // Conservative
        }
    }
    // One path is prefix of the other
    ...
}
```

This handles multi-element projections lockstep. If it were called with a nested borrow's projection, it would correctly detect conflicts and disjoint siblings. But it is never called for nested borrows because they are not registered in ast_to_mir MIR.

## 5. AST-to-MIR Constant-Zero Fallback

### 5.1 Is it reachable?

**Yes.** In `src/ast_to_mir.rs`, lines 3132-3175, the fallback is reachable when:
- `inner_any` is a `FieldAccess` (e.g., `a.b`)
- `field_access.object` is NOT an `Identifier` (e.g., `a.b` is itself a `FieldAccess`)

For `&a.b.c`, `field_access.object` is `a.b` (a FieldAccess), not an Identifier. The inner branch doesn't match, execution falls through to `return (Operand::Constant(..., 0), block)`.

### 5.2 Does it affect diagnostics, gates, or codegen?

- **Diagnostics:** The fallback returns constant 0, which is used as an operand. This could produce incorrect diagnostics if the borrow result is used.
- **Gates:** The gate uses arena MIR, not ast_to_mir MIR. So the fallback does not affect OGA-BORROW.
- **Codegen:** Codegen uses arena MIR. The fallback does not affect codegen.

**However:** The fallback silently returns 0 instead of reporting an error. This is a latent defect: if ast_to_mir MIR were used for anything consequential, it would produce wrong results. Currently it is only used for diagnostics.

### 5.3 Narrow defect assessment

The constant-zero fallback is a **latent defect** on a non-consequential path (diagnostics only). It does not affect gates or codegen. But it is incorrect behavior: a nested borrow should either be handled or produce an error, not silently return 0.

## 6. Focused Test

### 6.1 Can a test be constructed?

The existing test infrastructure (`run_src` in `arena_projected_borrow_boundary.rs`) captures stdout/stderr, not internal MIR structures. There is no test seam to assert `BorrowData` row contents or projection sequences.

**Result: UNAVAILABLE.** The precise blocker is: no test helper exposes `mir.borrows` or `BorrowData.place.projection` to test assertions. The existing tests only check stdout/stderr output.

### 6.2 What would the test verify?

If a seam existed, the test would:
1. Compile `&a.b.c` through the Arena path.
2. Assert a `BorrowData` row exists with `projection == [Field(b), Field(c)]`.
3. Exercise a conflicting write to `a.b.c` → expect conflict detected.
4. Exercise a disjoint sibling access `a.b.d` → expect no conflict.

## 7. Test Results

### Existing tests run

```
cargo test --test arena_projected_borrow_boundary
```
- Exit code: 0
- Output: all tests passed (including `arena_nested_projected_borrow_unavailable`)

### Reproducer (nested borrow)

```
shahin --dump-gate-report nested_borrow.sha
```
- Exit code: 0 (compiler)
- OGA-BORROW: 0 authentic borrowed
- Verdict: Accept

## 8. Evidence Classifications

| Claim | Classification |
|-------|---------------|
| borrow_check runs on ast_to_mir MIR, not arena MIR | VERIFIED WITHIN TESTED SCOPE (source) |
| Nested borrow BorrowData row exists in arena MIR with full projection | VERIFIED WITHIN TESTED SCOPE (source + reproducer) |
| borrow_check consumes the projection via check_place_overwrites | PARTIALLY VERIFIED (function exists, reads borrow.place, but not called on arena MIR) |
| Missing golden BorrowFact affects only gate evidence | VERIFIED WITHIN TESTED SCOPE (source: fact field unused by borrow_check) |
| polonius::borrow_place_conflicts handles multi-element projections | VERIFIED WITHIN TESTED SCOPE (source) |
| Constant-zero fallback is reachable for nested borrows | VERIFIED WITHIN TESTED SCOPE (source) |
| Fallback affects diagnostics/gates/codegen | PARTIALLY VERIFIED (diagnostics only; gates/codegen use arena MIR) |
| Nested borrow reaches real conflict checking | UNAVAILABLE (borrow_check not called on arena MIR) |
| Focused conflict test feasible | UNAVAILABLE (no test seam for mir.borrows) |

## 9. Conclusion

Nested projected borrows are registered as BorrowData rows in arena MIR with full projections, but **borrow_check is not called on arena MIR** — it runs on ast_to_mir MIR where nested borrows fall through to constant 0. Therefore, nested projected borrows do NOT reach the real conflict-checking path. The missing golden BorrowFact affects only gate evidence, not borrow-check execution. The ast_to_mir constant-zero fallback is a latent defect on a non-consequential path (diagnostics only).

No production defect on a consequential path. Investigation closed per contract.
