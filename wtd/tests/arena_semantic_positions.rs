// M3 (D-3): `--arena` must SHOW the position the arena diagnostic already
// carries. The semantic summary used to print `- [CODE] message` with no
// position for every arena diagnostic (declared residual, §3.7 of
// AO-SEMANTIC-FABRICATED-SPAN-01.md), even though `Diagnostic::node` named the
// node and the span table held its real line/column.
//
// These cells assert the display contract only: the verdict and the set of
// diagnostics are produced before the loop and cannot change here.

use std::fs;
use std::path::Path;
use std::process::Command;

fn run_route(exe: &str, dir: &Path, source: &str, args: &[&str]) -> String {
    let src = dir.join("program.sha");
    fs::write(&src, source).expect("write fixture");
    let out = Command::new(exe)
        .args(args)
        .arg(&src)
        .current_dir(dir)
        .env("TEMP", dir)
        .env("TMP", dir)
        .output()
        .expect("spawn shahin");
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

const DUPLICATE_DISCRIMINANT: &str =
    "نوع لون {\n    أحمر = 1,\n    أخضر = 1,\n}\nدالة ف() {}\n";

#[test]
fn arena_semantic_summary_shows_the_variant_position() {
    let dir = tempfile::tempdir().expect("workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let report = run_route(exe, dir.path(), DUPLICATE_DISCRIMINANT, &["--arena"]);

    assert!(
        report.contains("E20004"),
        "the arena route must still report the duplicate: {report}"
    );
    assert!(
        report.contains("السطر 3") && report.contains("العمود 5"),
        "the second variant's own position (3:5) must be displayed, not withheld: {report}"
    );
    assert!(
        !report.contains("السطر 0") && !report.contains("العمود 0"),
        "a dummy (0,0) span must stay an honest absence, never a printed position: {report}"
    );
}

#[test]
fn legacy_and_arena_agree_on_the_position_they_report() {
    let dir = tempfile::tempdir().expect("workspace");
    let exe = env!("CARGO_BIN_EXE_shahin");
    let legacy = run_route(exe, dir.path(), DUPLICATE_DISCRIMINANT, &[]);
    let arena = run_route(exe, dir.path(), DUPLICATE_DISCRIMINANT, &["--arena"]);

    assert!(
        legacy.contains(":3:5"),
        "the legacy route reports the variant at 3:5: {legacy}"
    );
    assert!(
        arena.contains("السطر 3") && arena.contains("العمود 5"),
        "the arena route must name the same position: {arena}"
    );
}
