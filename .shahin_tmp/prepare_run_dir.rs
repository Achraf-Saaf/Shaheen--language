/// A fresh working directory per run, inside the IDE's own scratch area,
/// carrying the standard-library directory the CLI expects to find.
///
/// The compiler writes `output.exe`, `output.exe.ll` and `*_runtime.obj` into
/// its current directory, so the directory is per source file (two files with
/// the same name in different projects still get their own copy) and emptied
/// before use, which makes "the exe is from the previous run" impossible.
///
/// The stdlib part is not decoration. `src/stdlib_loader.rs` resolves the
/// standard library as: `<dir of the source file>/stdlib`, then
/// `<dir of the executable>/stdlib`, then the CWD-relative `src/stdlib`. Run it
/// in a scratch directory and that third fallback misses, the log says nothing
/// was loaded, and the semantic analyzer's view of the language quietly becomes
/// a different language than the one the CLI uses from the repository root. So
/// the scratch directory is given the same `src/stdlib` the repository has.
fn prepare_run_dir(
    workspace_dir: &str,
    relative_path: &str,
    compiler: &Path,
) -> Result<PathBuf, String> {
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

    let stdlib = compiler.join("src").join("stdlib");
    if stdlib.is_dir() {
        let staged = cell.join("src").join("stdlib");
        fs::create_dir_all(&staged)
            .map_err(|e| format!("تعذر إعداد مجلد المكتبة القياسية {}: {e}", staged.display()))?;
        let entries = fs::read_dir(&stdlib)
            .map_err(|e| format!("تعذر قراءة المكتبة القياسية {}: {e}", stdlib.display()))?;
        let mut copied = 0usize;
        for entry in entries.flatten() {
            let path = entry.path();
            let is_sha = path
                .extension()
                .and_then(|ext| ext.to_str())
                .map(|ext| ext.eq_ignore_ascii_case("sha"))
                .unwrap_or(false);
            if path.is_file() && is_sha {
                fs::copy(&path, staged.join(path.file_name().unwrap()))
                    .map_err(|e| format!("تعذر نسخ {}: {e}", path.display()))?;
                copied += 1;
            }
        }
        trace_ide_run(&format!("run-dir: stdlib .sha files staged={copied}"));
    } else {
        trace_ide_run(&format!(
            "run-dir: WARNING no stdlib at {} — the CLI will report none loaded",
            stdlib.display()
        ));
    }

    Ok(normalize_external_path(cell))
}
