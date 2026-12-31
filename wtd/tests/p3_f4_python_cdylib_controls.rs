//! P3/F4 — Python cdylib interop controls (deferred second half of F4).
//! Frozen preregistration: docs/compiler/AO-P3-F4-PYTHON-CDYLIB-INTEROP-PREREG-01.md.
//!
//! Each control builds a small C-ABI shim shared library in a unique temp
//! directory with the host C toolchain, against the installed Python 3 headers
//! and library, and calls its exports from Shahin through the existing
//! `خارجي "<symbol>" ...` + `--link-dir`/`--link-lib` path. The shim embeds
//! Python and exports the C symbols. No shim source, shared library, import
//! library, or Python file is added to the repository.
//!
//! CAUTION — OWNERSHIP/SECURITY NOT PRODUCTION-READY remains in force.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

struct PyPaths {
    include: String,
    libs: String,
    base: String,
    /// Link name for the Python library: `python311` on Windows (`-lpython311`
    /// against `python311.lib`) or `python3.11` on POSIX (`-lpython3.11`
    /// against `libpython3.11.so` / `.a`).
    lib_stem: String,
}

fn probe_python_paths() -> Result<PyPaths, String> {
    let script = r#"
import sysconfig, sys
from pathlib import Path
print(Path(sysconfig.get_paths()['include']).as_posix())
print(Path(sysconfig.get_config_var('LIBDIR') or '').as_posix())
print(Path(sys.base_prefix).as_posix())
if sys.platform == 'win32':
    print(Path(sysconfig.get_config_var('LDLIBRARY')).stem)
else:
    print('python' + (sysconfig.get_config_var('LDVERSION') or sysconfig.get_config_var('VERSION')))
"#;
    let mut out = None;
    for exe in ["python3", "python"] {
        if let Ok(o) = Command::new(exe).args(["-c", script]).output() {
            if o.status.success() {
                out = Some(o);
                break;
            }
        }
    }
    let out = out.ok_or_else(|| "neither python3 nor python ran successfully".to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).replace('\r', "");
    let mut lines = text.lines();
    let include = lines
        .next()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "python probe returned no include path".to_string())?;
    let libs = lines
        .next()
        .map(|s| s.trim().to_string())
        .ok_or_else(|| "python probe returned no libs path".to_string())?;
    let base = lines
        .next()
        .map(|s| s.trim().to_string())
        .ok_or_else(|| "python probe returned no base path".to_string())?;
    let lib_stem = lines
        .next()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "python probe returned no library name".to_string())?;
    if !Path::new(&include).join("Python.h").is_file() {
        return Err(format!(
            "Python.h not found in {include} (install the Python development headers)"
        ));
    }
    let candidates: Vec<String> = if cfg!(target_os = "windows") {
        vec![format!("{lib_stem}.lib")]
    } else {
        vec![format!("lib{lib_stem}.so"), format!("lib{lib_stem}.a")]
    };
    if !candidates.iter().any(|c| Path::new(&libs).join(c).is_file()) {
        return Err(format!(
            "Python library ({candidates:?}) not found in {libs} (install the Python development library)"
        ));
    }
    Ok(PyPaths {
        include,
        libs,
        base,
        lib_stem,
    })
}

fn python_paths() -> Result<&'static PyPaths, String> {
    static PATHS: OnceLock<Result<PyPaths, String>> = OnceLock::new();
    PATHS
        .get_or_init(probe_python_paths)
        .as_ref()
        .map_err(|e| e.clone())
}

fn python_or_skip() -> bool {
    match python_paths() {
        Ok(_) => true,
        Err(reason) => {
            eprintln!("SKIP: Python 3 development environment unavailable: {reason}");
            false
        }
    }
}

fn shahin_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_shahin"))
}

fn set_toolchain_env(cmd: &mut Command) {
    cmd.env("SHAHIN_LLVM_PREFIX", common::toolchain::llvm_prefix());
    cmd.env("SHAHIN_W64DEVKIT", common::toolchain::w64devkit());
}

fn gcc_tool() -> PathBuf {
    common::toolchain::c_tool("gcc")
}

fn combined_output(out: &Output) -> String {
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

const PRELUDE: &str = r#"
#include <Python.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#ifndef _WIN32
#define __declspec(x) __attribute__((visibility("default")))
#endif

static void py_ensure(void) {
    if (!Py_IsInitialized()) Py_Initialize();
}

static PyObject *py_eval(const char *code) {
    py_ensure();
    PyObject *m = PyImport_AddModule("__main__");
    PyObject *d = PyModule_GetDict(m);
    PyObject *r = PyRun_String(code, Py_eval_input, d, d);
    if (!r) PyErr_Print();
    return r;
}

__declspec(dllexport) long long py_init(void) {
    py_ensure();
    return Py_IsInitialized() ? 1 : 0;
}

__declspec(dllexport) void py_shutdown(void) {
    if (Py_IsInitialized()) Py_FinalizeEx();
}
"#;

fn build_python_shim(dir: &Path, extra_c: &str) {
    let py = python_paths().expect("Python 3 development environment unavailable");
    let name = "pyshim";
    let src_path = dir.join(format!("{name}.c"));
    fs::write(&src_path, format!("{PRELUDE}\n{extra_c}\n")).expect("write shim source");

    #[cfg(target_os = "windows")]
    {
        let dll = dir.join(format!("{name}.dll"));
        let implib = dir.join(format!("lib{name}.a"));
        let out = Command::new(gcc_tool())
            .arg("-shared")
            .arg("-o")
            .arg(&dll)
            .arg(&src_path)
            .arg(format!("-I{}", py.include))
            .arg(format!("-L{}", py.libs))
            .arg(format!("-l{}", py.lib_stem))
            .arg(format!("-Wl,--out-implib,{}", implib.display()))
            .output()
            .expect("run gcc for python shim");
        assert!(
            out.status.success(),
            "gcc shim build failed:\n{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(dll.is_file(), "shim dll not produced");
        assert!(implib.is_file(), "shim import library not produced");
    }

    #[cfg(not(target_os = "windows"))]
    {
        let so = dir.join(format!("lib{name}.so"));
        let out = Command::new(gcc_tool())
            .arg("-shared")
            .arg("-fPIC")
            .arg("-o")
            .arg(&so)
            .arg(&src_path)
            .arg(format!("-I{}", py.include))
            .arg(format!("-L{}", py.libs))
            .arg(format!("-l{}", py.lib_stem))
            .arg(format!("-Wl,-rpath,{}", py.libs))
            .output()
            .expect("run gcc for python shim");
        assert!(
            out.status.success(),
            "gcc shim build failed:\n{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(so.is_file(), "shim shared library not produced");
    }
}

fn compile_in(
    dir: &Path,
    arena: bool,
    source: &str,
    extra_args: &[&str],
) -> (i32, String) {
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
    let py = python_paths().expect("Python 3 development environment unavailable");
    let lib_dir = Path::new(&py.libs);
    let base_dir = Path::new(&py.base);
    let value = common::toolchain::join_path_list(&[dir, lib_dir, base_dir]);
    cmd.env(common::toolchain::shared_lib_env(), value);
    let out = cmd.output().expect("run shahin");
    (out.status.code().unwrap_or(-99), combined_output(&out))
}

fn run_exe(dir: &Path) -> (i32, String) {
    let exe = dir.join("output.exe");
    if !exe.is_file() {
        return (-99, "no output.exe".to_string());
    }
    let py = python_paths().expect("Python 3 development environment unavailable");
    let mut cmd = Command::new(&exe);
    cmd.current_dir(dir);
    let value = common::toolchain::join_path_list(&[
        dir,
        Path::new(&py.libs),
        Path::new(&py.base),
    ]);
    cmd.env(common::toolchain::shared_lib_env(), value);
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
    let py = python_paths().expect("Python 3 development environment unavailable");
    let mut args = vec![
        "--link-dir".to_string(),
        ds,
        "--link-lib".to_string(),
        "pyshim".to_string(),
    ];
    // POSIX: the final link must also resolve the Python library that the shim
    // depends on, and the loader needs the Python library directory at run time.
    if !cfg!(target_os = "windows") {
        args.push("--link-dir".to_string());
        args.push(py.libs.clone());
        args.push("--link-lib".to_string());
        args.push(py.lib_stem.clone());
    }
    args
}

fn stdout_lines(out: &str) -> Vec<String> {
    out.lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

fn assert_clean_run(out: &str, arena: bool) {
    assert!(
        !out.contains("MEMORY LEAK DETECTED"),
        "leak detected (arena={arena}):\n{out}"
    );
}

fn compile_run_source(
    arena: bool,
    extra_c: &str,
    source: &str,
    expected_lines: &[&str],
) -> String {
    let dir = tempfile::tempdir().expect("workspace");
    build_python_shim(dir.path(), extra_c);
    let la = link_args(dir.path());
    let la_refs: Vec<&str> = la.iter().map(|s| s.as_str()).collect();
    let (code, combined) = compile_in(dir.path(), arena, source, &la_refs);
    assert_eq!(code, 0, "compile failed (arena={arena}):\n{combined}");
    let (rc, out) = run_exe(dir.path());
    assert_eq!(rc, 0, "run failed (arena={arena}):\n{out}");
    assert_eq!(
        stdout_lines(&out),
        expected_lines
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>(),
        "unexpected output (arena={arena}):\n{out}"
    );
    assert_clean_run(&out, arena);
    combined
}

// ─── Control 1: scalar round-trip (init state + add/mul/i32/f64) ─────────
#[test]
fn p3_f4_python_scalar_roundtrip_both_routes() {
    if !python_or_skip() {
        return;
    }
    let extra_c = r#"
__declspec(dllexport) long long py_is_init(void) {
    return Py_IsInitialized() ? 1 : 0;
}
__declspec(dllexport) long long py_add(long long a, long long b) {
    char c[128];
    snprintf(c, sizeof(c), "(%lld)+(%lld)", a, b);
    PyObject *r = py_eval(c);
    long long out = 0;
    if (r) { out = PyLong_AsLongLong(r); Py_DecRef(r); }
    return out;
}
__declspec(dllexport) long long py_mul(long long a, long long b) {
    char c[128];
    snprintf(c, sizeof(c), "(%lld)*(%lld)", a, b);
    PyObject *r = py_eval(c);
    long long out = 0;
    if (r) { out = PyLong_AsLongLong(r); Py_DecRef(r); }
    return out;
}
__declspec(dllexport) int py_sub_i32(int a, int b) {
    char c[128];
    snprintf(c, sizeof(c), "(%d)-(%d)", a, b);
    PyObject *r = py_eval(c);
    int out = 0;
    if (r) { out = (int)PyLong_AsLong(r); Py_DecRef(r); }
    return out;
}
__declspec(dllexport) double py_scale_f64(double a, double b) {
    char c[256];
    snprintf(c, sizeof(c), "float(%.17g)*float(%.17g)", a, b);
    PyObject *r = py_eval(c);
    double out = 0.0;
    if (r) { out = PyFloat_AsDouble(r); Py_DecRef(r); }
    return out;
}
"#;
    let source = r#"
خارجي "py_init" دالة تهيئة() -> عدد
خارجي "py_is_init" دالة جاهز() -> عدد
خارجي "py_add" دالة جمع(أ: عدد, ب: عدد) -> عدد
خارجي "py_mul" دالة ضرب(أ: عدد, ب: عدد) -> عدد
خارجي "py_sub_i32" دالة طرح32(أ: عدد32, ب: عدد32) -> عدد32
خارجي "py_scale_f64" دالة ضربعشري(أ: عشري, ب: عشري) -> عشري
خارجي "py_shutdown" دالة إغلاق()

دالة رئيسية() -> عدد {
    متغير ر_ت: عدد = 0
    متغير ر_ج: عدد = 0
    متغير س: عدد = 0
    متغير ص: عدد = 0
    متغير ع: عدد32 = 0
    متغير ف: عشري = 0.0
    غير_آمن { ر_ت = تهيئة() }
    غير_آمن { ر_ج = جاهز() }
    غير_آمن { س = جمع(3, 4) }
    غير_آمن { ص = ضرب(س, 2) }
    غير_آمن { ع = طرح32(5, 4) }
    غير_آمن { ف = ضربعشري(2.0, 3.0) }
    اطبع_عدد(ر_ت)
    اطبع_عدد(ر_ج)
    اطبع_عدد(س)
    اطبع_عدد(ص)
    اطبع_عدد(ع)
    اطبع_عشري(ف)
    غير_آمن { إغلاق() }
    أرجع 0
}
"#;
    for arena in [false, true] {
        let combined =
            compile_run_source(arena, extra_c, source, &["1", "1", "7", "14", "1", "6.000000"]);
        assert!(
            combined.contains("declare i64 @py_add(i64, i64)"),
            "missing verbatim declare for py_add (arena={arena}):\n{combined}"
        );
        assert!(
            !combined.contains("@w_py_add"),
            "unexpected w_-prefixed symbol (arena={arena}):\n{combined}"
        );
        assert!(
            !combined.contains("تحذير ربط"),
            "unexpected link warning (arena={arena}):\n{combined}"
        );
    }
}

// ─── Control 2: borrowed read (O1) ───────────────────────────────────────
#[test]
fn p3_f4_python_borrowed_read_both_routes() {
    if !python_or_skip() {
        return;
    }
    let extra_c = r#"
__declspec(dllexport) long long py_read_double(const long long *ptr) {
    char c[128];
    snprintf(c, sizeof(c), "(%lld)*2", ptr ? *ptr : 0);
    PyObject *r = py_eval(c);
    long long out = 0;
    if (r) { out = PyLong_AsLongLong(r); Py_DecRef(r); }
    return out;
}
"#;
    let source = r#"
خارجي "py_read_double" دالة قراءة(مؤشر: مؤشر) -> عدد
خارجي "py_shutdown" دالة إغلاق()

دالة رئيسية() -> عدد {
    متغير p: مؤشر = ذاكرة_احصل(8)
    غير_آمن { مؤشر_عين(p, 42) }
    متغير v: عدد = 0
    غير_آمن { v = قراءة(p) }
    اطبع_عدد(v)
    ذاكرة_أرجع(p)
    غير_آمن { إغلاق() }
    أرجع 0
}
"#;
    for arena in [false, true] {
        compile_run_source(arena, extra_c, source, &["84"]);
    }
}

// ─── Control 3: borrowed array write + readback (O1) ─────────────────────
#[test]
fn p3_f4_python_array_write_both_routes() {
    if !python_or_skip() {
        return;
    }
    let extra_c = r#"
__declspec(dllexport) void py_fill_array(long long *ptr, long long len, long long base) {
    if (!ptr) return;
    for (long long i = 0; i < len && i < 64; i++) {
        char c[128];
        snprintf(c, sizeof(c), "(%lld)+(%lld)*10", base, i);
        PyObject *r = py_eval(c);
        long long v = 0;
        if (r) { v = PyLong_AsLongLong(r); Py_DecRef(r); }
        ptr[i] = v;
    }
}
__declspec(dllexport) long long py_sum_array(const long long *ptr, long long len) {
    char buf[1024];
    int n = 0;
    n += snprintf(buf + n, sizeof(buf) - n, "sum([");
    for (long long i = 0; i < len && i < 64 && ptr; i++) {
        n += snprintf(buf + n, sizeof(buf) - n, "%s%lld", i ? "," : "", ptr[i]);
    }
    snprintf(buf + n, sizeof(buf) - n, "])");
    PyObject *r = py_eval(buf);
    long long out = 0;
    if (r) { out = PyLong_AsLongLong(r); Py_DecRef(r); }
    return out;
}
"#;
    let source = r#"
خارجي "py_fill_array" دالة ملء(مؤشر: مؤشر, طول: عدد, أساس: عدد)
خارجي "py_sum_array" دالة مجموع(مؤشر: مؤشر, طول: عدد) -> عدد
خارجي "py_shutdown" دالة إغلاق()

دالة رئيسية() -> عدد {
    متغير p: مؤشر = ذاكرة_احصل(32)
    غير_آمن { ملء(p, 4, 10) }
    متغير أول: عدد = 0
    غير_آمن { أول = مؤشر_احصل(p) }
    متغير ج: عدد = 0
    غير_آمن { ج = مجموع(p, 4) }
    اطبع_عدد(أول)
    اطبع_عدد(ج)
    ذاكرة_أرجع(p)
    غير_آمن { إغلاق() }
    أرجع 0
}
"#;
    for arena in [false, true] {
        compile_run_source(arena, extra_c, source, &["10", "100"]);
    }
}

// ─── Control 4: string read through Python Unicode (O1) ──────────────────
#[test]
fn p3_f4_python_string_read_both_routes() {
    if !python_or_skip() {
        return;
    }
    let extra_c = r#"
__declspec(dllexport) long long py_str_len(const char *s) {
    py_ensure();
    PyObject *u = PyUnicode_FromString(s ? s : "");
    if (!u) { PyErr_Print(); return -1; }
    Py_ssize_t n = PyUnicode_GetLength(u);
    Py_DecRef(u);
    return (long long)n;
}
__declspec(dllexport) int py_first_codepoint(const char *s) {
    py_ensure();
    PyObject *u = PyUnicode_FromString(s ? s : "");
    if (!u) { PyErr_Print(); return -1; }
    Py_UCS4 ch = PyUnicode_ReadChar(u, 0);
    Py_DecRef(u);
    if (ch == (Py_UCS4)-1) { PyErr_Clear(); return -1; }
    return (int)ch;
}
"#;
    let source = r#"
خارجي "py_str_len" دالة طول(نص: نص) -> عدد
خارجي "py_first_codepoint" دالة أول(نص: نص) -> عدد32
خارجي "py_shutdown" دالة إغلاق()

دالة رئيسية() -> عدد {
    متغير ن: نص = "hello"
    متغير ل: عدد = 0
    متغير ب: عدد32 = 0
    غير_آمن { ل = طول(ن) }
    غير_آمن { ب = أول(ن) }
    اطبع_عدد(ل)
    اطبع_عدد(ب)
    غير_آمن { إغلاق() }
    أرجع 0
}
"#;
    for arena in [false, true] {
        compile_run_source(arena, extra_c, source, &["5", "104"]);
    }
}

// ─── Control 5: shim-allocated result, Shahin-released (O2) ──────────────
#[test]
fn p3_f4_python_allocated_result_owned_both_routes() {
    if !python_or_skip() {
        return;
    }
    let extra_c = r#"
__declspec(dllexport) long long *py_make_box(long long val) {
    py_ensure();
    long long *p = (long long *)malloc(sizeof(long long));
    if (!p) return NULL;
    *p = val;
    return p;
}
__declspec(dllexport) void py_free_box(long long *ptr) {
    free(ptr);
}
"#;
    let source = r#"
خارجي "py_make_box" دالة صندوق(قيمة: عدد) -> مؤشر
خارجي "py_free_box" دالة تحرير(مؤشر: مؤشر)
خارجي "py_shutdown" دالة إغلاق()

دالة رئيسية() -> عدد {
    متغير p: مؤشر
    غير_آمن { p = صندوق(77) }
    متغير v: عدد = 0
    غير_آمن { v = مؤشر_احصل(p) }
    اطبع_عدد(v)
    غير_آمن { تحرير(p) }
    غير_آمن { إغلاق() }
    أرجع 0
}
"#;
    for arena in [false, true] {
        compile_run_source(arena, extra_c, source, &["77"]);
    }
}

// ─── Control 6: Shahin-allocated, shim-written, Shahin-freed (O3) ────────
#[test]
fn p3_f4_python_pointer_ownership_no_leak_both_routes() {
    if !python_or_skip() {
        return;
    }
    let extra_c = r#"
__declspec(dllexport) void py_write_slot(long long *ptr, long long val) {
    if (ptr) *ptr = val;
}
"#;
    let source = r#"
خارجي "py_write_slot" دالة كتابة(مؤشر: مؤشر, قيمة: عدد)
خارجي "py_shutdown" دالة إغلاق()

دالة رئيسية() -> عدد {
    متغير p: مؤشر = ذاكرة_احصل(8)
    غير_آمن { كتابة(p, 55) }
    متغير v: عدد = 0
    غير_آمن { v = مؤشر_احصل(p) }
    اطبع_عدد(v)
    ذاكرة_أرجع(p)
    غير_آمن { إغلاق() }
    أرجع 0
}
"#;
    for arena in [false, true] {
        compile_run_source(arena, extra_c, source, &["55"]);
    }
}

// ─── Control 7: borrowed slot not freed by shim (O1) ─────────────────────
#[test]
fn p3_f4_python_borrowed_not_freed_both_routes() {
    if !python_or_skip() {
        return;
    }
    let extra_c = r#"
__declspec(dllexport) long long py_touch(long long *ptr) {
    if (!ptr) return -1;
    char c[128];
    snprintf(c, sizeof(c), "(%lld)+1", *ptr);
    PyObject *r = py_eval(c);
    long long v = 0;
    if (r) { v = PyLong_AsLongLong(r); Py_DecRef(r); }
    *ptr = v;
    return v;
}
"#;
    let source = r#"
خارجي "py_touch" دالة لمس(مؤشر: مؤشر) -> عدد
خارجي "py_shutdown" دالة إغلاق()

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
    غير_آمن { إغلاق() }
    أرجع 0
}
"#;
    for arena in [false, true] {
        compile_run_source(arena, extra_c, source, &["11", "11"]);
    }
}

// ─── Control 8: missing symbol fails at link ─────────────────────────────
#[test]
fn p3_f4_python_missing_symbol_fails_at_link_both_routes() {
    if !python_or_skip() {
        return;
    }
    let extra_c = r#"
__declspec(dllexport) long long py_present(void) { return 1; }
"#;
    let source = r#"
خارجي "py_missing_symbol_xyz" دالة مفقود() -> عدد

دالة رئيسية() -> عدد {
    متغير v: عدد = 0
    غير_آمن { v = مفقود() }
    اطبع_عدد(v)
    أرجع 0
}
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        build_python_shim(dir.path(), extra_c);
        let la = link_args(dir.path());
        let la_refs: Vec<&str> = la.iter().map(|s| s.as_str()).collect();
        let (code, combined) = compile_in(dir.path(), arena, source, &la_refs);
        let exe = dir.path().join("output.exe");
        assert!(
            code != 0 || !exe.is_file(),
            "expected failure (arena={arena}), but succeeded:\n{combined}"
        );
    }
}

// ─── Control 9: unsafe boundary ──────────────────────────────────────────
#[test]
fn p3_f4_python_unsafe_boundary_both_routes() {
    if !python_or_skip() {
        return;
    }
    let extra_c = r#"
__declspec(dllexport) long long py_one(void) {
    PyObject *r = py_eval("1");
    long long out = -1;
    if (r) { out = PyLong_AsLongLong(r); Py_DecRef(r); }
    return out;
}
"#;
    let source_bad = r#"
خارجي "py_one" دالة واحد() -> عدد

دالة رئيسية() -> عدد {
    متغير v: عدد = واحد()
    اطبع_عدد(v)
    أرجع 0
}
"#;
    let source_ok = r#"
خارجي "py_init" دالة تهيئة() -> عدد
خارجي "py_one" دالة واحد() -> عدد
خارجي "py_shutdown" دالة إغلاق()

دالة رئيسية() -> عدد {
    متغير ر: عدد = 0
    غير_آمن { ر = تهيئة() }
    متغير v: عدد = 0
    غير_آمن { v = واحد() }
    اطبع_عدد(v)
    غير_آمن { إغلاق() }
    أرجع 0
}
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        build_python_shim(dir.path(), extra_c);
        let la = link_args(dir.path());
        let la_refs: Vec<&str> = la.iter().map(|s| s.as_str()).collect();
        let (code, _combined) = compile_in(dir.path(), arena, source_bad, &la_refs);
        assert_ne!(code, 0, "expected rejection outside unsafe (arena={arena})");

        let (code, combined) = compile_in(dir.path(), arena, source_ok, &la_refs);
        assert_eq!(code, 0, "compile failed (arena={arena}):\n{combined}");
        let (rc, out) = run_exe(dir.path());
        assert_eq!(rc, 0, "run failed (arena={arena}):\n{out}");
        assert_eq!(stdout_lines(&out), vec!["1".to_string()]);
        assert_clean_run(&out, arena);
    }
}

// ─── Control 10: i32 ABI casts ───────────────────────────────────────────
#[test]
fn p3_f4_python_abi_i32_casts_both_routes() {
    if !python_or_skip() {
        return;
    }
    let extra_c = r#"
__declspec(dllexport) int py_i32_add(int a, int b) {
    char c[128];
    snprintf(c, sizeof(c), "(%d)+(%d)", a, b);
    PyObject *r = py_eval(c);
    int out = 0;
    if (r) { out = (int)PyLong_AsLong(r); Py_DecRef(r); }
    return out;
}
"#;
    let source = r#"
خارجي "py_i32_add" دالة جمع32(أ: عدد32, ب: عدد32) -> عدد32
خارجي "py_shutdown" دالة إغلاق()

دالة رئيسية() -> عدد {
    متغير ع: عدد32 = 0
    غير_آمن { ع = جمع32(2, 3) }
    اطبع_عدد(ع)
    غير_آمن { إغلاق() }
    أرجع 0
}
"#;
    for arena in [false, true] {
        let combined = compile_run_source(arena, extra_c, source, &["5"]);
        assert!(
            !combined.contains("%%"),
            "malformed IR (arena={arena}):\n{combined}"
        );
    }
}

// ─── Control 11: ordinary extern unaffected ───────────────────────────────
#[test]
fn p3_f4_python_ordinary_extern_unaffected_both_routes() {
    if !python_or_skip() {
        return;
    }
    let source = r#"
دالة رئيسية() -> عدد {
    متغير ن: نص = "abc"
    متغير ل: عدد = طول_نص(ن)
    اطبع_عدد(ل)
    أرجع 0
}
"#;
    for arena in [false, true] {
        let dir = tempfile::tempdir().expect("workspace");
        let (code, combined) = compile_in(dir.path(), arena, source, &[]);
        assert_eq!(code, 0, "compile failed (arena={arena}):\n{combined}");
        let (rc, out) = run_exe(dir.path());
        assert_eq!(rc, 0, "run failed (arena={arena}):\n{out}");
        assert_eq!(stdout_lines(&out), vec!["3".to_string()]);
        assert_clean_run(&out, arena);
    }
}

// ─── Control 12: shim-allocated string result, Shahin-released (O2) ───────
#[test]
fn p3_f4_python_allocated_string_result_owned_both_routes() {
    if !python_or_skip() {
        return;
    }
    let extra_c = r#"
__declspec(dllexport) char *py_make_text(void) {
    PyObject *r = py_eval("''.join(['sha','hin'])");
    if (!r) return NULL;
    const char *s = PyUnicode_AsUTF8(r);
    if (!s) { Py_DecRef(r); PyErr_Print(); return NULL; }
    size_t n = strlen(s);
    char *buf = (char *)malloc(n + 1);
    if (buf) memcpy(buf, s, n + 1);
    Py_DecRef(r);
    return buf;
}
__declspec(dllexport) long long py_cstr_len(const char *s) {
    py_ensure();
    PyObject *u = PyUnicode_FromString(s ? s : "");
    if (!u) { PyErr_Print(); return -1; }
    Py_ssize_t n = PyUnicode_GetLength(u);
    Py_DecRef(u);
    return (long long)n;
}
__declspec(dllexport) void py_free_text(char *ptr) {
    free(ptr);
}
"#;
    let source = r#"
خارجي "py_make_text" دالة نص_جديد() -> مؤشر
خارجي "py_cstr_len" دالة طول(نص: مؤشر) -> عدد
خارجي "py_free_text" دالة تحرير_نص(نص: مؤشر)
خارجي "py_shutdown" دالة إغلاق()

دالة رئيسية() -> عدد {
    متغير p: مؤشر
    غير_آمن { p = نص_جديد() }
    متغير ل: عدد = 0
    غير_آمن { ل = طول(p) }
    اطبع_عدد(ل)
    غير_آمن { تحرير_نص(p) }
    غير_آمن { إغلاق() }
    أرجع 0
}
"#;
    for arena in [false, true] {
        compile_run_source(arena, extra_c, source, &["6"]);
    }
}
