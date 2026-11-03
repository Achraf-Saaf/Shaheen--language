//! F01 return-enforcement oracle probe (investigation only).
//! Differential: legacy SemanticAnalyzer vs SemanticArena on return-gap cases.

use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

fn verdict(src: &str) -> (Vec<String>, Vec<String>) {
    let lexer = Lexer::new(src);
    let mut session = CompilerSession::default();
    let file_id = FileId::new();
    let mut parser = Parser::new(lexer, &mut session, file_id);
    let program = parser.parse_program();

    let mut legacy = SemanticAnalyzer::new();
    legacy.analyze(&normalize_program(&program));
    let legacy_errors: Vec<String> = legacy.errors();

    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena_nodes, root_node_id) =
        convert_program(&normalize_program(&program), &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena_nodes, root_node_id);
    let arena_errors: Vec<String> = sema.diagnostics.iter().map(|d| d.message.clone()).collect();

    (legacy_errors, arena_errors)
}

fn main() {}

#[test]
fn zz_f01_return_oracle() {
    let cases: &[(&str, &str)] = &[
        ("R1_void_fn_return_value", "دالة foo() { ارجع 42 }"),
        ("R1b_void_fn_bare_return", "دالة foo() { ارجع }"),
        (
            "R1c_void_fn_return_call",
            "دالة g() -> عدد { ارجع 1 } دالة foo() { ارجع g() }",
        ),
        (
            "R2_nonvoid_if_only_no_final",
            "دالة foo() -> عدد { اذا(صحيح) { ارجع 1 } }",
        ),
        (
            "R2b_nonvoid_while_only",
            "دالة foo() -> عدد { بينما(صحيح) { ارجع 1 } }",
        ),
        ("R3_nonvoid_no_return", "دالة foo() -> عدد { اطبع(\"أ\") }"),
        ("C1_valid_num_return", "دالة foo() -> عدد { ارجع 42 }"),
        ("C2_valid_void", "دالة foo() { اطبع(\"أ\") }"),
    ];
    for (name, src) in cases {
        let (leg, are) = verdict(src);
        let l = if leg.is_empty() {
            "ACCEPT".to_string()
        } else {
            leg.join(" | ")
        };
        let a = if are.is_empty() {
            "ACCEPT".to_string()
        } else {
            are.join(" | ")
        };
        println!("[{}] legacy={} || arena={}", name, l, a);
    }
}
