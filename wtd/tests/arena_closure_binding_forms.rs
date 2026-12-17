use shahin::arena_to_mir::ArenaToMir;
use shahin::ast_arena::Node;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::mir_to_ir::generate_ir_from_mir;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use std::collections::HashMap;

fn compile_arena_to_ir(source: &str) -> Result<String, Vec<String>> {
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    if !parser.errors().is_empty() {
        return Err(parser.errors().to_vec());
    }

    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);

    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    if !sema.valid {
        return Err(sema.diagnostics.iter().map(|d| d.message.clone()).collect());
    }

    let mut a2m = ArenaToMir::new(&sema);
    let (mir_functions, mir_errors) = a2m.generate_mir(&arena, &sema, root);
    if !mir_errors.is_empty() {
        return Err(mir_errors);
    }

    generate_ir_from_mir(&mir_functions, "test_module", &mut sema, &HashMap::new())
        .map_err(|e| vec![format!("LLVM generation failed: {e}")])
}

fn assert_closure_returns_number(ir: &str, expected_closure_symbol: &str) {
    assert!(
        !ir.contains("alloca void,"),
        "closure result must not be void\n{}",
        ir
    );
    assert!(
        ir.lines()
            .any(|line| line.starts_with("define i64 @") && line.contains("closure")),
        "closure definition must return i64\n{}",
        ir
    );
    assert!(
        ir.contains(&format!("call i64 @{}", expected_closure_symbol)),
        "call must target {} with an i64 result\n{}",
        expected_closure_symbol,
        ir
    );
}

#[test]
fn arena_closure_bound_with_const_returns_value() {
    let source = r#"
        هيكل نقطة { قيم: عدد }

        دالة الرئيسية() {
            متغير س = نقطة { قيم: 10 }
            ثابت ز = || { س.قيم + 1 }
            متغير النتيجة = ز()
            النتيجة
        }
    "#;
    let ir = compile_arena_to_ir(source).unwrap_or_else(|e| panic!("compile failed: {:?}", e));
    assert_closure_returns_number(&ir, "w_closure_1");
}

#[test]
fn arena_closure_one_capture_two_typed_params_call_arity() {
    let source = r#"
        هيكل نقطة { قيم: عدد }

        دالة الرئيسية() {
            متغير س = نقطة { قيم: 10 }
            متغير ز = |أ: عدد, ب: عدد| { س.قيم + أ + ب }
            متغير النتيجة = ز(1, 2)
            النتيجة
        }
    "#;
    let ir = compile_arena_to_ir(source).unwrap_or_else(|e| panic!("compile failed: {:?}", e));
    assert_closure_returns_number(&ir, "w_closure_1");
}

#[test]
fn arena_closure_one_capture_two_typed_params_ir_param_count() {
    let source = r#"
        هيكل نقطة { قيم: عدد }

        دالة الرئيسية() {
            متغير س = نقطة { قيم: 10 }
            متغير ز = |أ: عدد, ب: عدد| { س.قيم + أ + ب }
            متغير النتيجة = ز(1, 2)
            النتيجة
        }
    "#;
    let ir = compile_arena_to_ir(source).unwrap_or_else(|e| panic!("compile failed: {:?}", e));
    let def = ir
        .lines()
        .find(|l| l.starts_with("define i64 @") && l.contains("closure"))
        .expect("closure definition");
    let params = def
        .split('(')
        .nth(1)
        .and_then(|s| s.split(')').next())
        .unwrap_or("");
    let count = if params.trim().is_empty() { 0 } else { params.split(',').count() };
    assert_eq!(count, 3, "closure IR parameter count mismatch:\n{}", def);
}

#[test]
fn arena_closure_no_capture_returns_constant() {
    let source = r#"
        دالة الرئيسية() {
            ثابت ز = || { 5 }
            متغير النتيجة = ز()
            النتيجة
        }
    "#;
    let ir = compile_arena_to_ir(source).unwrap_or_else(|e| panic!("compile failed: {:?}", e));
    assert_closure_returns_number(&ir, "w_closure_1");
}

#[test]
fn arena_closure_mut_binding_returns_value() {
    let source = r#"
        دالة الرئيسية() {
            متغير ز = || { 7 }
            متغير النتيجة = ز()
            النتيجة
        }
    "#;
    let ir = compile_arena_to_ir(source).unwrap_or_else(|e| panic!("compile failed: {:?}", e));
    assert_closure_returns_number(&ir, "w_closure_1");
}

#[test]
fn arena_closure_capture_value_returns_value() {
    let source = r#"
        هيكل نقطة { قيم: عدد }

        دالة الرئيسية() {
            متغير س = نقطة { قيم: 10 }
            متغير ز = || { س.قيم }
            متغير النتيجة = ز()
            النتيجة
        }
    "#;
    let ir = compile_arena_to_ir(source).unwrap_or_else(|e| panic!("compile failed: {:?}", e));
    assert_closure_returns_number(&ir, "w_closure_1");
}

#[test]
fn arena_closure_two_captures_returns_value() {
    let source = r#"
        هيكل نقطة { قيم: عدد }

        دالة الرئيسية() {
            متغير س = نقطة { قيم: 10 }
            متغير ص = نقطة { قيم: 20 }
            متغير ز = || { س.قيم + ص.قيم }
            متغير النتيجة = ز()
            النتيجة
        }
    "#;
    let ir = compile_arena_to_ir(source).unwrap_or_else(|e| panic!("compile failed: {:?}", e));
    assert_closure_returns_number(&ir, "w_closure_1");
}

#[test]
fn arena_closure_untyped_params_returns_value() {
    let source = r#"
        دالة الرئيسية() {
            متغير ز = |أ, ب| { أ + ب }
            متغير النتيجة = ز(1, 2)
            النتيجة
        }
    "#;
    let ir = compile_arena_to_ir(source).unwrap_or_else(|e| panic!("compile failed: {:?}", e));
    assert_closure_returns_number(&ir, "w_closure_1");
}
