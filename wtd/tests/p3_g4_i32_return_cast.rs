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
fn g4_i32_call_assignment_slot_width_both_routes() {
    let source = r#"دالة جمع32(أ: عدد32, ب: عدد32) -> عدد32 {
    رجع أ + ب
}
دالة رئيسية() -> عدد {
    متغير ص: عدد = جمع32(2, 3)
    متغير ع: عدد
    ع = جمع32(4, 5)
    اطبع_عدد(ص)
    اطبع_عدد(ع)
    أرجع 0
}
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let source_path = dir.path().join("main.sha");
        fs::write(&source_path, source).expect("write source");
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
        cmd.arg(&source_path).current_dir(dir.path());
        if arena {
            cmd.arg("--arena");
        }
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
        let ir = fs::read_to_string(dir.path().join("output.exe.ll")).expect("read IR");
        // Register names restart in each function, so check each function body
        // separately. The check: no `load i64, i64* %N` may read a slot that
        // that same function allocated with `alloca i32`.
        let functions: Vec<&str> = ir.split("\ndefine ").collect();
        let mut checked_slots = 0usize;
        for body in functions {
            let i32_slots: Vec<String> = body
                .lines()
                .filter_map(|line| {
                    let line = line.trim();
                    let rest = line.strip_prefix('%')?;
                    let (name, _) = rest.split_once(" = alloca i32")?;
                    Some(format!("%{}", name.trim()))
                })
                .collect();
            for slot in &i32_slots {
                checked_slots += 1;
                assert!(
                    !body.contains(&format!("load i64, i64* {slot},"))
                        && !body.contains(&format!("load i64, i64* {slot}\n")),
                    "IR loads i64 from i32 slot {slot} (arena={arena}):\n{body}"
                );
            }
        }
        assert!(checked_slots > 0, "expected an i32 slot in IR:\n{ir}");
        assert!(
            ir.contains(" = sext i32 ") || ir.contains(" = zext i32 "),
            "expected i32 to i64 cast after load (arena={arena}):\n{ir}"
        );
        let run = Command::new(dir.path().join("output.exe"))
            .current_dir(dir.path())
            .output()
            .expect("run exe");
        let run_out = String::from_utf8_lossy(&run.stdout).to_string();
        assert_eq!(run.status.code().unwrap_or(-99), 0, "{combined}");
        let lines: Vec<&str> = run_out.lines().map(|l| l.trim()).collect();
        assert!(
            lines.contains(&"5") && lines.contains(&"9"),
            "expected output 5 and 9 (arena={arena}), got: {run_out}\n{combined}"
        );
    }
}

#[test]
fn g4_i32_argument_cast_to_i64_both_routes() {
    let source = r#"دالة جمع32(أ: عدد32, ب: عدد32) -> عدد32 {
    رجع أ + ب
}
دالة استقبل64(س: عدد64) -> عدد64 {
    رجع س
}
دالة رئيسية() -> عدد {
    متغير ص: عدد32
    ص = جمع32(3, 4)
    اطبع_عدد(ص)
    متغير ن: عدد64
    ن = استقبل64(ص)
    اطبع_عدد(ن)
    أرجع 0
}
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let source_path = dir.path().join("main.sha");
        fs::write(&source_path, source).expect("write source");
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
        cmd.arg(&source_path).current_dir(dir.path());
        if arena {
            cmd.arg("--arena");
        }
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
        let ir = fs::read_to_string(dir.path().join("output.exe.ll")).expect("read IR");
        assert!(
            !ir.contains("call void @print_i64(i32")
                && ir.contains("call void @print_i64(i64 %"),
            "print_i64 must receive i64 (arena={arena}):\n{ir}"
        );
        assert!(
            ir.contains(" = sext i32 ") || ir.contains(" = zext i32 "),
            "expected explicit i32 to i64 cast (arena={arena}):\n{ir}"
        );
        let call_lines: Vec<&str> = ir
            .lines()
            .map(|l| l.trim())
            .filter(|l| l.contains("= call i64 @") && !l.contains("@shahin_main"))
            .collect();
        assert!(
            !call_lines.is_empty() && call_lines.iter().all(|l| l.contains("(i64 ")),
            "i64 function must receive i64 arguments (arena={arena}):\n{ir}"
        );
        let run = Command::new(dir.path().join("output.exe"))
            .current_dir(dir.path())
            .output()
            .expect("run exe");
        let run_out = String::from_utf8_lossy(&run.stdout).to_string();
        assert_eq!(run.status.code().unwrap_or(-99), 0, "{combined}");
        let lines: Vec<&str> = run_out.lines().map(|l| l.trim()).collect();
        assert!(
            lines == vec!["7", "7"],
            "expected output 7 and 7 (arena={arena}), got: {run_out}\n{combined}"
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
        assert!(ir.contains("call i32 @add32(i32 %"), "{ir}");
        assert!(
            !ir.contains("call i32 @add32(i64"),
            "add32 i32 parameters must receive i32 arguments (arena={arena}):\n{ir}"
        );
        assert!(
            ir.contains(" = trunc i64 "),
            "expected explicit i64 to i32 trunc (arena={arena}):\n{ir}"
        );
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

#[test]
fn g4_i32_call_arguments_cast_to_i32_both_routes() {
    let source = r#"دالة جمع32(أ: عدد32, ب: عدد32) -> عدد32 {
    رجع أ + ب
}
دالة استقبل32(س: عدد32) -> عدد32 {
    رجع س
}
دالة رئيسية() -> عدد {
    متغير ص: عدد32
    ص = جمع32(2, 3)
    اطبع_عدد(ص)
    متغير ت: عدد32
    ت = استقبل32(7)
    اطبع_عدد(ت)
    متغير ن: عدد32
    ن = استقبل32(-1)
    اطبع_عدد(ن)
    أرجع 0
}
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let source_path = dir.path().join("main.sha");
        fs::write(&source_path, source).expect("write source");
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
        cmd.arg(&source_path).current_dir(dir.path());
        if arena {
            cmd.arg("--arena");
        }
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
        let ir = fs::read_to_string(dir.path().join("output.exe.ll")).expect("read IR");
        let i32_call_lines: Vec<&str> = ir
            .lines()
            .map(|l| l.trim())
            .filter(|l| l.contains(" = call i32 @w_"))
            .collect();
        assert!(
            !i32_call_lines.is_empty(),
            "expected i32 Shahin function calls (arena={arena}):\n{ir}"
        );
        for line in &i32_call_lines {
            assert!(
                !line.contains("i64"),
                "i32 parameter call receives i64 argument (arena={arena}): {line}\n{ir}"
            );
            assert!(
                line.contains("(i32 %"),
                "i32 parameter call misses i32 argument (arena={arena}): {line}\n{ir}"
            );
        }
        assert!(
            ir.contains(" = trunc i64 "),
            "expected explicit i64 to i32 trunc (arena={arena}):\n{ir}"
        );
        let run = Command::new(dir.path().join("output.exe"))
            .current_dir(dir.path())
            .output()
            .expect("run exe");
        let run_out = String::from_utf8_lossy(&run.stdout).to_string();
        assert_eq!(run.status.code().unwrap_or(-99), 0, "{combined}");
        let lines: Vec<&str> = run_out.lines().map(|l| l.trim()).collect();
        assert_eq!(
            lines,
            vec!["5", "7", "-1"],
            "expected output 5, 7, -1 (arena={arena}), got: {run_out}\n{combined}"
        );
    }
}

#[test]
fn g4_i32_print_i64_arguments_cast_to_i64_both_routes() {
    let source = r#"دالة جمع32(أ: عدد32, ب: عدد32) -> عدد32 {
    رجع أ + ب
}
دالة اطبع_القيمه(س: عدد32) {
    اطبع_عدد(س)
    اطبع_عدد(س + 1)
}
دالة رئيسية() -> عدد {
    متغير ص: عدد32
    ص = جمع32(2, 3)
    اطبع_عدد(ص)
    اطبع_القيمه(9)
    اطبع_عدد(جمع32(4, 5))
    أرجع 0
}
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let source_path = dir.path().join("main.sha");
        fs::write(&source_path, source).expect("write source");
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
        cmd.arg(&source_path).current_dir(dir.path());
        if arena {
            cmd.arg("--arena");
        }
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
        let ir = fs::read_to_string(dir.path().join("output.exe.ll")).expect("read IR");
        let print_lines: Vec<&str> = ir
            .lines()
            .map(|l| l.trim())
            .filter(|l| l.contains("call void @print_i64("))
            .collect();
        assert!(
            print_lines.len() >= 5,
            "expected print_i64 calls (arena={arena}):\n{ir}"
        );
        for line in &print_lines {
            assert!(
                line.contains("call void @print_i64(i64 "),
                "print_i64 must receive i64 (arena={arena}): {line}\n{ir}"
            );
            assert!(
                !line.contains("call void @print_i64(i32"),
                "print_i64 receives i32 (arena={arena}): {line}\n{ir}"
            );
        }
        assert!(
            ir.contains(" = sext i32 "),
            "expected explicit i32 to i64 sext (arena={arena}):\n{ir}"
        );
        let run = Command::new(dir.path().join("output.exe"))
            .current_dir(dir.path())
            .output()
            .expect("run exe");
        let run_out = String::from_utf8_lossy(&run.stdout).to_string();
        assert_eq!(run.status.code().unwrap_or(-99), 0, "{combined}");
        let lines: Vec<&str> = run_out.lines().map(|l| l.trim()).collect();
        assert_eq!(
            lines,
            vec!["5", "9", "10", "9"],
            "expected output 5, 9, 10, 9 (arena={arena}), got: {run_out}\n{combined}"
        );
    }
}

#[test]
fn g4_i32_negative_sign_extension_assignment_both_routes() {
    let source = r#"دالة عبئ32(أ: عدد32) -> عدد32 {
    رجع أ
}
دالة رئيسية() -> عدد {
    متغير س: عدد32
    س = عبئ32(-1)
    متغير ع: عدد = س
    اطبع_عدد(ع)
    متغير س2: عدد32
    س2 = عبئ32(-5)
    متغير ع2: عدد
    ع2 = س2
    اطبع_عدد(ع2)
    أرجع 0
}
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let source_path = dir.path().join("main.sha");
        fs::write(&source_path, source).expect("write source");
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
        cmd.arg(&source_path).current_dir(dir.path());
        if arena {
            cmd.arg("--arena");
        }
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
        let ir = fs::read_to_string(dir.path().join("output.exe.ll")).expect("read IR");
        assert!(
            ir.contains(" = sext i32 "),
            "negative عدد32 must widen with sext, not zext (arena={arena}):\n{ir}"
        );
        assert!(
            !ir.contains(" = zext i32 "),
            "negative عدد32 must not widen with zext (arena={arena}):\n{ir}"
        );
        let run = Command::new(dir.path().join("output.exe"))
            .current_dir(dir.path())
            .output()
            .expect("run exe");
        let run_out = String::from_utf8_lossy(&run.stdout).to_string();
        assert_eq!(run.status.code().unwrap_or(-99), 0, "{combined}");
        let lines: Vec<&str> = run_out.lines().map(|l| l.trim()).collect();
        assert_eq!(
            lines,
            vec!["-1", "-5"],
            "negative sign extension changed the value (arena={arena}), got: {run_out}\n{combined}"
        );
    }
}

#[test]
fn g4_i64_value_to_i32_shahin_argument_trunc_both_routes() {
    let source = r#"دالة عبئ32(س: عدد32) -> عدد32 {
    رجع س
}
دالة رئيسية() -> عدد {
    متغير ن: عدد64 = 123
    متغير ر: عدد32
    ر = عبئ32(ن)
    اطبع_عدد(ر)
    متغير ص: عدد32
    ص = عبئ32(ن + 1)
    اطبع_عدد(ص)
    متغير ك: عدد32
    ك = عبئ32(7)
    اطبع_عدد(ك)
    أرجع 0
}
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let source_path = dir.path().join("main.sha");
        fs::write(&source_path, source).expect("write source");
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_shahin"));
        cmd.arg(&source_path).current_dir(dir.path());
        if arena {
            cmd.arg("--arena");
        }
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
        let ir = fs::read_to_string(dir.path().join("output.exe.ll")).expect("read IR");
        let call_lines: Vec<&str> = ir
            .lines()
            .map(|l| l.trim())
            .filter(|l| l.contains(" = call i32 @w_"))
            .collect();
        assert_eq!(
            call_lines.len(),
            3,
            "expected three i32 Shahin call sites (arena={arena}):\n{ir}"
        );
        for line in &call_lines {
            assert!(
                !line.contains("i64"),
                "i32 parameter receives i64 argument (arena={arena}): {line}\n{ir}"
            );
            assert!(
                line.contains("(i32 %"),
                "i32 parameter misses i32 argument (arena={arena}): {line}\n{ir}"
            );
        }
        let trunc_count = ir
            .lines()
            .filter(|l| l.trim_start().contains("= trunc i64 ") && l.contains(" to i32"))
            .count();
        assert!(
            trunc_count >= 4,
            "expected explicit i64 to i32 truncs for each argument and return (arena={arena}), found {trunc_count}:\n{ir}"
        );
        let run = Command::new(dir.path().join("output.exe"))
            .current_dir(dir.path())
            .output()
            .expect("run exe");
        let run_out = String::from_utf8_lossy(&run.stdout).to_string();
        assert_eq!(run.status.code().unwrap_or(-99), 0, "{combined}");
        let lines: Vec<&str> = run_out.lines().map(|l| l.trim()).collect();
        assert_eq!(
            lines,
            vec!["123", "124", "7"],
            "expected output 123, 124, 7 (arena={arena}), got: {run_out}\n{combined}"
        );
    }
}

#[test]
fn g4_i64_value_to_i32_extern_argument_trunc_both_routes() {
    let source = r#"خارجي "add32" دالة add32(أ: عدد32, ب: عدد32) -> عدد32
دالة رئيسية() -> عدد {
    متغير ن: عدد64 = 10
    متغير ر: عدد32
    غير_آمن { ر = add32(ن, 2) }
    اطبع_عدد(ر)
    متغير ص: عدد32
    غير_آمن { ص = add32(ن + 1, 3) }
    اطبع_عدد(ص)
    متغير ك: عدد32
    غير_آمن { ك = add32(7, 8) }
    اطبع_عدد(ك)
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
        let ir = fs::read_to_string(dir.path().join("output.exe.ll")).expect("read IR");
        let call_lines: Vec<&str> = ir
            .lines()
            .map(|l| l.trim())
            .filter(|l| l.contains(" = call i32 @add32("))
            .collect();
        assert_eq!(
            call_lines.len(),
            3,
            "expected three i32 extern call sites (arena={arena}):\n{ir}"
        );
        for line in &call_lines {
            let args = line
                .split_once('(')
                .map(|(_, rest)| rest.trim_end_matches(')'))
                .unwrap_or("");
            assert!(
                !args.contains("i64"),
                "C i32 callee receives i64 argument (arena={arena}): {line}\n{ir}"
            );
            for arg in args.split(',') {
                assert!(
                    arg.trim().starts_with("i32 "),
                    "C i32 callee argument is not i32 (arena={arena}): {line}\n{ir}"
                );
            }
        }
        let trunc_count = ir
            .lines()
            .filter(|l| l.trim_start().contains("= trunc i64 ") && l.contains(" to i32"))
            .count();
        assert!(
            trunc_count >= 5,
            "expected explicit i64 to i32 truncs for extern arguments (arena={arena}), found {trunc_count}:\n{ir}"
        );
        let run = Command::new(dir.path().join("output.exe"))
            .current_dir(dir.path())
            .output()
            .expect("run exe");
        let run_out = String::from_utf8_lossy(&run.stdout).to_string();
        assert_eq!(run.status.code().unwrap_or(-99), 0, "{combined}");
        let lines: Vec<&str> = run_out.lines().map(|l| l.trim()).collect();
        assert_eq!(
            lines,
            vec!["12", "14", "15"],
            "expected output 12, 14, 15 (arena={arena}), got: {run_out}\n{combined}"
        );
    }
}
