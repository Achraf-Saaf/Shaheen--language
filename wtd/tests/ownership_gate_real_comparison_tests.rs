#[cfg(test)]
mod real_transfer_comparison {
    use shahin::lexer::Lexer;
    use shahin::parser::Parser;
    use shahin::source_manager::FileId;
    use shahin::ast::{LetStatement, Identifier};
    use shahin::normalizer;
    use shahin::convert::convert_program_with_resolver;
    use shahin::convert::NullResolver;
    use shahin::intern::{InternPool, SpanTable};

    #[derive(Debug, Clone)]
    struct AstTransferSite {
        root_symbol_name: String,
        has_initializer_ident: bool,
        init_ident_name: Option<String>,
        source_span_file: u32,
    }

    #[derive(Debug, Clone)]
    struct ArenaInfo {
        arena_len: usize,
        has_root: bool,
    }

    #[test]
    fn test_ast_extract_real_move_site() {
        let source = r#"fn main() {
            let x = 5;
            let y = x;
        }"#;
        let lexer = Lexer::new(source);
        let mut session = shahin::compiler_session::CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let program = parser.parse_program();
        let mut sites = Vec::new();
        for stmt in &program.statements {
            if let Some(let_stmt) = stmt.as_any().downcast_ref::<LetStatement>() {
                let mut init_ident_name = None;
                let mut has_init_ident = false;
                if let Some(init) = let_stmt.value.as_any().downcast_ref::<Identifier>() {
                    has_init_ident = true;
                    init_ident_name = Some(init.value.clone());
                }
                sites.push(AstTransferSite {
                    root_symbol_name: let_stmt.name.value.clone(),
                    has_initializer_ident: has_init_ident,
                    init_ident_name,
                    source_span_file: program.span.file.as_u32(),
                });
            }
        }
        assert!(sites.len() > 0, "Should find at least one let");
        let y_site = sites.iter().find(|s| s.root_symbol_name == "y");
        assert!(y_site.is_some(), "Should find let y");
        assert!(y_site.unwrap().has_initializer_ident);
        assert_eq!(y_site.unwrap().init_ident_name.as_deref(), Some("x"));
    }

    #[test]
    fn test_arena_load_real_for_comparison() {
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
        let (arena, root) = convert_program_with_resolver(&normalized, &mut pool, &mut spans, &NullResolver);
        let _ = arena.get(root);
        assert!(arena.len() > 0);
    }
}
