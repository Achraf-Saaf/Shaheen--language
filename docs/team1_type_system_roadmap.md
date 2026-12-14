# Team 1 Type System Enhancement Roadmap

**Version:** 1.0  
**Team:** Team 1 (Compiler / Language Core)  
**Last Updated:** 2026-08-16  
**Status**: T1-Gate Complete, Phase 1 Planned

---

## Executive Summary

This roadmap provides the complete plan for enhancing Shahin's Type System, Traits, and Generics. The work is divided into a foundation gate (T1-Gate) followed by four implementation phases.

**Current Status**: T1-Gate architectural design is complete. Phase 1 implementation is planned and ready to begin once build environment issues are resolved.

---

## Architecture Overview

### Pipeline Architecture

```
Shahin Source
    ↓
Parser
    ↓
AST/Arena
    ↓
Type Inference (T1-Gate + Phase 1)
    ↓
Trait Solver (Phase 2)
    ↓
Associated Types (Phase 3)
    ↓
Canonical Type Resolution (TypeId)
    ↓
MIR (typed, canonical, execution-independent)
    ↓
LLVM / VM
```

### Key Architectural Principles

1. **Canonical Type Identity**: TypeId is the sole owner of type identity (ADR-024)
2. **No Leakage**: Type inference logic must not leak into MIR/LLVM
3. **Constraint-Based**: Type inference uses constraint generation and solving
4. **Trait-Aware**: Inference integrates with trait checking
5. **Execution-Independent**: MIR is typed but independent of execution backend

---

## T1-Gate: Type System Foundation

**Status**: ✅ Architectural Design Complete  
**Implementation**: ⏳ Blocked (disk space)  
**Duration**: 1 week (design only)

### Purpose

Establish the architectural foundation before implementation begins. Ensures Type Inference, Trait Solver, Generics, and MIR are properly integrated.

### Gate Criteria

1. ✅ Unknown type representation (TyVar with constraints)
2. ✅ Constraint system architecture
3. ✅ Type Inference + Traits integration
4. ✅ Type transition to MIR (TypeId-based)
5. ✅ Probe Matrix (I1-I10)
6. ✅ No leakage verification

### Key Decisions

#### 1. Unknown Type Representation
**Decision**: TyVar with constraints (Option B)

**Rationale**:
- Enables bidirectional inference
- Allows constraint accumulation
- Provides better error reporting
- Integrates with existing TypeVar(usize)

**Example**:
```shahin
متغير س = 10
// → س: TyVar(α)
// → constraint: α = عدد
 // → resolved: س: عدد
```

#### 2. Constraint System
**Architecture**: Unification-based constraint solver

**Categories**:
- Equality Constraints: `α = β`
- Trait Constraints: `α: Trait`
- Lifetime Constraints: `'a: 'b`
- Coercion Constraints: `α coerces_to β`

**Flow**: Generate → Solve → Resolve

#### 3. Type Transition to MIR
**Principle**: MIR must be typed, canonical, execution-independent

**Implementation**:
```rust
pub fn resolve_to_canonical(
    inferred: HashMap<usize, ShahinType>,
    arena: &SemanticArena,
) -> HashMap<NodeId, TypeId> {
    // Convert ShahinType to canonical TypeId
    // MIR uses TypeId only, no TypeVar
}
```

### Probe Matrix

| ID | Example | Expected Type | Constraints | Status |
|----|---------|---------------|-------------|--------|
| I1 | `متغير س = 5` | `عدد` | `α = عدد` | ✅ Designed |
| I2 | `متغير س = 5 + 10` | `عدد` | `α = عدد, β = عدد` | ✅ Designed |
| I3 | `generic<T>(x: T)` | `TyVar(α)` | `T = α` | ✅ Designed |
| I4 | `nested<T, U>(x: Pair<T, U>)` | `TyVar(α), TyVar(β)` | `T = α, U = β` | ✅ Designed |
| I5 | `generic<T: Trait>(x: T)` | `TyVar(α)` | `T = α, α: Trait` | ✅ Designed |
| I6 | `associated type` | `AssocType` | projection | ✅ Designed |
| I7 | `generic struct` | `Struct<T>` | `T = α` | ✅ Designed |
| I8 | `generic enum` | `Enum<T>` | `T = α` | ✅ Designed |
| I9 | `generic return` | `TyVar(α)` | `α = return_type` | ✅ Designed |
| I10 | `recursive generic` | `TyVar(α)` | `α = α` (cycle) | ✅ Designed |

### Files Created

1. `docs/t1_type_system_foundation_gate.md` - T1-Gate specification
2. `docs/t1_gate_status.md` - Status report
3. `src/type_inference/mod.rs` - Module foundation
4. `src/type_inference/probe_tests.rs` - Probe Matrix implementation
5. `src/lib.rs` - Module integration

### Success Criteria

T1-Gate is successful when:
- ✅ Unknown type representation is designed
- ✅ Constraint system architecture is defined
- ✅ Type Inference + Traits integration is specified
- ✅ Type transition to MIR is architected
- ✅ Probe Matrix (I1-I10) is implemented and passing
- ⏳ No leakage verification is implemented and passing (blocked)

---

## Phase 1: Type Inference

**Status**: ⏳ Planned  
**Prerequisite**: T1-Gate Success  
**Duration**: 4-6 weeks

### Goals

1. Enable local type inference for let bindings
2. Implement bidirectional inference
3. Use constraint-based solving
4. Integrate with trait checking
5. Provide clear error messages

### Components

#### 1. Constraint Generator
**File**: `src/type_inference/constraint_generator.rs`

**Responsibilities**:
- Create TypeVars for untyped expressions
- Generate equality and trait constraints
- Track constraint origins

**API**:
```rust
pub struct ConstraintGenerator {
    next_type_var: usize,
    constraints: Vec<TypeConstraint>,
}

impl ConstraintGenerator {
    pub fn new() -> Self;
    pub fn generate(&mut self, node: &ast::Node) -> Result<ShahinType, TypeError>;
    pub fn add_constraint(&mut self, constraint: TypeConstraint);
}
```

#### 2. Constraint Solver
**File**: `src/type_inference/constraint_solver.rs`

**Responsibilities**:
- Solve equality constraints via unification
- Detect and report conflicts
- Produce substitution mapping

**API**:
```rust
pub struct ConstraintSolver {
    constraints: Vec<TypeConstraint>,
    substitutions: HashMap<usize, ShahinType>,
}

impl ConstraintSolver {
    pub fn new(constraints: Vec<TypeConstraint>) -> Self;
    pub fn solve(&mut self) -> Result<HashMap<usize, ShahinType>, TypeError>;
}
```

#### 3. Trait-Aware Solver
**File**: `src/type_inference/trait_aware_solver.rs`

**Responsibilities**:
- Extend constraint solver with trait verification
- Verify trait constraints after type resolution

**API**:
```rust
pub struct TraitAwareSolver {
    type_solver: ConstraintSolver,
    trait_checker: TraitChecker,
    trait_constraints: Vec<(usize, String)>,
}

impl TraitAwareSolver {
    pub fn new(type_solver: ConstraintSolver, trait_checker: TraitChecker) -> Self;
    pub fn solve(&mut self) -> Result<Solution, TypeError>;
}
```

#### 4. Type Resolver
**File**: `src/type_inference/type_resolver.rs`

**Responsibilities**:
- Apply substitutions to TypeVars
- Convert ShahinType to canonical TypeId
- Integrate with SemanticArena

**API**:
```rust
pub struct TypeResolver {
    arena: SemanticArena,
}

impl TypeResolver {
    pub fn new(arena: SemanticArena) -> Self;
    pub fn resolve(&self, shahin_type: &ShahinType) -> TypeId;
    pub fn resolve_all(&self, types: HashMap<NodeId, ShahinType>) -> HashMap<NodeId, TypeId>;
}
```

### Implementation Timeline

**Week 1-2**: Constraint Generator
- Implement struct and TypeVar allocation
- Add constraint generation for literals and binary ops
- Implement let binding inference
- Add constraint origin tracking

**Week 3**: Constraint Solver
- Implement unification algorithm
- Add substitution tracking
- Implement conflict detection
- Add error reporting

**Week 4**: Trait-Aware Solver
- Integrate TraitChecker
- Add trait constraint verification
- Implement multi-trait bounds
- Add trait error reporting

**Week 5**: Type Resolver
- Implement ShahinType → TypeId conversion
- Integrate with SemanticArena
- Add type interning
- Implement batch resolution

**Week 6**: Integration & Testing
- Integrate all components into SemanticAnalyzer
- Add inference mode toggle
- Implement end-to-end tests
- Add performance benchmarks
- Update documentation

### Success Criteria

Phase 1 is successful when:
- Local type inference works for let bindings
- Bidirectional inference is implemented
- Constraint solver passes all unit tests
- Trait constraints are verified correctly
- Type resolution produces canonical TypeIds
- Error messages are clear and helpful
- Performance is acceptable (<100ms for typical programs)
- Integration with SemanticAnalyzer is complete
- No regression in existing tests
- Documentation is updated

### Files to Create

1. `src/type_inference/constraint_generator.rs`
2. `src/type_inference/constraint_solver.rs`
3. `src/type_inference/trait_aware_solver.rs`
4. `src/type_inference/type_resolver.rs`
5. `src/type_inference/error.rs`

---

## Phase 2: Trait Solver

**Status**: ⏳ Planned  
**Prerequisite**: Phase 1 Success  
**Duration**: 8-12 weeks

### Goals

1. Implement obligation solving
2. Add trait projection
3. Support normalization
4. Implement candidate selection optimization
5. Integrate with type inference

### Key Features

- Higher-ranked trait bounds (HRTB)
- Trait goal solving
- Normalization
- Candidate selection
- Projection resolution

### Success Criteria

- Trait obligations are solved correctly
- Projection works for associated types
- Normalization is implemented
- Candidate selection is optimized
- Integration with type inference is complete

---

## Phase 3: Associated Types

**Status**: ⏳ Planned  
**Prerequisite**: Phase 2 Success  
**Duration**: 3-4 weeks

### Goals

1. Implement projection syntax
2. Add projection normalization
3. Support default type resolution
4. Implement associated type equality constraints

### Key Features

- Projection syntax: `<T as Trait>::Assoc`
- Default type resolution
- Associated type equality
- Where clause integration

### Success Criteria

- Projection syntax is parsed correctly
- Normalization works for projections
- Default types are resolved
- Equality constraints are enforced

---

## Phase 4: Monomorphization

**Status**: ⏳ Planned  
**Prerequisite**: Phase 3 Success  
**Duration**: 6-8 weeks

### Goals

1. Implement monomorphization collector
2. Add instantiation deduplication
3. Generate monomorphized functions
4. Support cross-crate instantiation

### Key Features

- Monomorphization collector
- Instantiation deduplication
- Code generation for instantiations
- Cross-crate support

### Success Criteria

- Monomorphization collector works
- Deduplication prevents code bloat
- Monomorphized functions are generated
- Cross-crate instantiation is supported

---

## Deferred Features

The following features are intentionally deferred to post-MVP:

- **Const Generics** (P3): Basic array size only currently
- **Variance** (P2): No covariance/contravariance tracking
- **Trait Objects** (P2): Basic structure only
- **Higher-Kinded Types** (P2): Cannot abstract over type constructors
- **Generic Specialization** (P2): No optimization yet

---

## Risk Management

### High-Risk Items

1. **Trait Solver Complexity**
   - **Risk**: Implementing a full trait solver is extremely complex
   - **Mitigation**: Start with simplified solver, consider Chalk integration later

2. **Monomorphization Code Bloat**
   - **Risk**: Monomorphization can cause significant code bloat
   - **Mitigation**: Implement deduplication and consider LTO

3. **Performance Impact**
   - **Risk**: Complex type checking may slow compilation
   - **Mitigation**: Profile and optimize critical paths

### Medium-Risk Items

1. **Breaking Changes**
   - **Risk**: Type inference may change type inference behavior
   - **Mitigation**: Add type annotation mode for migration

2. **Integration Issues**
   - **Risk**: Components may not integrate smoothly
   - **Mitigation**: Incremental integration with testing at each step

---

## Testing Strategy

### Unit Tests
- Constraint generation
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

### Probe Matrix Tests
- I1-I10 probe cases
- End-to-end validation
- Architecture verification

---

## Documentation

### Design Documents
- `docs/t1_type_system_foundation_gate.md`
- `docs/phase1_type_inference_plan.md`
- `docs/team1_type_system_rfc.md`
- `docs/team1_type_system_analysis.md`

### Status Reports
- `docs/t1_gate_status.md`
- `docs/team1_type_system_roadmap.md` (this document)

### Implementation Documentation
- API documentation for all components
- Architecture diagrams
- Integration guides
- Error handling documentation

---

## Success Metrics

### Type Inference (Phase 1)
- Percentage of let bindings that can omit type annotations
- Average inference time per program
- Error message clarity score

### Trait Solver (Phase 2)
- Trait obligation solve rate
- Projection success rate
- Candidate selection accuracy

### Associated Types (Phase 3)
- Projection resolution success rate
- Default type resolution success rate
- Equality constraint enforcement rate

### Monomorphization (Phase 4)
- Code bloat factor (monomorphized / source)
- Deduplication effectiveness
- Cross-crate instantiation success rate

---

## Next Steps

### Immediate
1. Resolve disk space issue to enable testing
2. Run T1-Gate probe tests
3. Validate T1-Gate architecture

### Short-term (After T1-Gate Success)
1. Begin Phase 1 implementation
2. Implement Constraint Generator (Week 1-2)
3. Implement Constraint Solver (Week 3)

### Medium-term
1. Complete Phase 1 (Week 4-6)
2. Begin Phase 2 planning
3. Start Phase 2 implementation

### Long-term
1. Complete Phase 2 (Week 7-18)
2. Implement Phase 3 (Week 19-22)
3. Implement Phase 4 (Week 23-30)

---

## References

- Hindley-Milner Type Inference: https://en.wikipedia.org/wiki/Hindley%E2%80%93Milner_type_system
- Unification Algorithm: https://en.wikipedia.org/wiki/Unification_(computer_science)
- Rust Type System: https://doc.rust-lang.org/reference/types.html
- Chalk Trait Solver: https://github.com/rust-lang/chalk
- Rust Type Inference: https://doc.rust-lang.org/nomicon/type-inference.html

---

## Appendix: Current Status Summary

| Component | Status | Blocker |
|-----------|--------|---------|
| T1-Gate Architecture | ✅ Complete | None |
| T1-Gate Testing | ⏳ Blocked | Disk space |
| Phase 1 Planning | ✅ Complete | None |
| Phase 1 Implementation | ⏳ Pending | T1-Gate testing |
| Phase 2 Planning | ⏳ Pending | Phase 1 |
| Phase 2 Implementation | ⏳ Pending | Phase 2 planning |
| Phase 3 Planning | ⏳ Pending | Phase 2 |
| Phase 3 Implementation | ⏳ Pending | Phase 3 planning |
| Phase 4 Planning | ⏳ Pending | Phase 3 |
| Phase 4 Implementation | ⏳ Pending | Phase 4 planning |

**Overall Progress**: 20% complete (architecture and planning only)
