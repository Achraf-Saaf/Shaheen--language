//! A `نص` produced by a compiler builtin and returned by value must carry a
//! canonical move fact, exactly like a literal-initialised binding.
//!
//! `ربط_نصوص` is linked through the runtime ABI and has no AST declaration, so
//! the legacy analysis path's function registry does not contain it. Before the
//! registry fallback in `SemanticArena::resolve_value_type_ast`, the binding
//! `متغير س = ربط_نصوص(...)` resolved to no type, the move-fact walk classified
//! it Copy, and `ارجع س` lowered as a Copy with no move or drop. Measured
//! pre-fix: `[OGA-DROP-MISSING-DROP] ... local 0 ... is dropped NOWHERE and
//! moved NOWHERE` (the program was rejected), and the string temporary was freed
//! while the returned handle still pointed at it.
//!
//! This drives the production flow (`analyze_with_arena` + the Path-B move-fact
//! materializer, as `main.rs` does) rather than the test-only `analyze`, because
//! only the arena-backed analysis supplies the type registry the carrier reads.

use shahin::ast_to_mir::generate_mir_from_program;
use shahin::compiler_session::CompilerSession;
use shahin::intern::InternPool;
use shahin::lexer::Lexer;
use shahin::mir::{MirFunction, Operand, Terminator};
use shahin::parser::Parser;
use shahin::semantic::{SemanticAnalyzer, ShahinType};
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::stdlib_loader;

const SOURCE: &str = r#"
دالة انتاج() -> نص {
    متغير س = ربط_نصوص("a", "b")
    ارجع س
}

دالة الرئيسيه() {
    اطبع_نص(انتاج())
}
"#;

#[test]
fn builtin_string_binding_carries_move_fact_and_lowers_return_as_move() {
    let lexer = Lexer::new(SOURCE);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "parse errors: {:?}",
        parser.errors()
    );

    let stdlib_header = stdlib_loader::get_stdlib_header(None);
    let mut analyzer = SemanticAnalyzer::with_stdlib(stdlib_header);
    let mut sema = SemanticArena::new();
    sema.set_pool(std::mem::replace(&mut session.interner, InternPool::new()));
    analyzer.analyze_with_arena(&program, &mut sema);
    let semantic_errors: Vec<String> = analyzer.errors().iter().map(ToString::to_string).collect();
    assert!(
        semantic_errors.is_empty(),
        "semantic errors: {:?}",
        semantic_errors
    );

    assert!(
        sema.materialize_move_facts_ast(&[&program]),
        "the Path-B move-fact carrier must materialise"
    );

    let (mir, collector) = generate_mir_from_program(
        &[&program],
        &analyzer.get_structs_snapshot(),
        &analyzer.get_enums_snapshot(),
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

    let producer = mir
        .iter()
        .find(|f: &&MirFunction| f.locals.iter().any(|l| l.name.as_deref() == Some("س")))
        .expect("producer binding `س` must exist");

    let binding = producer
        .locals
        .iter()
        .position(|l| l.name.as_deref() == Some("س"))
        .expect("binding index") as shahin::mir::LocalId;

    assert!(
        matches!(
            sema.type_id_to_shahin_type_opt(producer.locals[binding as usize].ty),
            Some(ShahinType::Str)
        ),
        "the builtin result must be typed as a string in the binding slot"
    );

    let returned = producer
        .blocks
        .iter()
        .find_map(|b| match &b.terminator {
            Terminator::Return {
                value: Some(op), ..
            } => Some(op),
            _ => None,
        })
        .expect("producer must return a value");

    assert!(
        matches!(returned, Operand::Move(_, place) if place.local() == binding),
        "`ارجع س` must lower as a Move of the binding, got {returned:?}"
    );

    assert_eq!(
        producer.move_records.len(),
        1,
        "exactly one canonical move record is expected"
    );
    let record = &producer.move_records[0];
    assert_eq!(record.place.local(), binding);
    assert!(
        record.fact.is_some(),
        "the move record must be anchored to a canonical MoveFact"
    );
}
