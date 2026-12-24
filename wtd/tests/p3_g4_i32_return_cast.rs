use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn llvm_tool(name: &str) -> PathBuf {
    if let Ok(prefix) = std::env::var("SHAHIN_LLVM_PREFIX") {
        let exe = PathBuf::from(&prefix)
            .join("bin")
            .join(format!("{name}.exe"));
        if exe.is_file() {
            return exe;
        }
        let plain = PathBuf::from(&prefix).join("bin").join(name);
        if plain.is_file() {
            return plain;
        }
    }
    PathBuf::from(name)
}

fn build_c_int32_lib(dir: &std::path::Path) {
    let c_path = dir.join("add32.c");
    fs::write(&c_path, "int add32(int a, int b) { return a + b; }\n").expect("write C");
    let obj_path = dir.join("add32.obj");
    let status = Command::new(llvm_tool("clang"))
        .arg("-c")
        .arg(&c_path)
        .arg("-o")
        .arg(&obj_path)
        .current_dir(dir)
        .status()
        .expect("run clang");
    assert!(status.success(), "clang failed to compile add32.c");
    let status = Command::new(llvm_tool("llvm-ar"))
        .args(["rcs", "libadd32.a", "add32.obj"])
        .current_dir(dir)
        .status()
        .expect("run llvm-ar");
    assert!(status.success(), "llvm-ar failed to build libadd32.a");
}

fn compile_and_run(arena: bool, source: &str) -> (i32, String, String) {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("main.sha");
    fs::write(&source_path, source).expect("write source");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
    cmd.arg(&source_path).current_dir(dir.path());
    if arena {
        cmd.arg("--arena");
    }
    let out = cmd.output().expect("run shahin");
    let code = out.status.code().unwrap_or(-99);
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if code != 0 {
        return (code, combined, String::new());
    }
    let exe = dir.path().join("output.exe");
    let run = Command::new(&exe).current_dir(dir.path()).output();
    match run {
        Ok(r) => {
            let run_code = r.status.code().unwrap_or(-99);
            let run_out = String::from_utf8_lossy(&r.stdout).to_string();
            (run_code, combined, run_out)
        }
        Err(e) => (-99, combined, format!("run failed: {e}")),
    }
}

#[test]
fn g4_i32_function_return_cast_both_routes() {
    let source = r#"دالة جمع32(أ: عدد32, ب: عدد32) -> عدد32 {
    رجع أ + ب
}
دالة رئيسية() -> عدد {
    متغير س: عدد32
    س = جمع32(2, 3)
    اطبع_عدد(س)
    أرجع 0
}
"#;
    for arena in [false, true] {
        let (code, combined, run_out) = compile_and_run(arena, source);
        assert_eq!(code, 0, "compile/run must succeed (arena={arena}):\n{combined}");
        assert!(
            run_out.trim().contains('5'),
            "expected output 5 (arena={arena}), got: {run_out}\n{combined}"
        );
    }
}

#[test]
fn g4_i32_extern_return_cast_both_routes() {
    let source = r#"خارجي "add32" دالة add32(أ: عدد32, ب: عدد32) -> عدد32
دالة رئيسية() -> عدد {
    متغير س: عدد32
    غير_آمن { س = add32(2, 3) }
    اطبع_عدد(س)
    أرجع 0
}
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        build_c_int32_lib(dir.path());
        let source_path = dir.path().join("main.sha");
        fs::write(&source_path, source).expect("write source");
        let dir_str = dir.path().to_string_lossy().to_string();
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
        cmd.arg(&source_path).current_dir(dir.path());
        if arena {
            cmd.arg("--arena");
        }
        cmd.args(["--link-dir", &dir_str, "--link-lib", "add32"]);
        let out = cmd.output().expect("run shahin");
        let combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            out.status.code().unwrap_or(-99),
            0,
            "compile (arena={arena}):\n{combined}"
        );
        assert!(
            !combined.contains("%%"),
            "IR must not contain %% (arena={arena}):\n{combined}"
        );
        let ir = fs::read_to_string(dir.path().join("output.exe.ll")).expect("read IR");
        assert!(ir.contains("declare i32 @add32(i32, i32)"), "{ir}");
        assert!(!ir.contains("%%"), "{ir}");
        let run = Command::new(dir.path().join("output.exe"))
            .current_dir(dir.path())
            .output()
            .expect("run exe");
        let run_out = String::from_utf8_lossy(&run.stdout).to_string();
        assert_eq!(run.status.code().unwrap_or(-99), 0, "{combined}");
        assert!(
            run_out.trim().contains('5'),
            "expected output 5 (arena={arena}), got: {run_out}\n{combined}"
        );
    }
}
