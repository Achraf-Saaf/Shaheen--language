//! Parser tests for C-bound extern declarations (F1 / section 1.1).
//!
//! Covers both syntactic forms, valid C symbols, and invalid symbols, asserting
//! a single diagnostic with no cascading errors.

use shahin::ast::ExternStatement;
use shahin::compiler_session::CompilerSession;
use shahin::lexer::Lexer;
use shahin::parser::Parser;
use shahin::source_manager::FileId;

fn parse(src: &str) -> (usize, Vec<String>) {
    let mut session = CompilerSession::default();
    let file_id = FileId::new();
    let mut parser = Parser::new(Lexer::new(src), &mut session, file_id);
    let program = parser.parse_program();
    let errs = parser.errors().len();
    // Collect c_symbol values from ExternStatement nodes.
    let mut symbols = Vec::new();
    for s in &program.statements {
        if let Some(e) = s.as_any().downcast_ref::<ExternStatement>() {
            symbols.push(e.c_symbol.clone().unwrap_or_default());
        }
    }
    let _ = program;
    (errs, symbols)
}

// ── Both forms parse cleanly and carry the C symbol ──────────────────────

#[test]
fn c_bound_extern_with_function_keyword() {
    let src = "خارجي \"my_add\" دالة جمع(أ: عدد, ب: عدد) -> عدد";
    let (errs, symbols) = parse(src);
    assert_eq!(errs, 0, "expected no parser errors");
    assert_eq!(symbols, vec!["my_add".to_string()]);
}

#[test]
fn c_bound_extern_without_function_keyword() {
    let src = "خارجي \"my_fn\" جمع(أ: عدد, ب: عدد) -> عدد";
    let (errs, symbols) = parse(src);
    assert_eq!(errs, 0, "expected no parser errors");
    assert_eq!(symbols, vec!["my_fn".to_string()]);
}

// ── Valid C symbols ──────────────────────────────────────────────────────

#[test]
fn c_bound_extern_valid_symbols() {
    for sym in ["A", "_x", "foo123", "SQLite3_open", "_", "a_b_c"] {
        let src = format!("خارجي \"{}\" دالة ف(أ: عدد) -> عدد", sym);
        let (errs, symbols) = parse(&src);
        assert_eq!(errs, 0, "symbol {:?} should parse cleanly", sym);
        assert_eq!(symbols, vec![sym.to_string()]);
    }
}

// ── Invalid C symbols: single diagnostic, no cascade ─────────────────────

#[test]
fn c_bound_extern_invalid_symbol_single_diagnostic() {
    for sym in ["", "1bad", "has-dash", "has.dot", "has space", "nonasciié"] {
        let src = format!("خارجي \"{}\" دالة ف(أ: عدد) -> عدد", sym);
        let (errs, _symbols) = parse(&src);
        assert_eq!(
            errs, 1,
            "symbol {:?} should produce exactly one diagnostic, got {}",
            sym, errs
        );
    }
}

#[test]
fn c_bound_extern_invalid_symbol_no_cascade_with_following_statement() {
    let src = "خارجي \"1bad\" دالة ف(أ: عدد) -> عدد\nدالة رئيسية() -> عدد { رجع 0 }";
    let (errs, _symbols) = parse(src);
    assert_eq!(
        errs, 1,
        "expected a single diagnostic, got {} (cascade)",
        errs
    );
}
