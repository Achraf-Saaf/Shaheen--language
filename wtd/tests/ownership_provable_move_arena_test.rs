#[cfg(test)]
mod provable_move_arena {
    use shahin::ast::{StringLiteral, VarStatement};
    use shahin::ast_arena::Node as ArenaNode;
    use shahin::convert::convert_program_with_resolver;
    use shahin::convert::NullResolver;
    use shahin::intern::{InternPool, SpanTable};
    use shahin::lexer::Lexer;
    use shahin::normalizer;
    use shahin::parser::Parser;
    use shahin::source_manager::FileId;

    #[derive(Debug, Clone)]
    struct AstMoveSite {
        dest_name: String,
        is_string_init: bool,
    }

    fn collect_move_sites(
        statements: &[Box<dyn shahin::ast::Statement>],
        sites: &mut Vec<AstMoveSite>,
    ) {
        for stmt in statements {
            if let Some(var_stmt) = stmt.as_any().downcast_ref::<VarStatement>() {
                let is_string_init = var_stmt
                    .value
                    .as_deref()
                    .and_then(|value| value.as_any().downcast_ref::<StringLiteral>())
                    .is_some();
                sites.push(AstMoveSite {
                    dest_name: var_stmt.name.value.clone(),
                    is_string_init,
                });
            }
            if let Some(block) = stmt.as_any().downcast_ref::<shahin::ast::BlockStatement>() {
                collect_move_sites(&block.statements, sites);
            }
            if let Some(function) = stmt
                .as_any()
                .downcast_ref::<shahin::ast::FunctionStatement>()
            {
                collect_move_sites(&function.body.statements, sites);
            }
        }
    }

    #[test]
    fn test_string_move_ast_and_arena() {
        let source = concat!(
            "\u{062f}\u{0627}\u{0644}\u{0629} foo() {\n",
            "    \u{0645}\u{062a}\u{063a}\u{064a}\u{0631} s = \"hi\";\n",
            "}"
        );
        let lexer = Lexer::new(source);
        let mut session = shahin::compiler_session::CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let program = parser.parse_program();
        assert!(
            parser.errors().is_empty(),
            "source should parse: {:?}",
            parser.errors()
        );

        // AST extraction
        let mut ast_sites = Vec::new();
        collect_move_sites(&program.statements, &mut ast_sites);
        assert!(ast_sites.len() > 0);
        let s_site = ast_sites.iter().find(|x| x.dest_name == "s");
        assert!(s_site.is_some());
        assert!(s_site.unwrap().is_string_init);

        // Arena
        let normalized = normalizer::normalize_program(&program);
        let mut pool = InternPool::new();
        let mut spans = SpanTable::new();
        let (arena, root) =
            convert_program_with_resolver(&normalized, &mut pool, &mut spans, &NullResolver);
        let root_node = arena.get(root);
        assert!(arena.len() > 0);
    }
}
