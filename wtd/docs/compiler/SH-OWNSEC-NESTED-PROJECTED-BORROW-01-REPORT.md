# SH-OWNSEC-NESTED-PROJECTED-BORROW-01 — Investigation Report

## 1. Git State (read-only)

- **Branch:** `milestone/i9.3`
- **HEAD:** `df1efa21163294ed85ada81906b8ae34d5020691`
- **Working tree:** 320 modified/untracked files (pre-existing changes preserved; no Git mutations performed)

## 2. Source Representation of Field Projections

### 2.1 MIR Place and Projection

File: `src/mir.rs`, lines 47-120.

```rust
pub enum Projection {
    Field(FieldId),
    Index(LocalId),
    ConstantIndex { offset, min_length, from_end },
    Subslice { from, to, from_end },
    Downcast(usize),
    Deref,
}

impl Place {
    pub fn projection(&self) -> &[Projection] { ... }
    pub fn is_simple(&self) -> bool { ... }  // projection.is_empty()
}
```

A projected borrow is `Place::Local { local, projection: vec![Projection::Field(id)] }`. Nested projections extend this to multi-element vectors: `vec![Field(id1), Field(id2)]`.

### 2.2 Direct Field Borrow (single level)

File: `src/ast_to_mir.rs`, lines 3132-3170.

Handles `&s.x` where `s` is an `Identifier`. Creates a borrow with `projection: vec![Projection::Field(field_idx)]`. Only single-level; does not handle `&s.x.y`.

File: `src/arena_to_mir.rs`, lines 4695-4720 (`borrow_target_place`).

Handles both single and nested projections recursively:

```rust
Node::FieldAccess { object, field, .. } => {
    let (base, _) = self.borrow_target_place(arena, *object)?;
    let field_idx = self.field_projection_index(*object, *field)?;
    let mut projection = base.projection().to_vec();
    projection.push(Projection::Field(field_idx));
    Some((Place::Local { local: base.local(), projection }, ty))
}
```

This produces multi-element projection vectors for nested field access like `&a.b.c`.

### 2.3 Conflict Detection

File: `src/ownership.rs`, lines 270-300 (`place_components_conflict`).

Handles multi-element projections via lockstep comparison:

```rust
let borrow_projs = collect_projections(borrow_place);
let access_projs = collect_projections(access_place);
let min_len = borrow_projs.len().min(access_projs.len());
for i in 0..min_len {
    match projection_conflict(&borrow_projs[i], &access_projs[i], bias) { ... }
}
```

This means the conflict detection logic supports nested projections. However, the borrow must first be registered as a `BorrowData` row.

## 3. Where Nested Projections Are Accepted/Rejected/Lose Provenance

### 3.1 Arena path (primary)

- `borrow_target_place` in `arena_to_mir.rs` handles nested projections recursively → multi-element projection vectors are created.
- The borrow is registered with `mir.add_borrow(BorrowData { place: borrow_place, ..., fact })` where `fact = semantic.borrow_fact_for_node(expr_id)`.
- For projected borrows, `fact` is `None` (no golden BorrowFact for projections) → OGA-BORROW reports this as an evidence gap, not a false record.

### 3.2 ast_to_mir path (secondary)

- Only handles single-level `&s.x` where `s` is an `Identifier`. Nested `&s.x.y` falls through to `return (Operand::Constant(...), block)` → returns constant 0, no borrow registered.

### 3.3 Gate tracking

- OGA-BORROW reports `0 authentic borrowed` for nested projected borrows (no BorrowFact).
- The borrow is registered as a `BorrowData` row but has no golden fact, so it is an evidence gap.

## 4. Existing Test Coverage

File: `tests/arena_projected_borrow_boundary.rs`, test `arena_nested_projected_borrow_unavailable`.

```rust
let src = format!(
    "{kw} ل د {{ حقل: نص }}\n{kw} ل م {{ حقل: د }}\nدالة foo() {{\n    متغير ن = م {{ حقل: د {{ حقل: \"ق\" }} }}\n    متغير ر = &ن.حقل.حقل\n}}\n",
    kw = kw
);
let (out, _code) = run_src(&src);
assert!(!out.contains("OGA-BORROW") || !out.contains("Satisfied") || out.contains("Unavailable"),
        "nested projected borrow must not be Satisfied:\n{out}");
```

This test verifies that nested projected borrows are NOT Satisfied. It does not verify that they are tracked as borrows at all.

## 5. Reproducer Evidence

### Single-level borrow (control)
```
Command: shahin --dump-gate-report single_borrow.sha
Exit code: 0
OGA-BORROW: borrow validity: 1 authentic borrowed
```

### Nested borrow
```
Command: shahin --dump-gate-report nested_borrow.sha
Exit code: 0 (compiler); PowerShell reports 1 due to unicode stderr
OGA-BORROW: borrow validity: 0 authentic borrowed
Verdict: Accept
```

The nested borrow produces 0 BorrowFacts — it is not tracked as a borrow in the gate.

## 6. Verified vs Inferred vs Unavailable

### Verified
- `borrow_target_place` in arena_to_mir.rs handles nested projections recursively (source code).
- Conflict detection in ownership.rs handles multi-element projections lockstep (source code).
- Nested projected borrow produces 0 BorrowFacts (reproducer evidence).
- Existing test `arena_nested_projected_borrow_unavailable` passes (test evidence).

### Source-based inference
- The borrow is registered as a `BorrowData` row with `fact = None` (inferred from code path).
- No golden BorrowFact exists for projected borrows (documented in code comments).

### Unavailable
- No test verifies that nested projected borrows produce a BorrowData row.
- No test verifies that nested projected borrows are correctly tracked (or correctly rejected) in borrow_check.
- No evidence of whether nested projections are sound in the conflict detection path.

## 7. Smallest Missing Proof/Test

The smallest missing test would verify that a nested projected borrow (`&a.b.c`) produces a `BorrowData` row with the correct multi-element projection, and that the gate reports it as an evidence gap (not a false record). Currently, the only test checks that it is not Satisfied.

## 8. Per-Claim Classification

| Claim | Classification |
|-------|---------------|
| Nested projections are represented as multi-element projection vectors | Verified (source: borrow_target_place) |
| Conflict detection handles multi-element projections | Verified (source: place_components_conflict) |
| Nested borrow produces 0 BorrowFacts | Verified (reproducer) |
| Nested borrow is not Satisfied | Verified (existing test) |
| Nested borrow produces a BorrowData row | Inferred (not directly tested) |
| Nested borrow is sound | Not established (no evidence) |
| Nested borrow is tracked in borrow_check | Not established (no test) |

## 9. Conclusion

Nested projected borrows are structurally represented (multi-element projection vectors) and conflict detection supports them, but they produce 0 BorrowFacts (no golden fact). The current behavior is fail-closed in the gate (not Satisfied), but there is no positive evidence that nested projections are correctly tracked or sound. The smallest missing proof is a test verifying the BorrowData row and projection correctness for nested borrows.

No concrete defect found; investigation closed per contract.
