//! GEN-SOUND-01: legacy AST analyzer contract for explicit generic calls.

use shahin::compiler_session::CompilerSession;
use shahin::intern::InternPool;
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

fn analyze_legacy(source: &str) -> SemanticAnalyzer {
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(Lexer::new(source), &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "parser errors: {:?}",
        parser.errors()
    );

    let normalized = normalize_program(&program);
    let mut analyzer = SemanticAnalyzer::new();
    let mut semantic_arena = SemanticArena::new();
    semantic_arena.set_pool(InternPool::new());
    analyzer.analyze_with_arena(&normalized, &mut semantic_arena);
    analyzer
}

fn total_instantiations(analyzer: &SemanticAnalyzer) -> usize {
    analyzer
        .get_required_instantiations_snapshot()
        .values()
        .map(|instances| instances.len())
        .sum()
}

#[test]
fn gen_sound_legacy_rejects_explicit_argument_mismatch_without_instantiation() {
    let analyzer = analyze_legacy(
        r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة main() {
            متغير ن = الهوية::<نص>(42)
        }
        "#,
    );

    assert!(
        analyzer.has_generic_soundness_errors(),
        "legacy analyzer must classify an explicit generic mismatch as a hard soundness error"
    );
    assert_eq!(
        total_instantiations(&analyzer),
        0,
        "invalid explicit substitution must never enter the legacy monomorphization snapshot"
    );
}

#[test]
fn gen_sound_legacy_rejects_explicit_type_arity_without_instantiation() {
    let analyzer = analyze_legacy(
        r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة main() {
            متغير ن = الهوية::<عدد, نص>(42)
        }
        "#,
    );

    assert!(
        analyzer.has_generic_soundness_errors(),
        "legacy analyzer must reject an explicit generic arity mismatch"
    );
    assert_eq!(total_instantiations(&analyzer), 0);
}

#[test]
fn gen_sound_legacy_accepts_matching_explicit_substitution() {
    let analyzer = analyze_legacy(
        r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة main() {
            متغير ن = الهوية::<نص>("مرحبا")
        }
        "#,
    );

    assert!(
        !analyzer.has_generic_soundness_errors(),
        "a matching explicit generic substitution must remain valid"
    );
    assert_eq!(
        total_instantiations(&analyzer),
        1,
        "a valid explicit substitution must create exactly one specialization request"
    );
}

#[test]
fn gen_sound_legacy_rejects_unknown_explicit_type_without_instantiation() {
    let analyzer = analyze_legacy(
        r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة main() {
            متغير ن = الهوية::<نوع_غير_معروف>(42)
        }
        "#,
    );

    assert!(analyzer.has_generic_soundness_errors());
    assert_eq!(total_instantiations(&analyzer), 0);
}

#[test]
fn gen_sound_legacy_nested_generic_calls_deduplicate_and_propagate_types() {
    let same_type = analyze_legacy(
        r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة main() {
            متغير ن = الهوية(الهوية(42))
        }
        "#,
    );
    assert!(
        !same_type.has_generic_soundness_errors(),
        "same-type nested generic calls should infer successfully"
    );
    assert_eq!(total_instantiations(&same_type), 1);

    let mixed_type = analyze_legacy(
        r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة main() {
            متغير ن = الهوية(الهوية::<نص>("مرحبا"))
        }
        "#,
    );
    assert!(
        !mixed_type.has_generic_soundness_errors(),
        "the inner explicit نص result must flow into the outer inferred call"
    );
    assert_eq!(total_instantiations(&mixed_type), 1);
}
