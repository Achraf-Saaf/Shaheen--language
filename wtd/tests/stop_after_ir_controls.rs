use std::fs;
use std::process::Command;

fn run(route_arena: bool) -> (i32, std::path::PathBuf, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("workspace");
    let source = dir.path().join("main.sha");
    fs::write(&source, "دالة رئيسية() -> عدد { أرجع 0 }\n").expect("write source");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.arg(&source).current_dir(dir.path());
    if route_arena {
        cmd.arg("--arena");
    }
    cmd.args(["--stop-after", "ir"]);
    let out = cmd.output().expect("run shahin");
    (out.status.code().unwrap_or(-99), dir.path().to_path_buf(), dir)
}

#[test]
fn stop_after_ir_writes_ll_and_no_exe_legacy() {
    let (code, dir, _keep) = run(false);
    assert_eq!(code, 0, "legacy compile failed");
    assert!(dir.join("output.exe.ll").is_file(), "legacy: output.exe.ll missing");
    assert!(!dir.join("output.exe").exists(), "legacy: executable should not exist");
}

#[test]
fn stop_after_ir_writes_ll_and_no_exe_arena() {
    let (code, dir, _keep) = run(true);
    assert_eq!(code, 0, "arena compile failed");
    assert!(dir.join("output.exe.ll").is_file(), "arena: output.exe.ll missing");
    assert!(!dir.join("output.exe").exists(), "arena: executable should not exist");
}