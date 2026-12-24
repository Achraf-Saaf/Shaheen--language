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
