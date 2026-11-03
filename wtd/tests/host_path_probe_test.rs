#[cfg(test)]
mod host_path_probe {
    use shahin::ast::{StringLiteral, VarStatement};
    use shahin::ast_arena::Node as ArenaNode;
    use shahin::convert::convert_program_with_resolver;
    use shahin::convert::NullResolver;
    use shahin::intern::{InternPool, NodeId, SpanTable};
    use shahin::lexer::Lexer;
    use shahin::normalizer;
    use shahin::parser::Parser;
    use shahin::source_manager::FileId;

    #[derive(Debug, Clone)]
    struct PathElem {
        kind: &'static str,
        idx: Option<usize>,
    }

    fn record_ast_path(program: &shahin::ast::Program) -> Vec<PathElem> {
        let mut path = vec![PathElem {
            kind: "Program",
            idx: None,
        }];
        // function at 0
        path.push(PathElem {
            kind: "Function",
            idx: Some(0),
        });
        fn find_var_statement(statements: &[Box<dyn shahin::ast::Statement>]) -> Option<usize> {
            for (stmt_idx, stmt) in statements.iter().enumerate() {
                if let Some(var_stmt) = stmt.as_any().downcast_ref::<VarStatement>() {
                    if var_stmt.name.value == "s"
                        && var_stmt
                            .value
                            .as_deref()
                            .and_then(|value| value.as_any().downcast_ref::<StringLiteral>())
                            .is_some()
                    {
                        return Some(stmt_idx);
                    }
                }
                if let Some(function) = stmt
                    .as_any()
                    .downcast_ref::<shahin::ast::FunctionStatement>()
                {
                    if let Some(idx) = find_var_statement(&function.body.statements) {
                        return Some(idx);
                    }
                }
                if let Some(block) = stmt.as_any().downcast_ref::<shahin::ast::BlockStatement>() {
                    if let Some(idx) = find_var_statement(&block.statements) {
                        return Some(idx);
                    }
                }
            }
            None
        }
        if let Some(stmt_idx) = find_var_statement(&program.statements) {
            path.push(PathElem {
                kind: "Stmt",
                idx: Some(stmt_idx),
            });
        }
        path
    }

    fn record_arena_path(arena: &shahin::intern::Arena<ArenaNode>, root: NodeId) -> Vec<PathElem> {
        let mut path = Vec::new();
        fn walk(a: &shahin::intern::Arena<ArenaNode>, id: NodeId, cur: &mut Vec<PathElem>) {
            match a.get(id) {
                ArenaNode::Program { statements, .. } => {
                    cur.push(PathElem {
                        kind: "Program",
                        idx: None,
                    });
                    for (i, s) in statements.iter().enumerate() {
                        let mut next = cur.clone();
                        next.push(PathElem {
                            kind: "StmtInProgram",
                            idx: Some(i),
                        });
                        walk(a, *s, &mut next);
                    }
                }
                ArenaNode::FunctionDeclaration { body, params, .. } => {
                    cur.push(PathElem {
                        kind: "Function",
                        idx: None,
                    });
                    for (i, p) in params.iter().enumerate() {
                        let mut next = cur.clone();
                        next.push(PathElem {
                            kind: "Param",
                            idx: Some(i),
                        });
                        walk(a, *p, &mut next);
                    }
                    walk(a, *body, cur);
                }
                ArenaNode::BlockStatement { statements, .. } => {
                    cur.push(PathElem {
                        kind: "Block",
                        idx: None,
                    });
                    for (i, s) in statements.iter().enumerate() {
                        let mut next = cur.clone();
                        next.push(PathElem {
                            kind: "Stmt",
                            idx: Some(i),
                        });
                        walk(a, *s, &mut next);
                    }
                }
                ArenaNode::LetStatement { value, .. } => {
                    cur.push(PathElem {
                        kind: "Let",
                        idx: None,
                    });
                    walk(a, *value, cur);
                }
                ArenaNode::StringLiteral { .. } => {
                    cur.push(PathElem {
                        kind: "StringLit",
                        idx: None,
                    });
                }
                _ => {}
            }
        }
        walk(arena, root, &mut path);
        path
    }

    #[test]
    fn probe_host_paths() {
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
        let ast_path = record_ast_path(&program);
        println!(
            "AST_PATH: {:?}",
            ast_path
                .iter()
                .map(|e| format!("{}{:?}", e.kind, e.idx))
                .collect::<Vec<_>>()
        );
        let normalized = normalizer::normalize_program(&program);
        let mut pool = InternPool::new();
        let mut spans = SpanTable::new();
        let (arena, root) =
            convert_program_with_resolver(&normalized, &mut pool, &mut spans, &NullResolver);
        let arena_path = record_arena_path(&arena, root);
        println!(
            "ARENA_PATH: {:?}",
            arena_path
                .iter()
                .map(|e| format!("{}{:?}", e.kind, e.idx))
                .collect::<Vec<_>>()
        );
    }
}
