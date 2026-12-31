// T1-Gate Type Inference Module
// C2.1 — Canonical Type Identity
// C2.3 — Trait-aware Solver
// C2.4 — Generic Type System
// C2.5 — Pipeline Bridge

pub mod constraint_gen;
pub mod constraint_generator;
pub mod constraint_solver;
pub mod diagnostics;
pub mod error;
pub mod generics;
#[cfg(test)]
pub mod integration_gates;
#[cfg(test)]
pub mod integration_tests;
pub mod pipeline_bridge;
pub mod probe_tests;
pub mod trait_aware_solver;
pub mod trait_registry;
pub mod type_resolver;

pub use constraint_generator::{shahin_type_to_term, ConstraintGenerator};
pub use constraint_solver::{ConstraintSolver, Solution};
pub use diagnostics::{
    RelatedSpan, RelatedSpanStyle, SemanticClassification, TypeDiagnostic, TypeDiagnosticCode,
};
pub use error::{
    CompoundType, ConstraintOrigin, PrimitiveType, TypeConstraint, TypeError, TypeTerm, TypeVarKind,
};
pub use generics::{
    check_generic_bounds, instantiate_type, GenericBoundError, GenericContext, GenericParamDecl,
    GenericSignature, GenericSubstitution,
};
pub use pipeline_bridge::{
    compare_facts, extract_new_facts, normalize_type_str, resolve_gen_result,
    resolve_with_solution, term_to_shahin_type, CanonicalFact, ComparisonReport,
    DiffClassification, ResolvedResult,
};
pub use probe_tests::{ProbeMatrix, ProbeResult};
pub use trait_aware_solver::TraitAwareSolver;
pub use trait_registry::{
    build_std_trait_registry, AssociatedTypeEntry, TraitDefinition, TraitMethodInfo, TraitRegistry,
    TraitResolution,
};
pub use type_resolver::TypeResolver;
