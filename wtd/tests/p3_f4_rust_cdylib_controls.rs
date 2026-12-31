//! P3/F4 — Rust `cdylib` interop controls.
//! Frozen preregistration: docs/compiler/AO-P3-F4-RUST-CDYLIB-INTEROP-PREREG-01.md.
//!
//! Every control runs its program on both routes (Legacy default and Arena
//! `--arena`) using the production `shahin` binary built for the current
//! Cargo profile. Rust libraries and import libraries are generated inside
//! unique temporary directories; nothing is added to the repository.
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
    common::toolchain::c_tool(name)
}

fn combined_output(out: &Output) -> String {
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn build_rust_lib(dir: &Path, name: &str, rust_src: &str) -> () {
    let src_dir = dir.join("rustlib");
    let _ = fs::remove_dir_all(&src_dir);
    fs::create_dir_all(src_dir.join("src")).expect("mkdir rustlib");
    fs::write(
        src_dir.join("Cargo.toml"),
        format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n\n[lib]\ncrate-type = [\"cdylib\"]\n\n[dependencies]\n"
        ),
    )
    .expect("write Cargo.toml");
    fs::write(src_dir.join("src").join("lib.rs"), rust_src).expect("write lib.rs");

    let mut cmd = Command::new("cargo");
    cmd.arg("build").arg("--release").current_dir(&src_dir);
    // Build for the host target so the output lands in target/release,
    // independent of CARGO_BUILD_TARGET set by the vcenv.
    cmd.env_remove("CARGO_BUILD_TARGET");
    // Keep the inner build's artifacts in src_dir/target even when the outer
    // test run sets CARGO_TARGET_DIR (e.g. Linux CI).
    cmd.env("CARGO_TARGET_DIR", src_dir.join("target"));
    let out = cmd.output().expect("cargo build");
    assert!(
        out.status.success(),
        "cargo build failed for {name}:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let target_dir = src_dir.join("target").join("release");

    // Windows: the cdylib is a DLL; gendef + dlltool build the import library
    // that the MinGW link step consumes.
    #[cfg(target_os = "windows")]
    {
        let dll = target_dir.join(format!("{name}.dll"));
        assert!(dll.is_file(), "dll not produced for {name}");
        fs::copy(&dll, dir.join(format!("{name}.dll"))).expect("copy dll");

        let gendef = c_tool("gendef");
        let dlltool = c_tool("dlltool");
        let dll_dest = dir.join(format!("{name}.dll"));
        let status = Command::new(&gendef)
            .arg(&dll_dest)
            .current_dir(dir)
            .status()
            .expect("gendef");
        assert!(status.success(), "gendef failed for {name}");
        let status = Command::new(&dlltool)
            .args([
                "-d",
                &format!("{name}.def"),
                "-D",
                &format!("{name}.dll"),
                "-l",
                &format!("lib{name}.a"),
            ])
            .current_dir(dir)
            .status()
            .expect("dlltool");
        assert!(status.success(), "dlltool failed for {name}");
    }

    // POSIX: the cdylib is lib{name}.so; `-L <dir> -l{name}` links it directly
    // and no import library is needed.
    #[cfg(not(target_os = "windows"))]
    {
        let so = target_dir.join(format!("lib{name}.so"));
        assert!(so.is_file(), "shared library not produced for {name}");
        fs::copy(&so, dir.join(format!("lib{name}.so"))).expect("copy shared library");
    }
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
    cmd.env(
        common::toolchain::shared_lib_env(),
        common::toolchain::join_path_list(&[dir]),
    );
    let out = cmd.output().expect("run shahin");
    (out.status.code().unwrap_or(-99), combined_output(&out))
}

fn run_exe(dir: &Path) -> (i32, String) {
    let exe = dir.join("output.exe");
    if !exe.is_file() {
        return (-99, "no output.exe".to_string());
    }
    let mut cmd = Command::new(&exe);
    cmd.current_dir(dir);
    cmd.env(
        common::toolchain::shared_lib_env(),
        common::toolchain::join_path_list(&[dir]),
    );
    let out = cmd.output().expect("run exe");
    (
        out.status.code().unwrap_or(-99),
        format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

fn link_args(dir: &Path) -> Vec<String> {
    let ds = dir.to_string_lossy().to_string();
    vec![
        "--link-dir".to_string(),
        ds,
        "--link-lib".to_string(),
        "f4rust".to_string(),
    ]
}

// ─── Control 1: scalar round-trip ────────────────────────────────────────
#[test]
fn p3_f4_rust_scalar_roundtrip_both_routes() {
    let rust_src = r#"
#[no_mangle]
pub extern "C" fn f4_add(a: i64, b: i64) -> i64 { a + b }
#[no_mangle]
pub extern "C" fn f4_mul(a: i64, b: i64) -> i64 { a * b }
#[no_mangle]
pub extern "C" fn f4_sub_i32(a: i32, b: i32) -> i32 { a - b }
#[no_mangle]
pub extern "C" fn f4_scale_f64(a: f64, b: f64) -> f64 { a * b }
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        build_rust_lib(dir.path(), "f4rust", rust_src);
        let la = link_args(dir.path());
        let la_refs: Vec<&str> = la.iter().map(|s| s.as_str()).collect();
        let source = r#"
خارجي "f4_add" دالة جمع(أ: عدد, ب: عدد) -> عدد
خارجي "f4_mul" دالة ضرب(أ: عدد, ب: عدد) -> عدد
خارجي "f4_sub_i32" دالة طرح32(أ: عدد32, ب: عدد32) -> عدد32
خارجي "f4_scale_f64" دالة ضربعشري(أ: عشري, ب: عشري) -> عشري

دالة رئيسية() -> عدد {
    متغير س: عدد = 0
    متغير ص: عدد = 0
    متغير ع: عدد32 = 0
    متغير ف: عشري = 0.0
    غير_آمن { س = جمع(3, 4) }
    غير_آمن { ص = ضرب(س, 2) }
    غير_آمن { ع = طرح32(5, 4) }
    غير_آمن { ف = ضربعشري(2.0, 3.0) }
    اطبع_عدد(س)
    اطبع_عدد(ص)
    اطبع_عدد(ع)
    اطبع_عشري(ف)
    أرجع 0
}
"#;
        let (code, combined) = compile_in(dir.path(), arena, source, &la_refs);
        assert_eq!(code, 0, "compile failed (arena={arena}):\n{combined}");
        let (rc, out) = run_exe(dir.path());
        assert_eq!(rc, 0, "run failed (arena={arena}):\n{out}");
        assert!(out.contains("7"), "missing 7 (arena={arena}):\n{out}");
        assert!(out.contains("14"), "missing 14 (arena={arena}):\n{out}");
        assert!(out.contains("1"), "missing 1 (arena={arena}):\n{out}");
    }
}

// ─── Control 2: borrowed array read (Rust reads, does not free) ─────────
#[test]
fn p3_f4_rust_borrowed_read_both_routes() {
    let rust_src = r#"
#[no_mangle]
pub extern "C" fn f4_read_slot(ptr: *const i64) -> i64 {
    unsafe { *ptr }
}
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        build_rust_lib(dir.path(), "f4rust", rust_src);
        let la = link_args(dir.path());
        let la_refs: Vec<&str> = la.iter().map(|s| s.as_str()).collect();
        let source = r#"
خارجي "f4_read_slot" دالة قراءة(مؤشر: مؤشر) -> عدد

دالة رئيسية() -> عدد {
    متغير p: مؤشر = ذاكرة_احصل(8)
    غير_آمن { مؤشر_عين(p, 42) }
    متغير v: عدد = 0
    غير_آمن { v = قراءة(p) }
    اطبع_عدد(v)
    ذاكرة_أرجع(p)
    أرجع 0
}
"#;
        let (code, combined) = compile_in(dir.path(), arena, source, &la_refs);
        assert_eq!(code, 0, "compile failed (arena={arena}):\n{combined}");
        let (rc, out) = run_exe(dir.path());
        assert_eq!(rc, 0, "run failed (arena={arena}):\n{out}");
        assert!(out.contains("42"), "missing 42 (arena={arena}):\n{out}");
        assert!(
            !out.contains("MEMORY LEAK DETECTED"),
            "leak (arena={arena}):\n{out}"
        );
    }
}

// ─── Control 3: borrowed write ───────────────────────────────────────────
#[test]
fn p3_f4_rust_borrowed_write_both_routes() {
    let rust_src = r#"
#[no_mangle]
pub extern "C" fn f4_write_slot(ptr: *mut i64, val: i64) {
    unsafe { *ptr = val; }
}
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        build_rust_lib(dir.path(), "f4rust", rust_src);
        let la = link_args(dir.path());
        let la_refs: Vec<&str> = la.iter().map(|s| s.as_str()).collect();
        let source = r#"
خارجي "f4_write_slot" دالة كتابة(مؤشر: مؤشر, قيمة: عدد)

دالة رئيسية() -> عدد {
    متغير p: مؤشر = ذاكرة_احصل(8)
    غير_آمن { كتابة(p, 99) }
    متغير v: عدد = 0
    غير_آمن { v = مؤشر_احصل(p) }
    اطبع_عدد(v)
    ذاكرة_أرجع(p)
    أرجع 0
}
"#;
        let (code, combined) = compile_in(dir.path(), arena, source, &la_refs);
        assert_eq!(code, 0, "compile failed (arena={arena}):\n{combined}");
        let (rc, out) = run_exe(dir.path());
        assert_eq!(rc, 0, "run failed (arena={arena}):\n{out}");
        assert!(out.contains("99"), "missing 99 (arena={arena}):\n{out}");
        assert!(
            !out.contains("MEMORY LEAK DETECTED"),
            "leak (arena={arena}):\n{out}"
        );
    }
}

// ─── Control 4: string read ──────────────────────────────────────────────
#[test]
fn p3_f4_rust_string_read_both_routes() {
    let rust_src = r#"
#[no_mangle]
pub extern "C" fn f4_strlen(ptr: *const u8) -> i64 {
    let mut n: i64 = 0;
    unsafe {
        while *ptr.offset(n as isize) != 0 { n += 1; }
    }
    n
}
#[no_mangle]
pub extern "C" fn f4_first_byte(ptr: *const u8) -> i32 {
    unsafe { *ptr as i32 }
}
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        build_rust_lib(dir.path(), "f4rust", rust_src);
        let la = link_args(dir.path());
        let la_refs: Vec<&str> = la.iter().map(|s| s.as_str()).collect();
        let source = r#"
خارجي "f4_strlen" دالة طول(نص: نص) -> عدد
خارجي "f4_first_byte" دالة أول(نص: نص) -> عدد32

دالة رئيسية() -> عدد {
    متغير ن: نص = "hello"
    متغير ل: عدد = 0
    متغير ب: عدد32 = 0
    غير_آمن { ل = طول(ن) }
    غير_آمن { ب = أول(ن) }
    اطبع_عدد(ل)
    اطبع_عدد(ب)
    أرجع 0
}
"#;
        let (code, combined) = compile_in(dir.path(), arena, source, &la_refs);
        assert_eq!(code, 0, "compile failed (arena={arena}):\n{combined}");
        let (rc, out) = run_exe(dir.path());
        assert_eq!(rc, 0, "run failed (arena={arena}):\n{out}");
        assert!(out.contains("5"), "missing 5 (arena={arena}):\n{out}");
        assert!(out.contains("104"), "missing 104 (arena={arena}):\n{out}");
    }
}

// ─── Control 5: Rust-allocated result, Shahin-released (O2) ──────────────
#[test]
fn p3_f4_rust_allocated_result_owned_both_routes() {
    let rust_src = r#"
use std::alloc::{alloc, dealloc, Layout};
#[no_mangle]
pub extern "C" fn f4_make_box(val: i64) -> *mut i64 {
    unsafe {
        let layout = Layout::new::<i64>();
        let p = alloc(layout) as *mut i64;
        *p = val;
        p
    }
}
#[no_mangle]
pub extern "C" fn f4_free_box(ptr: *mut i64) {
    unsafe {
        let layout = Layout::new::<i64>();
        dealloc(ptr as *mut u8, layout);
    }
}
#[no_mangle]
pub extern "C" fn f4_read_box(ptr: *const i64) -> i64 {
    unsafe { *ptr }
}
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        build_rust_lib(dir.path(), "f4rust", rust_src);
        let la = link_args(dir.path());
        let la_refs: Vec<&str> = la.iter().map(|s| s.as_str()).collect();
        let source = r#"
خارجي "f4_make_box" دالة صندوق(قيمة: عدد) -> مؤشر
خارجي "f4_free_box" دالة تحرير(مؤشر: مؤشر)
خارجي "f4_read_box" دالة قراءة(مؤشر: مؤشر) -> عدد

دالة رئيسية() -> عدد {
    متغير p: مؤشر
    غير_آمن { p = صندوق(77) }
    متغير v: عدد = 0
    غير_آمن { v = قراءة(p) }
    اطبع_عدد(v)
    غير_آمن { تحرير(p) }
    أرجع 0
}
"#;
        let (code, combined) = compile_in(dir.path(), arena, source, &la_refs);
        assert_eq!(code, 0, "compile failed (arena={arena}):\n{combined}");
        let (rc, out) = run_exe(dir.path());
        assert_eq!(rc, 0, "run failed (arena={arena}):\n{out}");
        assert!(out.contains("77"), "missing 77 (arena={arena}):\n{out}");
        assert!(
            !out.contains("MEMORY LEAK DETECTED"),
            "leak (arena={arena}):\n{out}"
        );
    }
}

// ─── Control 6: Shahin-allocated, Rust-read, Shahin-freed (O3) ──────────
#[test]
fn p3_f4_rust_pointer_ownership_no_leak_both_routes() {
    let rust_src = r#"
#[no_mangle]
pub extern "C" fn f4_write_slot(ptr: *mut i64, val: i64) {
    unsafe { *ptr = val; }
}
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        build_rust_lib(dir.path(), "f4rust", rust_src);
        let la = link_args(dir.path());
        let la_refs: Vec<&str> = la.iter().map(|s| s.as_str()).collect();
        let source = r#"
خارجي "f4_write_slot" دالة كتابة(مؤشر: مؤشر, قيمة: عدد)

دالة رئيسية() -> عدد {
    متغير p: مؤشر = ذاكرة_احصل(8)
    غير_آمن { كتابة(p, 55) }
    متغير v: عدد = 0
    غير_آمن { v = مؤشر_احصل(p) }
    اطبع_عدد(v)
    ذاكرة_أرجع(p)
    أرجع 0
}
"#;
        let (code, combined) = compile_in(dir.path(), arena, source, &la_refs);
        assert_eq!(code, 0, "compile failed (arena={arena}):\n{combined}");
        let (rc, out) = run_exe(dir.path());
        assert_eq!(rc, 0, "run failed (arena={arena}):\n{out}");
        assert!(out.contains("55"), "missing 55 (arena={arena}):\n{out}");
        assert!(
            !out.contains("MEMORY LEAK DETECTED"),
            "leak (arena={arena}):\n{out}"
        );
    }
}

// ─── Control 7: borrowed not freed by Rust ───────────────────────────────
#[test]
fn p3_f4_rust_borrowed_not_freed_both_routes() {
    let rust_src = r#"
#[no_mangle]
pub extern "C" fn f4_touch(ptr: *mut i64) -> i64 {
    unsafe { *ptr = *ptr + 1; *ptr }
}
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        build_rust_lib(dir.path(), "f4rust", rust_src);
        let la = link_args(dir.path());
        let la_refs: Vec<&str> = la.iter().map(|s| s.as_str()).collect();
        let source = r#"
خارجي "f4_touch" دالة لمس(مؤشر: مؤشر) -> عدد

دالة رئيسية() -> عدد {
    متغير p: مؤشر = ذاكرة_احصل(8)
    غير_آمن { مؤشر_عين(p, 10) }
    متغير v: عدد = 0
    غير_آمن { v = لمس(p) }
    اطبع_عدد(v)
    متغير v2: عدد = 0
    غير_آمن { v2 = مؤشر_احصل(p) }
    اطبع_عدد(v2)
    ذاكرة_أرجع(p)
    أرجع 0
}
"#;
        let (code, combined) = compile_in(dir.path(), arena, source, &la_refs);
        assert_eq!(code, 0, "compile failed (arena={arena}):\n{combined}");
        let (rc, out) = run_exe(dir.path());
        assert_eq!(rc, 0, "run failed (arena={arena}):\n{out}");
        assert!(out.contains("11"), "missing 11 (arena={arena}):\n{out}");
        assert!(
            !out.contains("MEMORY LEAK DETECTED"),
            "leak (arena={arena}):\n{out}"
        );
    }
}

// ─── Control 8: missing symbol fails at link ─────────────────────────────
#[test]
fn p3_f4_rust_missing_symbol_fails_at_link_both_routes() {
    let rust_src = r#"
#[no_mangle]
pub extern "C" fn f4_present() -> i64 { 1 }
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        build_rust_lib(dir.path(), "f4rust", rust_src);
        let la = link_args(dir.path());
        let la_refs: Vec<&str> = la.iter().map(|s| s.as_str()).collect();
        let source = r#"
خارجي "f4_missing_symbol_xyz" دالة مفقود() -> عدد

دالة رئيسية() -> عدد {
    متغير v: عدد = 0
    غير_آمن { v = مفقود() }
    اطبع_عدد(v)
    أرجع 0
}
"#;
        let (code, combined) = compile_in(dir.path(), arena, source, &la_refs);
        // Either compile-time rejection or link failure is acceptable; must not produce runnable exe.
        let exe = dir.path().join("output.exe");
        assert!(
            code != 0 || !exe.is_file(),
            "expected failure (arena={arena}), but succeeded:\n{combined}"
        );
    }
}

// ─── Control 9: unsafe boundary ──────────────────────────────────────────
#[test]
fn p3_f4_rust_unsafe_boundary_both_routes() {
    let rust_src = r#"
#[no_mangle]
pub extern "C" fn f4_one() -> i64 { 1 }
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        build_rust_lib(dir.path(), "f4rust", rust_src);
        let la = link_args(dir.path());
        let la_refs: Vec<&str> = la.iter().map(|s| s.as_str()).collect();
        // Outside unsafe -> rejected.
        let source_bad = r#"
خارجي "f4_one" دالة واحد() -> عدد

دالة رئيسية() -> عدد {
    متغير v: عدد = واحد()
    اطبع_عدد(v)
    أرجع 0
}
"#;
        let (code, _combined) = compile_in(dir.path(), arena, source_bad, &la_refs);
        assert_ne!(code, 0, "expected rejection outside unsafe (arena={arena})");

        // Inside unsafe -> ok.
        let source_ok = r#"
خارجي "f4_one" دالة واحد() -> عدد

دالة رئيسية() -> عدد {
    متغير v: عدد = 0
    غير_آمن { v = واحد() }
    اطبع_عدد(v)
    أرجع 0
}
"#;
        let (code, combined) = compile_in(dir.path(), arena, source_ok, &la_refs);
        assert_eq!(code, 0, "compile failed (arena={arena}):\n{combined}");
        let (rc, out) = run_exe(dir.path());
        assert_eq!(rc, 0, "run failed (arena={arena}):\n{out}");
        assert!(out.contains("1"), "missing 1 (arena={arena}):\n{out}");
    }
}

// ─── Control 10: i32 ABI casts ───────────────────────────────────────────
#[test]
fn p3_f4_rust_abi_i32_casts_both_routes() {
    let rust_src = r#"
#[no_mangle]
pub extern "C" fn f4_i32_add(a: i32, b: i32) -> i32 { a + b }
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        build_rust_lib(dir.path(), "f4rust", rust_src);
        let la = link_args(dir.path());
        let la_refs: Vec<&str> = la.iter().map(|s| s.as_str()).collect();
        let source = r#"
خارجي "f4_i32_add" دالة جمع32(أ: عدد32, ب: عدد32) -> عدد32

دالة رئيسية() -> عدد {
    متغير ع: عدد32 = 0
    غير_آمن { ع = جمع32(2, 3) }
    اطبع_عدد(ع)
    أرجع 0
}
"#;
        let (code, combined) = compile_in(dir.path(), arena, source, &la_refs);
        assert_eq!(code, 0, "compile failed (arena={arena}):\n{combined}");
        let (rc, out) = run_exe(dir.path());
        assert_eq!(rc, 0, "run failed (arena={arena}):\n{out}");
        assert!(out.contains("5"), "missing 5 (arena={arena}):\n{out}");
        // No double-percent malformed IR.
        let ll_path = dir.path().join("output.exe.ll");
        if ll_path.is_file() {
            let ll = fs::read_to_string(&ll_path).unwrap_or_default();
            assert!(!ll.contains("%%"), "malformed IR (arena={arena})");
        }
    }
}

// ─── Control 11: ownership truth no double-free ──────────────────────────
#[test]
fn p3_f4_rust_ownership_truth_no_double_free_both_routes() {
    let rust_src = r#"
use std::alloc::{alloc, dealloc, Layout};
#[no_mangle]
pub extern "C" fn f4_make_box(val: i64) -> *mut i64 {
    unsafe {
        let layout = Layout::new::<i64>();
        let p = alloc(layout) as *mut i64;
        *p = val;
        p
    }
}
#[no_mangle]
pub extern "C" fn f4_free_box(ptr: *mut i64) {
    unsafe {
        let layout = Layout::new::<i64>();
        dealloc(ptr as *mut u8, layout);
    }
}
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        build_rust_lib(dir.path(), "f4rust", rust_src);
        let la = link_args(dir.path());
        let la_refs: Vec<&str> = la.iter().map(|s| s.as_str()).collect();
        let source = r#"
خارجي "f4_make_box" دالة صندوق(قيمة: عدد) -> مؤشر
خارجي "f4_free_box" دالة تحرير(مؤشر: مؤشر)

دالة رئيسية() -> عدد {
    متغير p: مؤشر
    غير_آمن { p = صندوق(123) }
    غير_آمن { تحرير(p) }
    اطبع_عدد(1)
    أرجع 0
}
"#;
        let (code, combined) = compile_in(dir.path(), arena, source, &la_refs);
        assert_eq!(code, 0, "compile failed (arena={arena}):\n{combined}");
        let (rc, out) = run_exe(dir.path());
        assert_eq!(rc, 0, "run failed (arena={arena}):\n{out}");
        assert!(out.contains("1"), "missing 1 (arena={arena}):\n{out}");
        assert!(
            !out.contains("MEMORY LEAK DETECTED"),
            "leak (arena={arena}):\n{out}"
        );
    }
}

// ─── Control 12: ordinary extern unaffected ──────────────────────────────
#[test]
fn p3_f4_rust_ordinary_extern_unaffected_both_routes() {
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let source = r#"
دالة رئيسية() -> عدد {
    متغير ن: نص = "abc"
    متغير ل: عدد = طول_نص(ن)
    اطبع_عدد(ل)
    أرجع 0
}
"#;
        let (code, combined) = compile_in(dir.path(), arena, source, &[]);
        assert_eq!(code, 0, "compile failed (arena={arena}):\n{combined}");
        let (rc, out) = run_exe(dir.path());
        assert_eq!(rc, 0, "run failed (arena={arena}):\n{out}");
        assert!(out.contains("3"), "missing 3 (arena={arena}):\n{out}");
    }
}
