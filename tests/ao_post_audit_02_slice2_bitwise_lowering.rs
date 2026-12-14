// ═══════════════════════════════════════════════════════════════════════
// AO-POST-AUDIT-02 — Slice 2: Canonical bitwise / shift lowering
//
// Contract: spec/contract.md §14.2, spec/03_operators.md §3.12
//
// Verifies the canonical `arena_to_mir` lowering path maps the five
// operators `& | ^ << >>` to the intended `BinaryOp`, that precedence is
// respected structurally, that mismatched operand types are rejected, and
// that an operator with no mapping produces an explicit diagnostic instead
// of a silent `Int(0)`.
// ═══════════════════════════════════════════════════════════════════════

use shahin::arena_to_mir::ArenaToMir;
use shahin::ast_arena::Node;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::mir::{BinaryOp, Instruction, MirFunction, Rvalue};
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

/// Lower source through the canonical arena → MIR path.
fn lower(source: &str) -> (Vec<MirFunction>, Vec<String>) {
    let source = source.to_owned();
    shahin::with_compiler_stack(move || {
        let lexer = Lexer::new(&source);
        let mut session = shahin::compiler_session::CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let program = parser.parse_program();
        let normalized = normalize_program(&program);

        let mut pool = InternPool::new();
        let mut spans = SpanTable::new();
        let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);

        let mut sema = SemanticArena::new();
        sema.set_pool(pool);
        sema.analyze(&arena, root);

        let mut a2m = ArenaToMir::new(&sema);
        a2m.generate_mir(&arena, &sema, root)
    })
}

/// Collect every `BinaryOp` in program order across all functions/blocks.
fn binary_ops(source: &str) -> Vec<BinaryOp> {
    let (functions, _errors) = lower(source);
    let mut out = Vec::new();
    for f in &functions {
        for b in &f.blocks {
            for ins in &b.instructions {
                if let Instruction::Assign(_, Rvalue::BinaryOp(_, op, _, _)) = ins {
                    out.push(*op);
                }
            }
        }
    }
    out
}

#[test]
fn slice2_all_five_operators_map_to_binary_op() {
    let source = r#"
        دالة f(س: عدد, ص: عدد) {
            متغير أ = س & ص
            متغير ب = س | ص
            متغير ج = س ^ ص
            متغير د = س << ص
            متغير ه = س >> ص
        }
    "#;
    let (functions, errors) = lower(source);
    assert!(errors.is_empty(), "unexpected MIR errors: {:?}", errors);
    assert!(!functions.is_empty(), "expected MIR");

    assert_eq!(
        binary_ops(source),
        vec![
            BinaryOp::And,
            BinaryOp::Or,
            BinaryOp::Xor,
            BinaryOp::Shl,
            BinaryOp::Shr,
        ],
        "each operator must lower to its canonical BinaryOp"
    );
}

#[test]
fn slice2_precedence_bitwise_and_binds_tighter_than_or() {
    // `|` is level 5, `&` is level 7 in LANGUAGE_GRAMMAR.md §7.1, so
    // `س | ص & ق` parses as `س | (ص & ق)`: the `And` is lowered first.
    let ops = binary_ops(
        r#"
        دالة f(س: عدد, ص: عدد, ق: عدد) {
            متغير أ = س | ص & ق
        }
    "#,
    );
    assert_eq!(ops, vec![BinaryOp::And, BinaryOp::Or]);
}

#[test]
fn slice2_precedence_sum_binds_tighter_than_shift() {
    // `+` is level 11, `<<`/`>>` level 10, so `س << ص + ق` is
    // `س << (ص + ق)`: the `Add` is lowered first.
    let ops = binary_ops(
        r#"
        دالة f(س: عدد, ص: عدد, ق: عدد) {
            متغير أ = س << ص + ق
        }
    "#,
    );
    assert_eq!(ops, vec![BinaryOp::Add, BinaryOp::Shl]);
}

#[test]
fn slice2_mismatched_bitwise_operand_types_are_rejected() {
    // The current constraint generator requires both operands of any binary
    // operator to unify, so a numeric/string mix is rejected. (Bitwise on two
    // strings is NOT yet rejected — recorded as an open gap, constraint_gen
    // is out of scope for this order.)
    let result = shahin::check(r#"دالة f() { متغير أ = 1 & "نص" }"#);
    assert!(
        result.is_err(),
        "mixing عدد and نص under `&` must be rejected, got: {:?}",
        result
    );
}

#[test]
fn slice2_unsupported_operator_is_diagnosed_not_silent_zero() {
    // All operators reachable from the parser are mapped, so exercise the
    // defensive fallback directly: replace the lowered infix operator with an
    // interned, unmapped symbol and assert an explicit diagnostic is emitted.
    let source = "دالة f() { متغير أ = 1 }".to_owned();
    let (functions, errors) = shahin::with_compiler_stack(move || {
        let lexer = Lexer::new(&source);
        let mut session = shahin::compiler_session::CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let program = parser.parse_program();
        let normalized = normalize_program(&program);

        let mut pool = InternPool::new();
        let mut spans = SpanTable::new();
        let (mut arena, root) = convert_program(&normalized, &mut pool, &mut spans);

        let span = match arena.get(root) {
            Node::Program { span, .. } => *span,
            _ => panic!("expected Program root"),
        };

        // Rebuild the program with an infix node whose operator has no mapping.
        let bad_operator = pool.intern("محذوف");
        let statements = match arena.get(root) {
            Node::Program { statements, .. } => statements.clone(),
            _ => unreachable!(),
        };
        let fn_id = statements[0];
        let (name, params, return_type, body, is_public, is_async, generics) =
            match arena.get(fn_id) {
                Node::FunctionDeclaration {
                    name,
                    params,
                    return_type,
                    body,
                    is_public,
                    is_async,
                    generics,
                    ..
                } => (
                    *name,
                    params.clone(),
                    *return_type,
                    *body,
                    *is_public,
                    *is_async,
                    generics.clone(),
                ),
                _ => panic!("expected function"),
            };
        let block = match arena.get(body) {
            Node::BlockStatement { statements, .. } => statements.clone(),
            _ => panic!("expected block"),
        };
        let let_name = match arena.get(block[0]) {
            Node::LetStatement { name, .. } => *name,
            _ => panic!("expected let"),
        };

        let left = arena.alloc(Node::NumberLiteral { value: 1, span });
        let right = arena.alloc(Node::NumberLiteral { value: 2, span });
        let infix = arena.alloc(Node::InfixExpression {
            left,
            operator: bad_operator,
            right,
            span,
        });
        let new_let = arena.alloc(Node::LetStatement {
            name: let_name,
            value: infix,
            mutable: true,
            type_annotation: None,
            span,
        });
        let new_block = arena.alloc(Node::BlockStatement {
            statements: vec![new_let],
            span,
        });
        let new_fn = arena.alloc(Node::FunctionDeclaration {
            name,
            params,
            return_type,
            body: new_block,
            is_public,
            is_async,
            span,
            generics,
        });
        let new_root = arena.alloc(Node::Program {
            statements: vec![new_fn],
            span,
        });

        let mut sema = SemanticArena::new();
        sema.set_pool(pool);
        sema.analyze(&arena, new_root);

        let mut a2m = ArenaToMir::new(&sema);
        a2m.generate_mir(&arena, &sema, new_root)
    });

    assert!(
        !functions.is_empty(),
        "lowering must still produce a function"
    );
    assert!(
        errors
            .iter()
            .any(|e| e.contains("AO-POST-AUDIT-02") && e.contains("محذوف")),
        "unmapped operator must yield an explicit diagnostic, got: {:?}",
        errors
    );
}
