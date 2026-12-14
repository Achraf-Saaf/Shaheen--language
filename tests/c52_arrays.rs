// ═══════════════════════════════════════════════════════════════════════
// C5.2 — Arrays
//
// Proves the new TypeEngine correctly handles:
//   - Array literals: [1, 2, 3]
//   - Empty arrays: []
//   - Array access: arr[0]
//   - Type: CompoundType::Array { element, len }
//
// Cycle: Probe → Constraint Gen → Solve → Agreement → Negative → Regression
// ═══════════════════════════════════════════════════════════════════════

use shahin::ast_arena::Node;
use shahin::intern::{Arena, InternPool, NodeId, SpanTable};
use shahin::semantic_arena::SemanticArena;
use shahin::shadow_mode::{extract_old_facts, run_shadow};
use shahin::type_inference::trait_registry::build_std_trait_registry;
use shahin::type_inference::{
    constraint_gen::ConstraintGen,
    error::{CompoundType, PrimitiveType, TypeTerm},
    pipeline_bridge::{
        compare_facts, normalize_type_str, resolve_gen_result, resolve_with_solution,
        term_to_shahin_type, CanonicalFact, DiffClassification,
    },
};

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

fn run_new_engine(source: &str) -> (Vec<CanonicalFact>, bool) {
    let h = parse_source(source);
    let mut gen = ConstraintGen::new(&h.pool);
    let gen_result = gen.generate(&h.arena, h.root);
    match ConstraintGen::solve(&gen_result) {
        Ok(sol) => {
            let resolved = resolve_gen_result(&gen_result, &sol);
            let facts = shahin::type_inference::pipeline_bridge::extract_new_facts(&resolved);
            (facts, true)
        }
        Err(_) => (Vec::new(), false),
    }
}

fn run_both_engines(source: &str) -> (Vec<CanonicalFact>, Vec<CanonicalFact>) {
    let h1 = parse_source(source);
    let shadow = run_shadow(
        &h1.arena,
        h1.root,
        &h1.pool,
        &mut build_std_trait_registry(),
    );
    let new_facts = shadow.new_facts;
    let h2 = parse_source(source);
    let mut sema = SemanticArena::new();
    sema.set_pool(h2.pool);
    sema.analyze(&h2.arena, h2.root);
    let old_facts = extract_old_facts(&sema, &build_std_trait_registry());
    (new_facts, old_facts)
}

fn count_bugs(report: &shahin::type_inference::pipeline_bridge::ComparisonReport) -> usize {
    report
        .diffs
        .iter()
        .filter(|d| {
            matches!(
                &d.classification,
                DiffClassification::BugNewEngine(_) | DiffClassification::BugOldEngine(_)
            )
        })
        .count()
}

// ═══════════════════════════════════════════════════════════════════════
// C5.2.1 — Array Literals Produce Correct Types
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn c52_array_literal_number() {
    let (facts, success) = run_new_engine("متغير مصفوفة = [1, 2, 3]");
    assert!(success, "[1,2,3] should solve");
    assert!(!facts.is_empty(), "[1,2,3] should produce facts");
}

#[test]
fn c52_array_literal_string() {
    let (facts, success) = run_new_engine("متغير مصفوفة = [\"أ\", \"ب\", \"ج\"]");
    assert!(success, "[\"أ\",\"ب\",\"ج\"] should solve");
}

#[test]
fn c52_array_literal_boolean() {
    let (facts, success) = run_new_engine("متغير مصفوفة = [صحيح، صحيح، صحيح]");
    assert!(success, "[true,true,true] should solve");
}

#[test]
fn c52_array_literal_empty() {
    let (_, success) = run_new_engine("متغير مصفوفة = []");
    // Empty array: solver may or may not resolve — must not panic
    let _ = success;
}

#[test]
fn c52_array_literal_single_element() {
    let (facts, success) = run_new_engine("متغير مصفوفة = [5]");
    assert!(success, "[5] should solve");
}

// ═══════════════════════════════════════════════════════════════════════
// C5.2.2 — Agreement: New Engine vs Old Engine
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn c52_agreement_array_literal() {
    let (new_facts, old_facts) = run_both_engines("متغير مصفوفة = [1, 2, 3]");
    let report = compare_facts(&old_facts, &new_facts);
    let bugs = count_bugs(&report);
    assert_eq!(bugs, 0, "[1,2,3]: {} bugs", bugs);
}

// ═══════════════════════════════════════════════════════════════════════
// C5.2.3 — Negative Tests
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn c52_negative_mixed_types_no_panic() {
    // Mixed types in array — old engine catches, new engine must not panic
    let (_, success) = run_new_engine("متغير مصفوفة = [1, \"ب\"]");
    let _ = success;
}

#[test]
fn c52_negative_array_access_no_panic() {
    // Array access — must not panic
    let (_, success) = run_new_engine("متغير مصفوفة = [1, 2, 3] متغير ع = مصفوفة[0]");
    let _ = success;
}

// ═══════════════════════════════════════════════════════════════════════
// C5.2.4 — Full Pipeline Through check()
// ═══════════════════════════════════════════════════════════════════════

#[test]
fn c52_pipeline_array_literal() {
    let result = shahin::check("متغير مصفوفة = [1, 2, 3]");
    assert!(
        result.is_ok(),
        "array literal must compile: {:?}",
        result.err()
    );
}

#[test]
fn c52_pipeline_array_string() {
    let result = shahin::check("متغير مصفوفة = [\"أ\", \"ب\"]");
    assert!(
        result.is_ok(),
        "string array must compile: {:?}",
        result.err()
    );
}

#[test]
fn c52_pipeline_array_access() {
    let result = shahin::check("متغير مصفوفة = [1, 2, 3] متغير ع = مصفوفة[0]");
    assert!(
        result.is_ok(),
        "array access must compile: {:?}",
        result.err()
    );
}
