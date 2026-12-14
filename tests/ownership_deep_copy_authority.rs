//! Deep-copy authority for owned aggregates (continuation 27).
//!
//! The Path-B authority treated every non-Copy field/element read as a
//! transfer. For arrays that promise is false: `شاهين_array_get` returns the
//! stored handle and the backend duplicates it, and a field read out of an
//! owned struct must leave the source field owned so it stays readable. These
//! tests pin the two shapes the authority now classifies as value reads:
//!
//! * a nested `مصفوفة<مصفوفة<نص>>` element read (no move fact, one deep clone,
//!   one destruction per owner), and
//! * a `مصفوفة<نص>` field read bound to a named local (the source struct keeps
//!   its field; reading it again is not a use-after-move).
//!
//! Struct elements (`مصفوفة<ح>`) are duplicates too: the array stores a heap box
//! and the read copies the aggregate out of it (pinned in
//! `ownership_indexed_read_copy.rs`). Element types that still have no deep copy
//! (an enum / optional carrying an owned payload) keep the fail-closed response.

use shahin::ast_to_mir::generate_mir_from_program;
use shahin::intern::{InternPool, SymbolId};
use shahin::lexer::Lexer;
use shahin::mir::{Instruction, LocalId, MirFunction, Operand, Rvalue};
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
    gate_report_with(source, false)
}

/// The shipping record-maintaining optimizer followed by canonical block
/// renumbering (`ast_to_mir`), which copy-propagates a temporary straight into
/// the place that reads it.
fn optimize_like_lowering(mir: &mut [MirFunction]) {
    for f in mir.iter_mut() {
        let _ = shahin::mir_optimize::optimize_mir_maintaining_records(f);
        shahin::mir_canonicalize::renumber_blocks(f);
    }
}

fn gate_report_with(source: &str, optimize: bool) -> shahin::ownership_gate::GateReport {
    let (mut mir, sema) = lower_production(source);
    if optimize {
        optimize_like_lowering(&mut mir);
    }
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

fn named_local(f: &MirFunction, name: &str) -> LocalId {
    f.locals
        .iter()
        .position(|local| local.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("local {name} not found")) as LocalId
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

fn ir_for(mir: &[MirFunction], sema: &mut SemanticArena, name: &str) -> String {
    shahin::mir_to_ir::generate_ir_from_mir(
        mir,
        name,
        sema,
        &Default::default(),
        &Default::default(),
    )
    .expect("generate LLVM IR for the deep-copy probe")
}

fn count(haystack: &str, needle: &str) -> usize {
    haystack.match_indices(needle).count()
}

const NESTED_ARRAY_READ: &str = r#"
دالة الرئيسية() {
    متغير م: مصفوفة<مصفوفة<نص>> = [["أ", "ب"]]
    متغير ع = م[0]
    اطبع(ع[0])
    اطبع(م[0][1])
}
"#;

#[test]
fn nested_array_element_read_is_a_deep_duplicate() {
    let report = gate_report(NESTED_ARRAY_READ);
    assert_eq!(
        report.verdict,
        shahin::ownership_gate::GateVerdict::Accept,
        "diagnostics: {:?}",
        report.diagnostics
    );
    assert_eq!(report.move_false_copy_count, 0);
    assert_eq!(report.uam_unresolved_count, 0);
    assert_eq!(report.drop_violation_count, 0);
    assert_eq!(report.drop_gap_count, 0);
    assert_eq!(report.dblfree_violation_count, 0);

    let (mir, mut sema) = lower_production(NESTED_ARRAY_READ);
    let f = main_function(&mir);
    assert_eq!(
        f.move_records.len(),
        0,
        "a nested element read is a value read, never a transfer: {:?}",
        f.move_records
    );

    // Both the source array `م` and the bound duplicate `ع` own their own
    // allocation and are destroyed exactly once each.
    let source = named_local(f, "م");
    let binding = named_local(f, "ع");
    let drops = dropped_locals(f);
    assert_eq!(
        drops.iter().filter(|&&l| l == source).count(),
        1,
        "the source array is destroyed once: {drops:?}"
    );
    assert_eq!(
        drops.iter().filter(|&&l| l == binding).count(),
        1,
        "the duplicate binding is destroyed once: {drops:?}"
    );

    // The backend materialises the duplicate with the typed array API: the
    // inner literal element stored into the outer literal, the `م[0]` read
    // bound to `ع`, and the base of the re-read `م[0][1]` each clone a handle
    // instead of aliasing one.
    let ir = ir_for(&mir, &mut sema, "nested_array_read");
    assert_eq!(
        count(&ir, "call i8* @shahin_array_new_typed"),
        3,
        "expected one clone per duplicated nested array:\n{ir}"
    );
    assert!(
        count(&ir, "call void @shahin_array_copy_in") >= 2,
        "each clone must copy its elements:\n{ir}"
    );
    assert!(
        count(&ir, "call i8* @shahin_array_get") >= 2,
        "the element reads still go through shahin_array_get:\n{ir}"
    );
}

const ARRAY_FIELD_READ: &str = r#"
هيكل حاوية { أسماء: مصفوفة<نص> }

دالة الرئيسية() {
    متغير س = حاوية { أسماء: ["أ", "ب"] }
    متغير ع = س.أسماء
    اطبع(ع[0])
    اطبع(س.أسماء[1])
}
"#;

#[test]
fn array_field_read_bound_to_a_named_local_keeps_the_source_owned() {
    let report = gate_report(ARRAY_FIELD_READ);
    assert_eq!(
        report.verdict,
        shahin::ownership_gate::GateVerdict::Accept,
        "diagnostics: {:?}",
        report.diagnostics
    );
    assert_eq!(report.move_false_copy_count, 0);
    assert_eq!(report.uam_unresolved_count, 0);
    assert_eq!(report.drop_violation_count, 0);
    assert_eq!(report.drop_gap_count, 0);
    assert_eq!(report.dblfree_violation_count, 0);

    let (mir, mut sema) = lower_production(ARRAY_FIELD_READ);
    let f = main_function(&mir);

    // No move may carry a projection: a `Move` of `س.أسماء` would null the
    // field, and the later `س.أسماء[1]` read would then name a dead handle.
    let projected_moves: Vec<_> = f
        .move_records
        .iter()
        .filter(|record| !record.place.projection().is_empty())
        .collect();
    assert!(
        projected_moves.is_empty(),
        "the array field read must be a duplicate, not a transfer: {projected_moves:?}"
    );

    let source = named_local(f, "س");
    let binding = named_local(f, "ع");
    let drops = dropped_locals(f);
    assert_eq!(
        drops.iter().filter(|&&l| l == source).count(),
        1,
        "the source struct is destroyed once: {drops:?}"
    );
    assert_eq!(
        drops.iter().filter(|&&l| l == binding).count(),
        1,
        "the array binding is destroyed once: {drops:?}"
    );

    let ir = ir_for(&mir, &mut sema, "array_field_read");
    assert!(
        count(&ir, "call i8* @shahin_array_new_typed") >= 1,
        "the field read must deep-clone the handle:\n{ir}"
    );
    assert!(
        count(&ir, "call i8* @shahin_array_get") >= 2,
        "both the binding and the original field stay readable:\n{ir}"
    );
}

// ── Caller memory and aggregate literals (continuation 28) ──────────────
//
// Three shapes that previously mislabelled ownership:
//
// * a nested struct-literal field is a fresh temporary for exactly one host,
// * a by-value parameter is CALLER memory, so binding/returning it is a value
//   read (deep duplicate), never a transfer the callee may serve,
// * struct-literal facts are keyed by source span, so two literals must not
//   share one identity.

fn callee<'a>(mir: &'a [MirFunction]) -> &'a MirFunction {
    mir.iter()
        .find(|f| f.name.as_deref() != Some("shahin_main") && f.name.as_deref() != Some("الرئيسية"))
        .unwrap_or_else(|| {
            panic!(
                "callee not found; functions = {:?}",
                mir.iter().map(|f| &f.name).collect::<Vec<_>>()
            )
        })
}

/// The instruction that serves `record`'s `Operand::Move` — a struct-field
/// install. This is the authority's 1:1 event↔execution anchor: the record's
/// location must name the very instruction whose field value is the Move.
fn serving_struct_field_move(f: &MirFunction, record: &shahin::mir::MirMoveRecord) {
    let instruction = f.blocks[record.location.block]
        .instructions
        .get(record.location.statement)
        .unwrap_or_else(|| panic!("no instruction at {record:?}"));
    match instruction {
        Instruction::Assign(_, Rvalue::StructConstruct { fields, .. }) => {
            let served = fields
                .iter()
                .any(|(_, op)| matches!(op, Operand::Move(_, place) if *place == record.place));
            assert!(
                served,
                "record {record:?} is anchored at an instruction that does not serve it: {instruction:?}"
            );
        }
        other => panic!("record {record:?} anchored at a non-construct instruction {other:?}"),
    }
}

fn assert_supported(report: &shahin::ownership_gate::GateReport) {
    assert_eq!(
        report.verdict,
        shahin::ownership_gate::GateVerdict::Accept,
        "diagnostics: {:?}",
        report.diagnostics
    );
    assert_eq!(report.move_false_move_count, 0);
    assert_eq!(report.move_false_copy_count, 0);
    assert_eq!(report.uam_unresolved_count, 0);
    assert_eq!(report.drop_violation_count, 0);
    assert_eq!(report.drop_gap_count, 0);
    assert_eq!(report.dblfree_violation_count, 0);
}

const NESTED_STRUCT_LITERAL: &str = r#"
هيكل حال { المدخل: نص, الموقع: عدد }
هيكل ناتج { الحالة: حال, النص: نص }

دالة الرئيسية() {
    متغير ل = ناتج { الحالة: حال { المدخل: "مرحبا", الموقع: 1 }, النص: "تم" }
    اطبع(ل.الحالة.المدخل)
    اطبع(ل.النص)
}
"#;

#[test]
fn nested_struct_literal_payload_moves_into_its_host() {
    let report = gate_report(NESTED_STRUCT_LITERAL);
    assert_supported(&report);

    let (mir, _sema) = lower_production(NESTED_STRUCT_LITERAL);
    let f = main_function(&mir);
    assert_eq!(
        f.move_records.len(),
        1,
        "exactly the nested literal transfer: {:?}",
        f.move_records
    );
    let record = &f.move_records[0];
    assert!(
        record.fact.is_some(),
        "the transfer must carry its canonical fact: {record:?}"
    );
    serving_struct_field_move(f, record);

    let inner = record.place.local();
    let binding = named_local(f, "ل");
    let drops = dropped_locals(f);
    assert!(
        !drops.contains(&inner),
        "the transferred temporary must not be destroyed a second time: {drops:?}"
    );
    assert_eq!(
        drops.iter().filter(|&&l| l == binding).count(),
        1,
        "the binding owns the aggregate: {drops:?}"
    );
}

const TWO_STRUCT_LITERALS: &str = r#"
هيكل حال { المدخل: نص }
هيكل ناتج { الحالة: حال }

دالة الرئيسية() {
    متغير أ = ناتج { الحالة: حال { المدخل: "أ" } }
    متغير ب = ناتج { الحالة: حال { المدخل: "ب" } }
    اطبع(أ.الحالة.المدخل)
    اطبع(ب.الحالة.المدخل)
}
"#;

#[test]
fn struct_literal_facts_have_distinct_span_identities() {
    let report = gate_report(TWO_STRUCT_LITERALS);
    assert_supported(&report);

    let (mir, _sema) = lower_production(TWO_STRUCT_LITERALS);
    let f = main_function(&mir);
    assert_eq!(
        f.move_records.len(),
        2,
        "each nested literal transfers exactly once: {:?}",
        f.move_records
    );
    for record in &f.move_records {
        serving_struct_field_move(f, record);
    }
    let first = f.move_records[0].fact.expect("first literal fact");
    let second = f.move_records[1].fact.expect("second literal fact");
    assert_ne!(
        first, second,
        "two literals must not resolve to one span-keyed fact"
    );
}

const RETURN_STRUCT_FIELD_FROM_PARAM: &str = r#"
هيكل حال { المدخل: نص, الموقع: عدد }
هيكل ناتج { الحالة: حال, النص: نص }

دالة استخرج(ن: ناتج) -> حال {
    أرجع ن.الحالة
}

دالة الرئيسية() {
    متغير ل = استخرج(ناتج { الحالة: حال { المدخل: "مرحبا", الموقع: 1 }, النص: "تم" })
    اطبع(ل.المدخل)
}
"#;

#[test]
fn returning_a_field_of_a_by_value_parameter_deep_clones_it() {
    let report = gate_report(RETURN_STRUCT_FIELD_FROM_PARAM);
    assert_supported(&report);

    let (mir, mut sema) = lower_production(RETURN_STRUCT_FIELD_FROM_PARAM);
    let callee = callee(&mir);
    assert_eq!(callee.param_count, 1);
    assert!(
        callee.move_records.is_empty(),
        "a by-value parameter is caller memory, never a transfer: {:?}",
        callee.move_records
    );
    let callee_drops = dropped_locals(callee);
    assert!(
        !callee_drops.contains(&0),
        "the callee must not destroy caller memory: {callee_drops:?}"
    );

    let f = main_function(&mir);
    assert_eq!(
        f.move_records.len(),
        1,
        "only the nested literal in the argument transfers: {:?}",
        f.move_records
    );
    serving_struct_field_move(f, &f.move_records[0]);

    let ir = ir_for(&mir, &mut sema, "return_struct_field_param");
    assert!(
        count(&ir, "call i8* @shahin_strdup") >= 3,
        "the returned field must be duplicated for the caller:\n{ir}"
    );
}

const RETURN_ARRAY_FIELD_FROM_PARAM: &str = r#"
هيكل حاوية { أسماء: مصفوفة<نص> }

دالة استخرج(س: حاوية) -> مصفوفة<نص> {
    أرجع س.أسماء
}

دالة رئيسية() {
    متغير ع = استخرج(حاوية { أسماء: ["أ", "ب"] })
    اطبع(ع[0])
    اطبع(ع[1])
}
"#;

#[test]
fn returning_an_array_field_of_a_by_value_parameter_deep_clones_it() {
    let report = gate_report(RETURN_ARRAY_FIELD_FROM_PARAM);
    assert_supported(&report);

    let (mir, mut sema) = lower_production(RETURN_ARRAY_FIELD_FROM_PARAM);
    let callee = callee(&mir);
    assert!(
        callee.move_records.is_empty(),
        "a projected read of caller memory is a value read: {:?}",
        callee.move_records
    );
    assert!(!dropped_locals(callee).contains(&0));

    let ir = ir_for(&mir, &mut sema, "return_array_field_param");
    assert!(
        count(&ir, "call i8* @shahin_array_new_typed") >= 1,
        "the returned array must be a fresh owner:\n{ir}"
    );
    assert!(
        count(&ir, "call void @shahin_array_copy_in") >= 1,
        "the clone must copy its elements:\n{ir}"
    );
}

const BIND_STRING_PARAM: &str = r#"
دالة اعرض(ن: نص) {
    متغير ت = ن
    اطبع(ت)
}

دالة رئيسية() {
    متغير س = "مرحبا"
    اعرض(س)
    اطبع(س)
}
"#;

#[test]
fn binding_a_by_value_string_parameter_duplicates_instead_of_moving() {
    let report = gate_report(BIND_STRING_PARAM);
    assert_supported(&report);

    let (mir, mut sema) = lower_production(BIND_STRING_PARAM);
    let callee = callee(&mir);
    assert!(
        callee.move_records.is_empty(),
        "binding caller memory is a value read: {:?}",
        callee.move_records
    );
    assert_eq!(
        dropped_locals(callee),
        vec![named_local(callee, "ت")],
        "the callee local owns (and frees) its own duplicate, not caller memory"
    );

    let ir = ir_for(&mir, &mut sema, "bind_string_param");
    assert!(
        count(&ir, "call i8* @shahin_strdup") >= 2,
        "both the literal and the callee's binding own a fresh string:\n{ir}"
    );
}

const RETURN_WHOLE_ARRAY_PARAM: &str = r#"
دالة انسخ(س: مصفوفة<نص>) -> مصفوفة<نص> {
    أرجع س
}

دالة رئيسية() {
    متغير م: مصفوفة<نص> = ["أ", "ب"]
    متغير ع = انسخ(م)
    اطبع(ع[0])
}
"#;

#[test]
fn returning_whole_array_parameter_is_a_deep_duplicate() {
    let report = gate_report(RETURN_WHOLE_ARRAY_PARAM);
    assert_supported(&report);

    let (mir, mut sema) = lower_production(RETURN_WHOLE_ARRAY_PARAM);
    let callee = callee(&mir);
    assert!(
        callee.move_records.is_empty(),
        "the callee hands back a duplicate, not the caller's handle: {:?}",
        callee.move_records
    );
    assert!(!dropped_locals(callee).contains(&0));

    let ir = ir_for(&mir, &mut sema, "return_whole_array_param");
    assert!(
        count(&ir, "call i8* @shahin_array_new_typed") >= 1,
        "the return must duplicate the caller's array:\n{ir}"
    );
    assert!(
        count(&ir, "call void @shahin_array_copy_in") >= 1,
        "the duplicate must own its own elements:\n{ir}"
    );
}

const RETURNED_FIELD_FROM_REASSIGNED_PARAM: &str = r#"
هيكل حال { الموقع: عدد, المدخل: نص }
هيكل ناتج { النص: نص, الحالة: حال }

دالة تقدم(س: حال) -> حال {
    متغير ت = س
    رجع ت
}

دالة اقرأ(س: حال) -> ناتج {
    س = تقدم(س)
    رجع ناتج { النص: "أ", الحالة: س }
}

دالة الرئيسية() {
    متغير س = حال { الموقع: 0, المدخل: "س" }
    متغير ن = اقرأ(س)
    اطبع(ن.النص)
}
"#;

fn function_named<'a>(mir: &'a [MirFunction], prefix: &str) -> &'a MirFunction {
    mir.iter()
        .find(|f| f.name.as_deref().is_some_and(|n| n.starts_with(prefix)))
        .unwrap_or_else(|| {
            panic!(
                "function {prefix}* not found; functions = {:?}",
                mir.iter().map(|f| &f.name).collect::<Vec<_>>()
            )
        })
}

/// The shipping optimizer propagates a struct-typed call result straight into
/// the literal field that reads it:
///
/// ```text
/// س = تقدم(س)
/// رجع ناتج { ..., الحالة: س }   // Copy(field) is rewritten to Copy(sret temp)
/// ```
///
/// The temporary is a dead alias of the returned aggregate's field — exactly
/// the D4 aliasing representation, whose intermediate `Assign` the optimizer
/// erased. Before the gate understood construct-field copies, the corpus
/// `اقرأ_نص` was rejected with `OGA-DROP-MISSING-DROP` in optimized mode only.
#[test]
fn optimized_construct_field_from_a_returned_temp_is_not_a_missing_drop() {
    for optimize in [false, true] {
        let report = gate_report_with(RETURNED_FIELD_FROM_REASSIGNED_PARAM, optimize);
        assert_supported(&report);
    }

    let (mut mir, _sema) = lower_production(RETURNED_FIELD_FROM_REASSIGNED_PARAM);
    optimize_like_lowering(&mut mir);
    let reader = function_named(&mir, "w_x627x642x631x627");
    let fields = reader
        .blocks
        .iter()
        .flat_map(|b| &b.instructions)
        .find_map(|instruction| match instruction {
            Instruction::Assign(_, Rvalue::StructConstruct { fields, .. }) => Some(fields),
            _ => None,
        })
        .expect("the reader must construct the result struct");
    let transferred_temp = fields
        .iter()
        .find_map(|(_, op)| match op {
            Operand::Copy(_, place)
                if place.is_simple()
                    && (place.local() as usize) >= reader.param_count
                    && reader.locals[place.local() as usize].name.is_none() =>
            {
                Some(place.local() as usize)
            }
            _ => None,
        })
        .expect("the optimized literal field must read a compiler temporary directly");
    assert!(
        reader
            .drop_records
            .iter()
            .all(|r| r.place.local() as usize != transferred_temp),
        "the transferred temporary is a dead alias, not a second owner: {:?}",
        reader.drop_records
    );
    assert!(
        dropped_locals(reader)
            .iter()
            .all(|&l| l as usize != transferred_temp),
        "no destructor may be emitted for the dead alias: {:?}",
        dropped_locals(reader)
    );
}

// ---------------------------------------------------------------------------
// Container layout: an aggregate element with owned fields has no pointer-word
// duplicate. The array stores it in a heap box (`shahin_malloc`), clones the
// owned fields INTO the box, and destroys each box on overwrite and teardown.
// ---------------------------------------------------------------------------

const STRUCT_ARRAY_LITERAL: &str = r#"
هيكل نقطه { اسم: نص }

دالة الرئيسية() {
    متغير م = [نقطه { اسم: "أ" }, نقطه { اسم: "ب" }]
    اطبع(م[0].اسم)
    اطبع(م[1].اسم)
}
"#;

#[test]
fn struct_array_elements_are_heap_boxed_and_released() {
    assert_supported(&gate_report(STRUCT_ARRAY_LITERAL));
    let (mir, mut sema) = lower_production(STRUCT_ARRAY_LITERAL);
    let ir = ir_for(&mir, &mut sema, "struct_array_box");
    assert!(
        count(&ir, "call i8* @shahin_malloc") >= 2,
        "every aggregate element needs its own box:\n{ir}"
    );
    assert!(
        count(&ir, "call i8* @shahin_strdup") >= 2,
        "the owned field must be cloned INTO the box, never shared with the source:\n{ir}"
    );
    assert!(
        count(&ir, "call void @shahin_free") >= 2,
        "teardown must release every box:\n{ir}"
    );
    assert!(
        ir.contains("aboxd_free_"),
        "teardown must walk the boxed slots:\n{ir}"
    );
}

const STRUCT_PUSH: &str = r#"
هيكل نقطه { اسم: نص }

دالة الرئيسية() {
    متغير ن = نقطه { اسم: "أ" }
    متغير م: مصفوفة<نقطه> = []
    مصفوفة_اضف(م, ن)
    اطبع(م[0].اسم)
}
"#;

#[test]
fn pushing_a_struct_boxes_and_owns_the_element() {
    assert_supported(&gate_report(STRUCT_PUSH));
    let (mir, mut sema) = lower_production(STRUCT_PUSH);
    let ir = ir_for(&mir, &mut sema, "struct_push_box");
    assert!(
        count(&ir, "call i8* @shahin_malloc") >= 1,
        "the appended aggregate must be boxed:\n{ir}"
    );
    assert!(
        count(&ir, "@shahin_array_push(i8*") >= 1,
        "the array must receive the box pointer:\n{ir}"
    );
    assert!(
        count(&ir, "call i8* @shahin_strdup") >= 1,
        "the pushed element's owned field must be an independent copy:\n{ir}"
    );
}

const STRUCT_OVERWRITE: &str = r#"
هيكل نقطه { اسم: نص }

دالة الرئيسية() {
    متغير م = [نقطه { اسم: "أ" }]
    م[0] = نقطه { اسم: "ب" }
    اطبع(م[0].اسم)
}
"#;

#[test]
fn overwriting_a_boxed_slot_releases_the_replaced_box() {
    assert_supported(&gate_report(STRUCT_OVERWRITE));
    let (mir, mut sema) = lower_production(STRUCT_OVERWRITE);
    let ir = ir_for(&mir, &mut sema, "struct_overwrite_box");
    assert!(
        count(&ir, "call i8* @shahin_malloc") >= 2,
        "both the initial and the replacing element need a box:\n{ir}"
    );
    assert!(
        ir.contains("abox_release_"),
        "the replaced box (fields + allocation) must be released exactly here:\n{ir}"
    );
}

const NESTED_STRUCT_PUSH: &str = r#"
هيكل نقطه { اسم: نص }

دالة الرئيسية() {
    متغير داخلي = [نقطه { اسم: "أ" }, نقطه { اسم: "ب" }]
    متغير تجمع = [[نقطه { اسم: "س" }]]
    مصفوفة_اضف(تجمع, داخلي)
    اطبع(مصفوفة_طول(تجمع))
    اطبع(تجمع[1][0].اسم)
    اطبع(تجمع[1][1].اسم)
}
"#;

#[test]
fn pushing_a_struct_array_deep_clones_its_boxes() {
    assert_supported(&gate_report(NESTED_STRUCT_PUSH));
    let (mir, mut sema) = lower_production(NESTED_STRUCT_PUSH);
    let ir = ir_for(&mir, &mut sema, "nested_struct_push");
    assert!(
        count(&ir, "call void @shahin_array_copy_in") >= 1,
        "the outer array must receive a deep duplicate of the inner one:\n{ir}"
    );
    assert!(
        ir.contains("array_clone_box_copy_"),
        "each boxed element must be copied into a fresh box, not shared:\n{ir}"
    );
}

const PAYLOAD_ENUM_PUSH: &str = r#"
نوع رسالة { بسيط, نصي(نص) }

دالة الرئيسية() {
    متغير م: مصفوفة<رسالة> = []
    مصفوفة_اضف(م, رسالة::بسيط)
}
"#;

#[test]
fn pushing_a_payload_enum_stays_fail_closed() {
    let (mir, mut sema) = lower_production(PAYLOAD_ENUM_PUSH);
    let err = shahin::mir_to_ir::generate_ir_from_mir(
        &mir,
        "payload_enum_push",
        &mut sema,
        &Default::default(),
        &Default::default(),
    )
    .expect_err("an enum carrying an owned payload has no deep copy; push must fail closed");
    assert!(
        err.contains("لا يوجد لها نسخ عميق"),
        "expected the fail-closed deep-copy diagnostic, got: {err}"
    );
}
