#![cfg(target_os = "windows")]
//! P3/F1 — C-bound `خارجي` ABI controls.
//! Frozen preregistration: docs/compiler/AO-P3-F1-EXTERN-C-ABI-PREREG-01.md.
//!
//! Every control runs its program on both routes (Legacy default and Arena
//! `--arena`) using the production `shahin` binary built for the current
//! Cargo profile; run the target in debug and in release to cover both
//! profiles. Output executables and C libraries are generated inside unique
//! temporary directories; nothing is added to the repository.
//!
//! CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn shahin_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_shahin"))
}

fn set_toolchain_env(cmd: &mut Command) {
    cmd.env("SHAHIN_LLVM_PREFIX", common::toolchain::llvm_prefix());
    cmd.env("SHAHIN_W64DEVKIT", common::toolchain::w64devkit());
}

fn c_tool(name: &str) -> PathBuf {
    let bundled = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("w64devkit")
        .join("bin")
        .join(format!("{name}.exe"));
    if bundled.is_file() {
        bundled
    } else {
        PathBuf::from(name)
    }
}

fn combined_output(out: &Output) -> String {
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn compile_in(dir: &Path, arena: bool, source: &str, extra_args: &[&str]) -> (i32, String) {
    let source_path = dir.join("main.sha");
    fs::write(&source_path, source).expect("write source");
    let mut cmd = Command::new(shahin_bin());
    cmd.arg(&source_path).current_dir(dir);
    if arena {
        cmd.arg("--arena");
    }
    for a in extra_args {
        cmd.arg(a);
    }
    set_toolchain_env(&mut cmd);
    let out = cmd.output().expect("run shahin");
    (out.status.code().unwrap_or(-99), combined_output(&out))
}

struct Case {
    code: i32,
    combined: String,
    exe_exists: bool,
    ir_exists: bool,
    ir: String,
}

fn run_case(arena: bool, source: &str, extra_args: &[&str]) -> Case {
    let dir = tempfile::tempdir().expect("workspace");
    let (code, combined) = compile_in(dir.path(), arena, source, extra_args);
    let exe_exists = dir.path().join("output.exe").is_file();
    let ir_path = dir.path().join("output.exe.ll");
    let ir_exists = ir_path.is_file();
    let ir = fs::read_to_string(&ir_path).unwrap_or_default();
    Case {
        code,
        combined,
        exe_exists,
        ir_exists,
        ir,
    }
}

fn compile_and_run(
    arena: bool,
    dir: &Path,
    source: &str,
    extra_args: &[&str],
) -> (i32, String, String, String) {
    let (code, combined) = compile_in(dir, arena, source, extra_args);
    let ir = fs::read_to_string(dir.join("output.exe.ll")).unwrap_or_default();
    if code != 0 {
        return (code, combined, String::new(), ir);
    }
    let run = Command::new(dir.join("output.exe"))
        .current_dir(dir)
        .output();
    match run {
        Ok(r) => {
            let run_code = r.status.code().unwrap_or(-99);
            let run_out = String::from_utf8_lossy(&r.stdout).to_string();
            let run_err = String::from_utf8_lossy(&r.stderr).to_string();
            (
                run_code,
                format!("{combined}\n{run_err}"),
                run_out,
                ir,
            )
        }
        Err(e) => (-99, format!("{combined}\nrun failed: {e}"), String::new(), ir),
    }
}

fn build_c_lib(dir: &Path, lib_name: &str, stem: &str, c_source: &str) -> PathBuf {
    fs::create_dir_all(dir).expect("mkdir lib dir");
    let c_name = format!("{stem}.c");
    let o_name = format!("{stem}.o");
    let lib_file = format!("lib{lib_name}.a");
    fs::write(dir.join(&c_name), c_source).expect("write C source");
    let status = Command::new(c_tool("gcc"))
        .arg("-c")
        .arg(&c_name)
        .arg("-o")
        .arg(&o_name)
        .current_dir(dir)
        .status()
        .expect("run gcc");
    assert!(status.success(), "gcc failed for {stem}");
    let status = Command::new(c_tool("ar"))
        .arg("rcs")
        .arg(&lib_file)
        .arg(&o_name)
        .current_dir(dir)
        .status()
        .expect("run ar");
    assert!(status.success(), "ar failed for {lib_file}");
    dir.join(&lib_file)
}

fn lines_of(stdout: &str) -> Vec<&str> {
    stdout.lines().map(|l| l.trim()).collect()
}

const SCALAR_LIB_C: &str = r#"
#include <stdint.h>
#include <string.h>
#include <stdlib.h>

int64_t Add64_AB(int64_t a, int64_t b) { return a + b + 10000000000LL; }
int32_t Mul32_9(int32_t a, int32_t b) { return a * b - 3; }
double ScaleDouble(double x) { return x * 2.5; }
int64_t StrLen_C(const char *s) { return (int64_t)strlen(s); }
int64_t AddViaPtr(void *p, int64_t delta) { int64_t *q = (int64_t *)p; *q += delta; return *q; }
void Noop_Void(void) { }
"#;

const INT_ABI_LIB_C: &str = r#"
#include <stdint.h>

int32_t shahin_add32(int32_t a, int32_t b) { return a + b; }
int32_t shahin_scale32(int32_t a, int32_t b) { return a * b + 1; }
int64_t shahin_echo64(int64_t x) { return x; }
"#;

// ─── Control 1 ───────────────────────────────────────────────────────────
#[test]
fn p3_f1_c_abi_scalar_pointer_names_both_routes() {
    // All closed ABI spellings (including aliases and void spellings) map to
    // the frozen LLVM signatures on both routes.
    let spellings = r#"خارجي "sym1" دالة ف(أ: عدد, ب: عدد64, ج: عدد32, د: عشري, ه: عشري64, و: نص, ز: مؤشر) -> عدد32
خارجي "sym2" دالة g(a: i64, b: i32, c: f64) -> void
خارجي "sym3" دالة h(a: عدد) -> فراغ
خارجي "sym4" دالة k(a: عدد) -> فارغ
خارجي "sym5" دالة v(a: عدد)
دالة رئيسية() -> عدد { أرجع 0 }
"#;
    for arena in [false, true] {
        let c = run_case(arena, spellings, &["--stop-after", "ir"]);
        assert_eq!(
            c.code, 0,
            "closed ABI spellings must compile (arena={arena}):\n{}",
            c.combined
        );
        assert!(c.ir_exists, "IR missing for closed ABI spellings (arena={arena})");
        for line in [
            "declare i32 @sym1(i64, i64, i32, double, double, i8*, i8*)",
            "declare void @sym2(i64, i32, double)",
            "declare void @sym3(i64)",
            "declare void @sym4(i64)",
            "declare void @sym5(i64)",
        ] {
            assert!(
                c.ir.lines().any(|l| l.trim() == line),
                "missing exact declare `{line}` (arena={arena}):\n{}",
                c.ir
            );
        }
    }

    // Real local static C library covering i64, i32, double, char*/void*, void,
    // and an uppercase/digit/underscore C symbol.
    let source = r#"خارجي "Add64_AB" دالة add64(أ: عدد, ب: عدد) -> عدد64
خارجي "Mul32_9" دالة mul32(أ: عدد32, ب: عدد32) -> عدد32
خارجي "ScaleDouble" دالة scale(س: عشري) -> عشري
خارجي "StrLen_C" دالة strlen_c(س: نص) -> عدد64
خارجي "AddViaPtr" دالة add_via_ptr(م: مؤشر, د: عدد) -> عدد64
خارجي "Noop_Void" دالة noop() -> فراغ
دالة رئيسية() -> عدد {
    متغير x: عدد
    غير_آمن { x = add64(7, 8) }
    اطبع_عدد(x)
    متغير m: عدد32
    غير_آمن { m = mul32(6, 7) }
    اطبع_عدد(m)
    متغير d: عشري
    غير_آمن { d = scale(4.0) }
    اطبع_عشري(d)
    متغير l: عدد64
    غير_آمن { l = strlen_c("hello") }
    اطبع_عدد(l)
    متغير p: مؤشر
    غير_آمن { p = ذاكرة_احصل(8) }
    غير_آمن { مؤشر_عين(p, 5) }
    غير_آمن { x = add_via_ptr(p, 10) }
    اطبع_عدد(x)
    غير_آمن { noop() }
    غير_آمن { ذاكرة_أرجع(p) }
    أرجع 0
}
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        build_c_lib(dir.path(), "shahin_f1_scalar", "scalar", SCALAR_LIB_C);
        let dir_str = dir.path().to_string_lossy().to_string();
        let (code, combined, stdout, ir) = compile_and_run(
            arena,
            dir.path(),
            source,
            &["--link-dir", &dir_str, "--link-lib", "shahin_f1_scalar"],
        );
        assert_eq!(
            code, 0,
            "scalar C library run failed (arena={arena}):\n{combined}\n{ir}"
        );
        for line in [
            "declare i64 @Add64_AB(i64, i64)",
            "declare i32 @Mul32_9(i32, i32)",
            "declare double @ScaleDouble(double)",
            "declare i64 @StrLen_C(i8*)",
            "declare i64 @AddViaPtr(i8*, i64)",
            "declare void @Noop_Void()",
        ] {
            assert!(
                ir.lines().any(|l| l.trim() == line),
                "missing exact declare `{line}` (arena={arena}):\n{ir}"
            );
        }
        for forbidden in [
            "w_Add64_AB",
            "w_Mul32_9",
            "w_ScaleDouble",
            "w_StrLen_C",
            "w_AddViaPtr",
            "w_Noop_Void",
        ] {
            assert!(
                !ir.contains(forbidden),
                "sanitized C-bound symbol `{forbidden}` leaked into IR (arena={arena}):\n{ir}"
            );
        }
        assert!(
            !combined.contains("[تحذير ربط]"),
            "unexpected link warning for declared C symbol (arena={arena}):\n{combined}"
        );
        assert!(
            !combined.to_uppercase().contains("MEMORY LEAK"),
            "unexpected leak line (arena={arena}):\n{combined}"
        );
        assert_eq!(
            lines_of(&stdout),
            vec!["10000000015", "39", "10.000000", "5", "15"],
            "scalar C library output mismatch (arena={arena}):\n{stdout}\n{combined}"
        );
    }
}

// ─── Control 2 ───────────────────────────────────────────────────────────
#[cfg(windows)]
fn sqlite_link_args() -> (tempfile::TempDir, Vec<String>) {
    let dir = std::env::temp_dir().join("shahin_sqlite_implib_ctrl");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir sqlite implib");
    let gendef = c_tool("gendef");
    let dlltool = c_tool("dlltool");
    let status = Command::new(gendef)
        .arg("C:/Windows/System32/winsqlite3.dll")
        .current_dir(&dir)
        .status()
        .expect("gendef");
    assert!(status.success(), "gendef failed");
    let status = Command::new(dlltool)
        .args([
            "-d",
            "winsqlite3.def",
            "-D",
            "winsqlite3.dll",
            "-l",
            "libwinsqlite3.a",
        ])
        .current_dir(&dir)
        .status()
        .expect("dlltool");
    assert!(status.success(), "dlltool failed");
    let dir_str = dir.to_string_lossy().to_string();
    let guard = tempfile::tempdir().expect("tempdir placeholder");
    // Caller keeps the implib directory alive until after compilation; the
    // directory lives under temp and is stable for the duration of the test.
    let _ = guard;
    (
        tempfile::tempdir().expect("tempdir placeholder"),
        vec![
            "--link-dir".to_string(),
            dir_str,
            "--link-lib".to_string(),
            "winsqlite3".to_string(),
        ],
    )
}

#[cfg(not(windows))]
fn sqlite_link_args() -> (tempfile::TempDir, Vec<String>) {
    let dir = tempfile::tempdir().expect("tempdir sqlite stub");
    let libs = dir.path().join("libs");
    build_c_lib(
        &libs,
        "winsqlite3",
        "sqlite_stub",
        r#"
#include <stdint.h>
#include <stdlib.h>
typedef struct { int64_t v; } StubDb;
int32_t sqlite3_libversion_number(void) { return 3053004; }
int32_t sqlite3_open(const char *f, void *pp) { (void)f; StubDb *d = malloc(sizeof *d); d->v = 1; *(void**)pp = d; return 0; }
int32_t sqlite3_close(void *db) { free(db); return 0; }
int32_t sqlite3_exec(void *db, const char *s, void *cb, void *a, void *e) { (void)db;(void)s;(void)cb;(void)a;(void)e; return 0; }
int32_t sqlite3_prepare_v2(void *db, const char *s, int32_t n, void *ps, void *pt) { (void)db;(void)s;(void)n;(void)pt; int64_t *st = malloc(sizeof *st); *st = 42; *(void**)ps = st; return 0; }
int32_t sqlite3_step(void *st) { (void)st; return 100; }
int32_t sqlite3_column_int(void *st, int32_t i) { (void)st;(void)i; return 42; }
int32_t sqlite3_finalize(void *st) { free(st); return 0; }
"#,
    );
    let dir_str = libs.to_string_lossy().to_string();
    (
        dir,
        vec![
            "--link-dir".to_string(),
            dir_str,
            "--link-lib".to_string(),
            "winsqlite3".to_string(),
        ],
    )
}

const SQLITE_E2E_SRC: &str = r#"خارجي "sqlite3_libversion_number" دالة sqlite3_libversion_number() -> عدد32
خارجي "sqlite3_open" دالة sqlite3_open(filename: نص, ppDb: مؤشر) -> عدد32
خارجي "sqlite3_close" دالة sqlite3_close(db: مؤشر) -> عدد32
خارجي "sqlite3_exec" دالة sqlite3_exec(db: مؤشر, sql: نص, callback: مؤشر, arg: مؤشر, errmsg: مؤشر) -> عدد32
خارجي "sqlite3_prepare_v2" دالة sqlite3_prepare_v2(db: مؤشر, sql: نص, nByte: عدد32, ppStmt: مؤشر, pzTail: مؤشر) -> عدد32
خارجي "sqlite3_step" دالة sqlite3_step(stmt: مؤشر) -> عدد32
خارجي "sqlite3_column_int" دالة sqlite3_column_int(stmt: مؤشر, iCol: عدد32) -> عدد32
خارجي "sqlite3_finalize" دالة sqlite3_finalize(stmt: مؤشر) -> عدد32

دالة رئيسية() -> عدد {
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
    متغير dbn: عدد
    غير_آمن { dbn = مؤشر_إلى_عدد(db) }
    متغير nonnull: عدد
    اذا (dbn != 0) { nonnull = 1 } والا { nonnull = 0 }
    اطبع_عدد(nonnull)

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
    متغير stmtn: عدد
    غير_آمن { stmtn = مؤشر_إلى_عدد(stmt) }
    متغير stmt_ok: عدد
    اذا (stmtn != 0) { stmt_ok = 1 } والا { stmt_ok = 0 }
    اطبع_عدد(stmt_ok)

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
    أرجع 0
}
"#;

#[test]
fn p3_f1_sqlite_real_library_e2e_both_routes() {
    let (_guard, link_args) = sqlite_link_args();
    let extra: Vec<&str> = link_args.iter().map(String::as_str).collect();
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let (code, combined, stdout, ir) =
            compile_and_run(arena, dir.path(), SQLITE_E2E_SRC, &extra);
        assert_eq!(
            code, 0,
            "SQLite e2e run failed (arena={arena}):\n{combined}\n{ir}"
        );
        assert!(
            ir.lines().any(|l| l.trim() == "declare i32 @sqlite3_open(i8*, i8*)"),
            "missing exact sqlite3_open declare (arena={arena}):\n{ir}"
        );
        assert!(
            ir.contains("call i32 @sqlite3_libversion_number()"),
            "missing direct sqlite3_libversion_number call (arena={arena}):\n{ir}"
        );
        assert!(
            !combined.contains("[تحذير ربط]"),
            "unexpected link warning for SQLite symbols (arena={arena}):\n{combined}"
        );
        assert!(
            !combined.to_uppercase().contains("MEMORY LEAK"),
            "unexpected leak line (arena={arena}):\n{combined}"
        );
        let lines = lines_of(&stdout);
        assert_eq!(
            lines.len(),
            11,
            "unexpected SQLite output line count (arena={arena}):\n{stdout}\n{combined}"
        );
        let version: i64 = lines[0]
            .parse()
            .unwrap_or_else(|_| panic!("version line is not an integer (arena={arena}): {stdout}"));
        assert!(
            version >= 3_000_000,
            "SQLite version number too small (arena={arena}): {version}\n{stdout}"
        );
        assert_eq!(
            &lines[1..],
            &["0", "1", "0", "0", "0", "1", "100", "42", "0", "0"],
            "SQLite proof mismatch (arena={arena}):\n{stdout}\n{combined}"
        );
    }
}

// ─── Control 3 ───────────────────────────────────────────────────────────
#[test]
fn p3_f1_unsupported_c_types_rejected_both_routes() {
    let struct_prefix = "هيكل نقطة { س: عدد }\n";
    let cases: Vec<(&str, String)> = vec![
        ("", "خارجي \"sym\" دالة ف(أ: منطقي) -> عدد".to_string()),
        ("", "خارجي \"sym\" دالة ف(أ: حرف) -> عدد".to_string()),
        ("", "خارجي \"sym\" دالة ف(أ: بايت) -> عدد".to_string()),
        ("", "خارجي \"sym\" دالة ف(أ: عشري32) -> عدد".to_string()),
        ("", "خارجي \"sym\" دالة ف(أ: مصفوفة<عدد>) -> عدد".to_string()),
        ("", "خارجي \"sym\" دالة ف(أ: &عدد) -> عدد".to_string()),
        ("", "خارجي \"sym\" دالة ف(أ: اختياري<عدد>) -> عدد".to_string()),
        ("", "خارجي \"sym\" دالة ف(أ: غير_معروف) -> عدد".to_string()),
        ("", "خارجي \"sym\" دالة ف(أ: مؤشر<عدد>) -> عدد".to_string()),
        ("", "خارجي \"sym\" دالة ف(أ: فراغ) -> عدد".to_string()),
        (struct_prefix, "خارجي \"sym\" دالة ف(أ: نقطة) -> عدد".to_string()),
        ("", "خارجي \"sym\" دالة ف() -> منطقي".to_string()),
        ("", "خارجي \"sym\" دالة ف() -> حرف".to_string()),
        ("", "خارجي \"sym\" دالة ف() -> بايت".to_string()),
        ("", "خارجي \"sym\" دالة ف() -> عشري32".to_string()),
        ("", "خارجي \"sym\" دالة ف() -> مصفوفة<عدد>".to_string()),
        ("", "خارجي \"sym\" دالة ف() -> اختياري<عدد>".to_string()),
        ("", "خارجي \"sym\" دالة ف() -> مؤشر<عدد>".to_string()),
        ("", "خارجي \"sym\" دالة ف() -> غير_معروف".to_string()),
        (struct_prefix, "خارجي \"sym\" دالة ف() -> نقطة".to_string()),
    ];
    for (prefix, decl) in cases {
        let source = format!("{prefix}{decl}\nدالة رئيسية() -> عدد {{ أرجع 0 }}\n");
        for arena in [false, true] {
            let c = run_case(arena, &source, &[]);
            assert_ne!(
                c.code, 0,
                "unsupported declaration must fail ({decl}, arena={arena}):\n{}",
                c.combined
            );
            assert!(
                !c.exe_exists,
                "no executable may be produced ({decl}, arena={arena})"
            );
            assert!(
                c.combined.contains("C ABI"),
                "diagnostic must mention C ABI ({decl}, arena={arena}):\n{}",
                c.combined
            );
            assert!(
                c.combined.contains("غير مدعوم"),
                "diagnostic must say unsupported ({decl}, arena={arena}):\n{}",
                c.combined
            );
            assert!(
                c.combined.contains("E20003"),
                "diagnostic must carry E20003 ({decl}, arena={arena}):\n{}",
                c.combined
            );
        }
    }
}

// ─── Control 4 ───────────────────────────────────────────────────────────
#[test]
fn p3_f1_invalid_c_symbol_and_syntax_rejected_both_routes() {
    let invalid_symbols: &[&str] = &[
        "\"\"",
        "\"1abc\"",
        "\"a-b\"",
        "\"a.b\"",
        "\"a b\"",
        "\"a/b\"",
        "\"a\\nb\"",
        "\"دالة\"",
    ];
    for literal in invalid_symbols {
        let source = format!(
            "خارجي {} دالة bad() -> عدد\nدالة رئيسية() -> عدد {{ أرجع 0 }}\n",
            literal
        );
        for arena in [false, true] {
            let c = run_case(arena, &source, &[]);
            assert_ne!(
                c.code, 0,
                "invalid C symbol {literal} must fail (arena={arena}):\n{}",
                c.combined
            );
            assert!(
                !c.exe_exists,
                "invalid C symbol {literal} must not produce an executable (arena={arena})"
            );
            assert!(
                c.combined.contains("رمز C غير صالح"),
                "invalid C symbol {literal} must carry the parser diagnostic (arena={arena}):\n{}",
                c.combined
            );
        }
    }

    // A valid C identifier with `_`, uppercase, and digits is accepted.
    let valid = "خارجي \"A_b9\" دالة ok() -> عدد\nدالة رئيسية() -> عدد { أرجع 0 }\n";
    for arena in [false, true] {
        let c = run_case(arena, valid, &["--stop-after", "ir"]);
        assert_eq!(
            c.code, 0,
            "valid C symbol A_b9 must be accepted (arena={arena}):\n{}",
            c.combined
        );
        assert!(
            c.ir.lines().any(|l| l.trim() == "declare i64 @A_b9()"),
            "valid C symbol declare missing (arena={arena}):\n{}",
            c.ir
        );
    }
}

// ─── Control 5 ───────────────────────────────────────────────────────────
#[test]
fn p3_f1_unsafe_and_call_type_contract_both_routes() {
    let decl = "خارجي \"shahin_echo64\" دالة echo64(ق: عدد64) -> عدد64\n";
    let outside_unsafe = format!(
        "{decl}دالة رئيسية() -> عدد {{\n    متغير x: عدد64\n    x = echo64(5)\n    أرجع 0\n}}\n"
    );
    let wrong_arity = format!(
        "{decl}دالة رئيسية() -> عدد {{\n    متغير x: عدد64\n    غير_آمن {{ x = echo64(1, 2) }}\n    أرجع 0\n}}\n"
    );
    let wrong_type = format!(
        "{decl}دالة رئيسية() -> عدد {{\n    متغير x: عدد64\n    غير_آمن {{ x = echo64(\"not_a_number\") }}\n    أرجع 0\n}}\n"
    );
    let accepted = format!(
        "{decl}دالة رئيسية() -> عدد {{\n    متغير x: عدد64\n    غير_آمن {{ x = echo64(12345) }}\n    اطبع_عدد(x)\n    أرجع 0\n}}\n"
    );

    for arena in [false, true] {
        let c = run_case(arena, &outside_unsafe, &[]);
        assert_ne!(c.code, 0, "call outside غير_آمن must fail (arena={arena}):\n{}", c.combined);
        assert!(!c.exe_exists);
        assert!(
            c.combined.contains("requires an explicit unsafe block"),
            "missing unsafe-boundary diagnostic (arena={arena}):\n{}",
            c.combined
        );

        let c = run_case(arena, &wrong_arity, &[]);
        assert_ne!(c.code, 0, "wrong arity must fail (arena={arena}):\n{}", c.combined);
        assert!(!c.exe_exists);

        let c = run_case(arena, &wrong_type, &[]);
        assert_ne!(c.code, 0, "wrong parameter type must fail (arena={arena}):\n{}", c.combined);
        assert!(!c.exe_exists);

        let dir = tempfile::tempdir().expect("workspace");
        let libs = dir.path().join("libs");
        build_c_lib(&libs, "shahin_abi", "int_abi", INT_ABI_LIB_C);
        let libs_str = libs.to_string_lossy().to_string();
        let (code, combined, stdout, ir) = compile_and_run(
            arena,
            dir.path(),
            &accepted,
            &["--link-dir", &libs_str, "--link-lib", "shahin_abi"],
        );
        assert_eq!(
            code, 0,
            "correct unsafe call must run (arena={arena}):\n{combined}\n{ir}"
        );
        assert_eq!(
            lines_of(&stdout),
            vec!["12345"],
            "correct unsafe call output mismatch (arena={arena}):\n{stdout}\n{combined}"
        );
    }
}

// ─── Control 6 ───────────────────────────────────────────────────────────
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
    for arena in [false, true] {
        // G4 probe: Shahin عدد32 return cast must be valid IR and print 5.
        let dir = tempfile::tempdir().expect("workspace");
        let (code, combined, stdout, ir) =
            compile_and_run(arena, dir.path(), g4_probe, &[]);
        assert!(
            !combined.contains("%%"),
            "G4 probe has malformed %% IR (arena={arena}):\n{combined}"
        );
        assert_eq!(
            code, 0,
            "G4 probe run failed (arena={arena}):\n{combined}"
        );
        assert!(
            !ir.contains("%%"),
            "G4 probe IR has %% (arena={arena}):\n{ir}"
        );
        assert!(
            ir.contains(" = sext i32 %") && ir.contains(" = trunc i64 %"),
            "G4 probe must emit valid sext/trunc casts (arena={arena}):\n{ir}"
        );
        assert_eq!(
            lines_of(&stdout),
            vec!["5"],
            "G4 probe must print 5 (arena={arena})\n{combined}"
        );

        // C int32_t externs: عدد32 args and returns across the C boundary.
        let dir = tempfile::tempdir().expect("workspace");
        build_c_lib(dir.path(), "shahin_i32_abi", "int32_abi", INT_ABI_LIB_C);
        let dir_str = dir.path().to_string_lossy().to_string();
        let (code, combined, stdout, ir) = compile_and_run(
            arena,
            dir.path(),
            c_probe,
            &["--link-dir", &dir_str, "--link-lib", "shahin_i32_abi"],
        );
        assert_eq!(
            code, 0,
            "C int32 probe failed (arena={arena}):\n{combined}\n{ir}"
        );
        assert!(
            !combined.contains("%%") && !ir.contains("%%"),
            "C int32 probe IR has %% (arena={arena}):\n{ir}"
        );
        assert!(
            ir.lines().any(|l| l.trim() == "declare i32 @shahin_add32(i32, i32)"),
            "missing i32 declare for shahin_add32 (arena={arena}):\n{ir}"
        );
        assert!(
            ir.lines().any(|l| l.trim() == "declare i32 @shahin_scale32(i32, i32)"),
            "missing i32 declare for shahin_scale32 (arena={arena}):\n{ir}"
        );
        assert!(
            ir.contains(" = sext i32 %") && ir.contains(" = trunc i64 %"),
            "C int32 probe must emit valid sext/trunc casts (arena={arena}):\n{ir}"
        );
        assert!(
            !combined.to_uppercase().contains("MEMORY LEAK"),
            "unexpected leak line (arena={arena}):\n{combined}"
        );
        assert_eq!(
            lines_of(&stdout),
            vec!["30", "5", "1", "61"],
            "C int32 probe output mismatch (arena={arena}):\n{stdout}\n{combined}"
        );
    }
}

// ─── Control 7 ───────────────────────────────────────────────────────────
#[test]
fn p3_f1_missing_c_symbol_fails_at_link_both_routes() {
    let missing_source = r#"خارجي "shahin_missing_symbol_xyz" دالة missing() -> عدد
دالة رئيسية() -> عدد {
    متغير x: عدد
    غير_آمن { x = missing() }
    أرجع 0
}
"#;
    let valid_source = r#"خارجي "shahin_echo64" دالة echo64(ق: عدد64) -> عدد64
دالة رئيسية() -> عدد {
    متغير x: عدد64
    غير_آمن { x = echo64(5) }
    أرجع 0
}
"#;
    for arena in [false, true] {
        let c = run_case(arena, missing_source, &[]);
        assert_ne!(
            c.code, 0,
            "missing C symbol must fail at link (arena={arena}):\n{}",
            c.combined
        );
        assert!(
            !c.exe_exists,
            "missing C symbol must not leave an executable (arena={arena})"
        );
        assert!(
            c.ir_exists,
            "missing C symbol must reach IR before failing at link (arena={arena}):\n{}",
            c.combined
        );
        assert!(
            !c.combined.contains("E20003"),
            "missing C symbol must not fail as semantic ABI rejection (arena={arena}):\n{}",
            c.combined
        );

        let dir = tempfile::tempdir().expect("workspace");
        let libs = dir.path().join("libs");
        build_c_lib(&libs, "shahin_abi", "int_abi", INT_ABI_LIB_C);
        let c = run_case(arena, valid_source, &[]);
        assert_ne!(
            c.code, 0,
            "valid C symbol without --link-lib must fail at link (arena={arena}):\n{}",
            c.combined
        );
        assert!(
            !c.exe_exists,
            "missing library must not leave an executable (arena={arena})"
        );
        assert!(
            c.ir_exists,
            "missing library case must reach IR (arena={arena}):\n{}",
            c.combined
        );
    }
}

// ─── Control 8 ───────────────────────────────────────────────────────────
#[test]
fn p3_f1_link_cli_options_and_rejection_both_routes() {
    let trivial = "دالة رئيسية() -> عدد { أرجع 0 }\n";
    let reject_cases: &[&[&str]] = &[
        &["--link-lib"],
        &["--link-dir"],
        &["--link-lib", ""],
        &["--link-dir", ""],
        &["--link-lib", "-foo"],
        &["--link-lib", "-Wl,--whole-archive"],
        &["--link-dir", "-Lfoo"],
        &["--link-lib", "bad name"],
        &["--unknown-f1-option"],
    ];
    for extra in reject_cases {
        for arena in [false, true] {
            let c = run_case(arena, trivial, extra);
            assert_eq!(
                c.code, 2,
                "link option {extra:?} must exit 2 (arena={arena}):\n{}",
                c.combined
            );
            assert!(
                !c.exe_exists && !c.ir_exists,
                "rejected link option {extra:?} must leave no artifact (arena={arena})"
            );
        }
    }

    let source = r#"خارجي "shahin_echo64" دالة echo64(ق: عدد64) -> عدد64
دالة رئيسية() -> عدد {
    متغير x: عدد64
    غير_آمن { x = echo64(77) }
    اطبع_عدد(x)
    أرجع 0
}
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let libs = dir.path().join("libs");
        build_c_lib(&libs, "shahin_abi", "int_abi", INT_ABI_LIB_C);
        let libs_str = libs.to_string_lossy().to_string();
        let extra = [
            "--link-dir",
            libs_str.as_str(),
            "--link-dir",
            libs_str.as_str(),
            "--link-lib",
            "shahin_abi",
            "--link-lib",
            "shahin_abi",
        ];
        let (code, combined, stdout, ir) =
            compile_and_run(arena, dir.path(), source, &extra);
        assert_eq!(
            code, 0,
            "repeated link options must be accepted (arena={arena}):\n{combined}\n{ir}"
        );
        assert_eq!(
            lines_of(&stdout),
            vec!["77"],
            "repeated link options output mismatch (arena={arena}):\n{stdout}\n{combined}"
        );
    }
}

// ─── Control 9 ───────────────────────────────────────────────────────────
#[test]
fn p3_f1_link_lib_explicit_path_and_link_dir_forms_both_routes() {
    let source = r#"خارجي "shahin_echo64" دالة echo64(ق: عدد64) -> عدد64
دالة رئيسية() -> عدد {
    متغير x: عدد64
    غير_آمن { x = echo64(77) }
    اطبع_عدد(x)
    أرجع 0
}
"#;
    for arena in [false, true] {
        // 1) --link-dir <dir> --link-lib <name>
        let dir = tempfile::tempdir().expect("workspace");
        let libs = dir.path().join("libs");
        build_c_lib(&libs, "shahin_abi", "int_abi", INT_ABI_LIB_C);
        let libs_str = libs.to_string_lossy().to_string();
        let (code, combined, stdout, ir) = compile_and_run(
            arena,
            dir.path(),
            source,
            &["--link-dir", &libs_str, "--link-lib", "shahin_abi"],
        );
        assert_eq!(
            code, 0,
            "link-dir + name failed (arena={arena}):\n{combined}\n{ir}"
        );
        assert_eq!(lines_of(&stdout), vec!["77"]);

        // 2) explicit relative --link-lib <path-to-.a>
        let dir = tempfile::tempdir().expect("workspace");
        let libs = dir.path().join("libs");
        build_c_lib(&libs, "shahin_abi", "int_abi", INT_ABI_LIB_C);
        let (code, combined, stdout, ir) = compile_and_run(
            arena,
            dir.path(),
            source,
            &["--link-lib", "libs/libshahin_abi.a"],
        );
        assert_eq!(
            code, 0,
            "relative explicit link-lib path failed (arena={arena}):\n{combined}\n{ir}"
        );
        assert_eq!(lines_of(&stdout), vec!["77"]);

        // 3) explicit absolute --link-lib <path-to-.a>
        let dir = tempfile::tempdir().expect("workspace");
        let libs = dir.path().join("libs");
        let lib_path = build_c_lib(&libs, "shahin_abi", "int_abi", INT_ABI_LIB_C);
        let lib_str = lib_path.to_string_lossy().to_string();
        let (code, combined, stdout, ir) = compile_and_run(
            arena,
            dir.path(),
            source,
            &["--link-lib", &lib_str],
        );
        assert_eq!(
            code, 0,
            "absolute explicit link-lib path failed (arena={arena}):\n{combined}\n{ir}"
        );
        assert_eq!(lines_of(&stdout), vec!["77"]);

        // 4) explicit relative path containing spaces
        let dir = tempfile::tempdir().expect("workspace");
        let libs = dir.path().join("lib dir");
        build_c_lib(&libs, "shahin_abi", "int_abi", INT_ABI_LIB_C);
        let (code, combined, stdout, ir) = compile_and_run(
            arena,
            dir.path(),
            source,
            &["--link-lib", "lib dir/libshahin_abi.a"],
        );
        assert_eq!(
            code, 0,
            "explicit path with spaces failed (arena={arena}):\n{combined}\n{ir}"
        );
        assert_eq!(lines_of(&stdout), vec!["77"]);
    }
}

// ─── Control 10 ──────────────────────────────────────────────────────────
fn run_pkg(dir: &Path, args: &[String]) -> Output {
    let mut cmd = Command::new(shahin_bin());
    cmd.args(args).current_dir(dir);
    set_toolchain_env(&mut cmd);
    cmd.output().expect("invoke shahin --pkg")
}

const PKG_MAIN: &str = r#"خارجي "shahin_echo64" دالة echo64(ق: عدد64) -> عدد64
دالة رئيسية() -> عدد {
    متغير x: عدد64
    غير_آمن { x = echo64(77) }
    اطبع_عدد(x)
    أرجع 0
}
"#;

const PKG_TEST: &str = r#"خارجي "shahin_echo64" دالة echo64(ق: عدد64) -> عدد64
دالة رئيسية() -> عدد {
    متغير x: عدد64
    غير_آمن { x = echo64(901) }
    اطبع_عدد(x)
    أرجع 0
}
"#;

#[test]
fn p3_f1_pkg_build_test_propagate_link_options_both_routes() {
    let dir = tempfile::tempdir().expect("tempdir pkg");
    fs::write(
        dir.path().join("shahin.toml"),
        "[package]\nname = \"f1pkg\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    fs::create_dir_all(dir.path().join("src")).unwrap();
    fs::create_dir_all(dir.path().join("tests")).unwrap();
    fs::write(dir.path().join("src").join("main.sha"), PKG_MAIN).unwrap();
    fs::write(dir.path().join("tests").join("t_abi.sha"), PKG_TEST).unwrap();
    let libs = dir.path().join("libs");
    build_c_lib(&libs, "shahin_abi", "int_abi", INT_ABI_LIB_C);
    let libs_str = libs.to_string_lossy().to_string();

    for arena in [false, true] {
        let _ = fs::remove_file(dir.path().join("output.exe"));
        let mut args: Vec<String> = vec!["--pkg".into(), "build".into()];
        if arena {
            args.push("--arena".into());
        }
        args.extend([
            "--link-dir".into(),
            libs_str.clone(),
            "--link-lib".into(),
            "shahin_abi".into(),
        ]);
        let r = run_pkg(dir.path(), &args);
        let out = String::from_utf8_lossy(&r.stdout).into_owned();
        let err = String::from_utf8_lossy(&r.stderr).into_owned();
        assert_eq!(
            r.status.code(),
            Some(0),
            "--pkg build failed (arena={arena})\nSTDOUT:\n{out}\nSTDERR:\n{err}"
        );
        if arena {
            assert!(out.contains("Arena"), "arena marker missing:\n{out}");
        } else {
            assert!(!out.contains("Arena"), "unexpected arena marker:\n{out}");
        }
        let exe = dir.path().join("output.exe");
        assert!(exe.is_file(), "output.exe missing after --pkg build (arena={arena})");
        let run = Command::new(&exe).current_dir(dir.path()).output().expect("run pkg exe");
        assert_eq!(run.status.code(), Some(0));
        assert_eq!(lines_of(&String::from_utf8_lossy(&run.stdout)), vec!["77"]);
        let _ = fs::remove_file(&exe);

        let mut args: Vec<String> = vec!["--pkg".into(), "test".into()];
        if arena {
            args.push("--arena".into());
        }
        args.extend([
            "--link-dir".into(),
            libs_str.clone(),
            "--link-lib".into(),
            "shahin_abi".into(),
        ]);
        let r = run_pkg(dir.path(), &args);
        let out = String::from_utf8_lossy(&r.stdout).into_owned();
        let err = String::from_utf8_lossy(&r.stderr).into_owned();
        assert_eq!(
            r.status.code(),
            Some(0),
            "--pkg test failed (arena={arena})\nSTDOUT:\n{out}\nSTDERR:\n{err}"
        );
        assert!(
            out.contains("النتيجة: 1 ناجح، 0 فاشل"),
            "test summary missing (arena={arena}):\n{out}"
        );
        assert!(out.contains("901"), "test output missing (arena={arena}):\n{out}");
        if arena {
            assert!(out.contains("Arena"), "arena marker missing in test output:\n{out}");
        } else {
            assert!(!out.contains("Arena"), "unexpected arena marker in test output:\n{out}");
        }

        // Rejected link options in the package tail exit 2 with no artifacts.
        let _ = fs::remove_file(dir.path().join("output.exe"));
        for bad in [
            vec!["--pkg", "build", "--link-dir"],
            vec!["--pkg", "build", "--link-lib", "-bad"],
            vec!["--pkg", "test", "--link-lib"],
            vec!["--pkg", "test", "--link-dir", ""],
        ] {
            let bad_args: Vec<String> = bad.iter().map(|s| s.to_string()).collect();
            let r = run_pkg(dir.path(), &bad_args);
            assert_eq!(
                r.status.code(),
                Some(2),
                "rejected pkg link option {bad:?} must exit 2"
            );
            assert!(
                !dir.path().join("output.exe").exists(),
                "rejected pkg link option {bad:?} must leave no executable"
            );
        }
    }
}

// ─── Control 11 ──────────────────────────────────────────────────────────
#[test]
fn p3_f1_ordinary_extern_and_stdlib_unaffected_both_routes() {
    let source = r#"خارجي دالة طول_نص(ن: نص) -> عدد
دالة رئيسية() -> عدد {
    متغير l: عدد
    غير_آمن { l = طول_نص("hello") }
    اطبع_عدد(l)
    متغير أرقام = [1, 2]
    اطبع_عدد(مصفوفة_طول(أرقام))
    اطبع_عدد(مصفوفة_احصل(أرقام, 0))
    اطبع_عدد(مصفوفة_احصل(أرقام, 1))
    أرجع 0
}
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let (code, combined, stdout, ir) = compile_and_run(arena, dir.path(), source, &[]);
        assert_eq!(
            code, 0,
            "ordinary extern / stdlib run failed (arena={arena}):\n{combined}\n{ir}"
        );
        assert!(
            ir.contains("call i64 @shahin_strlen("),
            "ordinary extern must keep runtime mapping to shahin_strlen (arena={arena}):\n{ir}"
        );
        assert!(
            !combined.to_uppercase().contains("MEMORY LEAK"),
            "unexpected leak line (arena={arena}):\n{combined}"
        );
        assert_eq!(
            lines_of(&stdout),
            vec!["5", "2", "1", "2"],
            "ordinary extern / stdlib output mismatch (arena={arena}):\n{stdout}\n{combined}"
        );
    }
}

// ─── Control 12 ──────────────────────────────────────────────────────────
const SLOT_LIB_C: &str = r#"
#include <stdint.h>

int64_t slot_read(const int64_t *p) { return *p; }
void slot_add(int64_t *p, int64_t delta) { *p += delta; }
int64_t slot_read_and_double(int64_t *p) { int64_t v = *p; *p = v * 2; return v; }
"#;

#[test]
fn p3_f1_pointer_ownership_no_leak_both_routes() {
    let source = r#"خارجي "slot_read" دالة slot_read(م: مؤشر) -> عدد64
خارجي "slot_add" دالة slot_add(م: مؤشر, د: عدد) -> فراغ
خارجي "slot_read_and_double" دالة rad(م: مؤشر) -> عدد64
دالة رئيسية() -> عدد {
    متغير p: مؤشر
    غير_آمن { p = ذاكرة_احصل(8) }
    غير_آمن { مؤشر_عين(p, 5) }
    متغير v: عدد
    غير_آمن { v = slot_read(p) }
    اطبع_عدد(v)
    غير_آمن { slot_add(p, 7) }
    غير_آمن { v = مؤشر_احصل(p) }
    اطبع_عدد(v)
    متغير old: عدد
    غير_آمن { old = rad(p) }
    اطبع_عدد(old)
    غير_آمن { v = مؤشر_احصل(p) }
    اطبع_عدد(v)
    غير_آمن { ذاكرة_أرجع(p) }
    أرجع 0
}
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let libs = dir.path().join("libs");
        build_c_lib(&libs, "shahin_slot", "slot", SLOT_LIB_C);
        let libs_str = libs.to_string_lossy().to_string();
        let (code, combined, stdout, ir) = compile_and_run(
            arena,
            dir.path(),
            source,
            &["--link-dir", &libs_str, "--link-lib", "shahin_slot"],
        );
        assert_eq!(
            code, 0,
            "pointer ownership run failed (arena={arena}):\n{combined}\n{ir}"
        );
        assert!(
            ir.lines().any(|l| l.trim() == "declare void @slot_add(i8*, i64)"),
            "missing void slot_add declare (arena={arena}):\n{ir}"
        );
        assert!(
            ir.contains("call void @slot_add(i8* %") && ir.contains(", i64 "),
            "void C call must emit call void with i8*/i64 args (arena={arena}):\n{ir}"
        );
        assert!(
            !combined.contains("E30010") && !combined.contains("E30011"),
            "unexpected ownership error (arena={arena}):\n{combined}"
        );
        assert!(
            !combined.to_uppercase().contains("MEMORY LEAK"),
            "unexpected leak line (arena={arena}):\n{combined}"
        );
        assert_eq!(
            lines_of(&stdout),
            vec!["5", "12", "12", "24"],
            "pointer ownership output mismatch (arena={arena}):\n{stdout}\n{combined}"
        );
    }
}
