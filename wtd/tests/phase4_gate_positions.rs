//! AO-GATE-NO-POSITIONS-01 (phase 4, M1 follow-on): the terminal ownership
//! gate must receive REAL source positions on every shipping route.
//!
//! Before this slice both routes handed `OwnershipInput { spans: None, .. }`:
//! `--dump-gate-report` could name the MIR block/statement of a finding but
//! never the line the user wrote. `--diagnostic` positions on the default
//! route were worse still: the AST materializers store BYTE offsets in the
//! line cells of `SemanticArena::source_spans` (the carrier resolves
//! provenance by byte span), and move facts were allocated as `Span::dummy()`.
//!
//! These tests pin the two halves of the repair:
//!   1. Path B (default CLI) — every materialized fact keeps its canonical
//!      BYTE span in `borrow_fact_source_spans` / `move_fact_source_spans`,
//!      and `gate_span_table` re-anchors a copy of the table to real 1-based
//!      (line, column) through a `SourceManager`.
//!   2. Arena route — the conversion's `CliSpanResolver` table already holds
//!      real positions, and the fact `SpanId`s index exactly that table.
//!
//! Positions are a diagnostic channel: the verdict in both tests is the same
//! `Reject` the pre-repair gate produced (no finding appears or disappears).

use shahin::ast_to_mir::generate_mir_from_program;
use shahin::compiler_session::CompilerSession;
use shahin::intern::{InternPool, SymbolId};
use shahin::lexer::Lexer;
use shahin::mir::MirFunction;
use shahin::ownership_gate::{
    CanonicalBorrowTable, CanonicalMoveTable, GateVerdict, OwnershipForward, OwnershipInput,
};
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::semantic_arena::{FactId, SemanticArena};
use shahin::source_manager::{FileId, SourceManager};
use shahin::stdlib_loader;
use std::collections::HashMap;
use std::path::PathBuf;

/// Byte-identical copy of `.temp/phase4/fixtures/05_use_after_move.sha`.
/// The moved `أ` sits on line 8 at 1-based byte column 21.
const FIX_05: &str = "// P4-05: ownership error — the record is moved into ب, then read through أ.
هيكل سجل {
    قيمة: نص
}

دالة رئيسية() {
    متغير أ = سجل { قيمة: \"نص\" }
    متغير ب = أ
    أطبع_نص(أ.قيمة)
}
";

/// Expected 1-based (line, byte-column) of the moved identifier on line 8.
const MOVE_POS: (usize, usize) = (8, 21);

struct PathB {
    mir: Vec<MirFunction>,
    sema: SemanticArena,
    file_id: FileId,
}

/// Drives the shipping default route exactly like `main.rs`: legacy analysis
/// over the AST + the Path-B canonical materializers + `generate_mir_from_program`.
fn drive_path_b(source: &str) -> PathB {
    let file_id = FileId::new();
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, file_id);
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "parse errors: {:?}",
        parser.errors()
    );
    let normalized = shahin::normalizer::normalize_program(&program);

    let mut analyzer = SemanticAnalyzer::with_stdlib(stdlib_loader::get_stdlib_header(None));
    let mut sema = SemanticArena::new();
    sema.set_pool(std::mem::replace(&mut session.interner, InternPool::new()));
    analyzer.analyze_with_arena(&normalized, &mut sema);

    let programs = [&program];
    assert!(sema.materialize_move_facts_ast(&programs[..]));
    assert!(sema.materialize_borrow_facts_ast(&programs[..]));

    let structs_view = sema.iter_structs_legacy().into_iter().collect();
    let enums_view = sema.iter_enums_legacy().into_iter().collect();
    let (mir, _collector) = generate_mir_from_program(
        &programs[..],
        &structs_view,
        &enums_view,
        &analyzer.get_required_instantiations_snapshot(),
        &analyzer.get_instantiated_struct_types_snapshot(),
        &mut sema,
    );

    PathB { mir, sema, file_id }
}

fn gate_input(sema: &SemanticArena, spans: Option<shahin::intern::SpanTable>) -> OwnershipInput {
    let mut symbol_strings: HashMap<SymbolId, String> = HashMap::new();
    for i in 0..sema.pool().len() {
        let sym = SymbolId(i);
        symbol_strings.insert(sym, sema.pool().get(sym).to_string());
    }
    let node_type_ids: HashMap<_, _> = sema
        .iter_node_type_ids()
        .map(|(n, tid)| (n, tid.0))
        .collect();
    OwnershipInput {
        type_props: sema.type_prop_map.clone(),
        receiver_kinds: HashMap::new(),
        arena: None,
        root: None,
        symbol_strings: Some(symbol_strings),
        node_type_ids: Some(node_type_ids),
        spans,
        canonical: Some(CanonicalBorrowTable {
            borrow_facts: sema.borrow_facts.clone(),
            borrow_fact_ids: sema.borrow_fact_ids.clone(),
        }),
        canonical_move: Some(CanonicalMoveTable {
            move_facts: sema.move_facts.clone(),
            move_fact_ids: sema.move_fact_ids.clone(),
            materialized: sema.move_facts_materialized,
        }),
        front_end_ownership_error: false,
    }
}

/// Path B: every materialized fact has a byte anchor, and the gate table
/// resolves the move fact to the real source position. The same input handed
/// to the gate produces a `Reject` whose OGA-UAM-USE finding names that line.
#[test]
fn path_b_gate_table_resolves_every_fact_to_its_real_position() {
    let pb = drive_path_b(FIX_05);
    assert_eq!(
        pb.sema.move_fact_source_spans.len(),
        pb.sema.move_facts.len(),
        "every AST move fact must keep its byte identity"
    );
    assert_eq!(
        pb.sema.borrow_fact_source_spans.len(),
        pb.sema.borrow_facts.len(),
        "every AST borrow fact must keep its byte identity"
    );

    let mut sm = SourceManager::new();
    sm.add_file_with_id(pb.file_id, PathBuf::from("05.sha"), FIX_05.to_string());
    let table = pb.sema.gate_span_table(&sm);

    // Spot check: the move fact for the whole-place transfer `متغير ب = أ`.
    let mut checked = 0usize;
    for (i, fact) in pb.sema.move_facts.iter().enumerate() {
        let recorded = pb.sema.move_fact_source_spans[&FactId(i)];
        let lc = sm
            .line_col(recorded)
            .expect("recorded byte span is inside the file");
        let resolved = table.get(fact.span);
        assert_eq!(
            (resolved.start_line, resolved.start_column),
            (lc.line as usize, lc.column as usize),
            "fact {i} must resolve through the gate table, not stay byte-encoded"
        );
        if resolved.start_line == MOVE_POS.0 && resolved.start_column == MOVE_POS.1 {
            checked += 1;
        }
    }
    assert_eq!(
        checked, 1,
        "exactly one move fact is the `أ` transfer on line 8, byte column 21"
    );

    let report = OwnershipForward::new(gate_input(&pb.sema, Some(table))).evaluate(&pb.mir);
    assert_eq!(report.verdict, GateVerdict::Reject);
    let uam_use = report
        .diagnostics
        .iter()
        .find(|d| d.code == "OGA-UAM-USE")
        .expect("the use-after-move must be reported");
    assert_eq!(
        uam_use.location,
        Some(MOVE_POS),
        "the terminal authority must name the move's source position"
    );
}

/// Arena route: the conversion table already carries real positions and the
/// canonical fact `SpanId`s index it. This is the table `main.rs` now passes
/// to the gate on `--arena`.
#[test]
fn arena_route_fact_spans_resolve_to_real_positions() {
    let file_id = FileId::new();
    let lexer = Lexer::new(FIX_05);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, file_id);
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "parse errors: {:?}",
        parser.errors()
    );
    let normalized = shahin::normalizer::normalize_program(&program);

    let mut sm = SourceManager::new();
    sm.add_file_with_id(file_id, PathBuf::from("05.sha"), FIX_05.to_string());

    struct Resolver<'a>(&'a SourceManager);
    impl<'a> shahin::convert::SourceSpanResolver for Resolver<'a> {
        fn resolve(
            &self,
            span: shahin::source_manager::SourceSpan,
        ) -> Option<(usize, usize, usize, usize)> {
            let file = self.0.get(span.file)?;
            let start = file.line_col(span.start)?;
            let end = file.line_col(span.end).unwrap_or(start);
            Some((
                start.line as usize,
                start.column as usize,
                end.line as usize,
                end.column as usize,
            ))
        }
    }

    let mut pool = InternPool::new();
    let mut spans = shahin::intern::SpanTable::new();
    let (arena, root) = shahin::convert::convert_program_with_resolver(
        &normalized,
        &mut pool,
        &mut spans,
        &Resolver(&sm),
    );

    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);

    assert!(!sema.move_facts.is_empty(), "fixture has a transfer");
    let mut found = false;
    for fact in &sema.move_facts {
        let sp = spans.get(fact.span);
        assert!(
            sp.start_line > 0,
            "arena facts must never carry a dummy span: {sp:?}"
        );
        if (sp.start_line, sp.start_column) == MOVE_POS {
            found = true;
        }
    }
    assert!(
        found,
        "the arena route must resolve the `أ` transfer to {MOVE_POS:?}"
    );
}
