//! Regression check: generic container parameter inference
//! (`مصفوفة<T>`/`خيار<T>`/etc.) must be accepted by BOTH the arena route
//! and the legacy route independently. Fails if either rejects the example.

use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::InternPool;
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

const SRC: &str = "دالة f<T>(م: مصفوفة<T>) -> عدد { مصفوفة_أضف(م, 1); أرجع مصفوفة_طول(م) } دالة main() -> عدد { اطبع(f(مصفوفه_جديده(0))); أرجع 0 }";

fn parse_and_normalize(source: &str) -> shahin::ast::Program {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(parser.errors().is_empty(), "parse errors: {:?}", parser.errors());
    normalize_program(&program)
}

fn arena_errors(source: &str) -> Vec<String> {
    let normalized = parse_and_normalize(source);
    let mut pool = InternPool::new();
    let mut spans = shahin::intern::SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    sema.diagnostics.iter().map(|d| d.message.clone()).collect()
}

fn legacy_errors(source: &str) -> Vec<String> {
    let normalized = parse_and_normalize(source);
    let mut analyzer = SemanticAnalyzer::new();
    analyzer.analyze(&normalized);
    analyzer.errors()
}

#[test]
fn arena_accepts_generic_container_inference() {
    let errs = arena_errors(SRC);
    assert!(errs.is_empty(), "arena rejected example: {:?}", errs);
}

#[test]
fn legacy_accepts_generic_container_inference() {
    let errs = legacy_errors(SRC);
    assert!(errs.is_empty(), "legacy rejected example: {:?}", errs);
}
