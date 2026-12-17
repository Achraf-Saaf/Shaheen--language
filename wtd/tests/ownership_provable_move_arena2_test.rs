#[cfg(test)]
mod provable_move_arena_2 {
    use shahin::ast::{StringLiteral, VarStatement};
    use shahin::ast_arena::Node as ArenaNode;
    use shahin::convert::convert_program_with_resolver;
    use shahin::convert::NullResolver;
    use shahin::intern::{InternPool, SpanTable};
    use shahin::lexer::Lexer;
    use shahin::normalizer;
    use shahin::parser::Parser;
    use shahin::source_manager::FileId;

    fn walk_arena<F>(
        arena: &shahin::intern::Arena<ArenaNode>,
        node_id: shahin::intern::NodeId,
        visitor: &mut F,
    ) where
        F: FnMut(shahin::intern::NodeId, &ArenaNode),
    {
        visitor(node_id, arena.get(node_id));
        match arena.get(node_id) {
            ArenaNode::Program { statements, .. } => {
                for s in statements {
                    walk_arena(arena, *s, visitor);
                }
            }
            ArenaNode::BlockStatement { statements, .. } => {
                for s in statements {
                    walk_arena(arena, *s, visitor);
                }
            }
            ArenaNode::LetStatement { value, .. } => {
                walk_arena(arena, *value, visitor);
            }
            ArenaNode::FunctionDeclaration { body, params, .. } => {
                for p in params {
                    walk_arena(arena, *p, visitor);
                }
                walk_arena(arena, *body, visitor);
            }
            ArenaNode::ExpressionStatement { expression, .. } => {
                walk_arena(arena, *expression, visitor);
            }
            _ => {}
        }
    }

    fn find_string_var(statements: &[Box<dyn shahin::ast::Statement>]) -> bool {
        statements.iter().any(|stmt| {
            if let Some(var_stmt) = stmt.as_any().downcast_ref::<VarStatement>() {
                if var_stmt.name.value == "s"
                    && var_stmt
                        .value
                        .as_deref()
                        .and_then(|value| value.as_any().downcast_ref::<StringLiteral>())
                        .is_some()
                {
                    return true;
                }
            }
            if let Some(block) = stmt.as_any().downcast_ref::<shahin::ast::BlockStatement>() {
                return find_string_var(&block.statements);
            }
            if let Some(function) = stmt
                .as_any()
                .downcast_ref::<shahin::ast::FunctionStatement>()
            {
                return find_string_var(&function.body.statements);
            }
            false
        })
    }

    #[test]
    fn test_string_move_arena_site() {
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

        // AST
        assert!(find_string_var(&program.statements));

        // Arena traversal
        let normalized = normalizer::normalize_program(&program);
        let mut pool = InternPool::new();
        let mut spans = SpanTable::new();
        let (arena, root) =
            convert_program_with_resolver(&normalized, &mut pool, &mut spans, &NullResolver);
        let mut found_string_literal = false;
        let mut found_let_in_arena = false;
        walk_arena(&arena, root, &mut |_nid, node| {
            match node {
                ArenaNode::LetStatement { name: _, .. } => {
                    // we need to get name string - pool is separate; but we can detect structure
                    found_let_in_arena = true;
                }
                ArenaNode::StringLiteral { .. } => {
                    found_string_literal = true;
                }
                _ => {}
            }
        });
        assert!(found_let_in_arena);
        assert!(found_string_literal);
    }
}
