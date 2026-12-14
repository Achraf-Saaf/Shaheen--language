// AO-TOPLEVEL-INIT-NOT-EXECUTED-01 (#176) — program-level statements must run
// before a declared entry, in the entry's own scope.
//
// Measured before the repair (2026-11-09, `A:\wtd\test-tmp\p0176`):
//
// | fixture                                        | legacy        | arena          |
// | ---------------------------------------------- | ------------- | -------------- |
// | `ثابت ج = 3` + `دالة main` printing `ج`         | E20001 / 0    | 0 (silent)     |
// | `متغير ج = 3` + `دالة main` printing `ج`        | 0 (silent)    | 0 (silent)     |
// | script style (`ثابت ج = 3` with no main)        | 3             | 3              |
//
// Two separate roots, both closed here:
//   1. the legacy analyzer had no `ثابت` arm, so every read was "undefined"
//      (fixed by dispatching ConstStatement through the variable path);
//   2. both lowerers build an implicit `shahin_main` from program-level
//      statements, and an explicit user entry wins the entry slot — so the
//      statements were dropped in silence and the name read as 0. The legacy
//      lowerer additionally consumes the *raw* parsed program while both
//      analyzers consume `normalize_program`, so the rewrite has to be applied
//      on that input too (`normalizer::merge_entry_prologue_into`).
//
// What these cells pin: the value a program-level statement computes is the
// value the entry observes, on both routes; declarations stay at program level
// (a function declared after the entry is still callable); and script-style
// programs keep their shape.
//
// Contract for cross-function reads (decided 2026-12-10):
//   * A top-level `ثابت`/`متغير` whose initializer is a literal is a MODULE
//     CONSTANT. Every function may read it, on both routes. The self-host
//     compiler depends on this: its top-level token and priority tables are
//     literals read by parser functions. It is lowered as one literal copy per
//     reading function, so the value is identical everywhere.
//   * A top-level binding with a NON-literal initializer is entry-prologue
//     state only. Another function reading it stays fail-closed (E20001).
// The old cross-function cell expected a refusal; that assertion was written
// before the contract existed and is updated here on purpose. The fail-closed
// half is pinned by `non_literal_program_binding_stays_fail_closed`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const CONST_BEFORE_MAIN: &str = "ثابت ج = 3\n\nدالة main() -> عدد {\n    اطبع(ج)\n    ارجع 0\n}\n";

const VAR_BEFORE_MAIN: &str = "متغير ج = 3\n\nدالة main() -> عدد {\n    اطبع(ج)\n    ارجع 0\n}\n";

/// Declarations must not be swallowed by the prologue merge: the struct and
/// the helper are declared around the entry, and the entry uses both.
const DECLARATIONS_STAY_TOP_LEVEL: &str = "هيكل نقطة {\n    س: عدد,\n    ص: عدد\n}\n\nثابت ج = 4\n\nدالة مساعدة() -> عدد {\n    ارجع 10\n}\n\nدالة رئيسية() -> عدد {\n    متغير ن = نقطة { س: 1, ص: 2 }\n    اطبع(ن.س + مساعدة() + (ج - 10))\n    ارجع 0\n}\n";

const SCRIPT_STYLE_CONST: &str = "ثابت ج = 3\nاطبع(ج)\n";

/// Literal module constants are readable from every function. Both spellings
/// (`ثابت` and `متغير`) are module constants when the initializer is a literal;
/// the self-host tables use `متغير`, so that form is pinned too.
const CROSS_FUNCTION_READ: &str = "ثابت ج = 3\n\nدالة ف() -> عدد {\n    ارجع ج\n}\n\nدالة main() -> عدد {\n    اطبع(ف())\n    ارجع 0\n}\n";

const CROSS_FUNCTION_READ_VAR: &str = "متغير ج = 3\n\nدالة ف() -> عدد {\n    ارجع ج\n}\n\nدالة main() -> عدد {\n    اطبع(ف())\n    ارجع 0\n}\n";

/// The fail-closed half of the contract: a program-level binding computed at
/// run time belongs to the entry prologue, not to the module.
const NON_LITERAL_CROSS_FUNCTION_READ: &str = "متغير ج = طول_نص(\"abc\")\n\nدالة ف() -> عدد {\n    ارجع ج\n}\n\nدالة main() -> عدد {\n    اطبع(ف())\n    ارجع 0\n}\n";

fn workspace(dir: &Path, name: &str, source: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(&path, source).expect("write fixture");
    path
}

struct CompileOutput {
    code: Option<i32>,
    stdout: String,
    stderr: String,
}

fn compile(exe: &str, source: &Path, dir: &Path, arena: bool) -> CompileOutput {
    let mut cmd = Command::new(exe);
    if arena {
        cmd.arg("--arena");
    }
    cmd.arg(source)
        .current_dir(dir)
        .env("TEMP", dir)
        .env("TMP", dir);
    let out = cmd.output().expect("spawn shahin");
    CompileOutput {
        code: out.status.code(),
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

fn run_artifact(dir: &Path) -> Option<i32> {
    Command::new(dir.join("output.exe"))
        .current_dir(dir)
        .output()
        .ok()
        .and_then(|o| o.status.code())
}

/// The compiler prints the program's own output between two `======` rules.
fn program_output(stdout: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut inside = false;
    let mut seen_rule = false;
    for line in stdout.lines() {
        let line = line.trim_end_matches('\r');
        if line == "==================" {
            if seen_rule {
                inside = false;
            } else {
                seen_rule = true;
                inside = true;
            }
            continue;
        }
        if inside && !line.trim().is_empty() {
            out.push(line.to_string());
        }
    }
    out
}

fn assert_prints_value(source: &str, value: &str, arena: bool, label: &str) {
    let dir = tempfile::tempdir().expect("workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "fixture.sha", source);
    let report = compile(exe, &src, dir.path(), arena);
    assert_eq!(
        report.code,
        Some(0),
        "{label}: must compile, stdout:\n{}\nstderr:\n{}",
        report.stdout,
        report.stderr
    );
    assert_eq!(
        program_output(&report.stdout),
        vec![value.to_string()],
        "{label}: the program-level initializer must be executed before the entry\nstdout:\n{}",
        report.stdout
    );
    assert_eq!(
        run_artifact(dir.path()),
        Some(0),
        "{label}: the artifact must exit with the entry's return value"
    );
}

#[test]
fn top_level_const_before_a_declared_entry_reaches_it_on_legacy() {
    assert_prints_value(CONST_BEFORE_MAIN, "3", false, "legacy const");
}

#[test]
fn top_level_const_before_a_declared_entry_reaches_it_on_arena() {
    assert_prints_value(CONST_BEFORE_MAIN, "3", true, "arena const");
}

#[test]
fn top_level_var_before_a_declared_entry_reaches_it_on_legacy() {
    assert_prints_value(VAR_BEFORE_MAIN, "3", false, "legacy var");
}

#[test]
fn top_level_var_before_a_declared_entry_reaches_it_on_arena() {
    assert_prints_value(VAR_BEFORE_MAIN, "3", true, "arena var");
}

#[test]
fn declarations_and_entry_keep_their_place() {
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let exe = env!("CARGO_BIN_EXE_shahin");
        let src = workspace(dir.path(), "decl.sha", DECLARATIONS_STAY_TOP_LEVEL);
        let report = compile(exe, &src, dir.path(), arena);
        assert_eq!(
            report.code,
            Some(0),
            "arena={arena}: struct + helper + const must compile, stdout:\n{}\nstderr:\n{}",
            report.stdout,
            report.stderr
        );
        assert_eq!(
            program_output(&report.stdout),
            vec!["5".to_string()],
            "arena={arena}: `ن.س` (1) + `مساعدة()` (10) + the program-level const (4) - 10; a \
             merged FunctionStatement or a dropped StructStatement changes this value"
        );
        assert_eq!(
            run_artifact(dir.path()),
            Some(0),
            "arena={arena}: the entry returns 0"
        );
    }
}

#[test]
fn script_style_program_is_unchanged() {
    let dir = tempfile::tempdir().expect("workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "script.sha", SCRIPT_STYLE_CONST);
    let report = compile(exe, &src, dir.path(), false);
    assert_eq!(
        report.code,
        Some(0),
        "a program with no entry function keeps its implicit main: {}",
        report.stderr
    );
    assert_eq!(program_output(&report.stdout), vec!["3".to_string()]);
}

/// Contract: a literal top-level binding is a module constant readable from
/// every function. This cell is the deliberate replacement for the old
/// fail-closed assertion; see the file header.
#[test]
fn module_constant_is_readable_from_other_functions() {
    for (source, label) in [
        (CROSS_FUNCTION_READ, "const"),
        (CROSS_FUNCTION_READ_VAR, "var"),
    ] {
        for arena in [false, true] {
            let dir = tempfile::tempdir().expect("workspace");
            let exe = env!("CARGO_BIN_EXE_shahin");
            let src = workspace(dir.path(), "foreign.sha", source);
            let report = compile(exe, &src, dir.path(), arena);
            assert_eq!(
                report.code,
                Some(0),
                "{label} arena={arena}: `ف` must read the literal module constant, not 0 or \
                 E20001. stdout:\n{}\nstderr:\n{}",
                report.stdout,
                report.stderr
            );
            assert_eq!(
                program_output(&report.stdout),
                vec!["3".to_string()],
                "{label} arena={arena}: the cross-function read must see 3, stdout:\n{}",
                report.stdout
            );
            assert_eq!(
                run_artifact(dir.path()),
                Some(0),
                "{label} arena={arena}: the entry returns 0"
            );
        }
    }
}

/// Contract, other half: a program-level binding whose value is computed at run
/// time belongs to the entry prologue. Reading it from another function must
/// stay a refusal, never a silent 0.
#[test]
fn non_literal_program_binding_stays_fail_closed() {
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let exe = env!("CARGO_BIN_EXE_shahin");
        let src = workspace(dir.path(), "runtime.sha", NON_LITERAL_CROSS_FUNCTION_READ);
        let report = compile(exe, &src, dir.path(), arena);
        assert_eq!(
            report.code,
            Some(1),
            "arena={arena}: a non-literal program binding is entry state, so `ف` must be \
             refused. stdout:\n{}\nstderr:\n{}",
            report.stdout,
            report.stderr
        );
        let refusal = format!("{}\n{}", report.stdout, report.stderr);
        assert!(
            refusal.contains("E20001") || refusal.contains("غير معرّف"),
            "arena={arena}: the refusal must name the undefined identifier, got:\n{refusal}"
        );
    }
}
