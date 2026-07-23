use std::collections::HashMap;
use shahin::arena_to_mir::ArenaToMir;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::mir_to_ir::generate_ir_from_mir;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

fn compile_arena_to_ir(source: &str) -> Result<String, Vec<String>> {
    let lexer = Lexer::new(source);
    let mut _session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut _session, FileId::new());
    let program = parser.parse_program();
    if !parser.errors().is_empty() {
        return Err(parser.errors().to_vec());
    }

    let normalized = normalize_program(&program);

    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);

    let mut sema = SemanticArena::new();
    sema.analyze(&arena, root, &pool);
    if !sema.valid {
        let errors: Vec<String> = sema.diagnostics.iter().map(|d| d.message.clone()).collect();
        return Err(errors);
    }

    let semantic = shahin::semantic_arena::SemanticArena::new();
    let mut a2m = ArenaToMir::new(&pool);
    let (mir_functions, mir_errors) = a2m.generate_mir(&arena, &semantic, root);
    if !mir_errors.is_empty() {
        return Err(mir_errors);
    }

    let ir = generate_ir_from_mir(
        &mir_functions,
        "test_module",
        a2m.type_context,
        &mut sema,
        &mut pool,
        &HashMap::new(),
        &HashMap::new(),
    );

    Ok(ir)
}

#[test]
fn test_arena_empty_function() {
    let source = "دالة foo() { }";
    let ir = compile_arena_to_ir(source).unwrap();
    assert!(ir.contains("w_foo"), "IR should contain function name 'w_foo'\n{}", ir);
}

#[test]
fn test_arena_let_number() {
    let source = "دالة foo() { متغير س = 42; }";
    let ir = compile_arena_to_ir(source).unwrap();
    assert!(ir.contains("define i64 @w_foo"));
    assert!(ir.contains("alloca i64"));
}

#[test]
fn test_arena_binary_op() {
    let source = "دالة foo() { متغير س = 1 + 2; }";
    let ir = compile_arena_to_ir(source).unwrap();
    assert!(ir.contains("define i64 @w_foo"));
}

#[test]
fn test_arena_binary_op_mul() {
    let source = "دالة foo() { متغير س = 3 * 7; }";
    let ir = compile_arena_to_ir(source).unwrap();
    assert!(ir.contains("mul i64"));
}

#[test]
fn test_arena_binary_op_sub() {
    let source = "دالة foo() { متغير س = 10 - 4; }";
    let ir = compile_arena_to_ir(source).unwrap();
    assert!(ir.contains("sub i64"));
}

#[test]
fn test_arena_binary_op_div() {
    let source = "دالة foo() { متغير س = 20 / 5; }";
    let ir = compile_arena_to_ir(source).unwrap();
    assert!(ir.contains("sdiv i64"));
}

#[test]
fn test_arena_return_constant() {
    let source = "دالة foo() -> عدد { أرجع 99; }";
    let ir = compile_arena_to_ir(source).unwrap();
    assert!(ir.contains("ret i64 99"));
}

#[test]
fn test_arena_if_statement() {
    let source = "\
دالة foo() {
    متغير س = 1;
    إذا س == 1 {
        متغير ص = 2;
    }
}";
    let ir = compile_arena_to_ir(source).unwrap();
    assert!(ir.contains("switch i64"), "IR should contain switch i64\n{}", ir);
}

#[test]
fn test_arena_if_else_statement() {
    let source = "\
دالة foo() {
    متغير س = 1;
    إذا س == 1 {
        متغير ص = 2;
    } وإلا {
        متغير ع = 3;
    }
}";
    let ir = compile_arena_to_ir(source).unwrap();
    assert!(ir.contains("switch i64"), "if-else: IR should contain switch i64\n{}", ir);
}

#[test]
fn test_arena_assignment() {
    let source = "\
دالة foo() {
    متغير س = 1;
    س = س + 1;
}";
    let ir = compile_arena_to_ir(source).unwrap();
    assert!(ir.contains("store i64"));
    assert!(ir.contains("add i64"));
}

#[test]
fn test_arena_let_bool() {
    let source = "دالة foo() { متغير س = صحيح; }";
    let ir = compile_arena_to_ir(source).unwrap();
    assert!(ir.contains("store i64 1"));
}

#[test]
fn test_arena_main_function() {
    let source = "\
دالة الرئيسية() {
    متغير س = 42;
}";
    let ir = compile_arena_to_ir(source).unwrap();
    assert!(ir.contains("define i64 @shahin_main"));
    assert!(ir.contains("define i32 @main"));
    assert!(ir.contains("call i64 @shahin_main"));
}

#[test]
fn test_arena_multiple_locals() {
    let source = "\
دالة foo() {
    متغير أ = 1;
    متغير ب = 2;
    متغير ج = 3;
}";
    let ir = compile_arena_to_ir(source).unwrap();
    assert!(ir.contains("define i64 @w_foo"));
    for i in 0..3 {
        assert!(ir.contains(format!("%{0} = alloca i64", i).as_str()));
    }
}

#[test]
fn test_arena_expression_statement() {
    let source = "\
دالة foo() {
    5 + 3;
}";
    let ir = compile_arena_to_ir(source).unwrap();
    assert!(ir.contains("add i64 5, 3"));
}

#[test]
fn test_arena_prefix_neg() {
    let source = "\
دالة foo() {
    متغير س = -5;
}";
    let ir = compile_arena_to_ir(source).unwrap();
    assert!(ir.contains("sub i64 0"));
}

#[test]
fn test_arena_not_prefix() {
    let source = "\
دالة foo() {
    متغير س = !صحيح;
}";
    let ir = compile_arena_to_ir(source).unwrap();
    assert!(ir.contains("xor i64 1, -1"), "not/! should generate xor i64 1, -1\n{}", ir);
}

#[test]
fn test_arena_not_arabic() {
    let source = "\
دالة foo() {
    متغير س = ليس صحيح;
}";
    let ir = compile_arena_to_ir(source).unwrap();
    assert!(ir.contains("xor i64"), "Arabic ليس should generate xor\n{}", ir);
}

#[test]
fn test_arena_if_with_not() {
    let source = "\
دالة foo() {
    متغير س = 1;
    إذا ليس(س == 1) {
        متغير ص = 2;
    }
}";
    let ir = compile_arena_to_ir(source).unwrap();
    assert!(ir.contains("switch i64"), "if-not should contain switch\n{}", ir);
}

#[test]
fn test_arena_for_loop() {
    let source = "\
دالة foo() {
    لكل س من 1 إلى 5 {
        متغير ص = س;
    }
}";
    let ir = compile_arena_to_ir(source).unwrap();
    assert!(ir.contains("icmp sle"), "for-loop should contain icmp sle (<=)\n{}", ir);
    assert!(ir.contains("add i64"), "for-loop should contain add i64 (increment)\n{}", ir);
}

#[test]
fn test_arena_struct_literal() {
    let source = "\
هيكل نقطة {
    س: عدد,
    ص: عدد,
}
دالة foo() {
    متغير ن = نقطة { س: 1, ص: 2 };
}";
    let ir = compile_arena_to_ir(source).unwrap();
    assert!(ir.contains("alloca"), "struct literal should have alloca\n{}", ir);
}

#[test]
fn test_arena_field_access() {
    let source = "\
هيكل نقطة {
    س: عدد,
    ص: عدد,
}
دالة foo() {
    متغير ن = نقطة { س: 1, ص: 2 };
    متغير س = ن.س;
}";
    let ir = compile_arena_to_ir(source).unwrap_or_else(|e| {
        panic!("compile_arena_to_ir failed: {:?}", e);
    });
    eprintln!("IR for field_access:\n{}", ir);
    assert!(ir.contains("getelementptr"), "field access should contain getelementptr\n{}", ir);
}
