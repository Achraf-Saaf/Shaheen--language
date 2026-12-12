//! AO-COPY-AUTHORITY-ARENA-NATIVE-01 — the `نسخ_مباشر` opt-in must be honored by
//! the *arena-native* walk, not only by the legacy flush.
//!
//! `ADR-OWNERSHIP-COPY-AUTHORITY-01` (Option C, ACCEPTED 2026-10-30) rules:
//!
//! ```text
//! is_copy(T) = T is a primitive/builtin Copy type
//!              OR (T is a struct AND all fields are Copy AND T implements نسخ_مباشر)
//! ```
//!
//! and its acceptance criterion 1 requires both pipelines to compute the *same*
//! predicate. The method-less impl form (`تطبيق نسخ_مباشر لـ نوع { }`) is the normal
//! way to write the opt-in, and the arena's own `visit_impl_declaration` only
//! registered an impl when it had at least one method — so on `--arena` the marker
//! vanished and a marked all-Copy struct stayed Move. Measured before the fix
//! (`.temp/probe60/copy3*`): legacy `--stop-after mir` exit 0, `--arena` exit 1 with
//! `UseAfterMove { variable: "ا" }` for the same source.
//!
//! These cells pin all three halves of the ruling on both paths: opt-in copies,
//! no opt-in moves, and a marker cannot buy Copy for a struct that owns.

use shahin::intern::{InternPool, SpanTable, SymbolId};
use shahin::lexer::Lexer;
use shahin::ownership_pass::OwnershipPass;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use shahin::SemanticAnalyzer;
use std::collections::HashMap;

/// Arena-native pipeline: convert → `SemanticArena::analyze` → `OwnershipPass`.
/// This is the `--arena` production shape.
fn arena_errors(source: &str) -> Vec<String> {
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "test source must parse: {:?}",
        parser.errors()
    );
    let normalized = shahin::normalizer::normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = shahin::convert::convert_program(&normalized, &mut pool, &mut spans);

    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);

    let mut pass = OwnershipPass::new();
    pass.set_type_props(sema.type_prop_map.clone());
    let node_type_ids: HashMap<_, _> = sema
        .iter_node_type_ids()
        .map(|(n, tid)| (n, tid.0))
        .collect();
    pass.set_node_type_ids(node_type_ids);
    let mut symbol_strings: HashMap<SymbolId, String> = HashMap::new();
    for i in 0..sema.pool().len() {
        symbol_strings.insert(SymbolId(i), sema.pool().get(SymbolId(i)).to_string());
    }
    pass.run(&arena, root, symbol_strings);

    let mut errs: Vec<String> = sema.diagnostics.iter().map(|d| d.message.clone()).collect();
    errs.extend(pass.diagnostics().iter().map(|d| d.message.clone()));
    errs
}

/// Legacy pipeline: `SemanticAnalyzer::analyze` (the default CLI shape).
fn legacy_errors(source: &str) -> Vec<String> {
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "test source must parse: {:?}",
        parser.errors()
    );
    let mut analyzer =
        SemanticAnalyzer::with_stdlib(shahin::stdlib_loader::get_stdlib_header(None));
    analyzer.analyze(&program);
    analyzer.errors().iter().map(ToString::to_string).collect()
}

fn moved(errs: &[String]) -> bool {
    errs.iter()
        .any(|e| e.contains("UseAfterMove") || e.contains("منقول") || e.contains("تم نقله"))
}

/// Marked, all-Copy fields: assignment copies, the source stays usable.
fn marked_all_copy() -> String {
    "هيكل نسخي { قيمة: عدد, آخر: عدد }\n\
     تطبيق نسخ_مباشر لـ نسخي { }\n\
     دالة المعالجه() {\n\
     \x20   متغير أ = نسخي { قيمة: 10, آخر: 20 }\n\
     \x20   متغير ب = أ\n\
     \x20   اطبع_عدد(أ.قيمة)\n\
     \x20   اطبع_عدد(ب.قيمة)\n\
     }\n"
    .to_string()
}

/// Same fields, no marker: Option C says Move, and it must say so loudly.
fn unmarked_all_copy() -> String {
    marked_all_copy().replace("تطبيق نسخ_مباشر لـ نسخي { }\n", "")
}

/// A `نص` field owns a heap buffer, so the marker must not buy Copy.
fn marked_but_owning() -> String {
    "هيكل غير_مؤهل { اسم: نص }\n\
     تطبيق نسخ_مباشر لـ غير_مؤهل { }\n\
     دالة المعالجه() {\n\
     \x20   متغير أ = غير_مؤهل { اسم: \"س\" }\n\
     \x20   متغير ب = أ\n\
     \x20   اطبع_نص(أ.اسم)\n\
     }\n"
    .to_string()
}

#[test]
fn arena_native_honours_a_method_less_copy_marker() {
    let errs = arena_errors(&marked_all_copy());
    assert!(
        !moved(&errs),
        "a marked all-Copy struct must copy on the arena path too, got: {errs:?}"
    );
    assert!(errs.is_empty(), "unexpected arena errors: {errs:?}");
}

#[test]
fn legacy_and_arena_agree_on_the_copy_marker() {
    let legacy = legacy_errors(&marked_all_copy());
    let arena = arena_errors(&marked_all_copy());
    assert_eq!(
        moved(&legacy),
        moved(&arena),
        "ADR acceptance criterion 1: both paths must compute the same predicate.\n\
         legacy={legacy:?}\narena={arena:?}"
    );
    assert!(!moved(&legacy), "legacy must accept: {legacy:?}");
}

#[test]
fn arena_native_without_the_marker_stays_move() {
    let errs = arena_errors(&unmarked_all_copy());
    assert!(
        moved(&errs),
        "absence of `نسخ_مباشر` must mean Move on the arena path, got: {errs:?}"
    );
}

#[test]
fn arena_marker_cannot_buy_copy_for_an_owning_field() {
    let errs = arena_errors(&marked_but_owning());
    assert!(
        moved(&errs),
        "structural eligibility gates the marker: a `نص` field keeps the struct Move, got: {errs:?}"
    );
}
