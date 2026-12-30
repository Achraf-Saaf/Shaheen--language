// ═══════════════════════════════════════════════════════════════════════
// AO-LEGACY-OPTION-RETURN-ANNOT-01 (measured 2026-11-09)
//
// The legacy lowering has its own annotation parser
// (`ast_to_mir::resolve_type_identifier`) in addition to the semantic
// analyzer's `string_to_type`. That parser knows primitives, references,
// pointers, arrays and structs, but it had no arm for the builtin
// `خيار<T>` / `نتيجه<T, E>` families: its generic branch returned the BASE
// name's resolution, and `خيار`/`نتيجه` resolve to `Unknown`.
//
// Consequence (measured on `tests/m1_capstones/capstone1_opt_some_30.sha` and
// `capstone_e19_06_full.sha`): the call destination and the function's MIR
// return type were `TypeId(11) = Unknown`, which the type table registers
// `is_drop = true`, so the terminal gate refused a legal program with
//   OGA-DROP-MISSING-DROP ... (type id 11, registered is_drop)
// even though the analyzer had already resolved the same annotation to
// `Optional(Number)` / `Generic("نتيجة", [Number, Str])`.
//
// The repair takes the analyzer's registry answer whenever the lowering's own
// answer is `Unknown`; a concrete annotation still wins (unchanged). These
// cells pin the observed type and the terminal verdict, so a regression to
// `Unknown` fails here instead of surfacing as a gate false reject.
// ═══════════════════════════════════════════════════════════════════════

use shahin::ast_to_mir::generate_mir_from_program;
use shahin::intern::{InternPool, SymbolId};
use shahin::lexer::Lexer;
use shahin::mir::MirFunction;
use shahin::ownership_gate::{GateVerdict, OwnershipForward, OwnershipInput};
use shahin::parser::Parser;
use shahin::semantic::{SemanticAnalyzer, ShahinType};
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::stdlib_loader;

fn lower(source: &str) -> (Vec<MirFunction>, SemanticArena) {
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
    let errors: Vec<String> = analyzer.errors().iter().map(ToString::to_string).collect();
    assert!(errors.is_empty(), "semantic errors: {:?}", errors);

    let programs = [&program];
    let _move_carrier = sema.materialize_move_facts_ast(&programs[..]);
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

fn shahin_type_of(mir: &MirFunction, sema: &SemanticArena) -> Option<ShahinType> {
    mir.return_type
        .and_then(|tid| sema.type_id_to_shahin_type_opt(tid))
}

fn verdict(sema: &SemanticArena, mir: &[MirFunction]) -> GateVerdict {
    let mut symbol_strings = std::collections::HashMap::new();
    for i in 0..sema.pool().len() {
        let sym = SymbolId(i);
        symbol_strings.insert(sym, sema.pool().get(sym).to_string());
    }
    let node_type_ids: std::collections::HashMap<_, _> = sema
        .iter_node_type_ids()
        .map(|(n, tid)| (n, tid.0))
        .collect();
    let input = OwnershipInput {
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
    OwnershipForward::new(input).evaluate(mir).verdict
}

const OPTION_PROGRAM: &str = r#"
دالة ابحث_عمر(اسم: عدد) -> خيار<عدد> {
    اذا (اسم == 1) {
        ارجع بعض(30)
    }
    ارجع لا_شيء
}

دالة main() -> عدد {
    طابق ابحث_عمر(1) {
        بعض(عمر) => { اطبع(عمر) }
        لا_شيء => { اطبع(-1) }
    }
    ارجع 0
}
"#;

const RESULT_PROGRAM: &str = r#"
دالة اقسم(أ: عدد, ب: عدد) -> نتيجه<عدد, نص> {
    اذا (ب == 0) {
        ارجع فشل("صفر")
    }
    ارجع نجاح(أ / ب)
}

دالة main() -> عدد {
    طابق اقسم(100, 4) {
        نجاح(ناتج) => { اطبع(ناتج) }
        فشل(_) => { اطبع(-3) }
    }
    ارجع 0
}
"#;

#[test]
fn option_return_annotation_is_not_unknown_in_legacy_lowering() {
    let (mir, sema) = lower(OPTION_PROGRAM);
    let callee = mir
        .iter()
        .find(|f| f.name.as_deref() != Some("shahin_main"))
        .expect("callee must be lowered");
    assert_eq!(
        shahin_type_of(callee, &sema),
        Some(ShahinType::Optional(Box::new(ShahinType::Number))),
        "-> خيار<عدد> must resolve to Optional(Number), not Unknown"
    );
    assert_eq!(
        verdict(&sema, &mir),
        GateVerdict::Accept,
        "a خيار<عدد> call result is Copy; the gate must not report a missing drop"
    );
}

#[test]
fn result_return_annotation_is_not_unknown_in_legacy_lowering() {
    let (mir, sema) = lower(RESULT_PROGRAM);
    let callee = mir
        .iter()
        .find(|f| f.name.as_deref() != Some("shahin_main"))
        .expect("callee must be lowered");
    assert_eq!(
        shahin_type_of(callee, &sema),
        Some(ShahinType::Generic(
            "نتيجة".to_string(),
            vec![ShahinType::Number, ShahinType::Str]
        )),
        "-> نتيجه<عدد, نص> must resolve to the analyzer's Result type, not Unknown"
    );
    assert_eq!(verdict(&sema, &mir), GateVerdict::Accept);
}
