#[cfg(test)]
mod real_transfer_traversal {
    use shahin::ast::{Identifier, VarStatement};
    use shahin::lexer::Lexer;
    use shahin::parser::Parser;
    use shahin::source_manager::FileId;

    fn find_transfer(
        statements: &[Box<dyn shahin::ast::Statement>],
        found_var: &mut bool,
        found_move_expr: &mut bool,
    ) {
        for stmt in statements {
            if let Some(var_stmt) = stmt.as_any().downcast_ref::<VarStatement>() {
                *found_var = true;
                if var_stmt
                    .value
                    .as_deref()
                    .and_then(|init| init.as_any().downcast_ref::<Identifier>())
                    .map(|ident| ident.value == "x")
                    .unwrap_or(false)
                {
                    *found_move_expr = true;
                }
            }
            if let Some(block) = stmt.as_any().downcast_ref::<shahin::ast::BlockStatement>() {
                find_transfer(&block.statements, found_var, found_move_expr);
            }
            if let Some(function) = stmt
                .as_any()
                .downcast_ref::<shahin::ast::FunctionStatement>()
            {
                find_transfer(&function.body.statements, found_var, found_move_expr);
            }
        }
    }

    #[test]
    fn test_ast_traverse_real_let_move() {
        let source = concat!(
            "\u{062f}\u{0627}\u{0644}\u{0629} main() {\n",
            "    \u{0645}\u{062a}\u{063a}\u{064a}\u{0631} x = 5;\n",
            "    \u{0645}\u{062a}\u{063a}\u{064a}\u{0631} y = x;\n",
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
        let mut found_let = false;
        let mut found_move_expr = false;
        find_transfer(&program.statements, &mut found_let, &mut found_move_expr);
        assert!(found_let, "Should find let statement");
        assert!(found_move_expr, "Should find move from x in initializer");
    }
}
