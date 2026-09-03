// F-C (Path C) production integration tests.
//
// These compile the `shahin` library WITHOUT `#[cfg(test)]` on library code
// (integration tests always link the production build). They therefore prove the
// REAL production M-2 -> M-3 chain for a TypeVar receiver with a trait bound:
//
//   F-C-1: production TypeVar receiver -> `TraitBoundMethod` (not `[]`).
//   F-C-2: M-3 `patch_trait_bound_calls` actually executes.
//   F-C-3: the concrete `Struct#method` dispatch target is produced.
//   F-C-4: the negative/unresolved case remains a resolved diagnostic/error.
//
// This is the guard against the I4 lesson: unit tests ran under `cfg(test)` and
// could hide a production gap. Here the library's canonical handoff
// (TraitId -> symbol_trait_info_registry -> canonical resolver) is exercised in
// a production build only.
//
// Architectural note: the production resolver is now canonical-only. The legacy
// string-based resolver (`resolve_typevar_method`) is `#[cfg(test)]` and thus does
// not even exist in this build — if the canonical handoff ever breaks again, these
// tests fail at compile/link with `cannot find function` or the assertions below.

use shahin::compiler_session::CompilerSession;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::source_manager::FileId;
use shahin::convert::convert_program;
use shahin::semantic_arena::{MethodResolution, SemanticArena};
use shahin::arena_to_mir::ArenaToMir;
use shahin::mir::Terminator;
use shahin::mir::Operand;
use shahin::mir::Constant;

struct Compiled {
    sema: SemanticArena,
    mir_names: Vec<String>,
    errors: Vec<String>,
}

fn compile(source: &str) -> Compiled {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    if !parser.errors().is_empty() {
        let errors: Vec<String> = parser.errors().iter().map(|e| e.to_string()).collect();
        return Compiled { sema: SemanticArena::new(), mir_names: vec![], errors };
    }
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    let mut a2m = ArenaToMir::new(&sema);
    let (fns, errors) = a2m.generate_mir(&arena, &sema, root);
    let mir_names: Vec<String> = fns.iter().filter_map(|f| f.name.clone()).collect();
    Compiled { sema, mir_names, errors }
}

// Sanitized hex suffix for `#اسم`. `#` = x23, ا=U+0627, س=U+0633, م=U+0645.
const HASH_IS_NAME: &str = "x23x627x633x645";

// ── F-C-1: production TypeVar receiver -> TraitBoundMethod ────────────────
#[test]
fn fc1_production_typevar_resolves_traitboundmethod() {
    // A generic function whose receiver is a TypeVar with a trait bound. This must
    // resolve through the canonical Path C channel and yield TraitBoundMethod in a
    // production (non-cfg(test)) build — NOT resolve to `[]` / no resolution.
    let src = r#"
        صفة قابل_للطباعة {
            دالة اسم()
        }
        دالة process<ت: قابل_للطباعة>(x: ت) -> نص {
            ارجع x.اسم()
        }
        دالة main() {
        }
    "#;
    let c = compile(src);
    println!("F-C-1 errors: {:?}", c.errors);
    println!("F-C-1 resolutions: {:?}", c.sema.node_method_resolutions.values()
        .map(|r| format!("{:?}", r)).collect::<Vec<_>>());
    assert!(c.errors.is_empty(), "F-C-1: unexpected errors: {:?}", c.errors);

    let has_path_c = c.sema.node_method_resolutions.values().any(
        |r| matches!(r, MethodResolution::TraitBoundMethod { .. }),
    );
    assert!(
        has_path_c,
        "F-C-1: production must resolve TypeVar receiver to TraitBoundMethod"
    );
}

// ── F-C-2 + F-C-3: concrete dispatch via patch_trait_bound_calls ──────────
#[test]
fn fc2_production_m3_patches_concrete_dispatch() {
    // Fully-instantiated generic: `process` is called with a concrete struct,
    // so M-3 must lower x.اسم() to the concrete Struct#اسم function and patch the
    // Call terminator so no Trait@method placeholder remains.
    let src = r#"
        صفة قابل_للطباعة {
            دالة اسم()
        }
        هيكل نفطة { }
        تطبيق قابل_للطباعة لـ نفطة {
            دالة اسم() -> نص {
                ارجع "نقطة"
            }
        }
        دالة process<ت: قابل_للطباعة>(x: ت) -> نص {
            ارجع x.اسم()
        }
        دالة main() {
            متغير ن = نفطة { }
            اطبع(process(ن))
        }
    "#;
    let c = compile(src);
    println!("F-C-2/3 errors: {:?}", c.errors);
    println!("F-C-2/3 MIR names: {:?}", c.mir_names);
    assert!(c.errors.is_empty(), "F-C-2/3: unexpected errors: {:?}", c.errors);

    // F-C-3: the concrete Struct#اسم dispatch function must be produced.
    assert!(
        c.mir_names.iter().any(|n| n.contains(HASH_IS_NAME)),
        "F-C-3: expected a concrete Struct#اسم dispatch function; names={:?}",
        c.mir_names
    );

    // F-C-2/F-C-3: no Call terminator may still reference an unpatched Trait@method
    // placeholder (patch_trait_bound_calls must have run on the production MIR).
    // We re-run generation to inspect the MIR and assert no '@' remains in any
    // Call target string constant.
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
    let mut a2m = ArenaToMir::new(&sema);
    let fns = a2m.generate_mir(&arena, &sema, root);
    assert!(fns.1.is_empty(), "F-C-2/3: MIR errors: {:?}", fns.1);
    for mir_fn in &fns.0 {
        for block in &mir_fn.blocks {
            if let Terminator::Call { ref func, .. } = block.terminator {
                if let Operand::Constant(_, Constant::String(ref name)) = func {
                    assert!(
                        !name.contains('@'),
                        "F-C-2/3: unpatched Trait@method call '{}' in fn {:?}",
                        name, mir_fn.name
                    );
                }
            }
        }
    }
}

// ── F-C-4a: negative — no trait bound, must not invent a trait ────────────
#[test]
fn fc4_negative_unbounded_typevar_not_invented() {
    // Control: a TypeVar with NO trait bound must NOT be resolved to any
    // TraitBoundMethod (the resolver must not invent a bound).
    let src = r#"
        دالة process<ت>(x: ت) -> نص {
            ارجع x.اسم()
        }
        دالة main() {
        }
    "#;
    let c = compile(src);
    let has_path_c = c.sema.node_method_resolutions.values().any(
        |r| matches!(r, MethodResolution::TraitBoundMethod { .. }),
    );
    assert!(
        !has_path_c,
        "F-C-4a: unbounded TypeVar must not be resolved to TraitBoundMethod"
    );
}

// ── F-C-4: negative — unresolved concrete dispatch stays an error ──────────
#[test]
fn fc4_negative_unresolved_concrete_dispatch_is_error() {
    // A generic bounded by a trait, called with a concrete struct that provides NO
    // impl of the bound trait and no default method. The M-3 patch cannot materialize
    // a dispatch target, so the previously-Arabic unresolved-trait condition must
    // remain a reported error — not a silent empty resolution.
    let src = r#"
        صفة قابل_للطباعة {
            دالة اسم()
        }
        هيكل نقطة { }
        دالة process<ت: قابل_للطباعة>(x: ت) -> نص {
            ارجع x.اسم()
        }
        دالة main() {
            متغير ن = نقطة { }
            اطبع(process(ن))
        }
    "#;
    let c = compile(src);
    println!("F-C-4 errors: {:?}", c.errors);
    println!("F-C-4 MIR names: {:?}", c.mir_names);
    assert!(
        !c.errors.is_empty(),
        "F-C-4: expected unresolved-trait error for Struct missing the bound impl; got errors={:?}",
        c.errors
    );
}