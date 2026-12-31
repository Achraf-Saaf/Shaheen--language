#[cfg(test)]
mod real_arena_traversal {
    use shahin::convert::convert_program_with_resolver;
    use shahin::convert::NullResolver;
    use shahin::intern::{InternPool, SpanTable};
    use shahin::lexer::Lexer;
    use shahin::normalizer;
    use shahin::parser::Parser;
    use shahin::source_manager::FileId;

    #[test]
    fn test_arena_traverse_real_let() {
        let source = r#"fn main() {
            let x = 5;
            let y = x;
        }"#;
        let lexer = Lexer::new(source);
        let mut session = shahin::compiler_session::CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let program = parser.parse_program();
        let normalized = normalizer::normalize_program(&program);
        let mut pool = InternPool::new();
        let mut spans = SpanTable::new();
        let (arena, root) =
            convert_program_with_resolver(&normalized, &mut pool, &mut spans, &NullResolver);
        // Traverse - arena is Arena<Node>
        let _root_node = arena.get(root);
        // Basic sanity check
        assert!(arena.len() > 0);
    }
}
