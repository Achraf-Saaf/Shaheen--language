//! AO-LOOP-MOVE-01 — a whole-local move inside a loop body must be rejected, on
//! both pipelines, and the ordinary loop patterns must stay accepted.
//!
//! The walks visit a loop body once, so before this rule the second iteration was
//! never modelled anywhere. Measured pre-fix:
//!
//! * `--arena`: `sh_ownsec_01_adversarial::ownsec_10_move_in_loop_body_rejected`
//!   compiled clean (ACCEPT_INVALID).
//! * the default CLI path (no `--arena`): the same source exited 0, because
//!   `normalize_program` rewrites `طالما`/`بينما`/`كرر` into `LoopExpression`
//!   (`normalizer.rs::while_to_loop`) and `SemanticAnalyzer::analyze_loop_expression`
//!   was a stub that analysed nothing — so no statement inside any loop body was
//!   type-checked, scope-checked, or ownership-checked (AO-LOOP-BODY-BLIND-SPOT-01,
//!   pinned by `legacy_reports_a_type_error_inside_a_loop_body`).
//!
//! The rule is deliberately conservative in the safe direction: it reports a body
//! move without proving back-edge reachability, so `طالما (شرط) { نقِل س; اكسر }`
//! — which Rust accepts because the `اكسر` makes the back edge unreachable — is
//! still rejected here. Values re-initialized before their move, locals declared
//! inside the body, and `ارجع` (which leaves the function instead of repeating)
//! stay valid.

use shahin::arena_to_mir::ArenaToMir;
use shahin::intern::{InternPool, SpanTable, SymbolId};
use shahin::lexer::Lexer;
use shahin::ownership_pass::OwnershipPass;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::type_inference::trait_registry::build_std_trait_registry;
use shahin::SemanticAnalyzer;
use std::collections::HashMap;

const LOOP_MOVE_MARK: &str = "نقل داخل جسم حلقة";

/// `--arena` production shape: convert → `SemanticArena::analyze` → `OwnershipPass`
/// → `ArenaToMir`, collecting every diagnostic the three stages emit.
fn arena_errors(source: &str) -> Vec<String> {
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "test source must parse: {:?}",
        parser.errors()
    );
    let normalized = shahin::normalizer::normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = shahin::convert::convert_program(&normalized, &mut pool, &mut spans);

    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);

    let mut pass = OwnershipPass::new();
    pass.set_type_props(sema.type_prop_map.clone());
    let node_type_ids: HashMap<_, _> = sema
        .iter_node_type_ids()
        .map(|(n, tid)| (n, tid.0))
        .collect();
    pass.set_node_type_ids(node_type_ids);
    let mut symbol_strings: HashMap<SymbolId, String> = HashMap::new();
    for i in 0..sema.pool().len() {
        symbol_strings.insert(SymbolId(i), sema.pool().get(SymbolId(i)).to_string());
    }
    pass.run(&arena, root, symbol_strings);

    let mut a2m = ArenaToMir::new(&sema);
    a2m.set_authoritative_registry(&build_std_trait_registry());
    let (_fns, mut errs) = a2m.generate_mir(&arena, &sema, root);
    for d in &sema.diagnostics {
        errs.push(d.message.clone());
    }
    for d in pass.diagnostics() {
        errs.push(d.message.clone());
    }
    errs
}

/// The default CLI shape: the NORMALIZED program into
/// `SemanticAnalyzer::analyze_with_arena`, exactly as `main.rs` does it. Passing the
/// unnormalized AST would keep the loop node this test is about unvisited.
fn legacy_errors(source: &str) -> Vec<String> {
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "test source must parse: {:?}",
        parser.errors()
    );
    let normalized = shahin::normalizer::normalize_program(&program);
    let mut analyzer =
        SemanticAnalyzer::with_stdlib(shahin::stdlib_loader::get_stdlib_header(None));
    let mut arena = SemanticArena::new();
    arena.set_pool(std::mem::replace(
        &mut session.interner,
        InternPool::new(),
    ));
    analyzer.analyze_with_arena(&normalized, &mut arena);
    analyzer
        .errors()
        .iter()
        .map(|e| e.to_string())
        .collect::<Vec<String>>()
}

fn has_loop_move(errs: &[String]) -> bool {
    errs.iter().any(|e| e.contains(LOOP_MOVE_MARK))
}

// =====================================================================
// Rejection side
// =====================================================================

/// `ownsec_10` shape on `--arena`: the body moves an outer owner.
#[test]
fn arena_rejects_a_move_of_an_outer_value_inside_a_loop_body() {
    let errs = arena_errors(
        "دالة main() -> عدد { متغير س = \"نص\"; طالما (1 == 1) { متغير ص = س; اكسر } ارجع 0 }",
    );
    assert!(
        has_loop_move(&errs),
        "expected the loop-move diagnosis, got {:?}",
        errs
    );
}

/// The same program on the default CLI path, which used to accept it silently.
#[test]
fn legacy_rejects_a_move_of_an_outer_value_inside_a_loop_body() {
    let errs = legacy_errors(
        "دالة main() -> عدد { متغير س = \"نص\"; طالما (1 == 1) { متغير ص = س; اكسر } ارجع 0 }",
    );
    assert!(
        has_loop_move(&errs),
        "expected the loop-move diagnosis, got {:?}",
        errs
    );
}

// =====================================================================
// Acceptance side — the rule must not eat valid programs
// =====================================================================

/// A local declared inside the body owns a fresh value every iteration, so moving
/// it is not a repeat transfer of an outer place.
#[test]
fn arena_allows_moving_a_value_created_inside_the_body() {
    let errs = arena_errors(
        "دالة main() -> عدد { طالما (1 == 1) { متغير س = \"نص\"; متغير ص = س; اكسر } ارجع 0 }",
    );
    assert!(
        !has_loop_move(&errs),
        "body-local move must not be reported, got {:?}",
        errs
    );
}

/// Re-initializing before the move is the ordinary accumulate-in-a-loop pattern.
#[test]
fn arena_allows_an_accumulator_that_is_re_initialized_every_iteration() {
    let errs = arena_errors(
        "دالة main() -> عدد {\n\
         \x20 متغير مجموع = \"\"\n\
         \x20 متغير س = \"نص\"\n\
         \x20 طالما (1 == 1) { مجموع = مجموع + س; اكسر }\n\
         \x20 ارجع 0 }",
    );
    assert!(
        !has_loop_move(&errs),
        "re-initialized accumulator must not be reported, got {:?}",
        errs
    );
}

// =====================================================================
// The legacy blind spot itself
// =====================================================================

/// AO-LOOP-BODY-BLIND-SPOT-01: the loop body must be analysed on the default path.
/// Before `analyze_loop_expression` walked the body, an undeclared name inside
/// `طالما { .. }` compiled clean.
#[test]
fn legacy_reports_an_undeclared_name_inside_a_loop_body() {
    let errs = legacy_errors(
        "دالة main() -> عدد { طالما (1 == 1) { اطبع_عدد(غير_موجود); اكسر } ارجع 0 }",
    );
    assert!(
        !errs.is_empty(),
        "the loop body was not analysed at all: expected a diagnosis for `غير_موجود`"
    );
    assert!(
        errs.iter().any(|e| e.contains("غير_موجود")),
        "expected a diagnosis naming `غير_موجود`, got {:?}",
        errs
    );
}

/// The rule fires for the `بينما` spelling too (the same normalized node), and the
/// body is checked rather than skipped.
#[test]
fn legacy_rejects_a_move_inside_a_while_body() {
    let errs = legacy_errors(
        "دالة main() -> عدد { متغير س = \"نص\"; بينما (1 == 1) { متغير ص = س; ارجع 0 } ارجع 0 }",
    );
    assert!(
        has_loop_move(&errs),
        "expected the loop-move diagnosis, got {:?}",
        errs
    );
}
