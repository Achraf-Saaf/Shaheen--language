mod common;

use std::path::PathBuf;
use std::process::Command;

#[test]
fn c_array_runtime_safety_harness_is_executable() {
    let workspace = tempfile::tempdir().expect("runtime safety workspace");
    let compiler = common::toolchain::c_tool("gcc");
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("qamar_array_runtime_safety.c");
    let executable = workspace.path().join(if cfg!(windows) {
        "qamar_array_runtime_safety.exe"
    } else {
        "qamar_array_runtime_safety"
    });

    let mut build = Command::new(compiler);
    build
        .args(["-std=c11", "-D_GNU_SOURCE", "-Wall", "-Wextra", "-O0"])
        .arg(&source)
        .arg("-lm");
    if cfg!(windows) {
        build.arg("-lws2_32");
    } else {
        build.arg("-pthread");
    }
    let output = build
        .arg("-o")
        .arg(&executable)
        .output()
        .expect("compile C runtime safety harness");
    assert!(
        output.status.success(),
        "gcc failed to compile runtime safety harness:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let run = Command::new(&executable)
        .output()
        .expect("run C runtime safety harness");
    assert!(
        run.status.success(),
        "runtime safety harness failed:\n{}\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );

    let undersized = Command::new(&executable)
        .arg("undersized-array2d-after-realloc")
        .output()
        .expect("run undersized 2D realloc control");
    assert!(
        !undersized.status.success(),
        "undersized reallocated 2D handles must be rejected"
    );
    assert!(
        String::from_utf8_lossy(&undersized.stderr).contains("invalid or released 2D array handle"),
        "expected the runtime handle diagnostic, got:\n{}",
        String::from_utf8_lossy(&undersized.stderr)
    );
}
