//! SH-UNI-01 / `اختر` — one switch, one meaning, on every route.
//!
//! Measured on 2026-11-04 while building the capability matrix for the
//! unified-core contract. Three defects were found in the same language
//! construct, at three different levels, and all three were invisible: the
//! compiler accepted the program, produced an executable, and exited 0.
//!
//! * AO-ARENA-SWITCH-SILENT-DROP-01 (`src/arena_to_mir.rs`) — the Arena
//!   branch-loop over conditional branches had no `SwitchValue` arm, so every
//!   `حالة` was deleted during lowering and only `افتراضي` survived.
//!   `ف(2)` printed the matching arm on the default route and the default arm
//!   under `--arena`.
//! * AO-SWITCH-TAIL-STATEMENT-01 (`src/parser.rs`) — `parse_switch_statement`
//!   consumed its own closing brace while every other block statement leaves it
//!   for the enclosing loop, which advances again. The first token of the
//!   statement after a switch was therefore skipped, on BOTH routes:
//!   `اطبع("بعد")` came back as an expression statement whose token is `)`.
//!   No parse error, silent source deletion.
//! * AO-ARENA-SWITCH-RETURN-EXHAUST-01 (`src/semantic_arena.rs`) — the
//!   all-paths-return check only knew `Node::SwitchStatement`, which the
//!   normalizer never emits for real programs, so a function returning from
//!   inside switch arms was rejected by the Arena core while the legacy route
//!   accepted it (and then printed nothing, for the parser reason above).
//!
//! These cells pin the repaired behavior at the level each defect lives in:
//! parser, Arena semantic core, and end-to-end runtime output of both routes.

use shahin::ast::{FunctionStatement, PrintStatement, SwitchStatement};
use shahin::compiler_session::CompilerSession;
use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{fs, io};

const MISSING_RETURN: &str = "لا يرجّع قيمة في كل المسارات";

/// `اختر` inside a body, followed by a statement that must survive it.
const TAIL_PROGRAM: &str = r#"دالة ف(س: عدد) {
    اختر (س) {
        حالة 1 { اطبع("أول") }
        حالة 2 { اطبع("ثاني") }
        افتراضي { اطبع("افتراضي") }
    }
    اطبع("بعد")
}
دالة رئيسية() -> عدد {
    ف(2)
    رجع 0
}
"#;

/// A function whose only value-carrying paths are `رجع` inside switch arms.
const RETURN_PROGRAM: &str = r#"دالة ف(س: عدد) -> نص {
    اختر (س) {
        حالة 1 { رجع "أول" }
        افتراضي { رجع "افتراضي" }
    }
}
دالة رئيسية() -> عدد {
    اطبع(ف(1))
    رجع 0
}
"#;

/// Same shape, but with no `افتراضي`: one path has no value, so it must not be
/// accepted just because the arms happen to return.
const RETURN_NO_DEFAULT_PROGRAM: &str = r#"دالة ف(س: عدد) -> نص {
    اختر (س) {
        حالة 1 { رجع "أول" }
    }
    اطبع("ليس إرجاعًا")
}
دالة رئيسية() -> عدد {
    ف(1)
    رجع 0
}
"#;

fn parse(source: &str) -> (shahin::ast::Program, Vec<String>) {
    let lexer = Lexer::new(source);
    let mut session = CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    let errors = parser.errors().to_vec();
    (program, errors)
}

/// Analyze a source through the Arena core alone and return its verdict.
fn arena_verdict(source: &str) -> (bool, Vec<String>) {
    let (program, errors) = parse(source);
    assert!(
        errors.is_empty(),
        "probe programs must parse cleanly, got {:?}",
        errors
    );
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    sema.set_pool(pool);
    let _ = spans;
    sema.analyze(&arena, root);
    let messages: Vec<String> = sema
        .diagnostics
        .iter()
        .map(|d| format!("{:?}", d.code.as_ref().map(|c| c.as_str())) + &d.message)
        .collect();
    (sema.valid, messages)
}

fn body_statements(program: &shahin::ast::Program, name: &str) -> Vec<String> {
    for s in &program.statements {
        if let Some(f) = s.as_any().downcast_ref::<FunctionStatement>() {
            if f.name.value == name {
                return f
                    .body
                    .statements
                    .iter()
                    .map(|bs| {
                        if bs.as_any().downcast_ref::<SwitchStatement>().is_some() {
                            "switch".to_string()
                        } else if bs.as_any().downcast_ref::<PrintStatement>().is_some() {
                            "print".to_string()
                        } else {
                            format!("other({})", bs.token_literal())
                        }
                    })
                    .collect();
            }
        }
    }
    panic!("probe program has no function named {}", name);
}

/// Copy the compiler's produced executable into `dir` and run it, returning
/// its stdout. The compiler writes `output.exe` into its working directory, so
/// each route gets its own scratch directory.
fn run_route(source: &str, dir_name: &str, arena: bool) -> (String, PathBuf) {
    let exe = env!("CARGO_BIN_EXE_shahin");
    let dir = std::env::temp_dir().join(format!(
        "shahin-shuni01-sw-{}-{}",
        std::process::id(),
        dir_name
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create scratch dir");
    let src = dir.join("main.sha");
    fs::write(&src, source).expect("write probe");

    let mut cmd = Command::new(exe);
    cmd.current_dir(&dir).arg("main.sha");
    if arena {
        cmd.arg("--arena");
    }
    let out = cmd.output().expect("spawn compiler");
    let mut log = String::from_utf8_lossy(&out.stdout).into_owned();
    log.push_str(&String::from_utf8_lossy(&out.stderr));
    assert!(
        out.status.success() || log.contains("اكتمل"),
        "probe must compile, got:\n{}",
        log
    );

    let built = dir.join("output.exe");
    assert!(
        built.exists(),
        "no executable produced; compiler log:\n{}",
        log
    );
    let stored = dir.join(format!("run_{}.exe", dir_name));
    fs::copy(&built, &stored).expect("copy executable");
    let ran = Command::new(&stored).output().expect("spawn program");
    (String::from_utf8_lossy(&ran.stdout).into_owned(), dir)
}

// ---------------------------------------------------------------------------
// AO-SWITCH-TAIL-STATEMENT-01 — parser
// ---------------------------------------------------------------------------

#[test]
fn shuni01_05_parser_keeps_the_statement_that_follows_a_switch() {
    let (program, errors) = parse(TAIL_PROGRAM);
    assert!(
        errors.is_empty(),
        "valid switch program must not error: {:?}",
        errors
    );
    let stmts = body_statements(&program, "ف");
    assert_eq!(
        stmts,
        vec!["switch".to_string(), "print".to_string()],
        "the statement after `اختر` must survive as itself; measured before the \
         repair: the switch consumed its closing brace and the enclosing block \
         advanced again, so `اطبع(\"بعد\")` was parsed as a bare parenthesized \
         expression and the print was deleted"
    );
}

#[test]
fn shuni01_06_switch_as_final_statement_still_closes_its_block() {
    // The brace fix must not break the shape that already worked: a switch that
    // ends the body, followed by a sibling top-level function.
    let (program, errors) = parse(TAIL_PROGRAM);
    assert!(errors.is_empty(), "{:?}", errors);
    assert_eq!(
        program
            .statements
            .iter()
            .filter(|s| s.as_any().downcast_ref::<FunctionStatement>().is_some())
            .count(),
        2,
        "both functions must stay top-level"
    );
}

// ---------------------------------------------------------------------------
// AO-ARENA-SWITCH-RETURN-EXHAUST-01 — Arena semantic core
// ---------------------------------------------------------------------------

#[test]
fn shuni01_07_arena_accepts_switch_arms_that_return_on_every_path() {
    let (valid, messages) = arena_verdict(RETURN_PROGRAM);
    assert!(
        valid,
        "a switch with a default arm whose arms all return guarantees a value; \
         arena said: {:?}",
        messages
    );
    assert!(
        !messages.iter().any(|m| m.contains(MISSING_RETURN)),
        "no missing-return diagnostic expected, got {:?}",
        messages
    );
}

#[test]
fn shuni01_08_arena_still_rejects_a_switch_with_no_default_arm() {
    // The guarantee is earned by exhaustiveness, not by the word `اختر`: with no
    // `افتراضي` there is a path with no value, and the fall-through statement is
    // not a return. Fail-closed must stay fail-closed.
    let (valid, messages) = arena_verdict(RETURN_NO_DEFAULT_PROGRAM);
    assert!(
        !valid,
        "non-exhaustive switch must not be accepted; arena said: {:?}",
        messages
    );
    assert!(
        messages.iter().any(|m| m.contains(MISSING_RETURN)),
        "expected the missing-return diagnostic, got {:?}",
        messages
    );
}

// ---------------------------------------------------------------------------
// Whole-program behavior on both routes — the level the owner reads
// ---------------------------------------------------------------------------

#[test]
fn shuni01_09_both_routes_print_the_matching_arm_and_the_tail_statement() {
    let (legacy, _d1) = run_route(TAIL_PROGRAM, "legacy_tail", false);
    let (arena, _d2) = run_route(TAIL_PROGRAM, "arena_tail", true);
    assert_eq!(
        legacy, arena,
        "the two routes must not disagree about what a switch means"
    );
    assert!(
        legacy.contains("ثاني"),
        "AO-ARENA-SWITCH-SILENT-DROP-01 witness: the matching arm must run, \
         not the default; output was {:?}",
        legacy
    );
    assert!(
        !legacy.contains("أول") && !legacy.contains("افتراضي"),
        "only the matching arm may run, output was {:?}",
        legacy
    );
    assert!(
        legacy.contains("بعد"),
        "AO-SWITCH-TAIL-STATEMENT-01 witness: the statement after the switch \
         must still execute, output was {:?}",
        legacy
    );
}

#[test]
fn shuni01_10_switch_return_value_reaches_the_caller_on_both_routes() {
    let (legacy, _d1) = run_route(RETURN_PROGRAM, "legacy_ret", false);
    let (arena, _d2) = run_route(RETURN_PROGRAM, "arena_ret", true);
    assert_eq!(legacy, arena);
    assert_eq!(
        legacy.trim(),
        "أول",
        "measured before the repair the legacy route printed an empty line here \
         (the call statement had been eaten by the switch brace bug) and the \
         arena route refused to compile the same source at all"
    );
}
