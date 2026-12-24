use std::fs;
use std::process::Command;

fn run(route_arena: bool, source: &str) -> (i32, String, bool) {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("main.sha");
    fs::write(&source_path, source).expect("write source");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.arg(&source_path).current_dir(dir.path());
    if route_arena {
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
    let ir_exists = dir.path().join("output.exe.ll").is_file();
    (code, combined, ir_exists)
}

#[test]
fn allowed_types_compile_on_both_routes() {
    let source = "خارجي \"sym\" دالة ف(أ: عدد, ب: عدد64, ج: عدد32, د: عشري, ه: عشري64, و: نص, ز: مؤشر) -> عدد32\n";
    for arena in [false, true] {
        let (code, combined, ir_exists) = run(arena, source);
        assert_eq!(code, 0, "allowed types must compile (arena={arena}):\n{combined}");
        assert!(ir_exists, "IR must be generated (arena={arena})");
        assert!(
            combined.contains("declare i32 @sym(i64, i64, i32, double, double, i8*, i8*)"),
            "declare must use closed ABI types (arena={arena}):\n{combined}"
        );
    }
}

#[test]
fn void_return_allowed_on_both_routes() {
    let source = "خارجي \"sym\" دالة ف(أ: عدد)\n";
    for arena in [false, true] {
        let (code, combined, ir_exists) = run(arena, source);
        assert_eq!(code, 0, "void return must compile (arena={arena}):\n{combined}");
        assert!(ir_exists);
        assert!(
            combined.contains("declare void @sym(i64)"),
            "void declare (arena={arena}):\n{combined}"
        );
    }
}

#[test]
fn rejected_types_fail_single_diagnostic_on_both_routes() {
    for ty in ["منطقي", "حرف", "بايت", "عشري32", "مصفوفة<عدد>", "غير_معروف"] {
        let source = format!("خارجي \"sym\" دالة ف(أ: {}) -> عدد\n", ty);
        for arena in [false, true] {
            let (code, combined, ir_exists) = run(arena, &source);
            assert_ne!(code, 0, "rejected type {ty} must fail (arena={arena})");
            assert!(!ir_exists, "no IR for rejected type {ty} (arena={arena})");
            let diag_count = combined.matches("غير مدعوم").count();
            assert_eq!(
                diag_count, 1,
                "expected exactly one diagnostic for {ty} (arena={arena}), got {diag_count}:\n{combined}"
            );
        }
    }
}

#[test]
fn unsupported_type_produces_diagnostic_and_no_executable() {
    let source = "خارجي \"sym\" دالة ف(أ: منطقي) -> عدد\n";
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let source_path = dir.path().join("main.sha");
        std::fs::write(&source_path, source).expect("write source");
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
        cmd.arg(&source_path).current_dir(dir.path());
        if arena {
            cmd.arg("--arena");
        }
        let out = cmd.output().expect("run shahin");
        assert_ne!(out.status.code(), Some(0), "must fail (arena={arena})");
        assert!(
            !dir.path().join("output.exe").exists(),
            "no executable (arena={arena})"
        );
        let combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            combined.contains("غير مدعوم"),
            "diagnostic expected (arena={arena}):\n{combined}"
        );
    }
}
