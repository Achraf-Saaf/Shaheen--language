//! E17-Step-P2A — A1-Bridge probe (observable surface only).
//!
//! Proves that a COEXISTING is-inferable untyped function keeps its plain
//! emission (E16 p14 pin) AND becomes template-capable so a POSITIONAL call
//! specializes it through the SAME A1 seam `register_generic_call_instantiation`
//! (value-parameter TypeVar adapter) producing `جمع__ad_ad` / `جمع__ns_ns`,
//! with the monomorphized MIR body actually reflecting the concrete type.
//!
//! Rejected-by-contract surfaces are NOT used here: no `instantiation_cache_keys()`,
//! no `#[cfg(debug_assertions)]` stats, no new caches.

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

#[test]
fn e17_p2a_number_call_specializes_via_a1() {
    let out = compile(
        r#"
        دالة جمع(س، ص) { ارجع س + ص }
        دالة main() { متغير ن = جمع(10، 20) }
    "#,
    );
    assert!(out.errors.is_empty(), "errors: {:?}", out.errors);

    // Plain emission is preserved (the E16 p14 coexistence pin).
    assert!(
        find_fn(&out, "جمع").is_some(),
        "plain `جمع` must coexist: {:?}",
        out.fns.iter().filter_map(|f| f.name.clone()).collect::<Vec<_>>()
    );

    // POSITIONAL call specialized the is-inferable fn via the SAME A1 seam.
    let spec = find_fn(&out, "جمع__ad_ad")
        .expect("جمع(10،20) must yield the A1-mangled `جمع__ad_ad` instance");
    let num = primitive(&out, ArenaTypeKind::Number);
    assert_eq!(param_type_ids(&out, spec), vec![num, num]);
}

#[test]
fn e17_p2a_string_call_body_reflects_str() {
    let out = compile(
        r#"
        دالة جمع(س، ص) { ارجع س + ص }
        دالة main() { متغير ن = جمع("أ"، "ب") }
    "#,
    );
    assert!(out.errors.is_empty(), "errors: {:?}", out.errors);

    let spec = find_fn(&out, "جمع__ns_ns")
        .expect("جمع(\"أ\",\"ب\") must yield the A1-mangled `جمع__ns_ns` instance");
    // The BODY must reflect Str (not just the mangled name).
    let str_t = primitive(&out, ArenaTypeKind::Str);
    assert_eq!(param_type_ids(&out, spec), vec![str_t, str_t]);
}
