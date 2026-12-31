use std::fs;
use std::process::Command;

fn compile(route_arena: bool) -> (i32, String) {
    let dir = tempfile::tempdir().expect("workspace");
    let source = dir.path().join("main.sha");
    let program = "خارجي \"my_add\" دالة جمع(أ: عدد, ب: عدد) -> عدد\n\
                   دالة رئيسية() -> عدد { غير_آمن { رجع جمع(2, 3) } }\n";
    fs::write(&source, program).expect("write source");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.arg(&source).current_dir(dir.path());
    if route_arena {
        cmd.arg("--arena");
    }
    cmd.args(["--stop-after", "ir"]);
    let out = cmd.output().expect("run shahin");
    let ir_path = dir.path().join("output.exe.ll");
    let ir = fs::read_to_string(&ir_path).unwrap_or_default();
    let _ = out;
    (out.status.code().unwrap_or(-99), ir)
}

#[test]
fn legacy_ir_declares_c_symbol() {
    let (code, ir) = compile(false);
    assert_eq!(code, 0, "legacy compile failed");
    assert!(
        ir.lines().any(|l| l.trim() == "declare i64 @my_add(i64, i64)"),
        "legacy IR must declare the C symbol:\n{ir}"
    );
    assert!(
        ir.lines().any(|l| l.contains("call i64 @my_add(")),
        "legacy IR must call the exact C symbol:\n{ir}"
    );
}

#[test]
fn arena_ir_declares_c_symbol() {
    let (code, ir) = compile(true);
    assert_eq!(code, 0, "arena compile failed");
    assert!(
        ir.lines().any(|l| l.trim() == "declare i64 @my_add(i64, i64)"),
        "arena IR must declare the C symbol:\n{ir}"
    );
    assert!(
        ir.lines().any(|l| l.contains("call i64 @my_add(")),
        "arena IR must call the exact C symbol:\n{ir}"
    );
}
