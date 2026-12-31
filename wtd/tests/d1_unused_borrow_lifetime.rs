//! SH-D1-FIX-01 — unused borrow lifetime self-conflict regression.
use std::process::Command;
use tempfile::tempdir;

fn run(src: &str, extra: &[&str]) -> (String, Option<i32>) {
    let dir = tempdir().expect("tempdir");
    let path = dir.path().join("t.sha");
    std::fs::write(&path, src).expect("write");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    for a in extra {
        cmd.arg(a);
    }
    cmd.arg(&path);
    cmd.env("TEMP", std::env::temp_dir());
    cmd.env("TMP", std::env::temp_dir());
    let out = cmd.output().expect("run");
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (combined, out.status.code())
}

const FIELD_BORROW: &str = include_str!("../tests/b23_probe_field_borrow.sha");

#[test]
fn d1_unused_projected_borrow_no_self_conflict() {
    let (out, code) = run(FIELD_BORROW, &[]);
    assert!(
        !out.contains("E40001"),
        "projected unused borrow must not self-conflict:\n{out}"
    );
    assert!(
        !out.contains("بينما هو مُعار"),
        "projected unused borrow must not self-conflict:\n{out}"
    );
    let _ = code;
}

#[test]
fn d1_unused_whole_borrow_no_self_conflict() {
    // Whole-variable variant of the same shape.
    let src = FIELD_BORROW.replace("&ن.حقل", "&ن");
    let (out, code) = run(&src, &[]);
    assert!(
        !out.contains("E40001"),
        "whole unused borrow must not self-conflict:\n{out}"
    );
    assert!(
        !out.contains("بينما هو مُعار"),
        "whole unused borrow must not self-conflict:\n{out}"
    );
    let _ = code;
}
