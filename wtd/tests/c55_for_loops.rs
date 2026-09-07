// C5.5 — For Loops
// Proves: for loops don't crash the new engine. Loop variable gets a fresh type var.
// Documented gap: loop var not constrained to Number (old engine hardcodes Number).

use shahin::type_inference::{
    constraint_gen::ConstraintGen,
    pipeline_bridge::{resolve_gen_result, extract_new_facts, CanonicalFact, DiffClassification, compare_facts},
};
use shahin::shadow_mode::{run_shadow, extract_old_facts};
use shahin::semantic_arena::SemanticArena;
use shahin::ast_arena::Node;

struct TH { arena: shahin::intern::Arena<shahin::ast_arena::Node>, pool: shahin::intern::InternPool, root: shahin::intern::NodeId }

fn parse(s: &str) -> TH {
    use shahin::lexer::Lexer; use shahin::parser::Parser;
    use shahin::compiler_session::CompilerSession; use shahin::normalizer::normalize_program;
    use shahin::convert::convert_program;
    let mut sess = CompilerSession::default();
    let fid = shahin::source_manager::FileId::new();
    let mut p = Parser::new(Lexer::new(s), &mut sess, fid);
    let prog = p.parse_program();
    let norm = normalize_program(&prog);
    let mut pool = shahin::intern::InternPool::new();
    let mut spans = shahin::intern::SpanTable::new();
    let (a, r) = convert_program(&norm, &mut pool, &mut spans);
    TH { arena: a, pool, root: r }
}
fn new_facts(s: &str) -> (Vec<CanonicalFact>, bool) {
    let h = parse(s);
    let mut gen = ConstraintGen::new(&h.pool);
    let gr = gen.generate(&h.arena, h.root);
    match ConstraintGen::solve(&gr) {
        Ok(sol) => { let r = resolve_gen_result(&gr, &sol); (extract_new_facts(&r), true) }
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

// ────────────────────────────────────────────────────────────────────────────
// C4.4 — C-style for (E4-FINDING-04) closure gates.
// The canonical path previously flattened `لكل (init; cond; update)` into
// ForStatement("", 0..0) at convert (silent semantic corruption). These gates
// pin the closed behavior: real canonical node + real 5-iteration MIR +
// ownership/constraint traversal of the loop subtree.
// See the C-for Investigation Report (investigation-only, CLOSED).
// ────────────────────────────────────────────────────────────────────────────

const CSRC: &str = "لكل (متغير س = 0; س < 5; س = س + 1) { }";

/// Full canonical pipeline (convert → SemanticArena → Ownership → ArenaToMir),
/// mirror of the CLI arena path (main.rs). Returns the MIR JSON of all functions.
fn canonical_mir(source: &str) -> String {
    use shahin::lexer::Lexer; use shahin::parser::Parser;
    use shahin::compiler_session::CompilerSession; use shahin::normalizer::normalize_program;
    use shahin::convert::convert_program;
    use shahin::ownership_pass::OwnershipPass;
    use shahin::arena_to_mir::ArenaToMir;
    use shahin::type_inference::trait_registry::build_std_trait_registry;
    let mut sess = CompilerSession::default();
    let mut p = Parser::new(Lexer::new(source), &mut sess, shahin::source_manager::FileId::new());
    let prog = p.parse_program();
    let norm = normalize_program(&prog);
    let mut pool = shahin::intern::InternPool::new();
    let mut spans = shahin::intern::SpanTable::new();
    let (arena, root) = convert_program(&norm, &mut pool, &mut spans);

    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);

    let mut ownership = OwnershipPass::new();
    ownership.set_type_props(sema.type_prop_map.clone());
    let node_type_ids: std::collections::HashMap<_, _> = sema.node_type_ids.iter()
        .map(|(&n, &tid)| (n, tid.0)).collect();
    ownership.set_node_type_ids(node_type_ids);
    let mut sym_strs: std::collections::HashMap<shahin::intern::SymbolId, String> = std::collections::HashMap::new();
    for i in 0..sema.pool().len() {
        let sym = shahin::intern::SymbolId(i);
        sym_strs.insert(sym, sema.pool().get(sym).to_string());
    }
    ownership.run(&arena, root, sym_strs);

    let mut a2m = ArenaToMir::new(&sema);
    a2m.set_authoritative_registry(&build_std_trait_registry());
    let (fns, _errs) = a2m.generate_mir(&arena, &sema, root);
    fns.iter().map(|f| f.to_json()).collect::<Vec<_>>().join("\n")
}

/// Ownership pass result for the canonical arena AST (ownership_move.rs style).
fn ownership_valid(source: &str) -> bool {
    use shahin::lexer::Lexer; use shahin::parser::Parser;
    use shahin::compiler_session::CompilerSession; use shahin::normalizer::normalize_program;
    use shahin::convert::convert_program;
    use shahin::ownership_pass::OwnershipPass;
    let mut sess = CompilerSession::default();
    let mut p = Parser::new(Lexer::new(source), &mut sess, shahin::source_manager::FileId::new());
    let prog = p.parse_program();
    let norm = normalize_program(&prog);
    let mut pool = shahin::intern::InternPool::new();
    let mut spans = shahin::intern::SpanTable::new();
    let (arena, root) = convert_program(&norm, &mut pool, &mut spans);

    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);

    let mut pass = OwnershipPass::new();
    pass.set_type_props(sema.type_prop_map.clone());
    let node_type_ids: std::collections::HashMap<_, _> = sema.node_type_ids.iter()
        .map(|(&n, &tid)| (n, tid.0)).collect();
    pass.set_node_type_ids(node_type_ids);
    let mut sym_strs: std::collections::HashMap<shahin::intern::SymbolId, String> = std::collections::HashMap::new();
    for i in 0..sema.pool().len() {
        let sym = shahin::intern::SymbolId(i);
        sym_strs.insert(sym, sema.pool().get(sym).to_string());
    }
    pass.run(&arena, root, sym_strs);
    pass.valid()
}

#[test]
fn c55_cstyle_converts_to_canonical_node() {
    // #3: convert must emit CStyleForStatement with all parts preserved —
    // the old flatten (node never allocated) would emit ForStatement instead.
    let h = parse(CSRC);
    let mut cfor = 0usize;
    let mut flat = 0usize;
    if let Node::Program { statements, .. } = h.arena.get(h.root) {
        for &sid in statements {
            match h.arena.get(sid) {
                Node::CStyleForStatement { init, condition, update, .. } => {
                    assert!(init.is_some(), "init must be preserved");
                    assert!(condition.is_some(), "condition must be preserved");
                    assert!(update.is_some(), "update must be preserved");
                    cfor += 1;
                }
                Node::ForStatement { .. } => flat += 1,
                _ => {}
            }
        }
    }
    assert_eq!(cfor, 1, "C-style for must produce exactly one Node::CStyleForStatement (no silent flatten)");
    assert_eq!(flat, 0, "no flattened ForStatement(\"\", 0..0) stub may be produced");
}

#[test]
fn c55_cstyle_canonical_mir_real_iterations() {
    // Proves the loop reaching canonical MIR really iterates 1→5 with +1:
    // a flatten stub (0..0) would contain NO constant 5 anywhere, no `Lt`
    // condition and no `+1` update. Int(5) alone is thus decisive.
    let mir = canonical_mir(CSRC);
    assert!(mir.contains("SwitchInt"), "loop backedge must appear: {}", mir);
    assert!(mir.contains("Int(5)"),
        "real condition (س < 5) must survive to MIR — a flattened stub (0..0) carries no 5: {}", mir);
    assert!(mir.contains("binop(Lt") || mir.contains("Lt"),
        "condition must be a comparison, not a range bound: {}", mir);
    assert!(mir.contains("Int(1)"), "real update (س = س + 1) must survive: {}", mir);
}

#[test]
fn c55_cstyle_ownership_visits_loop_body() {
    // #4: ownership must walk INTO the loop body. A no-op visitor (default)
    // would skip the subtree and never see the use-after-move below.
    let body = "لكل (متغير س = 0; س < 5; س = س + 1) { متغير ن = \"نص\"; متغير م = ن; متغير ل = ن }";
    assert!(!ownership_valid(body),
        "use-after-move inside the C-style for body must be caught by ownership (visitor #4)");
}

#[test]
fn c55_cstyle_constraintgen_visits_loop() {
    // #5: ConstraintGen must walk init/cond/update inside the loop. The ONLY
    // binary ops in CSRC live inside the loop; if the visitor were a no-op,
    // zero BinaryOp constraints would be generated for the whole program.
    let h = parse(CSRC);
    let mut gen = ConstraintGen::new(&h.pool);
    let gr = gen.generate(&h.arena, h.root);
    assert!(
        gr.constraints.iter().any(|c| matches!(
            c,
            shahin::type_inference::error::TypeConstraint::Equality {
                origin: shahin::type_inference::error::ConstraintOrigin::BinaryOp,
                ..
            }
        )),
        "cond/update inside the C-style loop must be visited and constrained (visitor #5): {:?}",
        gr.constraints
    );
}
