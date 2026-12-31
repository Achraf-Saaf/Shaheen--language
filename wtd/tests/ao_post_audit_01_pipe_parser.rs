//! AO-POST-AUDIT-01 — bounded parser slice.
//!
//! `|` (`Token::Pipe`) must be recognized as an infix **bitwise-OR** operator in
//! `parse_expression`. Before this slice, `next_is_infix` omitted `Token::Pipe`
//! while the precedence table and `parse_infix_expression` already handled it, so
//! `a | b` returned after `a` and left `| b` unconsumed.
//!
//! Scope: **parser only**. No MIR lowering, type inference, backend emission, or
//! constant folding is exercised or changed here. That is deliberately deferred
//! by AO-POST-AUDIT-01.
//!
//! Contract authority: `LANGUAGE_GRAMMAR.md` §7.1 precedence — `|` binds looser
//! than `^`, `&`, `==`/`!=`, comparisons and shifts; tighter than `أو`/`و`.
//!
//! AST shape asserted: the top `InfixExpression.operator` and the operators of
//! its immediate children (`""` when a child is a leaf such as an integer).

use shahin::ast::{Expression, InfixExpression, IntegerLiteral, Node, VarStatement};
use shahin::compiler_session::CompilerSession;
use shahin::lexer::Lexer;
use shahin::parser::Parser;
use shahin::source_manager::FileId;

struct Parsed {
    program: shahin::ast::Program,
    parser_errors: usize,
}

fn parse(src: &str) -> Parsed {
    let mut session = CompilerSession::default();
    let file_id = FileId::new();
    let mut parser = Parser::new(Lexer::new(src), &mut session, file_id);
    let program = parser.parse_program();
    let parser_errors = parser.errors().len();
    Parsed {
        program,
        parser_errors,
    }
}

/// Initializer expression of the first `متغير` declaration.
fn first_initializer(p: &Parsed) -> &dyn Expression {
    let stmt = p
        .program
        .statements
        .first()
        .expect("program must have at least one statement");
    let var = stmt
        .as_any()
        .downcast_ref::<VarStatement>()
        .expect("first statement must be a `متغير` declaration");
    var.value
        .as_ref()
        .expect("declaration must have an initializer")
        .as_ref()
}

fn as_infix(expr: &dyn Expression) -> &InfixExpression {
    expr.as_any()
        .downcast_ref::<InfixExpression>()
        .expect("expression must be an InfixExpression")
}

/// Operator of an immediate child, or `""` when the child is not an infix node.
fn child_op(expr: &dyn Expression) -> String {
    expr.as_any()
        .downcast_ref::<InfixExpression>()
        .map(|i| i.operator.clone())
        .unwrap_or_default()
}

fn is_integer(expr: &dyn Expression) -> bool {
    expr.as_any().downcast_ref::<IntegerLiteral>().is_some()
}

// ────────────────────────────────────────────────────────────────────
// 1. `a | b` parses as one infix bitwise-OR expression.
// ────────────────────────────────────────────────────────────────────

#[test]
fn pipe_is_infix_bitwise_or() {
    let p = parse("متغير س = 1 | 2");
    assert_eq!(p.parser_errors, 0, "`1 | 2` must parse without errors");
    let top = as_infix(first_initializer(&p));
    assert_eq!(top.operator, "|", "top operator must be bitwise-or");
    assert!(
        is_integer(top.left.as_ref()),
        "left operand must be integer 1"
    );
    assert!(
        is_integer(top.right.as_ref()),
        "right operand must be integer 2"
    );
}

// ────────────────────────────────────────────────────────────────────
// 2. Precedence: `|` binds looser than `^` and `&`.
// ────────────────────────────────────────────────────────────────────

#[test]
fn pipe_binds_looser_than_xor() {
    let p = parse("متغير س = 1 | 2 ^ 3");
    assert_eq!(p.parser_errors, 0);
    let top = as_infix(first_initializer(&p));
    assert_eq!(top.operator, "|");
    assert_eq!(child_op(top.left.as_ref()), "", "left is leaf `1`");
    assert_eq!(child_op(top.right.as_ref()), "^", "right groups as `2 ^ 3`");
}

#[test]
fn pipe_binds_looser_than_bitand() {
    let p = parse("متغير س = 1 | 2 & 3");
    assert_eq!(p.parser_errors, 0);
    let top = as_infix(first_initializer(&p));
    assert_eq!(top.operator, "|");
    assert_eq!(child_op(top.right.as_ref()), "&", "right groups as `2 & 3`");
}

// ────────────────────────────────────────────────────────────────────
// 3. Precedence vs arithmetic and equality.
// ────────────────────────────────────────────────────────────────────

#[test]
fn pipe_binds_looser_than_sum() {
    // `+` has higher precedence: `1 + 2 | 3` => `(1 + 2) | 3`.
    let p = parse("متغير س = 1 + 2 | 3");
    assert_eq!(p.parser_errors, 0);
    let top = as_infix(first_initializer(&p));
    assert_eq!(top.operator, "|");
    assert_eq!(child_op(top.left.as_ref()), "+", "left groups as `1 + 2`");
    assert_eq!(child_op(top.right.as_ref()), "", "right is leaf `3`");
}

#[test]
fn pipe_binds_looser_than_equality() {
    // `==` has higher precedence: `1 | 2 == 3` => `1 | (2 == 3)`.
    let p = parse("متغير س = 1 | 2 == 3");
    assert_eq!(p.parser_errors, 0);
    let top = as_infix(first_initializer(&p));
    assert_eq!(top.operator, "|");
    assert_eq!(
        child_op(top.right.as_ref()),
        "==",
        "right groups as `2 == 3`"
    );
}

// ────────────────────────────────────────────────────────────────────
// 4. No statement loss: the old bug left `| b` unconsumed.
// ────────────────────────────────────────────────────────────────────

#[test]
fn pipe_does_not_swallow_following_statement() {
    let p = parse("متغير س = 1 | 2 ; متغير ص = 3");
    assert_eq!(
        p.parser_errors, 0,
        "no leftover `| 2` tokens after the expression"
    );
    assert_eq!(
        p.program.statements.len(),
        2,
        "the following declaration must survive"
    );
}

// ────────────────────────────────────────────────────────────────────
// 5. Grouping / unrelated prefix syntax preserved.
// ────────────────────────────────────────────────────────────────────

#[test]
fn pipe_works_inside_grouping() {
    let p = parse("متغير س = (1 | 2) + 3");
    assert_eq!(p.parser_errors, 0);
    let top = as_infix(first_initializer(&p));
    assert_eq!(
        top.operator, "+",
        "grouping keeps `|` as the inner operation"
    );
    assert_eq!(child_op(top.left.as_ref()), "|");
}

#[test]
fn leading_pipe_still_parses_as_closure_prefix() {
    // Prefix `|` must remain a closure, not bitwise-or.
    let p = parse("متغير س = |ع| { ع }");
    assert_eq!(
        p.parser_errors, 0,
        "prefix closure `|ع| {{ ع }}` must still parse"
    );
}
