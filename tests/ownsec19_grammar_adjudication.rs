//! AO-OWNSEC-19-GRAMMAR-ADJUDICATION — why `sh_ownsec_01_adversarial::ownsec_19`
//! fails, and what the Copy-field reuse invariant actually needs.
//!
//! The audit cell's fixture is:
//!
//! ```text
//! هيكل نقطة { س عدد ص عدد }
//! ```
//!
//! `Parser::parse_struct_definition` requires a `Token::Slice` (`:`) between a field
//! name and its type, and `spec/02_syntax.md` declares
//! `field_decl ::= IDENTIFIER ':' type (',' IDENTIFIER ':' type)*`, so that source is
//! outside the grammar: it does not parse, and `audit_probe` reports
//! `Err("PARSE: ..")` before any ownership engine runs. The cell asserts
//! `assert_accepted`, so a parse failure is a cell failure — the invariant it means to
//! protect (a struct whose fields are all Copy stays usable through every field read)
//! was never actually exercised.
//!
//! `tests/sh_ownsec_01_adversarial.rs` declares itself not to be modified by
//! production code changes, so the fixture stays as written and these cells pin the
//! conformant spelling of the same program instead: the field separator is part of the
//! grammar, not part of the ownership claim.
//!
//! Measured (`.temp/probe61/p19ok.shahin`): legacy `--stop-after mir` exit 0 with no
//! diagnostics; `--arena` analyses clean and the process exit code is the program's own
//! return value (`1`), which is the documented `--arena` residual (it ignores
//! `--stop-after` and runs the binary).

use shahin::arena_to_mir::ArenaToMir;
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable, SymbolId};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::ownership_pass::OwnershipPass;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::type_inference::trait_registry::build_std_trait_registry;
use shahin::SemanticAnalyzer;
use std::collections::HashMap;

/// The program `ownsec_19` means to test, written in the grammar the parser accepts.
const CONFORMANT_COPY_FIELD_PROGRAM: &str = r#"هيكل نقطة { س: عدد, ص: عدد }
دالة main() -> عدد { متغير ن = نقطة { س: 1, ص: 2 }; اطبع(ن.س); اطبع(ن.ص); ارجع ن.س }"#;

/// The fixture exactly as the audit cell writes it — no colons between field names
/// and types.
const AUDIT_FIXTURE: &str = r#"هيكل نقطة { س عدد ص عدد }
دالة main() -> عدد { متغير ن = نقطة { س: 1, ص: 2 }; اطبع(ن.س); اطبع(ن.ص); ارجع ن.س }"#;

/// The `--arena` production pipeline, same shape as the audit harness.
fn arena_diagnostics(source: &str) -> Vec<String> {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);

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
    for e in parser.errors() {
        errs.push(format!("PARSE: {e}"));
    }
    for d in &sema.diagnostics {
        errs.push(d.message.clone());
    }
    for d in pass.diagnostics() {
        errs.push(d.message.clone());
    }
    errs
}

fn legacy_diagnostics(source: &str) -> Vec<String> {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    let parse_errors: Vec<String> = parser.errors().clone();
    // The parser holds `&mut session`, so it has to be released before the interner
    // is taken out of it.
    drop(parser);
    let normalized = normalize_program(&program);
    let mut analyzer =
        SemanticAnalyzer::with_stdlib(shahin::stdlib_loader::get_stdlib_header(None));
    let mut arena = SemanticArena::new();
    arena.set_pool(std::mem::replace(&mut session.interner, InternPool::new()));
    analyzer.analyze_with_arena(&normalized, &mut arena);
    let mut errs: Vec<String> = parse_errors;
    errs.extend(analyzer.errors().iter().map(|e| e.to_string()));
    errs
}

/// The claim `ownsec_19` is about: reading every Copy field of a struct, twice, does
/// not move the struct. Both pipelines must accept the conformant program.
#[test]
fn conformant_all_copy_struct_reads_are_accepted_by_both_pipelines() {
    let arena_errs = arena_diagnostics(CONFORMANT_COPY_FIELD_PROGRAM);
    assert!(
        arena_errs.is_empty(),
        "arena rejected the conformant Copy-field program: {:?}",
        arena_errs
    );

    let legacy_errs = legacy_diagnostics(CONFORMANT_COPY_FIELD_PROGRAM);
    assert!(
        legacy_errs.is_empty(),
        "legacy rejected the conformant Copy-field program: {:?}",
        legacy_errs
    );
}

/// And the reason the audit cell cannot pass: its fixture is a parse error, so no
/// ownership verdict of any kind is produced for it. Pinned here so a future change
/// that makes the colon-less form parse (i.e. a grammar change) is a deliberate,
/// reviewed decision rather than a side effect.
#[test]
fn audit_fixture_without_field_separators_is_a_parse_error_not_an_ownership_verdict() {
    let parse_only = {
        let lexer = Lexer::new(AUDIT_FIXTURE);
        let mut session = CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let _ = parser.parse_program();
        parser.errors().to_vec()
    };
    assert!(
        !parse_only.is_empty(),
        "expected the colon-less struct to fail the grammar; if it now parses, \
         spec/02_syntax.md's field_decl changed and ownsec_19 must be re-adjudicated"
    );
    assert!(
        parse_only
            .iter()
            .any(|e| e.contains("Slice") || e.contains('[') || e.contains("}")),
        "expected the field-separator expectation in the parse errors, got {:?}",
        parse_only
    );
}
