//! Array-literal transfer hosts (Bind-adjacent assignment, struct field,
//! field reassignment) must move the literal's temporary handle instead of
//! copying it.
//!
//! A fresh `[..]` literal lowers to a temporary that owns its runtime handle.
//! When the literal is installed into an owning destination (an annotated
//! assignment, a struct-literal field, a field store), the temporary must be
//! lowered as `Operand::Move` so the emitter nulls it; otherwise the scope
//! exit destroys both the temporary and the destination — one handle, two
//! frees (`STATUS_HEAP_CORRUPTION 0xc0000374`, measured).
//!
//! Two defects fed that shape:
//!   * `Parser::parse_array_literal` stamped every literal with
//!     `SourceSpan::default()`. The Path-B authority keys each literal's
//!     transfer fact by span, so the second literal's fact was suppressed by
//!     the `contains_key` guard and both carriers resolved to the first fact
//!     (`event↔execution 1:1 violated` → `OGA-MOVE-FALSE-MOVE`).
//!   * The Path-B scope walk resolved variable/parameter annotations only via
//!     `lookup_type_id_by_name`, which does not understand generic forms such
//!     as `مصفوفة<نص>`. The binding had no type, `is_bound` was false, no
//!     assignment fact was recorded, and the temporary lowered as a `Copy`.
//!
//! These tests drive the shipping pipeline (`analyze_with_arena` + the Path-B
//! carriers + `generate_mir_from_program`), exactly like `main.rs`.

use shahin::ast_to_mir::generate_mir_from_program;
use shahin::intern::{InternPool, SymbolId};
use shahin::lexer::Lexer;
use shahin::mir::{Instruction, LocalId, MirFunction, Operand, Rvalue};
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::semantic_arena::{FactId, SemanticArena};
use shahin::source_manager::FileId;
use shahin::stdlib_loader;
use std::collections::HashSet;

fn lower_production(source: &str) -> (Vec<MirFunction>, SemanticArena) {
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "parse errors: {:?}",
        parser.errors()
    );
    let normalized = shahin::normalizer::normalize_program(&program);

    let stdlib_header = stdlib_loader::get_stdlib_header(None);
    let mut analyzer = SemanticAnalyzer::with_stdlib(stdlib_header);
    let mut sema = SemanticArena::new();
    sema.set_pool(std::mem::replace(&mut session.interner, InternPool::new()));
    analyzer.analyze_with_arena(&normalized, &mut sema);
    let semantic_errors: Vec<String> = analyzer.errors().iter().map(ToString::to_string).collect();
    assert!(
        semantic_errors.is_empty(),
        "semantic errors: {:?}",
        semantic_errors
    );

    let programs = [&program];
    let _ = sema.materialize_move_facts_ast(&programs[..]);
    sema.materialize_borrow_facts_ast(&programs[..]);

    let structs_view = sema.iter_structs_legacy().into_iter().collect();
    let enums_view = sema.iter_enums_legacy().into_iter().collect();
    let (mir, collector) = generate_mir_from_program(
        &programs[..],
        &structs_view,
        &enums_view,
        &analyzer.get_required_instantiations_snapshot(),
        &analyzer.get_instantiated_struct_types_snapshot(),
        &mut sema,
    );
    let mir_errors: Vec<String> = collector
        .diagnostics()
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert!(mir_errors.is_empty(), "MIR errors: {:?}", mir_errors);
    (mir, sema)
}

fn gate_report(source: &str) -> shahin::ownership_gate::GateReport {
    let (mir, sema) = lower_production(source);
    let mut symbol_strings = std::collections::HashMap::new();
    for i in 0..sema.pool().len() {
        let sym = SymbolId(i);
        symbol_strings.insert(sym, sema.pool().get(sym).to_string());
    }
    let node_type_ids: std::collections::HashMap<_, _> = sema
        .iter_node_type_ids()
        .map(|(n, tid)| (n, tid.0))
        .collect();
    let input = shahin::ownership_gate::OwnershipInput {
        type_props: sema.type_prop_map.clone(),
        receiver_kinds: Default::default(),
        arena: None,
        root: None,
        symbol_strings: Some(symbol_strings),
        node_type_ids: Some(node_type_ids),
        spans: None,
        canonical: Some(shahin::ownership_gate::CanonicalBorrowTable {
            borrow_facts: sema.borrow_facts.clone(),
            borrow_fact_ids: sema.borrow_fact_ids.clone(),
        }),
        canonical_move: Some(shahin::ownership_gate::CanonicalMoveTable {
            move_facts: sema.move_facts.clone(),
            move_fact_ids: sema.move_fact_ids.clone(),
            materialized: sema.move_facts_materialized,
        }),
        front_end_ownership_error: false,
    };
    shahin::ownership_gate::OwnershipForward::new(input).evaluate(&mir)
}

fn main_function<'a>(mir: &'a [MirFunction]) -> &'a MirFunction {
    mir.iter()
        .find(|f| f.name.as_deref() == Some("shahin_main"))
        .unwrap_or_else(|| {
            panic!(
                "main not found; functions = {:?}",
                mir.iter().map(|f| &f.name).collect::<Vec<_>>()
            )
        })
}

fn move_facts(f: &MirFunction) -> Vec<FactId> {
    f.move_records.iter().filter_map(|rec| rec.fact).collect()
}

fn whole_local_drops(f: &MirFunction) -> HashSet<LocalId> {
    let mut out = HashSet::new();
    for block in &f.blocks {
        for instruction in &block.instructions {
            if let Instruction::Drop(place, _) = instruction {
                if place.projection().is_empty() {
                    out.insert(place.local());
                }
            }
        }
    }
    out
}

fn assert_move_into(f: &MirFunction, local: LocalId) -> LocalId {
    for block in &f.blocks {
        for instruction in &block.instructions {
            if let Instruction::Assign(dest, Rvalue::Use(_, Operand::Move(_, src))) = instruction {
                if dest.local() == local && dest.projection().is_empty() {
                    return src.local();
                }
            }
        }
    }
    panic!("no `Move` assignment into local {local}");
}

const ANNOTATED_REASSIGN: &str = r#"
دالة رئيسية() {
    متغير أ: مصفوفة<نص>
    أ = ["س", "ص"]
    اطبع(أ[1])
}
"#;

#[test]
fn annotated_array_binding_assigned_a_literal_moves_the_temporary_once() {
    let report = gate_report(ANNOTATED_REASSIGN);
    assert_eq!(
        report.verdict,
        shahin::ownership_gate::GateVerdict::Accept,
        "diagnostics: {:?}",
        report.diagnostics
    );
    assert_eq!(report.move_false_move_count, 0);
    assert_eq!(report.move_false_copy_count, 0);
    assert_eq!(report.move_unresolved_count, 0);
    assert_eq!(report.drop_violation_count, 0);
    assert_eq!(report.dblfree_violation_count, 0);

    let (mir, _) = lower_production(ANNOTATED_REASSIGN);
    let f = main_function(&mir);
    assert_eq!(
        f.move_records.len(),
        1,
        "exactly one transfer at the assignment"
    );
    assert_eq!(
        move_facts(f).len(),
        1,
        "the transfer carries a canonical fact"
    );

    let temp = assert_move_into(f, 0);
    assert!(
        !whole_local_drops(f).contains(&temp),
        "the moved literal temporary (local {temp}) must not also be dropped"
    );
}

const STRUCT_FIELD_REASSIGN: &str = r#"
هيكل حاوية { أسماء: مصفوفة<نص> }

دالة رئيسية() {
    متغير س = حاوية { أسماء: ["س", "ص"] }
    اطبع(س.أسماء[0])
    س.أسماء = ["ع", "غ"]
    اطبع(س.أسماء[1])
}
"#;

#[test]
fn two_array_literals_serve_two_distinct_move_facts() {
    let report = gate_report(STRUCT_FIELD_REASSIGN);
    assert_eq!(
        report.verdict,
        shahin::ownership_gate::GateVerdict::Accept,
        "diagnostics: {:?}",
        report.diagnostics
    );
    assert_eq!(report.move_false_move_count, 0);
    assert_eq!(report.move_false_copy_count, 0);
    assert_eq!(report.move_unresolved_count, 0);
    assert_eq!(report.drop_violation_count, 0);
    assert_eq!(report.dblfree_violation_count, 0);

    let (mir, _) = lower_production(STRUCT_FIELD_REASSIGN);
    let f = main_function(&mir);
    assert_eq!(f.move_records.len(), 2, "one transfer per literal");
    let facts = move_facts(f);
    assert_eq!(facts.len(), 2, "every transfer is canonically anchored");
    assert_eq!(
        facts.iter().copied().collect::<HashSet<_>>().len(),
        2,
        "the two literals must not share one fact: {facts:?}"
    );

    let drops = whole_local_drops(f);
    for rec in &f.move_records {
        let temp = rec.place.local();
        assert!(
            !drops.contains(&temp),
            "moved literal temporary local {temp} must not also be dropped"
        );
    }
}
