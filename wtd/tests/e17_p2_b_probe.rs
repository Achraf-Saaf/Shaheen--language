//! E17-Step-P2B — Independent A1-Bridge specialization-property probe.
//!
//! P2-B proves — in ONE program that contains BOTH calls — that the two
//! concrete specializations are truly INDEPENDENT instances (not a façade,
//! not an incorrect reuse of the Number instance for the Str call):
//!
//!   جمع(10، 20)  → جمع__ad_ad   (params Number, Number)   count == 1
//!   جمع("أ"،"ب") → جمع__ns_ns   (params Str,     Str)     count == 1
//!
//! Distinct avatars produced by the SAME A1 seam from DISTINCT value-param
//! maps ⇒ distinct cache keys ⇒ distinct monomorphized MIR bodies. The Str
//! body must ACTUALLY be Str (not Number regurgitated under a new name).
//!
//! No duplicate of either avatar, no `__unk`, no mixed/TypeVar leak. The
//! `<T>` regression is covered by the full MFC-A1..A4 suite (same batch).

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

fn all_names(c: &Compiled) -> Vec<String> {
    c.fns
        .iter()
        .filter_map(|f| f.name.clone())
        .map(|n| normalize_name(&n))
        .collect()
}

fn specs_of<'a>(c: &'a Compiled, fn_name: &str) -> Vec<&'a MirFunction> {
    let prefix = format!("{}__", normalize_name(fn_name));
    c.fns
        .iter()
        .filter(|f| match &f.name {
            Some(n) => normalize_name(n).starts_with(&prefix),
            None => false,
        })
        .collect()
}

fn param_type_ids(c: &Compiled, f: &MirFunction) -> Vec<TypeId> {
    f.locals.iter().take(f.param_count).map(|l| l.ty).collect()
}

fn primitive(c: &Compiled, kind: ArenaTypeKind) -> TypeId {
    c.sema
        .find_type_id_by_kind(&kind)
        .expect("primitive registered")
}

#[test]
fn e17_p2b_two_specializations_are_independent() {
    // ONE program, BOTH calls together.
    let out = compile(
        r#"
        دالة جمع(س، ص) { ارجع س + ص }
        دالة main() {
            متغير أ = جمع(10، 20)
            متغير ب = جمع("أ"، "ب")
        }
    "#,
    );
    assert!(out.errors.is_empty(), "errors: {:?}", out.errors);

    let num = primitive(&out, ArenaTypeKind::Number);
    let str_t = primitive(&out, ArenaTypeKind::Str);

    // Exactly ONE instance per type (A1 dedup), no duplicates.
    let all_specs = specs_of(&out, "جمع");
    let ad: Vec<_> = all_specs
        .iter()
        .filter(|f| normalize_name(f.name.as_ref().unwrap()) == "جمع__ad_ad")
        .collect();
    let ns: Vec<_> = all_specs
        .iter()
        .filter(|f| normalize_name(f.name.as_ref().unwrap()) == "جمع__ns_ns")
        .collect();
    assert_eq!(ad.len(), 1, "exactly one `جمع__ad_ad`, got {:?}", all_names(&out));
    assert_eq!(ns.len(), 1, "exactly one `جمع__ns_ns`, got {:?}", all_names(&out));

    // DISTINCT bodies: Number body must be Number ...
    assert_eq!(param_type_ids(&out, ad[0]), vec![num, num]);
    // ... and the Str body must ACTUALLY be Str — not the Number instance
    // regurgitated under a new name (would-be incorrect reuse).
    assert_eq!(param_type_ids(&out, ns[0]), vec![str_t, str_t]);

    // The two instances are provably different (different param types).
    assert_ne!(param_type_ids(&out, ad[0]), param_type_ids(&out, ns[0]));

    // No leakage of any kind.
    for name in all_names(&out) {
        assert!(!name.contains("__unk"), "__unk leaked: {:?}", all_names(&out));
    }
}
