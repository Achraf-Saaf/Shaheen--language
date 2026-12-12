// AO-LEGACY-GENERIC-CALL-RETURN-TYPE-01 / AO-LEGACY-MATCH-BUILTIN-INSTANCE-01
// / AO-LEGACY-MATCH-BUILTIN-DISCRIMINANT-01 — builtin Option/Result values
// through the DEFAULT (legacy) route must behave exactly like the arena route.
//
// Measured before the repair (2026-11-09, `A:\wtd\wtd\.temp\iflet78`):
//
// | witness                                        | legacy            | arena        |
// | ---------------------------------------------- | ----------------- | ------------ |
// | `بعض_الشيء<ت>(42)` matched and printed          | nothing, exit 0   | 42           |
// | `غلاف<ت>` over 42 then "مرحبا"                  | nothing, exit 0   | 42 / مرحبا   |
// | non-generic `خيار<نص>` matched                  | nothing, exit 0   | مرحبا        |
// | `نتيجه<عدد, نص>` success + failure matches      | 7 only (no صفر)   | 7 / صفر      |
//
// Three separate roots, each pinned below:
//   1. a generic function's builtin return annotation (`خيار<ت>`) never went
//      through the struct-instantiation ladder, so the CALL destination was
//      typed `Number` while the specialized callee returned `{ T, i1 }`;
//      LLVM then emitted `call i64` against the aggregate definition and the
//      result was truncated before anything could read it;
//   2. the match addressed the bare `enum_خيار` name, whose fallback layout is
//      `{ i64, i64 }` — the tag read landed on the payload (the constructor
//      writes `{ payload, i1 tag }`), so no arm matched;
//   3. every builtin variant's discriminant was 0 (the user enum registry has
//      no entry for `خيار`/`نتيجه`), so `فشل` (tag 1) never matched and its
//      arm was dead code rather than an error.
//
// These are correctness cells, not safety cells: a truncated aggregate is a
// wrong value, and a dead failure arm hides a failure. Both routes are pinned
// so a future change cannot restore the divergence on one of them.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A generic function returning `خيار<ت>`: the single-instantiation case.
const GENERIC_OPTION_NUMBER: &str = r#"
دالة بعض_الشيء<ت>(س: ت) -> خيار<ت> {
    ارجع بعض(س)
}

دالة main() -> عدد {
    طابق بعض_الشيء(42) {
        بعض(ق) => { اطبع(ق) }
        لا_شيء => { اطبع(0) }
    }
    ارجع 0
}
"#;

/// One template, two concrete instances: the number payload must print as a
/// number and the text payload as text (an integer here means the payload was
/// typed as a template and printed as an address).
const GENERIC_OPTION_TWO_INSTANCES: &str = r#"
دالة غلاف<ت>(س: ت) -> خيار<ت> {
    ارجع بعض(س)
}

دالة main() -> عدد {
    طابق غلاف(42) {
        بعض(ق) => { اطبع(ق) }
        لا_شيء => { اطبع(0) }
    }
    طابق غلاف("مرحبا") {
        بعض(ق) => { اطبع(ق) }
        لا_شيء => { اطبع(0) }
    }
    ارجع 0
}
"#;

/// Non-generic builtin Option bound to a declared `خيار<نص>`: the match must
/// address the instance the constructor wrote, not the bare family name.
const NON_GENERIC_OPTION_TEXT: &str = r#"
دالة main() -> عدد {
    متغير س: خيار<نص> = بعض("مرحبا")
    طابق س {
        بعض(ق) => { اطبع(ق) }
        لا_شيء => { اطبع("لا") }
    }
    ارجع 0
}
"#;

/// Result carries two payload slots and the failure tag is 1, not 0: the
/// failure arm must be reachable and must bind the error payload.
const RESULT_TWO_ARMS: &str = r#"
دالة اقسم(أ: عدد, ب: عدد) -> نتيجه<عدد, نص> {
    اذا (ب == 0) {
        ارجع فشل("صفر")
    }
    ارجع نجاح(أ / ب)
}

دالة main() -> عدد {
    طابق اقسم(21, 3) {
        نجاح(ق) => { اطبع(ق) }
        فشل(خ) => { اطبع(خ) }
    }
    طابق اقسم(1, 0) {
        نجاح(ق) => { اطبع(ق) }
        فشل(خ) => { اطبع(خ) }
    }
    ارجع 0
}
"#;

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

fn run_artifact(dir: &Path) -> (Option<i32>, String) {
    match Command::new(dir.join("output.exe"))
        .current_dir(dir)
        .output()
    {
        Ok(out) => (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
        ),
        Err(_) => (None, String::new()),
    }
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

fn assert_prints(source: &str, expected: &[&str], arena: bool, label: &str) {
    let dir = tempfile::tempdir().expect("workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let src = workspace(dir.path(), "fixture.sha", source);
    let report = compile(exe, &src, dir.path(), arena);
    assert_eq!(
        report.code,
        Some(0),
        "{label}: must compile on {} route\nstdout:\n{}\nstderr:\n{}",
        if arena { "arena" } else { "legacy" },
        report.stdout,
        report.stderr
    );
    let want: Vec<String> = expected.iter().map(|s| s.to_string()).collect();
    assert_eq!(
        program_output(&report.stdout),
        want,
        "{label}: the compiled program must print exactly the matched values \
         (nothing means the match lowered to a dead arm; an integer instead of \
         text means the payload was typed as a template)\nstdout:\n{}",
        report.stdout
    );
    let (code, artifact_stdout) = run_artifact(dir.path());
    assert_eq!(code, Some(0), "{label}: the artifact must exit 0");
    let artifact_lines: Vec<&str> = artifact_stdout
        .lines()
        .map(|l| l.trim_end_matches('\r'))
        .filter(|l| !l.trim().is_empty())
        .collect();
    assert_eq!(
        artifact_lines, expected,
        "{label}: the standalone artifact must agree with the compile-time run"
    );
}

#[test]
fn legacy_generic_option_call_result_is_the_canonical_aggregate() {
    assert_prints(
        GENERIC_OPTION_NUMBER,
        &["42"],
        false,
        "generic option / legacy",
    );
}

#[test]
fn arena_generic_option_call_result_is_the_canonical_aggregate() {
    assert_prints(
        GENERIC_OPTION_NUMBER,
        &["42"],
        true,
        "generic option / arena",
    );
}

#[test]
fn one_template_two_instances_print_their_own_payloads_on_both_routes() {
    for arena in [false, true] {
        assert_prints(
            GENERIC_OPTION_TWO_INSTANCES,
            &["42", "مرحبا"],
            arena,
            "two instances",
        );
    }
}

#[test]
fn non_generic_option_text_match_reaches_its_payload_on_both_routes() {
    for arena in [false, true] {
        assert_prints(
            NON_GENERIC_OPTION_TEXT,
            &["مرحبا"],
            arena,
            "non-generic option<text>",
        );
    }
}

#[test]
fn result_failure_arm_is_reachable_on_both_routes() {
    for arena in [false, true] {
        assert_prints(RESULT_TWO_ARMS, &["7", "صفر"], arena, "result two arms");
    }
}
