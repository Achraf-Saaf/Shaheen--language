# T1 Type-System Foundation Gate

**Gate ID:** T1-GATE-2026-001  
**Status:** In Progress  
**Team:** Team 1 (Compiler / Language Core)  
**Date:** 2026-08-16

---

## Purpose

This gate establishes the architectural foundation for Type System enhancements before implementation begins. It ensures that Type Inference, Trait Solver, Generics, and MIR are properly integrated with Canonical Type Identity as the central node.

## Gate Criteria

Before Phase 1 (Type Inference) implementation can begin, Team 1 must answer:

1. **How does Shahin represent unknown types?**
2. **How do constraints work?**
3. **How does Type Inference interact with Traits?**
4. **How do resolved types transition to MIR?**
5. **Probe Matrix validation (I1-I10)**
6. **Verification: No Type Inference leakage to MIR/LLVM**

---

## 1. Unknown Type Representation

### Question
How does Shahin represent unknown types during inference?

### Current State
```rust
// src/semantic/mod.rs
pub enum ShahinType {
    TypeVar(usize),  // Type variable for inference
    // ...
}
```

### Proposed Architecture: TyVar with Constraints

**Example:**
```shahin
متغير س = 10
// → س: TyVar(α)
// → constraint: α = عدد
// → resolved: س: عدد
```

**Rationale:**
1. **Bidirectional Inference**: TyVar enables both forward and backward inference
2. **Constraint Solving**: Constraints can be accumulated and solved in a single pass
3. **Error Reporting**: TyVar provides better error context when inference fails
4. **Integration**: TyVar integrates with existing TypeVar(usize) representation

---

## 2. Constraint System

### Example
```shahin
دالة جمع(س, ص)
    ارجع س + ص
نهاية
```

### Proposed Constraint Flow

**Step 1: Generate Constraints**
```
س: TyVar(α)
ص: TyVar(β)
س + ص: constraint(α = عدد, β = عدد)
ارجع: constraint(α = β)
```

**Step 2: Solve Constraints**
```
α = عدد
β = عدد
α = β  →  عدد = number (satisfied)
```

**Step 3: Resolve Types**
```
س: عدد
ص: عدد
ارجع: عدد
```

### Constraint Categories

1. **Equality Constraints**: `α = β`
2. **Trait Constraints**: `α: Trait`
3. **Lifetime Constraints**: `'a: 'b`
4. **Coercion Constraints**: `α coerces_to β`

---

## 3. Type Inference + Traits Integration

### Example
```shahin
دالة اطبع_شيء<T: قابل_للطباعة>(س: T)
    اطبع(س)
نهاية

متغير س = 5
اطبع_شيء(س)
```

### Proposed Integration

**Step 1: Infer Type**
```
س: TyVar(α)
اطبع_شيء(س): constraint(T = α)
```

**Step 2: Add Trait Constraint**
```
constraint(T: قابل_للطباعة)
→ constraint(α: قابل_للطباعة)
```

**Step 3: Solve with Trait Checker**
```
α = عدد
check: عدد implements قابل_للطباعة? → true
```

**Step 4: Final Resolution**
```
س: عدد
اطبع_شيء<عدد>(س)
```

---

## 4. Type Transition to MIR

### Architecture

```
AST/Arena
    ↓
Type Inference (with constraints)
    ↓
Canonical Type Resolution (TypeId-based)
    ↓
MIR (typed, canonical, execution-independent)
    ↓
LLVM / VM
```

### Key Principle
**MIR must be typed, canonical, and execution-independent.**

### Implementation

```rust
// Type resolution phase
pub fn resolve_to_canonical(
    inferred: HashMap<usize, ShahinType>,
    arena: &SemanticArena,
) -> HashMap<NodeId, TypeId> {
    let mut resolved = HashMap::new();
    
    for (node_id, shahin_type) in inferred {
        let type_id = arena.intern_type(shahin_type.to_arena_kind());
        resolved.insert(node_id, type_id);
    }
    
    resolved
}

// MIR generation uses TypeId only
pub fn generate_mir(
    arena: &SemanticArena,
    type_ids: &HashMap<NodeId, TypeId>,
) -> MirBody {
    // MIR nodes reference TypeId, not ShahinType
    // No type inference logic in MIR generation
}
```

---

## 5. Probe Matrix

### Test Cases

| ID | Example | Expected Type | Constraints | Final Canonical Type | MIR Type |
|----|---------|---------------|-------------|---------------------|----------|
| I1 | `متغير س = 5` | `عدد` | `α = عدد` | `TypeId(عدد)` | `i64` |
| I2 | `متغير س = 5 + 10` | `عدد` | `α = عدد, β = عدد` | `TypeId(عدد)` | `i64` |
| I3 | `generic<T>(x: T)` | `TyVar(α)` | `T = α` | `TypeId(T)` | generic param |
| I4 | `nested<T, U>(x: Pair<T, U>)` | `TyVar(α), TyVar(β)` | `T = α, U = β` | `TypeId(T), TypeId(U)` | 2 params |
| I5 | `generic<T: Trait>(x: T)` | `TyVar(α)` | `T = α, α: Trait` | `TypeId(T)` | generic + bound |
| I6 | `associated type` | `AssocType` | projection | `TypeId(Assoc)` | projected |
| I7 | `generic struct` | `Struct<T>` | `T = α` | `TypeId(Struct<α>)` | generic struct |
| I8 | `generic enum` | `Enum<T>` | `T = α` | `TypeId(Enum<α>)` | generic enum |
| I9 | `generic return` | `TyVar(α)` | `α = return_type` | `TypeId(α)` | resolved |
| I10 | `recursive generic` | `TyVar(α)` | `α = α` (cycle) | error | error |

---

## 6. No Leakage Verification

### Verification Checklist

- [ ] MIR generation uses TypeId only (no ShahinType)
- [ ] MIR generation has no TypeVar
- [ ] MIR generation has no constraint solving
- [ ] MIR generation has no unification
- [ ] LLVM backend uses TypeId only
- [ ] LLVM backend has no type inference
- [ ] Type inference phase is self-contained

### Architecture Diagram

```
┌─────────────────────────────────────────┐
│         Type Inference Phase           │
│  (TyVar, Constraints, Unification)     │
└──────────────┬──────────────────────────┘
               │
               ↓ resolves to
┌─────────────────────────────────────────┐
│      Canonical Type Resolution          │
│         (TypeId only)                   │
└──────────────┬──────────────────────────┘
               │
               ↓ passes to
┌─────────────────────────────────────────┐
│           MIR Generation                │
│  (No TypeVar, No Constraints)           │
└──────────────┬──────────────────────────┘
               │
               ↓ passes to
┌─────────────────────────────────────────┐
│          LLVM Backend                   │
│  (No Type Inference)                    │
└─────────────────────────────────────────┘
```

---

## Gate Success Criteria

T1-Gate is considered successful when:

1. ✅ Unknown type representation is designed (TyVar with constraints)
2. ✅ Constraint system architecture is defined
3. ✅ Type Inference + Traits integration is specified
4. ✅ Type transition to MIR is architected (TypeId-based)
5. ✅ Probe Matrix (I1-I10) is implemented and passing
6. ✅ No leakage verification is implemented and passing

## Next Steps

After T1-Gate success:

1. **Phase 1**: Implement Type Inference (4-6 weeks)
2. **Phase 2**: Implement Trait Solver (8-12 weeks)
3. **Phase 3**: Implement Associated Types (3-4 weeks)
4. **Phase 4**: Implement Monomorphization (6-8 weeks)

## Deferred Features

The following features are intentionally deferred to post-MVP:

- Const Generics (P3)
- Variance (P2)
- Trait Objects (P2)
- Higher-Kinded Types (P2)
