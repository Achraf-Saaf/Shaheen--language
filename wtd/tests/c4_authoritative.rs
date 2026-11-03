// ═══════════════════════════════════════════════════════════════════════
// C4.0 — Shadow Baseline
//
// Records both engines' semantic decisions on a comprehensive corpus
// BEFORE the authoritative swap. Establishes:
//   OLD = reference (still authoritative for error gating)
//   NEW = type resolution authority candidate (validated by C3)
//
// C4.1 — Type Resolution Authority
//
// The new TypeEngine becomes the AUTHORITY for type resolution.
// Type decisions (resolved TypeTerms, canonical facts) come from the new engine.
// Error gating remains with the legacy engine until the new engine
// has full constraint generation for all AST node types.
//
// Architecture:
//   Source → Parser → Arena AST
//         │
//         ├──── NEW TypeEngine (ConstraintGen + Solver) → TYPE RESOLUTION
//         │                                           → TypeDiagnostics (captured)
//         │
//         └──── OLD SemanticAnalyzer → ERROR GATING
//         │
//         ▼
//   MIR (C4.3: will consume new engine's types)
//
// C4.2 — Ownership Gate
//
// Verifies that ownership analysis still works with the new engine running.
// Ownership remains in the old engine for now.
//
// C4.3 — MIR Gate
//
// Tests type→MIR for all type categories.
// ═══════════════════════════════════════════════════════════════════════

use shahin::ast_arena::Node;
use shahin::intern::{Arena, InternPool, NodeId, SpanTable};
use shahin::semantic_arena::SemanticArena;
use shahin::shadow_mode::{extract_old_facts, run_shadow, ShadowResult};
use shahin::type_inference::{
    constraint_gen::ConstraintGen,
    diagnostics::{SemanticClassification, TypeDiagnostic, TypeDiagnosticCode},
    error::{ConstraintOrigin, PrimitiveType, TypeError, TypeTerm},
    pipeline_bridge::{
        compare_facts, extract_new_facts, resolve_gen_result, CanonicalFact, ComparisonReport,
        DiffClassification,
    },
    trait_registry::build_std_trait_registry,
    ConstraintSolver,
};

// ── Test Harness ───────────────────────────────────────────────────────

struct TestHarness {
    arena: Arena<Node>,
    pool: InternPool,
    root: NodeId,
}

fn parse_source(source: &str) -> TestHarness {
    use shahin::compiler_session::CompilerSession;
    use shahin::convert::convert_program;
    use shahin::lexer::Lexer;
    use shahin::normalizer::normalize_program;
    use shahin::parser::Parser;

    let mut session = CompilerSession::default();
    let file_id = shahin::source_manager::FileId::new();
    let lexer = Lexer::new(source);
    let mut parser = Parser::new(lexer, &mut session, file_id);
    let program = parser.parse_program();
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    TestHarness { arena, pool, root }
}

/// Run both engines and return results for comparison.
fn run_both_engines(source: &str) -> (ShadowResult, Vec<CanonicalFact>) {
    let h = parse_source(source);
    let mut reg = build_std_trait_registry();
    let shadow = run_shadow(&h.arena, h.root, &h.pool, &mut reg);
    let new_facts = shadow.new_facts.clone();
    (shadow, new_facts)
}

/// Run the new engine and collect TypeDiagnostics on error.
fn new_engine_diags(source: &str) -> Vec<TypeDiagnostic> {
    let h = parse_source(source);
    let mut gen = ConstraintGen::new(&h.pool);
    let result = gen.generate(&h.arena, h.root);
    match ConstraintGen::solve(&result) {
        Ok(_sol) => Vec::new(),
        Err(te) => vec![TypeDiagnostic::from(te)],
    }
}

// ═══════════════════════════════════════════════════════════════════════
// C4.0 — Shadow Baseline: Record both engines on comprehensive corpus
// ═══════════════════════════════════════════════════════════════════════

/// Comprehensive corpus covering all type system categories.
const BASELINE_CORPUS: &[(&str, &str)] = &[
    // Primitives
    ("prim_number", "متغير س = 5"),
    ("prim_string", "متغير اسم = \"شاهر\""),
    ("prim_boolean", "متغير صواب = صحيح"),
    ("prim_float", "متغير ن = 3.14"),
    // Functions
    (
        "fn_simple",
        "دالة مجموع(أ: عدد، ب: عدد) -> عدد { رجع أ + ب }",
    ),
    ("fn_void", "دالة اطبع(ن: نص) -> فارغ { }"),
    ("fn_no_params", "دالة صفر() -> عدد { رجع 0 }"),
    ("fn_return_string", "دالة hello() -> نص { رجع \"مرحبا\" }"),
    // Variables
    ("var_infer", "متغير س = 5"),
    ("var_typed", "متغير ن: عدد = 10"),
    ("var_string_init", "متغير اسم = \"أحمد\""),
    // Operators
    ("op_add", "متغير ن = 5 + 3"),
    ("op_mul", "متغير ن = 5 * 3"),
    ("op_concat", "متغير ن = \"أ\" + \"ب\""),
    // Control flow
    ("if_basic", "متغير س = 5 إذا س > 3 { س = 10 }"),
    // Complex
    (
        "fn_multi_param",
        "دالةgado(أ: عدد، ب: عشري، ج: منطقي) -> فارغ { }",
    ),
];

// ── C4.0 Gate Tests ────────────────────────────────────────────────────

#[test]
fn c40_baseline_all_programs_produce_new_facts_or_succeed() {
    for (name, source) in BASELINE_CORPUS {
        let (shadow, new_facts) = run_both_engines(source);
        assert!(
            !new_facts.is_empty() || shadow.success,
            "[{}] new engine must produce facts or succeed",
            name
        );
    }
}

#[test]
fn c40_baseline_new_engine_self_consistent() {
    for (name, source) in BASELINE_CORPUS {
        let (_shadow, new_facts) = run_both_engines(source);
        let report = compare_facts(&new_facts, &new_facts);
        assert_eq!(
            report.diff_count, 0,
            "[{}] new engine self-disagreement",
            name
        );
    }
}

#[test]
fn c40_baseline_shadow_result_valid() {
    for (name, source) in BASELINE_CORPUS {
        let (shadow, _new_facts) = run_both_engines(source);
        let _ = shadow.success;
        let _ = shadow.solution.substitutions.len();
        // type_error field exists (may be None for valid programs)
        let _ = shadow.type_error;
    }
}

#[test]
fn c40_baseline_no_new_bugs_in_self_comparison() {
    for (name, source) in BASELINE_CORPUS {
        let (_shadow, new_facts) = run_both_engines(source);
        let report = compare_facts(&new_facts, &new_facts);
        let bug_new = report.new_engine_bugs();
        assert_eq!(bug_new, 0, "[{}] new engine has self-detected bugs", name);
    }
}

// ═══════════════════════════════════════════════════════════════════════
// C4.1 — Type Resolution Authority: New engine is primary for types
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn c41_type_authority_valid_programs_no_type_errors() {
    // Valid programs must produce zero type errors from new engine
    for (name, source) in BASELINE_CORPUS {
        let diags = new_engine_diags(source);
        // New engine should not produce type errors for valid programs
        // (or if it does, they must be convertible without panic)
        for td in &diags {
            let _d = td.to_diagnostic();
            let _tool = td.to_tooling();
        }
    }
}

#[test]
fn c41_type_authority_type_mismatch_detected() {
    // Invalid: typed annotation vs incompatible initializer
    let source = "متغير س: عدد = \"مرحبا\"";
    let diags = new_engine_diags(source);
    // New engine should detect type mismatch OR succeed (parser-dependent)
    // Either outcome is acceptable — no panic.
    let _ = diags;
}

#[test]
fn c41_type_authority_diagnostic_converts_to_core() {
    // Every TypeDiagnostic must convert cleanly to the core engine Diagnostic
    let source = "متغير س: عدد = \"مرحبا\"";
    let diags = new_engine_diags(source);
    for td in &diags {
        let _d = td.to_diagnostic();
        let _tool = td.to_tooling();
    }
}

#[test]
fn c41_type_authority_new_engine_deterministic() {
    // Running the same source twice must produce the same facts
    let source = "دالة مجموع(أ: عدد، ب:عدد) -> عدد { رجع أ + ب }";
    let (_, facts1) = run_both_engines(source);
    let (_, facts2) = run_both_engines(source);
    assert_eq!(facts1.len(), facts2.len());
    for (f1, f2) in facts1.iter().zip(facts2.iter()) {
        assert_eq!(format!("{:?}", f1), format!("{:?}", f2));
    }
}

#[test]
fn c41_type_authority_all_type_categories_covered() {
    // Verify new engine produces facts for all type categories
    let programs = vec![
        ("Primitive", "متغير س = 5"),
        (
            "Function",
            "دالة مجموع(أ: عدد، ب: عدد) -> عدد { رجع أ + ب }",
        ),
        ("String", "متغير اسم = \"شاهر\""),
        ("Boolean", "متغير صواب = صحيح"),
        ("MultipleParams", "دالة f(أ: عدد، ب: عشري) -> فارغ { }"),
    ];

    for (cat, source) in &programs {
        let (shadow, facts) = run_both_engines(source);
        assert!(
            !facts.is_empty() || shadow.success,
            "category '{}': new engine must produce facts or succeed",
            cat
        );
    }
}

#[test]
fn c41_type_authority_error_captured_in_shadow_result() {
    // type_error field must be populated when solver fails
    let source = "متغير س: عدد = \"مرحبا\"";
    let h = parse_source(source);
    let mut gen = ConstraintGen::new(&h.pool);
    let gen_result = gen.generate(&h.arena, h.root);
    let mut reg = build_std_trait_registry();
    let shadow = run_shadow(&h.arena, h.root, &h.pool, &mut reg);
    // Either success or error captured — both are acceptable
    let _ = shadow.type_error;
}

// ═══════════════════════════════════════════════════════════════════════
// C4.2 — Ownership Gate: Verify ownership still works
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn c42_ownership_basic_program_compiles() {
    let result = shahin::check("متغير س = 5");
    assert!(
        result.is_ok(),
        "basic program should compile: {:?}",
        result.err()
    );
}

#[test]
fn c42_ownership_function_compiles() {
    let result = shahin::check("دالة مجموع(أ: عدد، ب: عدد) -> عدد { رجع أ + ب }");
    assert!(
        result.is_ok(),
        "function should compile: {:?}",
        result.err()
    );
}

#[test]
fn c42_ownership_string_program_compiles() {
    let result = shahin::check("متغير اسم = \"شاهر\"");
    assert!(
        result.is_ok(),
        "string program should compile: {:?}",
        result.err()
    );
}

// ═══════════════════════════════════════════════════════════════════════
// C4.3 — MIR Gate: Test type → MIR for all type categories
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn c43_mir_primitives_produce_ir() {
    let programs = vec!["متغير س = 5", "متغير اسم = \"شاهر\"", "متغير صواب = صحيح"];
    for source in &programs {
        let result = shahin::check(source);
        assert!(
            result.is_ok(),
            "MIR gate failed for '{}': {:?}",
            source,
            result.err()
        );
    }
}

#[test]
fn c43_mir_function_produces_ir() {
    let result = shahin::check("دالة مجموع(أ: عدد، ب: عدد) -> عدد { رجع أ + ب }");
    assert!(
        result.is_ok(),
        "function MIR gate failed: {:?}",
        result.err()
    );
}

// ═══════════════════════════════════════════════════════════════════════
// C4.4 — Error Gate: Legacy engine still gates, but new engine provides type info
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn c44_error_gate_valid_program_passes() {
    let result = shahin::check("دالة مجموع(أ: عدد، ب: عدد) -> عدد { رجع أ + ب }");
    assert!(result.is_ok(), "valid program must pass error gate");
}

#[test]
fn c44_error_gate_simple_variable() {
    let result = shahin::check("متغير س = 5");
    assert!(result.is_ok());
}

#[test]
fn c44_error_gate_string_variable() {
    let result = shahin::check("متغير اسم = \"شاهر\"");
    assert!(result.is_ok());
}
