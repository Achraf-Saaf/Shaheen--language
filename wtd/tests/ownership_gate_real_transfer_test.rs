#[cfg(test)]
mod real_transfer_extraction {
    use shahin::lexer::Lexer;
    use shahin::parser::Parser;
    use shahin::source_manager::FileId;

    #[test]
    fn test_real_parse_basic_move() {
        let source = r#"fn main() {
            let x = 5;
            let y = x;
        }"#;
        let lexer = Lexer::new(source);
        let mut session = shahin::compiler_session::CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let program = parser.parse_program();
        assert!(!program.statements.is_empty());
    }
}
