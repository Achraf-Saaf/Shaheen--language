//! MFC-A1 — Generic call discovery/enqueue + real dependency edges (Phase MFC-1).
//!
//! Approved contract (Director, MFC decision): the substitution computed at the
//! generic-call seam (generic body -> outer `current_type_mapping` -> concrete
//! args -> positional callee substitution) MUST NOT be lost. Fix the
//! enqueue/edge seam; canonical dedup by cache key is the recursion/termination
//! mechanism; self-edges are legal and registered normally; the [M-2] ceiling
//! is OUT of scope (A2), no constant here.
//!
//! Each test proves ADOPTED A1 behavior on the observable surface:
//!   - generate_mir errors        (chains/recursion must not error)
//!   - mangled MIR names          (every discovered instance exists once)
//!   - MIR Call operands          (no dangling mangled symbol)
//!   - finalize_stats             (unique-instance count + real edge counts)
//!
//! Baseline: 3b2e018. E16 Core stays the regression gate; these tests are the
//! A1 contracts, not ports of the E15/E17/E18 drafts.
//!
//! A1-scope exclusions (pre-existing frontend constraints, recorded, not A1
//! fixes): cross-function mutual recursion is rejected by the semantic pass
//! (define-before-use: "متغير غير معرف: ..."), so instantiation-layer cycle
//! guarantees are exercised via self-recursion (a1_03); explicit turbofish
//! primitive args (`الهوية::<عدد>`) trip the identifier resolver. Both are
//! upstream/frontend concerns for A3/later phases.

use shahin::arena_to_mir::ArenaToMir;
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::mir::{Constant, MirFunction, Operand, Terminator};
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;

struct Output {
    mir_names: Vec<String>,
    fns: Vec<MirFunction>,
    errors: Vec<String>,
}

fn compile(source: &str) -> Output {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "A1 programs must parse cleanly, got {:?}",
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
    Output {
        mir_names,
        fns,
        errors,
    }
}

#[cfg(debug_assertions)]
struct StatsOutput {
    errors: Vec<String>,
    mir_names: Vec<String>,
    instances_created: usize,
    dep_graph_nodes: usize,
    dep_graph_edges: usize,
}

#[cfg(debug_assertions)]
fn compile_stats(source: &str) -> StatsOutput {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "A1 programs must parse cleanly, got {:?}",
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
    let mir_names: Vec<String> = fns.iter().filter_map(|f| f.name.clone()).collect();
    let stats = a2m.finalize_stats();
    StatsOutput {
        errors,
        mir_names,
        instances_created: stats.instances_created,
        dep_graph_nodes: stats.dep_graph_nodes,
        dep_graph_edges: stats.dep_graph_edges,
    }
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

/// Emitted (specialized, `__`-containing) MIR function names.
fn spec_names(names: &[String]) -> Vec<String> {
    let mut v: Vec<String> = names
        .iter()
        .filter(|n| normalize_name(n).contains("__"))
        .map(|n| normalize_name(n))
        .collect();
    v.sort();
    v
}

/// Count of specialized instances of `fn_name` (by normalized prefix).
fn count_specializations(names: &[String], fn_name: &str) -> usize {
    let prefix = format!("{}__", normalize_name(fn_name));
    names
        .iter()
        .filter(|n| normalize_name(n).starts_with(&prefix))
        .count()
}

/// All mangled call targets referenced by MIR Call terminators.
fn call_targets(fns: &[MirFunction]) -> Vec<String> {
    let mut targets = Vec::new();
    for f in fns {
        for b in &f.blocks {
            if let Terminator::Call {
                func: Operand::Constant(_, Constant::String(callee)),
                ..
            } = &b.terminator
            {
                targets.push(callee.clone());
            }
        }
    }
    targets
}

/// Assert no mangled call operand dangles (every `__` target exists as an
/// emitted instance name).
fn assert_no_dangling_calls(o: &Output) {
    let emitted: Vec<String> = o.mir_names.iter().map(|n| normalize_name(n)).collect();
    for t in call_targets(&o.fns) {
        if normalize_name(&t).contains("__") {
            assert!(
                emitted.contains(&normalize_name(&t)),
                "dangling generic call target: {} (emitted: {:?})",
                t,
                emitted
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 1. Chain: outer generic body calls inner generic function (A<Number> -> B<Number>)
// ---------------------------------------------------------------------------

#[test]
fn a1_01_chain_pair_discovered_and_edged() {
    let src = r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة يوصل<س>(ص: س) -> س { ارجع الهوية(ص) }
        دالة main() { متغير ن = يوصل(7) }
    "#;
    let out = compile(src);
    assert!(out.errors.is_empty(), "errors: {:?}", out.errors);
    let specs = spec_names(&out.mir_names);
    assert_eq!(
        specs,
        vec!["الهويه__ad".to_string(), "يوصل__ad".to_string()],
        "{:?}",
        out.mir_names
    );
    assert!(out.mir_names.iter().all(|n| !n.contains("__unk")));
    assert_no_dangling_calls(&out);

    #[cfg(debug_assertions)]
    {
        let s = compile_stats(src);
        assert!(s.errors.is_empty(), "stats errors: {:?}", s.errors);
        // 2 unique instances, DAG edge يوصل -> الهوية
        assert_eq!(s.instances_created, 2);
        assert_eq!(s.dep_graph_nodes, 2);
        assert_eq!(s.dep_graph_edges, 1);
    }
}

// ---------------------------------------------------------------------------
// 2. Chain of three: A<Number> -> B<Number> -> C<Number>
// ---------------------------------------------------------------------------

#[test]
fn a1_02_chain_of_three() {
    let src = r#"
        دالة وحدة<ت>(ق: ت) -> ت { ارجع ق }
        دالة ثانية<ت>(ق: ت) -> ت { ارجع وحدة(ق) }
        دالة اولى<ت>(ق: ت) -> ت { ارجع ثانية(ق) }
        دالة main() { متغير م = اولى(2) }
    "#;
    let out = compile(src);
    assert!(out.errors.is_empty(), "errors: {:?}", out.errors);
    assert_eq!(
        count_specializations(&out.mir_names, "اولى"),
        1,
        "{:?}",
        out.mir_names
    );
    assert_eq!(
        count_specializations(&out.mir_names, "ثانية"),
        1,
        "{:?}",
        out.mir_names
    );
    assert_eq!(
        count_specializations(&out.mir_names, "وحدة"),
        1,
        "{:?}",
        out.mir_names
    );
    assert!(out.mir_names.iter().all(|n| !n.contains("__unk")));
    assert_no_dangling_calls(&out);

    #[cfg(debug_assertions)]
    {
        let s = compile_stats(src);
        assert!(s.errors.is_empty());
        assert_eq!(s.instances_created, 3);
        assert_eq!(s.dep_graph_nodes, 3);
        assert_eq!(s.dep_graph_edges, 2);
    }
}

// ---------------------------------------------------------------------------
// 3. Recursion: dedup identity terminates; self-edge is legal and registered
// ---------------------------------------------------------------------------

#[test]
fn a1_03_self_recursion_single_instance_self_edge() {
    let src = r#"
        دالة حلقة<ت>(ن: ت) -> ت { ارجع حلقة(ن) }
        دالة main() { متغير م = حلقة(5) }
    "#;
    let out = compile(src);
    assert!(out.errors.is_empty(), "errors: {:?}", out.errors);
    // The recursion is type-stationary: ONE specialization, no chain explosion.
    assert_eq!(
        count_specializations(&out.mir_names, "حلقة"),
        1,
        "{:?}",
        out.mir_names
    );
    assert!(out.mir_names.iter().all(|n| !n.contains("__unk")));
    assert_no_dangling_calls(&out);

    #[cfg(debug_assertions)]
    {
        let s = compile_stats(src);
        assert!(s.errors.is_empty(), "errors: {:?}", s.errors);
        assert_eq!(s.instances_created, 1);
        assert_eq!(s.dep_graph_nodes, 1);
        // The self-edge IS registered; it is not a cycle error under MFC-A1.
        assert_eq!(s.dep_graph_edges, 1);
    }
}

// ---------------------------------------------------------------------------
// 4. Cross-function mutual recursion: the FRONTEND rejects the cross-forward
//    reference (define-before-use — "متغير غير معرّف: فردي") and records a
//    diagnostic. Driven directly, the MIR layer must STILL terminate and stay
//    sound on the attempt: exactly the two type-stationary instances, mutual
//    edges ((حتى,فردي) pair), every call operand resolvable to a real mangled
//    name — no ICE, no spin, no __unk fabrication. Frontend rejection and
//    seam-layer termination are asserted together.
// ---------------------------------------------------------------------------

#[test]
fn a1_04_mutual_recursion_frontend_diagnosed_seam_terminates() {
    let src = r#"
        دالة حتى<ت>(س: ت) -> ت { ارجع فردي(س) }
        دالة فردي<ت>(س: ت) -> ت { ارجع حتى(س) }
        دالة main() { متغير ع = حتى(1) }
    "#;
    let out = compile(src);
    assert!(
        out.errors.iter().any(|e| e.contains("غير معر")),
        "frontend must diagnose the forward reference: {:?}",
        out.errors
    );
    // Seam layer, driven directly: terminates with exactly the two known
    // type-stationary instances — the mutual edge set is dedup-bounded.
    assert_eq!(
        count_specializations(&out.mir_names, "حتى"),
        1,
        "{:?}",
        out.mir_names
    );
    assert_eq!(
        count_specializations(&out.mir_names, "فردي"),
        1,
        "{:?}",
        out.mir_names
    );
    assert!(out.mir_names.iter().all(|n| !n.contains("__unk")));
    assert_no_dangling_calls(&out);

    #[cfg(debug_assertions)]
    {
        let s = compile_stats(src);
        assert_eq!(s.instances_created, 2);
        assert_eq!(s.dep_graph_nodes, 2);
        // حتى->فردي and فردي->حتى; the cycle is legal (dedup-bounded).
        assert_eq!(s.dep_graph_edges, 2);
    }
}

// ---------------------------------------------------------------------------
// 5. Dedup merges semantic-layer requests (Phase 3) with seam discovery:
//    a top-level inferred call and an inner inferred call resolve to exactly
//    ONE instance (same cache key), edges counted once per dependency.
//    NOTE: explicit turbofish args for primitives (`الهوية::<عدد>`) currently
//    trip the identifier resolver ("متغير غير معرف: عدد") — a pre-existing
//    frontend limitation, out of A1 scope; this test uses inferred calls only.
// ---------------------------------------------------------------------------

#[test]
fn a1_05_dedup_merges_phase3_and_seam() {
    let src = r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة يلف<ت>(م: ت) -> ت { ارجع الهوية(م) }
        دالة main() { متغير أ = الهوية(5); متغير ب = يلف(7) }
    "#;
    let out = compile(src);
    assert!(out.errors.is_empty(), "errors: {:?}", out.errors);
    // الهوية created exactly once despite two discovery sources.
    assert_eq!(
        count_specializations(&out.mir_names, "الهوية"),
        1,
        "{:?}",
        out.mir_names
    );
    assert_eq!(
        count_specializations(&out.mir_names, "يلف"),
        1,
        "{:?}",
        out.mir_names
    );
    assert_no_dangling_calls(&out);

    #[cfg(debug_assertions)]
    {
        let s = compile_stats(src);
        assert!(s.errors.is_empty());
        assert_eq!(s.instances_created, 2);
        assert_eq!(s.dep_graph_nodes, 2);
        // يلف -> الهوية edge only (the top-level turbofish call has no node).
        assert_eq!(s.dep_graph_edges, 1);
    }
}

// ---------------------------------------------------------------------------
// 5b. Duplicate call in ONE body: the same callee registered twice is still
//     ONE edge. a1_01/a1_05 each register their edge once (one call site),
//     so they cannot see the dedup guard; this cell is the killer.
// ---------------------------------------------------------------------------

#[test]
fn a1_duplicate_call_in_one_body_is_one_edge() {
    let src = r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة مزدوج<ت>(م: ت) -> ت { متغير أ = الهوية(م); متغير ب = الهوية(م); ارجع م }
        دالة main() { متغير ن = مزدوج(7) }
    "#;
    let out = compile(src);
    assert!(out.errors.is_empty(), "errors: {:?}", out.errors);
    assert_eq!(count_specializations(&out.mir_names, "الهوية"), 1);
    assert_eq!(count_specializations(&out.mir_names, "مزدوج"), 1);
    assert_no_dangling_calls(&out);

    #[cfg(debug_assertions)]
    {
        let s = compile_stats(src);
        assert!(s.errors.is_empty());
        assert_eq!(s.instances_created, 2);
        assert_eq!(s.dep_graph_nodes, 2);
        // مزدوج -> الهوية appears twice at the call sites, once in the graph.
        assert_eq!(
            s.dep_graph_edges, 1,
            "duplicate call in one body must register one edge"
        );
    }
}

// ---------------------------------------------------------------------------
// 6. A1 deferral must NOT hide genuine unresolvability (E16 regression pin)
// ---------------------------------------------------------------------------

#[test]
fn a1_06_unresolvable_still_diagnosed_zero_instances() {
    let src = r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة main() { متغير ن = الهوية(غير_موجود) }
    "#;
    let out = compile(src);
    assert!(
        !out.errors.is_empty(),
        "unresolvable generic call must still produce a diagnostic"
    );
    assert_eq!(
        count_specializations(&out.mir_names, "الهوية"),
        0,
        "{:?}",
        out.mir_names
    );
    assert!(out.mir_names.iter().all(|n| !n.contains("__unk")));
}

// ---------------------------------------------------------------------------
// 7. No surrogate diagnostics: chains/recursion must not leak English
//    "Could not resolve concrete types" (the deferral removes the false error)
// ---------------------------------------------------------------------------

#[test]
fn a1_07_no_false_resolution_error_in_valid_chains() {
    let sources = [
        r#"
        دالة الهوية<ت>(س: ت) -> ت { ارجع س }
        دالة يوصل<س>(ص: س) -> س { ارجع الهوية(ص) }
        دالة main() { متغير ن = يوصل(7) }
    "#,
        r#"
        دالة حلقة<ت>(ن: ت) -> ت { ارجع حلقة(ن) }
        دالة main() { متغير م = حلقة(5) }
    "#,
    ];
    for (i, src) in sources.iter().enumerate() {
        let out = compile(src);
        assert!(
            out.errors.is_empty(),
            "program {} errors: {:?}",
            i,
            out.errors
        );
        for e in &out.errors {
            assert!(
                !e.contains("Could not resolve concrete types"),
                "program {} leaked English resolution error: {}",
                i,
                e
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 8. Partial inference must NOT ICE: `زوج(42)` leaves the second type param
//    (`ب`) unresolved. The semantic layer diagnoses the incomplete
//    instantiation, and the A1 seam must refuse to enqueue a partial
//    substitution (lowering it would panic on the unbound TypeVar).
// ---------------------------------------------------------------------------

#[test]
fn a1_08_partial_inference_diagnosed_no_ice_no_partial_instance() {
    let src = r#"
        دالة زوج<أ, ب>(م: أ, ن: ب) -> أ { ارجع م }
        دالة main() -> عدد { ارجع زوج(42) }
    "#;
    let out = compile(src);
    assert!(
        !out.errors.is_empty(),
        "partial generic inference must be diagnosed: {:?}",
        out.errors
    );
    assert_eq!(
        count_specializations(&out.mir_names, "زوج"),
        0,
        "{:?}",
        out.mir_names
    );
}
