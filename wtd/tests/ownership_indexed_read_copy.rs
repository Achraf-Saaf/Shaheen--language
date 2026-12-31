//! An indexed read (`أ[0]`) materialises a fresh duplicate; it is not a
//! transfer out of the array.
//!
//! The backend lowers the read through `shahin_array_get`, which returns the
//! stored pointer without copying, and then duplicates the value into the
//! destination (`shahin_strdup` for `نص`, a field-by-field / element-by-element
//! clone for an aggregate, a boxed copy for a pointer-slot aggregate) — the
//! same non-destructive convention as a field read. The array keeps its own
//! element. The Path-B authority nevertheless recorded a Move fact for the
//! indexed source, so the gate rejected a legal program with
//! `OGA-MOVE-FALSE-COPY` ("the semantic transfer promise is false Copy") — the
//! carrier's Copy was the sound choice.
//!
//! Element types WITHOUT a deep-copy authority (an enum / optional carrying an
//! owned payload) keep the fail-closed response: the read is rejected rather
//! than shallow-copied. The second test pins the duplicate contract for a
//! struct element, the third pins the fail-closed backend for a payload enum.

use shahin::ast_to_mir::generate_mir_from_program;
use shahin::intern::{InternPool, SymbolId};
use shahin::lexer::Lexer;
use shahin::mir::{Instruction, LocalId, MirFunction, Terminator};
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::stdlib_loader;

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
        .find(|f| f.name.as_deref() == Some("shahin_main") || f.name.as_deref() == Some("الرئيسية"))
        .unwrap_or_else(|| {
            panic!(
                "main not found; functions = {:?}",
                mir.iter().map(|f| &f.name).collect::<Vec<_>>()
            )
        })
}

fn array_get_call_sites(f: &MirFunction) -> Vec<LocalId> {
    let mut out = Vec::new();
    for block in &f.blocks {
        let Terminator::Call {
            func: shahin::mir::Operand::Constant(_, shahin::mir::Constant::String(name)),
            destination: Some((place, _)),
            ..
        } = &block.terminator
        else {
            continue;
        };
        if name == "shahin_array_get" && place.projection().is_empty() {
            out.push(place.local());
        }
    }
    out
}

fn dropped_locals(f: &MirFunction) -> Vec<LocalId> {
    let mut out = Vec::new();
    for block in &f.blocks {
        for instruction in &block.instructions {
            if let Instruction::Drop(place, _) = instruction {
                if place.projection().is_empty() {
                    out.push(place.local());
                }
            }
        }
    }
    out
}

const STRING_ELEMENT_READ: &str = r#"
دالة الرئيسية() {
    متغير أ: مصفوفة<نص> = ["س", "ص"]
    متغير ش = أ[0]
    أ[1] = ش
    اطبع(ش)
    اطبع(أ[1])
}
"#;

#[test]
fn string_element_read_into_a_binding_is_a_duplicate_not_a_transfer() {
    let report = gate_report(STRING_ELEMENT_READ);
    assert_eq!(
        report.verdict,
        shahin::ownership_gate::GateVerdict::Accept,
        "diagnostics: {:?}",
        report.diagnostics
    );
    assert_eq!(report.uam_unresolved_count, 0);
    assert_eq!(report.move_false_move_count, 0);
    assert_eq!(report.move_false_copy_count, 0);
    assert_eq!(report.drop_violation_count, 0);
    assert_eq!(report.dblfree_violation_count, 0);

    let (mir, _) = lower_production(STRING_ELEMENT_READ);
    let f = main_function(&mir);
    assert!(
        !array_get_call_sites(f).is_empty(),
        "the indexed read must lower through shahin_array_get"
    );
    assert_eq!(
        f.move_records.len(),
        0,
        "an indexed string read is a duplicate, never a transfer: {:?}",
        f.move_records
    );
    // The bound duplicate is owned and destroyed exactly once.
    let binding = f
        .locals
        .iter()
        .position(|local| local.name.as_deref() == Some("ش"))
        .expect("binding ش") as LocalId;
    assert_eq!(
        dropped_locals(f).iter().filter(|&&l| l == binding).count(),
        1,
        "the duplicate binding is destroyed exactly once: {:?}",
        dropped_locals(f)
    );
}

const STRUCT_ELEMENT_READ: &str = r#"
هيكل ح {
    س: نص,
}

دالة رئيسية() {
    متغير م: مصفوفة<ح> = [ح { س: "أ" }]
    متغير ه = م[0]
    اطبع(ه.س)
}
"#;

#[test]
fn struct_element_read_is_a_deep_copy_not_a_transfer() {
    let report = gate_report(STRUCT_ELEMENT_READ);
    assert_eq!(
        report.verdict,
        shahin::ownership_gate::GateVerdict::Accept,
        "diagnostics: {:?}",
        report.diagnostics
    );
    assert_eq!(report.uam_unresolved_count, 0);
    assert_eq!(report.move_false_move_count, 0);
    assert_eq!(report.move_false_copy_count, 0);
    assert_eq!(report.drop_violation_count, 0);
    assert_eq!(report.dblfree_violation_count, 0);

    let (mir, _) = lower_production(STRUCT_ELEMENT_READ);
    let f = main_function(&mir);
    assert!(
        !array_get_call_sites(f).is_empty(),
        "the indexed read must lower through shahin_array_get"
    );
    assert_eq!(
        f.move_records.len(),
        0,
        "a struct element read is a duplicate, never a transfer: {:?}",
        f.move_records
    );
    let binding = f
        .locals
        .iter()
        .position(|local| local.name.as_deref() == Some("ه"))
        .expect("binding ه") as LocalId;
    assert_eq!(
        dropped_locals(f).iter().filter(|&&l| l == binding).count(),
        1,
        "the duplicated binding is destroyed exactly once: {:?}",
        dropped_locals(f)
    );
}

const PAYLOAD_ENUM_ELEMENT_READ: &str = r#"
نوع رسالة { بسيط, نصي(نص) }

دالة رئيسية() {
    متغير م: مصفوفة<رسالة> = [رسالة::نصي("أ")]
    متغير ه = م[0]
    اطبع("تم")
}
"#;

#[test]
fn payload_enum_element_read_stays_fail_closed() {
    let (mir, mut sema) = lower_production(PAYLOAD_ENUM_ELEMENT_READ);
    let result = shahin::mir_to_ir::generate_ir_from_mir(
        &mir,
        "payload_enum_probe",
        &mut sema,
        &Default::default());
    let err = result.expect_err(
        "an enum carrying an owned payload has no deep copy; the read must be rejected, \
         never shallow-copied",
    );
    assert!(
        err.contains("deep-copy"),
        "expected a fail-closed deep-copy diagnostic, got: {err}"
    );
}
