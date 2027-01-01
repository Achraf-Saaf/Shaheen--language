use std::fs;
use std::process::Command;

#[test]
fn check_json_compiler_error_exits_nonzero() {
    let path = std::env::temp_dir().join("shahin_compiler_error.sha");
    fs::write(&path, "fn main() { let x = ; }").expect("write temp source");

    let output = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .args(["--check", "--json"])
        .arg(&path)
        .output()
        .expect("run shahin");

    let _ = fs::remove_file(&path);

    assert!(
        !output.status.success(),
        "expected non-zero exit for compiler error"
    );
}
