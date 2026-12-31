//! Arena projected-borrow provenance regression (SH-OWNSEC-BORROW-PROVENANCE-02).
use std::process::Command;
use tempfile::tempdir;

fn run_src(src: &str, extra: &[&str]) -> (String, Option<i32>) {
    let dir = tempdir().expect("tempdir");
    let path = dir.path().join("t.sha");
    std::fs::write(&path, src).expect("write");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    for a in extra {
        cmd.arg(a);
    }
    cmd.arg("--arena");
    cmd.arg("--dump-gate-report");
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

#[test]
fn arena_projected_borrow_oga_borrow_satisfied() {
    let src = std::fs::read_to_string("tests/b23_probe_field_borrow.sha").expect("fixture");
    let (out, _code) = run_src(&src, &[]);
    assert!(
        out.contains("OGA-BORROW") && out.contains("Satisfied"),
        "projected borrow must satisfy OGA-BORROW:\n{out}"
    );
    assert!(
        out.contains("verdict=Accept"),
        "gate must Accept the projected borrow:\n{out}"
    );
}
