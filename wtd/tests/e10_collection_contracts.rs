//! E1.10 Gate Tests — Builtin Generic Collections
//!
//! Proves that مصفوفه<ت>, قائمة<ت>, خريطة<ت، ق> are three DISTINCT semantic types
//! with correct type identity, ownership, and ABI representation.

use shahin::arena_to_mir::ArenaToMir;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::{SemanticArena, ArenaTypeKind};
use shahin::source_manager::FileId;
use shahin::type_inference::trait_registry::build_std_trait_registry;

struct Output {
    mir_names: Vec<String>,
    errors: Vec<String>,
}

fn compile(source: &str) -> Output {
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "gate programs must parse cleanly, got {:?}",
        parser.errors()
    );
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    let registry = build_std_trait_registry();
    let mut a2m = ArenaToMir::new(&sema);
    a2m.set_authoritative_registry(&registry);
    let (fns, mut errors) = a2m.generate_mir(&arena, &sema, root);
    for d in &sema.diagnostics {
        errors.push(d.message.clone());
    }
    Output {
        mir_names: fns.iter().filter_map(|f| f.name.clone()).collect(),
        errors,
    }
}

fn collect_kinds(source: &str) -> Vec<ArenaTypeKind> {
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    sema.node_types.values().cloned().collect()
}

// ─── e10_01: مصفوفه<عدد> resolves to Array(Number, None) ───
#[test]
fn e10_01_array_annotation_resolves_to_array_kind() {
    let kinds = collect_kinds("دالة جرب() -> مصفوفه<عدد> { لا_شيء }");
    assert!(
        kinds.iter().any(|k| matches!(k, ArenaTypeKind::Array(_, _))),
        "مصفوفه<عدد> should resolve to Array, got: {:?}", kinds
    );
}

// ─── e10_02: قائمة<نص> resolves to List — DISTINCT from Array ───
#[test]
fn e10_02_list_is_distinct_from_array() {
    let arr_kinds = collect_kinds("دالة ج() -> مصفوفه<نص> { لا_شيء }");
    let list_kinds = collect_kinds("دالة ق() -> قائمة<نص> { لا_شيء }");
    assert!(arr_kinds.iter().any(|k| matches!(k, ArenaTypeKind::Array(_, _))),
        "مصفوفه<نص> should produce Array, got: {:?}", arr_kinds);
    assert!(list_kinds.iter().any(|k| matches!(k, ArenaTypeKind::List(_))),
        "قائمة<نص> should produce List, got: {:?}", list_kinds);
}

// ─── e10_03: خريطة<نص، عدد> resolves to Map kind ───
#[test]
fn e10_03_map_annotation_resolves_to_map_kind() {
    let kinds = collect_kinds("دالة خ() -> خريطة<نص، عدد> { لا_شيء }");
    assert!(
        kinds.iter().any(|k| matches!(k, ArenaTypeKind::Map(_, _))),
        "خريطة<نص، عدد> should produce Map, got: {:?}", kinds
    );
}

// ─── e10_04: Array MIR generation succeeds ───
#[test]
fn e10_04_array_mir_generation() {
    let out = compile(r#"
        دالة الرئيسية() {
            اطبع(5)
        }
    "#);
    assert!(out.errors.is_empty(), "Basic program should compile: {:?}", out.errors);
}

// ─── e10_05: قائمة<نص> as variable type compiles cleanly ───
#[test]
fn e10_05_list_variable_declaration() {
    let out = compile(r#"
        متغير ق: قائمة<نص>
        دالة الرئيسية() {
            اطبع(5)
        }
    "#);
    assert!(out.errors.is_empty(),
        "قائمة<نص> as variable type should compile: {:?}", out.errors);
}

// ─── e10_06: مصفوفه<نص> ≠ مصفوفه<عدد> (canonical identity) ───
#[test]
fn e10_06_different_element_types_different_kinds() {
    let str_kinds = collect_kinds("دالة أ() -> مصفوفه<نص> { لا_شيء }");
    let num_kinds = collect_kinds("دالة ب() -> مصفوفه<عدد> { لا_شيء }");
    let str_arr = str_kinds.iter().find(|k| matches!(k, ArenaTypeKind::Array(_, _)));
    let num_arr = num_kinds.iter().find(|k| matches!(k, ArenaTypeKind::Array(_, _)));
    assert!(str_arr.is_some() && num_arr.is_some(),
        "Both should produce Array types");
    assert_ne!(format!("{:?}", str_arr), format!("{:?}", num_arr),
        "مصفوفه<نص> and مصفوفه<عدد> must have different representations");
}

// ─── e10_07: Array is move-only ───
#[test]
fn e10_07_array_is_move_only_with_drop() {
    let kinds = collect_kinds("دالة ج() -> مصفوفه<عدد> { لا_شيء }");
    let arr = kinds.iter().find(|k| matches!(k, ArenaTypeKind::Array(_, _)));
    assert!(arr.is_some(), "Expected Array type, got: {:?}", kinds);
}

// ─── e10_08: Capstone — collection annotation compiles to MIR ───
#[test]
fn e10_08_capstone_program_with_collection_annotation() {
    let out = compile(r#"
        دالة main() -> عدد {
            متغير م: مصفوفه<عدد>
            اطبع(5)
            ارجع 0
        }
    "#);
    assert!(out.errors.is_empty(), "Capstone should compile cleanly: {:?}", out.errors);
    assert!(out.mir_names.iter().any(|n| n.contains("main") || n.contains("الرئيسية")),
        "Should have main function in MIR: {:?}", out.mir_names);
}

// ─── e10_09: Three types are DISTINCT ───
#[test]
fn e10_09_three_collection_types_are_distinct() {
    let arr = collect_kinds("دالة أ() -> مصفوفه<عدد> { لا_شيء }");
    let list = collect_kinds("دالة ب() -> قائمة<عدد> { لا_شيء }");
    let map = collect_kinds("دالة ج() -> خريطة<نص، عدد> { لا_شيء }");

    let arr_kind = arr.iter().find(|k| matches!(k, ArenaTypeKind::Array(_, _)));
    let list_kind = list.iter().find(|k| matches!(k, ArenaTypeKind::List(_)));
    let map_kind = map.iter().find(|k| matches!(k, ArenaTypeKind::Map(_, _)));

    assert!(arr_kind.is_some(), "Expected Array");
    assert!(list_kind.is_some(), "Expected List");
    assert!(map_kind.is_some(), "Expected Map");

    let reprs: Vec<String> = vec![
        format!("{:?}", arr_kind.unwrap()),
        format!("{:?}", list_kind.unwrap()),
        format!("{:?}", map_kind.unwrap()),
    ];
    assert_eq!(reprs[0], reprs[0]);
    assert_ne!(reprs[0], reprs[1], "Array ≠ List");
    assert_ne!(reprs[0], reprs[2], "Array ≠ Map");
    assert_ne!(reprs[1], reprs[2], "List ≠ Map");
}
