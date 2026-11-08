//! SH-UNIFICATION-01 / branch-join ownership flow.
//!
//! Independent, bounded track for the control-flow gap recorded in the owner's
//! ownership audit. Nothing here edits the shared production files: these cells
//! state the REQUIRED semantics of the unified core for `اذا` / `اختر` / `طابق`
//! branch joins, so the repair is adjudicated against a fixed contract instead
//! of against whichever engine happens to answer today.
//!
//! Measured surface (2026-11-04), which narrows where the real defect lives:
//!
//! * The legacy AST has no if *statement*: `اذا` parses as `IfExpression`
//!   (`src/parser.rs:1319`), and `normalize_program` rewrites `IfExpression`,
//!   `IfLetExpression`, `MatchExpression` and `SwitchStatement` all into
//!   `ConditionalExpression` (`src/normalizer.rs:17,67,104,124`, plus the
//!   statement wrapper at `:311`). `src/convert.rs` never allocates
//!   `Node::IfStatement`. So the live Arena node for every branch a real
//!   program can write is `Node::ConditionalExpression`.
//! * `OwnershipPass::visit_conditional_expression` already has the R7
//!   path-sensitive join (restore the pre-state per branch, union moves,
//!   intersect borrows, include the pre-state when there is no default).
//!   `visit_if_statement` / `visit_if_expression` walk sequentially; the shape
//!   cell below measures whether they are live or dead surface.
//! * The join has no notion of divergence: a branch that moves a value and
//!   then `رجع` leaves the function, yet its move still contributes to the
//!   state seen by the code after the branch. That is a false reject on the
//!   only path that reaches that code. The legacy route is wrong in the other
//!   direction (`src/semantic/mod.rs:7897` restores the pre-state when there is
//!   no else, so a move inside an `اذا` without `والا` disappears entirely — an
//!   unsound accept).
//!
//! Required contract, from the frozen ownership spec and the unified-core
//! contract:
//!
//! 1. Each branch is analyzed from the same pre-branch state.
//! 2. At the join, a value moved along ANY *reachable* path is moved.
//! 3. When no default arm exists, the "branch not taken" path is reachable and
//!    is part of the join.
//! 4. A branch that diverges (returns on every path of its body) is NOT
//!    reachable at the join and contributes nothing.
//! 5. Neither exclusion may weaken the gate: an unsafe program still rejects.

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
        PathBuf::from("branch_join.sha"),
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

/// Run the Arena semantic core plus the ownership pass exactly the way the
/// `--arena` CLI route does (`src/main.rs:1226` onward), and return the verdict
/// with the diagnostics that produced it.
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

/// The legacy route's verdict, for divergence attribution only. These cells
/// assert the Arena (unified-core candidate) contract; the legacy answer is
/// printed so a disagreement stays visible instead of being quietly adopted.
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

// ── Surface instrument ─────────────────────────────────────────────

/// Which Arena node kinds does a branch program actually produce? This is the
/// measurement that decides whether the sequential `visit_if_statement` /
/// `visit_if_expression` arms are live defects or dead surface.
#[test]
fn shuni01_20_branch_surface_is_conditional_expression() {
    const SOURCE: &str = r#"دالة ف(س: منطقي) -> نص {
    اذا (س) { رجع "أ"; }
    غير_اذا (س) { رجع "ب"; }
    والا { رجع "ج"; }
}
"#;
    let (arena, _root, _pool, _spans) = parse_to_arena(SOURCE);

    let mut kinds: Vec<String> = Vec::new();
    for (_id, node) in arena.iter() {
        let name = match node {
            Node::IfStatement { .. } => "If",
            Node::IfExpression { .. } => "IfExpr",
            Node::MatchExpression { .. } => "Match",
            Node::SwitchStatement { .. } => "Switch",
            Node::ConditionalExpression { .. } => "Conditional",
            _ => continue,
        };
        if !kinds.contains(&name.to_string()) {
            kinds.push(name.to_string());
        }
    }
    kinds.sort();
    eprintln!("[shuni01_20] live branch node kinds: {kinds:?}");
    assert_eq!(
        kinds,
        vec!["Conditional".to_string()],
        "the branch surface changed; re-adjudicate which OwnershipPass arms are live"
    );
}

// ── The gate must not loosen ───────────────────────────────────────
//
// `متغير ب = أ;` is the move. `اطبع_نص` measured as a non-consuming call on
// the CLI route, so every cell below uses an assignment move.

/// A value moved inside an `اذا` without `والا` is still moved on the path that
/// took the branch, so the use after the branch is a use-after-move.
#[test]
fn shuni01_21_move_in_no_else_branch_is_visible_after_the_branch() {
    const SOURCE: &str = r#"دالة ف(س: منطقي) {
    متغير أ = "نص";
    اذا (س) { متغير ب = أ; }
    متغير ج = أ;
}
"#;
    adjudicate("no-else move", SOURCE, false);
}

/// A value moved in one arm and used after an exhaustive branch is a
/// use-after-move even though the other arm never touches it.
#[test]
fn shuni01_22_move_conflict_across_arms_is_rejected() {
    const SOURCE: &str = r#"دالة ف(س: منطقي) {
    متغير أ = "نص";
    اذا (س) { متغير ب = أ; }
    والا { }
    متغير ج = أ;
}
"#;
    adjudicate("arm move conflict", SOURCE, false);
}

/// Same conflict written with `اختر`: the arm that moves is part of the join as
/// long as it does not diverge.
#[test]
fn shuni01_23_switch_arm_move_is_visible_after_the_switch() {
    const SOURCE: &str = r#"دالة ف(ن: عدد) {
    متغير أ = "نص";
    اختر (ن) {
        حالة 1 { متغير ب = أ; }
        افتراضي { }
    }
    متغير ج = أ;
}
"#;
    adjudicate("switch arm move", SOURCE, false);
}

/// A move in one arm must not be masked by the other arm re-initializing the
/// same variable: the moved-along-one-path value is still moved at the join.
#[test]
fn shuni01_24_reinitializing_in_the_other_arm_does_not_undo_the_move() {
    const SOURCE: &str = r#"دالة ف(س: منطقي) {
    متغير أ = "نص";
    اذا (س) { متغير ب = أ; }
    والا { أ = "جديد"; }
    متغير ج = أ;
}
"#;
    adjudicate("cross-arm re-init masking", SOURCE, false);
}

// ── Precision the join owes the programmer ─────────────────────────

/// Analyzing the `والا` arm from the pre-branch state: a move along the `اذا`
/// path must not make the same value look already-moved inside the other arm.
#[test]
fn shuni01_25_each_branch_is_analyzed_from_the_pre_branch_state() {
    const SOURCE: &str = r#"دالة ف(س: منطقي) {
    متغير أ = "نص";
    اذا (س) { متغير ب = أ; }
    والا { متغير ج = أ; }
}
"#;
    adjudicate("branch independence", SOURCE, true);
}

/// A branch that returns on every path of its body leaves the function: the
/// code after the branch is reachable only through the path that did not move
/// the value, so it must be accepted.
#[test]
fn shuni01_26_terminating_branch_is_excluded_from_the_join() {
    const SOURCE: &str = r#"دالة ف(س: منطقي) -> نص {
    متغير أ = "نص";
    اذا (س) { متغير ب = أ; رجع "اخذ"; }
    والا { }
    رجع أ;
}
"#;
    adjudicate("terminating branch", SOURCE, true);
}

/// The same exclusion for `اختر`: a `حالة` that moves and returns cannot fall
/// through, so only the non-moving arms reach the code after the switch.
#[test]
fn shuni01_27_terminating_switch_arm_is_excluded_from_the_join() {
    const SOURCE: &str = r#"دالة ف(ن: عدد) -> نص {
    متغير أ = "نص";
    اختر (ن) {
        حالة 1 { متغير ب = أ; رجع "اخذ"; }
        افتراضي { }
    }
    رجع أ;
}
"#;
    adjudicate("terminating switch arm", SOURCE, true);
}

/// Every path diverges: nothing follows the branch, so the moves inside the
/// arms have no fall-through state to pollute.
#[test]
fn shuni01_28_diverging_arms_leave_no_fallthrough_state() {
    const SOURCE: &str = r#"دالة ف(س: منطقي) -> نص {
    متغير أ = "نص";
    اذا (س) { متغير ب = أ; رجع "أ"; }
    والا { متغير ج = أ; رجع "ب"; }
}
"#;
    adjudicate("all arms diverge", SOURCE, true);
}

// ── End-to-end witnesses on the real CLI routes ────────────────────
//
// The ownership pass is not the last decision point: `ownership_gate` re-checks
// the emitted MIR. These cells prove the repaired verdict actually reaches an
// executable (and that the unsafe shape is still refused) instead of being a
// pass-local opinion.

use std::fs;
use std::process::Command;

fn route(dir_name: &str, source: &str, arena: bool) -> (bool, String, Option<String>) {
    let exe = env!("CARGO_BIN_EXE_shahin");
    let dir = std::env::temp_dir().join(format!(
        "shahin-shuni01-bj-{}-{}",
        std::process::id(),
        dir_name
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create scratch dir");
    fs::write(dir.join("main.sha"), source).expect("write probe");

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
    let program_stdout = String::from_utf8_lossy(&ran.stdout)
        // The runtime emits CRLF on Windows; the G3 harness compares normalized
        // stdout, and so do these cells.
        .replace("\r\n", "\n");
    (
        ran.status.success(),
        log,
        Some(program_stdout),
    )
}

/// The shape that AO-BRANCH-JOIN-01 false-rejected on the Arena route: the
/// `اذا` arm moves the string and then returns, so the `رجع أ` after the branch
/// is only reachable through the path that never moved it.
#[test]
fn shuni01_29_terminating_branch_program_runs_on_both_routes() {
    const SOURCE: &str = r#"دالة ف(س: منطقي) -> نص {
    متغير أ = "نص";
    اذا (س) { متغير ب = أ; رجع "اخذ"; }
    والا { }
    رجع أ;
}
دالة رئيسية() -> عدد {
    اطبع_نص(ف(صحيح));
    اطبع_نص(ف(لا));
    رجع 0
}
"#;
    let (legacy_ok, legacy_log, legacy_out) = route("term-legacy", SOURCE, false);
    let (arena_ok, arena_log, arena_out) = route("term-arena", SOURCE, true);
    assert!(legacy_ok, "legacy route failed:\n{legacy_log}");
    assert!(arena_ok, "arena route failed:\n{arena_log}");
    assert_eq!(legacy_out.as_deref(), Some("اخذ\nنص\n"));
    assert_eq!(
        legacy_out, arena_out,
        "routes disagree at runtime; legacy log:\n{legacy_log}\narena log:\n{arena_log}"
    );
}

/// The unsafe shape must still be refused end-to-end, by both routes, with no
/// executable produced. Repairing the join may not buy acceptance here.
#[test]
fn shuni01_30_branch_move_use_after_is_still_refused_end_to_end() {
    const SOURCE: &str = r#"دالة ف(س: منطقي) {
    متغير أ = "نص";
    اذا (س) { متغير ب = أ; }
    والا { }
    اطبع_نص(أ);
}
دالة رئيسية() -> عدد {
    ف(صحيح);
    رجع 0
}
"#;
    let (legacy_ok, legacy_log, _) = route("uam-legacy", SOURCE, false);
    let (arena_ok, arena_log, _) = route("uam-arena", SOURCE, true);
    assert!(
        !legacy_ok,
        "legacy route accepted a use-after-move:\n{legacy_log}"
    );
    assert!(
        !arena_ok,
        "arena route accepted a use-after-move:\n{arena_log}"
    );
}
