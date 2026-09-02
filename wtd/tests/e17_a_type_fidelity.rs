//! E17-A — Annotation Concrete-Type Fidelity canary gates (Contract scope:
//! type_name_to_kind alias repair ONLY). Every gate asserts the CONCRETE MIR
//! param_type_ids, never the mangled name: Int64 and Number share the mangle
//! encoding `ad`, so a name assertion cannot distinguish them.
//!
//! Pre-fix state (HEAD): `Int64`/`i64`/`عدد64` collapse to Number and
//! `Float64`/`f64` collapse to Float in `type_name_to_kind`
//! (semantic_arena.rs); these ACCEPT gates are RED. Post-fix they are GREEN.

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
        "canary programs must parse cleanly, got {:?}",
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

fn param_type_ids(c: &Compiled, f: &MirFunction) -> Vec<TypeId> {
    f.locals.iter().take(f.param_count).map(|l| l.ty).collect()
}

fn primitive(c: &Compiled, kind: ArenaTypeKind) -> TypeId {
    c.sema.find_type_id_by_kind(&kind).expect("primitive registered")
}

fn list_names(out: &Compiled) -> Vec<String> {
    out.fns.iter().filter_map(|f| f.name.clone()).collect()
}

/// A source pattern whose two call-args are typed by annotation `alias`.
/// Returns the compiled output for the + template `f`.
fn compile_typed_pair(fn_name: &str, alias: &str) -> Compiled {
    compile(&format!(
        "دالة {f}(س، ص) {{ ارجع س + ص }}
         دالة main() {{ متغير أ: {t} = 5؛ متغير ب: {t} = 3؛ متغير ن = {f}(أ، ب) }}",
        f = fn_name,
        t = alias,
    ))
}

/// Assert the + specialization of `fn_name` carries param_type_ids ==
/// [expected, expected] and no Arabic conflict.
fn assert_accept(fn_name: &str, alias: &str, expected: ArenaTypeKind) {
    let out = compile_typed_pair(fn_name, alias);
    let tid = primitive(&out, expected.clone());
    let prefix = format!("{}__", normalize_name(fn_name));
    let insts: Vec<&MirFunction> = out
        .fns
        .iter()
        .filter(|f| match &f.name {
            Some(n) => normalize_name(n).starts_with(&prefix),
            None => false,
        })
        .collect();
    assert!(
        !insts.is_empty(),
        "alias `{alias}` ACCEPT must emit a mangled + instance of `{fn_name}`, got {:?}",
        list_names(&out)
    );
    for i in insts {
        assert_eq!(
            param_type_ids(&out, i),
            vec![tid, tid],
            "alias `{alias}` must produce ({} x2) param_type_ids, name={:?}",
            format!("{:?}", expected),
            i.name
        );
    }
    assert!(
        out.errors.iter().all(|e| !e.contains("تضارب")),
        "alias `{alias}` ACCEPT must not raise a conflict, got {:?}",
        out.errors
    );
}

/// Assert a `+` call mixing `Int64` and `نص` is rejected (Arabic conflict,
/// NO mangled instance).
#[test]
fn e17_a_reject_int64_str() {
    let out = compile(
        "دالة فحوص(س، ص) { ارجع س + ص }
         دالة main() { متغير أ: Int64 = 5؛ متغير ب: نص = \"س\"؛ متغير ن = فحوص(أ، ب) }",
    );
    assert!(
        out.errors.iter().any(|e| e.contains("تضارب")),
        "Int64 + نص must be rejected by the gate, got {:?}",
        out.errors
    );
    assert!(
        !out.fns.iter().any(|f| match &f.name {
            Some(n) => normalize_name(n).starts_with("فحوص__"),
            None => false,
        }),
        "Int64 + نص must produce NO mangled instance, got {:?}",
        list_names(&out)
    );
}

// ── ACCEPT: the three Int64 aliases ─────────────────────────────────────────

#[test]
fn e17_a_accept_int64_alias() {
    assert_accept("تجميع_int64", "Int64", ArenaTypeKind::Int64);
}

#[test]
fn e17_a_accept_i64_alias() {
    assert_accept("تجميع_i64", "i64", ArenaTypeKind::Int64);
}

#[test]
fn e17_a_accept_عديد64_alias() {
    assert_accept("تجميع_عدد64", "عدد64", ArenaTypeKind::Int64);
}

// ── ACCEPT: the two Float64 aliases ─────────────────────────────────────────

#[test]
fn e17_a_accept_float64_alias() {
    assert_accept("تجميع_float64", "Float64", ArenaTypeKind::Float64);
}

#[test]
fn e17_a_accept_f64_alias() {
    assert_accept("تجميع_f64", "f64", ArenaTypeKind::Float64);
}

// ── Controls: canonical Arabic names stay concrete (no regression) ──────────

#[test]
fn e17_a_control_صحيح64() {
    assert_accept("تحكم_صحيح64", "صحيح64", ArenaTypeKind::Int64);
}

#[test]
fn e17_a_control_عائم64() {
    assert_accept("تحكم_عائم64", "عائم64", ArenaTypeKind::Float64);
}

#[test]
fn e17_a_control_بايت() {
    assert_accept("تحكم_بايت", "بايت", ArenaTypeKind::Byte);
}