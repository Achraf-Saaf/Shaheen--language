//! SH-UNIFICATION-01 — one canonical import-path resolver.
//!
//! Before this module the file-path search rules existed only as private
//! methods of the legacy AST analyzer (`SemanticAnalyzer::resolve_import_path`
//! / `resolve_stdlib_import`). The Arena core had no equivalent at all:
//! `SemanticArena::visit_import_statement` ignored the import entirely, so an
//! unresolvable module path was silently accepted by `--arena` while the
//! default CLI rejected it with `تعذر إيجاد الملف: …`. That is the exact state
//! the unification contract forbids — two entry points, two verdicts — and it
//! was measured, not assumed: 2 of 146 corpus programs split on the accept /
//! reject verdict and both splits were this one cause
//! (`docs/compiler/SH-UNIFICATION-01-CAPABILITY-MATRIX.md`).
//!
//! The rules are ported verbatim so the shared resolver is behavior-identical
//! to the one the legacy analyzer has always used; both engines now call it.
//! A later migration slice replaces legacy import *analysis* (reading the
//! imported file and copying its public symbols) with the same shared routine
//! from the unified core — this module is the resolution half of that move and
//! deliberately contains no symbol-import logic, so it cannot fork a second
//! authority.
//!
//! Resolution order (unchanged from the legacy analyzer):
//! 1. the literal path;
//! 2. the path with a `.sha` extension;
//! 3. the same two candidates relative to the current working directory;
//! 4. the stdlib search directories (see [`resolve_stdlib_import`]).

/// Search the stdlib directories for `clean_path`, trying `extension` first.
///
/// Kept as a separate public function because the unified core will need the
/// same fallback when it starts loading imported modules itself.
pub fn resolve_stdlib_import(clean_path: &str, extension: &str) -> Option<String> {
    let target = if extension.is_empty() {
        clean_path.to_string()
    } else {
        format!("{}{}", clean_path, extension)
    };

    let candidates = [
        // Relative to CWD.
        std::env::current_dir()
            .ok()
            .map(|cwd| cwd.join("src/stdlib")),
        // Relative to the running executable.
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|p| p.to_path_buf()))
            .map(|exe_dir| exe_dir.join("src/stdlib")),
        // Direct `src/stdlib` from the project root.
        Some(std::path::PathBuf::from("src/stdlib")),
    ];

    for base in candidates.iter().flatten() {
        let candidate = base.join(&target);
        if candidate.exists() {
            return candidate.to_str().map(|s| s.to_string());
        }
    }

    None
}

/// Resolve an import path **relative to the importing file first** (D-5, #85).
///
/// The legacy rules in [`resolve_import_path`] search the process working
/// directory, so the same program could be accepted or refused depending only on
/// where the compiler was invoked from — a determinism hole in a semantic
/// decision. The contract's D-5 ruling makes the importing file's directory the
/// explicit root: a module that lives next to the file that imports it is found
/// regardless of CWD, and that hit always wins over any CWD candidate.
///
/// The CWD/stdlib rules remain as the fallback (absolute paths, repository-wide
/// imports such as `compiler/ast`, and the prelude), so this function is a strict
/// extension of the old behavior: it can only turn a miss into a near-file hit,
/// never redirect a path the old resolver already found.
pub fn resolve_import_path_from(path: &str, base_dir: Option<&std::path::Path>) -> Option<String> {
    let clean_path = path.trim_matches('"').trim_matches('\'');
    if let Some(base) = base_dir {
        // `Path::join` returns the argument itself for an absolute path, so an
        // absolute import is unaffected by the base.
        let direct = base.join(clean_path);
        if direct.is_file() {
            return direct.to_str().map(|s| s.to_string());
        }
        let with_ext = base.join(format!("{}.sha", clean_path));
        if with_ext.is_file() {
            return with_ext.to_str().map(|s| s.to_string());
        }
    }
    resolve_import_path(path)
}

/// Resolve an import path to a readable file, or `None` when nothing matches.
///
/// `None` is a hard error for every compiler client: the import is part of the
/// program's meaning, so an unresolvable path must stop compilation rather
/// than leave the imported names unchecked.
pub fn resolve_import_path(path: &str) -> Option<String> {
    let clean_path = path.trim_matches('"').trim_matches('\'');

    // 1. Direct path.
    let dir_path = std::path::Path::new(clean_path);
    if dir_path.exists() {
        return dir_path.to_str().map(|s| s.to_string());
    }

    // 2. With the `.sha` extension.
    let with_ext = format!("{}.sha", clean_path);
    let ext_path = std::path::Path::new(&with_ext);
    if ext_path.exists() {
        return ext_path.to_str().map(|s| s.to_string());
    }

    // 3. Relative to a source file, with CWD as the fallback base.
    if let Some(cwd_path) = std::env::current_dir().ok().map(|cwd| cwd.join(clean_path)) {
        if cwd_path.exists() {
            return cwd_path.to_str().map(|s| s.to_string());
        }
    }

    if let Some(cwd_path) = std::env::current_dir().ok().map(|cwd| cwd.join(&with_ext)) {
        if cwd_path.exists() {
            return cwd_path.to_str().map(|s| s.to_string());
        }
    }

    // 4. Stdlib directories.
    resolve_stdlib_import(clean_path, ".sha").or_else(|| resolve_stdlib_import(clean_path, ""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_an_existing_repo_file() {
        // Run from the crate root, which is where both CLI routes look.
        assert!(resolve_import_path("compiler/ast").is_some());
    }

    #[test]
    fn missing_module_resolves_to_nothing_and_is_a_hard_error() {
        assert!(resolve_import_path("compiler/definitely_not_a_module_xyz").is_none());
    }

    #[test]
    fn quoted_paths_are_trimmed() {
        assert!(resolve_import_path("\"compiler/ast\"").is_some());
    }

    /// D-5 / #85: a module beside the importing file is found through the file
    /// root without ever consulting the process CWD.
    #[test]
    fn file_relative_root_finds_the_sibling_module() {
        let dir = std::env::temp_dir().join(format!("shahin-import-paths-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create scratch dir");
        let module = dir.join("sibling_probe_xyz.sha");
        std::fs::write(&module, "متغير العمر = 1\n").expect("write module");

        // Witness of the pre-#85 behavior: the CWD-only rules cannot see a module
        // that lives only beside the importing file.
        assert!(
            resolve_import_path("sibling_probe_xyz").is_none(),
            "the CWD rules alone must miss the sibling (pre-#85 behavior)"
        );

        for raw in [
            "sibling_probe_xyz",
            "\"sibling_probe_xyz\"",
            "sibling_probe_xyz.sha",
        ] {
            let resolved = resolve_import_path_from(raw, Some(&dir))
                .unwrap_or_else(|| panic!("{raw} must resolve against the file root"));
            assert_eq!(
                std::path::Path::new(&resolved).canonicalize().unwrap(),
                module.canonicalize().unwrap()
            );
        }

        assert!(
            resolve_import_path_from("no_such_sibling_xyz", Some(&dir)).is_none(),
            "a missing sibling must still be a hard miss"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An absolute import keeps its meaning under any base directory.
    #[test]
    fn absolute_import_ignores_the_file_root() {
        let dir =
            std::env::temp_dir().join(format!("shahin-import-paths-abs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create scratch dir");
        let module = dir.join("abs_mod.sha");
        std::fs::write(&module, "متغير س = 1\n").expect("write module");
        let literal = module.display().to_string().replace('\\', "/");

        let resolved = resolve_import_path_from(&literal, Some(std::path::Path::new(".")))
            .expect("absolute path must resolve");
        assert_eq!(
            std::path::Path::new(&resolved).canonicalize().unwrap(),
            module.canonicalize().unwrap()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
