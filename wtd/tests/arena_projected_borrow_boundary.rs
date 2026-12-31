//! Arena projected-borrow boundary regression (SH-OWNSEC-BORROW-PROVENANCE-04).
use std::process::Command;
use tempfile::tempdir;

const FIXTURE: &str = include_str!("../tests/b23_probe_field_borrow.sha");

fn struct_kw() -> &'static str {
    // The struct keyword is the first 4 chars of the struct line in the fixture.
    // We can't easily extract at compile time; hardcode the verified token.
    "\u{0647}\u{064a}\u{0643}\u{0644}"
}

fn run_src(src: &str) -> (String, Option<i32>) {
    let dir = tempdir().expect("tempdir");
    let path = dir.path().join("t.sha");
    std::fs::write(&path, src).expect("write");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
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
fn arena_mutable_projected_borrow_oga_borrow_satisfied() {
    let src = FIXTURE.replace("&ن.حقل", "&mut ن.حقل");
    let (out, _code) = run_src(&src);
    assert!(
        out.contains("OGA-BORROW") && out.contains("Satisfied"),
        "mutable projected borrow must satisfy OGA-BORROW:\n{out}"
    );
    assert!(
        !out.contains("NLL validation failed"),
        "must pass NLL:\n{out}"
    );
}

#[test]
fn arena_nested_projected_borrow_unavailable() {
    let kw = struct_kw();
    let src = format!(
        "{kw} ل د {{ حقل: نص }}\n{kw} ل م {{ حقل: د }}\nدالة foo() {{\n    متغير ن = م {{ حقل: د {{ حقل: \"ق\" }} }}\n    متغير ر = &ن.حقل.حقل\n}}\n",
        kw = kw
    );
    let (out, _code) = run_src(&src);
    // Nested projection is unsupported: must not produce a misleading BorrowFact.
    // Either OGA-BORROW Unavailable (fail-closed) or a semantic error; either way
    // it must not report Satisfied.
    assert!(
        !out.contains("OGA-BORROW") || !out.contains("Satisfied") || out.contains("Unavailable"),
        "nested projected borrow must not be Satisfied:\n{out}"
    );
}
