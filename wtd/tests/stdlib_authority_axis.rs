//! AO-STDLIB-EXTERN-AUTHORITY-01 — the safe half of the stdlib call surface.
//!
//! Measured before this change (`.temp/probe57/`): of the 128 `خارجي`
//! declarations in the nine auto-loaded stdlib files, 17 were already
//! registered builtins, 27 had BOTH a lowering mapping
//! (`ast_to_mir::builtin_runtime_name`) and a real definition in
//! `src/qamar/runtime.c`, and 84 had no lowering at all. Every one of the 27
//! was still unusable: the legacy pipeline rejected the call with E30010
//! ("ownership signature missing") and the arena reported `متغير غير معرّف`,
//! even though the runtime could execute it.
//!
//! This file pins the registered subset (26 names; the release entry points
//! and the dictionary API are deliberately excluded, see
//! `release_entry_points_remain_fail_closed`). Each cell mirrors the
//! production wiring: `SemanticArena` → `OwnershipPass` with the arena's
//! signature table.

use std::collections::HashMap;

use shahin::builtin_registry;
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable, SymbolId};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::ownership_pass::OwnershipPass;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

struct Run {
    ownership_errors: Vec<String>,
    arena_errors: Vec<String>,
    missing_signature: Vec<String>,
    valid: bool,
}

fn run(src: &str) -> Run {
    let lexer = Lexer::new(src);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);

    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);

    let missing_signature: Vec<String> = sema
        .diagnostics
        .iter()
        .filter(|d| d.code == Some(shahin::diagnostic::error_codes::OWN_MISSING_SIGNATURE))
        .map(|d| d.message.clone())
        .collect();

    let mut ownership = OwnershipPass::new();
    ownership.set_type_props(sema.type_prop_map.clone());
    let node_type_ids: HashMap<_, _> = sema
        .iter_node_type_ids()
        .map(|(n, tid)| (n, tid.0))
        .collect();
    ownership.set_node_type_ids(node_type_ids);
    ownership.set_ownership_signatures(sema.ownership_signatures.clone());

    let mut symbol_strings: HashMap<SymbolId, String> = HashMap::new();
    for i in 0..sema.pool().len() {
        let sym = SymbolId(i);
        symbol_strings.insert(sym, sema.pool().get(sym).to_string());
    }
    ownership.run(&arena, root, symbol_strings);

    Run {
        ownership_errors: ownership
            .diagnostics()
            .iter()
            .map(|d| d.message.clone())
            .collect(),
        arena_errors: sema
            .diagnostics
            .iter()
            .filter(|d| d.code != Some(shahin::diagnostic::error_codes::OWN_MISSING_SIGNATURE))
            .map(|d| d.message.clone())
            .collect(),
        missing_signature,
        valid: sema.valid,
    }
}

/// Every name this change authorizes, with the runtime symbol the lowering
/// produces. The pairing is the evidence: a name is only safe to register when
/// the front end, the lowering map and the C runtime agree.
const AUTHORIZED: &[(&str, &str)] = &[
    ("نص_ابحث", "shahin_string_find"),
    ("استبدال_نص", "shahin_string_replace"),
    ("نص_الي_عشري", "shahin_string_to_double"),
    ("نص_فارغ", "shahin_string_empty"),
    ("نص_نسخ", "shahin_str_copy"),
    ("نص_كرر", "shahin_str_repeat"),
    ("نص_تقسيم", "shahin_str_split"),
    ("رياضيات_جيب", "shahin_math_sin"),
    ("رياضيات_تجيب", "shahin_math_cos"),
    ("رياضيات_جيب_تمام", "shahin_math_cos"),
    ("رياضيات_تجيب_تمام", "shahin_math_acos"),
    ("رياضيات_ظل", "shahin_math_tan"),
    ("رياضيات_جذر", "shahin_math_sqrt"),
    ("رياضيات_مطلق", "shahin_math_abs"),
    ("رياضيات_اس", "shahin_math_pow"),
    ("رياضيات_ادني", "shahin_math_floor"),
    ("رياضيات_اقصي", "shahin_math_ceil"),
    ("رياضيات_تقريب", "shahin_math_round"),
    ("وقت_الحالي", "shahin_get_time"),
    ("وقت_حالي_ملي", "shahin_get_time_ms"),
    ("وقت_نوم", "shahin_time_sleep"),
    ("عشوائي_بذره", "shahin_random_seed"),
    ("عشوائي_عشري", "shahin_random_float"),
    ("عشوائي_صحيح", "shahin_random_int"),
    ("مصفوفة_أزل", "shahin_array_remove_at"),
    ("مصفوفة_أدرج", "shahin_array_insert_at"),
];

#[test]
fn authorized_stdlib_functions_have_a_signature_a_mapping_and_a_return_type() {
    for (name, symbol) in AUTHORIZED {
        assert!(
            builtin_registry::is_builtin(name),
            "'{}' must be registered as a builtin",
            name
        );
        assert_eq!(
            shahin::ast_to_mir::builtin_runtime_name(name),
            Some(*symbol),
            "'{}' must lower to {}",
            name,
            symbol
        );
        assert_ne!(
            builtin_registry::builtin_return_type_name(name),
            "unknown",
            "'{}' must declare its return type",
            name
        );
    }
}

#[test]
fn folded_spellings_resolve_too() {
    // The lexer folds hamza/taa-marbuta/alf-maqsura inside identifiers, so the
    // spelling a user types must be the spelling the table carries.
    for name in [
        "رياضيات_أس",
        "رياضيات_أدنى",
        "رياضيات_أقصى",
        "نص_إلى_عشري",
        "عشوائي_بذرة",
        "مصفوفة_أزل",
        "مصفوفة_أدرج",
    ] {
        assert!(
            builtin_registry::is_builtin(name),
            "canonical spelling '{}' must also resolve",
            name
        );
    }
}

#[test]
fn math_time_and_random_calls_pass_the_arena_axis() {
    let src = r#"
دالة رئيسية() -> عدد {
    متغير س = رياضيات_جيب(0.0)
    متغير ص = رياضيات_تجيب(0.0)
    متغير ط = رياضيات_ظل(0.0)
    متغير ج = رياضيات_جذر(4.0)
    متغير م = رياضيات_مطلق(-1.0)
    متغير أ = رياضيات_أس(2.0, 3.0)
    متغير د = رياضيات_أدنى(1.5)
    متغير ق = رياضيات_أقصى(1.5)
    متغير ت = رياضيات_تقريب(1.5)
    متغير و = وقت_الحالي()
    متغير ب = وقت_حالي_ملي()
    وقت_نوم(1)
    عشوائي_بذرة(7)
    متغير ع = عشوائي_عشري()
    متغير ن = عشوائي_صحيح(1, 10)
    رجع ن
}
"#;
    let out = run(src);
    assert!(
        out.valid,
        "arena must accept the program: {:?}",
        out.arena_errors
    );
    assert!(
        out.arena_errors.is_empty(),
        "arena errors: {:?}",
        out.arena_errors
    );
    assert!(
        out.missing_signature.is_empty(),
        "E30010: {:?}",
        out.missing_signature
    );
    assert!(
        out.ownership_errors.is_empty(),
        "ownership: {:?}",
        out.ownership_errors
    );
}

#[test]
fn string_readers_and_transforms_do_not_move_their_argument() {
    // Each callee only reads `ن`; none of them may retire the caller's string.
    let src = r#"
دالة رئيسية() -> عدد {
    متغير ن: نص
    ن = "مرحبا"
    متغير موضع = نص_ابحث(ن, "ح")
    متغير بديل = استبدال_نص(ن, "م", "س")
    متغير رقم = نص_إلى_عشري(ن)
    متغير فارغ = نص_فارغ(ن)
    متغير نسخة = نص_نسخ(ن)
    متغير مكرر = نص_كرر(ن, 2)
    متغير مقسم = نص_تقسيم(ن, ",")
    رجع موضع
}
"#;
    let out = run(src);
    assert!(
        out.valid,
        "arena must accept the program: {:?}",
        out.arena_errors
    );
    assert!(
        out.arena_errors.is_empty(),
        "arena errors: {:?}",
        out.arena_errors
    );
    assert!(
        out.missing_signature.is_empty(),
        "E30010: {:?}",
        out.missing_signature
    );
    assert!(
        out.ownership_errors.is_empty(),
        "a read-only stdlib call must not move its argument: {:?}",
        out.ownership_errors
    );
}

#[test]
fn string_release_stays_fail_closed_and_array_release_is_authorized() {
    // `نص_حرر` lowers to `shahin_free` with no front-end release model, so it
    // stays unregistered and fails closed (E30010 / undefined). Registering it
    // as an ordinary Copy call would turn a "not authorized" error into a
    // silent use-after-free if the MIR release axis ever stopped recognising
    // the symbol.
    assert!(!builtin_registry::is_builtin("نص_حرر"));
    // B17 (#68, D41): `مصفوفة_حرر` now HAS that model — a `Move` signature, a
    // retired whole place and a gate that judges every later use — so it is
    // registered on purpose. Restated per PREREGISTRATION_B17_PIN_ADDENDUM.
    assert!(builtin_registry::is_builtin("مصفوفة_حرر"));
}

#[test]
fn declarations_without_a_runtime_stay_unregistered() {
    // This declaration has no public lowering mapping and must not be
    // advertised as callable.
    for name in ["تخصير_عنوان"] {
        assert!(
            !builtin_registry::is_builtin(name),
            "'{}' has no lowering; registering it would promise an operation the backend cannot deliver",
            name
        );
        assert!(shahin::ast_to_mir::builtin_runtime_name(name).is_none());
    }
}
