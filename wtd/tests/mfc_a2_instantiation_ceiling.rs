//! MFC-A2 — the [M-2] unique-instantiation ceiling (Phase MFC-2).
//!
//! Approved contract (Director, MFC-A2 semantics): `4096` is the maximum
//! number of UNIQUE monomorphization instantiations per one compilation run,
//! counted on canonical instantiation identity (cache key) — NOT on queue
//! entries, dependency edges, recursion depth, or source call count. When the
//! run reaches the limit, the next NEW identity is rejected with ONE specific
//! diagnostic; dedup hits never count and never reject.
//!
//! Each test proves the ADOPTED A2 behavior on the observable surface:
//!   - generate_mir errors        (exactly the ceiling diagnostic, once)
//!   - finalize_stats             (instances stop at exactly 4096)
//!   - dedup independence          (call count / queue entries never count)
//!   - no __unk / no false "Could not resolve" leak on rejection
//!
//! Baseline: 3b2e018 (MFC-1: 3434d3c). E16 Core stays the regression gate;
//! these tests are the A2 contracts.

use shahin::arena_to_mir::ArenaToMir;
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

struct Output {
    mir_names: Vec<String>,
    errors: Vec<String>,
}

fn compile(source: &str) -> Output {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "A2 programs must parse cleanly, got {:?}",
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
    let (fns, mut errors) = a2m.generate_mir(&arena, &sema, root);
    for d in &sema.diagnostics {
        errors.push(d.message.clone());
    }
    let mir_names: Vec<String> = fns.iter().filter_map(|f| f.name.clone()).collect();
    Output { mir_names, errors }
}

#[cfg(debug_assertions)]
fn compile_stats(
    source: &str,
) -> (
    Vec<String>,
    Vec<String>,
    shahin::arena_to_mir::CompilerStats,
) {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(parser.errors().is_empty(), "A2 programs must parse cleanly");
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);
    let mut a2m = ArenaToMir::new(&sema);
    let (fns, mut errors) = a2m.generate_mir(&arena, &sema, root);
    for d in &sema.diagnostics {
        errors.push(d.message.clone());
    }
    let mir_names: Vec<String> = fns.iter().filter_map(|f| f.name.clone()).collect();
    let stats = a2m.finalize_stats();
    (mir_names, errors, stats)
}

fn count_specializations(names: &[String], fn_name: &str) -> usize {
    let prefix = format!("{}__", normalize_name(fn_name));
    names
        .iter()
        .filter(|n| normalize_name(n).starts_with(&prefix))
        .count()
}

/// Normalize MIR-mangled names the same way the emitted instantiations are
/// keyed (`ة`→`ه`, definite-article/hamza variants). Mirrors E16/A1 counting.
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

/// A source program with `count` DISTINCT generic functions, each called once
/// with a Number literal. Every call produces one NEW instantiation identity
/// (`هو{k}<عدد>`), so the program exercises the ceiling as a stream of new
/// unique instances.
fn distinct_generic_functions_program(count: usize) -> String {
    let mut src = String::new();
    for k in 1..=count {
        src.push_str(&format!("دالة هو{}<ت>(س: ت) -> ت {{ ارجع س }}\n", k));
    }
    src.push_str("دالة main() -> عدد { ");
    for k in 1..=count {
        src.push_str(&format!("متغير م{} = هو{}({}); ", k, k, k));
    }
    src.push_str("ارجع 0 }");
    src
}

// ---------------------------------------------------------------------------
// 1. Ceiling: 4097 distinct identities -> exactly 4096 created, one specific
//    diagnostic, termination without ICE, and no fabricated __unk instances.
// ---------------------------------------------------------------------------

#[test]
fn a2_01_ceiling_at_4096_unique_instances() {
    let src = distinct_generic_functions_program(4097);
    let out = compile(&src);
    // Exactly ONE ceiling diagnostic, nothing else (the rejection is specific
    // and reported once; the resolved request must NOT leak the legacy English
    // "Could not resolve concrete types" error).
    let ceiling_diags: Vec<&String> = out.errors.iter().filter(|e| e.contains("M-2")).collect();
    assert_eq!(
        ceiling_diags.len(),
        1,
        "exactly one ceiling diagnostic: {:?}",
        out.errors
    );
    assert!(
        ceiling_diags[0].contains("4096"),
        "diagnostic names the limit: {:?}",
        out.errors
    );
    assert!(
        out.errors.iter().all(|e| e.contains("M-2")),
        "no other errors must accompany the ceiling: {:?}",
        out.errors
    );
    assert!(
        out.mir_names.iter().all(|n| !n.contains("__unk")),
        "no fabricated __unk instances: {:?}",
        out.mir_names
    );
    // The rejected identity (هو4097) must not have been instantiated.
    assert_eq!(
        count_specializations(&out.mir_names, "هو4097"),
        0,
        "{:?}",
        out.mir_names
    );

    #[cfg(debug_assertions)]
    {
        let (_names, _errors, stats) = compile_stats(&src);
        // Exactly 4096 unique instances — the 4097th was REJECTED as the
        // "next generation" past the ceiling. Count = unique identities.
        assert_eq!(
            stats.instances_created, 4096,
            "instances stop at the ceiling"
        );
        assert_eq!(
            stats.dep_graph_nodes, 4096,
            "graph nodes == unique instances"
        );
    }
}

// ---------------------------------------------------------------------------
// 2. Dedup independence: 4400 identical call sites to ONE instantiation must
//    count as 1 identity and must NEVER trigger the ceiling. This pins the
//    "unique identity, not call count / queue entries" semantics.
//    (4400 > 4096 proves the ceiling does not miscount call sites as unique
//    identities; 4400 also keeps the block under the parser's per-block
//    iteration guard of 10_000 / ~5000 practical statements.)
// ---------------------------------------------------------------------------

#[test]
fn a2_02_dedup_identity_not_call_count() {
    let mut src = String::from("دالة هوية<ت>(س: ت) -> ت { ارجع س }\n");
    src.push_str("دالة main() -> عدد { ");
    for k in 0..4400 {
        src.push_str(&format!("متغير م{} = هوية(5); ", k));
    }
    src.push_str("ارجع 0 }");

    let out = compile(&src);
    assert!(
        out.errors.is_empty(),
        "dedup must not trip the ceiling: {:?}",
        out.errors
    );
    assert_eq!(
        count_specializations(&out.mir_names, "هوية"),
        1,
        "{:?}",
        out.mir_names
    );

    #[cfg(debug_assertions)]
    {
        let (_names, _errors, stats) = compile_stats(&src);
        assert_eq!(
            stats.instances_created, 1,
            "unique identity, not call count"
        );
    }
}

// ---------------------------------------------------------------------------
// 3. Below-ceiling hygiene: two distinct instantiations in one program pass
//    cleanly — the ceiling must never fire early, and instance counts stay
//    exact (no off-by-one).
// ---------------------------------------------------------------------------

#[test]
fn a2_03_below_ceiling_unaffected() {
    let src = r#"
        دالة هوية<ت>(س: ت) -> ت { ارجع س }
        دالة main() -> عدد { متغير أ = هوية(5); متغير ب = هوية("نص"); ارجع أ }
    "#;
    let out = compile(src);
    assert!(
        out.errors.is_empty(),
        "small programs must be untouched: {:?}",
        out.errors
    );
    assert_eq!(
        count_specializations(&out.mir_names, "هوية"),
        2,
        "{:?}",
        out.mir_names
    );

    #[cfg(debug_assertions)]
    {
        let (_names, _errors, stats) = compile_stats(src);
        assert_eq!(stats.instances_created, 2);
        assert_eq!(stats.dep_graph_nodes, 2);
    }
}
