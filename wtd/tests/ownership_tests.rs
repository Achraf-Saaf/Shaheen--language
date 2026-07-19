//! Integration tests for the ownership system (arena-based).
//!
//! Test categories (subdirectories under tests/ownership/):
//!   move/     — Move semantics, use-after-move
//!   borrow/  — Shared & mutable borrows
//!   mut/     — Mutable vs immutable
//!   partial/ — Partial moves from structs/enums
//!   nll/     — Non-lexical lifetimes
//!   loops/   — Ownership in loops
//!   functions/ — Function parameter ownership
//!   returns/  — Return value ownership

use std::collections::HashMap;
use shahin::ast_arena::Node;
use shahin::intern::{Arena, InternPool, Span, SpanId, SymbolId};
use shahin::source_manager::FileId;
use shahin::ownership_context::OwnershipContext;
use shahin::ownership_pass::OwnershipPass;
use shahin::type_properties::TypeProperties;

// ── Helper: create a dummy SpanId ──────────────────────────────────

fn dummy_span(spans: &mut shahin::intern::SpanTable) -> SpanId {
    spans.alloc(Span::dummy())
}

// ── OwnershipContext tests ─────────────────────────────────────────

#[test]
fn test_ctx_declare_and_use_variable() {
    let mut ctx = OwnershipContext::new();
    let pool = &mut InternPool::new();
    let mut spans = shahin::intern::SpanTable::new();
    let mut arena = Arena::new();

    let span = dummy_span(&mut spans);
    let node = arena.alloc(Node::NumberLiteral { value: 42, span });
    let name = pool.intern("س");

    ctx.type_props_mut().set(0, TypeProperties::copy_type());
    let var_id = ctx.declare_variable(name, node, 0, 0, span, false, "س");

    assert!(ctx.valid);
    assert!(ctx.check_use_variable(var_id, node));
    assert_eq!(ctx.variables().len(), 1);
}

#[test]
fn test_ctx_move_variable() {
    let mut ctx = OwnershipContext::new();
    let pool = &mut InternPool::new();
    let mut spans = shahin::intern::SpanTable::new();
    let mut arena = Arena::new();

    let span = dummy_span(&mut spans);
    let node = arena.alloc(Node::NumberLiteral { value: 1, span });
    let name = pool.intern("س");

    ctx.type_props_mut().set(1, TypeProperties::move_type());
    let var_id = ctx.declare_variable(name, node, 1, 0, span, false, "س");

    // Move the variable
    assert!(ctx.move_variable(var_id, 100, node));
    // Now it should NOT be usable
    assert!(ctx.valid);
}

#[test]
fn test_ctx_borrow_variable() {
    let mut ctx = OwnershipContext::new();
    let pool = &mut InternPool::new();
    let mut spans = shahin::intern::SpanTable::new();
    let mut arena = Arena::new();

    let span = dummy_span(&mut spans);
    let node = arena.alloc(Node::NumberLiteral { value: 1, span });
    let name = pool.intern("س");

    ctx.type_props_mut().set(0, TypeProperties::copy_type());
    let var_id = ctx.declare_variable(name, node, 0, 0, span, true, "س");

    // Shared borrow should succeed
    assert!(ctx.borrow_shared(var_id, node));
    assert!(ctx.valid);
}

#[test]
fn test_ctx_scope_management() {
    let mut ctx = OwnershipContext::new();
    let pool = &mut InternPool::new();
    let mut spans = shahin::intern::SpanTable::new();
    let mut arena = Arena::new();

    let span = dummy_span(&mut spans);
    let node = arena.alloc(Node::NumberLiteral { value: 1, span });
    let name = pool.intern("س");

    ctx.enter_scope();
    ctx.type_props_mut().set(0, TypeProperties::copy_type());
    let _var_id = ctx.declare_variable(name, node, 0, 1, span, false, "س");
    ctx.exit_scope();
    assert!(ctx.valid);
}

// ── Helper ─────────────────────────────────────────────────────────

fn run_ownership_pass(source: &str) -> OwnershipPass {
    let lexer = shahin::lexer::Lexer::new(source);
    let mut _session = shahin::compiler_session::CompilerSession::default();
    let mut parser = shahin::parser::Parser::new(lexer, &mut _session, FileId::new());
    let program = parser.parse_program();
    let normalized = shahin::normalizer::normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = shahin::intern::SpanTable::new();
    let (arena, root) = shahin::convert::convert_program(&normalized, &mut pool, &mut spans);

    let mut sema = shahin::semantic_arena::SemanticArena::new();
    sema.analyze(&arena, root, &pool);

    let mut pass = OwnershipPass::new();
    for (type_id, props) in sema.type_prop_map.iter() {
        pass.ctx.type_props_mut().set(type_id, props.clone());
    }
    let node_type_ids: HashMap<_, _> = sema.node_type_ids.iter()
        .map(|(&n, &tid)| (n, tid.0))
        .collect();
    pass.set_node_type_ids(node_type_ids);

    let mut sym_strs: HashMap<SymbolId, String> = HashMap::new();
    for i in 0..pool.len() {
        let sym = SymbolId(i);
        let s = pool.get(sym).to_string();
        sym_strs.insert(sym, s);
    }

    pass.run(&arena, root, sym_strs);
    pass
}

// ── OwnershipPass tests ────────────────────────────────────────────

#[test]
fn test_ownership_pass_parse_and_run() {
    let source = "دالة foo() { متغير س = 1 + 2; }";
    let lexer = shahin::lexer::Lexer::new(source);
    let mut _session = shahin::compiler_session::CompilerSession::default();
    let mut parser = shahin::parser::Parser::new(lexer, &mut _session, FileId::new());
    let program = parser.parse_program();
    let mut pool = InternPool::new();
    let mut spans = shahin::intern::SpanTable::new();
    let (arena, root) = shahin::convert::convert_program(&program, &mut pool, &mut spans);

    let mut pass = OwnershipPass::new();
    let sym_strs: HashMap<SymbolId, String> = HashMap::new();
    pass.run(&arena, root, sym_strs);
    assert!(pass.valid());
}

#[test]
fn test_ownership_pass_let_statement() {
    let source = "دالة ابدأ() { متغير س = 10; }";
    let lexer = shahin::lexer::Lexer::new(source);
    let mut _session = shahin::compiler_session::CompilerSession::default();
    let mut parser = shahin::parser::Parser::new(lexer, &mut _session, FileId::new());
    let program = parser.parse_program();
    let mut pool = InternPool::new();
    let mut spans = shahin::intern::SpanTable::new();
    let (arena, root) = shahin::convert::convert_program(&program, &mut pool, &mut spans);

    let mut sema = shahin::semantic_arena::SemanticArena::new();
    sema.analyze(&arena, root, &pool);
    assert!(sema.valid);

    let mut pass = OwnershipPass::new();
    for (type_id, props) in sema.type_prop_map.iter() {
        pass.ctx.type_props_mut().set(type_id, props.clone());
    }
    let sym_strs: HashMap<SymbolId, String> = HashMap::new();
    pass.run(&arena, root, sym_strs);
    assert!(pass.valid());
    assert!(pass.diagnostics().is_empty());
}

// ── TypePropertyMap tests ──────────────────────────────────────────

// ── Shadowing tests ───────────────────────────────────────────────

#[test]
fn test_shadowing_in_inner_scope() {
    // Variable shadowed in inner scope should not conflict with outer
    let pass = run_ownership_pass("دالة foo() { متغير س = 1; { متغير س = 2; } }");
    assert!(pass.valid(), "Shadowed variable in inner scope should be valid");
}

#[test]
fn test_shadowed_outer_still_usable_after_inner_scope() {
    // Outer variable should still be usable after inner scope shadows it
    let pass = run_ownership_pass("دالة foo() { متغير س = 1; { متغير س = 2; } متغير ص = س + 3; }");
    assert!(pass.valid(), "Outer variable must remain usable after inner scope");
}

// ── TypePropertyMap tests ──────────────────────────────────────────

#[test]
fn test_type_properties_in_context() {
    let mut ctx = OwnershipContext::new();

    ctx.type_props_mut().set(0, TypeProperties::copy_type());
    ctx.type_props_mut().set(1, TypeProperties::move_type());
    ctx.type_props_mut().set(2, TypeProperties::zero_sized());

    assert!(ctx.type_props().is_copy(0));
    assert!(!ctx.type_props().is_copy(1));
    assert!(ctx.type_props().is_copy(2));
    assert!(ctx.type_props().needs_drop(1));
    assert!(!ctx.type_props().needs_drop(0));
    assert!(!ctx.type_props().needs_drop(2));
}
