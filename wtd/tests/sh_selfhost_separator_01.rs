// SH-SELFHOST-SEPARATOR-01 — block-terminated statements need no separator.
//
// Measured pre-state (2026-12-11): `compiler/lexer.sha` was rejected by the
// current host parser with five `E10005` "missing statement separator"
// diagnostics, all of them false positives:
//
//   * four sites were `إذا ... { اكسر }` (a block-terminated expression
//     statement) followed by `*س = ...`, which CONTRACT-134 reported even
//     though a `*` can never continue a `}`;
//   * two sites were a real `س_بعد = ...` assignment followed by `*س = ...`
//     on the next line, which is genuinely ambiguous and keeps `E10005`.
//
// This file pins both sides: the false-positive class must compile on BOTH
// routes, and the true witness of CONTRACT-134 must still be reported with its
// real source position. It also parses the two production self-host inputs so
// the drift cannot silently return.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn exe() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_shahin"))
}

fn manifest_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn cell_dir(cell: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("sh_selfhost_separator_01")
        .join(cell);
    fs::create_dir_all(&dir).expect("create fixture dir");
    dir
}

struct Run {
    exit: i32,
    log: String,
}

fn log_of(output: &std::process::Output) -> String {
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// Run a tiny inline program through the real binary in the requested route.
fn run_source(cell: &str, code: &str, arena: bool) -> Run {
    let dir = cell_dir(cell);
    let src = dir.join("input.sha");
    fs::write(&src, code).expect("write fixture");

    let mut cmd = Command::new(exe());
    cmd.arg("--stop-after").arg("mir");
    if arena {
        cmd.arg("--arena");
    }
    // The machine default TEMP (`the system temp dir`) is not writable; pin it to the cell.
    let output = cmd
        .current_dir(&dir)
        .env("TEMP", &dir)
        .env("TMP", &dir)
        .arg("input.sha")
        .output()
        .expect("run shahin");

    Run {
        exit: output.status.code().unwrap_or(-1),
        log: log_of(&output),
    }
}

/// Run one of the production self-host files from the repo root so that its
/// `استورد` paths resolve exactly as they do for the real build.
fn run_repo_file(cell: &str, relative: &str, arena: bool) -> Run {
    let dir = cell_dir(cell);
    let mut cmd = Command::new(exe());
    cmd.arg("--stop-after").arg("mir");
    if arena {
        cmd.arg("--arena");
    }
    let output = cmd
        .current_dir(manifest_dir())
        .env("TEMP", &dir)
        .env("TMP", &dir)
        .arg(relative)
        .output()
        .expect("run shahin");

    Run {
        exit: output.status.code().unwrap_or(-1),
        log: log_of(&output),
    }
}

fn assert_parses(run: &Run, label: &str) {
    assert!(
        !run.log.contains("[PARSE]"),
        "{label}: parser refused a legal program:\n{}",
        run.log
    );
    assert!(
        !run.log.contains("E10005"),
        "{label}: false missing-separator diagnostic:\n{}",
        run.log
    );
    assert!(
        !run.log.contains("panicked"),
        "{label}: compiler panicked:\n{}",
        run.log
    );
    assert_eq!(run.exit, 0, "{label}: expected a clean MIR stage:\n{}", run.log);
}

// ── fixtures ─────────────────────────────────────────────────────────────

const IF_BLOCK_THEN_STORE: &str = "دالة ف(س: &متحرك عدد) -> عدد {\n    إذا صحيح { *س = 1; }\n    *س = 2;\n    أرجع *س\n}\nدالة رئيسية() -> عدد {\n    متغير ع = 0\n    ف(&متحرك ع)\n    أرجع ع\n}\n";

const WHILE_IF_THEN_STORE: &str = "دالة ف(س: &متحرك عدد) -> عدد {\n    متغير ع = 0\n    بينما ع < 3 {\n        إذا ع == 1 { اكسر }\n        *س = ع;\n        ع = ع + 1\n    }\n    أرجع *س\n}\nدالة رئيسية() -> عدد { متغير ع = 0; ف(&متحرك ع); أرجع ع }\n";

const IF_ELSE_THEN_STORE: &str = "دالة ف(س: &متحرك عدد) -> عدد {\n    إذا صحيح { *س = 1; } والا { *س = 2; }\n    *س = 3;\n    أرجع *س\n}\nدالة رئيسية() -> عدد { متغير ع = 0; ف(&متحرك ع); أرجع ع }\n";

/// CONTRACT-134's real witness: the second store is genuinely swallowed.
const TWO_STORES_NO_SEPARATOR: &str = "دالة ف(س: &متحرك عدد) -> عدد {\n    *س = 3\n    *س = 4\n    أرجع *س\n}\nدالة رئيسية() -> عدد { متغير ع = 0; ف(&متحرك ع); أرجع ع }\n";

/// The exact shape repaired in `compiler/lexer.sha`: an assignment statement
/// followed by a deref store. This must stay red — the `*` could continue the
/// assignment as multiplication.
const ASSIGNMENT_THEN_STORE: &str = "دالة ف(س: &متحرك عدد) -> عدد {\n    متغير س_بعد = 0\n    س_بعد = 1\n    // تعليق\n    *س = س_بعد;\n    أرجع *س\n}\nدالة رئيسية() -> عدد { متغير ع = 0; ف(&متحرك ع); أرجع ع }\n";

// ── (1) block-terminated statement + deref store: LEGAL on both routes ───

#[test]
fn a1_if_block_then_store_is_legal_on_both_routes() {
    for arena in [false, true] {
        let r = run_source(
            &format!("a1_if_{}", if arena { "arena" } else { "legacy" }),
            IF_BLOCK_THEN_STORE,
            arena,
        );
        assert_parses(&r, if arena { "Arena" } else { "Legacy" });
    }
}

#[test]
fn a2_nested_if_inside_while_then_store_is_legal_on_both_routes() {
    for arena in [false, true] {
        let r = run_source(
            &format!("a2_while_{}", if arena { "arena" } else { "legacy" }),
            WHILE_IF_THEN_STORE,
            arena,
        );
        assert_parses(&r, "while/if");
    }
}

#[test]
fn a3_if_else_then_store_is_legal_on_both_routes() {
    for arena in [false, true] {
        let r = run_source(
            &format!("a3_else_{}", if arena { "arena" } else { "legacy" }),
            IF_ELSE_THEN_STORE,
            arena,
        );
        assert_parses(&r, "if/else");
    }
}

// ── (2) the true witness stays red, with its real position ───────────────

#[test]
fn a4_two_stores_without_separator_are_still_e10005_at_3_5() {
    for arena in [false, true] {
        let r = run_source(
            &format!("a4_still_red_{}", if arena { "arena" } else { "legacy" }),
            TWO_STORES_NO_SEPARATOR,
            arena,
        );
        assert!(
            r.log.contains("E10005"),
            "the swallowed store must still be reported:\n{}",
            r.log
        );
        assert!(
            r.log.contains(":3:5"),
            "the diagnostic must keep the REAL (line, column) of the second store (D-3):\n{}",
            r.log
        );
        assert_ne!(r.exit, 0, "a missing separator must not produce MIR");
    }
}

#[test]
fn a5_assignment_then_store_is_still_e10005_on_both_routes() {
    for arena in [false, true] {
        let r = run_source(
            &format!("a5_assign_{}", if arena { "arena" } else { "legacy" }),
            ASSIGNMENT_THEN_STORE,
            arena,
        );
        assert!(
            r.log.contains("E10005"),
            "an assignment followed by `*` remains ambiguous and must be reported:\n{}",
            r.log
        );
    }
}

// ── (3) production self-host inputs must parse on both routes ────────────

fn assert_self_host_parses(relative: &str) {
    assert!(
        manifest_dir().join(relative).is_file(),
        "missing production input {relative}"
    );
    for arena in [false, true] {
        let r = run_repo_file(
            &format!(
                "selfhost_{}_{}",
                Path::new(relative)
                    .file_stem()
                    .unwrap()
                    .to_string_lossy(),
                if arena { "arena" } else { "legacy" }
            ),
            relative,
            arena,
        );
        assert!(
            !r.log.contains("[PARSE]") && !r.log.contains("E10005"),
            "{relative} must parse cleanly on {}:\n{}",
            if arena { "Arena" } else { "Legacy" },
            r.log
        );
    }
}

#[test]
fn a6_self_host_lexer_parses_on_both_routes() {
    assert_self_host_parses("compiler/lexer.sha");
}

#[test]
fn a7_combined_self_host_parses_on_both_routes() {
    assert_self_host_parses("compiler/combined_self_host.sha");
}
