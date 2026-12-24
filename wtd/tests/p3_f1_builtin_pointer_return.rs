use std::fs;
use std::process::Command;

fn run(profile_arena: bool, source: &str) -> (i32, String) {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("main.sha");
    fs::write(&source_path, source).expect("write source");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.arg(&source_path).current_dir(dir.path());
    if profile_arena {
        cmd.arg("--arena");
    }
    cmd.args(["--stop-after", "ir"]);
    let out = cmd.output().expect("run shahin");
    let code = out.status.code().unwrap_or(-99);
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (code, combined)
}

#[test]
fn builtin_pointer_assignment_both_routes() {
    let source = r#"دالة رئيسية() {
    متغير ع: مؤشر
    غير_آمن { ع = ذاكرة_احصل(8) }
    غير_آمن { ذاكرة_أرجع(ع) }
}
"#;
    for arena in [false, true] {
        let (code, combined) = run(arena, source);
        assert_eq!(code, 0, "assignment must compile (arena={arena}):\n{combined}");
    }
}

#[test]
fn builtin_pointer_passed_to_c_extern_both_routes() {
    let source = r#"خارجي "f" دالة f(p: مؤشر) -> عدد
دالة رئيسية() -> عدد {
    متغير r: عدد
    غير_آمن { r = f(ذاكرة_احصل(8)) }
    أرجع r
}
"#;
    for arena in [false, true] {
        let (code, combined) = run(arena, source);
        assert_eq!(code, 0, "call must compile (arena={arena}):\n{combined}");
    }
}

#[test]
fn builtin_pointer_roundtrip_both_routes() {
    let source = r#"دالة رئيسية() {
    متغير ع: مؤشر
    غير_آمن { ع = مؤشر_من(42) }
    متغير ن: عدد
    غير_آمن { ن = مؤشر_إلى_عدد(ع) }
    اطبع_عدد(ن)
}
"#;
    for arena in [false, true] {
        let (code, combined) = run(arena, source);
        assert_eq!(code, 0, "roundtrip must compile (arena={arena}):\n{combined}");
    }
}
