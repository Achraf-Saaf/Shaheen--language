#[cfg(test)]
mod host_path_probe {
    use shahin::lexer::Lexer;
    use shahin::parser::Parser;
    use shahin::source_manager::FileId;
    use shahin::ast::{LetStatement, StringLiteral};
    use shahin::ast_arena::Node as ArenaNode;
    use shahin::normalizer;
    use shahin::convert::convert_program_with_resolver;
    use shahin::convert::NullResolver;
    use shahin::intern::{InternPool, SpanTable, NodeId};

    #[derive(Debug)]
    struct PathElem {
        kind: &'static str,
        idx: Option<usize>,
    }

    fn record_ast_path(program: &shahin::ast::Program) -> Vec<PathElem> {
        let mut path = vec![PathElem{kind:"Program", idx:None}];
        // function at 0
        path.push(PathElem{kind:"Function", idx:Some(0)});
        // statements in order - find let s
        let mut stmt_idx = 0;
        for stmt in &program.statements {
            if let Some(let_stmt) = stmt.as_any().downcast_ref::<LetStatement>() {
                if let_stmt.name.value == "s" && let_stmt.value.as_any().downcast_ref::<StringLiteral>().is_some() {
                    path.push(PathElem{kind:"Stmt", idx:Some(stmt_idx)});
                    break;
                }
            }
            stmt_idx += 1;
        }
        path
    }

    fn record_arena_path(arena: &shahin::intern::Arena<ArenaNode>, root: NodeId) -> Vec<PathElem> {
        let mut path = Vec::new();
        fn walk(a: &shahin::intern::Arena<ArenaNode>, id: NodeId, cur: &mut Vec<PathElem>) {
            match a.get(id) {
                ArenaNode::Program { statements, .. } => {
                    cur.push(PathElem{kind:"Program", idx:None});
                    for (i,s) in statements.iter().enumerate() {
                        let mut next = cur.clone();
                        next.push(PathElem{kind:"StmtInProgram", idx:Some(i)});
                        walk(a, *s, &mut next);
                    }
                }
                ArenaNode::FunctionDeclaration { body, params, .. } => {
                    cur.push(PathElem{kind:"Function", idx:None});
                    for (i,p) in params.iter().enumerate() {
                        let mut next = cur.clone();
                        next.push(PathElem{kind:"Param", idx:Some(i)});
                        walk(a, *p, &mut next);
                    }
                    walk(a, *body, cur);
                }
                ArenaNode::BlockStatement { statements, .. } => {
                    cur.push(PathElem{kind:"Block", idx:None});
                    for (i,s) in statements.iter().enumerate() {
                        let mut next = cur.clone();
                        next.push(PathElem{kind:"Stmt", idx:Some(i)});
                        walk(a, *s, &mut next);
                    }
                }
                ArenaNode::LetStatement { value, .. } => {
                    cur.push(PathElem{kind:"Let", idx:None});
                    walk(a, *value, cur);
                }
                ArenaNode::StringLiteral { .. } => {
                    cur.push(PathElem{kind:"StringLit", idx:None});
                }
                _ => {}
            }
        }
        walk(arena, root, &mut path);
        path
    }

    #[test]
    fn probe_host_paths() {
        let source = r#"fn foo() {
            let s = "hi";
        }"#;
        let lexer = Lexer::new(source);
        let mut session = shahin::compiler_session::CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let program = parser.parse_program();
        let ast_path = record_ast_path(&program);
        println!("AST_PATH: {:?}", ast_path.iter().map(|e| format!("{}{:?}", e.kind, e.idx)).collect::<Vec<_>>());
        let normalized = normalizer::normalize_program(&program);
        let mut pool = InternPool::new();
        let mut spans = SpanTable::new();
        let (arena, root) = convert_program_with_resolver(&normalized, &mut pool, &mut spans, &NullResolver);
        let arena_path = record_arena_path(&arena, root);
        println!("ARENA_PATH: {:?}", arena_path.iter().map(|e| format!("{}{:?}", e.kind, e.idx)).collect::<Vec<_>>());
    }
}
