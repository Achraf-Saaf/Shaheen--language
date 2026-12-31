use std::fs;
use std::process::Command;

#[test]
fn arena_closure_capture_of_outer_function_global_is_unresolved() {
    let dir = tempfile::tempdir().expect("workspace");
    let source = dir.path().join("main.sha");
    fs::write(
        &source,
        "متغير س = 5\n\nدالة ف() {\n    متغير ز = || { س + 1 }\n    متغير النتيجة = ز()\n}\n",
    )
    .expect("write source");
    let output = Command::new(env!("CARGO_BIN_EXE_shahin"))
        .arg(&source)
        .arg("--arena")
        .current_dir(dir.path())
        .output()
        .expect("run shahin");
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        text.contains("AO-ARENA-CLOSURE-CAPTURE-UNRESOLVED"),
        "expected unresolved capture diagnostic, got:\n{}",
        text
    );
}