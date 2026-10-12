#[cfg(test)]
mod provable_move_arena_2 {
    use shahin::lexer::Lexer;
    use shahin::parser::Parser;
    use shahin::source_manager::FileId;
    use shahin::ast::LetStatement;
    use shahin::ast_arena::Node as ArenaNode;
    use shahin::normalizer;
    use shahin::convert::convert_program_with_resolver;
    use shahin::convert::NullResolver;
    use shahin::intern::{InternPool, SpanTable};

    fn walk_arena<F>(arena: &shahin::intern::Arena<ArenaNode>, node_id: shahin::intern::NodeId, visitor: &mut F) where F: FnMut(shahin::intern::NodeId, &ArenaNode) {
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

    #[test]
    fn test_string_move_arena_site() {
        let source = r#"fn foo() {
            let s = "hi";
        }"#;
        let lexer = Lexer::new(source);
        let mut session = shahin::compiler_session::CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let program = parser.parse_program();
        
        // AST
        let mut found_ast = false;
        for stmt in &program.statements {
            if let Some(let_stmt) = stmt.as_any().downcast_ref::<LetStatement>() {
                if let_stmt.name.value == "s" {
                    // check if string literal
                    if let Some(slit) = let_stmt.value.as_any().downcast_ref::<shahin::ast::StringLiteral>() {
                        found_ast = true;
                    }
                }
            }
        }
        assert!(found_ast);
        
        // Arena traversal
        let normalized = normalizer::normalize_program(&program);
        let mut pool = InternPool::new();
        let mut spans = SpanTable::new();
        let (arena, root) = convert_program_with_resolver(&normalized, &mut pool, &mut spans, &NullResolver);
        let mut found_string_literal = false;
        let mut found_let_in_arena = false;
        walk_arena(&arena, root, &mut |nid, node| {
            match node {
                ArenaNode::LetStatement { name, .. } => {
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
