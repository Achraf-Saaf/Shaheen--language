use shahin::ast_arena::Node;
use shahin::intern::{Arena, InternPool, NodeId, SpanTable};
use shahin::source_manager::FileId;

fn dump(arena: &Arena<Node>, pool: &InternPool, n: NodeId, depth: usize) {
    let ind = "  ".repeat(depth);
    let node = arena.get(n);
    let label = match node {
        Node::Program { .. } => "Program".to_string(),
        Node::FunctionDeclaration { name, .. } => format!("Fn(name='{}')", pool.get(*name)),
        Node::BlockStatement { .. } => "Block".to_string(),
        Node::LetStatement { name, .. } => format!("Let(name='{}')", pool.get(*name)),
        Node::ExpressionStatement { .. } => "ExprStmt".to_string(),
        Node::Identifier { name, .. } => format!("Ident('{}')", pool.get(*name)),
        Node::ConditionalExpression { .. } => "ConditionalExpr".to_string(),
        Node::MatchExpression { .. } => "MatchExpr".to_string(),
        other => format!("{:?}", other),
    };
    println!("{ind}{label} [id={}]", n.0);
    match node {
        Node::Program { statements, .. } => {
            for &s in statements {
                dump(arena, pool, s, depth + 1);
            }
        }
        Node::FunctionDeclaration { body, params, .. } => {
            for &p in params {
                dump(arena, pool, p, depth + 1);
            }
            dump(arena, pool, *body, depth + 1);
        }
        Node::BlockStatement { statements, .. } => {
            for &s in statements {
                dump(arena, pool, s, depth + 1);
            }
        }
        Node::LetStatement { value, .. } => {
            dump(arena, pool, *value, depth + 1);
        }
        Node::ExpressionStatement { expression, .. } => {
            dump(arena, pool, *expression, depth + 1);
        }
        Node::ConditionalExpression {
            discriminant,
            branches,
            default,
            ..
        } => {
            if let Some(d) = discriminant {
                dump(arena, pool, *d, depth + 1);
            }
            for b in branches {
                println!("{ind}  branch kind={:?}", b.kind);
                dump(arena, pool, b.consequence, depth + 2);
            }
            if let Some(d) = default {
                println!("{ind}  default:");
                dump(arena, pool, *d, depth + 1);
            }
        }
        _ => {}
    }
}

#[test]
fn dump_r4_ast() {
    let source = r#"
    دالة foo() {
        متغير س = "نص";
        إذا صحيح {
            متغير ص = س;
            إذا صحيح {
                متغير ع = ص;
            } غير {
                متغير ف = ص;
            }
        } غير {
            متغير ك = س;
        }
    }
    "#;
    let lexer = shahin::lexer::Lexer::new(source);
    let mut _session = shahin::compiler_session::CompilerSession::default();
    let mut parser = shahin::parser::Parser::new(lexer, &mut _session, FileId::new());
    let program = parser.parse_program();
    println!(
        "=== parse errors: {} ===",
        _session.diagnostics.diagnostics().len()
    );
    let normalized = shahin::normalizer::normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = shahin::convert::convert_program(&normalized, &mut pool, &mut spans);
    println!("=== pool ===");
    for i in 0..pool.len() {
        let s = pool.get(shahin::intern::SymbolId(i)).to_string();
        println!("  {i}: {s}");
    }
    dump(&arena, &pool, root, 0);
}
