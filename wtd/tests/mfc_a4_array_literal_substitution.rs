//! MFC-A4 gate: array-literal element TypeVar substitution before MIR.
//!
//! Finding (A4, causally proven on buildable pre-A3 vs post-A3 baselines):
//! `متغير م = [س]` inside a generic function body (`س: ت`) ICEs with E0.3.1
//! because the array-literal ELEMENT TypeVar survives into MIR: the local's
//! array type is interned with the unresolved TypeVar even though the instance
//! mapping (`ت→عدد`) is complete.
//!
//! Contract fix (scoped, NOT a general TypeVar substitution):
//!   1. substitute the instance mapping into the array-literal element type
//!      BEFORE `intern_array_type`;
//!   2. same element substitution when an Array type whose element is a TypeVar
//!      passes through `mir_type_id_of` (the local-binding seam).
//!
//! Expectations:
//!   - V3 (local binding) lowers with NO ICE and a concrete `Array<عدد>` local.
//!   - V1/V2/V4/V5 behaviors are unchanged (still lower cleanly).
//!   - V6 stays E20018 (A3 unresolved-generic barrier intact; no Unknown leak).

use shahin::arena_to_mir::ArenaToMir;
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::diagnostic::{error_codes, ErrorCode};
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::mir::MirFunction;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

struct Output {
    fns: Vec<MirFunction>,
    sem: SemanticArena,
    mir_names: Vec<String>,
    sema_codes: Vec<Option<ErrorCode>>,
    sema_messages: Vec<String>,
    iced: bool,
}

fn normalize_name(n: &str) -> String {
    n.chars()
        .map(|c| match c {
            'أ' | 'إ' | 'آ' => 'ا',
            'ة' => 'ه',
            'ى' => 'ي',
            other => other,
        })
        .collect()
}

/// Plain (non-specialized) MIR symbol the production lowerer emits for a
/// non-generic function. Contract: the lexer folds Arabic spellings (mirrored
/// here by `normalize_name`), then `arena_to_mir::lower_function` sanitizes the
/// symbol (AO-ARENA-FN-NAME-UNSANITIZED-01 / #18) so it equals every call-site
/// symbol and the Legacy lowerer's emission.
fn plain_symbol(raw: &str) -> String {
    shahin::name_sanitizer::NameSanitizer::sanitize(&normalize_name(raw))
}

fn count_specializations(names: &[String], fn_name: &str) -> usize {
    let prefix = format!("{}__", normalize_name(fn_name));
    names
        .iter()
        .filter(|n| normalize_name(n).starts_with(&prefix))
        .count()
}

fn compile(source: &str) -> Output {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "A4 programs must parse cleanly, got {:?}",
        parser.errors()
    );
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    let sema_codes: Vec<Option<ErrorCode>> = sema.diagnostics.iter().map(|d| d.code).collect();
    let sema_messages: Vec<String> = sema.diagnostics.iter().map(|d| d.message.clone()).collect();
    let mut a2m = ArenaToMir::new(&sema);
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        a2m.generate_mir(&arena, &sema, root)
    }));
    std::panic::set_hook(hook);
    let (fns, iced) = match r {
        Ok((fns, _errs)) => (fns, false),
        Err(_) => (Vec::new(), true),
    };
    let mir_names = fns.iter().filter_map(|f| f.name.clone()).collect();
    Output {
        fns,
        sem: sema,
        mir_names,
        sema_codes,
        sema_messages,
        iced,
    }
}

fn has_e20018(out: &Output) -> bool {
    out.sema_codes
        .iter()
        .any(|c| *c == Some(error_codes::SEM_GENERIC_INFERENCE))
}

/// E0.3.1 boundary assertion: no TypeVar survives into produced MIR.
fn assert_no_typevar_leaks(out: &Output) {
    let leaks = shahin::typevar_audit::scan_mir_typevars_detailed(&out.fns, &out.sem);
    assert!(
        leaks.is_empty(),
        "A4: TypeVar(s) survived into MIR: {:?}",
        leaks
            .iter()
            .map(|l| format!(
                "{} @ {} ids={:?}",
                l.function.as_deref().unwrap_or("<anon>"),
                l.location,
                l.typevar_ids
            ))
            .collect::<Vec<_>>()
    );
}

// ---------------------------------------------------------------------------
// V1/V2/V4/V5 regression controls (must remain green, unchanged behavior).
// ---------------------------------------------------------------------------

#[test]
fn a4_01_v1_boxed_list_return_still_lowers() {
    let out = compile(
        "دالة يكبّر<ت>(س: ت) -> قائمة { [س] }
         دالة main() -> عدد { متغير م = يكبّر(5); ارجع 0 }",
    );
    assert!(!out.iced, "V1 must not ICE");
    assert!(
        !has_e20018(&out),
        "V1 is fully resolved, no E20018: {:?}",
        out.sema_messages
    );
    assert_eq!(
        count_specializations(&out.mir_names, "يكبّر"),
        1,
        "{:?}",
        out.mir_names
    );
    assert!(out.mir_names.iter().all(|n| !n.contains("__unk")));
}

#[test]
fn a4_02_v2_boxed_array_annotation_return_still_lowers() {
    let out = compile(
        "دالة ضع<ت>(س: ت) -> مصفوفة<ت> { [س] }
         دالة main() -> عدد { متغير م = ضع(5); ارجع 0 }",
    );
    assert!(!out.iced, "V2 must not ICE");
    assert!(
        !has_e20018(&out),
        "V2 is fully resolved, no E20018: {:?}",
        out.sema_messages
    );
    assert_eq!(
        count_specializations(&out.mir_names, "ضع"),
        1,
        "{:?}",
        out.mir_names
    );
    assert!(out.mir_names.iter().all(|n| !n.contains("__unk")));
}

#[test]
fn a4_03_v4_non_generic_list_return_still_lowers() {
    let out = compile(
        "دالة ثابتة() -> قائمة { [1] }
         دالة main() -> عدد { متغير م = ثابتة(); ارجع 0 }",
    );
    assert!(!out.iced, "V4 must not ICE");
    assert!(!has_e20018(&out), "V4 no E20018: {:?}", out.sema_messages);
    assert!(
        out.mir_names.iter().any(|n| n == &plain_symbol("ثابتة")),
        "{:?}",
        out.mir_names
    );
}

#[test]
fn a4_04_v5_non_generic_array_int_return_still_lowers() {
    let out = compile(
        "دالة مصفوفة_عدد() -> مصفوفة<عدد> { [1] }
         دالة main() -> عدد { متغير م = مصفوفة_عدد(); ارجع 0 }",
    );
    assert!(!out.iced, "V5 must not ICE");
    assert!(!has_e20018(&out), "V5 no E20018: {:?}", out.sema_messages);
    assert!(
        out.mir_names
            .iter()
            .any(|n| n == &plain_symbol("مصفوفة_عدد")),
        "{:?}",
        out.mir_names
    );
}

// ---------------------------------------------------------------------------
// V6: A3 unresolved-generic barrier must remain intact (no Unknown back door).
// ---------------------------------------------------------------------------

#[test]
fn a4_05_v6_nested_growth_still_e20018() {
    let out = compile(
        "دالة يكبّر<ت>(س: ت) -> قائمة { [س] }
         دالة main() -> عدد { متغير م = يكبّر(يكبّر(5)); ارجع 0 }",
    );
    assert!(!out.iced, "V6 must not ICE");
    assert!(
        has_e20018(&out),
        "V6 must stay E20018: {:?}",
        out.sema_messages
    );
    assert!(out.mir_names.iter().all(|n| !n.contains("__unk")));
}

// ---------------------------------------------------------------------------
// V3: THE proven gap — array literal with a bound TypeVar element in a local
// binding must lower with a CONCRETE array type and no E0.3.1 ICE.
// ---------------------------------------------------------------------------

#[test]
fn a4_06_v3_local_binding_array_of_typevar_no_ice() {
    let out = compile(
        "دالة ادمج<ت>(س: ت) { متغير م = [س] }
         دالة main() -> عدد { ادمج(5); ارجع 0 }",
    );
    assert!(
        !out.iced,
        "A4 V3: the array-literal ICE must be gone (E0.3.1)"
    );
    assert!(
        !has_e20018(&out),
        "V3 is fully resolved, no E20018: {:?}",
        out.sema_messages
    );
    assert_eq!(
        count_specializations(&out.mir_names, "ادمج"),
        1,
        "{:?}",
        out.mir_names
    );
    assert!(out.mir_names.iter().all(|n| !n.contains("__unk")));
    assert_no_typevar_leaks(&out);
}

#[test]
fn a4_07_v3_specialized_and_return_type_concrete() {
    let out = compile(
        "دالة ادمج<ت>(س: ت) -> مصفوفة<ت> { متغير م = [س]; ارجع م }
         دالة main() -> عدد { ادمج(5); ارجع 0 }",
    );
    assert!(!out.iced, "A4 V3+return must not ICE");
    assert!(
        !has_e20018(&out),
        "V3+return fully resolved: {:?}",
        out.sema_messages
    );
    assert_eq!(
        count_specializations(&out.mir_names, "ادمج"),
        1,
        "{:?}",
        out.mir_names
    );
    assert_no_typevar_leaks(&out);
}

// ---------------------------------------------------------------------------
// Extended V3 shapes (adversarial, within the array-literal element seam).
// ---------------------------------------------------------------------------

#[test]
fn a4_08_v3_nested_array_literal_no_ice() {
    let out = compile(
        "دالة يكي<ت>(س: ت) { متغير م = [[س]] }
         دالة main() -> عدد { يكي(5); ارجع 0 }",
    );
    assert!(!out.iced, "nested array literal must not ICE");
    assert!(
        !has_e20018(&out),
        "nested array is fully resolved: {:?}",
        out.sema_messages
    );
    assert_eq!(
        count_specializations(&out.mir_names, "يكي"),
        1,
        "{:?}",
        out.mir_names
    );
    assert_no_typevar_leaks(&out);
}

#[test]
fn a4_09_v3_array_literal_in_branch_no_ice() {
    let out = compile(
        "دالة دف<ت>(س: ت) { اذا (صحيح) { متغير م = [س] } }
         دالة main() -> عدد { دف(5); ارجع 0 }",
    );
    assert!(!out.iced, "array literal inside a branch must not ICE");
    assert_eq!(
        count_specializations(&out.mir_names, "دف"),
        1,
        "{:?}",
        out.mir_names
    );
}

#[test]
fn a4_10_two_type_params_one_in_element_no_ice() {
    let out = compile(
        "دالة اثنين<ت، ع>(س: ت, ص: ع) { متغير م = [س] }
         دالة main() -> عدد { اثنين(5, 7); ارجع 0 }",
    );
    assert!(!out.iced, "two-param (one in element) must not ICE");
    assert_eq!(
        count_specializations(&out.mir_names, "اثنين"),
        1,
        "{:?}",
        out.mir_names
    );
}
