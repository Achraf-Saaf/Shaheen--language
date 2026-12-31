use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::normalizer::{merge_entry_prologue_into, normalize_program};
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

#[test]
fn closure_capture_struct_field_type_preserved() {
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

    let mut analyzer = SemanticAnalyzer::new();
    analyzer.analyze_with_arena(&normalized, &mut sema);
    assert!(analyzer.errors().is_empty(), "{:?}", analyzer.errors());

    let lowering = merge_entry_prologue_into(&normalized);
    let all_programs: Vec<&shahin::ast::Program> = vec![&lowering];
    let mut mir_arena = SemanticArena::new();
    let (mir_functions, mir_errors) = shahin::ast_to_mir::generate_mir_from_program(
        &all_programs,
        &analyzer.get_structs_snapshot(),
        &analyzer.get_enums_snapshot(),
        &analyzer.get_required_instantiations_snapshot(),
        &analyzer.get_instantiated_struct_types_snapshot(),
        &mut mir_arena,
    );
    assert!(mir_errors.diagnostics().is_empty(), "{:?}", mir_errors);

    let closure_fn = mir_functions
        .iter()
        .find(|f| f.name.as_deref().map(|n| n.contains("closure")).unwrap_or(false))
        .expect("closure function present");
    // field read should appear as Number somewhere among locals
    let has_field_type = closure_fn.locals.iter().any(|l| mir_arena.type_id_to_shahin_type_opt(l.ty) == Some(shahin::semantic::ShahinType::Number));
    assert!(has_field_type, "field type not preserved");
}

#[test]
fn closure_typed_param_reaches_mir_as_str() {
    let code = r#"
        دالة الرئيسية() {
            متغير س = "abc"
            متغير ز = |ن: نص| { ن }
            متغير النتيجة = ز(س)
            النتيجة
        }
    "#;
    let lexer = shahin::lexer::Lexer::new(code);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = shahin::parser::Parser::new(lexer, &mut session, shahin::source_manager::FileId::new());
    let program = parser.parse_program();
    assert!(parser.errors().is_empty(), "{:?}", parser.errors());
    let normalized = shahin::normalizer::normalize_program(&program);
    let mut analyzer = shahin::semantic::SemanticAnalyzer::new();
    let mut sema = shahin::semantic_arena::SemanticArena::new();
    analyzer.analyze_with_arena(&normalized, &mut sema);
    assert!(analyzer.errors().is_empty(), "{:?}", analyzer.errors());
    let lowering = shahin::normalizer::merge_entry_prologue_into(&normalized);
    let all_programs: Vec<&shahin::ast::Program> = vec![&lowering];
    let mut mir_arena = shahin::semantic_arena::SemanticArena::new();
    let (mir_functions, mir_errors) = shahin::ast_to_mir::generate_mir_from_program(
        &all_programs,
        &analyzer.get_structs_snapshot(),
        &analyzer.get_enums_snapshot(),
        &analyzer.get_required_instantiations_snapshot(),
        &analyzer.get_instantiated_struct_types_snapshot(),
        &mut mir_arena,
    );
    assert!(mir_errors.diagnostics().is_empty(), "{:?}", mir_errors);
    let closure_fn = mir_functions
        .iter()
        .find(|f| f.name.as_deref().map(|n| n.contains("closure")).unwrap_or(false))
        .expect("closure function present");
    let has_str_param = closure_fn.locals.iter().any(|l| {
        mir_arena.type_id_to_shahin_type_opt(l.ty) == Some(shahin::semantic::ShahinType::Str)
    });
    assert!(has_str_param, "typed closure parameter must reach MIR as Str");
}
#[test]
fn closure_body_ending_in_variable_declaration_stays_void() {
    let code = r#"
        دالة الرئيسية() {
            متغير ز = || { متغير س = 5 }
            ز()
        }
    "#;
    let lexer = shahin::lexer::Lexer::new(code);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = shahin::parser::Parser::new(lexer, &mut session, shahin::source_manager::FileId::new());
    let program = parser.parse_program();
    assert!(parser.errors().is_empty(), "{:?}", parser.errors());
    let normalized = shahin::normalizer::normalize_program(&program);
    let mut sema = shahin::semantic_arena::SemanticArena::new();
    let mut analyzer = shahin::semantic::SemanticAnalyzer::new();
    analyzer.analyze_with_arena(&normalized, &mut sema);
    assert!(analyzer.errors().is_empty(), "{:?}", analyzer.errors());
    let lowering = shahin::normalizer::merge_entry_prologue_into(&normalized);
    let all_programs: Vec<&shahin::ast::Program> = vec![&lowering];
    let mut mir_arena = shahin::semantic_arena::SemanticArena::new();
    let (mir_functions, mir_errors) = shahin::ast_to_mir::generate_mir_from_program(
        &all_programs,
        &analyzer.get_structs_snapshot(),
        &analyzer.get_enums_snapshot(),
        &analyzer.get_required_instantiations_snapshot(),
        &analyzer.get_instantiated_struct_types_snapshot(),
        &mut mir_arena,
    );
    assert!(mir_errors.diagnostics().is_empty(), "{:?}", mir_errors);
    let closure_fn = mir_functions
        .iter()
        .find(|f| f.name.as_deref().map(|n| n.contains("closure")).unwrap_or(false))
        .expect("closure function present");
    let ret_tid = closure_fn.return_type.expect("closure return type");
    assert_eq!(
        mir_arena.type_id_to_shahin_type_opt(ret_tid),
        Some(shahin::semantic::ShahinType::Void),
        "closure body ending in a variable declaration must stay Void"
    );
}
