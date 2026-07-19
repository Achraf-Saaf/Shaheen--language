//! Move semantics tests for the arena ownership pass.

use std::collections::HashMap;
use shahin::intern::{InternPool, SymbolId};
use shahin::ownership_pass::OwnershipPass;
use shahin::source_manager::FileId;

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

#[test]
fn test_move_variable_basic() {
    let pass = run_ownership_pass("دالة foo() { متغير س = 5; }");
    assert!(pass.valid());
}

#[test]
fn test_move_string_variable() {
    let pass = run_ownership_pass("دالة foo() { متغير س = \"نص\"; }");
    assert!(pass.valid());
}

#[test]
fn test_move_variable_used_in_expr() {
    let pass = run_ownership_pass("دالة foo() { متغير س = 5; متغير ص = س + 3; }");
    assert!(pass.valid());
}
