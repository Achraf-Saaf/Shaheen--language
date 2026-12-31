//! Shared resolution of the LLVM 18 and w64devkit toolchain roots used by the
//! end-to-end test harnesses. The environment variables win when set; otherwise
//! the bundled layout next to the crate root is used, exactly as before.

use std::path::PathBuf;

pub fn llvm_prefix() -> String {
    if cfg!(target_os = "windows") {
        std::env::var("SHAHIN_LLVM_PREFIX").unwrap_or_else(|_| {
            format!(
                "{}\\clang+llvm-18.1.0-x86_64-pc-windows-msvc",
                env!("CARGO_MANIFEST_DIR")
            )
        })
    } else {
        std::env::var("SHAHIN_LLVM_PREFIX").unwrap_or_default()
    }
}

pub fn w64devkit() -> String {
    if cfg!(target_os = "windows") {
        std::env::var("SHAHIN_W64DEVKIT").unwrap_or_else(|_| {
            format!("{}\\w64devkit", env!("CARGO_MANIFEST_DIR"))
        })
    } else {
        std::env::var("SHAHIN_W64DEVKIT").unwrap_or_default()
    }
}

/// Resolve a C toolchain helper (`gcc`, `ar`, `gendef`, `dlltool`).
///
/// Windows prefers the bundled w64devkit. POSIX uses the tool on PATH, or under
/// `SHAHIN_W64DEVKIT` when that variable points at a real toolchain root.
pub fn c_tool(name: &str) -> PathBuf {
    if cfg!(target_os = "windows") {
        let bundled = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("w64devkit")
            .join("bin")
            .join(format!("{name}.exe"));
        if bundled.is_file() {
            bundled
        } else {
            PathBuf::from(format!("{name}.exe"))
        }
    } else {
        let root = w64devkit();
        if !root.is_empty() {
            let p = PathBuf::from(&root).join("bin").join(name);
            if p.is_file() {
                return p;
            }
        }
        PathBuf::from(name)
    }
}

/// Resolve an LLVM tool (`llc`, ...) for the host platform.
pub fn llvm_tool(name: &str) -> PathBuf {
    let prefix = llvm_prefix();
    if !prefix.is_empty() {
        let file = if cfg!(target_os = "windows") {
            format!("{name}.exe")
        } else {
            name.to_string()
        };
        let p = PathBuf::from(&prefix).join("bin").join(file);
        if p.is_file() {
            return p;
        }
    }
    if cfg!(target_os = "windows") {
        PathBuf::from(format!("{name}.exe"))
    } else {
        PathBuf::from(name)
    }
}

/// Environment variable that makes the dynamic loader find shared libraries in
/// `dir` (PATH on Windows, LD_LIBRARY_PATH on POSIX).
pub fn shared_lib_env() -> &'static str {
    if cfg!(target_os = "windows") {
        "PATH"
    } else {
        "LD_LIBRARY_PATH"
    }
}

/// Prepend `dirs` to a path-list environment variable such as PATH or
/// LD_LIBRARY_PATH, using the platform separator.
pub fn join_path_list(dirs: &[&std::path::Path]) -> std::ffi::OsString {
    let old = std::env::var_os(shared_lib_env()).unwrap_or_default();
    let mut entries: Vec<PathBuf> = dirs.iter().map(|d| d.to_path_buf()).collect();
    entries.extend(std::env::split_paths(&old));
    std::env::join_paths(entries).unwrap_or(old)
}
