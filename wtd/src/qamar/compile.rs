//! Qamar Compilation - Compile to executable

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static BUILD_TEMP_NEXT: AtomicU64 = AtomicU64::new(0);

/// A writable temp directory owned by one `compile_to_exe` call.
///
/// Windows toolchains (`llc`/GCC) create their own intermediate files through
/// `TEMP`/`TMP`. On a host where the user's `C:\Users\...\Temp` rejects
/// writes, the tools fail before the link step even though the requested
/// output path is writable. The build therefore gets a private directory next
/// to its output and exports it to every child process; the guard removes it on
/// success and on every early return.
struct BuildTempDir(PathBuf);

impl Drop for BuildTempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn create_build_temp(output_path: &str) -> Result<BuildTempDir, String> {
    let output = env::current_dir()
        .map_err(|e| format!("Failed to get current dir: {}", e))?
        .join(output_path);
    let parent = output.parent().unwrap_or_else(|| Path::new("."));
    let id = BUILD_TEMP_NEXT.fetch_add(1, Ordering::Relaxed);
    let path = parent.join(format!(".shahin-build-{}-{}", std::process::id(), id));
    std::fs::create_dir_all(&path).map_err(|e| {
        format!(
            "Failed to create build temp directory {}: {}",
            path.display(),
            e
        )
    })?;
    Ok(BuildTempDir(path))
}

fn use_build_temp(cmd: &mut Command, temp: &BuildTempDir) {
    cmd.env("TEMP", &temp.0)
        .env("TMP", &temp.0)
        .env("TMPDIR", &temp.0);
}

/// Does `root` look like a usable LLVM 18 toolchain? Mirrors the validator in
/// `setup_env.ps1`: the linker, the optimiser, the assembler and `lib/` must all
/// be present, otherwise `llc` can appear to work and the link step fails later.
fn is_llvm_toolchain(root: &Path) -> bool {
    let bin = root.join("bin");
    #[cfg(target_os = "windows")]
    {
        bin.join("lld-link.exe").exists()
            && bin.join("llc.exe").exists()
            && bin.join("clang.exe").exists()
            && bin.join("llvm-lib.exe").exists()
            && bin.join("llvm-mc.exe").exists()
            && root.join("lib").exists()
    }
    #[cfg(not(target_os = "windows"))]
    {
        bin.join("llc").exists()
            && bin.join("clang").exists()
            && root.join("lib").exists()
    }
}

/// Does `root` look like a usable w64devkit (MinGW) root?
fn is_w64devkit(root: &Path) -> bool {
    #[cfg(target_os = "windows")]
    {
        root.join("bin").join("gcc.exe").exists()
    }
    #[cfg(not(target_os = "windows"))]
    {
        root.join("bin").join("gcc").exists()
    }
}

/// Search one directory for a toolchain matching `accept`, including the nested
/// same-name layout produced by extracting an archive twice
/// (`<dir>/clang+llvm-X/clang+llvm-X/…`), which is how the bundled toolchains are
/// usually unpacked.
fn find_in_dir(dir: &Path, prefix: &str, accept: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut candidates: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.is_dir()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.starts_with(prefix))
                    .unwrap_or(false)
        })
        .collect();
    // Deterministic order: a stable pick regardless of directory enumeration.
    candidates.sort();
    for cand in candidates {
        if accept(&cand) {
            return Some(cand);
        }
        // Nested same-name layout.
        if let Ok(inner) = std::fs::read_dir(&cand) {
            let mut nested: Vec<PathBuf> = inner
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| {
                    p.is_dir()
                        && p.file_name()
                            .and_then(|n| n.to_str())
                            .map(|n| n.starts_with(prefix))
                            .unwrap_or(false)
                })
                .collect();
            nested.sort();
            for n in nested {
                if accept(&n) {
                    return Some(n);
                }
            }
        }
    }
    None
}

/// Walk the ancestors of `start` looking for a toolchain directory named
/// `prefix*`. Bounded: only direct children (and their same-name children) of each
/// ancestor are considered, never a recursive disk scan.
fn find_toolchain_from(
    start: &Path,
    prefix: &str,
    accept: &dyn Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let mut cur: Option<&Path> = Some(start);
    let mut depth = 0;
    while let Some(dir) = cur {
        if depth > 6 {
            break;
        }
        if let Some(found) = find_in_dir(dir, prefix, accept) {
            return Some(found);
        }
        cur = dir.parent();
        depth += 1;
    }
    None
}

/// Resolve a toolchain root: the explicit environment variable first (validated,
/// never trusted blindly), then an automatic search next to the working directory,
/// the executable and the build manifest directory.
fn resolve_toolchain(
    env_var: &str,
    prefix: &str,
    accept: &dyn Fn(&Path) -> bool,
) -> Option<PathBuf> {
    if let Ok(value) = env::var(env_var) {
        let trimmed = value.trim();
        if !trimmed.is_empty() {
            let p = PathBuf::from(trimmed);
            if accept(&p) {
                return Some(p);
            }
            // A stale env var (pointing to a non-existent or invalid path) is
            // cleared: fall through to auto-detection instead of failing.
            if !p.exists() {
                // Stale path; ignore and auto-detect below.
            } else {
                // An explicit-but-invalid setting is reported by the caller; do not
                // silently substitute a different toolchain.
                return None;
            }
        }
    }
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Ok(cwd) = env::current_dir() {
        roots.push(cwd);
    }
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            roots.push(dir.to_path_buf());
        }
    }
    roots.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    for root in roots {
        if let Some(found) = find_toolchain_from(&root, prefix, accept) {
            return Some(found);
        }
    }
    None
}

/// True when the caller set the variable to something (even if invalid), so the
/// error message can distinguish "not set" from "set to a bad path".
fn env_is_set(name: &str) -> bool {
    env::var(name)
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false)
}

/// Resolve the LLVM toolchain root.
///
/// Order: `SHAHIN_LLVM_PREFIX` (validated), then an automatic search for a
/// `clang+llvm-*` directory next to the working directory / executable / manifest
/// directory. An empty path means "use the tools on PATH".
fn llvm_toolchain() -> Option<PathBuf> {
    resolve_toolchain("SHAHIN_LLVM_PREFIX", "clang+llvm-", &is_llvm_toolchain)
}

/// Resolve the w64devkit (MinGW) root.
///
/// Order: `SHAHIN_W64DEVKIT` (validated), then an automatic search for a
/// `w64devkit*` directory next to the working directory / executable / manifest
/// directory. `None` means "use `gcc` from PATH".
fn w64devkit_root() -> Option<PathBuf> {
    resolve_toolchain("SHAHIN_W64DEVKIT", "w64devkit", &is_w64devkit)
}

/// Actionable error for a missing toolchain. The previous message was whatever
/// `CreateProcess` returned for a non-existent `gcc.exe` -- literally
/// "program not found" -- which told the user nothing about what to install or
/// which variable to set.
fn missing_toolchain_error(tool: &str, env_var: &str, expected: &str, searched: &str) -> String {
    let state = if env_is_set(env_var) {
        format!("{env_var} is set but does not point at a usable toolchain")
    } else {
        format!("{env_var} is not set")
    };
    format!(
        "cannot {tool}: no usable toolchain found ({state}).\n\
         Expected {expected}.\n\
         Fix: set {env_var} to the toolchain root, or install/extract it next to the \
         compiler so it is found automatically (searched: {searched})."
    )
}

// ---------------------------------------------------------------------------
// SH-RUNTIME-SURFACE-GAP-01 §7 — report-stage undefined-reference scan.
//
// Deliberately a REPORT, not a gate: nothing here changes the exit code, blocks
// the link, or prints anything for a clean module. It exists because a builtin
// that was never wired to a runtime symbol either dies inside llc with
// `use of undefined value '@w_x62cx630x631'` — a mangled name the user cannot
// read — or declares a symbol no definition provides. Measured 2026-11-03:
// `جذر(9.0)` exits 1 while `رياضيات_جذر(9.0)` exits 0, and 83 prelude names have
// no implementation trace anywhere in `src/`.
//
// Promotion to a hard rejection is the owner's decision, because turning a
// silent acceptance into an error can redden cells the other teams currently
// hold green. See docs/compiler/SH-MATH-RUNTIME-HANDOVER-01.md.
// ---------------------------------------------------------------------------

/// How a called symbol is missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UndefinedKind {
    /// Called but neither defined nor declared in the module — llc fails here.
    NoDeclaration,
    /// Declared and called, but no definition is found in the runtime source.
    /// Only the project's own namespaces (`shahin_`, mangled `w_`) are reported,
    /// so CRT/libc symbols resolved by the system libraries stay silent.
    NotInRuntime,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UndefinedRef {
    pub symbol: String,
    pub kind: UndefinedKind,
    /// Source spelling recovered from the `w_` mangling, but only when the
    /// symbol really decodes to at least one non-ASCII character. It is a
    /// probable name, not a proof: `sanitize` encodes every non-alphanumeric
    /// character, so an ASCII symbol that happens to look like `x` + hex can
    /// decode to something wrong. The report words it as a candidate.
    pub language_name: Option<String>,
}

fn is_ir_symbol_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '.'
}

/// The `@name` of a line that defines or declares a global, up to the `(` that
/// makes it callable. Anonymous globals (`@0 = …`) are skipped: a name that is
/// all digits is a constant slot, not a call target.
fn global_name_at(line: &str, after: usize) -> Option<String> {
    let bytes: Vec<char> = line.chars().skip(after).collect();
    let mut name = String::new();
    for c in bytes {
        if is_ir_symbol_char(c) {
            name.push(c);
        } else {
            break;
        }
    }
    if name.is_empty() || name.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(name)
}

/// Callable globals the module itself defines, plus globals it initialises —
/// an alias or a stored function pointer is a definition for our purposes.
fn defined_global_names(ir: &str) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    for raw in ir.lines() {
        let line = raw.trim_start();
        if line.starts_with("define ") {
            if let Some(at) = line.find('@') {
                if let Some(n) = global_name_at(line, at + 1) {
                    out.insert(n);
                }
            }
        } else if line.starts_with('@') {
            if let Some(eq) = line.find("= ") {
                let tail = &line[eq + 2..];
                if tail.starts_with("alias") || tail.starts_with("global") {
                    if let Some(n) = global_name_at(line, 1) {
                        out.insert(n);
                    }
                }
            }
        }
    }
    out
}

/// `declare <type> @name(...)` — the module says the symbol exists elsewhere.
fn declared_global_names(ir: &str) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    for raw in ir.lines() {
        let line = raw.trim_start();
        if !line.starts_with("declare ") {
            continue;
        }
        if let Some(at) = line.find('@') {
            if let Some(n) = global_name_at(line, at + 1) {
                out.insert(n);
            }
        }
    }
    out
}

/// Every `@name(` on a line that is *not* itself a definition or declaration.
/// The `(` rule is what keeps data references, metadata and string-constant
/// slots out of the report, but a `declare … @sym(…)` line also has `@sym(`: that
/// is the declaration site, not a call, and counting it made every unused
/// declaration look like an undefined reference (caught on 2026-11-03 by
/// `@shahin_bounds_check`, which `mir_to_ir.rs:605` declares and nothing defines).
/// Linear in the IR size.
fn called_global_names(ir: &str) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    for raw in ir.lines() {
        let line = raw.trim_start();
        if line.starts_with("define ")
            || line.starts_with("declare ")
            || line.starts_with('@')
            || line.starts_with("source_filename")
            || line.starts_with("target ")
            || line.starts_with("attributes ")
        {
            continue;
        }
        let chars: Vec<char> = raw.chars().collect();
        let mut i = 0usize;
        while i < chars.len() {
            if chars[i] != '@' {
                i += 1;
                continue;
            }
            let mut j = i + 1;
            let mut name = String::new();
            while j < chars.len() && is_ir_symbol_char(chars[j]) {
                name.push(chars[j]);
                j += 1;
            }
            if !name.is_empty()
                && !name.chars().all(|c| c.is_ascii_digit())
                && chars.get(j) == Some(&'(')
                && !name.starts_with("llvm.")
            {
                out.insert(name);
            }
            i = j.max(i + 1);
        }
    }
    out
}

/// Is `sym` defined in the runtime C source? A definition or a declaration
/// written across lines (`sym` then whitespace/newline then `(`) both count, as
/// does a `#define`. This is a text scan, not a parser: it can only ever
/// under-report, never invent a missing symbol.
fn runtime_source_defines(runtime_c: &str, sym: &str) -> bool {
    let hay = runtime_c;
    let needle = format!("{}(", sym);
    if hay.contains(&needle) {
        return true;
    }
    let mut from = 0usize;
    while let Some(pos) = hay[from..].find(sym) {
        let abs = from + pos;
        let after = abs + sym.len();
        let tail: Vec<char> = hay[after..].chars().take(64).collect();
        let first = tail.iter().find(|c| !c.is_whitespace());
        if first == Some(&'(') {
            return true;
        }
        from = abs + sym.len();
        if from >= hay.len() {
            break;
        }
    }
    false
}

/// `w_x62cx630x631` → `Some("جذر")`, `w_x646x635_x643x631x631` → `Some("قاموس_أدرج")`.
/// Returns `None` unless at least one group decoded above U+007F, so plain ASCII
/// symbols are never given a fabricated source name.
pub fn demangle_shahin_symbol(symbol: &str) -> Option<String> {
    let rest: Vec<char> = symbol.strip_prefix("w_")?.chars().collect();
    let mut out = String::new();
    let mut decoded_non_ascii = 0usize;
    let mut i = 0usize;
    while i < rest.len() {
        if rest[i] == 'x' {
            let mut j = i + 1;
            let mut digits = String::new();
            while j < rest.len() && rest[j].is_ascii_hexdigit() {
                digits.push(rest[j]);
                j += 1;
            }
            if digits.len() >= 2 {
                if let Ok(cp) = u32::from_str_radix(&digits, 16) {
                    if let Some(c) = char::from_u32(cp) {
                        if (c as u32) > 0x7f {
                            decoded_non_ascii += 1;
                        }
                        out.push(c);
                        i = j;
                        continue;
                    }
                }
            }
        }
        out.push(rest[i]);
        i += 1;
    }
    if decoded_non_ascii > 0 {
        Some(out)
    } else {
        None
    }
}

/// The scan. Deterministic (sorted sets), allocation-light, and returns an
/// empty vector for a well-wired module.
pub fn scan_undefined_references(ir: &str, runtime_c: &str) -> Vec<UndefinedRef> {
    let defined = defined_global_names(ir);
    let declared = declared_global_names(ir);
    let called = called_global_names(ir);
    let mut out: Vec<UndefinedRef> = Vec::new();

    for sym in &called {
        if defined.contains(sym) {
            continue;
        }
        if declared.contains(sym) {
            let ours = sym.starts_with("shahin_") || sym.starts_with("w_");
            if ours && !runtime_source_defines(runtime_c, sym) {
                out.push(UndefinedRef {
                    symbol: sym.clone(),
                    kind: UndefinedKind::NotInRuntime,
                    language_name: demangle_shahin_symbol(sym),
                });
            }
            continue;
        }
        out.push(UndefinedRef {
            symbol: sym.clone(),
            kind: UndefinedKind::NoDeclaration,
            language_name: demangle_shahin_symbol(sym),
        });
    }
    out
}

/// Text block for the user. Empty string means nothing to say, so the caller
/// can skip printing entirely.
pub fn format_undefined_report(findings: &[UndefinedRef]) -> String {
    if findings.is_empty() {
        return String::new();
    }
    let hard = findings
        .iter()
        .filter(|f| f.kind == UndefinedKind::NoDeclaration)
        .count();
    let mut s =
        String::from("\n[تحذير ربط] تحليل أولي للرموز غير المعرَّفة (إخباري فقط، لا يوقف البناء):\n");
    for f in findings {
        let name = match &f.language_name {
            Some(n) => format!(" — الاسم المحتمل في المصدر: {n}"),
            None => String::new(),
        };
        let why = match f.kind {
            UndefinedKind::NoDeclaration => "لا define ولا declare في الوحدة",
            UndefinedKind::NotInRuntime => "مُعلَن لكن لا تعريف له في كود التشغيل",
        };
        s.push_str(&format!("  - @{}: {why}{name}\n", f.symbol));
    }
    if hard > 0 {
        s.push_str(&format!(
            "  {hard} من هذه الإشارات سيمنع llc اكتمال الوحدة؛ السبب المعتاد أن الدالة مكتوبة في المكتبة القياسية ولم تُسجَّل بعد في جدول خفض builtin_registry.\n"
        ));
    }
    s
}

/// Compile an LLVM module to an executable file
///
/// This uses Clang for compiling LLVM IR and MinGW for linking
pub fn compile_to_exe(ir_code: &str, output_path: &str, optimize: bool) -> Result<(), String> {
    compile_to_exe_with_links(ir_code, output_path, optimize, &[], &[])
}

pub fn compile_to_exe_with_links(
    ir_code: &str,
    output_path: &str,
    optimize: bool,
    link_libs: &[String],
    link_dirs: &[String],
) -> Result<(), String> {
    // On Windows the executable must carry the .exe extension; on Linux it must
    // not. Callers may pass either "output" or "output.exe"; normalize here so
    // the produced file name matches the platform.
    let output_path = if cfg!(target_os = "windows") && !output_path.ends_with(".exe") {
        format!("{}.exe", output_path)
    } else {
        output_path.to_string()
    };
    // Write IR to a temp file
    let current_dir =
        std::env::current_dir().map_err(|e| format!("Failed to get current dir: {}", e))?;
    let full_ir_path = current_dir.join(format!("{}.ll", output_path));
    let ir_path = full_ir_path.to_string_lossy().to_string();
    std::fs::write(&ir_path, ir_code).map_err(|e| format!("Failed to write IR file: {}", e))?;

    let build_temp = create_build_temp(&output_path)?;

    // Report-stage scan (SH-RUNTIME-SURFACE-GAP-01). Reads the same runtime
    // source the link step below compiles; a missing/unreadable runtime file
    // means no evidence, so nothing is printed rather than guessing. Never
    // fatal, and silent for a clean module.
    {
        let runtime_c = include_str!("runtime.c");
        let findings = scan_undefined_references(ir_code, runtime_c);
        let report = format_undefined_report(&findings);
        if !report.is_empty() {
            eprint!("{}", report);
        }
    }

    // LLVM toolchain (SHAHIN_LLVM_PREFIX, auto-detected, else PATH).
    //
    // An explicit-but-unusable variable is reported instead of silently falling back
    // to PATH: the previous behaviour spawned a bare `llc.exe`/`gcc.exe` and surfaced
    // whatever the OS said ("program not found"), which named neither the tool nor
    // the fix.
    let llvm_root = llvm_toolchain();
    if llvm_root.is_none() && env_is_set("SHAHIN_LLVM_PREFIX") {
        return Err(missing_toolchain_error(
            "compile the LLVM IR",
            "SHAHIN_LLVM_PREFIX",
            "an LLVM 18 root containing bin/llc.exe, bin/clang.exe and lib/",
            "the working directory, the compiler's own directory and their ancestors",
        ));
    }
    #[cfg(target_os = "windows")]
    let llc_name = "llc.exe";
    #[cfg(not(target_os = "windows"))]
    let llc_name = "llc";
    let llc_path = match &llvm_root {
        Some(root) => root.join("bin").join(llc_name),
        None => PathBuf::from(llc_name),
    };

    // MinGW toolchain (SHAHIN_W64DEVKIT, auto-detected, else PATH).
    let w64 = w64devkit_root();
    if w64.is_none() && env_is_set("SHAHIN_W64DEVKIT") {
        return Err(missing_toolchain_error(
            "compile the runtime",
            "SHAHIN_W64DEVKIT",
            "a w64devkit root containing bin/gcc.exe",
            "the working directory, the compiler's own directory and their ancestors",
        ));
    }
    #[cfg(target_os = "windows")]
    let gcc_name = "gcc.exe";
    #[cfg(not(target_os = "windows"))]
    let gcc_name = "gcc";
    let mingw_gcc = match &w64 {
        Some(root) => root.join("bin").join(gcc_name),
        None => PathBuf::from(gcc_name),
    };
    let w64devkit_lib = w64.as_ref().map(|r| r.join("lib"));

    // Compile runtime.c to object file using w64devkit's GCC. The source is
    // embedded at compile time so the binary does not depend on a filesystem
    // path to runtime.c (which differs between Windows and POSIX hosts).
    #[cfg(target_os = "windows")]
    let runtime_obj_ext = ".obj";
    #[cfg(not(target_os = "windows"))]
    let runtime_obj_ext = ".o";
    let runtime_obj_path = format!("{}_runtime{}", output_path, runtime_obj_ext);

    let mut runtime_compile_cmd = Command::new(&mingw_gcc);
    runtime_compile_cmd
        .arg("-c")
        .arg("-x")
        .arg("c")
        .arg("-")
        .arg("-o")
        .arg(&runtime_obj_path)
        .arg("-fno-stack-protector")
        .arg("-O2")
        .arg("-w");
    if let Some(root) = w64.as_ref() {
        runtime_compile_cmd.arg("-B").arg(root.join("bin"));
    }
    use_build_temp(&mut runtime_compile_cmd, &build_temp);

    use std::io::Write;
    use std::process::Stdio;
    runtime_compile_cmd.stdin(Stdio::piped());
    runtime_compile_cmd.stdout(Stdio::piped());
    runtime_compile_cmd.stderr(Stdio::piped());

    let mut child = runtime_compile_cmd
        .spawn()
        .map_err(|e| format!("Failed to compile runtime: {}", e))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(include_str!("runtime.c").as_bytes());
    }
    let output = child
        .wait_with_output()
        .map_err(|e| format!("Failed to compile runtime: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Runtime compilation failed: {}", stderr));
    }

    // Compile LLVM IR to object file using llc
    #[cfg(target_os = "windows")]
    let obj_ext = ".obj";
    #[cfg(not(target_os = "windows"))]
    let obj_ext = ".o";
    let obj_path = format!("{}{}", output_path, obj_ext);

    // Same pre-flight check for the LLVM tools: a resolved toolchain whose `llc.exe`
    // is missing is a toolchain problem, not an IR problem. When nothing was resolved
    // the bare `llc.exe` is looked up on PATH and the OS reports it on the spawn below.
    if llvm_root.is_some() && !llc_path.exists() {
        return Err(missing_toolchain_error(
            "compile the LLVM IR",
            "SHAHIN_LLVM_PREFIX",
            "an LLVM 18 root containing bin/llc.exe, bin/clang.exe and lib/",
            "the working directory, the compiler's own directory and their ancestors",
        ));
    }

    let mut llc_cmd = Command::new(&llc_path);
    llc_cmd
        .arg(&ir_path)
        .arg("-o")
        .arg(&obj_path)
        .arg("--filetype=obj");

    // Add optimization if requested
    if optimize {
        llc_cmd.arg("-O2");
    }
    use_build_temp(&mut llc_cmd, &build_temp);

    let output = llc_cmd
        .output()
        .map_err(|e| format!("Failed to compile IR with llc: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!("LL IR compilation failed: {}\n{}", stderr, stdout));
    }

    // Now link using MinGW GCC from w64devkit
    let full_out_path = current_dir.join(output_path);
    let out_path_str = full_out_path.to_string_lossy().to_string();
    let full_runtime_path = current_dir.join(&runtime_obj_path);
    let runtime_path_str = full_runtime_path.to_string_lossy().to_string();

    let mut link_cmd = Command::new(&mingw_gcc);
    if let Some(root) = w64.as_ref() {
        link_cmd.arg("-B").arg(root.join("bin"));
    }
    link_cmd
        .arg("-o")
        .arg(&out_path_str)
        .arg(&obj_path)
        .arg(&runtime_path_str);
    #[cfg(target_os = "windows")]
    {
        link_cmd
            .arg("-static")
            .arg("-Wl,--whole-archive")
            .arg("-Wl,--no-whole-archive")
            .arg("-Wl,--defsym,__chkstk=___chkstk_ms")
            .arg("-u")
            .arg("print_i64")
            .arg("-u")
            .arg("print_str")
            .arg("-u")
            .arg("print_double");
        if let Some(lib) = &w64devkit_lib {
            link_cmd.arg("-L").arg(lib);
        }
        link_cmd
            .arg("-lgcc")
            .arg("-lmsvcrt")
            .arg("-lkernel32")
            .arg("-luser32")
            .arg("-lshell32")
            .arg("-lws2_32");
    }
    #[cfg(not(target_os = "windows"))]
    {
        link_cmd
            .arg("-no-pie")
            .arg("-u")
            .arg("print_i64")
            .arg("-u")
            .arg("print_str")
            .arg("-u")
            .arg("print_double")
            .arg("-lpthread")
            .arg("-lm")
            .arg("-ldl");
    }

    // User link inputs (F1 1.4): search dirs first, then libs, in order.
    for dir in link_dirs {
        link_cmd.arg("-L").arg(dir);
    }
    for lib in link_libs {
        let lower = lib.to_lowercase();
        let is_file = lib.contains('/')
            || lib.contains('\\')
            || lower.ends_with(".a")
            || lower.ends_with(".lib")
            || lower.ends_with(".o")
            || lower.ends_with(".dll")
            || lower.ends_with(".def");
        if is_file {
            link_cmd.arg(lib);
        } else {
            link_cmd.arg(format!("-l{}", lib));
        }
    }

    if optimize {
        link_cmd.arg("-O2");
    }
    use_build_temp(&mut link_cmd, &build_temp);

    let output = link_cmd
        .output()
        .map_err(|e| format!("Failed to run GCC for linking: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!("GCC linking failed: {}\n{}", stderr, stdout));
    }

    // Clean up temp files (commented out for debugging)
    // let _ = std::fs::remove_file(&ir_path);
    // let _ = std::fs::remove_file(&obj_path);
    // let _ = std::fs::remove_file(&runtime_obj_path);

    Ok(())
}

/// Run the compiled executable and return its output
pub fn run_exe(exe_path: &str) -> Result<String, String> {
    // Get current directory and create full path
    let current_dir =
        std::env::current_dir().map_err(|e| format!("Failed to get current dir: {}", e))?;
    let full_path = current_dir.join(exe_path);
    let full_path_str = full_path.to_string_lossy().to_string();

    let output = std::process::Command::new(&full_path_str)
        .output()
        .map_err(|e| format!("Failed to run executable: {}", e))?;

    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();

    if !output.status.success() {
        return Err(format!(
            "Executable failed with status: {}\nstdout: {}\nstderr: {}",
            output.status, stdout, stderr
        ));
    }

    Ok(stdout)
}

#[cfg(test)]
mod tests {
    //! Toolchain resolution cells (`AO-ENV-TOOLCHAIN-01`).
    //!
    //! A missing `SHAHIN_W64DEVKIT` used to surface as the opaque OS text
    //! `Failed to compile runtime: program not found`, because the compiler spawned
    //! a bare `gcc.exe` and reported whatever `CreateProcess` said. The compiler now
    //! resolves both toolchains next to the working directory / executable first and
    //! otherwise reports which toolchain is missing and how to point at it.

    use super::*;
    use std::fs;

    fn touch(path: &Path) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        fs::write(path, b"").expect("create file");
    }

    /// Build a fake but structurally valid LLVM toolchain (all five tools + lib/).
    fn fake_llvm(root: &Path) {
        #[cfg(target_os = "windows")]
        let tools = ["lld-link.exe", "llc.exe", "clang.exe", "llvm-lib.exe", "llvm-mc.exe"];
        #[cfg(not(target_os = "windows"))]
        let tools = ["llc", "clang"];
        for tool in tools {
            touch(&root.join("bin").join(tool));
        }
        fs::create_dir_all(root.join("lib")).expect("lib dir");
    }

    fn fake_w64devkit(root: &Path) {
        #[cfg(target_os = "windows")]
        touch(&root.join("bin").join("gcc.exe"));
        #[cfg(not(target_os = "windows"))]
        touch(&root.join("bin").join("gcc"));
    }

    #[test]
    fn finds_a_flat_w64devkit_next_to_the_start_directory() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path().join("w64devkit");
        fake_w64devkit(&root);

        let found = find_toolchain_from(tmp.path(), "w64devkit", &is_w64devkit);
        assert_eq!(found.as_deref(), Some(root.as_path()));
    }

    #[test]
    fn finds_a_nested_llvm_toolchain_layout() {
        // Double-extracted archives produce `clang+llvm-X/clang+llvm-X/...`.
        let tmp = tempfile::tempdir().expect("tempdir");
        let outer = tmp.path().join("clang+llvm-18.1.0");
        let inner = outer.join("clang+llvm-18.1.0");
        fake_llvm(&inner);

        let found = find_toolchain_from(tmp.path(), "clang+llvm-", &is_llvm_toolchain);
        assert_eq!(found.as_deref(), Some(inner.as_path()));
    }

    #[test]
    fn walks_up_from_a_nested_start_directory() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let root = tmp.path().join("w64devkit");
        fake_w64devkit(&root);
        let deep = tmp.path().join("a").join("b").join("c");
        fs::create_dir_all(&deep).expect("deep dir");

        let found = find_toolchain_from(&deep, "w64devkit", &is_w64devkit);
        assert_eq!(found.as_deref(), Some(root.as_path()));
    }

    #[test]
    fn rejects_a_directory_that_only_looks_like_a_toolchain() {
        // `bin/llc.exe` alone is not enough: the link step needs the whole toolchain.
        // Place the scratch tree in the parent of the repository so the resolver's
        // bounded ancestor walk never reaches the real toolchains that live in
        // the workspace root (see AO-ENV-TOOLCHAIN-01 §4.2).
        let parent = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."));
        let tmp = tempfile::tempdir_in(parent).expect("tempdir");
        let root = tmp.path().join("clang+llvm-18.1.0");
        #[cfg(target_os = "windows")]
        touch(&root.join("bin").join("llc.exe"));
        #[cfg(not(target_os = "windows"))]
        touch(&root.join("bin").join("llc"));

        assert!(
            find_toolchain_from(tmp.path(), "clang+llvm-", &is_llvm_toolchain).is_none(),
            "an incomplete LLVM tree must not be accepted"
        );
    }

    #[test]
    fn reports_an_empty_search_as_none() {
        // Place the scratch tree in the parent of the repository so the resolver's
        // bounded ancestor walk never reaches the real toolchains that live in
        // the workspace root (see AO-ENV-TOOLCHAIN-01 §4.2).
        let parent = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."));
        let tmp = tempfile::tempdir_in(parent).expect("tempdir");
        assert!(find_toolchain_from(tmp.path(), "w64devkit", &is_w64devkit).is_none());
        assert!(find_in_dir(tmp.path(), "nonexistent", &is_w64devkit).is_none());
    }

    #[test]
    fn missing_toolchain_error_names_the_variable_and_the_expectation() {
        let msg = missing_toolchain_error(
            "compile the runtime",
            "SHAHIN_W64DEVKIT",
            "a w64devkit root containing bin/gcc.exe",
            "the working directory",
        );
        assert!(
            msg.contains("SHAHIN_W64DEVKIT"),
            "must name the variable: {msg}"
        );
        assert!(
            msg.contains("bin/gcc.exe"),
            "must state the expectation: {msg}"
        );
        assert!(
            !msg.contains("program not found"),
            "must not be the raw OS text: {msg}"
        );
    }

    // --- SH-RUNTIME-SURFACE-GAP-01: report-stage undefined-reference scan ---

    /// The real witness shape: a call to the mangled form of `جذر` with neither
    /// `define` nor `declare`, which is what makes llc die. The scan must name
    /// it and recover the source spelling.
    #[test]
    fn gap01_undeclared_mangled_call_is_named_with_its_source_spelling() {
        let ir = r#"
define void @main() {
entry:
  %tmp_1 = call double @w_x62cx630x631(double 9.0)
  ret void
}
"#;
        let findings = scan_undefined_references(ir, "double shahin_math_sqrt(double x);");
        assert_eq!(findings.len(), 1, "one finding: {findings:?}");
        assert_eq!(findings[0].kind, UndefinedKind::NoDeclaration);
        assert_eq!(findings[0].symbol, "w_x62cx630x631");
        assert_eq!(findings[0].language_name.as_deref(), Some("جذر"));
        let report = format_undefined_report(&findings);
        assert!(report.contains("[تحذير ربط]"), "report header: {report}");
        assert!(report.contains("جذر"), "readable name: {report}");
    }

    /// A wired builtin must produce silence — this is what keeps the report from
    /// becoming noise on every valid program.
    #[test]
    fn gap01_declared_and_present_in_runtime_is_silent() {
        let ir = r#"
declare double @shahin_math_sqrt(double)
define void @main() {
  %t = call double @shahin_math_sqrt(double 9.0)
  ret void
}
"#;
        let runtime = "double shahin_math_sqrt(double x) { return sqrt(x); }";
        assert_eq!(scan_undefined_references(ir, runtime), Vec::new());
        assert_eq!(format_undefined_report(&[]), "");
    }

    /// Declared but no definition in the runtime source is the second class:
    /// llc accepts it, the link is what fails, and today it can pass silently
    /// when a stub library satisfies the symbol.
    #[test]
    fn gap01_declared_but_undefined_in_runtime_is_reported_as_not_in_runtime() {
        let ir = r#"
declare double @shahin_math_log2(double)
define void @main() {
  %t = call double @shahin_math_log2(double 8.0)
  ret void
}
"#;
        let findings = scan_undefined_references(ir, "double shahin_math_log(double x);");
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].kind, UndefinedKind::NotInRuntime);
        assert_eq!(findings[0].language_name, None);
    }

    /// A bare `declare` line is not a call. An unused declaration the module
    /// never references must stay silent — this is the `@shahin_bounds_check`
    /// case: `mir_to_ir.rs:605` and `runtime_abi.rs` declare it, no C source
    /// defines it, and every program still links because nothing calls it.
    #[test]
    fn gap01_a_declare_line_alone_is_not_counted_as_a_call() {
        let ir = "declare void @shahin_bounds_check(i64, i64, i8*)\n\
                  declare double @shahin_math_log(double)\n\
                  define void @m() {\n  ret void\n}\n";
        assert_eq!(scan_undefined_references(ir, ""), Vec::new());

        // The moment something calls it, the absence must be reported.
        let called = ir.replace(
            "define void @m() {",
            "define void @m() {\n  call void @shahin_bounds_check(i64 0, i64 1, i8* null)",
        );
        let findings = scan_undefined_references(&called, "");
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert_eq!(findings[0].symbol, "shahin_bounds_check");
        assert_eq!(findings[0].kind, UndefinedKind::NotInRuntime);
    }

    /// Inventory guard (the self-maintaining form of this slice): every
    /// `shahin_*` symbol the compiler emits a `declare` for must have a
    /// definition in the runtime C sources. This is how `@shahin_bounds_check`
    /// was found — declared in every module, defined nowhere, and invisible
    /// until something calls it.
    #[test]
    fn gap01_every_declared_shahin_symbol_has_a_runtime_definition() {
        let runtime = format!(
            "{}\n{}",
            include_str!("runtime.c"),
            include_str!("chkstk_wrapper.c")
        );
        let emitters = [
            include_str!("../mir_to_ir.rs"),
            include_str!("../runtime_abi.rs"),
            include_str!("../arena_to_mir.rs"),
            include_str!("../ast_to_mir.rs"),
        ];
        let mut checked = 0usize;
        for src in emitters {
            for line in src.lines() {
                if !line.contains("declare ") {
                    continue;
                }
                let chars: Vec<char> = line.chars().collect();
                for i in 0..chars.len() {
                    if chars[i] != '@' {
                        continue;
                    }
                    let mut j = i + 1;
                    let mut name = String::new();
                    while j < chars.len() && is_ir_symbol_char(chars[j]) {
                        name.push(chars[j]);
                        j += 1;
                    }
                    if !name.starts_with("shahin_") || chars.get(j) != Some(&'(') {
                        continue;
                    }
                    checked += 1;
                    assert!(
                        runtime_source_defines(&runtime, &name),
                        "declared in the compiler, defined nowhere: @{name}"
                    );
                }
            }
        }
        assert!(
            checked >= 50,
            "the inventory must actually cover the declaration tables, saw {checked}"
        );
    }

    /// CRT/libc and intrinsics are resolved by the system libraries: reporting
    /// them would be a false claim about the language surface.
    #[test]
    fn gap01_system_and_intrinsic_symbols_are_not_reported() {
        let ir = r#"
declare i32 @printf(i8*, ...)
declare i8* @malloc(i64)
declare double @llvm.sqrt.f64(double)
define void @main() {
  %p = call i32 (i8*, ...)* @printf(i8* null)
  %q = call double @llvm.sqrt.f64(double 4.0)
  ret void
}
"#;
        assert_eq!(
            scan_undefined_references(ir, "int main(void){return 0;}"),
            Vec::new()
        );
    }

    /// Definitions in the module itself, including a local helper the compiler
    /// emits with a mangled Arabic name, are not missing symbols.
    #[test]
    fn gap01_defined_in_module_is_not_reported() {
        let ir = r#"
@msg = private unnamed_addr constant [4 x i8] c"hello\00"
define double @w_x627x644x631(double %x) {
  ret double %x
}
define void @main() {
  %t = call double @w_x627x644x631(double 1.0)
  ret void
}
"#;
        assert_eq!(scan_undefined_references(ir, ""), Vec::new());
    }

    /// Anonymous global slots (`@0`, `@1`) appear in call-position text of
    /// initializers and must never be claimed as undefined functions.
    #[test]
    fn gap01_anonymous_global_slots_are_ignored() {
        let ir = r#"
@0 = private constant i32 7
define void @main() {
  %p = load i32, i32* @0
  ret void
}
"#;
        assert_eq!(scan_undefined_references(ir, ""), Vec::new());
    }

    /// The decoder is a candidate, not a proof: an ASCII-only symbol must not be
    /// given a fabricated source name. The Arabic fixtures below are the byte
    /// values of the source spellings, produced by the same rule as
    /// `NameSanitizer::sanitize` (`x` + hex codepoint per non-ASCII character).
    #[test]
    fn gap01_demangle_refuses_ascii_only_and_decodes_real_spellings() {
        assert_eq!(demangle_shahin_symbol("shahin_math_sqrt"), None);
        assert_eq!(demangle_shahin_symbol("w_print_i64"), None);
        assert_eq!(
            demangle_shahin_symbol("w_x62cx630x631").as_deref(),
            Some("جذر")
        );
        assert_eq!(
            demangle_shahin_symbol("w_x642x627x645x648x633_x623x62fx631x62c").as_deref(),
            Some("قاموس_أدرج")
        );
    }

    /// End to end on the real thing: the runtime source in this repository
    /// defines the math surface, so a module calling `shahin_math_sqrt` must be
    /// silent while one calling a symbol nobody wrote must be named.
    #[test]
    fn gap01_real_runtime_source_satisfies_the_math_surface() {
        let runtime = include_str!("runtime.c");
        for sym in [
            "shahin_math_sqrt",
            "shahin_math_log",
            "shahin_math_log10",
            "shahin_math_square",
            "shahin_math_cube",
            "shahin_math_is_integer",
            "shahin_stats_mean",
        ] {
            assert!(runtime_source_defines(runtime, sym), "{sym} must be found");
        }
        assert!(!runtime_source_defines(runtime, "shahin_math_not_written"));
        let ir = "declare double @shahin_math_sqrt(double)\ndefine void @m() {\n  %t = call double @shahin_math_sqrt(double 9.0)\n  ret void\n}\n";
        assert_eq!(scan_undefined_references(ir, runtime), Vec::new());
    }
}
