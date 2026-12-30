use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use tauri::{Emitter, Manager};

pub mod lsp_client;
use lsp_client::LspManager;

fn trace_ide_run(message: &str) {
    let path = std::env::temp_dir().join("shahin-ide-run.log");
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{message}");
    }
}

fn normalize_external_path(path: PathBuf) -> PathBuf {
    let value = path.to_string_lossy();
    if let Some(unc) = value.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{unc}"));
    }
    if let Some(local) = value.strip_prefix(r"\\?\") {
        return PathBuf::from(local);
    }
    path
}

fn compiler_dir() -> Result<PathBuf, String> {
    let configured = std::env::var_os("SHAHIN_COMPILER_DIR").map(PathBuf::from);
    let path =
        configured.unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."));
    let canonical = path
        .canonicalize()
        .map_err(|e| format!("تعذر تحديد مجلد المترجم: {e}"))?;
    Ok(normalize_external_path(canonical))
}

fn discover_llvm_root(compiler: &Path) -> Result<PathBuf, String> {
    let is_valid = |root: &Path| {
        root.join("bin").join("lld-link.exe").is_file()
            && root.join("bin").join("clang.exe").is_file()
            && root.join("bin").join("llvm-lib.exe").is_file()
            && root.join("bin").join("llc.exe").is_file()
            && root.join("bin").join("llvm-mc.exe").is_file()
            && root.join("lib").is_dir()
    };

    if let Some(configured) = std::env::var_os("SHAHIN_LLVM_PREFIX") {
        let root = PathBuf::from(configured);
        if is_valid(&root) {
            return root
                .canonicalize()
                .map(normalize_external_path)
                .map_err(|e| e.to_string());
        }
    }

    let entries =
        fs::read_dir(compiler).map_err(|e| format!("تعذر البحث عن LLVM داخل المستودع: {e}"))?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        if !name.to_string_lossy().starts_with("clang+llvm-") {
            continue;
        }
        let outer = entry.path();
        let nested = outer.join(&name);
        for candidate in [outer, nested] {
            if is_valid(&candidate) {
                return candidate
                    .canonicalize()
                    .map(normalize_external_path)
                    .map_err(|e| format!("تعذر تحديد مسار LLVM: {e}"));
            }
        }
    }

    Err(
        "لم أجد LLVM صالحًا. تأكد من وجود bin/lld-link.exe وملفات LLVM داخل مجلد المشروع."
            .to_string(),
    )
}

fn configure_compiler_command(command: &mut Command, compiler: &Path) -> Result<(), String> {
    trace_ide_run("configure: resolving LLVM");
    let llvm = discover_llvm_root(compiler)?;
    trace_ide_run(&format!("configure: LLVM={}", llvm.display()));
    let llvm_bin = llvm.join("bin");
    let w64devkit = compiler.join("w64devkit");
    let mut mingw_candidates = Vec::new();
    if let Some(configured) = std::env::var_os("SHAHIN_MINGW_BIN") {
        mingw_candidates.push(PathBuf::from(configured));
    }
    mingw_candidates.extend([
        w64devkit.join("bin"),
        PathBuf::from(r"C:\msys64\ucrt64\bin"),
        PathBuf::from(r"C:\msys64\mingw64\bin"),
    ]);
    let mingw_bin = mingw_candidates
        .into_iter()
        .find(|path| path.join("gcc.exe").is_file() && path.join("ld.exe").is_file())
        .ok_or("لم أجد GCC وGNU ld صالحين لتشغيل المترجم")?;
    trace_ide_run(&format!("configure: MinGW={}", mingw_bin.display()));
    let gcc = mingw_bin.join("gcc.exe");
    let dummy_libs = compiler.join("dummy_libs");
    let llvm_lib = llvm.join("lib");
    let crt_stub = compiler.join("crt_stub");

    let required_artifacts = ["tls_stub.obj", "round_stub.obj", "crt_stub_stripped.obj"];
    for artifact in required_artifacts {
        if !crt_stub.join(artifact).is_file() {
            return Err(format!(
                "ملف الربط {} غير موجود. شغّل setup_env.ps1 من جذر شاهين لإعداده.",
                crt_stub.join(artifact).display()
            ));
        }
    }
    if !dummy_libs.join("kernel32.lib").is_file() || !dummy_libs.join("msvcrt.lib").is_file() {
        return Err("مكتبات الربط داخل dummy_libs غير مكتملة. راجع إعداد بيئة شاهين.".to_string());
    }

    let mut path_entries = vec![llvm_bin, mingw_bin.clone()];
    if let Some(existing) = std::env::var_os("PATH") {
        path_entries.extend(std::env::split_paths(&existing));
    }
    let path =
        std::env::join_paths(path_entries).map_err(|e| format!("تعذر إعداد PATH للمترجم: {e}"))?;

    // Keep the compiler's stub/import libraries first, but preserve the MSVC
    // and Windows SDK library directories inherited from the IDE launcher.
    // Replacing LIB outright breaks dependency build-script links (for example
    // zmij) because link.exe can no longer resolve the standard CRT symbols.
    let mut lib_entries = vec![dummy_libs, llvm_lib];
    if let Some(existing) = std::env::var_os("LIB") {
        lib_entries.extend(std::env::split_paths(&existing));
    }
    let lib = std::env::join_paths(lib_entries)
        .map_err(|e| format!("تعذر إعداد مسارات مكتبات الربط: {e}"))?;

    let ide_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("تعذر تحديد مجلد IDE")?
        .to_path_buf();
    let temp_dir = ide_dir.join(".build-temp");
    fs::create_dir_all(&temp_dir)
        .map_err(|e| format!("تعذر تجهيز مجلد الملفات المؤقتة للمحرر: {e}"))?;

    trace_ide_run("configure: environment ready");
    command
        .env("SHAHIN_LLVM_PREFIX", &llvm)
        .env("SHAHIN_W64DEVKIT", &w64devkit)
        .env("SHAHIN_MINGW_BIN", &mingw_bin)
        // The compiler CLI is built with the bundled MinGW toolchain. Keep
        // this child Cargo process on GNU even though the Tauri shell itself
        // is built with MSVC; mixing the MSVC linker with Shahin's stub libs
        // leaves CRT symbols such as _fltused unresolved.
        .env("RUSTUP_TOOLCHAIN", "stable-x86_64-pc-windows-gnu")
        .env("CARGO_BUILD_TARGET", "x86_64-pc-windows-gnu")
        .env("CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER", &gcc)
        .env_remove("CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS")
        .env_remove("RUSTDOCFLAGS")
        .env("PATH", path)
        .env("LIB", lib)
        .env("TEMP", &temp_dir)
        .env("TMP", &temp_dir);

    Ok(())
}

fn workspace_root(workspace_dir: &str) -> Result<PathBuf, String> {
    let root = Path::new(workspace_dir)
        .canonicalize()
        .map_err(|e| format!("مجلد المشروع غير صالح: {e}"))?;
    if !root.is_dir() {
        return Err("مسار المشروع ليس مجلدًا".to_string());
    }
    Ok(root)
}

fn resolve_workspace_file(
    workspace_dir: &str,
    relative_path: &str,
    allow_missing: bool,
) -> Result<PathBuf, String> {
    let root = workspace_root(workspace_dir)?;
    let relative = Path::new(relative_path);
    if relative.as_os_str().is_empty()
        || relative.is_absolute()
        || relative.components().any(|part| {
            matches!(
                part,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err("مسار الملف يجب أن يكون نسبيًا داخل مجلد المشروع".to_string());
    }

    let candidate = root.join(relative);
    if candidate.exists() {
        let resolved = candidate
            .canonicalize()
            .map_err(|e| format!("تعذر تحديد مسار الملف: {e}"))?;
        if !resolved.starts_with(&root) || !resolved.is_file() {
            return Err("الملف خارج مجلد المشروع أو ليس ملفًا عاديًا".to_string());
        }
        return Ok(resolved);
    }

    if !allow_missing {
        return Err("الملف غير موجود داخل المشروع".to_string());
    }

    let parent = candidate.parent().ok_or("مسار الملف غير صالح")?;
    let resolved_parent = parent
        .canonicalize()
        .map_err(|e| format!("مجلد الملف غير موجود: {e}"))?;
    if !resolved_parent.starts_with(&root) {
        return Err("لا يمكن إنشاء ملف خارج مجلد المشروع".to_string());
    }
    let file_name = candidate.file_name().ok_or("اسم الملف غير صالح")?;
    Ok(resolved_parent.join(file_name))
}

#[tauri::command]
fn get_default_workspace() -> Result<String, String> {
    Ok(compiler_dir()?.to_string_lossy().into_owned())
}

#[tauri::command]
fn read_file(workspace_dir: String, path: String) -> Result<String, String> {
    let file = resolve_workspace_file(&workspace_dir, &path, false)?;
    fs::read_to_string(file).map_err(|e| format!("تعذر قراءة الملف: {e}"))
}

#[tauri::command]
fn save_file(workspace_dir: String, path: String, content: String) -> Result<(), String> {
    let file = resolve_workspace_file(&workspace_dir, &path, true)?;
    fs::write(file, content).map_err(|e| format!("تعذر حفظ الملف: {e}"))
}

fn collect_shahin_files(
    root: &Path,
    current: &Path,
    depth: usize,
    files: &mut Vec<String>,
) -> Result<(), String> {
    if depth > 6 {
        return Ok(());
    }

    let skipped_directories = [
        ".git",
        ".kilo",
        ".qoder",
        ".vscode",
        ".idea",
        ".temp",
        ".build-temp",
        "target",
        "node_modules",
        "dist",
        "vendor",
    ];

    let entries = fs::read_dir(current)
        .map_err(|e| format!("تعذر قراءة المجلد {}: {e}", current.display()))?;

    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let file_type = entry.file_type().map_err(|e| e.to_string())?;
        let path = entry.path();

        if file_type.is_dir() {
            let directory_name = entry.file_name().to_string_lossy().to_lowercase();
            if skipped_directories.contains(&directory_name.as_str()) {
                continue;
            }
            collect_shahin_files(root, &path, depth + 1, files)?;
            continue;
        }

        if !file_type.is_file() {
            continue;
        }

        let is_shahin = path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.eq_ignore_ascii_case("sha") || ext.eq_ignore_ascii_case("wtd"))
            .unwrap_or(false);

        if is_shahin {
            let relative = path
                .strip_prefix(root)
                .map_err(|e| format!("تعذر إنشاء مسار نسبي للملف: {e}"))?
                .to_string_lossy()
                .replace('\\', "/");
            files.push(relative);
        }
    }

    Ok(())
}

#[tauri::command]
fn list_files(dir_path: String) -> Result<Vec<String>, String> {
    let root = workspace_root(&dir_path)?;
    let mut files = Vec::new();
    collect_shahin_files(&root, &root, 0, &mut files)?;
    files.sort_by_key(|name| name.to_lowercase());
    Ok(files)
}

// ---------------------------------------------------------------------------
// Running a program: the prebuilt compiler, a private working directory, and a
// bounded process — never `cargo run`.
//
// The old path shelled out to `cargo run --bin shahin`, which meant three wrong
// things at once:
//   - it rebuilt the compiler and held the lock on the compiler's `target/`
//     while every other workstream was trying to build;
//   - it ran with `current_dir` = the repository root, so `output.exe` and its
//     intermediates landed there — the same scratch collision that makes an
//     unrelated test fail (and the IDE cannot tell a stale `output.exe` from a
//     fresh one);
//   - the compiler prints its own stage banners and the program's stdout to the
//     same stream, so what the user saw was one undifferentiated wall with no
//     exit code and no way out of a looping program.
//
// There is exactly ONE child process: the prebuilt compiler. The IDE cannot be
// the one that runs `output.exe`, because the CLI has no stage that builds the
// executable without also running it — `--stop-after` accepts `mir` and `ir`,
// and its own source maps `"" | "exe" | "link"` to `None`, i.e. "run
// everything". Adding a second phase on top of that would execute the user's
// program twice, so every side effect would happen twice. `--no-run` is
// registered as a compiler-side request; until it exists the program runs as
// the CLI's own child and the IDE reads its stdout out of the CLI's log.
// ---------------------------------------------------------------------------

/// One wall-clock budget for compile + program together, because they are one
/// process from the IDE's point of view: the CLI spawns `output.exe` itself and
/// waits for it, so the IDE cannot stop a looping program without stopping the
/// compiler with it. Going through the CLI also costs the IDE two things it
/// must not pretend to have: the program's stderr is swallowed by
/// `run_exe` unless the program fails, and its stdin is closed.
const DEFAULT_RUN_TIMEOUT_MS: u64 = 195_000;
const BUILD_TIMEOUT_MS: u64 = 900_000;

/// The line the CLI prints immediately before and after the program's stdout
/// (`src/main.rs`, both run paths). ASCII and stable, unlike the Arabic banners
/// around it — `src/main.rs` is mojibake in the working tree, so its Arabic
/// output is unusable as an anchor.
const PROGRAM_OUTPUT_DELIMITER: &str = "==================";

fn exe_name(base: &str) -> String {
    if cfg!(windows) {
        format!("{base}.exe")
    } else {
        base.to_string()
    }
}

fn file_mtime_ms(path: &Path) -> Option<u64> {
    fs::metadata(path)
        .ok()
        .and_then(|meta| meta.modified().ok())
        .and_then(|time| time.elapsed().ok())
        .map(|age| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|since| since.as_millis() as u64 - age.as_millis() as u64)
                .unwrap_or(0)
        })
}

/// The compiler binary the IDE will execute.
///
/// `SHAHIN_BIN` wins when set, and a bad value is an error rather than a silent
/// fallback — pointing the IDE at a non-existent compiler and then reporting
/// "the program failed" would blame the user's code for an environment problem.
/// Otherwise the newest `shahin` under `target/` is used, in every profile and
/// target-triple layout, because the IDE builds with `-target-triple` while
/// other workstreams do not.
fn compiler_binary(compiler: &Path) -> Result<PathBuf, String> {
    if let Some(configured) = std::env::var_os("SHAHIN_BIN") {
        let path = PathBuf::from(configured);
        if !path.is_file() {
            return Err(format!(
                "متغير SHAHIN_BIN يشير إلى ملف غير موجود: {}\nألغِ المتغير أو اجعله مسار مترجم صالح.",
                path.display()
            ));
        }
        return Ok(normalize_external_path(path));
    }

    let target_dir = compiler.join("target");
    let mut candidates: Vec<PathBuf> = Vec::new();
    let profiles = ["release", "debug"];

    for profile in profiles {
        candidates.push(target_dir.join(profile).join(exe_name("shahin")));
    }
    if let Ok(entries) = fs::read_dir(&target_dir) {
        for entry in entries.flatten() {
            let outer = entry.path();
            if !outer.is_dir() {
                continue;
            }
            for profile in profiles {
                candidates.push(outer.join(profile).join(exe_name("shahin")));
            }
        }
    }

    let mut newest: Option<(u64, PathBuf)> = None;
    for candidate in candidates {
        if !candidate.is_file() {
            continue;
        }
        let modified = file_mtime_ms(&candidate).unwrap_or(0);
        if newest.as_ref().map(|(best, _)| modified > *best).unwrap_or(true) {
            newest = Some((modified, normalize_external_path(candidate)));
        }
    }

    newest.map(|(_, path)| path).ok_or_else(|| {
        format!(
            "لم أجد مترجمًا مبنيًا لشاهين.\n\n\
             اضغط «بناء المترجم» في الشريط العلوي، أو ابنه من جذر المشروع:\n  \
             cargo build --release --bin shahin\n\n\
             بحثت في مجلدات target تحت: {}\n\
             فإن كان المترجم موجودًا في مكان آخر فعيّن SHAHIN_BIN إلى مساره الكامل.",
            compiler.display()
        )
    })
}

struct BoundedRun {
    exit: Option<i32>,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    timed_out: bool,
    elapsed_ms: u128,
}

/// Kill the whole tree, not only the direct child.
///
/// `Child::kill` stops `shahin.exe`, but the program it had already spawned
/// (`output.exe`) keeps running and keeps the stdout pipe open, so the reader
/// threads never finish and the IDE hangs waiting on a "cancelled" run.
fn kill_process_tree(pid: u32) {
    if cfg!(windows) {
        let _ = Command::new("taskkill")
            .args(["/F", "/T", "/PID", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
    }
}

/// Spawn with piped output and a deadline. stdout and stderr are drained on
/// their own threads so a chatty program cannot fill a pipe buffer and deadlock
/// against `try_wait`.
fn run_bounded(command: &mut Command, timeout: std::time::Duration) -> Result<BoundedRun, String> {
    use std::io::Read;
    use std::time::Instant;

    command.stdin(std::process::Stdio::null());
    command.stdout(std::process::Stdio::piped());
    command.stderr(std::process::Stdio::piped());

    let mut child = command
        .spawn()
        .map_err(|e| format!("تعذر بدء العملية {}: {e}", command.get_program().to_string_lossy()))?;
    let pid = child.id();

    let mut stdout_pipe = child
        .stdout
        .take()
        .ok_or_else(|| "تعذر أنبوب stdout للعملية".to_string())?;
    let mut stderr_pipe = child
        .stderr
        .take()
        .ok_or_else(|| "تعذر أنبوب stderr للعملية".to_string())?;

    let stdout_reader = std::thread::spawn(move || {
        let mut buffer = Vec::new();
        let _ = stdout_pipe.read_to_end(&mut buffer);
        buffer
    });
    let stderr_reader = std::thread::spawn(move || {
        let mut buffer = Vec::new();
        let _ = stderr_pipe.read_to_end(&mut buffer);
        buffer
    });

    let started = Instant::now();
    let mut timed_out = false;
    let exit = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status.code().unwrap_or(-1)),
            Ok(None) => {
                if started.elapsed() >= timeout {
                    timed_out = true;
                    kill_process_tree(pid);
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("تعذر متابعة العملية: {error}"));
            }
        }
    };

    let stdout = stdout_reader
        .join()
        .map_err(|_| "تعذر جمع مخرجات stdout")?;
    let stderr = stderr_reader
        .join()
        .map_err(|_| "تعذر جمع مخرجات stderr")?;

    Ok(BoundedRun {
        exit,
        stdout,
        stderr,
        timed_out,
        elapsed_ms: started.elapsed().as_millis(),
    })
}

/// A fresh working directory per run, inside the IDE's own scratch area.
///
/// The compiler writes `output.exe`, `output.exe.ll` and `*_runtime.obj` into
/// its current directory, so the directory is per source file (two files with
/// the same name in different projects still get their own copy) and emptied
/// before use, which makes "the exe is from the previous run" impossible.
/// Standard-library resolution is anchored to SHAHIN_STDLIB_DIR, the packaged
/// compiler directory, or Cargo's compile-time manifest root; it does not use
/// this scratch directory or the process CWD.
fn prepare_run_dir(workspace_dir: &str, relative_path: &str) -> Result<PathBuf, String> {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    let ide_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("تعذر تحديد مجلد IDE")?
        .to_path_buf();
    let scratch = ide_dir.join(".build-temp").join("runs");

    let mut hasher = DefaultHasher::new();
    workspace_dir.hash(&mut hasher);
    relative_path.hash(&mut hasher);
    let cell = scratch.join(format!("{:016x}", hasher.finish()));

    if cell.exists() {
        fs::remove_dir_all(&cell)
            .map_err(|e| format!("تعذر تفريغ مجلد التشغيل {}: {e}", cell.display()))?;
    }
    fs::create_dir_all(&cell)
        .map_err(|e| format!("تعذر إنشاء مجلد التشغيل {}: {e}", cell.display()))?;

    Ok(normalize_external_path(cell))
}

/// How the IDE reads the CLI's log.
///
/// The compiler prints its own stage banners and the program's stdout to one
/// stream, and separates the program with a line of eighteen `=` on each side
/// (`src/main.rs`, both run paths). Those delimiters are ASCII, which is why
/// the split anchors on them and not on the Arabic banner around them:
/// `src/main.rs` is mojibake in the working tree, so its Arabic words arrive
/// as garbage and cannot be trusted as a marker.
#[derive(Debug)]
enum LogSplit {
    /// Both delimiters found: the text between them is the program's own bytes.
    Complete {
        before: String,
        program: String,
        after: String,
        extra_delimiters: usize,
    },
    /// The opening delimiter was printed and the closing one never was. The CLI
    /// exits 1 inside `run_exe`'s error branch — which is between the two — so
    /// what follows the opener is the CLI's own report about the program,
    /// including its exit status, stdout and stderr.
    Started { before: String, remainder: String },
    /// No delimiter anywhere: the program never started.
    Absent { log: String },
}

fn split_program_output(stdout: &[u8]) -> LogSplit {
    // A Windows console log is CRLF; the IDE's own text is LF, so the newline
    // style is normalized once here rather than leaking `\r` into both panes.
    let text = String::from_utf8_lossy(stdout).replace("\r\n", "\n");
    let lines: Vec<&str> = text.split('\n').collect();
    let marks: Vec<usize> = (0..lines.len())
        .filter(|&i| lines[i] == PROGRAM_OUTPUT_DELIMITER)
        .collect();

    let Some(&open) = marks.first() else {
        return LogSplit::Absent { log: text };
    };
    let before = lines[..open].join("\n");

    let Some(&close) = marks.get(1) else {
        return LogSplit::Started {
            before,
            remainder: lines[open + 1..].join("\n"),
        };
    };

    LogSplit::Complete {
        before,
        program: lines[open + 1..close].join("\n"),
        after: lines[close + 1..].join("\n"),
        extra_delimiters: marks.len().saturating_sub(2),
    }
}

/// Whether a log's Arabic came out double-encoded.
///
/// Mojibake Arabic is Latin-1 supplement characters (`à`–`ÿ`), because
/// `Ø§Ø®Ø·Ø§` is what UTF-8 Arabic bytes look like when they are decoded as
/// Windows-1252 and then re-encoded. Real Arabic output uses U+0600..U+06FF and
/// never puts three of those Latin-1 characters in a row, so their presence
/// says the binary was built from mis-encoded source — the compiler's bug, not
/// the user's.
fn looks_mojibake(text: &str) -> bool {
    let longest_run = text
        .chars()
        .map(|c| matches!(c, '\u{a0}'..='\u{ff}' | '\u{152}' | '\u{153}' | '\u{2013}'..='\u{2026}'))
        .fold((0usize, 0usize), |(best, run), is_suspect| {
            if is_suspect {
                let run = run + 1;
                (best.max(run), run)
            } else {
                (best, 0)
            }
        })
        .0;
    longest_run >= 3
}

fn append_section(target: &mut String, heading: &str, body: &str) {
    if body.trim().is_empty() {
        return;
    }
    if !target.trim().is_empty() {
        target.push('\n');
    }
    target.push_str("--- ");
    target.push_str(heading);
    target.push_str(" ---\n");
    target.push_str(body.trim_end());
    target.push('\n');
}

#[derive(serde::Serialize)]
struct RunReport {
    ok: bool,
    stage: String,
    exit_code: Option<i32>,
    timed_out: bool,
    elapsed_ms: u128,
    compiler_output: String,
    program_stdout: String,
    program_started: bool,
    warning: Option<String>,
    work_dir: String,
    binary: String,
    arena: bool,
    /// What the log said about the program, read out of the log.
    diagnostics: Diagnostics,
}

/// Compile and run a file through the prebuilt compiler in one bounded process.
///
/// The single invocation is forced, not chosen for convenience: the CLI has no
/// stage that produces `output.exe` without running it, so a "compile here, run
/// there" design would execute the program twice and duplicate every side
/// effect. The IDE therefore reads the program's stdout out of the CLI's log and
/// says plainly which parts of that log it could not separate.
#[tauri::command]
fn run_shahin_code(
    workspace_dir: String,
    file_path: String,
    arena: Option<bool>,
    timeout_ms: Option<u64>,
) -> Result<RunReport, String> {
    // Arena remains opt-in until its semantic surface is equivalent to Legacy.
    let use_arena = arena.unwrap_or(false);
    let source_file = normalize_external_path(resolve_workspace_file(
        &workspace_dir,
        &file_path,
        false,
    )?);
    let compiler = compiler_dir()?;
    let binary = compiler_binary(&compiler)?;
    let work_dir = prepare_run_dir(&workspace_dir, &file_path)?;
    trace_ide_run(&format!(
        "run: binary={} source={} work={} arena={}",
        binary.display(),
        source_file.display(),
        work_dir.display(),
        use_arena
    ));

    let mut command = Command::new(&binary);
    command.arg(&source_file);
    if use_arena {
        command.arg("--arena");
    }
    command.current_dir(&work_dir);
    configure_compiler_command(&mut command, &compiler)?;

    let budget_ms = timeout_ms.unwrap_or(DEFAULT_RUN_TIMEOUT_MS);
    let executed =
        run_bounded(&mut command, std::time::Duration::from_millis(budget_ms))?;

    let stderr_text = String::from_utf8_lossy(&executed.stderr).into_owned();
    // Every arm of the match below decides the stage, so the IDE never reports
    // a run whose outcome it could not place.
    let mut stage: String;
    let mut program_stdout = String::new();
    let mut program_started = false;
    let mut warning: Option<String> = None;
    let mut compiler_output = String::new();

    match split_program_output(&executed.stdout) {
        LogSplit::Complete {
            before,
            program,
            after,
            extra_delimiters,
        } => {
            stage = "program".to_string();
            program_stdout = program;
            program_started = true;
            append_section(&mut compiler_output, "سجل المترجم", &before);
            append_section(&mut compiler_output, "سجل المترجم بعد مخرجات البرنامج", &after);
            append_section(&mut compiler_output, "stderr للمترجم", &stderr_text);
            if extra_delimiters > 0 {
                warning = Some(format!(
                    "احتوى السجل على {} سطر فاصل زائد عن زوج مخرجات البرنامج، لذلك لم يستطع \
                     المحرر أن يجزم بأي فاصل ملك المترجم وأيها طبعه برنامجك. راجع القسمين معًا \
                     قبل أن تحكم على المخرجات.",
                    extra_delimiters
                ));
            }
        }
        LogSplit::Started { before, remainder } => {
            stage = "program-failed".to_string();
            program_started = true;
            append_section(&mut compiler_output, "سجل المترجم", &before);
            append_section(&mut compiler_output, "تقرير المترجم عن فشل التشغيل", &remainder);
            append_section(&mut compiler_output, "stderr للمترجم", &stderr_text);
            warning = Some(
                "بدأ البرنامج ولم يكتمل. المترجم هو الذي أبلغ عن ذلك بكلماته في القسم الثاني، \
                 وفيه حالة الخروج ومخرجات البرنامج وstderr الخاصة به؛ المحرر لا يستطيع أن \
                 يستخرجهما في حقل منفصل لأن المترجم لا يرسلهما إليه."
                    .to_string(),
            );
        }
        LogSplit::Absent { log } => {
            append_section(&mut compiler_output, "سجل المترجم", &log);
            append_section(&mut compiler_output, "stderr للمترجم", &stderr_text);
            if executed.exit == Some(0) && !executed.timed_out {
                stage = "unreported".to_string();
                warning = Some(
                    "أنهى المترجم عمله بلا خطأ لكنه لم يطبع قسم مخرجات البرنامج الذي ينتظره \
                     المحرر (سطر من ثمانية عشر علامة =). إما أن مسار التشغيل في الواجهة \
                     الطرفية تغيّر، أو أن الملف لا يحتوي برنامجًا يُشغَّل. لا يقرّر المحرر أن \
                     المخرجات فارغة."
                        .to_string(),
                );
            } else {
                stage = "compile".to_string();
            }
        }
    }

    if compiler_output.trim().is_empty() {
        compiler_output.push_str("(لا مخرجات من المترجم)");
    }

    if executed.timed_out {
        stage = "timeout".to_string();
        warning = Some(format!(
            "انتهت المهلة ({budget_ms} مللي ثانية للعملية كلها: الترجمة ثم البرنامج) وأُوقفت \
             شجرة العمليات. لا يعرف المحرر هل كانت الترجمة بطيئة أم البرنامج في حلقة لا \
             تنتهي، لأن المترجم يشغّل البرنامج داخل نفس العملية. مرّر timeout_ms أكبر لإعادة \
             المحاولة بميزانية أطول."
        ));
    }

    let ok = executed.exit == Some(0) && !executed.timed_out && stage == "program";

    // Some of this compiler's own banners are double-encoded. Naming that keeps
    // the user from reading garbled Latin letters as an error in their program,
    // and keeps the IDE from guessing what the garbled line meant to say.
    if !ok && warning.is_none() && looks_mojibake(&compiler_output) {
        warning = Some(
            "بعض العناوين التي يطبعها هذا المترجم عن نفسه مشوَّهة الترميز: بايتات UTF-8 في \
             كلماتها العربية فُسِّرت كما لو كانت Windows-1252 ثم أُعيد ترميزها، فخرجت حروفًا \
             لاتينية مشوَّهة. هذا عيب في بناء المترجم لا في برنامجك. المقاطع التي ظهرت عربية \
             سليمة — كتقارير الأخطاء — مقروءة كما هي، والرسائل الإنجليزية وأكواد الخطأ والفواصل \
             التي بحروف ASCII موثوقة؛ وأما السطور المشوَّهة فلا يخمّن المحرر ماذا كانت تريد أن \
             تقول."
                .to_string(),
        );
    }

    // Read the diagnostics out of the log the user is about to be shown, so
    // the list and the text can never disagree about what the compiler said.
    let diagnostics = extract_problems(&compiler_output);

    Ok(RunReport {
        ok,
        stage,
        exit_code: executed.exit,
        timed_out: executed.timed_out,
        elapsed_ms: executed.elapsed_ms,
        compiler_output,
        program_stdout,
        program_started,
        warning,
        work_dir: work_dir.to_string_lossy().into_owned(),
        binary: binary.to_string_lossy().into_owned(),
        arena: use_arena,
        diagnostics,
    })
}

fn join_streams(stdout: &[u8], stderr: &[u8]) -> String {
    let mut text = String::new();
    let out = String::from_utf8_lossy(stdout);
    let err = String::from_utf8_lossy(stderr);
    if !out.trim().is_empty() {
        text.push_str("--- stdout ---\n");
        text.push_str(&out);
    }
    if !err.trim().is_empty() {
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str("--- stderr ---\n");
        text.push_str(&err);
    }
    if text.is_empty() {
        text.push_str("(لا مخرجات من المترجم)");
    }
    text
}

#[derive(serde::Serialize)]
struct CompilerStatus {
    compiler_dir: String,
    binary: Option<String>,
    modified_unix_ms: Option<u64>,
    error: Option<String>,
}

#[tauri::command]
fn compiler_status() -> Result<CompilerStatus, String> {
    let compiler = compiler_dir()?;
    match compiler_binary(&compiler) {
        Ok(binary) => Ok(CompilerStatus {
            compiler_dir: compiler.to_string_lossy().into_owned(),
            modified_unix_ms: file_mtime_ms(&binary),
            binary: Some(binary.to_string_lossy().into_owned()),
            error: None,
        }),
        Err(error) => Ok(CompilerStatus {
            compiler_dir: compiler.to_string_lossy().into_owned(),
            modified_unix_ms: None,
            binary: None,
            error: Some(error),
        }),
    }
}

#[derive(serde::Serialize)]
struct BuildReport {
    ok: bool,
    exit_code: Option<i32>,
    timed_out: bool,
    elapsed_ms: u128,
    binary: Option<String>,
    log: String,
}

/// Rebuild the compiler. This is the only place the IDE runs `cargo`, and it
/// only runs when the user asks for it: it holds the lock on the compiler's
/// `target/` for the duration of the build.
#[tauri::command]
fn build_compiler(release: Option<bool>) -> Result<BuildReport, String> {
    let compiler = compiler_dir()?;
    let is_release = release.unwrap_or(true);
    let mut command = Command::new("cargo");
    command
        .arg("build")
        .arg("--bin")
        .arg("shahin");
    if is_release {
        command.arg("--release");
    }
    command.current_dir(&compiler);
    configure_compiler_command(&mut command, &compiler)?;
    trace_ide_run(&format!("build: cargo build release={is_release}"));

    let built = run_bounded(&mut command, std::time::Duration::from_millis(BUILD_TIMEOUT_MS))?;
    let log = join_streams(&built.stdout, &built.stderr);
    let binary = if built.exit == Some(0) {
        compiler_binary(&compiler).ok().map(|p| p.to_string_lossy().into_owned())
    } else {
        None
    };

    Ok(BuildReport {
        ok: !built.timed_out && built.exit == Some(0),
        exit_code: built.exit,
        timed_out: built.timed_out,
        elapsed_ms: built.elapsed_ms,
        binary,
        log,
    })
}

/// What the compiler said about the user's program, extracted from its log.
///
/// There is no analysis call to make: the CLI has no `--check`, no `--json` and
/// no stage that stops before running (measured against `src/main.rs`'s argument
/// loop), and the crate cannot be linked into the IDE without inheriting the
/// compiler's stub-CRT link flags. So the log is the only surface, and these
/// rules describe the shapes that log actually contains — captured in
/// `tests/fixtures/legacy_e20001.log` and `tests/fixtures/arena_error_block.log`.
///
/// The rule that shapes everything else: **a position is never invented.**
/// This compiler prints `--> file:1:1` for every error it reports, whatever line
/// the error is on (two errors on lines 2 and 3 both came back as `1:1`, which
/// is registered as DEBT-E2E-06). Showing "line 1" for an error on line 2 would
/// be the IDE making a claim about the user's code that the compiler never
/// earned, so such coordinates are marked as the fallback they are and the
/// editor must not draw a mark from them. The arena path prints no coordinate at
/// all, and no code either (DEBT-E2E-05); its messages are still worth showing,
/// with the absence stated rather than papered over.
#[derive(serde::Serialize, Clone, Debug, PartialEq, Eq)]
struct Problem {
    /// The compiler's own classifier, e.g. `E20001`. `None` whenever the log
    /// gave none — that is the arena path, not a parsing miss.
    code: Option<String>,
    /// The compiler's words, byte for byte, Arabic included. The IDE does not
    /// translate them and does not repair mojibake it cannot repair.
    message: String,
    /// `error` or `warning`. Arena bullets have no severity in the log; they
    /// appear under a banner that fails the run, so they are `error`.
    severity: &'static str,
    /// The reported coordinate, kept as separate fields so the UI can say
    /// "no position" without guessing from a placeholder.
    line: Option<usize>,
    column: Option<usize>,
    /// True when the only coordinate was the compiler's `1:1` fallback.
    position_is_fallback: bool,
    /// Which log shape this came from: `report-line`, `arena-block` or `gate`.
    origin: &'static str,
    /// How many times the same words appeared; the log repeats itself and a
    /// panel that listed each repeat separately would bury the first one.
    occurrences: usize,
}

/// The extraction result, including what the extraction could not do.
#[derive(serde::Serialize, Clone, Debug)]
struct Diagnostics {
    problems: Vec<Problem>,
    /// Whether the log contained a diagnostic block this code understands.
    /// When the run failed and this is `false`, the honest statement is "no
    /// diagnostics could be read from the log" — not "the program is clean".
    recognised: bool,
    /// Lines about the compiler's own library-authority work
    /// (`[UNSUPPORTED: …]`, `[UNCLASSIFIED: …]`, `[GATE-DIAG] …`). They are
    /// counted and left out of the list on purpose: several hundred of them
    /// would hide the one line that describes the user's mistake, and they
    /// describe the compiler's build, not the program.
    internal_noise: usize,
}

fn parse_coordinate(line: &str) -> Option<(usize, usize)> {
    let rest = line.trim().strip_prefix("-->")?
        .split_whitespace()
        .last()?;
    let parts: Vec<&str> = rest.rsplitn(3, ':').collect();
    if parts.len() != 3 {
        return None;
    }
    let column = parts[0].parse::<usize>().ok()?;
    let line_number = parts[1].parse::<usize>().ok()?;
    if line_number == 0 || column == 0 {
        return None;
    }
    Some((line_number, column))
}

/// Split `[errorE20001] text` into its severity, code and message.
///
/// The code is whatever follows the severity word inside the brackets, which is
/// how this compiler writes them (`[errorE20001]`, no separator). An empty
/// remainder is `None` rather than a fabricated code.
fn parse_bracket_diagnostic(token: &str) -> Option<(&'static str, Option<String>, String)> {
    // The severity word is a prefix of the bracketed token, and checking it
    // first is what keeps a stray `]` out of the slice below: the compiler
    // echoes JSON in its own log, and a line that is only `]` has its first `]`
    // at index 0, which made `&token[1..0]` panic on a real fixture.
    let (severity, prefix) = if token.starts_with("[error") {
        ("error", "error")
    } else if token.starts_with("[warn") {
        ("warning", "warn")
    } else {
        return None;
    };
    let inner_end = token.find(']')?;
    let inner = &token[1..inner_end];
    let code = inner[prefix.len()..].trim();
    let message = token[inner_end + 1..].trim().to_string();
    Some((severity, if code.is_empty() { None } else { Some(code.to_string()) }, message))
}

/// Pull the `key=value` fields out of a gate line like
/// `[GATE-OBL] code=OGA-UAM name=use-after-move status=Failed reason=…`.
fn gate_fields(body: &str) -> Vec<(String, String)> {
    body.split_whitespace()
        .filter_map(|piece| {
            let (key, value) = piece.split_once('=')?;
            if key.is_empty() || value.is_empty() {
                return None;
            }
            Some((key.to_string(), value.to_string()))
        })
        .collect()
}

/// Extract the user's problems from the compiler's log.
///
/// Deliberately line-based and deliberately conservative: anything this does
/// not recognise leaves `recognised` false, so an empty list never reads as
/// "no problems" unless the log really did report none.
fn extract_problems(log: &str) -> Diagnostics {
    let lines: Vec<&str> = log.split('\n').collect();
    let mut problems: Vec<Problem> = Vec::new();
    let mut recognised = false;
    let mut internal_noise = 0usize;

    let mut i = 0usize;
    while i < lines.len() {
        let trimmed = lines[i].trim_start();

        if trimmed.starts_with("[UNSUPPORTED")
            || trimmed.starts_with("[UNCLASSIFIED")
            || trimmed.starts_with("[GATE-DIAG]")
        {
            internal_noise += 1;
            i += 1;
            continue;
        }

        // Legacy report line: `[errorE20001] …` / `[warnE…] …`, followed on the
        // next line by `--> file:line:col` in every log captured so far.
        if let Some((severity, code, message)) = parse_bracket_diagnostic(trimmed) {
            if message.is_empty() {
                i += 1;
                continue;
            }
            recognised = true;
            let mut coordinate = None;
            let mut j = i + 1;
            while j < lines.len() && j <= i + 3 {
                let next = lines[j].trim_start();
                if next.starts_with("-->") {
                    coordinate = parse_coordinate(next);
                    break;
                }
                if next.starts_with('[') || next.starts_with("══") {
                    break;
                }
                j += 1;
            }
            let (line_number, column) = match coordinate {
                Some(pair) => (Some(pair.0), Some(pair.1)),
                None => (None, None),
            };
            problems.push(Problem {
                code,
                message,
                severity,
                line: line_number,
                column,
                position_is_fallback: line_number == Some(1) && column == Some(1),
                origin: "report-line",
                occurrences: 1,
            });
            i += 1;
            continue;
        }

        // Ownership gate rejection: `[GATE-OBL] code=… name=… status=Failed …`.
        if let Some(body) = trimmed.strip_prefix("[GATE-OBL]") {
            let fields = gate_fields(body);
            let failed = fields
                .iter()
                .find(|(key, _)| key == "status")
                .map(|(_, value)| value == "Failed")
                .unwrap_or(true);
            if !failed {
                internal_noise += 1;
                i += 1;
                continue;
            }
            recognised = true;
            let code = fields
                .iter()
                .find(|(key, _)| key == "code")
                .map(|(_, value)| value.clone());
            problems.push(Problem {
                code,
                message: body.trim().to_string(),
                severity: "error",
                line: None,
                column: None,
                position_is_fallback: false,
                origin: "gate",
                occurrences: 1,
            });
            i += 1;
            continue;
        }

        // Arena error block: the ASCII tail of the banner survives whatever
        // happened to its Arabic, so the anchor is `(Arena` plus a colon and not
        // the words around it. Its bullets run until the first non-bullet line.
        if trimmed.contains("(Arena") && trimmed.trim_end().ends_with(':') {
            recognised = true;
            let mut j = i + 1;
            while j < lines.len() {
                let bullet = lines[j].trim_start();
                let Some(text) = bullet.strip_prefix("- ") else { break };
                let text = text.trim();
                if text.is_empty() || looks_mojibake(text) {
                    // A garbled bullet is the compiler's own template, not a
                    // statement about this program.
                    internal_noise += 1;
                } else {
                    problems.push(Problem {
                        code: None,
                        message: text.to_string(),
                        severity: "error",
                        line: None,
                        column: None,
                        position_is_fallback: false,
                        origin: "arena-block",
                        occurrences: 1,
                    });
                }
                j += 1;
            }
            i = j;
            continue;
        }

        i += 1;
    }

    // Collapse repeats without losing the count.
    let mut merged: Vec<Problem> = Vec::with_capacity(problems.len());
    for problem in problems {
        if let Some(existing) = merged.iter_mut().find(|existing| {
            existing.code == problem.code
                && existing.message == problem.message
                && existing.severity == problem.severity
                && existing.origin == problem.origin
        }) {
            existing.occurrences += 1;
        } else {
            merged.push(problem);
        }
    }

    Diagnostics {
        problems: merged,
        recognised,
        internal_noise,
    }
}

#[cfg(test)]
mod run_tests {
    use super::{looks_mojibake, split_program_output, LogSplit, PROGRAM_OUTPUT_DELIMITER};

    fn bytes(text: &str) -> Vec<u8> {
        text.as_bytes().to_vec()
    }

    #[test]
    fn program_section_is_the_bytes_between_the_pair() {
        // The CLI prints the program's stdout with `println!`, so a program
        // whose last line ends in a newline logs one blank line more. The IDE
        // leaves that line in: stripping it would mean guessing how many
        // trailing newlines the program itself wrote.
        let log = format!(
            "stage banners\n{}\nfirst line\nsecond line\n\n{}\ntail banner\n",
            PROGRAM_OUTPUT_DELIMITER, PROGRAM_OUTPUT_DELIMITER
        );
        match split_program_output(&bytes(&log)) {
            LogSplit::Complete {
                before,
                program,
                after,
                extra_delimiters,
            } => {
                assert_eq!(before, "stage banners");
                assert_eq!(program, "first line\nsecond line\n");
                assert!(after.starts_with("tail banner"));
                assert_eq!(extra_delimiters, 0);
            }
            other => panic!("expected a complete split, got {other:?}"),
        }
    }

    /// Real CLI logs, captured from `shahin` runs and kept in
    /// `tests/fixtures/` (a window around the program section, byte for byte).
    /// These are the evidence that the delimiter rule describes the compiler's
    /// actual output rather than the output the IDE would like it to have.
    ///
    /// The assertions are deliberately ASCII-only, and that is the finding
    /// itself: the Arabic these logs carry is mojibake (`ð\x9f\x93º` stored as
    /// `Ã°Åâ€¦`), while their ASCII — the delimiters, and the English error
    /// text `run_exe` formats — is intact. An IDE that anchored on the Arabic
    /// banners would be anchoring on garbage.
    const REAL_PROGRAM_LOG: &str = include_str!("../tests/fixtures/real_program_empty.log");
    const REAL_FAILED_PROGRAM_LOG: &str = include_str!("../tests/fixtures/real_program_failed.log");
    const REAL_HELLO_LOG: &str = include_str!("../tests/fixtures/real_program_hello.log");

    /// Captured live from `shahin <file>` run inside the IDE's own scratch
    /// directory with the standard library staged beside it. This is the case
    /// the split exists for: the program's Arabic arrives byte for byte while
    /// the compiler's own banners in the same log are double-encoded.
    #[test]
    fn a_live_log_carries_the_programs_arabic_untouched() {
        match split_program_output(REAL_HELLO_LOG.as_bytes()) {
            LogSplit::Complete { program, .. } => {
                assert_eq!(program, "مرحباً بك في بيئة تطوير شاهين!
");
                assert!(
                    looks_mojibake(REAL_HELLO_LOG),
                    "the banners in this log are mojibake; only the program section is clean"
                );
            }
            other => panic!("expected a complete split, got {other:?}"),
        }
    }

    #[test]
    fn a_real_success_log_splits_into_compiler_and_program() {
        match split_program_output(REAL_PROGRAM_LOG.as_bytes()) {
            LogSplit::Complete {
                before,
                program,
                after,
                extra_delimiters,
            } => {
                assert_eq!(extra_delimiters, 0);
                // This run printed nothing, and the IDE reports that as an
                // empty program section, never as "no output produced".
                assert_eq!(program.trim(), "");
                assert!(!before.is_empty(), "the compiler said something before running");
                assert!(
                    after.contains("========================================"),
                    "the closing banner is compiler output, not program output"
                );
            }
            other => panic!("expected a complete split, got {other:?}"),
        }
    }

    #[test]
    fn a_real_failure_log_keeps_the_compilers_report_visible() {
        // The program ran and died (array index out of bounds). The CLI exits
        // inside `run_exe`'s error branch, before the closing delimiter, so its
        // report — status, stdout, stderr — is the unterminated remainder.
        match split_program_output(REAL_FAILED_PROGRAM_LOG.as_bytes()) {
            LogSplit::Started { before, remainder } => {
                assert!(!before.is_empty());
                assert!(
                    remainder.contains("Executable failed with status"),
                    "the CLI's own report belongs to the compiler section"
                );
                assert!(remainder.contains("stderr"), "the CLI carries stderr");
                assert!(remainder.contains("index out of bounds"));
            }
            other => panic!("expected a started split, got {other:?}"),
        }
    }

    #[test]
    fn mojibake_arabic_is_named_and_real_arabic_is_not() {
        assert!(looks_mojibake(REAL_PROGRAM_LOG), "this captured log came from a mis-encoded build");
        assert!(!looks_mojibake("error: expected an arrow at line 3"));
        assert!(!looks_mojibake("اكتمل التحليل بنجاح"));
    }

    #[test]
    fn crlf_console_logs_do_not_leak_carriage_returns() {
        // What the console actually sends: CRLF everywhere, and the CLI's extra
        // newline before the closing delimiter.
        let log = "banners\r\n==================\r\nhello\r\n\r\n==================\r\ntail\r\n";
        match split_program_output(log.as_bytes()) {
            LogSplit::Complete {
                program,
                after,
                extra_delimiters,
                ..
            } => {
                assert!(!program.contains('\r'), "the program section is LF-only");
                assert_eq!(program, "hello\n");
                assert!(after.starts_with("tail"));
                assert_eq!(extra_delimiters, 0);
            }
            other => panic!("expected a complete split, got {other:?}"),
        }
    }

    #[test]
    fn a_longer_rule_is_not_a_delimiter() {
        // The CLI also prints a 40-character banner. Matching a prefix would
        // split the log on the wrong line and label compiler output as program
        // output.
        let log = "========================================\nnothing here\n";
        match split_program_output(&bytes(log)) {
            LogSplit::Absent { .. } => {}
            other => panic!("the 40-character banner must not split, got {other:?}"),
        }
    }

    #[test]
    fn an_unterminated_section_is_reported_as_a_failed_program() {
        // run_exe's error branch exits before the closing delimiter.
        let log = format!("banners\n{}\n", PROGRAM_OUTPUT_DELIMITER);
        match split_program_output(&bytes(&log)) {
            LogSplit::Started { before, remainder } => {
                assert_eq!(before, "banners");
                assert!(remainder.is_empty());
            }
            other => panic!("expected a started split, got {other:?}"),
        }
    }

    #[test]
    fn extra_delimiters_are_counted_instead_of_silently_truncating() {
        let d = PROGRAM_OUTPUT_DELIMITER;
        let log = format!("a\n{d}\nx\n{d}\ny\n{d}\nb\n");
        match split_program_output(&bytes(&log)) {
            LogSplit::Complete {
                program,
                extra_delimiters,
                ..
            } => {
                assert_eq!(program, "x");
                assert_eq!(extra_delimiters, 1);
            }
            other => panic!("expected a complete split, got {other:?}"),
        }
    }
}

// ── P4/S3: LSP sidecar transport (IDE plan M2) ───────────────────────────
//
// Thin async wrappers over `lsp_client::LspManager`. All blocking LSP
// waits run inside `spawn_blocking`; the manager itself is shared via
// Tauri state and emits `lsp://diagnostics`, `lsp://status`, `lsp://log`
// and `lsp://notification` events (prereg §1.3).

fn lsp_blocking<T, F>(manager: Arc<LspManager>, f: F) -> impl std::future::Future<Output = Result<T, String>>
where
    F: FnOnce(&LspManager) -> Result<T, String> + Send + 'static,
    T: Send + 'static,
{
    async move {
        tauri::async_runtime::spawn_blocking(move || f(&manager))
            .await
            .map_err(|e| format!("lsp task join failed: {e}"))?
    }
}

#[tauri::command]
async fn lsp_start(
    state: tauri::State<'_, Arc<LspManager>>,
    app: tauri::AppHandle,
    workspace_dir: String,
) -> Result<Value, String> {
    let manager = state.inner().clone();
    let explicit = std::env::var_os("SHAHIN_LSP_BIN");
    let compiler = compiler_dir()?;
    // P4/S8 (M6): bundled sidecar candidates — Tauri places externalBin
    // sidecars next to the executable; the resource dir is the fallback
    // layout. First existing candidate wins inside resolve_sidecar.
    let exe_name = format!("shahin-lsp{}", std::env::consts::EXE_SUFFIX);
    let mut bundled_candidates: Vec<PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            bundled_candidates.push(dir.join(&exe_name));
        }
    }
    if let Ok(res) = app.path().resource_dir() {
        bundled_candidates.push(res.join(&exe_name));
        bundled_candidates.push(res.join("resources").join(&exe_name));
    }
    let bundled = bundled_candidates.iter().find(|p| p.is_file()).cloned();
    lsp_blocking(manager, move |m| {
        m.start(&workspace_dir, explicit.as_deref(), &compiler, bundled.as_deref())
    })
    .await
}

#[tauri::command]
async fn lsp_stop(state: tauri::State<'_, Arc<LspManager>>) -> Result<(), String> {
    let manager = state.inner().clone();
    lsp_blocking(manager, |m| m.stop()).await
}

/// P4/S7 (M5): kill the sidecar mid-session to exercise degraded →
/// auto-restart → diagnostics-resume recovery. The exit sink reports
/// `degraded`; the frontend session performs the bounded auto-restart.
#[tauri::command]
async fn lsp_kill(state: tauri::State<'_, Arc<LspManager>>) -> Result<(), String> {
    let manager = state.inner().clone();
    lsp_blocking(manager, |m| {
        m.kill_sidecar();
        Ok(())
    })
    .await
}

#[tauri::command]
async fn lsp_status(state: tauri::State<'_, Arc<LspManager>>) -> Result<Value, String> {
    let manager = state.inner().clone();
    lsp_blocking(manager, |m| Ok(m.status())).await
}

#[tauri::command]
async fn lsp_did_open(
    state: tauri::State<'_, Arc<LspManager>>,
    uri: String,
    text: String,
) -> Result<(), String> {
    let manager = state.inner().clone();
    lsp_blocking(manager, move |m| m.did_open(&uri, &text)).await
}

#[tauri::command]
async fn lsp_did_change(
    state: tauri::State<'_, Arc<LspManager>>,
    uri: String,
    text: String,
) -> Result<(), String> {
    let manager = state.inner().clone();
    lsp_blocking(manager, move |m| m.did_change(&uri, &text)).await
}

#[tauri::command]
async fn lsp_did_close(
    state: tauri::State<'_, Arc<LspManager>>,
    uri: String,
) -> Result<(), String> {
    let manager = state.inner().clone();
    lsp_blocking(manager, move |m| m.did_close(&uri)).await
}

#[tauri::command]
async fn lsp_completion(
    state: tauri::State<'_, Arc<LspManager>>,
    uri: String,
    position: Value,
) -> Result<Value, String> {
    let manager = state.inner().clone();
    lsp_blocking(manager, move |m| m.completion(&uri, position)).await
}

#[tauri::command]
async fn lsp_hover(
    state: tauri::State<'_, Arc<LspManager>>,
    uri: String,
    position: Value,
) -> Result<Value, String> {
    let manager = state.inner().clone();
    lsp_blocking(manager, move |m| m.hover(&uri, position)).await
}

#[tauri::command]
async fn lsp_definition(
    state: tauri::State<'_, Arc<LspManager>>,
    uri: String,
    position: Value,
) -> Result<Value, String> {
    let manager = state.inner().clone();
    lsp_blocking(manager, move |m| m.definition(&uri, position)).await
}

#[tauri::command]
async fn lsp_references(
    state: tauri::State<'_, Arc<LspManager>>,
    uri: String,
    position: Value,
) -> Result<Value, String> {
    let manager = state.inner().clone();
    lsp_blocking(manager, move |m| m.references(&uri, position)).await
}

#[tauri::command]
async fn lsp_prepare_rename(
    state: tauri::State<'_, Arc<LspManager>>,
    uri: String,
    position: Value,
) -> Result<Value, String> {
    let manager = state.inner().clone();
    lsp_blocking(manager, move |m| m.prepare_rename(&uri, position)).await
}

#[tauri::command]
async fn lsp_rename(
    state: tauri::State<'_, Arc<LspManager>>,
    uri: String,
    position: Value,
    new_name: String,
) -> Result<Value, String> {
    let manager = state.inner().clone();
    lsp_blocking(manager, move |m| m.rename(&uri, position, &new_name)).await
}

#[tauri::command]
async fn lsp_symbols(
    state: tauri::State<'_, Arc<LspManager>>,
    uri: String,
) -> Result<Value, String> {
    let manager = state.inner().clone();
    lsp_blocking(manager, move |m| m.symbols(&uri)).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::<tauri::Wry>::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            get_default_workspace,
            read_file,
            save_file,
            list_files,
            run_shahin_code,
            compiler_status,
            build_compiler,
            lsp_start,
            lsp_stop,
            lsp_kill,
            lsp_status,
            lsp_did_open,
            lsp_did_change,
            lsp_did_close,
            lsp_completion,
            lsp_hover,
            lsp_definition,
            lsp_references,
            lsp_prepare_rename,
            lsp_rename,
            lsp_symbols
        ])
        .setup(|app| {
            // P4/S3: managed LSP session; events ride the Tauri event bus.
            let handle = app.handle().clone();
            let sink: lsp_client::NotifySink = Arc::new(move |event, payload| {
                let _ = handle.emit(event, payload);
            });
            app.manage(Arc::new(LspManager::new(sink)));
            // Keep a startup trace outside the repository so a native-window
            // failure can be diagnosed even when no console is attached.
            let trace_path = std::env::temp_dir().join("shahin-ide-startup.log");
            let mut trace = String::from("setup: entered\n");

            let window = if let Some(window) = app.get_webview_window("main") {
                trace.push_str("window: found from tauri.conf.json\n");
                window
            } else {
                trace.push_str("window: config window missing; creating fallback\n");
                let window = tauri::WebviewWindowBuilder::new(
                    app,
                    "main",
                    tauri::WebviewUrl::App("index.html".into()),
                )
                .title("Shahin IDE")
                .inner_size(1180.0, 760.0)
                .min_inner_size(900.0, 600.0)
                .center()
                .visible(true)
                .build()?;
                trace.push_str("window: fallback created\n");
                window
            };

            window.show()?;
            trace.push_str("window: show requested\n");
            window.set_focus()?;
            trace.push_str("window: focus requested\n");
            let _ = fs::write(&trace_path, trace);
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}


#[cfg(test)]
mod problem_tests {
    //! The problems panel reads the compiler's log, so these tests are the
    //! contract for what it may and may not claim. The two fixtures are real
    //! bytes from `target/debug/shahin.exe` on the same program; the synthetic
    //! logs are shapes the compiler is known to print that the fixtures do not
    //! happen to cover.

    use super::extract_problems;

    const LEGACY_E20001: &str = include_str!("../tests/fixtures/legacy_e20001.log");
    const ARENA_BLOCK: &str = include_str!("../tests/fixtures/arena_error_block.log");
    const HELLO_OK: &str = include_str!("../tests/fixtures/real_program_hello.log");

    #[test]
    fn a_legacy_report_line_keeps_its_code_and_its_words() {
        let report = extract_problems(LEGACY_E20001);
        assert!(report.recognised, "a `[errorE20001]` line is a diagnostic block");
        assert_eq!(
            report.problems.len(),
            1,
            "one report line is one problem, got {:?}",
            report.problems.iter().map(|p| &p.message).collect::<Vec<_>>()
        );
        let problem = &report.problems[0];
        assert_eq!(problem.code.as_deref(), Some("E20001"));
        assert_eq!(problem.severity, "error");
        assert_eq!(problem.origin, "report-line");
        // Byte for byte, in Arabic, without the bracket token the UI renders separately.
        assert_eq!(problem.message, "المتغير 'كلب' غير معرّف");
        assert_eq!(problem.occurrences, 1);
    }

    #[test]
    fn the_one_to_one_coordinate_is_kept_but_never_trusted() {
        // DEBT-E2E-06: this compiler prints `--> file:1:1` for an error that is
        // on line 2. Keeping the number is honest; using it as a location is not.
        let report = extract_problems(LEGACY_E20001);
        let problem = &report.problems[0];
        assert_eq!(problem.line, Some(1));
        assert_eq!(problem.column, Some(1));
        assert!(
            problem.position_is_fallback,
            "1:1 on an error the compiler placed on line 2 must not be drawn as a location"
        );
    }

    #[test]
    fn a_coordinate_that_is_not_the_fallback_is_trusted() {
        // The same code path with a real position: nothing here is hardcoded to
        // distrust, so a compiler build that reports spans correctly is decorated
        // correctly without an IDE change.
        let log = "[errorE20001] شيء\n   --> p.sha:7:4\n";
        let problem = &extract_problems(log).problems[0];
        assert_eq!(problem.line, Some(7));
        assert_eq!(problem.column, Some(4));
        assert!(!problem.position_is_fallback);
    }

    #[test]
    fn the_arena_block_gives_words_without_a_code_or_a_place() {
        // DEBT-E2E-05, from the IDE's default path.
        let report = extract_problems(ARENA_BLOCK);
        assert!(report.recognised, "the `(Arena):` banner is a diagnostic block");
        assert_eq!(report.problems.len(), 1, "{:?}", report.problems);
        let problem = &report.problems[0];
        assert_eq!(problem.code, None, "the arena path prints no error code at all");
        assert_eq!(problem.line, None);
        assert_eq!(problem.column, None);
        assert!(!problem.position_is_fallback);
        assert_eq!(problem.origin, "arena-block");
        assert_eq!(problem.message, "متغير غير معرّف: كلب");
    }

    #[test]
    fn a_garbled_bullet_is_not_offered_as_a_statement_about_the_program() {
        // The KPI block right above the arena report uses the same `- ` shape in
        // double-encoded Arabic. It is the compiler's own text, so it is counted.
        let log = "❌ أخطاء التحليل الدلالي (Arena):\n\
                   - متغير غير معرّف: كلب\n\
                   - Ø¹Ø¯Ø¯ Ø§Ù„Ø¬Ù…Ù„: 1\n";
        let report = extract_problems(log);
        assert_eq!(report.problems.len(), 1);
        assert_eq!(report.problems[0].message, "متغير غير معرّف: كلب");
        assert_eq!(report.internal_noise, 1);
    }

    #[test]
    fn library_authority_noise_is_counted_instead_of_listing_hundreds_of_lines() {
        let log = "[UNSUPPORTED: new engine does not extract this fact] fn:اطبع\n\
                   [UNSUPPORTED: new engine does not extract this fact] trait:حذف:نص\n\
                   [UNCLASSIFIED: engines disagree on this fact — requires classification] fn:الرئيسي\n\
                   [errorE20001] المتغير 'كلب' غير معرّف\n   --> p.sha:1:1\n";
        let report = extract_problems(log);
        assert_eq!(report.problems.len(), 1);
        assert_eq!(report.internal_noise, 3);
    }

    #[test]
    fn repeated_identical_words_collapse_into_one_problem_with_a_count() {
        let log = "❌ أخطاء التحليل الدلالي (Arena):\n\
                   - متغير غير معرّف: كلب\n\
                   - متغير غير معرّف: كلب\n";
        let report = extract_problems(log);
        assert_eq!(report.problems.len(), 1);
        assert_eq!(report.problems[0].occurrences, 2);
    }

    #[test]
    fn a_gate_rejection_is_a_problem_carrying_the_gates_own_code() {
        // The ownership gate's line, as recorded in the sweep register.
        let log = "[GATE-OBL] code=OGA-UAM name=use-after-move status=Failed \
                   reason=authority-grade UAM: 2 emitted Move end-point(s)\n";
        let report = extract_problems(log);
        assert!(report.recognised);
        assert_eq!(report.problems.len(), 1);
        assert_eq!(report.problems[0].code.as_deref(), Some("OGA-UAM"));
        assert_eq!(report.problems[0].origin, "gate");
        assert_eq!(report.problems[0].line, None);
        assert!(report.problems[0].message.contains("use-after-move"));
    }

    #[test]
    fn a_gate_line_that_reports_no_failure_is_noise() {
        let log = "[GATE-OBL] code=OGA-UAM name=use-after-move status=Passed reason=ok\n";
        let report = extract_problems(log);
        assert!(report.problems.is_empty());
        assert_eq!(report.internal_noise, 1);
    }

    #[test]
    fn a_log_the_extractor_cannot_read_is_not_reported_as_a_clean_program() {
        // The distinction the panel depends on: empty list plus `recognised ==
        // false` means "nothing was read", which is not "nothing is wrong".
        let report = extract_problems("some banner\nand nothing else\n");
        assert!(report.problems.is_empty());
        assert!(
            !report.recognised,
            "an unreadable failure must never reach the UI as an empty problem list"
        );
    }

    /// The front end reads these keys by name. A rename here is a silent break
    /// in the browser, so the shape is pinned rather than trusted to match.
    #[test]
    fn the_json_field_names_the_front_end_reads_are_pinned() {
        let report = extract_problems(LEGACY_E20001);
        let json = serde_json::to_value(&report).expect("the report is serializable");
        let mut top: Vec<&str> = json
            .as_object()
            .expect("an object")
            .keys()
            .map(|k| k.as_str())
            .collect();
        top.sort();
        assert_eq!(top, vec!["internal_noise", "problems", "recognised"]);

        let mut fields: Vec<&str> = json["problems"][0]
            .as_object()
            .expect("a problem object")
            .keys()
            .map(|k| k.as_str())
            .collect();
        fields.sort();
        assert_eq!(
            fields,
            vec![
                "code",
                "column",
                "line",
                "message",
                "occurrences",
                "origin",
                "position_is_fallback",
                "severity"
            ]
        );
        // Nulls stay null instead of becoming a placeholder the UI cannot tell
        // apart from a real value.
        assert_eq!(json["problems"][0]["code"], "E20001");
        assert_eq!(json["problems"][0]["line"], 1);
        assert_eq!(json["problems"][0]["position_is_fallback"], true);
    }

    #[test]
    fn a_successful_log_produces_no_problems() {
        let report = extract_problems(HELLO_OK);
        assert!(
            report.problems.is_empty(),
            "a run that succeeded must not invent problems: {:?}",
            report.problems
        );
    }
}
#[cfg(test)]
mod live_run_tests {
    use super::{
        compiler_binary, compiler_dir, run_shahin_code, PROGRAM_OUTPUT_DELIMITER,
    };
    use std::fs;
    use std::path::{Path, PathBuf};

    /// A program the compiler accepts, and one it must reject. The keywords have
    /// to be Arabic; the printed text is ASCII on purpose, so the assertion
    /// below does not depend on how this machine re-encodes Arabic on the way
    /// back out of the process.
    /// The printed form is `اطبع_نص`, not the generic `اطبع`: on the arena path
    /// (the IDE default) `اطبع("نص")` lowers to `print_i64` over the duplicated
    /// pointer, so it prints an address that changes every run with `exit=0` and
    /// no diagnostic — DEBT-E2E-04. This test is about the IDE separating the
    /// program's text from the compiler's log, so it must not lean on a defect
    /// that happens to be open in the compiler.
    const VALID_SOURCE: &str = "دالة الرئيسي() -> فارغ {\n    اطبع_نص(\"IDE-LIVE-OK\")\n}\n";
    const BROKEN_SOURCE: &str =
        "دالة الرئيسي() {\n    اطبع(اسم_غير_موجود_في_الاختبار)\n    أرجع 0\n}\n";

    /// Where the IDE's own scratch space lives. `prepare_run_dir` computes the
    /// same path; the live tests must check the real cell, not a guessed one.
    fn ide_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("src-tauri must sit inside the IDE folder")
            .to_path_buf()
    }

    fn runs_root() -> PathBuf {
        ide_dir().join(".build-temp").join("runs")
    }

    /// The live run works in a real project folder, because that is what
    /// `run_shahin_code` reads: it resolves a relative path inside a workspace
    /// and takes the file from disk. A temp file outside any project would test
    /// a path the application never takes.
    fn live_workspace(name: &str, source: &str) -> PathBuf {
        let root = ide_dir()
            .join(".build-temp")
            .join("live-workspace")
            .join(name);
        if root.exists() {
            fs::remove_dir_all(&root)
                .unwrap_or_else(|e| panic!("تعذر تفريغ {}: {e}", root.display()));
        }
        fs::create_dir_all(&root).unwrap_or_else(|e| panic!("تعذر إنشاء {}: {e}", root.display()));
        fs::write(root.join("probe.sha"), source)
            .unwrap_or_else(|e| panic!("تعذر كتابة probe.sha: {e}"));
        root
    }

    /// Size plus last-modified time, read straight from the filesystem.
    ///
    /// `file_mtime_ms` converts through the wall clock (`now - age`), so two
    /// reads of an untouched file can differ by a millisecond. Proving that the
    /// run wrote nothing into the repository needs an identity, not a re-derived
    /// timestamp, or the guard would report a touch that never happened.
    fn fingerprint(path: &Path) -> Option<(u64, std::time::SystemTime)> {
        let meta = fs::metadata(path).ok()?;
        Some((meta.len(), meta.modified().ok()?))
    }

    /// A missing compiler is reported as a missing compiler. Letting this test
    /// pass quietly because nothing was built would make it worthless.
    fn require_binary() {
        let compiler = compiler_dir().expect("تعذر تحديد مجلد المترجم");
        if let Err(error) = compiler_binary(&compiler) {
            panic!(
                "{error}\n\nهذا اختبار حيّ: ابنِ المترجم أو عيّن SHAHIN_BIN ثم أعد تشغيله."
            );
        }
    }

    #[test]
    #[ignore = "runs the real compiler end to end and needs a built shahin binary"]
    fn a_valid_run_separates_the_program_and_writes_nothing_into_the_repo_root() {
        require_binary();
        let repo_root = compiler_dir().unwrap();
        let stray_exe = repo_root.join("output.exe");
        let stray_before = fingerprint(&stray_exe);

        let workspace = live_workspace("valid", VALID_SOURCE);
        let report = run_shahin_code(
            workspace.to_string_lossy().into_owned(),
            "probe.sha".to_string(),
            Some(true),
            Some(240_000),
        )
        .unwrap_or_else(|error| panic!("رفض IDE مشروعًا سليمًا: {error}"));

        assert!(
            report.ok,
            "stage={} warning={:?}\n--- compiler log ---\n{}",
            report.stage,
            report.warning,
            report.compiler_output
        );
        assert_eq!(report.stage, "program");
        assert_eq!(report.exit_code, Some(0));
        assert!(
            !report.timed_out,
            "the whole compile-and-run took {} ms against a 240000 ms budget",
            report.elapsed_ms
        );
        assert!(
            report.program_stdout.contains("IDE-LIVE-OK"),
            "مخرجات البرنامج يجب أن تكون في program_stdout، والواقع {:?}
--- compiler log ---
{}",
            report.program_stdout,
            report.compiler_output
        );
        assert!(
            !report.program_stdout.contains(PROGRAM_OUTPUT_DELIMITER),
            "الفاصل ملك المترجم لا نصٌّ طبعه البرنامج"
        );
        // The marker deliberately is NOT asserted absent from the compiler
        // log: this compiler echoes the source and the generated IR into its
        // own log, and the literal is part of the source, so the text appears
        // there legitimately. What must hold is the structural fact — the
        // delimiters that separate the two streams are consumed by the split
        // and never survive into either pane.
        assert!(
            !report
                .compiler_output
                .lines()
                .any(|line| line == PROGRAM_OUTPUT_DELIMITER),
            "سجل المترجم لا يجوز أن يحتفظ بالسطر الفاصل الذي يفصل بين المخرجين"
        );
        assert_eq!(report.program_stdout.trim(), "IDE-LIVE-OK");
        assert!(report.program_started, "a completed run started the program");

        // The compiler's artifacts belong in the per-file run cell, which sits
        // under `.build-temp/runs` — never under the project folder.
        let work_dir = Path::new(&report.work_dir);
        let runs_root = runs_root();
        assert_eq!(
            work_dir.parent(),
            Some(runs_root.as_path()),
            "المجلد العامل يجب أن يكون خلية تحت {}\nوالواقع {}",
            runs_root.display(),
            work_dir.display()
        );
        assert!(
            work_dir.join("output.exe").is_file(),
            "الملف التنفيذي يجب أن يُكتب داخل الخلية: {}",
            work_dir.display()
        );

        // And the repository root is exactly as it was found. If this fails, the
        // run path has gone back to writing into the team's tree.
        assert_eq!(
            fingerprint(&stray_exe),
            stray_before,
            "لمس هذا التشغيل {} — فالمجلد العامل للمترجم خاطئ مجددًا",
            stray_exe.display()
        );
    }

    #[test]
    #[ignore = "runs the real compiler and needs a built shahin binary"]
    fn a_broken_program_is_blamed_on_the_stage_that_actually_failed() {
        require_binary();
        let workspace = live_workspace("broken", BROKEN_SOURCE);
        let report = run_shahin_code(
            workspace.to_string_lossy().into_owned(),
            "probe.sha".to_string(),
            Some(true),
            Some(240_000),
        )
        .expect("على الـIDE أن يجيب ولو رفض المترجم المصدر");

        assert!(!report.ok);
        assert_ne!(
            report.stage, "program",
            "مصدر يرفضه المترجم لا يجوز أن يُبلَّغ كبرنامج اكتمل: {:?}",
            report.compiler_output
        );
        assert!(
            !report.compiler_output.trim().is_empty(),
            "فشل بلا سجل يقرؤه المستخدم طريق مسدود"
        );
        assert!(
            report.program_stdout.is_empty() || report.program_started,
            "نُسبت مخرجات للبرنامج دون أن يبدأ"
        );

        // A rejected source has to arrive as a problem, not only as a wall of
        // text: the panel is what the user reads first. The arena path prints no
        // code and no position (DEBT-E2E-05), so what is asserted is that the
        // failure is expressed, not what it is expressed as.
        if report.arena {
            assert!(
                report.diagnostics.recognised && !report.diagnostics.problems.is_empty(),
                "مسار arena رفض المصدر دون أن يقرأ المحرر عنه سطرًا: {:?}",
                report.compiler_output
            );
        }
    }
}
