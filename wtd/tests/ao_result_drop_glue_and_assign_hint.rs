// ═══════════════════════════════════════════════════════════════════════
// AO-RESULT-DROP-NO-GLUE-01 + AO-LEGACY/ARENA-OPTION-INSTANCE-UNRESOLVED-01
// (assignment host) — measured 2026-11-09
//
// Defect 1 (drop glue). `mir_to_ir` carries two special cases for the builtin
// `نتيجه/نتيجة/result` aggregate: the recursive field-drop walk and the entry
// null-initialisation walk. Both matched the type name with
//
//     let norm = normalize_arabic_name(gname).to_lowercase();
//     if norm == "نتيجه" || norm == "result" { ... }
//
// `normalize_arabic_name` folds the final haa (U+0647) to taa-marbuta
// (U+0629), so the normalized string is "نتيجة" and the literal "نتيجه" can
// never match. The two special cases were dead: a Result payload was never
// freed at scope exit, and the entry prologue nulled the wrong slot through
// the generic blanket. Measured on `.temp/iflet78/rdrop.sha`
// (`نتيجه<عدد، نص>` = فشل): the pre-fix module contained 0 `call @shahin_free`
// for the payload; post-fix it contains exactly one, at the `err` slot
// `[0, 1]`, and the prologue nulls that same slot.
//
// Defect 2 (assignment host, both routes). `ر = فشل("خطأ")` has no annotation
// on the constructor node; the destination binding names the type instead.
// Without a hint the instance stayed unresolved and both routes failed closed
// with OPTION-INSTANCE-UNRESOLVED. The repair publishes the destination's
// declared type for the duration of the right-hand side
// (`assign_type_hint` in `ast_to_mir.rs` and `arena_to_mir.rs`).
//
// These cells pin the observable consequence, not the helper's spelling:
//   * every owned payload slot of a Result is freed where the value dies,
//   * a Copy payload slot is not treated as a heap handle,
//   * a Result nested in a struct is freed through the recursive walk,
//   * an assignment destination resolves نجاح/فشل on both routes.
// ═══════════════════════════════════════════════════════════════════════

use std::collections::HashMap;

use shahin::arena_to_mir::ArenaToMir;
use shahin::ast_to_mir::generate_mir_from_program;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::mir::{Constant, Instruction, MirFunction, Operand, Rvalue};
use shahin::mir_to_ir::generate_ir_from_mir;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic::{SemanticAnalyzer, ShahinType};
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::stdlib_loader;

// ---------------------------------------------------------------------------
// Legacy (default) route: AST → semantic → MIR → IR
// ---------------------------------------------------------------------------

struct LegacyOutput {
    functions: Vec<MirFunction>,
    sema: SemanticArena,
    ir: String,
}

fn lower_legacy(source: &str) -> LegacyOutput {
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
    let instantiated = analyzer.get_instantiated_struct_types_snapshot();
    let (functions, collector) = generate_mir_from_program(
        &programs[..],
        &structs_view,
        &enums_view,
        &analyzer.get_required_instantiations_snapshot(),
        &instantiated,
        &mut sema,
    );
    let mir_errors: Vec<String> = collector
        .diagnostics()
        .iter()
        .map(|d| d.message.clone())
        .collect();
    assert!(mir_errors.is_empty(), "MIR errors: {:?}", mir_errors);

    let empty_return_types: HashMap<String, ShahinType> = HashMap::new();
    let ir = generate_ir_from_mir(
        &functions,
        "ao_result_drop_glue",
        &mut sema,
        &instantiated,
        &empty_return_types,
    )
    .expect("legacy MIR must generate LLVM IR");

    LegacyOutput {
        functions,
        sema,
        ir,
    }
}

/// The `shahin_main` body rendered as IR text.
fn main_body(ir: &str) -> String {
    let start = ir
        .find("define i64 @shahin_main()")
        .unwrap_or_else(|| panic!("shahin_main not found in IR:\n{ir}"));
    let rest = &ir[start..];
    let end = rest.find("\n}").map(|i| i + 2).unwrap_or(rest.len());
    rest[..end].to_string()
}

fn count_free_calls(body: &str) -> usize {
    body.matches("call void @shahin_free(").count()
}

// ---------------------------------------------------------------------------
// Arena route: AST → normalized arena → MIR
// ---------------------------------------------------------------------------

fn lower_arena_mir(source: &str) -> (Vec<MirFunction>, Vec<String>) {
    let src = source.to_owned();
    shahin::with_compiler_stack(move || {
        let lexer = Lexer::new(&src);
        let mut session = shahin::compiler_session::CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let program = parser.parse_program();
        assert!(
            parser.errors().is_empty(),
            "parse errors: {:?}",
            parser.errors()
        );
        let normalized = normalize_program(&program);

        let mut pool = InternPool::new();
        let mut spans = SpanTable::new();
        let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);

        let mut sema = SemanticArena::new();
        sema.set_pool(pool);
        sema.analyze(&arena, root);

        let mut a2m = ArenaToMir::new(&sema);
        a2m.generate_mir(&arena, &sema, root)
    })
}

/// Every `StructConstruct` in the module as (struct_type, fields).
fn struct_constructs(functions: &[MirFunction]) -> Vec<(String, Vec<(String, Operand)>)> {
    let mut out = Vec::new();
    for function in functions {
        for block in &function.blocks {
            for instruction in &block.instructions {
                if let Instruction::Assign(
                    _,
                    Rvalue::StructConstruct {
                        struct_type,
                        fields,
                        ..
                    },
                ) = instruction
                {
                    out.push((struct_type.clone(), fields.clone()));
                }
            }
        }
    }
    out
}

fn assert_is_failure_result_ctor(functions: &[MirFunction], route: &str) {
    let ctors = struct_constructs(functions);
    let ctor = ctors
        .iter()
        .filter(|(name, _)| name.contains("نتيجه"))
        .find(|(_, fields)| {
            fields.iter().any(|(name, op)| {
                name == "data1"
                    && matches!(op, Operand::Constant(_, Constant::String(s)) if s == "خطأ")
            })
        })
        .unwrap_or_else(|| {
            panic!(
                "{route}: the فشل(\"خطأ\") StructConstruct was not lowered; got {:?}",
                ctors
                    .iter()
                    .map(|(n, f)| (n.clone(), format!("{f:?}")))
                    .collect::<Vec<_>>()
            )
        });
    let fields = &ctor.1;
    let tag = fields
        .iter()
        .find(|(name, _)| name == "tag")
        .map(|(_, op)| op)
        .expect("Result constructor must carry a tag field");
    assert!(
        matches!(tag, Operand::Constant(_, Constant::Int(1))),
        "{route}: فشل must store tag = 1, got {tag:?}"
    );
    let err = fields
        .iter()
        .find(|(name, _)| name == "data1")
        .map(|(_, op)| op)
        .expect("Result constructor must carry an err payload field");
    assert!(
        matches!(err, Operand::Constant(_, Constant::String(s)) if s == "خطأ"),
        "{route}: فشل(\"خطأ\") must place the text in data1, got {err:?}"
    );
}

// ---------------------------------------------------------------------------
// 1 — drop glue: both owned payload slots are freed
// ---------------------------------------------------------------------------

const BOTH_OWNED: &str = r#"
دالة main() -> عدد {
    متغير ر: نتيجه<نص، نص> = فشل("خطأ");
    اطبع("تم");
    ارجع 0;
}
"#;

#[test]
fn result_with_two_owned_payloads_frees_both_slots() {
    let out = lower_legacy(BOTH_OWNED);
    let body = main_body(&out.ir);
    assert_eq!(
        count_free_calls(&body),
        2,
        "نتيجه<نص، نص> owns two heap payload slots (ok at [0,0], err at [0,1]); \
         both must be released when the value dies. Body was:\n{body}"
    );
    assert!(
        body.matches("store i8* null").count() >= 2,
        "the entry prologue must null-initialise both owned payload slots; body was:\n{body}"
    );
}

// ---------------------------------------------------------------------------
// 2 — drop glue: a Copy payload slot is not a heap handle
// ---------------------------------------------------------------------------

const NUMBER_OK: &str = r#"
دالة main() -> عدد {
    متغير ر: نتيجه<عدد، نص> = فشل("خطأ");
    اطبع("تم");
    ارجع 0;
}
"#;

#[test]
fn result_with_number_ok_payload_frees_only_the_text_slot() {
    let out = lower_legacy(NUMBER_OK);
    let body = main_body(&out.ir);
    assert_eq!(
        count_free_calls(&body),
        1,
        "نتيجه<عدد، نص> owns only the err slot; freeing the number slot would be a \
         type-confused free. Body was:\n{body}"
    );
}

// ---------------------------------------------------------------------------
// 3 — drop glue: no payload, no free (the control keeps the walk scoped)
// ---------------------------------------------------------------------------

const NO_OWNED_VALUE: &str = r#"
دالة main() -> عدد {
    متغير ن: عدد = 1;
    اطبع("تم");
    ارجع 0;
}
"#;

#[test]
fn plain_number_local_emits_no_free() {
    let out = lower_legacy(NO_OWNED_VALUE);
    let body = main_body(&out.ir);
    assert_eq!(
        count_free_calls(&body),
        0,
        "a number local owns no heap value; the drop walk must stay silent. Body was:\n{body}"
    );
}

// ---------------------------------------------------------------------------
// 4 — drop glue: a Result nested in a struct is freed through recursion
// ---------------------------------------------------------------------------

const NESTED_RESULT: &str = r#"
هيكل حاملة {
    النتيجة: نتيجه<نص، نص>,
}

دالة main() -> عدد {
    متغير ح = حاملة { النتيجة: فشل("خطأ") };
    اطبع("تم");
    ارجع 0;
}
"#;

#[test]
fn result_nested_in_a_struct_is_freed_recursively() {
    let out = lower_legacy(NESTED_RESULT);
    let body = main_body(&out.ir);
    assert_eq!(
        count_free_calls(&body),
        2,
        "the struct field walk must descend into the Result and release both owned \
         payload slots. Body was:\n{body}"
    );
}

// ---------------------------------------------------------------------------
// 5 — assignment host resolves نجاح / فشل on both routes
// ---------------------------------------------------------------------------

const ASSIGNED_FAILURE: &str = r#"
دالة main() -> عدد {
    متغير ر: نتيجه<نص، نص> = نجاح("أ");
    ر = فشل("خطأ");
    ارجع 0;
}
"#;

#[test]
fn legacy_assignment_destination_resolves_the_result_instance() {
    let out = lower_legacy(ASSIGNED_FAILURE);
    assert_is_failure_result_ctor(&out.functions, "legacy");
    // The sema registry must agree with the MIR type: the destination binding is
    // the annotation the lowering leaned on, not an inferred placeholder.
    let result_ty = out
        .functions
        .iter()
        .flat_map(|f| f.locals.iter())
        .filter_map(|local| out.sema.type_id_to_shahin_type_opt(local.ty))
        .find(|ty| {
            matches!(ty, ShahinType::Generic(name, p)
                if name.replace('\u{0647}', "\u{0629}") == "نتيجة" && p.len() == 2)
        })
        .expect("the annotated local must carry the Result instance type");
    match &result_ty {
        ShahinType::Generic(_, params) => assert_eq!(
            params,
            &vec![ShahinType::Str, ShahinType::Str],
            "the annotated local must keep its declared Result<text,text> type"
        ),
        other => panic!("expected a Generic Result instance, got {other:?}"),
    }
}

#[test]
fn arena_assignment_destination_resolves_the_result_instance() {
    let (functions, mir_errors) = lower_arena_mir(ASSIGNED_FAILURE);
    assert!(
        mir_errors.is_empty(),
        "arena assignment host must lower without diagnostics, got {mir_errors:?}"
    );
    assert_is_failure_result_ctor(&functions, "arena");
}

#[test]
fn arena_struct_field_host_resolves_the_result_instance() {
    let (functions, mir_errors) = lower_arena_mir(NESTED_RESULT);
    assert!(
        mir_errors.is_empty(),
        "arena struct-field host must lower without diagnostics, got {mir_errors:?}"
    );
    assert_is_failure_result_ctor(&functions, "arena struct field");
}
