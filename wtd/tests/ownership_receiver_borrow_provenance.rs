//! Receiver auto-borrow provenance (G3).
//!
//! Lowering synthesises a borrow to pass an instance method's receiver; the
//! program wrote no `&place`, so no golden `BorrowFact` exists for it. The Gate
//! must not call that language-mandated borrow a false record, and the
//! authority must not fabricate a source promise for it. The row is marked
//! `BorrowOrigin::ImplicitReceiver`; NLL and move-while-borrowed still grade it
//! from the MIR.
//!
//! These tests drive the shipping pipeline (`analyze_with_arena` + the Path-B
//! carriers + `generate_mir_from_program`), exactly like `main.rs`.

use shahin::ast_to_mir::generate_mir_from_program;
use shahin::intern::{InternPool, SymbolId};
use shahin::lexer::Lexer;
use shahin::mir::{BorrowOrigin, MirFunction};
use shahin::ownership_gate::{GateReport, GateVerdict, ObligationStatus, OwnershipForward};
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

fn gate_report(mir: &[MirFunction], sema: &SemanticArena) -> GateReport {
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
    OwnershipForward::new(input).evaluate(mir)
}

/// A `&ذات` method reads its receiver's field, and the caller also takes one
/// explicit source borrow — so the program carries both origins at once.
const STRUCT_METHOD_AND_SOURCE_BORROW: &str = r#"
هيكل بيانات {
    قيمة: عدد
    دالة جمع(&ذات) -> عدد {
        أرجع ذات.قيمة
    }
}
دالة main() {
    متغير ب = بيانات { قيمة: 3 }
    متغير ر = &ب
    اطبع(ر.قيمة)
    اطبع(ب.جمع())
}
"#;

/// The same receiver shape through `تطبيق` (trait impl): the body reads
/// `ذات.قيمة` and the call is the trait method.
const TRAIT_METHOD_BODY: &str = r#"
صفة قابل_للوصف {
    دالة معالجة(&ذات)
}
هيكل بيانات { قيمة: عدد }
تطبيق قابل_للوصف لـ بيانات {
    دالة معالجة(&ذات) {
        اطبع(ذات.قيمة)
    }
}
دالة main() {
    متغير أ = بيانات { قيمة: 1 }
    أ.معالجة()
}
"#;

/// A by-value receiver is passed as the struct value itself. No borrow exists
/// in the program and none may be synthesised: an address here would not match
/// the callee's declared first parameter.
const BY_VALUE_RECEIVER: &str = r#"
هيكل بيانات {
    قيمة: عدد
    دالة اقرأ(ذات) -> عدد {
        أرجع ذات.قيمة
    }
}
دالة main() {
    متغير أ = بيانات { قيمة: 7 }
    اطبع(أ.اقرأ())
}
"#;

fn implicit_rows(mir: &[MirFunction]) -> Vec<&shahin::mir::BorrowData> {
    mir.iter()
        .flat_map(|f| f.borrows.iter())
        .filter(|bd| bd.origin == BorrowOrigin::ImplicitReceiver)
        .collect()
}

fn source_rows(mir: &[MirFunction]) -> Vec<&shahin::mir::BorrowData> {
    mir.iter()
        .flat_map(|f| f.borrows.iter())
        .filter(|bd| bd.origin == BorrowOrigin::Source)
        .collect()
}

#[test]
fn struct_receiver_auto_borrow_is_accepted_and_marked_implicit() {
    let (mir, sema) = lower_production(STRUCT_METHOD_AND_SOURCE_BORROW);
    let report = gate_report(&mir, &sema);
    assert_eq!(
        report.verdict,
        GateVerdict::Accept,
        "diagnostics: {:?}",
        report.diagnostics
    );
    assert_eq!(report.borrow_false_record_count, 0);
    assert_eq!(report.borrow_false_promise_count, 0);
    assert_eq!(
        report
            .obligations
            .iter()
            .find(|o| o.code == shahin::ownership_gate::OGA_PROV)
            .unwrap()
            .status,
        ObligationStatus::Satisfied
    );

    let implicit = implicit_rows(&mir);
    assert_eq!(
        implicit.len(),
        1,
        "exactly one synthesised receiver borrow; rows = {:?}",
        mir.iter().flat_map(|f| &f.borrows).collect::<Vec<_>>()
    );
    assert!(
        implicit[0].fact.is_none(),
        "a synthesised receiver borrow carries no source promise"
    );

    let source = source_rows(&mir);
    assert!(
        !source.is_empty(),
        "the explicit `&ب` must be a Source borrow"
    );
    assert!(
        source.iter().all(|bd| bd.fact.is_some()),
        "every source borrow is still anchored to a canonical BorrowFact"
    );
}

#[test]
fn trait_impl_receiver_auto_borrow_is_accepted() {
    let (mir, sema) = lower_production(TRAIT_METHOD_BODY);
    let report = gate_report(&mir, &sema);

    assert_eq!(
        report.verdict,
        GateVerdict::Accept,
        "diagnostics: {:?}",
        report.diagnostics
    );
    assert_eq!(report.borrow_false_record_count, 0);
    assert_eq!(implicit_rows(&mir).len(), 1);
}

#[test]
fn by_value_receiver_passes_the_value_without_a_borrow() {
    let (mir, sema) = lower_production(BY_VALUE_RECEIVER);
    let report = gate_report(&mir, &sema);
    assert_eq!(
        report.verdict,
        GateVerdict::Accept,
        "diagnostics: {:?}",
        report.diagnostics
    );
    assert!(
        implicit_rows(&mir).is_empty(),
        "a by-value receiver needs no borrow; rows = {:?}",
        mir.iter().flat_map(|f| &f.borrows).collect::<Vec<_>>()
    );

    let receiver_arg = mir
        .iter()
        .flat_map(|f| f.blocks.iter())
        .find_map(|block| match &block.terminator {
            shahin::mir::Terminator::Call { args, .. } => args.first().cloned(),
            _ => None,
        })
        .expect("the fixture makes one method call with a receiver argument");
    let shahin::mir::Operand::Copy(ty, _) = receiver_arg else {
        panic!("the receiver must be a copied place, got {receiver_arg:?}");
    };
    let resolved = sema
        .type_id_to_shahin_type_opt(ty)
        .expect("the receiver operand's type resolves in the arena");
    let shahin::ShahinType::Struct(_, fields) = resolved else {
        panic!("by-value receiver must carry the struct value, got {resolved:?}");
    };
    assert!(
        !fields.is_empty(),
        "the receiver type keeps the struct's fields"
    );
}

#[test]
fn stripping_a_source_borrows_fact_still_rejects() {
    // Negative control: the ImplicitReceiver exemption must not waive a source
    // promise. Strip the explicit `&ب` fact and the Gate must reject.
    let (mir, sema) = lower_production(STRUCT_METHOD_AND_SOURCE_BORROW);
    let mut tampered = mir.clone();
    let mut stripped = 0usize;
    for func in &mut tampered {
        for bd in &mut func.borrows {
            if bd.origin == BorrowOrigin::Source && bd.fact.is_some() {
                bd.fact = None;
                stripped += 1;
            }
        }
    }
    assert!(stripped > 0, "the fixture carries a source borrow to strip");

    let report = gate_report(&tampered, &sema);
    assert_eq!(
        report.verdict,
        GateVerdict::Reject,
        "diagnostics: {:?}",
        report.diagnostics
    );
    assert!(report.borrow_false_record_count > 0);
    assert_eq!(
        report
            .obligations
            .iter()
            .find(|o| o.code == shahin::ownership_gate::OGA_PROV)
            .unwrap()
            .status,
        ObligationStatus::Failed
    );
}
