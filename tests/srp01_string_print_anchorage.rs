//! SRP-01 / #63 — string printing must produce anchored ownership evidence.
//!
//! Before the `print_str` reader summary, every `اطبع_نص` call was reported as
//! an `unknown-callee` unanchored site: the release axis refused to judge it, so
//! the flagship SIS program had its text output removed to keep
//! `dblfree_unanchored=0`, and printing a freed handle passed silently.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn shahin() -> String {
    env!("CARGO_BIN_EXE_shahin").to_string()
}

fn run(args: &[&str], work: &PathBuf) -> Output {
    Command::new(shahin())
        .args(args)
        .current_dir(work)
        .output()
        .expect("run Shahin")
}

fn combined(output: &Output) -> String {
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// Isolated scratch directory: one compile per cell, no shared `output.exe`.
fn scratch(name: &str, source: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("create SRP-01 print-anchorage workspace");
    let source_path = dir.path().join(name);
    fs::copy(
        repo_root().join("tests").join("srp01").join(source),
        &source_path,
    )
    .expect("copy SRP-01 fixture");
    (dir, source_path)
}

#[test]
fn string_print_probe_has_no_unanchored_sites() {
    let (_dir, source) = scratch("probe.sha", "probes/string_print_unanchored.sha");
    let source_arg = source.to_string_lossy().into_owned();
    let output = run(
        &[
            &source_arg,
            "--stop-after",
            "mir",
            "--dump-gate-report",
            "--force",
        ],
        &_dir.path().to_path_buf(),
    );
    let text = combined(&output);

    assert!(
        text.contains("[GATE-REPORT] verdict=Accept"),
        "printing text must stay gate-accepted:\n{text}"
    );
    assert!(
        text.contains("dblfree_unanchored=0"),
        "every string print is now a judged site; no unanchored coverage may remain:\n{text}"
    );
    assert!(
        !text.contains("unknown-callee"),
        "the print builtin must no longer be reported as an unknown callee:\n{text}"
    );
    assert!(
        text.contains("dblfree_sites_checked=6"),
        "the two text prints must be counted as examined destruction/access sites:\n{text}"
    );
}

#[test]
fn printing_a_released_string_is_use_after_release() {
    let (_dir, source) = scratch("u1.sha", "probes/print_after_release.sha");
    let source_arg = source.to_string_lossy().into_owned();
    let output = run(
        &[&source_arg, "--dump-gate-report", "--force"],
        &_dir.path().to_path_buf(),
    );
    let text = combined(&output);

    assert!(
        !output.status.success(),
        "release-then-print must not pass the gate:\n{text}"
    );
    assert!(
        text.contains("[GATE-REPORT] verdict=Reject"),
        "release-then-print must be rejected:\n{text}"
    );
    assert!(
        text.contains("DBLFREE-RELEASE-U1"),
        "the print through a released handle must resolve as use-after-release:\n{text}"
    );
}

#[test]
fn sis_core_keeps_text_output_and_zero_unanchored_sites() {
    let (_dir, source) = scratch("sis.sha", "sis_core.sha");
    let source_arg = source.to_string_lossy().into_owned();
    let output = run(
        &[
            &source_arg,
            "--stop-after",
            "mir",
            "--dump-gate-report",
            "--dump-gate-records",
        ],
        &_dir.path().to_path_buf(),
    );
    let text = combined(&output);

    assert!(
        output.status.success(),
        "SIS core with text output must pass MIR and the gate:\n{text}"
    );
    for evidence in [
        "[GATE-REPORT] verdict=Accept",
        "uam_checked=2",
        "moves_classified=2",
        "drop_sites_checked=2",
        "dblfree_sites_checked=6",
        "dblfree_unanchored=0",
        "drop_violation=0",
        "dblfree_violation=0",
    ] {
        assert!(
            text.contains(evidence),
            "SIS core is missing required evidence {evidence}:\n{text}"
        );
    }
}
