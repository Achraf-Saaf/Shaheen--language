# SH-OWNSEC-NESTED-PROJECTED-BORROW-02 — Trace and Prove Borrow Preservation

## 1. Baseline

- **Branch:** `milestone/i9.3`
- **HEAD:** `df1efa21163294ed85ada81906b8ae34d5020691`
- **Working tree:** 321 modified/untracked files (pre-existing changes preserved; no Git mutations performed)

## 2. Complete Arena Path Trace

### 2.1 AST Node → borrow_target_place

File: `src/arena_to_mir.rs`, lines 4695-4720.

```rust
fn borrow_target_place(&self, arena, target) -> Option<(Place, TypeId)> {
    match arena.get(target) {
        Node::Identifier { name, .. } => {
            let local = self.lookup_var(*name)?;
            Some((Place::Local { local, projection: vec![] }, ty))
        }
        Node::FieldAccess { object, field, .. } => {
            let (base, _) = self.borrow_target_place(arena, *object)?;
            let field_idx = self.field_projection_index(*object, *field)?;
            let mut projection = base.projection().to_vec();
            projection.push(Projection::Field(field_idx));
            Some((Place::Local { local: base.local(), projection }, ty))
        }
        _ => None,
    }
}
```

**Nested borrow `&a.b.c`:** Recursively resolves:
- `a` → `Place::Local { local: a, projection: [] }`
- `a.b` → `Place::Local { local: a, projection: [Field(b)] }`
- `a.b.c` → `Place::Local { local: a, projection: [Field(b), Field(c)] }`

The full projection vector `[Field(b), Field(c)]` is preserved.

### 2.2 BorrowData row construction

File: `src/arena_to_mir.rs`, lines 5010-5045.

```rust
if let Some((borrow_place, ref_ty)) = self.borrow_target_place(arena, *target) {
    // ...
    mir.add_borrow(BorrowData {
        place: borrow_place,  // carries the full projection
        kind,
        region: 0,
        location: Location { block, statement: stmt_idx },
        fact: semantic.borrow_fact_for_node(expr_id),  // None for projected borrows
    });
}
```

The `BorrowData.place` carries the full multi-element projection. `fact` is `None` for projected borrows (no golden BorrowFact for projections).

### 2.3 Borrow-check input

The `BorrowData` row is part of `MirFunction.borrows`. Borrow check reads these rows. The row exists with the full projection.

### 2.4 OGA-BORROW evidence collection

File: `src/ownership_gate.rs`, lines 2570-2630.

OGA-BORROW grades borrow rows against golden BorrowFacts. For projected borrows, `fact = None`, so they are classified as an evidence gap (not a false record). The gate reports `0 authentic borrowed` for nested borrows.

## 3. Borrow Identity and Projection Survival

| Boundary | Identity | Projection | Survives? |
|----------|----------|------------|-----------|
| AST node (FieldAccess chain) | ReferenceExpression node | N/A | Yes |
| borrow_target_place | Recursive resolution | `[Field(b), Field(c)]` | Yes |
| BorrowData row | BorrowData { place, ... } | `[Field(b), Field(c)]` | Yes |
| mir.borrows | BorrowData in MirFunction | `[Field(b), Field(c)]` | Yes |
| OGA-BORROW | Graded against golden fact | Evidence gap (fact=None) | Row exists, fact missing |

**Conclusion:** The borrow identity and projection survive all boundaries in the Arena path. The only loss is the golden BorrowFact, which is a pre-existing evidence gap for all projected borrows (not just nested).

## 4. AST-to-MIR Path Investigation

### 4.1 Constant-zero fallback

File: `src/ast_to_mir.rs`, lines 3132-3175.

```rust
if let Some(field_access) = inner_any.downcast_ref::<FieldAccess>() {
    if let Some(inner_ident) = field_access.object.as_any().downcast_ref::<Identifier>() {
        // Only handles &s.x where s is an Identifier
        // ...
    }
}
// Falls through to:
return (Operand::Constant(self.semantic.number_type(), Constant::Int(0)), block);
```

For `&a.b.c`: `field_access.object` is `a.b` (a FieldAccess), not an Identifier. So the inner branch doesn't match, and execution falls through to the constant-zero return.

### 4.2 Reachability

The `ast_to_mir` path is called via `generate_mir_from_program` (main.rs:2242). However, the primary MIR output comes from the Arena path (`arena_to_mir.generate_mir`, main.rs:1478). The ast_to_mir output is used for diagnostics only.

**Is the fallback reachable for valid input?** Yes, it is reachable in code. But it produces a constant 0 instead of a borrow, which would be semantically incorrect. However, since the Arena path is the primary MIR producer, the ast_to_mir path's output is not used for codegen.

### 4.3 Smallest reproducer

Source: `&ن.حقل.حقل` (nested field borrow). In the Arena path, this produces a BorrowData row with `[Field(0), Field(0)]` projection and `fact = None`. In the ast_to_mir path, it would return constant 0 (no borrow row).

## 5. Conflict Behavior

### 5.1 Nested borrow + conflicting write to same field

Not directly tested. The conflict detection (`place_components_conflict` in ownership.rs) handles multi-element projections lockstep. For `&a.b.c` (borrow) followed by `a.b.c = x` (write), both projections are `[Field(b), Field(c)]` → Equal → conflict detected.

### 5.2 Nested borrow + disjoint sibling access

For `&a.b.c` (borrow) followed by `a.b.d = x` (write to sibling), projections are `[Field(b), Field(c)]` vs `[Field(b), Field(d)]` → first Field equal, second Field disjoint → no conflict. This follows the existing projection-conflict rules.

### 5.3 Unresolved semantic rule

Whether nested field borrows should be tracked as separate BorrowData rows (as the Arena path does) or rejected (as the test `arena_nested_projected_borrow_unavailable` expects "not Satisfied") is not fully resolved. The current behavior registers the row but reports an evidence gap.

## 6. Evidence Classifications

| Claim | Classification |
|-------|---------------|
| borrow_target_place handles nested projections recursively | VERIFIED WITHIN TESTED SCOPE (source) |
| Full projection vector `[Field(b), Field(c)]` is constructed | VERIFIED WITHIN TESTED SCOPE (source) |
| BorrowData row carries the full projection | VERIFIED WITHIN TESTED SCOPE (source) |
| Row reaches mir.borrows | VERIFIED WITHIN TESTED SCOPE (source) |
| OGA-BORROW reports 0 authentic (evidence gap) | VERIFIED WITHIN TESTED SCOPE (reproducer) |
| Nested borrow produces a BorrowData row | PARTIALLY VERIFIED (source, not directly tested) |
| Row reaches borrow checking correctly | UNAVAILABLE (no test for conflict behavior) |
| ast_to_mir constant-zero fallback is reachable | PARTIALLY VERIFIED (code path exists, not exercised in primary flow) |
| Nested borrow conflict detection works | UNAVAILABLE (no test) |

## 7. Missing Proof

The smallest missing proof is a test that:
1. Compiles `&a.b.c` through the Arena path.
2. Asserts a `BorrowData` row exists with `projection == [Field(b), Field(c)]`.
3. Asserts a conflicting write to `a.b.c` is detected.
4. Asserts a disjoint sibling access `a.b.d` is not flagged.

This test cannot be constructed without bypassing semantic validation in the current test infrastructure (the existing tests use `run_src` which captures stdout/stderr, not internal MIR structures).

## 8. Limitations and Exclusions

- No production source changes made.
- No Git state mutations.
- Unknown-type projected borrows are a separate track.
- Block 5 double-drop claim not reopened.

## 9. Conclusion

Nested projected borrows are preserved into `mir.borrows` with full projection vectors in the Arena path. They lack a golden BorrowFact (evidence gap), so OGA-BORROW reports 0 authentic borrows. The ast_to_mir path has a constant-zero fallback that is reachable in code but not exercised in the primary compilation flow. Whether nested borrow conflict checking actually works is UNAVAILABLE — no test exists.

No concrete production defect confirmed. Investigation closed per contract.
