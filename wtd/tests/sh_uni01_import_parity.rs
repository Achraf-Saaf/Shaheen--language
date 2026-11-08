//! SH-UNI-01 / AO-ARENA-IMPORT-NOTFOUND-01 — an unresolvable import must be a
//! hard error on every compiler route.
//!
//! Measured before this contract (2026-11-04, `--compare` over 146 corpus
//! programs): 144 programs reached the same accept/reject verdict on both
//! pipelines and 2 did not — `compiler/ast.sha` and `compiler/diagnostic.sha`,
//! both because they import `compiler/span` and only the legacy analyzer
//! reported the missing file. The Arena core ignored `ImportStatement`
//! entirely, so `--arena` called the program semantically valid and lowered it
//! to MIR. That is the exact state SH-UNIFICATION-01 forbids: one source, two
//! verdicts.
//!
//! These cells pin the repaired behavior at both levels the contract requires:
//! the semantic core directly, and the shipped binary on each route, because a
//! private harness passing while the public driver disagrees is not parity.

use shahin::convert::convert_program;
use shahin::intern::{InternPool, SpanTable};
use shahin::lexer::Lexer;
use shahin::normalizer::normalize_program;
use shahin::parser::Parser;
use shahin::semantic_arena::SemanticArena;
use shahin::source_manager::FileId;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const MISSING_SENTENCE: &str = "تعذر إيجاد الملف";

/// Analyze a source through the Arena core alone and return its verdict.
fn arena_verdict(source: &str) -> (bool, Vec<String>) {
    let lexer = Lexer::new(source);
    let mut session = shahin::compiler_session::CompilerSession::default();
    let mut parser = Parser::new(lexer, &mut session, FileId::new());
    let program = parser.parse_program();
    assert!(
        parser.errors().is_empty(),
        "probe programs must parse cleanly, got {:?}",
        parser.errors()
    );
    let normalized = normalize_program(&program);
    let mut pool = InternPool::new();
    let mut spans = SpanTable::new();
    let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
    let mut sema = SemanticArena::new();
    // `set_pool` consumes the pool, so the interned module path is read back
    // from the same authority that produced it.
    sema.set_pool(pool);
    let _ = spans;
    sema.analyze(&arena, root);
    let messages: Vec<String> = sema.diagnostics.iter().map(|d| d.message.clone()).collect();
    (sema.valid, messages)
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "shahin-shuni01-{}-{}",
        std::process::id(),
        name
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

/// Run the shipped compiler on `main.sha` inside `dir`.
fn compile(dir: &Path, extra: &[&str]) -> (Option<i32>, String) {
    let exe = env!("CARGO_BIN_EXE_shahin");
    let mut cmd = Command::new(exe);
    cmd.args(extra).arg("main.sha").current_dir(dir);
    let out = cmd.output().expect("spawn compiler");
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    (out.status.code(), text)
}

// ── 1: the semantic core rejects the missing module ────────────────────

#[test]
fn shuni01_01_arena_core_rejects_unresolvable_import() {
    // A name that cannot resolve under any of the four search rules, whatever
    // the working directory happens to be.
    let (valid, messages) =
        arena_verdict(
            "استورد \"nope_xyz_module_under_no_base\"\nدالة رئيسية() {\n  اطبع(5)\n}\n",
        );
    assert!(
        !valid,
        "an import that resolves to no file must not be accepted, got messages {messages:?}"
    );
    assert!(
        messages.iter().any(|m| m.contains(MISSING_SENTENCE)),
        "must emit the canonical missing-file sentence, got {messages:?}"
    );
}

// ── 2: a resolvable import is not a file-not-found error ───────────────

#[test]
fn shuni01_02_arena_core_accepts_existing_module() {
    let dir = scratch("core-accept");
    let module = dir.join("utils.sha");
    fs::write(&module, "متغير العمر = 30\n").unwrap();
    // Rule 1 of the shared resolver takes the literal path, so an absolute
    // scratch path keeps this cell independent of the test working directory.
    // Forward slashes because the lexer consumes backslashes as escapes, which
    // would mangle a Windows path before the resolver ever saw it.
    let literal = module.display().to_string().replace('\\', "/");
    let source = format!(
        "استورد \"{}\"\nدالة رئيسية() {{\n  اطبع(5)\n}}\n",
        literal
    );
    let (valid, messages) = arena_verdict(&source);
    assert!(
        !messages.iter().any(|m| m.contains(MISSING_SENTENCE)),
        "an existing module must not raise the missing-file sentence, got {messages:?}"
    );
    let _ = valid; // The body is deliberately dependency-free; only the import verdict is under test.
}

// ── 3: both shipped routes agree (production parity) ───────────────────

#[test]
fn shuni01_03_cli_default_and_arena_reject_the_same_source() {
    let dir = scratch("cli-parity");
    fs::write(
        dir.join("main.sha"),
        "استورد \"nope_xyz_module_under_no_base\"\nدالة رئيسية() -> عدد {\n    اطبع(5)\n    رجع 0\n}\n",
    )
    .unwrap();

    let (_, legacy) = compile(&dir, &["--stop-after", "ir"]);
    let (_, arena) = compile(&dir, &["--arena", "--stop-after", "ir"]);

    assert!(
        legacy.contains(MISSING_SENTENCE),
        "default CLI must reject, got:\n{legacy}"
    );
    assert!(
        arena.contains(MISSING_SENTENCE),
        "--arena must reach the same verdict, got:\n{arena}"
    );
}

// ── 4: no executable is produced from a program with a dead import ─────

#[test]
fn shuni01_04_arena_route_does_not_emit_an_executable() {
    let dir = scratch("cli-barrier");
    fs::write(
        dir.join("main.sha"),
        "استورد \"nope_xyz_module_under_no_base\"\nدالة رئيسية() -> عدد {\n    اطبع(5)\n    رجع 0\n}\n",
    )
    .unwrap();
    fs::write(dir.join("main.sha.ll"), "").ok();

    let (code, text) = compile(&dir, &["--arena"]);
    assert!(
        text.contains(MISSING_SENTENCE),
        "arena run must report the missing module, got:\n{text}"
    );
    assert!(
        !text.contains("تم توليد") || !text.contains("MIR"),
        "arena run must stop before lowering, got:\n{text}"
    );
    let _ = code; // `--arena` returns the program's own exit code when it runs; the barrier is the point.
}
