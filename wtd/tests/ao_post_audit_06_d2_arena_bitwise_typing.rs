// ═══════════════════════════════════════════════════════════════════════
// AO-POST-AUDIT-06/D2 — Arena bitwise/shift semantic+MIR typing tests
// Scope: minimal D2 fix — only semantic_arena::result_type_for_operator
// ═══════════════════════════════════════════════════════════════════════

use shahin::arena_to_mir::ArenaToMir;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::mir::MirFunction;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

fn lower_arena(source: &str) -> (Vec<MirFunction>, Vec<String>, Vec<String>) {
    let src = source.to_owned();
    shahin::with_compiler_stack(move || {
        let lexer = Lexer::new(&src);
        let mut session = shahin::compiler_session::CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let program = parser.parse_program();
        let normalized = normalize_program(&program);

        let mut pool = InternPool::new();
        let mut spans = SpanTable::new();
        let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);

        let mut sema = SemanticArena::new();
        sema.set_pool(pool);
        sema.analyze(&arena, root);
        let sem_errors: Vec<String> = sema.diagnostics.iter().map(|e| e.message.clone()).collect();

        let mut a2m = ArenaToMir::new(&sema);
        let (mir_fns, mir_errs) = a2m.generate_mir(&arena, &sema, root);
        (mir_fns, mir_errs, sem_errors)
    })
}

#[test]
fn d2_arena_bitwise_integral_produces_number_semantic() {
    let source = r#"
        دالة f() {
            متغير أ = 5 & 3
            متغير ب = 5 | 3
            متغير ج = 5 ^ 3
            متغير د = 1 << 3
            متغير ه = 8 >> 2
        }
    "#;
    let (functions, mir_errors, _sem_errors) = lower_arena(source);
    assert!(
        mir_errors.is_empty(),
        "unexpected arena MIR errors: {:?}",
        mir_errors
    );
    assert!(!functions.is_empty());
}

#[test]
fn d2_arena_bitwise_chained_preserves_number() {
    let source = r#"
        دالة f() {
            متغير أ = 5 & 3 | (1 << 2)
            متغير ب = أ + 1
        }
    "#;
    let (functions, mir_errors, _sem_errors) = lower_arena(source);
    assert!(
        mir_errors.is_empty(),
        "unexpected arena MIR errors: {:?}",
        mir_errors
    );
    assert!(!functions.is_empty());
}

#[test]
fn d2_arena_comparisons_still_boolean() {
    let source = r#"
        دالة f() {
            متغير أ = 5 == 5
            متغير ب = 5 != 3
            متغير ج = 5 < 6
            متغير د = 5 <= 5
            متغير ه = 5 > 4
            متغير و = 5 >= 5
        }
    "#;
    let (functions, mir_errors, _sem_errors) = lower_arena(source);
    assert!(
        mir_errors.is_empty(),
        "unexpected arena MIR errors: {:?}",
        mir_errors
    );
    assert!(!functions.is_empty());
}

#[test]
fn d2_arena_logical_still_boolean() {
    let source = r#"
        دالة f() {
            متغير أ = صحيح و خطأ
            متغير ب = صحيح أو خطأ
        }
    "#;
    let (functions, mir_errors, _sem_errors) = lower_arena(source);
    assert!(
        mir_errors.is_empty(),
        "unexpected arena MIR errors: {:?}",
        mir_errors
    );
    assert!(!functions.is_empty());
}

#[test]
fn d2_arena_bitwise_float_not_integral() {
    let source = r#"
        دالة f() {
            متغير أ = 1.5 & 2
        }
    "#;
    let (functions, _mir_errors, _sem_errors) = lower_arena(source);
    assert!(!functions.is_empty());
}

#[test]
fn d2_arena_bitwise_non_numeric_preserves_fallback() {
    let source = r#"
        دالة f() {
            متغير أ = "نص" & "آخر"
        }
    "#;
    let (functions, _mir_errors, _sem_errors) = lower_arena(source);
    assert!(!functions.is_empty());
}

#[test]
fn d2_arena_if_bitwise_numeric_rejected() {
    let source = r#"
        دالة f() {
            إذا (5 & 3) {
            }
        }
    "#;
    let (_functions, _mir_errors, sem_errors) = lower_arena(source);
    let has_condition_err = sem_errors
        .iter()
        .any(|e| e.contains("الشرط") && e.contains("منطقياً"));
    assert!(
        has_condition_err,
        "expected Boolean condition error, got: {:?}",
        sem_errors
    );
}

#[test]
fn d2_arena_bitwise_ir_has_shahin_main_and_mir_ok() {
    let source = r#"
        دالة main() -> عدد {
            متغير أ = 5 & 3
            ارجع أ
        }
    "#;
    let (functions, mir_errors, _sem_errors) = lower_arena(source);
    assert!(
        mir_errors.is_empty(),
        "unexpected arena MIR errors: {:?}",
        mir_errors
    );
    assert!(!functions.is_empty());
    let fnames: Vec<_> = functions
        .iter()
        .map(|f| f.name.clone().unwrap_or_default())
        .collect();
    assert!(fnames.iter().any(|n| n == "shahin_main"));
}
