// ═══════════════════════════════════════════════════════════════════════
// Projected struct-field store ownership
//
// A store into an owned field is a canonical transfer host, exactly like a
// binding:
//   * the field owns the value the RHS materialised; the materialisation
//     temporary (a field-read deep clone, a fresh allocation) must not be
//     dropped afterwards — dropping it frees the field's descriptor
//     (measured: STATUS_HEAP_CORRUPTION on `ب.أ = س.أ`);
//   * the previous field value is released before the new one is stored,
//     otherwise the initial allocation leaks (measured on `ب.أ = ["س"]`);
//   * a struct literal transfers its owned field values the same way (the
//     backend nulls the materialisation temporary slot).
//
// The gate must therefore accept these programs and count exactly one
// release per allocation, and the MIR must not schedule a drop for the
// transferred temporary.
// ═══════════════════════════════════════════════════════════════════════

use shahin::ast_to_mir::generate_mir_from_program;
use shahin::intern::{InternPool, SymbolId};
use shahin::lexer::Lexer;
use shahin::mir::{Instruction, LocalId, MirFunction, Operand, Projection, Rvalue};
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

fn main_function(mir: &[MirFunction]) -> &MirFunction {
    mir.iter()
        .find(|f| {
            matches!(
                f.name.as_deref(),
                Some("shahin_main") | Some("الرئيسيه") | Some("الرئيسية") | Some("main")
            )
        })
        .expect("main function must be lowered")
}

fn drops_local(func: &MirFunction, local: LocalId) -> bool {
    func.blocks.iter().any(|block| {
        block.instructions.iter().any(|instruction| {
            matches!(instruction, Instruction::Drop(place, _) if place.local() == local)
        })
    }) || func
        .drop_records
        .iter()
        .any(|record| record.place.local() == local)
}

fn field_drop_count(func: &MirFunction) -> usize {
    func.blocks
        .iter()
        .flat_map(|block| block.instructions.iter())
        .filter(|instruction| {
            matches!(
                instruction,
                Instruction::Drop(place, _)
                    if matches!(place.projection().last(), Some(Projection::Field(_)))
            )
        })
        .count()
}

/// `ب.أ = س.أ`: the array-field clone lives in a materialisation temporary
/// that the field now owns. The old `[]` descriptor is released once, and the
/// clone temporary is not dropped a second time.
#[test]
fn field_store_from_sibling_field_transfers_the_clone_and_releases_the_old_value() {
    let source = r#"
هيكل حاملة { أ: مصفوفة<نص> }
دالة الرئيسية() {
    متغير س = حاملة { أ: ["أ", "ب"] }
    متغير ب = حاملة { أ: [] }
    ب.أ = س.أ
    اطبع(ب.أ[0])
}
"#;
    let report = gate_report(source);
    assert_eq!(report.verdict, shahin::ownership_gate::GateVerdict::Accept);
    assert_eq!(report.dblfree_violation_count, 0);
    assert_eq!(report.drop_violation_count, 0);

    let (mir, _sema) = lower_production(source);
    let main = main_function(&mir);
    assert!(
        field_drop_count(main) >= 1,
        "the previous owned field value must be released before the store"
    );
    // The clone temporary stored into the field owns nothing after the store.
    for block in &main.blocks {
        for instruction in &block.instructions {
            let Instruction::Assign(dest, Rvalue::Use(_, Operand::Copy(_, src))) = instruction
            else {
                continue;
            };
            if !matches!(dest.projection().last(), Some(Projection::Field(_))) {
                continue;
            }
            assert!(
                !drops_local(main, src.local()),
                "the temporary transferred into a struct field must not be dropped again"
            );
        }
    }
}

/// `ب.أ = ["س"]`: a literal array transfers its temporary into the field, and
/// the initial empty descriptor is still released exactly once.
#[test]
fn field_store_of_an_array_literal_releases_the_previous_field() {
    let source = r#"
هيكل حاملة { أ: مصفوفة<نص> }
دالة الرئيسية() {
    متغير ب = حاملة { أ: [] }
    ب.أ = ["س"]
    اطبع(ب.أ[0])
}
"#;
    let report = gate_report(source);
    assert_eq!(report.verdict, shahin::ownership_gate::GateVerdict::Accept);
    assert_eq!(report.dblfree_violation_count, 0);
    assert_eq!(report.drop_violation_count, 0);

    let (mir, _sema) = lower_production(source);
    assert!(
        field_drop_count(main_function(&mir)) >= 1,
        "overwriting `ب.أ` must release the initial empty array descriptor"
    );
}

/// `ب.اسم = "ج"` over a string field releases the previous string.
#[test]
fn string_field_overwrite_releases_the_previous_string() {
    let source = r#"
هيكل حاملة { اسم: نص }
دالة الرئيسية() {
    متغير ب = حاملة { اسم: "أ" }
    ب.اسم = "ج"
    اطبع(ب.اسم)
}
"#;
    let report = gate_report(source);
    assert_eq!(report.verdict, shahin::ownership_gate::GateVerdict::Accept);
    assert_eq!(report.dblfree_violation_count, 0);
    assert_eq!(report.drop_violation_count, 0);
    let (mir, _sema) = lower_production(source);
    assert!(field_drop_count(main_function(&mir)) >= 1);
}

/// A struct literal takes its owned field values by transfer: a temporary
/// materialised from a parameter field is moved into the constructed value and
/// must not carry its own drop.
#[test]
fn struct_literal_field_temporaries_are_not_dropped() {
    let source = r#"
هيكل صندوق { محتوي: نص, عدد: عدد }

دالة نسخ(س: صندوق) -> صندوق {
    متغير ص = صندوق { محتوي: س.محتوي, عدد: س.عدد }
    ص.محتوي = س.محتوي
    إرجع ص
}

دالة الرئيسية() {
    متغير س = صندوق { محتوي: "مرحبا", عدد: 1 }
    متغير ت = نسخ(س)
    اطبع(ت.محتوي)
}
"#;
    let report = gate_report(source);
    assert_eq!(report.verdict, shahin::ownership_gate::GateVerdict::Accept);
    assert_eq!(report.dblfree_violation_count, 0);
    assert_eq!(report.drop_violation_count, 0);

    let (mir, _sema) = lower_production(source);
    let callee = mir
        .iter()
        .find(|f| f.returns_struct && !f.is_entry)
        .expect("the struct-returning callee must be lowered");
    let mut checked = 0;
    for block in &callee.blocks {
        for instruction in &block.instructions {
            let Instruction::Assign(_, Rvalue::StructConstruct { fields, .. }) = instruction else {
                continue;
            };
            for (_, op) in fields {
                let Operand::Copy(_, src) = op else { continue };
                if !src.is_simple() || callee.locals[src.local()].name.is_some() {
                    continue;
                }
                checked += 1;
                assert!(
                    !drops_local(callee, src.local()),
                    "a struct-literal field temporary is transferred, not owned"
                );
            }
        }
    }
    assert!(
        checked >= 1,
        "the fixture must materialise a field temporary"
    );
}

/// `خ.د.اسم = "ب"`: a nested field path is the same transfer host as a
/// direct one. Before the recursive resolver it fell through to the generic
/// assignment, the LHS lowered to a read-only copy, and the value was written
/// into a dead temporary (the field kept its old value).
#[test]
fn nested_field_store_releases_the_previous_string() {
    let source = r#"
هيكل داخل { اسم: نص }
هيكل خارج { د: داخل }
دالة الرئيسية() {
    متغير خ = خارج { د: داخل { اسم: "أ" } }
    خ.د.اسم = "ب"
    اطبع(خ.د.اسم)
}
"#;
    let report = gate_report(source);
    assert_eq!(report.verdict, shahin::ownership_gate::GateVerdict::Accept);
    assert_eq!(report.dblfree_violation_count, 0);
    assert_eq!(report.drop_violation_count, 0);

    let (mir, _sema) = lower_production(source);
    let main = main_function(&mir);
    assert!(
        field_drop_count(main) >= 1,
        "the nested field's previous string must be released before the store"
    );
    let nested_store = main
        .blocks
        .iter()
        .flat_map(|b| b.instructions.iter())
        .any(|instruction| {
            matches!(
                instruction,
                Instruction::Assign(place, _)
                    if matches!(
                        place.projection(),
                        [Projection::Field(_), Projection::Field(_)]
                    )
            )
        });
    assert!(
        nested_store,
        "the store must target the owned two-level field place, not a temporary"
    );
}

/// `ب.د.أ = س.د.أ`: a nested array-field clone is transferred into the target
/// field, its materialisation temporary is not dropped, and the previous empty
/// descriptor is released once.
#[test]
fn nested_array_field_store_transfers_the_clone() {
    let source = r#"
هيكل داخل { أ: مصفوفة<نص> }
هيكل خارج { د: داخل }
دالة الرئيسية() {
    متغير س = خارج { د: داخل { أ: ["أ", "ب"] } }
    متغير ب = خارج { د: داخل { أ: [] } }
    ب.د.أ = س.د.أ
    اطبع(ب.د.أ[0])
}
"#;
    let report = gate_report(source);
    assert_eq!(report.verdict, shahin::ownership_gate::GateVerdict::Accept);
    assert_eq!(report.dblfree_violation_count, 0);
    assert_eq!(report.drop_violation_count, 0);

    let (mir, _sema) = lower_production(source);
    let main = main_function(&mir);
    assert!(field_drop_count(main) >= 1);
    for block in &main.blocks {
        for instruction in &block.instructions {
            let Instruction::Assign(dest, Rvalue::Use(_, Operand::Copy(_, src))) = instruction
            else {
                continue;
            };
            if dest.projection().len() < 2 {
                continue;
            }
            if !matches!(dest.projection().last(), Some(Projection::Field(_))) {
                continue;
            }
            assert!(
                !drops_local(main, src.local()),
                "the clone transferred into a nested field must not be dropped again"
            );
        }
    }
}

/// `خ.د = داخل { … }`: replacing a nested owned aggregate releases its old
/// contents before the constructed value overwrites the slot.
#[test]
fn nested_aggregate_field_overwrite_releases_the_old_contents() {
    let source = r#"
هيكل داخل { اسم: نص }
هيكل خارج { د: داخل }
دالة الرئيسية() {
    متغير خ = خارج { د: داخل { اسم: "أ" } }
    خ.د = داخل { اسم: "ج" }
    اطبع(خ.د.اسم)
}
"#;
    let report = gate_report(source);
    assert_eq!(report.verdict, shahin::ownership_gate::GateVerdict::Accept);
    assert_eq!(report.dblfree_violation_count, 0);
    assert_eq!(report.drop_violation_count, 0);
    let (mir, _sema) = lower_production(source);
    assert!(field_drop_count(main_function(&mir)) >= 1);
}

/// `ر.د.اسم = "ب"` through a reference base: the emitter loads the pointer and
/// walks the whole field chain on the pointee, so the store reaches the field
/// and the previous string is released exactly once. Previously the identifier-
/// only resolver could not see the path and the value was silently lost.
///
/// Restated 2026-11-08 (AO-LEGACY-REF-FIELD-STORE-NO-FACT-01): this cell used a
/// shared `&خ` borrow, which the legacy route silently accepted while the arena
/// refused it. The field store through a shared reference now records a
/// `MirDerefStoreFact` and `OwnershipForward` refuses it on both routes
/// (`OGA-DEREF-STORE-SHARED-REF`); the storage-semantics assertions this cell
/// owns are exercised through a legal `&متحرك (خ)` borrow instead. The refusal
/// itself is pinned in `contract_133_deref_store.rs`.
#[test]
fn reference_base_nested_field_store_reaches_the_pointee() {
    let source = r#"
هيكل داخل { اسم: نص }
هيكل خارج { د: داخل }
دالة الرئيسية() {
    متغير خ = خارج { د: داخل { اسم: "أ" } }
    متغير ر = &متحرك (خ)
    ر.د.اسم = "ب"
    اطبع(خ.د.اسم)
}
"#;
    let report = gate_report(source);
    assert_eq!(report.verdict, shahin::ownership_gate::GateVerdict::Accept);
    assert_eq!(report.dblfree_violation_count, 0);
    assert_eq!(report.drop_violation_count, 0);

    let (mir, _sema) = lower_production(source);
    let main = main_function(&mir);
    assert!(field_drop_count(main) >= 1);
    let nested_store = main
        .blocks
        .iter()
        .flat_map(|b| b.instructions.iter())
        .any(|instruction| {
            matches!(
                instruction,
                Instruction::Assign(place, _)
                    if matches!(
                        place.projection(),
                        [Projection::Field(_), Projection::Field(_)]
                    )
            )
        });
    assert!(
        nested_store,
        "the store must target the pointee's two-level field place"
    );
}

/// `(*ر).اسم = "ب"` — the explicit dereference spelling resolves to the same
/// pointee storage as `ر.اسم`. Before the resolver understood the prefix form,
/// the store fell through to the generic path and vanished into a temporary.
///
/// Restated 2026-11-08: the base is a `&متحرك (خ)` borrow so the store is
/// legal; the shared spelling of this shape is refused by the gate (E3).
#[test]
fn deref_spelled_field_store_reaches_the_pointee() {
    let source = r#"
هيكل حاملة { اسم: نص }
دالة الرئيسية() {
    متغير خ = حاملة { اسم: "أ" };
    متغير ر = &متحرك (خ);
    (*ر).اسم = "ب";
    اطبع(خ.اسم);
}
"#;
    let report = gate_report(source);
    assert_eq!(report.verdict, shahin::ownership_gate::GateVerdict::Accept);
    assert_eq!(report.dblfree_violation_count, 0);
    assert_eq!(report.drop_violation_count, 0);
    let (mir, _sema) = lower_production(source);
    assert!(field_drop_count(main_function(&mir)) >= 1);
}

/// `(*ر).د.اسم = "ج"` — prefix dereference followed by a nested field path.
///
/// Restated 2026-11-08: the base is a `&متحرك (خ)` borrow so the store is
/// legal; the shared spelling of this shape is refused by the gate (E3).
#[test]
fn deref_spelled_nested_field_store_reaches_the_pointee() {
    let source = r#"
هيكل داخل { اسم: نص }
هيكل خارج { د: داخل }
دالة الرئيسية() {
    متغير خ = خارج { د: داخل { اسم: "أ" } };
    متغير ر = &متحرك (خ);
    (*ر).د.اسم = "ج";
    اطبع(خ.د.اسم);
}
"#;
    let report = gate_report(source);
    assert_eq!(report.verdict, shahin::ownership_gate::GateVerdict::Accept);
    assert_eq!(report.dblfree_violation_count, 0);
    assert_eq!(report.drop_violation_count, 0);
    let (mir, _sema) = lower_production(source);
    assert!(field_drop_count(main_function(&mir)) >= 1);
}

/// `(*خ.ع).س = 7` where `خ.ع` is a POINTER-typed intermediate field: the
/// address walk must load the pointer value between the field GEP and the
/// pointee GEP. Before the load was inserted, the backend failed closed on this
/// shape (`emit_field_address` saw a non-struct at the second level). The owner
/// only holds a raw pointer, so no destructor may free the pointee.
#[test]
fn pointer_typed_intermediate_field_store_reaches_the_pointee() {
    let source = r#"
هيكل نقطه { س: عدد, ص: عدد }
هيكل حاملة { ع: مؤشر<نقطه> }
دالة الرئيسية() {
    متغير ب: مؤشر<نقطه> = حجز(16)
    متغير خ = حاملة { ع: ب }
    غير_آمن {
        (*خ.ع).س = 7
        اطبع_عدد((*خ.ع).س)
    }
}
"#;
    let report = gate_report(source);
    assert_eq!(report.verdict, shahin::ownership_gate::GateVerdict::Accept);
    assert_eq!(report.dblfree_violation_count, 0);
    assert_eq!(report.drop_violation_count, 0);

    let (mir, _sema) = lower_production(source);
    let main = main_function(&mir);
    let pointee_store = main.blocks.iter().flat_map(|b| b.instructions.iter()).any(
        |instruction| {
            matches!(
                instruction,
                Instruction::Assign(place, Rvalue::Use(_, Operand::Constant(_, shahin::mir::Constant::Int(7))))
                    if matches!(
                        place.projection(),
                        [Projection::Field(_), Projection::Field(_)]
                    )
            )
        },
    );
    assert!(
        pointee_store,
        "the store must reach the pointee field place through the pointer field"
    );
    assert_eq!(
        field_drop_count(main),
        0,
        "a raw-pointer field is not owned; the pointee must never be freed by the owner"
    );
}
