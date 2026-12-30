//! Reading an owned value through a field chain must produce a well-typed,
//! independently-droppable temporary.
//!
//! `ن.الحالة.المدخل` is lowered as two reads: a struct-typed read of
//! `الحالة`, then a string read from that temporary. Two defects met here:
//!
//!   * `get_field_type_from_expr` only resolved an identifier's struct, so the
//!     nested read fell back to `Number`. The temporary was then never dropped
//!     (the backend `shahin_strdup`ked string leaked) and the release axis lost
//!     the field's string identity.
//!   * The release axis modelled a struct-typed field read as a token ALIAS of
//!     the source. The backend instead deep-copies string leaves into the
//!     destination (`clone_owned_strings_in_place`) and keeps the source
//!     readable, so dropping the temporary and then the source (or vice versa)
//!     is two frees of two distinct allocations — not one allocation freed
//!     twice. The alias model produced a false `DBLFREE-RELEASE-R1`.
//!
//! These tests drive the shipping pipeline (`analyze_with_arena` + the Path-B
//! carriers + `generate_mir_from_program`), exactly like `main.rs`.

use shahin::ast_to_mir::generate_mir_from_program;
use shahin::intern::{InternPool, SymbolId};
use shahin::lexer::Lexer;
use shahin::mir::{Instruction, LocalId, MirFunction, Operand, Rvalue};
use shahin::parser::Parser;
use shahin::semantic::SemanticAnalyzer;
use shahin::semantic_arena::SemanticArena;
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

fn drop_sites(f: &MirFunction) -> Vec<LocalId> {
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

/// Locals whose value is read out of a temporary that was itself produced by a
/// field read: the inner read of a chain such as `ن.الحالة.المدخل`.
fn nested_field_read_locals(f: &MirFunction) -> Vec<LocalId> {
    let field_reads: HashSet<LocalId> = f
        .blocks
        .iter()
        .flat_map(|block| block.instructions.iter())
        .filter_map(|instruction| match instruction {
            Instruction::Assign(dest, Rvalue::FieldAccess { .. })
                if dest.projection().is_empty() =>
            {
                Some(dest.local())
            }
            _ => None,
        })
        .collect();
    let mut out = Vec::new();
    for block in &f.blocks {
        for instruction in &block.instructions {
            if let Instruction::Assign(
                dest,
                Rvalue::FieldAccess {
                    object: Operand::Copy(_, place) | Operand::Move(_, place),
                    ..
                },
            ) = instruction
            {
                if place.projection().is_empty() && field_reads.contains(&place.local()) {
                    out.push(dest.local());
                }
            }
        }
    }
    out
}

const NESTED_FIELD_PRINT: &str = r#"
هيكل حال_محلل {
    المدخل: نص,
    الموقع: عدد,
}

هيكل ناتج_تقدم {
    الحالة: حال_محلل,
    النص: نص,
}

دالة رئيسية() {
    متغير أ = حال_محلل {
        المدخل: "مرحبا",
        الموقع: 1,
    }
    متغير ن = ناتج_تقدم {
        الحالة: أ,
        النص: "تم",
    }
    اطبع(ن.الحالة.المدخل)
    اطبع(ن.النص)
}
"#;

#[test]
fn nested_struct_field_read_is_typed_dropped_and_accepted() {
    let report = gate_report(NESTED_FIELD_PRINT);
    assert_eq!(
        report.verdict,
        shahin::ownership_gate::GateVerdict::Accept,
        "diagnostics: {:?}",
        report.diagnostics
    );
    assert_eq!(report.drop_violation_count, 0);
    assert_eq!(report.drop_gap_count, 0);
    assert_eq!(report.dblfree_violation_count, 0);

    let (mir, _) = lower_production(NESTED_FIELD_PRINT);
    let f = main_function(&mir);
    let nested = nested_field_read_locals(f);
    assert_eq!(
        nested.len(),
        1,
        "one nested field read; field reads = {:?}",
        f.blocks
            .iter()
            .flat_map(|b| b.instructions.iter())
            .filter(|i| matches!(i, Instruction::Assign(_, Rvalue::FieldAccess { .. })))
            .count()
    );
    let local = nested[0];
    assert_ne!(
        f.locals[local as usize].ty.0, 0,
        "the nested read must carry the field's real type, not the Number fallback"
    );
    assert!(
        drop_sites(f).contains(&local),
        "the nested string temporary (local {local}) must be dropped; drops = {:?}",
        drop_sites(f)
    );
}

const STRUCT_FIELD_READ_BIND: &str = r#"
هيكل حال_محلل {
    المدخل: نص,
    الموقع: عدد,
}

هيكل ناتج_تقدم {
    الحالة: حال_محلل,
    النص: نص,
}

دالة رئيسية() {
    متغير أ = حال_محلل {
        المدخل: "مرحبا",
        الموقع: 1,
    }
    متغير ن = ناتج_تقدم {
        الحالة: أ,
        النص: "تم",
    }
    متغير ل = ن.الحالة
    اطبع(ل.المدخل)
    اطبع(ن.النص)
}
"#;

#[test]
fn struct_field_read_bound_to_a_named_local_transfers_once() {
    let report = gate_report(STRUCT_FIELD_READ_BIND);
    assert_eq!(
        report.verdict,
        shahin::ownership_gate::GateVerdict::Accept,
        "diagnostics: {:?}",
        report.diagnostics
    );
    assert_eq!(report.drop_violation_count, 0);
    assert_eq!(report.drop_gap_count, 0);
    assert_eq!(report.dblfree_violation_count, 0);

    let (mir, _) = lower_production(STRUCT_FIELD_READ_BIND);
    let f = main_function(&mir);
    // `ل` is a named binding: the field value is MOVED out of `ن` into it, so
    // exactly one of the two later destroys frees the string leaf.
    let binding = f
        .locals
        .iter()
        .position(|local| local.name.as_deref() == Some("ل"))
        .expect("binding ل") as LocalId;
    let moved_from_projection =
        f.blocks
            .iter()
            .flat_map(|b| b.instructions.iter())
            .any(|instruction| match instruction {
                Instruction::Assign(dest, Rvalue::Use(_, Operand::Move(_, src)))
                    if dest.local() == binding && dest.projection().is_empty() =>
                {
                    !src.projection().is_empty()
                }
                _ => false,
            });
    assert!(
        moved_from_projection,
        "the field read must move the projected source into the named binding"
    );
    assert_eq!(
        drop_sites(f)
            .iter()
            .filter(|&&local| local == binding)
            .count(),
        1,
        "the named binding is destroyed exactly once"
    );
}
