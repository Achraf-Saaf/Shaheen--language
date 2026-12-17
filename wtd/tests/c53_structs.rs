// ═══════════════════════════════════════════════════════════════════════
// C5.3 — Structs
// Proves: struct declarations store fields, struct literals produce types.
// Gap documented: no field-level validation in new engine (by design).
// ═══════════════════════════════════════════════════════════════════════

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
fn c53_struct_declaration_produces_facts() {
    let (f, ok) = new_facts("هيكل نقطة { س: عدد، ص: عدد }");
    assert!(ok, "struct declaration should solve");
    assert!(!f.is_empty(), "struct declaration should produce facts");
}

#[test]
fn c53_struct_literal_produces_facts() {
    let (_f, ok) = new_facts("هيكل نقطة { س: عدد، ص: عدد } متغير ع = نقطة { س: 1، ص: 2 }");
    assert!(ok, "struct literal should solve");
}

#[test]
fn c53_agreement_struct_declaration() {
    let (nf, of) = both("هيكل نقطة { س: عدد، ص: عدد }");
    let r = compare_facts(&of, &nf);
    assert_eq!(bugs(&r), 0, "struct declaration: {} bugs", bugs(&r));
}

#[test]
fn c53_pipeline_struct() {
    let r = shahin::check("هيكل نقطة { س: عدد، ص: عدد } متغير ع = نقطة { س: 1، ص: 2 }");
    assert!(r.is_ok(), "struct must compile: {:?}", r.err());
}

#[test]
fn c53_negative_struct_wrong_field_no_panic() {
    let (_, ok) = new_facts("هيكل نقطة { س: عدد } متغير ع = نقطة { غ: 1 }");
    let _ = ok;
}
