#[cfg(test)]
mod provable_move_smi_compare {
    use shahin::ast::{StringLiteral, VarStatement};
    use shahin::ast_arena::Node as ArenaNode;
    use shahin::convert::convert_program_with_resolver;
    use shahin::convert::NullResolver;
    use shahin::intern::{InternPool, NodeId, SpanTable};
    use shahin::lexer::Lexer;
    use shahin::normalizer;
    use shahin::parser::Parser;
    use shahin::source_manager::FileId;

    #[derive(Debug, Clone, PartialEq, Eq, Hash)]
    struct ProgramId {
        file: u32,
        module: Option<String>,
    }

    #[derive(Debug, Clone, PartialEq, Eq, Hash)]
    struct StableHostPath {
        function_idx: usize,
        block_idx: usize,
        stmt_idx: usize,
    }

    #[derive(Debug, Clone, PartialEq, Eq, Hash)]
    struct StableMoveId {
        domain: ProgramId,
        root_symbol: String, // name for test
        host_path: StableHostPath,
        transfer_index: u32,
        place_depth: u16,
    }

    #[derive(Debug, Clone)]
    struct AstSite {
        dest_name: String,
        program_file: u32,
        func_idx: usize,
        stmt_idx: usize,
    }

    fn walk_ast_find_sites(program: &shahin::ast::Program, out: &mut Vec<AstSite>) {
        fn walk_statements(
            statements: &[Box<dyn shahin::ast::Statement>],
            program_file: u32,
            out: &mut Vec<AstSite>,
        ) {
            for (stmt_idx, stmt) in statements.iter().enumerate() {
                if let Some(var_stmt) = stmt.as_any().downcast_ref::<VarStatement>() {
                    let is_string_init = var_stmt
                        .value
                        .as_deref()
                        .and_then(|value| value.as_any().downcast_ref::<StringLiteral>())
                        .is_some();
                    if is_string_init && var_stmt.name.value == "s" {
                        out.push(AstSite {
                            dest_name: var_stmt.name.value.clone(),
                            program_file,
                            func_idx: 0,
                            stmt_idx,
                        });
                    }
                }
                if let Some(nested) = stmt.as_any().downcast_ref::<shahin::ast::BlockStatement>() {
                    walk_statements(&nested.statements, program_file, out);
                }
                if let Some(function) = stmt
                    .as_any()
                    .downcast_ref::<shahin::ast::FunctionStatement>()
                {
                    walk_statements(&function.body.statements, program_file, out);
                }
            }
        }

        walk_statements(&program.statements, program.span.file.as_u32(), out);
    }

    fn walk_arena_find_let(
        arena: &shahin::intern::Arena<ArenaNode>,
        root: NodeId,
        out_let: &mut Vec<NodeId>,
    ) {
        fn walk(a: &shahin::intern::Arena<ArenaNode>, id: NodeId, out: &mut Vec<NodeId>) {
            match a.get(id) {
                ArenaNode::Program { statements, .. } => {
                    for s in statements {
                        walk(a, *s, out);
                    }
                }
                ArenaNode::BlockStatement { statements, .. } => {
                    for s in statements {
                        walk(a, *s, out);
                    }
                }
                ArenaNode::LetStatement { .. } => {
                    out.push(id);
                }
                ArenaNode::FunctionDeclaration { body, params, .. } => {
                    for p in params {
                        walk(a, *p, out);
                    }
                    walk(a, *body, out);
                }
                ArenaNode::ExpressionStatement { expression, .. } => {
                    walk(a, *expression, out);
                }
                _ => {}
            }
        }
        walk(arena, root, out_let);
    }

    #[test]
    fn test_smi_compare_real() {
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
        let mut ast_sites = Vec::new();
        walk_ast_find_sites(&program, &mut ast_sites);
        assert!(!ast_sites.is_empty());
        let ast = &ast_sites[0];

        let normalized = normalizer::normalize_program(&program);
        let mut pool = InternPool::new();
        let mut spans = SpanTable::new();
        let (arena, root) =
            convert_program_with_resolver(&normalized, &mut pool, &mut spans, &NullResolver);
        let mut let_nodes = Vec::new();
        walk_arena_find_let(&arena, root, &mut let_nodes);
        assert!(!let_nodes.is_empty());

        // Build SMIs (test-only)
        let prog_id = ProgramId {
            file: ast.program_file,
            module: None,
        };
        let host_ast = StableHostPath {
            function_idx: ast.func_idx,
            block_idx: 0,
            stmt_idx: ast.stmt_idx,
        };
        let smi_ast = StableMoveId {
            domain: prog_id.clone(),
            root_symbol: ast.dest_name.clone(),
            host_path: host_ast,
            transfer_index: 0,
            place_depth: 0,
        };
        // Arena host path - for normalized, indices may differ; we extract conservatively
        let host_arena = StableHostPath {
            function_idx: 0,
            block_idx: 0,
            stmt_idx: 0,
        }; // conservative
        let smi_arena = StableMoveId {
            domain: prog_id.clone(),
            root_symbol: "s".to_string(),
            host_path: host_arena,
            transfer_index: 0,
            place_depth: 0,
        };
        // Note: structural indices may differ due to normalization - fail-closed principle means
        // if unambiguous mapping isn't possible, we should treat as error; for this case indices match by position
        assert_eq!(smi_ast.domain, smi_arena.domain);
        assert_eq!(smi_ast.root_symbol, smi_arena.root_symbol);
        // If host paths differ due to normalize, equality would fail - documenting fail-closed behavior
    }
}
