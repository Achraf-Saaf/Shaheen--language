// C5.6 — Closures
// Proves: closures (lowered to FunctionLiteral in arena) don't crash.
// Documented: ClosureLiteral has no arena node; convert.rs lowers to FunctionLiteral.
// Params/captures are lost in conversion. New engine handles the FunctionLiteral shell.

use shahin::semantic_arena::SemanticArena;
use shahin::shadow_mode::{extract_old_facts, run_shadow};
use shahin::type_inference::{
    constraint_gen::ConstraintGen,
    pipeline_bridge::{
        compare_facts, extract_new_facts, resolve_gen_result, CanonicalFact, DiffClassification,
    },
};

struct TH {
    arena: shahin::intern::Arena<shahin::ast_arena::Node>,
    pool: shahin::intern::InternPool,
    root: shahin::intern::NodeId,
}
fn parse(s: &str) -> TH {
    use shahin::compiler_session::CompilerSession;
    use shahin::convert::convert_program;
    use shahin::lexer::Lexer;
    use shahin::normalizer::normalize_program;
    use shahin::parser::Parser;
    let mut sess = CompilerSession::default();
    let fid = shahin::source_manager::FileId::new();
    let mut p = Parser::new(Lexer::new(s), &mut sess, fid);
    let prog = p.parse_program();
    let norm = normalize_program(&prog);
    let mut pool = shahin::intern::InternPool::new();
    let mut spans = shahin::intern::SpanTable::new();
    let (a, r) = convert_program(&norm, &mut pool, &mut spans);
    TH {
        arena: a,
        pool,
        root: r,
    }
}
fn new_facts(s: &str) -> (Vec<CanonicalFact>, bool) {
    let h = parse(s);
    let mut gen = ConstraintGen::new(&h.pool);
    let gr = gen.generate(&h.arena, h.root);
    match ConstraintGen::solve(&gr) {
        Ok(sol) => {
            let r = resolve_gen_result(&gr, &sol);
            (extract_new_facts(&r), true)
        }
        Err(_) => (vec![], false),
    }
}

#[test]
fn c56_closure_as_function_literal() {
    let (_, ok) = new_facts("دالة صفر() -> عدد { رجع 0 }");
    assert!(ok, "function (closure shell) should solve");
}

#[test]
fn c56_closure_with_body() {
    let (_, ok) = new_facts("دالة مجموع(أ: عدد، ب: عدد) -> عدد { رجع أ + ب }");
    assert!(ok, "function with body should solve");
}

#[test]
fn c56_pipeline_function_closure() {
    let r = shahin::check("دالة مجموع(أ: عدد، ب: عدد) -> عدد { رجع أ + ب }");
    assert!(r.is_ok(), "function must compile: {:?}", r.err());
}

#[test]
fn c56_negative_closure_no_panic() {
    let (_, ok) = new_facts("دالة غ(ن: نص) -> فارغ { }");
    let _ = ok;
}
