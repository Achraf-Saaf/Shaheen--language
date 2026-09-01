//! E17-Step-04 — Call-site operator-acceptance gate probe (observable surface).
//!
//! Proves that a fully-untyped concrete specialization is blocked (pre-A1) when the
//! template body's binary operator rejects its concrete operand pair — e.g.
//! `جمع(10، "نص")` with body `س + ص` must raise an Arabic diagnostic AND produce NO
//! `جمع__ad_ns` instance — while the operator-accepting `ad_ad` / `ns_ns`
//! specializations remain, and the plain (unmangled) `جمع` emission still coexists.
//!
//! Bonus gate: `اضرب("أ"، "ب")` with body `س * ص` falsifies `*`-requires-numeric, so
//! the (Str,Str) pair is rejected by the shared authority though the pair itself is
//! internally consistent.
//!
//! Rejected-by-contract surfaces are NOT used: no `instantiation_cache_keys()`, no
//! `#[cfg(debug_assertions)]` stats, no new caches.

use shahin::arena_to_mir::ArenaToMir;
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::mir::MirFunction;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::{ArenaTypeKind, SemanticArena, TypeId};
use shahin::source_manager::FileId;

struct Compiled {
    fns: Vec<MirFunction>,
    sema: SemanticArena,
    errors: Vec<String>,
}

fn compile(source: &str) -> Compiled {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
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
    let mut a2m = ArenaToMir::new(&sema);
    let (fns, errors) = a2m.generate_mir(&arena, &sema, root);
    Compiled { fns, sema, errors }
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

fn find_fn<'a>(c: &'a Compiled, name: &str) -> Option<&'a MirFunction> {
    c.fns.iter().find(|f| match &f.name {
        Some(n) => normalize_name(n) == normalize_name(name),
        None => false,
    })
}

fn param_type_ids(c: &Compiled, f: &MirFunction) -> Vec<TypeId> {
    f.locals.iter().take(f.param_count).map(|l| l.ty).collect()
}

fn primitive(c: &Compiled, kind: ArenaTypeKind) -> TypeId {
    c.sema.find_type_id_by_kind(&kind).expect("primitive registered")
}

/// Gate 1 (E17_04 headline): `جمع(10، "نص")` — mixed primitives in a fully-untyped
/// inference must be blocked pre-A1 with an Arabic diagnostic and NO `جمع__ad_ns`.
#[test]
fn e17_04_mixed_number_str_is_blocked_with_diagnostic() {
    let out = compile(
        r#"
        دالة جمع(س، ص) { ارجع س + ص }
        دالة main() { متغير ن = جمع(10، "نص") }
    "#,
    );

    // An Arabic conflict diagnostic MUST be present.
    assert!(
        out.errors.iter().any(|e| e.contains("تضارب")),
        "expected an Arabic type-conflict diagnostic, got: {:?}",
        out.errors
    );

    // NO mixed `ad_ns` instance may be admitted to A1.
    assert!(
        find_fn(&out, "جمع__ad_ns").is_none(),
        "mixed Number/Str must NOT yield a `جمع__ad_ns` instance: {:?}",
        out.fns.iter().filter_map(|f| f.name.clone()).collect::<Vec<_>>()
    );

    // The plain (unmangled) `جمع` emission must still coexist.
    assert!(
        find_fn(&out, "جمع").is_some(),
        "plain `جمع` must coexist even when a specialization is blocked"
    );
}

/// Gate 2: `جمع(10، 20)` — the operator-accepting Number pair must STILL specialize.
#[test]
fn e17_04_number_number_still_specializes() {
    let out = compile(
        r#"
        دالة جمع(س، ص) { ارجع س + ص }
        دالة main() { متغير ن = جمع(10، 20) }
    "#,
    );
    assert!(out.errors.is_empty(), "errors: {:?}", out.errors);
    let spec = find_fn(&out, "جمع__ad_ad")
        .expect("جمع(10،20) must still yield `جمع__ad_ad`");
    let num = primitive(&out, ArenaTypeKind::Number);
    assert_eq!(param_type_ids(&out, spec), vec![num, num]);
}

/// Gate 3: `جمع("أ"، "ب")` — the operator-accepting Str pair must STILL specialize.
#[test]
fn e17_04_str_str_still_specializes() {
    let out = compile(
        r#"
        دالة جمع(س، ص) { ارجع س + ص }
        دالة main() { متغير ن = جمع("أ"، "ب") }
    "#,
    );
    assert!(out.errors.is_empty(), "errors: {:?}", out.errors);
    let spec = find_fn(&out, "جمع__ns_ns")
        .expect("جمع(\"أ\",\"ب\") must still yield `جمع__ns_ns`");
    let str_t = primitive(&out, ArenaTypeKind::Str);
    assert_eq!(param_type_ids(&out, spec), vec![str_t, str_t]);
}

/// Gate 4 (consistency-vs-operator differentiation): `اضرب("أ"، "ب")` with body
/// `س * ص` — `*` requires numeric, so the internally-consistent (Str,Str) pair is
/// REJECTED by the shared authority even though it is not mixed.
#[test]
fn e17_04_numeric_op_rejects_str_pair() {
    let out = compile(
        r#"
        دالة اضرب(س، ص) { ارجع س * ص }
        دالة main() { متغير ن = اضرب("أ"، "ب") }
    "#,
    );
    assert!(
        out.errors.iter().any(|e| e.contains("تضارب")),
        "expected an Arabic type-conflict diagnostic for `*` on Str, got: {:?}",
        out.errors
    );
    assert!(
        find_fn(&out, "اضرب__ns_ns").is_none(),
        "Str-Str `*` must NOT yield a `اضرب__ns_ns` instance"
    );
}

/// --- Hidden-scope safety gates (E17_04 review) -------------------------
/// The recursive body-walker must NOT reject a program that is semantically VALID in
/// any case outside the headline mixed-type contract. Each gate below uses Number
/// operands (so the program is valid), then asserts: (a) NO Arabic conflict diagnostic
/// is raised (no false positive), and (b) the specialization still proceeds through A1
/// (the mangled instance is present). Covers param+literal (both operand orders),
/// the numeric operators, a parenthesized return, and an `if`/else branch.

#[test]
fn e17_04_safety_param_plus_literal() {
    let out = compile(
        r#"
        دالة زائد_واحد(س، ص) { ارجع س + 1 }
        دالة main() { متغير ن = زائد_واحد(10، 20) }
    "#,
    );
    assert!(
        out.errors.is_empty(),
        "walker must not reject valid `س + 1`: {:?}",
        out.errors
    );
    assert!(
        find_fn(&out, "زائد_واحد__ad_ad").is_some(),
        "زائد_واحد(10،20) must still specialize"
    );
}

#[test]
fn e17_04_safety_literal_plus_param() {
    let out = compile(
        r#"
        دالة واحد_زائد(س، ص) { ارجع 1 + س }
        دالة main() { متغير ن = واحد_زائد(10، 20) }
    "#,
    );
    assert!(
        out.errors.is_empty(),
        "walker must not reject valid `1 + س`: {:?}",
        out.errors
    );
    assert!(
        find_fn(&out, "واحد_زائد__ad_ad").is_some(),
        "واحد_زائد(10،20) must still specialize"
    );
}

#[test]
fn e17_04_safety_numeric_operators() {
    let out = compile(
        r#"
        دالة ناقص(س، ص) { ارجع س - ص }
        دالة ضرب(س، ص) { ارجع س * ص }
        دالة main() { متغير أ = ناقص(10، 20) ; متغير ب = ضرب(10، 20) }
    "#,
    );
    assert!(
        out.errors.is_empty(),
        "walker must not reject valid numeric operators: {:?}",
        out.errors
    );
    assert!(
        find_fn(&out, "ناقص__ad_ad").is_some(),
        "ناقص(10،20) must still specialize"
    );
    assert!(
        find_fn(&out, "ضرب__ad_ad").is_some(),
        "ضرب(10،20) must still specialize"
    );
}

#[test]
fn e17_04_safety_parenthesized_return() {
    let out = compile(
        r#"
        دالة مجمعة(س، ص) { ارجع (س + ص) }
        دالة main() { متغير ن = مجمعة(10، 20) }
    "#,
    );
    assert!(
        out.errors.is_empty(),
        "walker must not reject valid `return (س + ص)`: {:?}",
        out.errors
    );
    assert!(
        find_fn(&out, "مجمعة__ad_ad").is_some(),
        "مجمعة(10،20) must still specialize"
    );
}

#[test]
fn e17_04_safety_if_branch() {
    let out = compile(
        r#"
        دالة شرطية(س، ص) { اذا س > 0 { ارجع س + ص } والا { ارجع ص - س } }
        دالة main() { متغير ن = شرطية(10، 20) }
    "#,
    );
    assert!(
        out.errors.is_empty(),
        "walker must not reject a valid if/else branch: {:?}",
        out.errors
    );
    assert!(
        find_fn(&out, "شرطية__ad_ad").is_some(),
        "شرطية(10،20) must still specialize"
    );
}
