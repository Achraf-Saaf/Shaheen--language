#[cfg(test)]
mod real_transfer_traversal {
    use shahin::lexer::Lexer;
    use shahin::parser::Parser;
    use shahin::source_manager::FileId;
    use shahin::ast::{Node, Statement, Expression, LetStatement, Identifier, InfixExpression};
    use shahin::ast_arena::{Node as ArenaNode};

    #[test]
    fn test_ast_traverse_real_let_move() {
        let source = r#"fn main() {
            let x = 5;
            let y = x;
        }"#;
        let lexer = Lexer::new(source);
        let mut session = shahin::compiler_session::CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let program = parser.parse_program();
        let mut found_let = false;
        let mut found_move_expr = false;
        for stmt in &program.statements {
            // Check if let statement
            if let Some(let_stmt) = stmt.as_any().downcast_ref::<LetStatement>() {
                found_let = true;
                // Check initializer - should be identifier x (move)
                if let Some(init) = let_stmt.value.as_any().downcast_ref::<Identifier>() {
                    if init.value == "x" {
                        found_move_expr = true;
                    }
                }
            }
        }
        assert!(found_let, "Should find let statement");
        assert!(found_move_expr, "Should find move from x in initializer");
    }
}
