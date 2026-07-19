// ICE Regression: convert.rs VarStatement.value.unwrap()
// Root cause: parser produced VarStatement { value: None } for incomplete input
// Fix: parse_var_statement returns None when parse_expression fails
// Bug: `متغير س =` (no value) would reach convert.rs:30 and panic

#[test]
fn test_incomplete_var_statement_does_not_crash_parser() {
    let lexer = shahin::lexer::Lexer::new("متغير س =");
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = shahin::parser::Parser::new(
        lexer,
        &mut session,
        shahin::source_manager::FileId::new(),
    );
    let program = parser.parse_program();
    // Should not crash; incomplete statement is skipped
    assert_eq!(program.statements.len(), 0);
}

#[test]
fn test_incomplete_var_statement_does_not_crash_converter() {
    let source = "متغير س =";
    let lexer = shahin::lexer::Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = shahin::parser::Parser::new(
        lexer,
        &mut session,
        shahin::source_manager::FileId::new(),
    );
    let program = parser.parse_program();
    let normalized = shahin::normalizer::normalize_program(&program);
    let mut pool = shahin::intern::InternPool::new();
    let mut spans = shahin::intern::SpanTable::new();
    // Should not panic
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        shahin::convert::convert_program(&normalized, &mut pool, &mut spans)
    }));
    assert!(result.is_ok(), "Converter should not panic on incomplete var statement");
}

#[test]
fn test_valid_var_statement_still_works() {
    let lexer = shahin::lexer::Lexer::new("متغير س = 42");
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = shahin::parser::Parser::new(
        lexer,
        &mut session,
        shahin::source_manager::FileId::new(),
    );
    let program = parser.parse_program();
    assert_eq!(program.statements.len(), 1);
}
