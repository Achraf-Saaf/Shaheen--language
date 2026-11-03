use shahin::intern::{InternPool, SymbolId};
use shahin::source_manager::FileId;

fn dump_arena(source: &str) {
    let lexer = shahin::lexer::Lexer::new(source);
    let mut _session = shahin::compiler_session::CompilerSession::default();
    let mut parser = shahin::parser::Parser::new(lexer, &mut _session, FileId::new());
    let program = parser.parse_program();
    if !parser.errors().is_empty() {
        println!("PARSE ERRORS: {:?}", parser.errors());
    }
    let normalized = shahin::normalizer::normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = shahin::intern::SpanTable::new();
    let (arena, root) = shahin::convert::convert_program(&normalized, &mut pool, &mut spans);
    let mut out = String::new();
    dump_node(&arena, root, &mut out, 0, &pool);
    println!("{}", out);
}

fn sym_name(pool: &InternPool, s: SymbolId) -> String {
    pool.get(s).to_string()
}

fn dump_node(
    arena: &shahin::intern::Arena<shahin::ast_arena::Node>,
    id: shahin::intern::NodeId,
    out: &mut String,
    depth: usize,
    pool: &InternPool,
) {
    use shahin::ast_arena::Node;
    let indent = "  ".repeat(depth);
    match arena.get(id) {
        Node::Program { statements, .. } => {
            out.push_str(&format!("{}Program\n", indent));
            for &s in statements {
                dump_node(arena, s, out, depth + 1, pool);
            }
        }
        Node::BlockStatement { statements, .. } => {
            out.push_str(&format!("{}BlockStatement\n", indent));
            for &s in statements {
                dump_node(arena, s, out, depth + 1, pool);
            }
        }
        Node::ExpressionStatement { expression, .. } => {
            out.push_str(&format!("{}ExpressionStatement ->\n", indent));
            dump_node(arena, *expression, out, depth + 1, pool);
        }
        Node::LetStatement { name, value, .. } => {
            out.push_str(&format!(
                "{}LetStatement({}) ->\n",
                indent,
                sym_name(pool, *name)
            ));
            dump_node(arena, *value, out, depth + 1, pool);
        }
        Node::FunctionDeclaration {
            name, params, body, ..
        } => {
            out.push_str(&format!(
                "{}FunctionDeclaration({}) ->\n",
                indent,
                sym_name(pool, *name)
            ));
            for &p in params {
                dump_node(arena, p, out, depth + 1, pool);
            }
            dump_node(arena, *body, out, depth + 1, pool);
        }
        Node::MatchExpression { value, arms, .. } => {
            out.push_str(&format!("{}MatchExpression ->\n", indent));
            dump_node(arena, *value, out, depth + 1, pool);
            for &a in arms {
                dump_node(arena, a, out, depth + 1, pool);
            }
        }
        Node::MatchArm { pattern, body, .. } => {
            out.push_str(&format!("{}MatchArm ->\n", indent));
            dump_node(arena, *pattern, out, depth + 1, pool);
            dump_node(arena, *body, out, depth + 1, pool);
        }
        Node::ConditionalExpression {
            discriminant,
            branches,
            default,
            ..
        } => {
            out.push_str(&format!("{}ConditionalExpression ->\n", indent));
            if let Some(d) = discriminant {
                dump_node(arena, *d, out, depth + 1, pool);
            }
            for b in branches {
                out.push_str(&format!("{}  branch\n", indent));
                dump_node(arena, b.consequence, out, depth + 1, pool);
            }
            if let Some(d) = default {
                dump_node(arena, *d, out, depth + 1, pool);
            }
        }
        Node::IfExpression {
            condition,
            consequence,
            alternative,
            ..
        } => {
            out.push_str(&format!("{}IfExpression ->\n", indent));
            dump_node(arena, *condition, out, depth + 1, pool);
            dump_node(arena, *consequence, out, depth + 1, pool);
            if let Some(a) = alternative {
                dump_node(arena, *a, out, depth + 1, pool);
            }
        }
        Node::Identifier { name, .. } => {
            out.push_str(&format!(
                "{}Identifier({})\n",
                indent,
                sym_name(pool, *name)
            ));
        }
        Node::EnumDeclaration { name, .. } => {
            out.push_str(&format!(
                "{}EnumDeclaration({})\n",
                indent,
                sym_name(pool, *name)
            ));
        }
        Node::StructDeclaration { name, .. } => {
            out.push_str(&format!(
                "{}StructDeclaration({})\n",
                indent,
                sym_name(pool, *name)
            ));
        }
        Node::ImplDeclaration { .. } => {
            out.push_str(&format!("{}ImplDeclaration\n", indent));
        }
        other => {
            out.push_str(&format!("{}[{:?}]\n", indent, other));
        }
    }
}

#[test]
fn dump_stress() {
    dump_arena(
        r#"
    دالة foo() {
        متغير س = "نص";
        إذا صحيح {
            متغير ص = س;
        } أو {
            متغير ك = س;
        }
    }
    "#,
    );
}

#[test]
fn dump_match() {
    dump_arena(
        r#"
    تعداد نتيجة<ت, خ> { نجح(ت) فشل(خ) }
    دالة foo() {
        متغير نتيجة = نتيجة.نجح(5);
        طابق نتيجة {
            نتيجة.نجح(ع) => {
            }
            نتيجة.فشل(_) => {
            }
        }
    }
    "#,
    );
}
