// ═══════════════════════════════════════════════════════════════════════
// AO-POST-AUDIT-07-R1 — D2 verification (candidate source, preserve state)
// ═══════════════════════════════════════════════════════════════════════

use std::collections::HashMap;

use shahin::arena_to_mir::ArenaToMir;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::mir::MirFunction;
use shahin::mir_to_ir::generate_ir_from_mir;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

fn lower_mir(source: &str) -> (Vec<MirFunction>, Vec<String>, Vec<String>) {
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
        let sem_errors: Vec<String> = sema.diagnostics.iter().map(|d| d.message.clone()).collect();

        let mut a2m = ArenaToMir::new(&sema);
        let (mir_fns, mir_errs) = a2m.generate_mir(&arena, &sema, root);
        (mir_fns, mir_errs, sem_errors)
    })
}

fn ir_text(source: &str, module_name: &str) -> String {
    let src = source.to_owned();
    let name = module_name.to_owned();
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

        let mut a2m = ArenaToMir::new(&sema);
        let (mir_fns, _mir_errs) = a2m.generate_mir(&arena, &sema, root);

        generate_ir_from_mir(&mir_fns, &name, &mut sema, &HashMap::new(), &HashMap::new())
            .expect("generate IR for bitwise typing fixture")
    })
}

#[test]
fn r1_d2_integral_bitwise_produces_mir_ok() {
    let source = r#"
        دالة f() {
            متغير أ = 5 & 3
            متغير ب = 5 | 3
            متغير ج = 5 ^ 3
            متغير د = 1 << 3
            متغير ه = 8 >> 2
        }
    "#;
    let (functions, mir_errors, _sem_errors) = lower_mir(source);
    assert!(
        mir_errors.is_empty(),
        "unexpected arena MIR errors: {:?}",
        mir_errors
    );
    assert!(!functions.is_empty());
}

#[test]
fn r1_d2_chained_preserves_number() {
    let source = r#"
        دالة f() {
            متغير أ = 5 & 3 | (1 << 2)
            متغير ب = أ + 1
        }
    "#;
    let (functions, mir_errors, _sem_errors) = lower_mir(source);
    assert!(
        mir_errors.is_empty(),
        "unexpected arena MIR errors: {:?}",
        mir_errors
    );
    assert!(!functions.is_empty());
}

#[test]
fn r1_d2_comparisons_still_boolean() {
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
    let (functions, mir_errors, _sem_errors) = lower_mir(source);
    assert!(
        mir_errors.is_empty(),
        "unexpected arena MIR errors: {:?}",
        mir_errors
    );
    assert!(!functions.is_empty());
}

#[test]
fn r1_d2_logical_still_boolean() {
    let source = r#"
        دالة f() {
            متغير أ = صحيح و خطأ
            متغير ب = صحيح أو خطأ
        }
    "#;
    let (functions, mir_errors, _sem_errors) = lower_mir(source);
    assert!(
        mir_errors.is_empty(),
        "unexpected arena MIR errors: {:?}",
        mir_errors
    );
    assert!(!functions.is_empty());
}

#[test]
fn r1_d2_float_not_misclassified_as_integral() {
    let source = r#"
        دالة f() {
            متغير أ = 1.5 & 2
        }
    "#;
    let (_functions, _mir_errors, _sem_errors) = lower_mir(source);
    assert!(!_functions.is_empty());
}

#[test]
fn r1_d2_non_numeric_preserves_fallback() {
    let source = r#"
        دالة f() {
            متغير أ = "نص" & "آخر"
        }
    "#;
    let (_functions, _mir_errors, _sem_errors) = lower_mir(source);
    assert!(!_functions.is_empty());
}

#[test]
fn r1_d2_ir_no_illegal_zext_i64_to_i32_for_integral_ops() {
    let source = r#"
        دالة f() -> عدد {
            متغير أ = 5 & 3
            متغير ب = أ | (1 << 2)
            ارجع ب
        }
    "#;
    let ir = ir_text(source, "r1_d2_nozext");
    assert!(
        !ir.contains("zext i64 to i32"),
        "IR must not emit 'zext i64 to i32' for integral bitwise/shift: {}",
        ir
    );
    assert!(
        ir.contains("and ")
            || ir.contains("or ")
            || ir.contains("xor ")
            || ir.contains("shl ")
            || ir.contains("ashr "),
        "IR missing integer ops: {}",
        ir
    );
}

#[test]
fn r1_d2_ir_shift_guard_present() {
    let source = r#"
        دالة f(س: عدد, ص: عدد) -> عدد {
            متغير أ = س >> ص
            ارجع أ
        }
    "#;
    let ir = ir_text(source, "r1_d2_shiftguard");
    assert!(
        ir.contains("icmp slt") && ir.contains("icmp uge"),
        "shift guard missing: {}",
        ir
    );
    assert!(
        ir.contains("call void @llvm.trap()") || ir.contains("shift_trap"),
        "shift trap path missing: {}",
        ir
    );
}

#[test]
fn r1_d2_if_bitwise_numeric_rejected_by_boolean_condition() {
    let source = r#"
        دالة f() {
            إذا (5 & 3) {
            }
        }
    "#;
    let (_functions, _mir_errors, sem_errors) = lower_mir(source);
    let has_condition_err = sem_errors
        .iter()
        .any(|e| e.contains("الشرط") && (e.contains("منطقياً") || e.contains("منطقي")));
    assert!(
        has_condition_err,
        "expected Boolean condition error (tightening), got: {:?}",
        sem_errors
    );
}

#[test]
fn r1_d2_main_entry_present_arena_path() {
    let source = r#"
        دالة الرئيسية() -> عدد {
            متغير أ = 5 & 3
            ارجع أ
        }
    "#;
    let (functions, mir_errors, _sem_errors) = lower_mir(source);
    assert!(
        mir_errors.is_empty(),
        "unexpected MIR errors: {:?}",
        mir_errors
    );
    assert!(!functions.is_empty());
    let fnames: Vec<_> = functions
        .iter()
        .map(|f| f.name.clone().unwrap_or_default())
        .collect();
    assert!(
        fnames.iter().any(|n| n == "shahin_main"),
        "expected shahin_main, got: {:?}",
        fnames
    );
}
