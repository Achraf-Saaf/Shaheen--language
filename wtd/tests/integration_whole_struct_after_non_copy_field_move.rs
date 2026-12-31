//! Integration test: a whole struct is refused after a non-Copy field move
//! on both the legacy and Arena routes.

use std::path::Path;
use std::process::Command;
use tempfile::tempdir;

fn compile(fixture: &str, workdir: &Path, args: &[&str]) -> (String, Option<i32>) {
    let source = std::env::current_dir()
        .expect("current dir")
        .join(fixture)
        .to_string_lossy()
        .to_string();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    for a in args {
        cmd.arg(a);
    }
    cmd.arg(&source);
    cmd.current_dir(workdir);
    cmd.env("TEMP", std::env::temp_dir());
    cmd.env("TMP", std::env::temp_dir());
    let out = cmd.output().expect("run shahin");
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
    .replace("\r\n", "\n");
    (text, out.status.code())
}

fn has_whole_use(out: &str) -> bool {
    out.contains("بعد نقل حقل منه")
}

#[test]
fn whole_struct_after_non_copy_field_move_refused_on_legacy() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile(
        "tests/ao_projected_move_whole_use.sha",
        dir.path(),
        &[],
    );
    assert_ne!(code, Some(0), "accepted on legacy:\n{}", out);
    assert!(has_whole_use(&out), "not refused for whole-struct reason:\n{}", out);
}

#[test]
fn whole_struct_after_non_copy_field_move_refused_on_arena() {
    let dir = tempdir().expect("tempdir");
    let (out, code) = compile(
        "tests/ao_projected_move_whole_use.sha",
        dir.path(),
        &["--arena"],
    );
    assert_ne!(code, Some(0), "accepted on arena:\n{}", out);
    assert!(has_whole_use(&out), "not refused for whole-struct reason:\n{}", out);
}
