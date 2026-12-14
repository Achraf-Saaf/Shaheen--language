// ═══════════════════════════════════════════════════════════════════════
// C2.5-B — Shadow / Comparison Mode.
//
// Runs the new Type Engine (C2.1–C2.4) alongside the old SemanticAnalyzer
// during real compilation.  The old engine remains authoritative; the new
// engine is a shadow that produces a ComparisonReport.
//
// Architecture:
//   1. run_shadow()  — runs ConstraintGen + Solver on Arena AST
//   2. extract_old_facts() — extracts canonical facts from SemanticArena
//   3. compare_and_report() — compares both, prints summary
// ═══════════════════════════════════════════════════════════════════════

use crate::ast_arena::Node;
use crate::intern::{Arena, InternPool, NodeId};
use crate::semantic_arena::{ArenaTypeKind, SemanticArena};
use crate::type_inference::constraint_gen::ConstraintGen;
use crate::type_inference::constraint_gen::GenResult;
use crate::type_inference::constraint_solver::{ConstraintSolver, Solution};
use crate::type_inference::error::TypeError;
use crate::type_inference::pipeline_bridge::{
    compare_facts, extract_new_facts, resolve_gen_result, CanonicalFact, ComparisonReport,
    DiffClassification, ResolvedResult,
};
use crate::type_inference::trait_aware_solver::TraitAwareSolver;
use crate::type_inference::trait_registry::build_std_trait_registry;

/// Result of the shadow run of the new Type Engine.
#[derive(Debug, Clone)]
pub struct ShadowResult {
    /// Canonical facts extracted from the new engine.
    pub new_facts: Vec<CanonicalFact>,
    /// Fully resolved result from the new engine.
    pub resolved: ResolvedResult,
    /// Raw solution from the solver.
    pub solution: Solution,
    /// The GenResult before solution (for diagnostics).
    pub gen_result: GenResult,
    /// Whether the solver succeeded.
    pub success: bool,
    /// Type error from the new engine (C4.1 — captured instead of swallowed).
    pub type_error: Option<TypeError>,
}

/// Run the new Type Engine on the Arena AST.
/// Must be called BEFORE the pool is moved into SemanticArena.
///
/// C3.3: Accepts the authoritative `&mut TraitRegistry` from the
/// `CompilationContext` — no stage creates its own registry.
/// C3.3.3: Changed to `&mut` so ConstraintGen can borrow it directly.
pub fn run_shadow(
    arena: &Arena<Node>,
    root: NodeId,
    pool: &InternPool,
    authoritative_registry: &mut crate::type_inference::trait_registry::TraitRegistry,
) -> ShadowResult {
    // Phase 1: Generate constraints
    let mut gen = ConstraintGen::new(pool);

    // C3.3.3: Feed the authoritative registry into the constraint generator.
    gen.set_authoritative_registry(authoritative_registry);
    gen.populate_std_traits();
    // Merge any additional traits from the authoritative registry
    // (user-defined traits registered during semantic analysis).
    // For now, the std traits are the baseline — future phases will
    // add user traits before this point.

    let gen_result = gen.generate(arena, root);

    // Phase 2: Solve with trait-aware solver using the instance's registry.
    // The registry includes built-in traits + any user-defined traits
    // registered via merge_user_traits().
    let (solution, type_error) = match gen.solve_with_registry(&gen_result) {
        Ok(sol) => (sol, None),
        Err(e) => {
            let captured = e.clone();
            (
                Solution {
                    substitutions: std::collections::HashMap::new(),
                    success: false,
                },
                Some(captured),
            )
        }
    };

    // Phase 3: Resolve all types using the solution
    let resolved = resolve_gen_result(&gen_result, &solution);
    let success = solution.success;

    // Phase 4: Extract canonical facts
    let new_facts = extract_new_facts(&resolved);

    ShadowResult {
        new_facts,
        resolved,
        solution,
        gen_result,
        success,
        type_error,
    }
}

/// Extract canonical facts from the old SemanticArena engine.
///
/// C3.3.2-B: Accepts `&TraitRegistry` as the authoritative source for trait impls.
/// Legacy `sema.iter_trait_impls_legacy()` is no longer used here.
pub fn extract_old_facts(
    sema: &SemanticArena,
    trait_registry: &crate::type_inference::trait_registry::TraitRegistry,
) -> Vec<CanonicalFact> {
    let mut facts = Vec::new();

    // Function signatures from function_registry
    for (sym, sig) in sema.iter_function_registry() {
        let name = sema.pool().get(*sym).to_string();

        let param_types: Vec<String> = sig
            .param_types
            .iter()
            .map(|tid| {
                let shahin_ty = sema.type_id_to_shahin_type(*tid);
                arena_typekind_to_string(&shahin_ty)
            })
            .collect();

        let ret_shahin = sema.type_id_to_shahin_type(sig.return_type);
        let return_type = arena_typekind_to_string(&ret_shahin);

        facts.push(CanonicalFact::FunctionSignature {
            name,
            param_types,
            return_type,
        });
    }

    // Named types (structs, enums)
    for (sym, type_id) in &sema.named_types {
        let name = sema.pool().get(*sym).to_string();
        let shahin_ty = sema.type_id_to_shahin_type(*type_id);

        match &shahin_ty {
            crate::semantic::ShahinType::Struct(sname, fields) => {
                let field_pairs: Vec<(String, String)> = fields
                    .iter()
                    .map(|(fname, fty)| (fname.clone(), arena_typekind_to_string(fty)))
                    .collect();
                facts.push(CanonicalFact::StructFields {
                    name: sname.clone(),
                    fields: field_pairs,
                });
            }
            crate::semantic::ShahinType::Enum(ename, variants) => {
                let variant_pairs: Vec<(String, Vec<String>)> = variants
                    .iter()
                    .map(|v| {
                        let field_strs: Vec<String> = v
                            .fields
                            .iter()
                            .map(|(_, fty)| arena_typekind_to_string(fty))
                            .collect();
                        (v.name.clone(), field_strs)
                    })
                    .collect();
                facts.push(CanonicalFact::EnumVariants {
                    name: ename.clone(),
                    variants: variant_pairs,
                });
            }
            crate::semantic::ShahinType::Generic(gname, args) if args.is_empty() => {
                // Generic with no args is effectively a struct name — skip
                // unless it's a named type that was registered as a struct
            }
            _ => {}
        }
    }

    // Declarations → VariableType (parameters and let bindings)
    for decl in &sema.declarations {
        if matches!(
            decl.kind,
            crate::semantic_arena::DeclarationKind::Variable
                | crate::semantic_arena::DeclarationKind::Parameter
        ) {
            if let Some(tid) = sema.type_of(decl.node) {
                let name = sema.pool().get(decl.name).to_string();
                let shahin_ty = sema.type_id_to_shahin_type(tid);
                let type_str = arena_typekind_to_string(&shahin_ty);
                facts.push(CanonicalFact::VariableType { name, type_str });
            }
        }
    }

    // C3.3.2-B: Trait implementations from authoritative TraitRegistry.
    for (trait_name, type_name) in trait_registry.iter_impls() {
        facts.push(CanonicalFact::TraitImpl {
            type_name: type_name.to_string(),
            trait_name: trait_name.to_string(),
        });
    }

    // C2.6-A: Generic params from generic_structs and generic_functions
    for (name, params) in sema.iter_generic_structs() {
        let param_names: Vec<String> = params.iter().map(|p| p.name.clone()).collect();
        facts.push(CanonicalFact::GenericParams {
            name: name.to_string(),
            params: param_names,
        });
    }
    for (name, params) in sema.iter_generic_functions() {
        let param_names: Vec<String> = params.iter().map(|p| p.name.clone()).collect();
        facts.push(CanonicalFact::GenericParams {
            name: name.to_string(),
            params: param_names,
        });
    }

    facts.sort_by(|a, b| format!("{:?}", a).cmp(&format!("{:?}", b)));
    facts
}

/// Convert a ShahinType to a normalized string for comparison.
fn arena_typekind_to_string(ty: &crate::semantic::ShahinType) -> String {
    use crate::semantic::ShahinType;
    match ty {
        ShahinType::Number => "Number".to_string(),
        ShahinType::Float => "Float".to_string(),
        ShahinType::Int32 => "Int32".to_string(),
        ShahinType::Int64 => "Int64".to_string(),
        ShahinType::Float32 => "Float32".to_string(),
        ShahinType::Float64 => "Float64".to_string(),
        ShahinType::Boolean => "Boolean".to_string(),
        ShahinType::Char => "Char".to_string(),
        ShahinType::Byte => "Byte".to_string(),
        ShahinType::Str => "Str".to_string(),
        ShahinType::Void => "Void".to_string(),
        ShahinType::Unknown => "Unknown".to_string(),
        ShahinType::TypeVar(id) => format!("TypeVar({})", id),
        ShahinType::Function(params, ret) | ShahinType::UnsafeFunction(params, ret) => {
            let param_strs: Vec<String> = params.iter().map(arena_typekind_to_string).collect();
            format!(
                "Fn({}) -> {}",
                param_strs.join(", "),
                arena_typekind_to_string(ret)
            )
        }
        ShahinType::Struct(name, _) => name.clone(),
        ShahinType::Enum(name, _) => name.clone(),
        ShahinType::Generic(name, args) => {
            if args.is_empty() {
                name.clone()
            } else {
                let arg_strs: Vec<String> = args.iter().map(arena_typekind_to_string).collect();
                format!("{}<{}>", name, arg_strs.join(", "))
            }
        }
        ShahinType::Array(inner, len) => {
            let len_str = match len {
                Some(crate::const_eval::ConstExpr::Literal(
                    crate::const_eval::ConstValue::Int(n),
                )) => n.to_string(),
                _ => "_".to_string(),
            };
            format!("[{}; {}]", arena_typekind_to_string(inner), len_str)
        }
        ShahinType::Ref(inner, is_mut) => {
            format!(
                "&{}{}",
                if *is_mut { "mut " } else { "" },
                arena_typekind_to_string(inner)
            )
        }
        ShahinType::Optional(inner) => format!("{}?", arena_typekind_to_string(inner)),
        ShahinType::Pointer(inner) => format!("*{}", arena_typekind_to_string(inner)),
        ShahinType::Future(inner) => format!("Future<{}>", arena_typekind_to_string(inner)),
        ShahinType::EnumVariant(type_name, var_name) => format!("{}::{}", type_name, var_name),
        ShahinType::TraitObject(name) => format!("dyn {}", name),
        ShahinType::Send => "Send".to_string(),
        ShahinType::Sync => "Sync".to_string(),
        ShahinType::Region(inner) => format!("Region<{}>", arena_typekind_to_string(inner)),
    }
}

/// Compare old and new engine facts and return a ComparisonReport.
pub fn compare_and_report(
    old_facts: &[CanonicalFact],
    new_facts: &[CanonicalFact],
) -> ComparisonReport {
    compare_facts(old_facts, new_facts)
}

/// Print a human-readable shadow comparison report.
pub fn print_shadow_report(report: &ComparisonReport) {
    println!();
    println!("═══ C2.5-B Shadow Comparison Report ═══");
    println!("  Same facts:       {}", report.same_count);
    println!("  Different facts:  {}", report.diff_count);

    if report.diffs.is_empty() {
        println!("  ✅ All facts match between old and new engine.");
    } else {
        for diff in &report.diffs {
            let tag = match &diff.classification {
                DiffClassification::Unclassified(reason) => format!("UNCLASSIFIED: {}", reason),
                DiffClassification::ExpectedDifference(reason) => format!("EXPECTED: {}", reason),
                DiffClassification::BugNewEngine(reason) => format!("BUG_NEW: {}", reason),
                DiffClassification::BugOldEngine(reason) => format!("BUG_OLD: {}", reason),
                DiffClassification::Unsupported(reason) => format!("UNSUPPORTED: {}", reason),
            };
            println!("  [{}] {}", tag, diff.fact);
            println!("    old: {}", diff.old_value);
            println!("    new: {}", diff.new_value);
        }

        let new_bugs = report.new_engine_bugs();
        let old_bugs = report.old_engine_bugs();
        if new_bugs > 0 {
            println!("  ⚠️  {} potential bugs in NEW engine", new_bugs);
        }
        if old_bugs > 0 {
            println!("  ⚠️  {} potential bugs in OLD engine", old_bugs);
        }
    }
    println!("═══════════════════════════════════════════");
}

// ── Tests ─────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compiler_session::CompilerSession;
    use crate::convert::convert_program;
    use crate::intern::InternPool;
    use crate::lexer::Lexer;
    use crate::normalizer;
    use crate::parser::Parser;
    use crate::source_manager::FileId;

    /// Helper: parse source → arena AST + pool
    fn setup(source: &str) -> (Arena<Node>, NodeId, InternPool) {
        let lexer = Lexer::new(source);
        let mut session = CompilerSession::default();
        let file_id = FileId::new();
        let mut parser = Parser::new(lexer, &mut session, file_id);
        let program = parser.parse_program();
        let normalized = normalizer::normalize_program(&program);
        let mut pool = InternPool::new();
        let mut spans = crate::intern::SpanTable::new();
        let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
        (arena, root, pool)
    }

    use crate::type_inference::trait_registry::build_std_trait_registry;

    fn test_registry() -> crate::type_inference::trait_registry::TraitRegistry {
        build_std_trait_registry()
    }

    #[test]
    fn test_shadow_simple_function() {
        let (arena, root, pool) = setup(
            r#"
            دالة مجموع(أ: عدد، ب: عدد) -> عدد {
                رجع أ + ب
            }
        "#,
        );
        let mut registry = test_registry();
        let result = run_shadow(&arena, root, &pool, &mut registry);
        assert!(
            result.new_facts.iter().any(
                |f| matches!(f, CanonicalFact::FunctionSignature { name, .. } if name == "مجموع")
            ),
            "shadow must extract function signature for مجموع"
        );
    }

    #[test]
    fn test_extract_old_facts_from_semantic_arena() {
        let (arena, root, mut pool) = setup(
            r#"
            دالة مجموع(أ: عدد، ب: عدد) -> عدد {
                رجع أ + ب
            }
        "#,
        );
        let mut sema = SemanticArena::new();
        sema.set_pool(std::mem::replace(&mut pool, InternPool::new()));
        sema.analyze(&arena, root);
        let old_facts = extract_old_facts(&sema, &test_registry());
        assert!(!old_facts.is_empty(), "old engine must produce facts");
    }

    #[test]
    fn test_compare_same_program() {
        let (arena, root, pool) = setup(
            r#"
            دالة مجموع(أ: عدد، ب: عدد) -> عدد {
                رجع أ + ب
            }
        "#,
        );
        let mut reg = test_registry();
        let shadow = run_shadow(&arena, root, &pool, &mut reg);
        // Compare shadow facts against themselves (trivial same check)
        let report = compare_and_report(&shadow.new_facts, &shadow.new_facts);
        assert_eq!(report.same_count, shadow.new_facts.len());
        assert_eq!(report.diff_count, 0);
    }

    #[test]
    fn test_arena_typekind_to_string_primitives() {
        assert_eq!(
            arena_typekind_to_string(&crate::semantic::ShahinType::Number),
            "Number"
        );
        assert_eq!(
            arena_typekind_to_string(&crate::semantic::ShahinType::Str),
            "Str"
        );
        assert_eq!(
            arena_typekind_to_string(&crate::semantic::ShahinType::Boolean),
            "Boolean"
        );
        assert_eq!(
            arena_typekind_to_string(&crate::semantic::ShahinType::Void),
            "Void"
        );
    }

    #[test]
    fn test_arena_typekind_to_string_function() {
        let fn_ty = crate::semantic::ShahinType::Function(
            vec![
                crate::semantic::ShahinType::Number,
                crate::semantic::ShahinType::Str,
            ],
            Box::new(crate::semantic::ShahinType::Boolean),
        );
        assert_eq!(
            arena_typekind_to_string(&fn_ty),
            "Fn(Number, Str) -> Boolean"
        );
    }
}
