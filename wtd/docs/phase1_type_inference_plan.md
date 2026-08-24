# Phase 1: Type Inference Implementation Plan

**Phase ID:** T1-PHASE1-2026-001  
**Status:** Planning  
**Team:** Team 1 (Compiler / Language Core)  
**Prerequisite:** T1-Gate Success  
**Estimated Duration:** 4-6 weeks

---

## Overview

Phase 1 implements bidirectional type inference for Shahin, enabling users to omit explicit type annotations in many cases. This is the first implementation phase after T1-Gate architectural validation.

## Goals

1. **Enable Local Type Inference**: Infer types in let bindings without explicit annotations
2. **Bidirectional Inference**: Support both forward (bottom-up) and backward (top-down) inference
3. **Constraint-Based Solving**: Use unification-based constraint solver
4. **Trait Integration**: Verify trait constraints during inference
5. **Error Reporting**: Provide clear error messages when inference fails

## Architecture

### Pipeline

```
AST/Arena
    ↓
Constraint Generation (TypeVar creation)
    ↓
Constraint Solving (Unification)
    ↓
Trait Verification (TraitChecker)
    ↓
Canonical Resolution (TypeId)
    ↓
MIR Generation
```

### Components

#### 1. Constraint Generator
**File**: `src/type_inference/constraint_generator.rs`

**Responsibilities**:
- Create TypeVars for untyped expressions
- Generate equality constraints
- Generate trait constraints
- Track constraint origins for error reporting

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
    pub fn get_constraints(&self) -> &[TypeConstraint];
}
```

#### 2. Constraint Solver
**File**: `src/type_inference/constraint_solver.rs`

**Responsibilities**:
- Solve equality constraints via unification
- Detect and report constraint conflicts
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
    fn unify(&mut self, lhs: &TypeVarKind, rhs: &ShahinType) -> Result<(), TypeError>;
}
```

#### 3. Trait-Aware Solver
**File**: `src/type_inference/trait_aware_solver.rs`

**Responsibilities**:
- Extend constraint solver with trait verification
- Verify trait constraints after type resolution
- Report trait constraint violations

**API**:
```rust
pub struct TraitAwareSolver {
    type_solver: ConstraintSolver,
    trait_checker: TraitChecker,
    trait_constraints: Vec<(usize, String)>, // (type_var_id, trait_name)
}

impl TraitAwareSolver {
    pub fn new(type_solver: ConstraintSolver, trait_checker: TraitChecker) -> Self;
    pub fn solve(&mut self) -> Result<Solution, TypeError>;
    fn verify_traits(&self, substitutions: &HashMap<usize, ShahinType>) -> Result<(), TypeError>;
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

## Implementation Steps

### Week 1-2: Constraint Generator

**Tasks**:
1. Implement `ConstraintGenerator` struct
2. Add TypeVar allocation logic
3. Implement constraint generation for literals
4. Implement constraint generation for binary operations
5. Implement constraint generation for let bindings
6. Add constraint origin tracking

**Tests**:
```rust
#[test]
fn test_constraint_literal() {
    let mut gen = ConstraintGenerator::new();
    let ty = gen.generate(&ast::Literal(5)).unwrap();
    assert_eq!(ty, ShahinType::Number);
}

#[test]
fn test_constraint_binary_op() {
    let mut gen = ConstraintGenerator::new();
    let ty = gen.generate(&ast::BinaryOp {
        left: Box::new(ast::Literal(5)),
        op: ast::Op::Add,
        right: Box::new(ast::Literal(10)),
    }).unwrap();
    assert_eq!(ty, ShahinType::Number);
    assert_eq!(gen.get_constraints().len(), 2);
}
```

### Week 3: Constraint Solver

**Tasks**:
1. Implement `ConstraintSolver` struct
2. Add unification algorithm
3. Implement substitution tracking
4. Add conflict detection
5. Implement error reporting for conflicts

**Tests**:
```rust
#[test]
fn test_unify_simple() {
    let mut solver = ConstraintSolver::new(vec![
        TypeConstraint::Equality(TypeVarKind::InferenceVar(0), ShahinType::Number),
    ]);
    let result = solver.solve().unwrap();
    assert_eq!(result.get(&0), Some(&ShahinType::Number));
}

#[test]
fn test_unify_conflict() {
    let mut solver = ConstraintSolver::new(vec![
        TypeConstraint::Equality(TypeVarKind::InferenceVar(0), ShahinType::Number),
        TypeConstraint::Equality(TypeVarKind::InferenceVar(0), ShahinType::Str),
    ]);
    assert!(solver.solve().is_err());
}
```

### Week 4: Trait-Aware Solver

**Tasks**:
1. Implement `TraitAwareSolver` struct
2. Integrate TraitChecker
3. Add trait constraint verification
4. Implement trait error reporting
5. Add support for multi-trait bounds

**Tests**:
```rust
#[test]
fn test_trait_constraint_satisfied() {
    let mut solver = TraitAwareSolver::new(type_solver, trait_checker);
    solver.add_trait_constraint(0, "قابل_للطباعة");
    let result = solver.solve().unwrap();
    assert!(result.types.get(&0).is_some());
}

#[test]
fn test_trait_constraint_unsatisfied() {
    let mut solver = TraitAwareSolver::new(type_solver, trait_checker);
    solver.add_trait_constraint(0, "قابل_للطباعة");
    // Type resolves to Number which implements قابل_للطباعة
    // This should pass
}
```

### Week 5: Type Resolver

**Tasks**:
1. Implement `TypeResolver` struct
2. Add ShahinType → TypeId conversion
3. Integrate with SemanticArena
4. Add type interning
5. Implement batch resolution

**Tests**:
```rust
#[test]
fn test_resolve_primitive() {
    let arena = SemanticArena::new();
    let resolver = TypeResolver::new(arena);
    let type_id = resolver.resolve(&ShahinType::Number);
    assert!(type_id.0 > 0);
}

#[test]
fn test_resolve_generic() {
    let arena = SemanticArena::new();
    let resolver = TypeResolver::new(arena);
    let type_id = resolver.resolve(&ShahinType::Generic("List".to_string(), vec![
        ShahinType::Number,
    ]));
    assert!(type_id.0 > 0);
}
```

### Week 6: Integration & Testing

**Tasks**:
1. Integrate all components into SemanticAnalyzer
2. Add inference mode toggle
3. Implement end-to-end tests
4. Add performance benchmarks
5. Update documentation

**Integration Tests**:
```rust
#[test]
fn test_inference_let_binding() {
    let source = "متغير س = 5";
    let result = analyze_with_inference(source);
    assert_eq!(result.get_type("س"), Some(ShahinType::Number));
}

#[test]
fn test_inference_with_trait() {
    let source = "
        دالة اطبع<T: قابل_للطباعة>(س: T)
            اطبع(س)
        نهاية
        
        اطبع(5)
    ";
    let result = analyze_with_inference(source);
    assert!(result.is_success());
}
```

## Error Handling

### Error Types

```rust
pub enum TypeError {
    /// Type mismatch in constraint
    Mismatch {
        expected: ShahinType,
        found: ShahinType,
        origin: ConstraintOrigin,
    },
    
    /// Unsolved type variable
    UnsolvedTypeVar(usize),
    
    /// Trait not implemented
    TraitNotImplemented {
        type_name: String,
        trait_name: String,
    },
    
    /// Cyclic type variable
    CyclicTypeVar(Vec<usize>),
    
    /// Inference failed
    InferenceFailed(String),
}
```

### Error Reporting

```rust
impl std::fmt::Display for TypeError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            TypeError::Mismatch { expected, found, origin } => {
                write!(f, "Type mismatch: expected {}, found {} in {}", expected, found, origin)
            }
            TypeError::UnsolvedTypeVar(id) => {
                write!(f, "Cannot infer type for variable T{}", id)
            }
            TypeError::TraitNotImplemented { type_name, trait_name } => {
                write!(f, "Type {} does not implement trait {}", type_name, trait_name)
            }
            TypeError::CyclicTypeVar(vars) => {
                write!(f, "Cyclic type variables: {:?}", vars)
            }
            TypeError::InferenceFailed(msg) => {
                write!(f, "Type inference failed: {}", msg)
            }
        }
    }
}
```

## Performance Considerations

### Optimization Strategies

1. **Constraint Caching**: Cache constraint generation results
2. **Incremental Solving**: Solve constraints incrementally as they're added
3. **Type Interning**: Use SemanticArena interning for type deduplication
4. **Lazy Trait Checking**: Verify trait constraints only after type resolution

### Benchmarks

```rust
#[bench]
fn bench_inference_simple(b: &mut Bencher) {
    let source = "متغير س = 5";
    b.iter(|| analyze_with_inference(source));
}

#[bench]
fn bench_inference_complex(b: &mut Bencher) {
    let source = "
        دالة جمع<T: قابل_للجمع>(س: T, ص: T) -> T
            ارجع س + ص
        نهاية
        
        متغير نتيجة = جمع(5, 10)
    ";
    b.iter(|| analyze_with_inference(source));
}
```

## Success Criteria

Phase 1 is successful when:

1. ✅ Local type inference works for let bindings
2. ✅ Bidirectional inference is implemented
3. ✅ Constraint solver passes all unit tests
4. ✅ Trait constraints are verified correctly
5. ✅ Type resolution produces canonical TypeIds
6. ✅ Error messages are clear and helpful
7. ✅ Performance is acceptable (<100ms for typical programs)
8. ✅ Integration with SemanticAnalyzer is complete
9. ✅ No regression in existing tests
10. ✅ Documentation is updated

## Risks and Mitigations

### Risk 1: Constraint Solver Complexity
**Risk**: Unification algorithm may be more complex than expected  
**Mitigation**: Start with simple unification, extend gradually

### Risk 2: Trait Integration Issues
**Risk**: TraitChecker may not integrate smoothly with inference  
**Mitigation**: Use existing TraitChecker, add only inference-specific logic

### Risk 3: Performance Degradation
**Risk**: Type inference may slow down compilation  
**Mitigation**: Profile early, optimize hot paths, add caching

### Risk 4: Error Message Quality
**Risk**: Inference errors may be confusing  
**Mitigation**: Track constraint origins, provide context in errors

## Next Steps

After Phase 1 success:

1. **Phase 2**: Implement Trait Solver (8-12 weeks)
2. **Phase 3**: Implement Associated Types (3-4 weeks)
3. **Phase 4**: Implement Monomorphization (6-8 weeks)

## References

- Hindley-Milner Type Inference: https://en.wikipedia.org/wiki/Hindley%E2%80%93Milner_type_system
- Unification Algorithm: https://en.wikipedia.org/wiki/Unification_(computer_science)
- Rust Type Inference: https://doc.rust-lang.org/nomicon/type-inference.html
