use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn bin_path(profile: &str) -> PathBuf {
    if profile == "debug" {
        PathBuf::from(env!("CARGO_BIN_EXE_shahin"))
    } else {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join("release")
            .join("shahin.exe")
    }
}

fn run_case(
    profile: &str,
    arena: bool,
    source: &str,
    extra_args: &[&str],
) -> (i32, String, bool, bool) {
    let dir = tempfile::tempdir().expect("workspace");
    let source_path = dir.path().join("main.sha");
    fs::write(&source_path, source).expect("write source");
    let bp = bin_path(profile);
    let mut cmd = Command::new(&bp);
    cmd.arg(&source_path).current_dir(dir.path());
    if arena {
        cmd.arg("--arena");
    }
    for a in extra_args {
        cmd.arg(*a);
    }
    let out = cmd.output().expect("run shahin");
    let code = out.status.code().unwrap_or(-99);
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let exe_exists = dir.path().join("output.exe").is_file();
    let ir_exists = dir.path().join("output.exe.ll").is_file();
    (code, combined, exe_exists, ir_exists)
}

fn sqlite_implib_dir() -> PathBuf {
    let dir = std::env::temp_dir().join("shahin_sqlite_implib_ctrl");
    if dir.join("libwinsqlite3.a").is_file() {
        return dir;
    }
    fs::create_dir_all(&dir).expect("mkdir");
    let w64 = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("w64devkit");
    let gendef = w64.join("bin").join("gendef.exe");
    let dlltool = w64.join("bin").join("dlltool.exe");
    let status = Command::new(&gendef)
        .arg("C:/Windows/System32/winsqlite3.dll")
        .current_dir(&dir)
        .status()
        .expect("gendef");
    assert!(status.success(), "gendef failed");
    let status = Command::new(&dlltool)
        .args(["-d", "winsqlite3.def", "-D", "winsqlite3.dll", "-l", "libwinsqlite3.a"])
        .current_dir(&dir)
        .status()
        .expect("dlltool");
    assert!(status.success(), "dlltool failed");
    dir
}

const SQLITE_SRC: &str = r#"خارجي "sqlite3_libversion_number" دالة sqlite3_libversion_number() -> عدد32
خارجي "sqlite3_open" دالة sqlite3_open(filename: نص, ppDb: مؤشر) -> عدد32
خارجي "sqlite3_close" دالة sqlite3_close(db: مؤشر) -> عدد32
خارجي "sqlite3_exec" دالة sqlite3_exec(db: مؤشر, sql: نص, callback: مؤشر, arg: مؤشر, errmsg: مؤشر) -> عدد32
خارجي "sqlite3_prepare_v2" دالة sqlite3_prepare_v2(db: مؤشر, sql: نص, nByte: عدد32, ppStmt: مؤشر, pzTail: مؤشر) -> عدد32
خارجي "sqlite3_step" دالة sqlite3_step(stmt: مؤشر) -> عدد32
خارجي "sqlite3_column_int" دالة sqlite3_column_int(stmt: مؤشر, iCol: عدد32) -> عدد32
خارجي "sqlite3_finalize" دالة sqlite3_finalize(stmt: مؤشر) -> عدد32

دالة رئيسية() {
    متغير ver: عدد32
    غير_آمن { ver = sqlite3_libversion_number() }
    اطبع_عدد(ver)

    متغير slot: مؤشر
    غير_آمن { slot = ذاكرة_احصل(8) }
    متغير rc: عدد32
    غير_آمن { rc = sqlite3_open(":memory:", slot) }
    اطبع_عدد(rc)

    متغير db: مؤشر
    غير_آمن { db = مؤشر_من(مؤشر_احصل(slot)) }
    اطبع_عدد(مؤشر_إلى_عدد(db))

    غير_آمن { rc = sqlite3_exec(db, "CREATE TABLE t(x);", مؤشر_من(0), مؤشر_من(0), مؤشر_من(0)) }
    اطبع_عدد(rc)
    غير_آمن { rc = sqlite3_exec(db, "INSERT INTO t VALUES (42);", مؤشر_من(0), مؤشر_من(0), مؤشر_من(0)) }
    اطبع_عدد(rc)

    متغير stmt_slot: مؤشر
    غير_آمن { stmt_slot = ذاكرة_احصل(8) }
    غير_آمن { rc = sqlite3_prepare_v2(db, "SELECT x FROM t;", -1, stmt_slot, مؤشر_من(0)) }
    اطبع_عدد(rc)
    متغير stmt: مؤشر
    غير_آمن { stmt = مؤشر_من(مؤشر_احصل(stmt_slot)) }

    متغير step_rc: عدد32
    غير_آمن { step_rc = sqlite3_step(stmt) }
    اطبع_عدد(step_rc)
    متغير col: عدد32
    غير_آمن { col = sqlite3_column_int(stmt, 0) }
    اطبع_عدد(col)

    متغير fin: عدد32
    غير_آمن { fin = sqlite3_finalize(stmt) }
    اطبع_عدد(fin)

    متغير close_rc: عدد32
    غير_آمن { close_rc = sqlite3_close(db) }
    اطبع_عدد(close_rc)

    غير_آمن { ذاكرة_أرجع(slot) }
    غير_آمن { ذاكرة_أرجع(stmt_slot) }
}
"#;

#[test]
fn ctrl_allowed_all_types() {
    let src = "خارجي \"sym\" دالة ف(أ: عدد, ب: عدد64, ج: عدد32, د: عشري, ه: عشري64, و: نص, ز: مؤشر) -> عدد32\n";
    for profile in ["debug", "release"] {
        for arena in [false, true] {
            let (code, combined, _, ir_exists) = run_case(profile, arena, src, &["--stop-after", "ir"]);
            assert_eq!(code, 0, "ctrl_allowed_all_types failed ({profile}, arena={arena}):\n{combined}");
            assert!(ir_exists, "IR missing ({profile}, arena={arena})");
            assert!(combined.contains("declare i32 @sym(i64, i64, i32, double, double, i8*, i8*)"), "{combined}");
        }
    }
}

#[test]
fn ctrl_void_return() {
    let src = "خارجي \"sym\" دالة ف(أ: عدد)\n";
    for profile in ["debug", "release"] {
        for arena in [false, true] {
            let (code, combined, _, ir_exists) = run_case(profile, arena, src, &["--stop-after", "ir"]);
            assert_eq!(code, 0, "ctrl_void_return failed ({profile}, arena={arena}):\n{combined}");
            assert!(ir_exists);
            assert!(combined.contains("declare void @sym(i64)"), "{combined}");
        }
    }
}

#[test]
fn ctrl_rejected_bool() {
    let src = "خارجي \"sym\" دالة ف(أ: منطقي) -> عدد\n";
    for profile in ["debug", "release"] {
        for arena in [false, true] {
            let (code, combined, exe_exists, _) = run_case(profile, arena, src, &[]);
            assert_ne!(code, 0, "ctrl_rejected_bool must fail ({profile}, arena={arena})");
            assert!(!exe_exists, "no exe ({profile}, arena={arena})");
            assert!(combined.contains("غير مدعوم"), "{combined}");
            assert!(combined.contains("E20003"), "{combined}");
        }
    }
}

#[test]
fn ctrl_rejected_char() {
    let src = "خارجي \"sym\" دالة ف(أ: حرف) -> عدد\n";
    for profile in ["debug", "release"] {
        for arena in [false, true] {
            let (code, _, exe_exists, _) = run_case(profile, arena, src, &[]);
            assert_ne!(code, 0);
            assert!(!exe_exists);
        }
    }
}

#[test]
fn ctrl_rejected_byte() {
    let src = "خارجي \"sym\" دالة ف(أ: بايت) -> عدد\n";
    for profile in ["debug", "release"] {
        for arena in [false, true] {
            let (code, _, exe_exists, _) = run_case(profile, arena, src, &[]);
            assert_ne!(code, 0);
            assert!(!exe_exists);
        }
    }
}

#[test]
fn ctrl_rejected_float32() {
    let src = "خارجي \"sym\" دالة ف(أ: عشري32) -> عدد\n";
    for profile in ["debug", "release"] {
        for arena in [false, true] {
            let (code, _, exe_exists, _) = run_case(profile, arena, src, &[]);
            assert_ne!(code, 0);
            assert!(!exe_exists);
        }
    }
}

#[test]
fn ctrl_rejected_array() {
    let src = "خارجي \"sym\" دالة ف(أ: مصفوفة<عدد>) -> عدد\n";
    for profile in ["debug", "release"] {
        for arena in [false, true] {
            let (code, _, exe_exists, _) = run_case(profile, arena, src, &[]);
            assert_ne!(code, 0);
            assert!(!exe_exists);
        }
    }
}

#[test]
fn ctrl_rejected_unknown() {
    let src = "خارجي \"sym\" دالة ف(أ: غير_معروف) -> عدد\n";
    for profile in ["debug", "release"] {
        for arena in [false, true] {
            let (code, _, exe_exists, _) = run_case(profile, arena, src, &[]);
            assert_ne!(code, 0);
            assert!(!exe_exists);
        }
    }
}

#[test]
fn ctrl_link_missing_value() {
    let src = "دالة رئيسية() -> عدد { أرجع 0 }\n";
    for profile in ["debug", "release"] {
        let (code, _, _, _) = run_case(profile, false, src, &["--link-lib"]);
        assert_eq!(code, 2);
    }
}

#[test]
fn ctrl_link_dash_value() {
    let src = "دالة رئيسية() -> عدد { أرجع 0 }\n";
    for profile in ["debug", "release"] {
        let (code, _, _, _) = run_case(profile, false, src, &["--link-lib", "-foo"]);
        assert_eq!(code, 2);
    }
}

#[test]
fn ctrl_pkg_build_accepts_link_options() {
    for profile in ["debug", "release"] {
        let dir = tempfile::tempdir().expect("workspace");
        fs::write(dir.path().join("shahin.toml"), "[package]\nname = \"t\"\nversion = \"0.1.0\"\n").unwrap();
        fs::create_dir_all(dir.path().join("src")).unwrap();
        fs::write(dir.path().join("src").join("main.sha"), "دالة رئيسية() -> عدد { أرجع 0 }\n").unwrap();
        let out = Command::new(bin_path(profile))
            .args(["--pkg", "build", "--link-lib", "m", "--link-dir", "."])
            .current_dir(dir.path())
            .output()
            .expect("run");
        assert_ne!(out.status.code(), Some(2), "pkg build rejected link options ({profile})");
    }
}

#[test]
fn ctrl_sqlite_success() {
    let implib = sqlite_implib_dir();
    let implib_str = implib.to_string_lossy().to_string();
    for profile in ["debug", "release"] {
        for arena in [false, true] {
            let (code, combined, exe_exists, _) = run_case(
                profile,
                arena,
                SQLITE_SRC,
                &["--link-dir", &implib_str, "--link-lib", "winsqlite3"],
            );
            assert_eq!(code, 0, "sqlite failed ({profile}, arena={arena}):\n{combined}");
            assert!(exe_exists, "no exe ({profile}, arena={arena})");
            assert!(combined.contains("3053004"), "{combined}");
            assert!(combined.contains("42"), "{combined}");
            assert!(!combined.to_uppercase().contains("MEMORY LEAK"), "{combined}");
        }
    }
}

#[test]
fn ctrl_link_without_library_fails() {
    for profile in ["debug", "release"] {
        for arena in [false, true] {
            let (code, combined, exe_exists, _) = run_case(profile, arena, SQLITE_SRC, &[]);
            assert_ne!(code, 0, "must fail without lib ({profile}, arena={arena})");
            assert!(!exe_exists, "no exe ({profile}, arena={arena})");
            let _ = combined;
        }
    }
}

fn build_c_int32_lib(dir: &std::path::Path) {
    let c_path = dir.join("int32_abi.c");
    fs::write(
        &c_path,
        "#include <stdint.h>\nint32_t shahin_add32(int32_t a, int32_t b) { return a + b; }\nint32_t shahin_scale32(int32_t a, int32_t b) { return a * b + 1; }\nint64_t shahin_echo64(int64_t x) { return x; }\n",
    )
    .expect("write C");
    let w64 = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("w64devkit");
    let status = Command::new(w64.join("bin").join("gcc.exe"))
        .args(["-c", "int32_abi.c", "-o", "int32_abi.o"])
        .current_dir(dir)
        .status()
        .expect("gcc");
    assert!(status.success(), "gcc failed to build int32 C library");
    let status = Command::new(w64.join("bin").join("ar.exe"))
        .args(["rcs", "libshahin_i32_abi.a", "int32_abi.o"])
        .current_dir(dir)
        .status()
        .expect("ar");
    assert!(status.success(), "ar failed to build libshahin_i32_abi.a");
}

fn compile_and_run(
    profile: &str,
    arena: bool,
    dir: &std::path::Path,
    source: &str,
    extra_args: &[&str],
) -> (i32, String, String, String) {
    let source_path = dir.join("main.sha");
    fs::write(&source_path, source).expect("write source");
    let mut cmd = Command::new(bin_path(profile));
    cmd.arg(&source_path).current_dir(dir);
    if arena {
        cmd.arg("--arena");
    }
    for a in extra_args {
        cmd.arg(*a);
    }
    let out = cmd.output().expect("run shahin");
    let code = out.status.code().unwrap_or(-99);
    let combined = format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if code != 0 {
        return (code, combined, String::new(), String::new());
    }
    let ir = fs::read_to_string(dir.join("output.exe.ll")).unwrap_or_default();
    let run = Command::new(dir.join("output.exe"))
        .current_dir(dir)
        .output();
    match run {
        Ok(r) => {
            let run_code = r.status.code().unwrap_or(-99);
            let run_out = String::from_utf8_lossy(&r.stdout).to_string();
            let run_err = String::from_utf8_lossy(&r.stderr).to_string();
            (run_code, format!("{combined}\n{}", run_err), run_out, ir)
        }
        Err(e) => (-99, format!("{combined}\nrun failed: {e}"), String::new(), ir),
    }
}

#[test]
fn p3_f1_i32_return_and_arg_abi_casts_both_routes() {
    let g4_probe = r#"دالة جمع32(أ: عدد32, ب: عدد32) -> عدد32 {
    رجع أ + ب
}
دالة رئيسية() -> عدد {
    متغير س: عدد32
    س = جمع32(2, 3)
    اطبع_عدد(س)
    أرجع 0
}
"#;
    let c_probe = r#"خارجي "shahin_add32" دالة add32(أ: عدد32, ب: عدد32) -> عدد32
خارجي "shahin_scale32" دالة scale32(أ: عدد32, ب: عدد32) -> عدد32
دالة جمع32(أ: عدد32, ب: عدد32) -> عدد32 {
    رجع أ + ب
}
دالة رئيسية() -> عدد {
    متغير أ: عدد32
    أ = 10
    متغير ب: عدد32
    ب = 20
    متغير ر: عدد32
    غير_آمن { ر = add32(أ, ب) }
    اطبع_عدد(ر)
    متغير ل: عدد32
    غير_آمن { ل = add32(2, 3) }
    اطبع_عدد(ل)
    متغير ع: عدد32
    ع = جمع32(أ, ب)
    اذا (ر == ع) {
        اطبع_عدد(1)
    } والا {
        اطبع_عدد(0)
    }
    متغير ك: عدد32
    غير_آمن { ك = scale32(ر, 2) }
    اطبع_عدد(ك)
    أرجع 0
}
"#;
    for profile in ["debug", "release"] {
        for arena in [false, true] {
            // G4 probe: Shahin عدد32 return cast must be valid IR and print 5.
            let dir = tempfile::tempdir().expect("workspace");
            let (code, combined, run_out, ir) =
                compile_and_run(profile, arena, dir.path(), g4_probe, &[]);
            assert!(
                !combined.contains("%%"),
                "G4 probe has malformed %% IR ({profile}, arena={arena}):\n{combined}"
            );
            assert_eq!(
                code, 0,
                "G4 probe run failed ({profile}, arena={arena}):\n{combined}"
            );
            assert!(
                !ir.contains("%%"),
                "G4 probe IR has %% ({profile}, arena={arena}):\n{ir}"
            );
            assert!(
                ir.contains(" = sext i32 %") && ir.contains(" = trunc i64 %"),
                "G4 probe must emit valid sext/trunc casts ({profile}, arena={arena}):\n{ir}"
            );
            let lines: Vec<&str> = run_out.lines().map(|l| l.trim()).collect();
            assert_eq!(
                lines,
                vec!["5"],
                "G4 probe must print 5 ({profile}, arena={arena})\n{combined}"
            );

            // C int32_t externs: عدد32 args and returns across the C boundary.
            let dir = tempfile::tempdir().expect("workspace");
            build_c_int32_lib(dir.path());
            let dir_str = dir.path().to_string_lossy().to_string();
            let (code, combined, run_out, ir) = compile_and_run(
                profile,
                arena,
                dir.path(),
                c_probe,
                &["--link-dir", &dir_str, "--link-lib", "shahin_i32_abi"],
            );
            assert_eq!(
                code, 0,
                "C int32 probe failed ({profile}, arena={arena}):\n{combined}\n{ir}"
            );
            assert!(
                !combined.contains("%%") && !ir.contains("%%"),
                "C int32 probe IR has %% ({profile}, arena={arena}):\n{ir}"
            );
            assert!(
                ir.contains("declare i32 @shahin_add32(i32, i32)"),
                "missing i32 declare for shahin_add32 ({profile}, arena={arena}):\n{ir}"
            );
            assert!(
                ir.contains("declare i32 @shahin_scale32(i32, i32)"),
                "missing i32 declare for shahin_scale32 ({profile}, arena={arena}):\n{ir}"
            );
            assert!(
                ir.contains(" = sext i32 %") && ir.contains(" = trunc i64 %"),
                "C int32 probe must emit valid sext/trunc casts ({profile}, arena={arena}):\n{ir}"
            );
            assert!(
                !combined.to_uppercase().contains("MEMORY LEAK"),
                "unexpected leak line ({profile}, arena={arena}):\n{combined}"
            );
            let lines: Vec<&str> = run_out.lines().map(|l| l.trim()).collect();
            assert_eq!(
                lines,
                vec!["30", "5", "1", "61"],
                "C int32 probe output mismatch ({profile}, arena={arena}):\n{run_out}\n{combined}"
            );
        }
    }
}

#[test]
fn ctrl6_c_bound_call_signatures_match_declared_abi() {
    let source = r#"خارجي "shahin_add32" دالة add32(أ: عدد32, ب: عدد32) -> عدد32
خارجي "shahin_scale32" دالة scale32(أ: عدد32, ب: عدد32) -> عدد32
خارجي "shahin_echo64" دالة echo64(ق: عدد64) -> عدد64
دالة رئيسية() -> عدد {
    متغير أ: عدد32
    أ = 10
    متغير ب: عدد32
    ب = 20
    متغير ر: عدد32
    غير_آمن { ر = add32(أ, ب) }
    متغير ل: عدد32
    غير_آمن { ل = add32(2, 3) }
    متغير ك: عدد32
    غير_آمن { ك = scale32(ر, 2) }
    اطبع_عدد(ك)
    متغير ن: عدد64
    غير_آمن { ن = echo64(ك) }
    اطبع_عدد(ن)
    أرجع 0
}
"#;
    for profile in ["debug", "release"] {
        for arena in [false, true] {
            let dir = tempfile::tempdir().expect("workspace");
            build_c_int32_lib(dir.path());
            let dir_str = dir.path().to_string_lossy().to_string();
            let (code, combined, run_out, ir) = compile_and_run(
                profile,
                arena,
                dir.path(),
                source,
                &["--link-dir", &dir_str, "--link-lib", "shahin_i32_abi"],
            );
            assert_eq!(
                code, 0,
                "compile failed ({profile}, arena={arena}):\n{combined}\n{ir}"
            );
            assert!(ir.contains("declare i32 @shahin_add32(i32, i32)"), "{ir}");
            assert!(ir.contains("declare i32 @shahin_scale32(i32, i32)"), "{ir}");
            assert!(ir.contains("declare i64 @shahin_echo64(i64)"), "{ir}");
            let mut checked_i32_calls = 0usize;
            let mut checked_i64_calls = 0usize;
            for line in ir.lines().map(|l| l.trim()) {
                if line.contains("call i32 @shahin_add32(") || line.contains("call i32 @shahin_scale32(") {
                    let args = line
                        .split_once('(')
                        .map(|(_, rest)| rest.trim_end_matches(')'))
                        .unwrap_or("");
                    assert!(
                        !args.contains("i64"),
                        "C i32 callee receives i64 argument ({profile}, arena={arena}): {line}\n{ir}"
                    );
                    for arg in args.split(',') {
                        assert!(
                            arg.trim().starts_with("i32 "),
                            "C i32 callee argument is not i32 ({profile}, arena={arena}): {line}\n{ir}"
                        );
                    }
                    checked_i32_calls += 1;
                }
                if line.contains("call i64 @shahin_echo64(") {
                    let args = line
                        .split_once('(')
                        .map(|(_, rest)| rest.trim_end_matches(')'))
                        .unwrap_or("");
                    assert!(
                        !args.contains("i32"),
                        "C i64 callee receives i32 argument ({profile}, arena={arena}): {line}\n{ir}"
                    );
                    for arg in args.split(',') {
                        assert!(
                            arg.trim().starts_with("i64 "),
                            "C i64 callee argument is not i64 ({profile}, arena={arena}): {line}\n{ir}"
                        );
                    }
                    checked_i64_calls += 1;
                }
            }
            assert_eq!(
                checked_i32_calls, 3,
                "expected three C i32 call sites ({profile}, arena={arena}):\n{ir}"
            );
            assert_eq!(
                checked_i64_calls, 1,
                "expected one C i64 call site ({profile}, arena={arena}):\n{ir}"
            );
            assert!(
                ir.contains(" = trunc i64 "),
                "expected i64 to i32 trunc for C i32 params ({profile}, arena={arena}):\n{ir}"
            );
            assert!(
                ir.contains(" = sext i32 "),
                "expected i32 to i64 sext for C i64 params ({profile}, arena={arena}):\n{ir}"
            );
            assert!(
                !ir.contains("%%"),
                "malformed IR ({profile}, arena={arena}):\n{ir}"
            );
            assert!(
                !combined.to_uppercase().contains("MEMORY LEAK"),
                "unexpected leak line ({profile}, arena={arena}):\n{combined}"
            );
            let lines: Vec<&str> = run_out.lines().map(|l| l.trim()).collect();
            assert_eq!(
                lines,
                vec!["61", "61"],
                "C call signature probe output mismatch ({profile}, arena={arena}):\n{run_out}\n{combined}"
            );
        }
    }
}
