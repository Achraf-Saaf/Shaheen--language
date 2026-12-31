//! SH-UNIFICATION-01 / AO-BRANCH-JOIN-02 — control flow and ownership.
//!
//! Stage 1 of the master execution program. AO-BRANCH-JOIN-01 (witnessed by
//! `tests/sh_uni01_branch_join.rs`) gave the branch join a notion of *return*.
//! These cells state the remaining half of the contract: the pass must
//! distinguish the four ways a region can end — **Returns**, **Breaks**,
//! **Continues**, **FallsThrough** — and must fix the *sequential* walk so that
//! a region which has ended does not keep executing, and a loop that can be
//! left or re-entered joins its state at the right successor.
//!
//! Measured surface, which decides where the repair lives:
//!
//! * `اكسر` / `اكمل` are lexed (`src/lexer.rs:342-344`) and converted to
//!   `Node::BreakStatement` / `Node::ContinueStatement` (`src/convert.rs:270-275`).
//!   `src/ownership_pass.rs` has **no override for either**: they are leaves to
//!   the default walk, so the statements after them in the same block are
//!   analysed as if control fell through, and the loop is treated as if its body
//!   always reached the back edge.
//! * The live loop node for `طالما` / `كرر` is `Node::LoopExpression`
//!   (`src/normalizer.rs:166` `while_to_loop`), not `Node::WhileStatement`;
//!   `لكل` reaches `Node::ForStatement` (`src/convert.rs:276`) and the C-style
//!   form reaches `Node::CStyleForStatement` (`src/convert.rs:722`).
//! * After a loop the pass leaves *whatever the linear body walk produced*
//!   (`visit_loop_expression` / `visit_while_statement` / `visit_for_statement` /
//!   `visit_c_style_for_statement`). Neither the zero-iteration path nor an
//!   `اكسر` path is joined at the after-loop point, and an `اكمل` path never
//!   reaches the back edge. That is the reachable ownership state being lost.
//!
//! Required contract (one rule for every region):
//!
//! 1. A region ends in exactly one of FallsThrough / Returns / Breaks /
//!    Continues; statements after a region-ending effect are unreachable and
//!    contribute nothing.
//! 2. A break path contributes its end state to the **after-loop** join; a
//!    continue path contributes to the **back edge**; a return path contributes
//!    to nothing inside the function.
//! 3. The after-loop join also contains the **loop entry** state, because a loop
//!    may run zero times.
//! 4. No exclusion may weaken the gate: every move reachable at a join is still
//!    a move there, and the pinned loop-transfer rejections (`ownsec_10`,
//!    `tests/ownership_loop_move.rs`) stay rejected.

use shahin::ast_arena::Node;
use shahin::compiler_session::CompilerSession;
use shahin::convert::{convert_program_with_resolver, SourceSpanResolver};
use shahin::intern::{Arena, InternPool, NodeId, SpanTable, SymbolId};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::ownership_pass::OwnershipPass;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::{FileId, SourceManager, SourceSpan};
use std::collections::HashMap;
use std::path::PathBuf;

fn parse_to_arena(source: &str) -> (Arena<Node>, NodeId, InternPool, SpanTable) {
    let file_id = FileId::new();
    let mut sm = SourceManager::new();
    sm.add_file_with_id(
        file_id,
        PathBuf::from("branch_join_02.sha"),
        source.to_string(),
    );

    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, file_id);
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "fixture must parse, got {:?}",
        parser.errors()
    );
    let normalized = normalize_program(&program);

    struct Resolver<'a>(&'a SourceManager);
    impl<'a> SourceSpanResolver for Resolver<'a> {
        fn resolve(&self, span: SourceSpan) -> Option<(usize, usize, usize, usize)> {
            let file = self.0.get(span.file)?;
            let start = file.line_col(span.start)?;
            let end = file.line_col(span.end).unwrap_or(start);
            Some((
                start.line as usize,
                start.column as usize,
                end.line as usize,
                end.column as usize,
            ))
        }
    }

    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) =
        convert_program_with_resolver(&normalized, &mut pool, &mut spans, &Resolver(&sm));
    (arena, root, pool, spans)
}

/// `--arena` production shape: convert → `SemanticArena::analyze` →
/// `OwnershipPass`, exactly the stages the `--arena` CLI route runs.
fn arena_ownership(source: &str) -> (bool, Vec<String>) {
    let (arena, root, pool, spans) = parse_to_arena(source);

    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    sema.analyze(&arena, root);

    let mut pass = OwnershipPass::new();
    pass.set_type_props(sema.type_prop_map.clone());
    pass.set_node_type_ids(
        sema.iter_node_type_ids()
            .map(|(node, tid)| (node, tid.0))
            .collect::<HashMap<_, _>>(),
    );
    pass.set_ownership_signatures(sema.ownership_signatures.clone());
    pass.set_spans(spans);

    let mut symbols = HashMap::new();
    for i in 0..sema.pool().len() {
        let sym = SymbolId(i);
        symbols.insert(sym, sema.pool().get(sym).to_string());
    }
    pass.run(&arena, root, symbols);

    let messages = pass
        .diagnostics()
        .iter()
        .map(|d| d.message.clone())
        .collect::<Vec<_>>();
    (pass.valid(), messages)
}

/// The legacy route's verdict, printed so a decision-source divergence stays
/// visible instead of being quietly adopted.
fn legacy_verdict(source: &str) -> (bool, Vec<String>) {
    let out = shahin::certification::run_old_pipeline(source);
    (out.semantic_valid, out.semantic_errors)
}

fn adjudicate(name: &str, source: &str, expect_arena_accept: bool) {
    let (arena_ok, arena_diags) = arena_ownership(source);
    let (legacy_ok, legacy_errors) = legacy_verdict(source);
    eprintln!(
        "[{name}] arena={} legacy={} (required arena accept={})\n  arena diagnostics: {:?}\n  legacy errors: {:?}",
        if arena_ok { "ACCEPT" } else { "REJECT" },
        if legacy_ok { "ACCEPT" } else { "REJECT" },
        expect_arena_accept,
        arena_diags,
        legacy_errors
    );
    assert_eq!(
        arena_ok, expect_arena_accept,
        "{name}: arena ownership verdict wrong for\n{source}\ngot diagnostics {arena_diags:?}"
    );
}

// ── Surface instrument ──────────────────────────────────────────────

/// Which loop nodes do real programs produce, and are the break/continue leaves
/// visible to the pass at all? The same measurement that moved AO-BRANCH-JOIN-01
/// off the dead `IfStatement` path onto the live `ConditionalExpression` one.
#[test]
fn shuni02_01_loop_surface_and_exit_leaves_are_measured() {
    const WHILE_SOURCE: &str = "دالة ف(س: منطقي) -> عدد { طالما (س) { اكسر; } رجع 0 }";
    const FOR_SOURCE: &str = "دالة ف(س: منطقي) -> عدد { لكل ي من 0 الى 2 { اكمل; } رجع 0 }";

    for (label, source) in [("طالما", WHILE_SOURCE), ("لكل", FOR_SOURCE)] {
        let (arena, _root, _pool, _spans) = parse_to_arena(source);
        let mut loops: Vec<String> = Vec::new();
        let mut exits: Vec<String> = Vec::new();
        for (_id, node) in arena.iter() {
            let name = match node {
                Node::WhileStatement { .. } => "While",
                Node::ForStatement { .. } => "For",
                Node::CStyleForStatement { .. } => "CFor",
                Node::LoopExpression { .. } => "Loop",
                Node::BreakStatement { .. } => "Break",
                Node::ContinueStatement { .. } => "Continue",
                _ => continue,
            };
            let bucket = if matches!(name, "Break" | "Continue") {
                &mut exits
            } else {
                &mut loops
            };
            if !bucket.contains(&name.to_string()) {
                bucket.push(name.to_string());
            }
        }
        loops.sort();
        exits.sort();
        eprintln!("[shuni02_01] {label}: loops={loops:?} exits={exits:?}");
        assert!(
            !loops.is_empty(),
            "{label}: the fixture produced no loop node at all"
        );
        assert!(
            !exits.is_empty(),
            "{label}: the exit leaf is not present in the arena"
        );
    }
}

// ── Reachable state must not be lost ────────────────────────────────

/// The body re-initializes a value that was already moved **before** the loop.
/// On the path where the loop runs zero times that value is still moved at the
/// after-loop point, so reusing it there must be refused. The linear walk
/// leaves the body's state at the after-loop point, which invents an owner.
#[test]
fn shuni02_02_back_edge_must_not_invent_an_owner_at_the_after_loop_join() {
    adjudicate(
        "shuni02_02",
        r#"دالة ف(س: منطقي) -> عدد {
    متغير أ = "نص";
    متغير ب = أ;
    طالما (س) { أ = "جديد"; }
    متغير ج = أ;
    رجع 0
}
"#,
        false,
    );
}

/// A value is reused on the `اكسر` path only. That path reaches the after-loop
/// point, so its state must be joined there even though it never reaches the
/// end of the body.
#[test]
fn shuni02_03_break_path_must_reach_the_after_loop_join() {
    adjudicate(
        "shuni02_03",
        r#"دالة ف(س: منطقي) -> عدد {
    متغير أ = "نص";
    طالما (س) {
        متغير ب = أ;
        اكسر;
    }
    متغير ج = أ;
    رجع 0
}
"#,
        false,
    );
}

/// Same rule through a branch: the path that breaks never reaches the body tail,
/// so the tail's re-initialization must not be claimed at the after-loop point.
#[test]
fn shuni02_04_break_inside_a_branch_reaches_the_after_loop_join() {
    adjudicate(
        "shuni02_04",
        r#"دالة ف(س: منطقي) -> عدد {
    متغير أ = "نص";
    متغير ب = أ;
    طالما (س) {
        اذا (س) { اكسر; }
        أ = "جديد";
    }
    متغير ج = أ;
    رجع 0
}
"#,
        false,
    );
}

/// `لكل` reaches `Node::ForStatement`: the same after-loop join must hold for it.
#[test]
fn shuni02_05_for_loop_break_path_reaches_the_after_loop_join() {
    adjudicate(
        "shuni02_05",
        r#"دالة ف(س: منطقي) -> عدد {
    متغير أ = "نص";
    متغير ب = أ;
    لكل ي من 0 الى 2 {
        اذا (س) { اكسر; }
        أ = "جديد";
    }
    متغير ج = أ;
    رجع 0
}
"#,
        false,
    );
}

// ── Unreachable state must not be invented ──────────────────────────

/// A continue ends the region: the transfer written after it is unreachable, so
/// it is not a per-iteration transfer. This is the `اكمل` counterpart of the
/// terminating-branch precision cells in AO-BRANCH-JOIN-01.
#[test]
fn shuni02_06_statements_after_a_continue_are_unreachable() {
    adjudicate(
        "shuni02_06",
        r#"دالة ف(س: منطقي) -> عدد {
    متغير أ = "نص";
    طالما (1 == 1) {
        اكمل;
        متغير ب = أ;
    }
    رجع 0
}
"#,
        true,
    );
}

/// A break ends the region too: a transfer after it in the same block is
/// unreachable, so it must not be treated as a per-iteration transfer.
#[test]
fn shuni02_07_statements_after_a_break_are_unreachable() {
    adjudicate(
        "shuni02_07",
        r#"دالة ف(س: منطقي) -> عدد {
    متغير أ = "نص";
    طالما (1 == 1) {
        اكسر;
        متغير ب = أ;
    }
    رجع 0
}
"#,
        true,
    );
}

/// A continue path carries its own transfer into the back edge, so the next
/// iteration reuses a moved value. The state must arrive at the header.
#[test]
fn shuni02_08_continue_path_carries_its_transfer_into_the_back_edge() {
    adjudicate(
        "shuni02_08",
        r#"دالة ف(س: منطقي) -> عدد {
    متغير أ = "نص";
    طالما (1 == 1) {
        متغير ب = أ;
        اذا (س) { اكمل; }
    }
    رجع 0
}
"#,
        false,
    );
}

// ── The gate must not be weakened ───────────────────────────────────

/// `ownsec_10` (`sh_ownsec_01_adversarial`) and the pinned `--arena` side of
/// `tests/ownership_loop_move.rs`: a transfer of an outer value in a body whose
/// back edge cannot be proven unreachable stays rejected. Precision is not
/// bought here by guessing reachability.
#[test]
fn shuni02_09_pinned_transfer_of_an_outer_value_in_a_body_stays_rejected() {
    adjudicate(
        "shuni02_09",
        r#"دالة ف() -> عدد {
    متغير س = "نص";
    طالما (1 == 1) { متغير ص = س; اكسر }
    رجع 0
}
"#,
        false,
    );
}

/// The pinned acceptance side of `tests/ownership_loop_move.rs`: a local created
/// inside the body owns a fresh value every iteration, so moving it is valid.
#[test]
fn shuni02_10_body_local_transfer_then_break_stays_accepted() {
    adjudicate(
        "shuni02_10",
        r#"دالة ف() -> عدد {
    طالما (1 == 1) { متغير س = "نص"; متغير ص = س; اكسر }
    رجع 0
}
"#,
        true,
    );
}

/// The accumulate-in-a-loop pattern, re-initialized before the transfer.
#[test]
fn shuni02_11_re_initialized_accumulator_stays_accepted() {
    adjudicate(
        "shuni02_11",
        r#"دالة ف() -> عدد {
    متغير مجموع = ""
    متغير س = "نص"
    طالما (1 == 1) { مجموع = مجموع + س; اكسر }
    رجع 0
}
"#,
        true,
    );
}

/// The unsafe shape from the surface probe must still be refused end-to-end, on
/// both real CLI routes, with no executable. Fixing the sequential walk may not
/// buy acceptance here.
#[test]
fn shuni02_14_reuse_after_break_is_still_refused_end_to_end() {
    const SOURCE: &str = r#"دالة ف(س: منطقي) -> نص {
    متغير أ = "نص";
    متغير ب = أ;
    طالما (س) { أ = "جديد"; }
    رجع أ
}
دالة رئيسية() -> عدد {
    متغير ج = ف(صحيح);
    اطبع_نص(ج);
    رجع 0
}
"#;
    let (legacy_ok, legacy_log, _) = route("reuse-legacy", SOURCE, false);
    let (arena_ok, arena_log, _) = route("reuse-arena", SOURCE, true);
    eprintln!(
        "[shuni02_14] legacy={legacy_ok} arena={arena_ok}\n  legacy log:\n{legacy_log}\n  arena log:\n{arena_log}"
    );
    assert!(
        !arena_ok,
        "arena route accepted reuse of a moved value after a loop"
    );
    assert!(
        !legacy_ok,
        "legacy route accepted reuse of a moved value after a loop"
    );
}

/// A working program that breaks out of a loop must compile and run on both
/// routes, with identical stdout. Refusing it would be the defect.
#[test]
fn shuni02_15_breaking_loop_program_runs_on_both_routes() {
    const SOURCE: &str = r#"دالة ف(س: منطقي) -> نص {
    متغير ج = "نص";
    طالما (صحيح) {
        ج = "آخر";
        اكسر;
    }
    رجع ج
}
دالة رئيسية() -> عدد {
    اطبع_نص(ف(صحيح));
    اطبع_نص(ف(لا));
    رجع 0
}
"#;
    let (legacy_ok, legacy_log, legacy_out) = route("break-legacy", SOURCE, false);
    let (arena_ok, arena_log, arena_out) = route("break-arena", SOURCE, true);
    eprintln!(
        "[shuni02_15] legacy={legacy_ok} arena={arena_ok}\n  legacy log:\n{legacy_log}\n  arena log:\n{arena_log}"
    );
    assert!(
        legacy_ok,
        "legacy route refused a working program:\n{legacy_log}"
    );
    assert!(
        arena_ok,
        "arena route refused a working program:\n{arena_log}"
    );
    assert_eq!(legacy_out.as_deref(), Some("آخر\nآخر\n"));
    assert_eq!(
        legacy_out, arena_out,
        "routes disagree at runtime; legacy log:\n{legacy_log}\narena log:\n{arena_log}"
    );
}

// ── End-to-end witness on the real CLI routes ───────────────────────

use std::fs;
use std::process::Command;

fn route(dir_name: &str, source: &str, arena: bool) -> (bool, String, Option<String>) {
    let exe = env!("CARGO_BIN_EXE_shahin");
    let dir = std::env::temp_dir().join(format!(
        "shahin-shuni02-{}-{}",
        std::process::id(),
        dir_name
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    fs::write(dir.join("main.sha"), source).expect("write source");

    let mut cmd = Command::new(exe);
    cmd.current_dir(&dir).arg("main.sha");
    if arena {
        cmd.arg("--arena");
    }
    let out = cmd.output().expect("spawn compiler");
    let mut log = String::from_utf8_lossy(&out.stdout).into_owned();
    log.push_str(&String::from_utf8_lossy(&out.stderr));

    let built = dir.join("output.exe");
    if !out.status.success() || !built.exists() {
        return (false, log, None);
    }
    let stored = dir.join(format!("run_{dir_name}.exe"));
    fs::copy(&built, &stored).expect("copy executable");
    let ran = Command::new(&stored).output().expect("spawn program");
    let program_stdout = String::from_utf8_lossy(&ran.stdout).replace("\r\n", "\n");
    (ran.status.success(), log, Some(program_stdout))
}
