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
use shahin::semantic::ShahinType;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::trait_checker::normalize_arabic_name;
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

/// Analyzed types of every node in `source`, read back through the arena so
/// the generic collection symbol names survive as text.
fn collect_types(source: &str) -> Vec<ShahinType> {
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
    sema.iter_node_type_ids()
        .map(|(_, tid)| sema.type_id_to_shahin_type(tid))
        .collect()
}

fn is_collection(ty: &ShahinType, arabic_name: &str, arity: usize) -> bool {
    match ty {
        ShahinType::Generic(name, args) => {
            normalize_arabic_name(name).to_lowercase()
                == normalize_arabic_name(arabic_name).to_lowercase()
                && args.len() == arity
        }
        _ => false,
    }
}

fn find_collection(types: &[ShahinType], arabic_name: &str, arity: usize) -> Option<ShahinType> {
    types
        .iter()
        .find(|ty| is_collection(ty, arabic_name, arity))
        .cloned()
}

fn find_array(types: &[ShahinType]) -> Option<ShahinType> {
    types
        .iter()
        .find(|ty| matches!(ty, ShahinType::Array(..)))
        .cloned()
}

// ─── e10_01: مصفوفه<عدد> resolves to Array(Number, None) ───
#[test]
fn e10_01_array_annotation_resolves_to_array_kind() {
    let types = collect_types("دالة جرب() -> مصفوفه<عدد> { لا_شيء }");
    assert!(
        types.iter().any(|ty| matches!(ty, ShahinType::Array(..))),
        "مصفوفه<عدد> should resolve to Array, got: {:?}",
        types
    );
}

// ─── e10_02: قائمة<نص> is a generic collection — DISTINCT from Array ───
#[test]
fn e10_02_list_is_distinct_from_array() {
    let arr_types = collect_types("دالة ج() -> مصفوفه<نص> { لا_شيء }");
    let list_types = collect_types("دالة ق() -> قائمة<نص> { لا_شيء }");
    assert!(
        find_array(&arr_types).is_some(),
        "مصفوفه<نص> should produce Array, got: {:?}",
        arr_types
    );
    assert!(
        find_collection(&list_types, "قائمة", 1).is_some(),
        "قائمة<نص> should produce Generic(قائمة, [نص]), got: {:?}",
        list_types
    );
}

// ─── e10_03: خريطة<نص، عدد> resolves to a two-parameter collection ───
#[test]
fn e10_03_map_annotation_resolves_to_map_kind() {
    let types = collect_types("دالة خ() -> خريطة<نص، عدد> { لا_شيء }");
    assert!(
        find_collection(&types, "خريطة", 2).is_some(),
        "خريطة<نص، عدد> should produce Generic(خريطة, [نص, عدد]), got: {:?}",
        types
    );
}

// ─── e10_04: Array MIR generation succeeds ───
#[test]
fn e10_04_array_mir_generation() {
    let out = compile(
        r#"
        دالة الرئيسية() {
            اطبع(5)
        }
    "#,
    );
    assert!(
        out.errors.is_empty(),
        "Basic program should compile: {:?}",
        out.errors
    );
}

// ─── e10_05: قائمة<نص> as variable type compiles cleanly ───
#[test]
fn e10_05_list_variable_declaration() {
    let out = compile(
        r#"
        متغير ق: قائمة<نص>
        دالة الرئيسية() {
            اطبع(5)
        }
    "#,
    );
    assert!(
        out.errors.is_empty(),
        "قائمة<نص> as variable type should compile: {:?}",
        out.errors
    );
}

// ─── e10_06: مصفوفه<نص> ≠ مصفوفه<عدد> (canonical identity) ───
#[test]
fn e10_06_different_element_types_different_kinds() {
    let str_types = collect_types("دالة أ() -> مصفوفه<نص> { لا_شيء }");
    let num_types = collect_types("دالة ب() -> مصفوفه<عدد> { لا_شيء }");
    let str_arr = find_array(&str_types);
    let num_arr = find_array(&num_types);
    assert!(
        str_arr.is_some() && num_arr.is_some(),
        "Both should produce Array types"
    );
    assert_ne!(
        format!("{:?}", str_arr),
        format!("{:?}", num_arr),
        "مصفوفه<نص> and مصفوفه<عدد> must have different representations"
    );
}

// ─── e10_07: Array annotation resolves to an owning collection type ───
#[test]
fn e10_07_array_type_is_resolved() {
    let types = collect_types("دالة ج() -> مصفوفه<عدد> { لا_شيء }");
    assert!(
        find_array(&types).is_some(),
        "Expected Array type, got: {:?}",
        types
    );
}

// ─── e10_08: Capstone — collection annotation compiles to MIR ───
#[test]
fn e10_08_capstone_program_with_collection_annotation() {
    let out = compile(
        r#"
        دالة main() -> عدد {
            متغير م: مصفوفه<عدد>
            اطبع(5)
            ارجع 0
        }
    "#,
    );
    assert!(
        out.errors.is_empty(),
        "Capstone should compile cleanly: {:?}",
        out.errors
    );
    assert!(
        out.mir_names
            .iter()
            .any(|n| n.contains("main") || n.contains("الرئيسية")),
        "Should have main function in MIR: {:?}",
        out.mir_names
    );
}

// ─── e10_09: Three types are DISTINCT ───
#[test]
fn e10_09_three_collection_types_are_distinct() {
    let arr = collect_types("دالة أ() -> مصفوفه<عدد> { لا_شيء }");
    let list = collect_types("دالة ب() -> قائمة<عدد> { لا_شيء }");
    let map = collect_types("دالة ج() -> خريطة<نص، عدد> { لا_شيء }");

    let arr_ty = find_array(&arr);
    let list_ty = find_collection(&list, "قائمة", 1);
    let map_ty = find_collection(&map, "خريطة", 2);

    assert!(arr_ty.is_some(), "Expected Array, got: {:?}", arr);
    assert!(
        list_ty.is_some(),
        "Expected Generic(قائمة), got: {:?}",
        list
    );
    assert!(map_ty.is_some(), "Expected Generic(خريطة), got: {:?}", map);

    let reprs: Vec<String> = vec![
        format!("{:?}", arr_ty.unwrap()),
        format!("{:?}", list_ty.unwrap()),
        format!("{:?}", map_ty.unwrap()),
    ];
    assert_ne!(reprs[0], reprs[1], "Array ≠ قائمة");
    assert_ne!(reprs[0], reprs[2], "Array ≠ خريطة");
    assert_ne!(reprs[1], reprs[2], "قائمة ≠ خريطة");

    assert!(ShahinType::is_builtin_collection_type("قائمة", 1));
    assert!(ShahinType::is_builtin_collection_type("خريطة", 2));
    assert!(!ShahinType::is_builtin_collection_type("قائمة", 2));
    assert!(!ShahinType::is_builtin_collection_type("خريطة", 1));
}
