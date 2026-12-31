//! Failing control: whole-struct use after a field move must be rejected
//! on both routes. Currently accepted (see AO boundary docs).

use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn stdlib_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/stdlib")
}

fn compile(source: &str, arena: bool) -> (i32, String, bool) {
    let dir = tempfile::tempdir().expect("temp workspace");
    let path = dir.path().join("case.sha");
    fs::write(&path, source).expect("write source");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.arg(&path)
        .current_dir(dir.path())
        .env("TEMP", dir.path())
        .env("TMP", dir.path())
        .env("TMPDIR", dir.path())
        .env("SHAHIN_STDLIB_DIR", stdlib_dir());
    if arena {
        cmd.arg("--arena");
    }
    let output = cmd.output().expect("run shahin");
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let artifact = dir.path().join("output.exe").exists();
    (output.status.code().unwrap_or(-99), text, artifact)
}

const SOURCE: &str = r#"هيكل ح { عنصر: عدد }
دالة رئيسية() -> عدد {
    متغير ه = ح { عنصر: 42 }
    متغير ن = ه.عنصر
    متغير ك = ه
    أرجع 0
}
"#;

#[test]
fn struct_use_after_field_move_rejected_legacy() {
    let (rc, text, artifact) = compile(SOURCE, false);
    assert_eq!(rc, 1, "legacy must reject whole-struct use after field move:\n{text}");
    assert!(!artifact, "legacy must not emit an artifact:\n{text}");
}

#[test]
fn struct_use_after_field_move_rejected_arena() {
    let (rc, text, artifact) = compile(SOURCE, true);
    assert_eq!(rc, 1, "arena must reject whole-struct use after field move:\n{text}");
    assert!(!artifact, "arena must not emit an artifact:\n{text}");
}
