#[cfg(test)]
mod real_transfer_comparison {
    use shahin::ast::{Identifier, VarStatement};
    use shahin::convert::convert_program_with_resolver;
    use shahin::convert::NullResolver;
    use shahin::intern::{InternPool, SpanTable};
    use shahin::lexer::Lexer;
    use shahin::normalizer;
    use shahin::parser::Parser;
    use shahin::source_manager::FileId;

    const SOURCE: &str = concat!(
        "\u{062f}\u{0627}\u{0644}\u{0629} main() {\n",
        "    \u{0645}\u{062a}\u{063a}\u{064a}\u{0631} x = 5;\n",
        "    \u{0645}\u{062a}\u{063a}\u{064a}\u{0631} y = x;\n",
        "}"
    );

    #[derive(Debug, Clone)]
    struct AstTransferSite {
        root_symbol_name: String,
        has_initializer_ident: bool,
        init_ident_name: Option<String>,
    }

    fn collect_transfer_sites(
        statements: &[Box<dyn shahin::ast::Statement>],
        sites: &mut Vec<AstTransferSite>,
    ) {
        for stmt in statements {
            if let Some(let_stmt) = stmt.as_any().downcast_ref::<VarStatement>() {
                let init_ident = let_stmt
                    .value
                    .as_deref()
                    .and_then(|init| init.as_any().downcast_ref::<Identifier>());
                sites.push(AstTransferSite {
                    root_symbol_name: let_stmt.name.value.clone(),
                    has_initializer_ident: init_ident.is_some(),
                    init_ident_name: init_ident.map(|ident| ident.value.clone()),
                });
            }
            if let Some(block) = stmt.as_any().downcast_ref::<shahin::ast::BlockStatement>() {
                collect_transfer_sites(&block.statements, sites);
            }
            if let Some(function) = stmt
                .as_any()
                .downcast_ref::<shahin::ast::FunctionStatement>()
            {
                collect_transfer_sites(&function.body.statements, sites);
            }
        }
    }

    #[test]
    fn test_ast_extract_real_move_site() {
        let source = SOURCE;
        let lexer = Lexer::new(source);
        let mut session = shahin::compiler_session::CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let program = parser.parse_program();
        assert!(
            parser.errors().is_empty(),
            "source should parse: {:?}",
            parser.errors()
        );
        let mut sites = Vec::new();
        collect_transfer_sites(&program.statements, &mut sites);
        assert!(sites.len() > 0, "Should find at least one let");
        let y_site = sites.iter().find(|s| s.root_symbol_name == "y");
        assert!(y_site.is_some(), "Should find let y");
        assert!(y_site.unwrap().has_initializer_ident);
        assert_eq!(y_site.unwrap().init_ident_name.as_deref(), Some("x"));
    }

    #[test]
    fn test_arena_load_real_for_comparison() {
        let source = SOURCE;
        let lexer = Lexer::new(source);
        let mut session = shahin::compiler_session::CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let program = parser.parse_program();
        let normalized = normalizer::normalize_program(&program);
        let mut pool = InternPool::new();
        let mut spans = SpanTable::new();
        let (arena, root) =
            convert_program_with_resolver(&normalized, &mut pool, &mut spans, &NullResolver);
        let _ = arena.get(root);
        assert!(arena.len() > 0);
    }
}
