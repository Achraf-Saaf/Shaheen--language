// C5.4 — Enums
// Proves: enum declarations store variant metadata without panic.

use shahin::semantic_arena::SemanticArena;
use shahin::shadow_mode::{extract_old_facts, run_shadow};
use shahin::type_inference::trait_registry::build_std_trait_registry;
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
fn both(s: &str) -> (Vec<CanonicalFact>, Vec<CanonicalFact>) {
    let h1 = parse(s);
    let nf = run_shadow(
        &h1.arena,
        h1.root,
        &h1.pool,
        &mut build_std_trait_registry(),
    )
    .new_facts;
    let h2 = parse(s);
    let mut sm = SemanticArena::new();
    sm.set_pool(h2.pool);
    sm.analyze(&h2.arena, h2.root);
    (nf, extract_old_facts(&sm, &build_std_trait_registry()))
}
fn bugs(r: &shahin::type_inference::pipeline_bridge::ComparisonReport) -> usize {
    r.diffs
        .iter()
        .filter(|d| {
            matches!(
                &d.classification,
                DiffClassification::BugNewEngine(_) | DiffClassification::BugOldEngine(_)
            )
        })
        .count()
}

#[test]
fn c54_enum_declaration_produces_facts() {
    let (f, ok) = new_facts("نوع لون { أحمر، أزرق، أخضر }");
    assert!(ok, "enum declaration should solve");
    assert!(!f.is_empty(), "enum declaration should produce facts");
}

#[test]
fn c54_enum_with_fields() {
    let (_f, ok) = new_facts("نوع نتيجة { نجاح(رقم: عدد)، فشل(سبب: نص) }");
    assert!(ok, "enum with fields should solve");
}

#[test]
fn c54_agreement_enum() {
    let (nf, of) = both("نوع لون { أحمر، أزرق، أخضر }");
    let r = compare_facts(&of, &nf);
    assert_eq!(bugs(&r), 0, "enum: {} bugs", bugs(&r));
}

#[test]
fn c54_pipeline_enum() {
    let r = shahin::check("نوع لون { أحمر، أزرق، أخضر }");
    assert!(r.is_ok(), "enum must compile: {:?}", r.err());
}

#[test]
fn c54_negative_enum_no_panic() {
    let (_, ok) = new_facts("نوع نتيجة { نجاح(رقم: عدد) }");
    let _ = ok;
}
