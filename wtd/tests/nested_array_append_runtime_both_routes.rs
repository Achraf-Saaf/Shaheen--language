use std::fs;
use std::process::Command;

const NESTED_APPEND: &str = r#"دالة رئيسية() -> عدد {
    متغير م: مصفوفة<مصفوفة<نص>> = [["أ"]]
    متغير ص: مصفوفة<نص> = ["ج"]
    مصفوفة_اضف(م, ص)
    اطبع(م[0][0])
    اطبع(م[1][0])
    اطبع(ص[0])
    أرجع 0
}
"#;

struct Compilation {
    dir: tempfile::TempDir,
    code: i32,
    text: String,
}

fn compile(source: &str, arena: bool) -> Compilation {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("nested_append.sha");
    fs::write(&source_path, source).expect("write fixture");
    let mut command = Command::new(env!("CARGO_BIN_EXE_shahin"));
    command
        .arg(&source_path)
        .arg("--dump-gate-report")
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .env("TMPDIR", dir.path());
    if arena {
        command.arg("--arena");
    }
    let output = command.output().expect("run Shahin");
    Compilation {
        dir,
        code: output.status.code().unwrap_or(-99),
        text: format!(
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
    }
}

fn run(compiled: &Compilation) -> Option<i32> {
    Command::new(compiled.dir.path().join("output.exe"))
        .current_dir(compiled.dir.path())
        .output()
        .ok()
        .and_then(|o| o.status.code())
}

#[test]
fn nested_append_runs_on_legacy_route() {
    let compiled = compile(NESTED_APPEND, false);
    assert_eq!(compiled.code, 0, "legacy compile failed:\n{}", compiled.text);
    assert!(
        compiled.text.contains("[GATE-REPORT] verdict=Accept"),
        "legacy not accepted:\n{}",
        compiled.text
    );
    assert_eq!(run(&compiled), Some(0), "legacy run failed:\n{}", compiled.text);
}

#[test]
fn nested_append_runs_on_arena_route() {
    let compiled = compile(NESTED_APPEND, true);
    assert_eq!(compiled.code, 0, "arena compile failed:\n{}", compiled.text);
    assert!(
        compiled.text.contains("[GATE-REPORT] verdict=Accept"),
        "arena not accepted:\n{}",
        compiled.text
    );
    assert_eq!(run(&compiled), Some(0), "arena run failed:\n{}", compiled.text);
}
