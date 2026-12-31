# RFC: Type System Enhancement for Shahin Compiler

**RFC ID:** T1-2026-001  
**Status:** Draft  
**Team:** Team 1 (Compiler / Language Core)  
**Date:** 2026-08-15

---

## Abstract

This RFC proposes enhancements to Shahin's Type System, Traits, and Generics to achieve production readiness. The enhancements are prioritized based on impact on language expressiveness, compiler correctness, and user ergonomics.

## Motivation

Shahin currently has a solid type system foundation but lacks critical algorithmic components for production use:

1. **Type Inference**: Users must annotate all types, reducing ergonomics
2. **Trait Solving**: Complex trait bounds cannot be resolved correctly
3. **Monomorphization**: Generic code cannot be compiled to machine code
4. **Associated Types**: Generic collections cannot be expressed properly

These gaps prevent Shahin from being used for real-world applications where type safety and ergonomics are essential.

## Proposed Changes

### Phase 1: Type Inference Engine (High Priority)

#### 1.1 Bidirectional Type Inference

**Current State**: Basic TypeVar substitution only  
**Proposed**: Implement bidirectional type inference (Hindley-Milner variant)

**Implementation Plan**:
1. Add constraint generation phase
2. Implement unification-based constraint solver
3. Add expected type propagation
4. Support local type inference in let bindings

**Example**:
```shahin
// Before: explicit types required
متغير س: عدد = 5;
متغير ص: عدد = س + 10;

// After: types inferred
متغير س = 5;
متغير ص = س + 10;
```

**Complexity**: High (requires new constraint solver)  
**Timeline**: 4-6 weeks

#### 1.2 Type Coercion System

**Current State**: No implicit conversions  
**Proposed**: Implement coercion sites and coercion hierarchy

**Implementation Plan**:
1. Define coercion hierarchy (numeric, deref, unsized)
2. Add coercion sites to type checking
3. Implement coercion insertion
4. Add coercion diagnostics

**Coercion Hierarchy**:
- Numeric: Byte → Int32 → Int64 → Float32 → Float64
- Deref: &mut T → &T, Box<T> → &T
- Unsized: [T; N] → [T]

**Complexity**: Medium  
**Timeline**: 2-3 weeks

### Phase 2: Trait System Enhancement (High Priority)

#### 2.1 Associated Type Resolution

**Current State**: Basic structure, no resolution  
**Proposed**: Full associated type projection and normalization

**Implementation Plan**:
1. Add projection syntax (`<T as Trait>::Assoc`)
2. Implement projection normalization
3. Add default type resolution
4. Support associated type equality constraints

**Example**:
```shahin
سمة مكرر {
    نوع العنصر;
    دالة التالي(&ذات) -> العنصر;
}

هيكل قائمة<ت> {
    // ...
}

تطبيق<ت> مكرر لقائمة<ت> {
    نوع العنصر = ت;
    // ...
}

// Usage
متغير عناصر: <قائمة<عدد> كمكرر>::العنصر = 5;
```

**Complexity**: Medium (trait solver extension)  
**Timeline**: 3-4 weeks

#### 2.2 Trait Solver Integration

**Current State**: Basic trait checking  
**Proposed**: Integrate Chalk trait solver or implement equivalent

**Options**:
1. **Option A**: Integrate Chalk (Rust's trait solver)
   - Pros: Battle-tested, feature-complete
   - Cons: External dependency, complex integration
   
2. **Option B**: Implement simplified trait solver
   - Pros: Full control, simpler integration
   - Cons: Limited features, maintenance burden

**Recommendation**: Option B (simplified solver) for MVP, consider Chalk for v2

**Complexity**: Very High (if implementing from scratch)  
**Timeline**: 8-12 weeks

#### 2.3 Higher-Ranked Trait Bounds (HRTB)

**Current State**: None  
**Proposed**: Support `for<'a>` syntax for lifetime-polymorphic bounds

**Implementation Plan**:
1. Add HRTB syntax to parser
2. Extend trait checker to handle HRTB
3. Add lifetime binder for HRTB
4. Support HRTB in where clauses

**Example**:
```shahin
// Higher-ranked closure type
نوع دالة_إغلاق = for<'a> دالة(&'a عدد) -> &'a عدد;
```

**Complexity**: High  
**Timeline**: 4-6 weeks

### Phase 3: Generics System Enhancement (High Priority)

#### 3.1 Monomorphization

**Current State**: Incomplete  
**Proposed**: Full monomorphization pass with code generation

**Implementation Plan**:
1. Add monomorphization collector
2. Implement instantiation deduplication
3. Generate monomorphized functions
4. Add cross-crate instantiation support

**Architecture**:
```
Generic Function
    ↓
Instantiation Requests (collected during type checking)
    ↓
Monomorphization Pass
    ↓
Deduplication (by TypeId)
    ↓
Code Generation (MIR → LLVM)
```

**Complexity**: High (MIR/LLVM integration)  
**Timeline**: 6-8 weeks

#### 3.2 Generic Specialization

**Current State**: None  
**Proposed**: Generic-to-specialized optimization

**Implementation Plan**:
1. Add specialization candidates detection
2. Implement specialization selection
3. Generate specialized versions
4. Add specialization diagnostics

**Example**:
```shahin
تطبيق<ت: قابل_للطباعة> قابل_للطباعة لقائمة<ت> {
    دالة اطبع(&ذات) {
        لكل عنصر في ذات.عناصر {
            اطبع(عنصر); // Generic call
        }
    }
}

تطبيق قابل_للطباعة لقائمة<عدد> {
    دالة اطبع(&ذات) {
        لكل عنصر في ذات.عناصر {
            اطبع_عدد(عنصر); // Specialized call
        }
    }
}
```

**Complexity**: High  
**Timeline**: 4-6 weeks

### Phase 4: Advanced Type Features (Medium Priority)

#### 4.1 Variance

**Current State**: None  
**Proposed**: Full variance tracking for generic types

**Implementation Plan**:
1. Add variance annotations (covariant, contravariant, invariant)
2. Implement variance inference
3. Add variance checking
4. Support variance in lifetime subtyping

**Example**:
```shahin
هيكل صندوق<ت: متباين> { // Contravariant
    قيمة: ت,
}
```

**Complexity**: Medium  
**Timeline**: 3-4 weeks

#### 4.2 Const Generics

**Current State**: Basic array size only  
**Proposed**: Full const generic support

**Implementation Plan**:
1. Add const generic parameters
2. Implement const eval in type context
3. Support const generic functions
4. Add const generic bounds

**Example**:
```shahin
هيكل مصفوفة_ثابتة<ت، ثابت ن: عدد> {
    بيانات: [ت; ن],
}
```

**Complexity**: Medium  
**Timeline**: 4-5 weeks

#### 4.3 Trait Objects

**Current State**: Basic structure  
**Proposed**: Full trait object implementation

**Implementation Plan**:
1. Implement object safety checking
2. Generate vtables
3. Add dynamic dispatch
4. Support trait object upcasting

**Example**:
```shahin
سمة قابل_للطباعة {
    دالة اطبع(&ذات);
}

دالة عرض(كائن: dyn قابل_للطباعة) {
    كائن.اطبع();
}
```

**Complexity**: High  
**Timeline**: 6-8 weeks

## Implementation Timeline

### Phase 1 (Weeks 1-8)
- Week 1-2: Type inference design
- Week 3-6: Type inference implementation
- Week 7-8: Type coercion system

### Phase 2 (Weeks 9-20)
- Week 9-12: Associated type resolution
- Week 13-20: Trait solver (simplified)

### Phase 3 (Weeks 21-32)
- Week 21-26: Monomorphization
- Week 27-32: Generic specialization

### Phase 4 (Weeks 33-48)
- Week 33-36: Variance
- Week 37-41: Const generics
- Week 42-48: Trait objects

## Risks and Mitigations

### Risk 1: Trait Solver Complexity
**Risk**: Implementing a full trait solver is extremely complex  
**Mitigation**: Start with simplified solver, consider Chalk integration later

### Risk 2: Monomorphization Code Bloat
**Risk**: Monomorphization can cause significant code bloat  
**Mitigation**: Implement deduplication and consider LTO

### Risk 3: Breaking Changes
**Risk**: Type inference may change type inference behavior  
**Mitigation**: Add type annotation mode for migration

### Risk 4: Performance Impact
**Risk**: Complex type checking may slow compilation  
**Mitigation**: Profile and optimize critical paths

## Alternatives Considered

### Alternative 1: Integrate Chalk Immediately
**Pros**: Battle-tested, feature-complete  
**Cons**: Complex integration, external dependency  
**Decision**: Deferred to v2, use simplified solver for MVP

### Alternative 2: Skip Type Inference
**Pros**: Simpler implementation  
**Cons**: Poor ergonomics, not production-ready  
**Decision**: Type inference is essential for MVP

### Alternative 3: Skip Monomorphization
**Pros**: Simpler implementation  
**Cons**: Generic code cannot run  
**Decision**: Monomorphization is essential for MVP

## Testing Strategy

### Unit Tests
- Type inference constraint generation
- Unification algorithm
- Trait solver obligations
- Monomorphization deduplication

### Integration Tests
- Full type inference scenarios
- Complex trait bounds
- Generic function compilation
- Associated type projection

### Regression Tests
- Ensure existing tests pass
- Add tests for new features
- Performance benchmarks

## Open Questions

1. Should we integrate Chalk or implement a simplified solver?
2. What should be the default type inference mode?
3. How should we handle monomorphization code bloat?
4. Should we support negative trait bounds?

## References

- Rust Type System: https://doc.rust-lang.org/reference/types.html
- Chalk Trait Solver: https://github.com/rust-lang/chalk
- Hindley-Milner Type Inference: https://en.wikipedia.org/wiki/Hindley%E2%80%93Milner_type_system
