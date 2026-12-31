#[cfg(test)]
mod real_structure_mapping_tests {
    #[test]
    fn test_program_id_has_file_from_real_program() {
        let source = r#"fn main() {
            let x = 5;
            let y = x;
        }"#;
        let lexer = shahin::lexer::Lexer::new(source);
        let mut _session = shahin::compiler_session::CompilerSession::default();
        let mut parser = shahin::parser::Parser::new(
            lexer,
            &mut _session,
            shahin::source_manager::FileId::new(),
        );
        let program = parser.parse_program();
        assert!(program.span.file.as_u32() > 0);
    }
}
