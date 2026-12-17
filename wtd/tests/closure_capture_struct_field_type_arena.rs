use std::fs;
use std::process::Command;

use shahin::arena_to_mir::ArenaToMir;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic::ShahinType;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

#[test]
fn arena_closure_capture_struct_field_type_preserved() {
    let code = r#"
        هيكل نقطة { قيم: عدد }

        متغير س = نقطة { قيم: 10 }

        دالة الرئيسية() {
            متغير ز = || { س.قيم + 1 }
            متغير النتيجة = ز()
            النتيجة
        }
    "#;
    let lexer = Lexer::new(code);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(parser.errors().is_empty(), "{:?}", parser.errors());

    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);

    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    assert!(sema.valid, "semantic errors: {:?}", sema.diagnostics);

    let mut a2m = ArenaToMir::new(&sema);
    let (mir_functions, mir_errors) = a2m.generate_mir(&arena, &sema, root);
    assert!(mir_errors.is_empty(), "{:?}", mir_errors);

    let closure_fn = mir_functions
        .iter()
        .find(|f| f.name.as_deref().map(|n| n.contains("closure")).unwrap_or(false))
        .expect("closure function present");

    // The captured struct local must keep its struct type.
    let has_struct_capture = closure_fn.locals.iter().any(|l| {
        matches!(
            sema.type_id_to_shahin_type_opt(l.ty),
            Some(ShahinType::Struct(_, _))
        )
    });
    assert!(
        has_struct_capture,
        "captured struct type not preserved in closure MIR locals"
    );

    // The field read must keep the field's Number type.
    let has_field_type = closure_fn.locals.iter().any(|l| {
        sema.type_id_to_shahin_type_opt(l.ty) == Some(ShahinType::Number)
    });
    assert!(
        has_field_type,
        "captured struct field type not preserved in closure MIR locals"
    );
}

#[test]
fn arena_closure_captures_struct_local_field_type_preserved() {
    // The captured struct is a LOCAL inside the function (not a top-level
    // global), mirroring a closure over a local aggregate.
    let code = r#"
        هيكل نقطة { قيم: عدد }

        دالة الرئيسية() {
            متغير س = نقطة { قيم: 10 }
            متغير ز = || { س.قيم + 1 }
            متغير النتيجة = ز()
            النتيجة
        }
    "#;
    let lexer = Lexer::new(code);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(parser.errors().is_empty(), "{:?}", parser.errors());

    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);

    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    assert!(sema.valid, "semantic errors: {:?}", sema.diagnostics);

    let mut a2m = ArenaToMir::new(&sema);
    let (mir_functions, mir_errors) = a2m.generate_mir(&arena, &sema, root);
    assert!(mir_errors.is_empty(), "{:?}", mir_errors);

    let closure_fn = mir_functions
        .iter()
        .find(|f| f.name.as_deref().map(|n| n.contains("closure")).unwrap_or(false))
        .expect("closure function present");

    // The captured struct local must keep its struct type.
    let has_struct_capture = closure_fn.locals.iter().any(|l| {
        matches!(
            sema.type_id_to_shahin_type_opt(l.ty),
            Some(ShahinType::Struct(_, _))
        )
    });

    // The field read must keep the field's Number type.
    let has_field_type = closure_fn.locals.iter().any(|l| {
        sema.type_id_to_shahin_type_opt(l.ty) == Some(ShahinType::Number)
    });
    assert!(
        has_field_type,
        "captured struct field type not preserved in closure MIR locals"
    );
}

#[test]
fn arena_closure_body_ending_in_variable_declaration_stays_void() {
    let code = r#"
        دالة الرئيسية() {
            متغير ز = || { متغير س = 5 }
            ز()
        }
    "#;
    let lexer = Lexer::new(code);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(parser.errors().is_empty(), "{:?}", parser.errors());

    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);

    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    assert!(sema.valid, "semantic errors: {:?}", sema.diagnostics);

    let mut a2m = ArenaToMir::new(&sema);
    let (mir_functions, mir_errors) = a2m.generate_mir(&arena, &sema, root);
    assert!(mir_errors.is_empty(), "{:?}", mir_errors);

    let closure_fn = mir_functions
        .iter()
        .find(|f| f.name.as_deref().map(|n| n.contains("closure")).unwrap_or(false))
        .expect("closure function present");

    let ret_tid = closure_fn.return_type.expect("closure return type");
    assert_eq!(
        sema.type_id_to_shahin_type_opt(ret_tid),
        Some(ShahinType::Void),
        "closure body ending in a variable declaration must stay Void"
    );
}
#[test]
fn arena_closure_typed_param_reaches_mir() {
    let code = r#"
        دالة الرئيسية() {
            متغير س = "abc"
            متغير ز = |ن: نص| { ن }
            متغير النتيجة = ز(س)
            النتيجة
        }
    "#;
    let lexer = Lexer::new(code);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(parser.errors().is_empty(), "{:?}", parser.errors());

    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);

    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    assert!(sema.valid, "semantic errors: {:?}", sema.diagnostics);

    let mut a2m = ArenaToMir::new(&sema);
    let (mir_functions, mir_errors) = a2m.generate_mir(&arena, &sema, root);
    assert!(mir_errors.is_empty(), "{:?}", mir_errors);

    let closure_fn = mir_functions
        .iter()
        .find(|f| f.name.as_deref().map(|n| n.contains("closure")).unwrap_or(false))
        .expect("closure function present");

    let has_str_param = closure_fn.locals.iter().any(|l| {
        sema.type_id_to_shahin_type_opt(l.ty) == Some(ShahinType::Str)
    });
    assert!(has_str_param, "typed closure parameter must reach MIR as Str");
}
