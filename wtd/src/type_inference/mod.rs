// T1-Gate Type Inference Module
// C2.1 — Canonical Type Identity
// C2.3 — Trait-aware Solver
// C2.4 — Generic Type System
// C2.5 — Pipeline Bridge

pub mod error;
pub mod constraint_generator;
pub mod constraint_solver;
pub mod trait_aware_solver;
pub mod trait_registry;
pub mod generics;
pub mod type_resolver;
pub mod integration_tests;
pub mod probe_tests;
pub mod constraint_gen;
pub mod pipeline_bridge;
pub mod integration_gates;
pub mod diagnostics;
pub mod c333_tests;

pub use error::{
    CompoundType, ConstraintOrigin, PrimitiveType, TypeError, TypeConstraint, TypeTerm,
    TypeVarKind,
};
pub use constraint_generator::{shahin_type_to_term, ConstraintGenerator};
pub use constraint_solver::{ConstraintSolver, Solution};
pub use trait_aware_solver::TraitAwareSolver;
pub use trait_registry::{TraitRegistry, TraitDefinition, TraitMethodInfo, TraitResolution, AssociatedTypeEntry, build_std_trait_registry};
pub use generics::{
    GenericContext, GenericSignature, GenericParamDecl, GenericSubstitution,
    GenericBoundError, instantiate_type, check_generic_bounds,
};
pub use type_resolver::TypeResolver;
pub use probe_tests::{ProbeMatrix, ProbeResult};
pub use pipeline_bridge::{
    term_to_shahin_type, resolve_with_solution, resolve_gen_result,
    ResolvedResult, CanonicalFact, ComparisonReport, DiffClassification,
    compare_facts, extract_new_facts, normalize_type_str,
};
pub use diagnostics::{
    TypeDiagnosticCode, TypeDiagnostic, SemanticClassification,
    RelatedSpan, RelatedSpanStyle,
};
