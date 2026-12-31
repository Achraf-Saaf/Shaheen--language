# Phase 2: Trait Solver Implementation Plan

**Phase ID:** T2-PHASE2-2026-001  
**Status:** Planning  
**Team:** Team 1 (Compiler / Language Core)  
**Prerequisite:** Phase 1 Success  
**Estimated Duration:** 8-12 weeks

---

## Overview

Phase 2 implements a full trait solver for Shahin, enabling the compiler to solve trait obligations, handle trait projections, normalize trait goals, and select the most specific trait implementation candidates. This builds upon the type inference foundation established in Phase 1.

## Goals

1. **Implement Obligation Solving**: Solve trait obligations from type inference
2. **Add Trait Projection**: Support associated type projection
3. **Support Normalization**: Normalize trait goals to canonical form
4. **Implement Candidate Selection**: Select most specific trait implementation
5. **Integrate with Type Inference**: Seamlessly integrate with Phase 1 inference

## Architecture

### Pipeline

```
Type Inference (Phase 1)
    ↓
Trait Obligation Generation
    ↓
Obligation Solver
    ↓
Trait Projection (Associated Types)
    ↓
Normalization
    ↓
Candidate Selection
    ↓
Trait Verification
    ↓
Canonical Resolution (TypeId)
```

### Components

#### 1. Obligation Solver
**File**: `src/trait_solver/obligation_solver.rs`

**Responsibilities**:
- Generate trait obligations from type inference
- Solve trait obligations using goal-directed solving
- Handle trait bounds and supertraits
- Manage obligation caches

**API**:
```rust
pub struct ObligationSolver {
    obligations: Vec<TraitObligation>,
    cache: HashMap<TraitGoal, Solution>,
}

impl ObligationSolver {
    pub fn new() -> Self;
    pub fn add_obligation(&mut self, obligation: TraitObligation);
    pub fn solve(&mut self) -> Result<Vec<Solution>, TraitError>;
    pub fn solve_goal(&mut self, goal: &TraitGoal) -> Result<Solution, TraitError>;
}
```

#### 2. Trait Projection
**File**: `src/trait_solver/trait_projection.rs`

**Responsibilities**:
- Resolve associated type projections
- Handle projection normalization
- Support default associated types
- Manage projection equality constraints

**API**:
```rust
pub struct TraitProjection {
    arena: SemanticArena,
    projection_cache: HashMap<ProjectionKey, TypeId>,
}

impl TraitProjection {
    pub fn new(arena: SemanticArena) -> Self;
    pub fn project(&mut self, trait_ref: &TraitRef, assoc_name: &str) -> Result<TypeId, TraitError>;
    pub fn normalize_projection(&mut self, projection: &AssociatedType) -> Result<TypeId, TraitError>;
}
```

#### 3. Normalization
**File**: `src/trait_solver/normalization.rs`

**Responsibilities**:
- Normalize trait goals to canonical form
- Handle alias normalization
- Support trait goal simplification
- Manage normalization cache

**API**:
```rust
pub struct Normalizer {
    arena: SemanticArena,
    normalization_cache: HashMap<TraitGoal, TraitGoal>,
}

impl Normalizer {
    pub fn new(arena: SemanticArena) -> Self;
    pub fn normalize(&mut self, goal: &TraitGoal) -> Result<TraitGoal, TraitError>;
    pub fn normalize_type(&mut self, ty: &ShahinType) -> Result<ShahinType, TraitError>;
}
```

#### 4. Candidate Selection
**File**: `src/trait_solver/candidate_selection.rs`

**Responsibilities**:
- Select most specific trait implementation
- Handle specialization
- Detect overlapping implementations
- Manage candidate ranking

**API**:
```rust
pub struct CandidateSelector {
    impl_registry: TraitImplRegistry,
    ranking: CandidateRanking,
}

impl CandidateSelector {
    pub fn new(impl_registry: TraitImplRegistry) -> Self;
    pub fn select(&self, goal: &TraitGoal) -> Result<Candidate, TraitError>;
    pub fn rank_candidates(&self, candidates: Vec<Candidate>) -> Vec<Candidate>;
    pub fn detect_overlap(&self, goal: &TraitGoal) -> Result<(), TraitError>;
}
```

## Implementation Steps

### Week 1-2: Obligation Solver

**Tasks**:
1. Implement `TraitObligation` struct
2. Implement `TraitGoal` representation
3. Add obligation generation logic
4. Implement basic obligation solving
5. Add obligation caching
6. Implement supertrait handling

**Tests**:
```rust
#[test]
fn test_obligation_generation() {
    let mut solver = ObligationSolver::new();
    let obligation = TraitObligation::new("قابل_للطباعة", ShahinType::Number);
    solver.add_obligation(obligation);
    assert_eq!(solver.obligation_count(), 1);
}

#[test]
fn test_obligation_solving() {
    let mut solver = ObligationSolver::new();
    let goal = TraitGoal::new("قابل_للطباعة", ShahinType::Number);
    let result = solver.solve_goal(&goal);
    assert!(result.is_ok());
}
```

### Week 3-4: Trait Projection

**Tasks**:
1. Implement `TraitProjection` struct
2. Add projection resolution logic
3. Implement associated type lookup
4. Add projection normalization
5. Support default associated types
6. Handle projection equality

**Tests**:
```rust
#[test]
fn test_projection_resolution() {
    let arena = SemanticArena::new();
    let mut projector = TraitProjection::new(arena);
    let trait_ref = TraitRef::new("Iterator", vec![ShahinType::Number]);
    let result = projector.project(&trait_ref, "Item");
    assert!(result.is_ok());
}

#[test]
fn test_projection_normalization() {
    let arena = SemanticArena::new();
    let mut projector = TraitProjection::new(arena);
    let assoc_type = AssociatedType::new("Iterator", "Item", ShahinType::Number);
    let result = projector.normalize_projection(&assoc_type);
    assert!(result.is_ok());
}
```

### Week 5-6: Normalization

**Tasks**:
1. Implement `Normalizer` struct
2. Add goal normalization logic
3. Implement type normalization
4. Add alias resolution
5. Support goal simplification
6. Implement normalization caching

**Tests**:
```rust
#[test]
fn test_goal_normalization() {
    let arena = SemanticArena::new();
    let mut normalizer = Normalizer::new(arena);
    let goal = TraitGoal::new("قابل_للطباعة", ShahinType::Number);
    let normalized = normalizer.normalize(&goal);
    assert!(normalized.is_ok());
}

#[test]
fn test_type_normalization() {
    let arena = SemanticArena::new();
    let mut normalizer = Normalizer::new(arena);
    let ty = ShahinType::Generic("Vec".to_string(), vec![ShahinType::Number]);
    let normalized = normalizer.normalize_type(&ty);
    assert!(normalized.is_ok());
}
```

### Week 7-8: Candidate Selection

**Tasks**:
1. Implement `CandidateSelector` struct
2. Add candidate ranking logic
3. Implement specialization handling
4. Add overlap detection
5. Support candidate caching
6. Implement error reporting

**Tests**:
```rust
#[test]
fn test_candidate_selection() {
    let registry = TraitImplRegistry::new();
    let selector = CandidateSelector::new(registry);
    let goal = TraitGoal::new("قابل_للطباعة", ShahinType::Number);
    let result = selector.select(&goal);
    assert!(result.is_ok());
}

#[test]
fn test_candidate_ranking() {
    let registry = TraitImplRegistry::new();
    let selector = CandidateSelector::new(registry);
    let candidates = vec![/* ... */];
    let ranked = selector.rank_candidates(candidates);
    assert!(!ranked.is_empty());
}
```

### Week 9-10: Integration & Testing

**Tasks**:
1. Integrate all components into TraitSolver
2. Add integration with Phase 1 type inference
3. Implement end-to-end tests
4. Add performance benchmarks
5. Update documentation
6. Handle edge cases

**Integration Tests**:
```rust
#[test]
fn test_trait_solver_integration() {
    let mut solver = TraitSolver::new();
    let goal = TraitGoal::new("قابل_للطباعة", ShahinType::Number);
    let result = solver.solve(&goal);
    assert!(result.is_ok());
}

#[test]
fn test_projection_integration() {
    let mut solver = TraitSolver::new();
    let trait_ref = TraitRef::new("Iterator", vec![ShahinType::Number]);
    let result = solver.project(&trait_ref, "Item");
    assert!(result.is_ok());
}
```

### Week 11-12: Advanced Features

**Tasks**:
1. Implement higher-ranked trait bounds (HRTB)
2. Add trait goal caching optimization
3. Implement recursive trait solving
4. Add trait coherence checking
5. Performance optimization
6. Final testing and validation

## Error Handling

### Error Types

```rust
pub enum TraitError {
    /// Trait not implemented
    TraitNotImplemented {
        type_name: String,
        trait_name: String,
    },
    
    /// Ambiguous trait implementation
    AmbiguousImpl {
        goal: TraitGoal,
        candidates: Vec<Candidate>,
    },
    
    /// Projection not found
    ProjectionNotFound {
        trait_name: String,
        assoc_name: String,
    },
    
    /// Normalization failed
    NormalizationFailed {
        goal: TraitGoal,
        reason: String,
    },
    
    /// Candidate selection failed
    CandidateSelectionFailed {
        goal: TraitGoal,
        reason: String,
    },
    
    /// Recursive trait obligation
    RecursiveObligation {
        goal: TraitGoal,
        stack: Vec<TraitGoal>,
    },
}
```

## Performance Considerations

### Optimization Strategies

1. **Obligation Caching**: Cache solved obligations to avoid recomputation
2. **Projection Caching**: Cache resolved projections
3. **Normalization Caching**: Cache normalized goals
4. **Candidate Caching**: Cache selected candidates
5. **Lazy Evaluation**: Solve obligations only when needed

### Benchmarks

```rust
#[bench]
fn bench_obligation_solving(b: &mut Bencher) {
    let mut solver = ObligationSolver::new();
    let goal = TraitGoal::new("قابل_للطباعة", ShahinType::Number);
    b.iter(|| solver.solve_goal(&goal));
}

#[bench]
fn bench_projection_resolution(b: &mut Bencher) {
    let arena = SemanticArena::new();
    let mut projector = TraitProjection::new(arena);
    let trait_ref = TraitRef::new("Iterator", vec![ShahinType::Number]);
    b.iter(|| projector.project(&trait_ref, "Item"));
}
```

## Success Criteria

Phase 2 is successful when:

1. ✅ Obligation solving works for trait bounds
2. ✅ Trait projection resolves associated types
3. ✅ Normalization produces canonical goals
4. ✅ Candidate selection works correctly
5. ✅ Integration with Phase 1 is complete
6. ✅ Error messages are clear and helpful
7. ✅ Performance is acceptable (<100ms for typical programs)
8. ✅ No regression in Phase 1 tests
9. ✅ Documentation is updated
10. ✅ Trait coherence checking works

## Risks and Mitigations

### Risk 1: Trait Solver Complexity
**Risk**: Full trait solver is extremely complex  
**Mitigation**: Start with simplified solver, consider Chalk integration later

### Risk 2: Performance Degradation
**Risk**: Trait solving may slow down compilation  
**Mitigation**: Profile early, add caching, optimize hot paths

### Risk 3: Candidate Selection Ambiguity
**Risk**: Ambiguous trait implementations may cause errors  
**Mitigation**: Implement clear ranking rules, provide helpful error messages

### Risk 4: Projection Complexity
**Risk**: Associated type projection may be complex  
**Mitigation**: Start with simple projections, extend gradually

## Next Steps

After Phase 2 success:

1. **Phase 3**: Implement Associated Types (3-4 weeks)
2. **Phase 4**: Implement Monomorphization (6-8 weeks)

## References

- Rust Trait Solver: https://doc.rust-lang.org/nightly/nightly-rustc/rustc_trait_selection/
- Chalk Trait Solver: https://github.com/rust-lang/chalk
- Trait System RFC: https://rust-lang.github.io/rfcs/0195-associated-types.html
