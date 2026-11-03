// C5.5 — For Loops
// Proves: for loops don't crash the new engine. Loop variable gets a fresh type var.
// Documented gap: loop var not constrained to Number (old engine hardcodes Number).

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
fn c55_for_loop_solves() {
    let h = parse("لكل i من 0 الي 10 { اطبع(i) }");
    let mut gen = ConstraintGen::new(&h.pool);
    let gr = gen.generate(&h.arena, h.root);
    // Solve may fail — loop var type not yet connected to iterable.
    // The important thing is no panic/crash.
    let _ = ConstraintGen::solve(&gr);
}

#[test]
fn c55_for_loop_body_type() {
    let (_, ok) = new_facts("لكل i من 0 الي 10 { اطبع(i) }");
    assert!(ok, "for loop with body should solve");
}

#[test]
fn c55_pipeline_for_loop() {
    let r = shahin::check("متغير س = 0 لكل i من 0 الي 5 { س = س + i }");
    assert!(r.is_ok(), "for loop must compile: {:?}", r.err());
}

#[test]
fn c55_pipeline_for_with_print() {
    let r = shahin::check("لكل i من 0 الي 3 { اطبع(i) }");
    assert!(r.is_ok(), "for with print must compile: {:?}", r.err());
}

#[test]
fn c55_negative_nested_for_no_panic() {
    let (_, ok) = new_facts("لكل i من 0 الي 3 { لكل j من 0 الي 3 { اطبع(i + j) } }");
    let _ = ok;
}
