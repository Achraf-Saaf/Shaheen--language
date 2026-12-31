// ═══════════════════════════════════════════════════════════════════════
// C2.1 — Integration Tests: Constraint Gen → Solve → TypeTerm
//
// These tests exercise the real pipeline: generate constraints with
// TypeTerm, solve via unification, verify substitutions. No strings.
// ═══════════════════════════════════════════════════════════════════════

use crate::type_inference::shahin_type_to_term;
use crate::ShahinType;
use crate::type_inference::TypeResolver;
use crate::semantic_arena::SemanticArena;
use crate::type_inference::TraitAwareSolver;
use crate::type_inference::build_std_trait_registry;
use crate::type_inference::ConstraintSolver;
use crate::type_inference::ConstraintOrigin;
use crate::type_inference::ConstraintGenerator;
use crate::type_inference::error::{PrimitiveType, TypeTerm, TypeVarKind};

fn num() -> TypeTerm {
    TypeTerm::Primitive(PrimitiveType::Number)
}

fn string() -> TypeTerm {
    TypeTerm::Primitive(PrimitiveType::Str)
}

fn var(id: usize) -> TypeVarKind {
    TypeVarKind::InferenceVar(id)
}

/// Let binding: α0 = عدد
#[test]
fn test_integration_let_binding() {
    let mut generator = ConstraintGenerator::new();
    let _literal_type = generator.generate_literal("42").unwrap();

    let v = generator.fresh_type_var();
    generator.emit_equality(v, num(), ConstraintOrigin::LetBinding);

    let mut solver = ConstraintSolver::new(generator.get_constraints().to_vec());
    let solution = solver.solve().unwrap();

    assert!(solution.success);
    assert_eq!(solution.substitutions.len(), 1);
    assert_eq!(solution.substitutions.get(&0), Some(&num()));
}

/// Binary op: α0 = عدد, α1 = عدد
#[test]
fn test_integration_binary_op() {
    let mut generator = ConstraintGenerator::new();

    let left_var = generator.fresh_type_var();
    let right_var = generator.fresh_type_var();

    generator.emit_equality(left_var.clone(), num(), ConstraintOrigin::BinaryOp);
    generator.emit_equality(right_var.clone(), num(), ConstraintOrigin::BinaryOp);

    assert_eq!(generator.constraint_count(), 2);

    let mut solver = ConstraintSolver::new(generator.get_constraints().to_vec());
    let solution = solver.solve().unwrap();

    assert!(solution.success);
    assert_eq!(solution.substitutions.get(&0), Some(&num()));
    assert_eq!(solution.substitutions.get(&1), Some(&num()));
}

/// Trait-aware: α0 = عدد, α0: قابل_للجمع → succeeds
#[test]
fn test_integration_trait_aware() {
    let mut generator = ConstraintGenerator::new();
    generator.emit_equality(var(0), num(), ConstraintOrigin::LetBinding);

    let registry = build_std_trait_registry();
    let type_solver = ConstraintSolver::new(generator.get_constraints().to_vec());
    let mut trait_solver = TraitAwareSolver::new(type_solver, &registry);
    trait_solver.add_trait_constraint(var(0), "قابل_للجمع");

    let solution = trait_solver.solve();
    assert!(solution.is_ok());
}

/// Full pipeline: gen → solve → resolver
#[test]
fn test_integration_full_pipeline() {
    let mut generator = ConstraintGenerator::new();
    generator.emit_equality(var(0), num(), ConstraintOrigin::LetBinding);

    let mut solver = ConstraintSolver::new(generator.get_constraints().to_vec());
    let _solution = solver.solve().unwrap();

    let arena = SemanticArena::new();
    let mut resolver = TypeResolver::new(arena);
    let type_id = resolver.resolve(&ShahinType::Number);

    assert!(type_id.0 > 0);
}

/// Multiple type vars: α0 = عدد, α1 = نص
#[test]
fn test_integration_multiple_type_vars() {
    let mut generator = ConstraintGenerator::new();

    generator.emit_equality(var(0), num(), ConstraintOrigin::Assignment);
    generator.emit_equality(var(1), string(), ConstraintOrigin::Assignment);

    let mut solver = ConstraintSolver::new(generator.get_constraints().to_vec());
    let solution = solver.solve().unwrap();

    assert_eq!(solution.substitutions.len(), 2);
    assert_eq!(solution.substitutions.get(&0), Some(&num()));
    assert_eq!(solution.substitutions.get(&1), Some(&string()));
}

/// Conflict: α0 = عدد AND α0 = نص → error
#[test]
fn test_integration_type_conflict() {
    let mut generator = ConstraintGenerator::new();
    let v = generator.fresh_type_var();

    generator.emit_equality(v.clone(), num(), ConstraintOrigin::Assignment);
    generator.emit_equality(v, string(), ConstraintOrigin::Assignment);

    let mut solver = ConstraintSolver::new(generator.get_constraints().to_vec());
    let result = solver.solve();

    assert!(result.is_err());
}

/// Trait failure: α0 = نص, α0: قابل_للجمع → error
#[test]
fn test_integration_trait_failure() {
    let mut generator = ConstraintGenerator::new();
    generator.emit_equality(var(0), string(), ConstraintOrigin::Assignment);

    let registry = build_std_trait_registry();
    let type_solver = ConstraintSolver::new(generator.get_constraints().to_vec());
    let mut trait_solver = TraitAwareSolver::new(type_solver, &registry);
    trait_solver.add_trait_constraint(var(0), "قابل_للجمع");

    let result = trait_solver.solve();
    assert!(result.is_err());
}

/// Resolver caching
#[test]
fn test_integration_resolver_caching() {
    let arena = SemanticArena::new();
    let mut resolver = TypeResolver::new(arena);

    let id1 = resolver.resolve(&ShahinType::Number);
    let id2 = resolver.resolve(&ShahinType::Number);
    let id3 = resolver.resolve(&ShahinType::Number);

    assert_eq!(id1, id2);
    assert_eq!(id2, id3);
}

/// Complex expression: x + y → 3 vars all = عدد
#[test]
fn test_integration_complex_expression() {
    let mut generator = ConstraintGenerator::new();

    let x_var = generator.fresh_type_var();
    let y_var = generator.fresh_type_var();
    let result_var = generator.fresh_type_var();

    generator.emit_equality(x_var, num(), ConstraintOrigin::BinaryOp);
    generator.emit_equality(y_var, num(), ConstraintOrigin::BinaryOp);
    generator.emit_equality(result_var, num(), ConstraintOrigin::BinaryOp);

    assert!(generator.constraint_count() > 0);

    let mut solver = ConstraintSolver::new(generator.get_constraints().to_vec());
    let solution = solver.solve().unwrap();

    assert!(solution.success);
    assert_eq!(solution.substitutions.len(), 3);
}

/// Reset and reuse
#[test]
fn test_integration_reset_reuse() {
    let mut generator = ConstraintGenerator::new();

    let var1 = generator.fresh_type_var();
    generator.emit_equality(var1, num(), ConstraintOrigin::Assignment);
    assert_eq!(generator.next_type_var_id(), 1);

    generator.reset();

    let var2 = generator.fresh_type_var();
    generator.emit_equality(var2, string(), ConstraintOrigin::Assignment);
    assert_eq!(generator.next_type_var_id(), 1);
}

/// C2.1 NEW: Var-to-var unification through the full pipeline
#[test]
fn test_integration_var_to_var() {
    let mut generator = ConstraintGenerator::new();

    // α0 = α1
    generator.emit_equality(var(0), TypeTerm::Var(var(1)), ConstraintOrigin::Assignment);
    // α1 = عدد
    generator.emit_equality(var(1), num(), ConstraintOrigin::Assignment);

    let mut solver = ConstraintSolver::new(generator.get_constraints().to_vec());
    let solution = solver.solve().unwrap();

    assert_eq!(solution.substitutions.get(&0), Some(&num()));
    assert_eq!(solution.substitutions.get(&1), Some(&num()));
}

/// C2.1 NEW: Occurs check through the full pipeline
#[test]
fn test_integration_occurs_check() {
    let mut generator = ConstraintGenerator::new();

    // α0 = List<α0> → infinite type
    let list_alpha = TypeTerm::Compound(crate::type_inference::error::CompoundType::Named {
        name: "List".to_string(),
        args: vec![TypeTerm::Var(var(0))],
    });
    generator.emit_equality(var(0), list_alpha, ConstraintOrigin::Assignment);

    let mut solver = ConstraintSolver::new(generator.get_constraints().to_vec());
    let result = solver.solve();

    assert!(result.is_err());
}

/// C2.1 NEW: Function type through the pipeline
#[test]
fn test_integration_function_type() {
    let mut generator = ConstraintGenerator::new();

    let func_type = TypeTerm::Compound(crate::type_inference::error::CompoundType::Function {
        params: vec![num(), string()],
        ret: Box::new(num()),
    });

    generator.emit_equality(var(0), func_type.clone(), ConstraintOrigin::FunctionCall);

    let mut solver = ConstraintSolver::new(generator.get_constraints().to_vec());
    let solution = solver.solve().unwrap();

    assert_eq!(solution.substitutions.get(&0), Some(&func_type));
}

/// C2.1 NEW: shahin_type_to_term bridge
#[test]
fn test_integration_shahin_bridge() {
    let term = shahin_type_to_term(&ShahinType::Number);
    assert_eq!(term, num());

    let var_term = shahin_type_to_term(&ShahinType::TypeVar(7));
    assert_eq!(var_term, TypeTerm::Var(TypeVarKind::InferenceVar(7)));
}
