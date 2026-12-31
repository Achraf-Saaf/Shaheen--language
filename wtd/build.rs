//! Build script for Shahin compiler

//!

//! Responsibilities (Build + Runtime Path Reproducibility):

//!  1. Resolve the LLVM 18.1 toolchain root from `SHAHIN_LLVM_PREFIX`

//!     (required environment variable; no machine-specific absolute path here).

//!  2. Regenerate, only when stale/missing, the link-time stub artifacts from

//!     tracked sources:

//!       - crt_stub/{tls_stub,round_stub,crt_stub_stripped}.obj  <- crt_stub/*.s via llvm-mc

//!       - dummy_libs/*.lib                                     <- dummy_libs/*.def via llvm-lib

//!  3. Emit cargo directives so lld-link finds the LLVM lib dir, the regenerated

//!     dummy import libs, and the TLS stub objects.

//!

//! Generated artifacts stay out of Git (see .gitignore). Nothing here links

//! LLVM-C into the crate: qamar drives the external LLVM tools at runtime.

use std::env;

use std::path::{Path, PathBuf};

use std::process::Command;

const LLVM_PREFIX_VAR: &str = "SHAHIN_LLVM_PREFIX";

const LLVM_VERSION_HINT: &str = "LLVM 18.1.0 (x86_64-pc-windows-msvc)";

fn fail(msg: &str) -> ! {
    // cargo:warning is the only channel available inside a build script.

    println!("cargo:warning={}", msg);

    panic!("{}", msg);
}

fn manifest_dir() -> PathBuf {
    PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR must be set by cargo"))
}

/// Locate the LLVM toolchain root. The `SHAHIN_LLVM_PREFIX` environment
/// variable wins; when it is unset (fresh shell, no `setup_env.ps1`), the
/// toolchain under the workspace root is auto-detected the same way the setup
/// script does it, including the nested same-name extraction layout.
fn resolve_llvm_root() -> PathBuf {
    let from_env = env::var(LLVM_PREFIX_VAR)
        .ok()
        .filter(|p| !p.trim().is_empty())
        .map(PathBuf::from);

    if let Some(root) = from_env {
        // Detect a stale env var pointing to a non-existent path and clear it.
        if !root.exists() {
            println!(
                "cargo:warning=SHAHIN_LLVM_PREFIX points to a non-existent path '{}'; ignoring stale value and auto-detecting.",
                root.display()
            );
            if let Some(detected) = discover_llvm_root(&manifest_dir()) {
                return detected;
            }
            fail(&format!(
                "LLVM toolchain not found: SHAHIN_LLVM_PREFIX was stale ('{}'), and auto-detection failed. Expected {} installed here.",
                root.display(),
                LLVM_VERSION_HINT
            ));
        }
        if root.join("bin").join("lld-link.exe").exists() {
            return root;
        }
        // The persisted value may be stale (e.g. a removed nested extraction).
        // Fall back to auto-detection instead of failing hard.
        println!(
            "cargo:warning=SHAHIN_LLVM_PREFIX points to a missing toolchain at {}; auto-detecting.",
            root.display()
        );
        if let Some(detected) = discover_llvm_root(&manifest_dir()) {
            return detected;
        }
        fail(&format!(
            "LLVM toolchain not found at '{}': {} does not exist, and auto-detection failed. Expected {} installed here.",
            root.display(),
            root.join("bin").join("lld-link.exe").display(),
            LLVM_VERSION_HINT
        ));
    }

    let manifest = manifest_dir();
    if let Some(root) = discover_llvm_root(&manifest) {
        println!(
            "cargo:warning=SHAHIN_LLVM_PREFIX is not set; using the LLVM toolchain found at {}",
            root.display()
        );
        return root;
    }

    fail(&format!(
        "SHAHIN_LLVM_PREFIX is not set and no LLVM 18.1 toolchain \r
         (bin/lld-link.exe, bin/llvm-mc.exe, bin/llvm-lib.exe) was found under '{}'. \r
         Set SHAHIN_LLVM_PREFIX or run setup_env.ps1.",
        manifest.display()
    ));
}

/// Find `<dir>/clang+llvm-*` (or the nested `<dir>/clang+llvm-*/clang+llvm-*`)
/// that contains the LLVM 18.1 tool set.
fn discover_llvm_root(dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("clang+llvm-") {
            continue;
        }
        if has_llvm_tools(&path) {
            return Some(path);
        }
        let nested = path.join(&name);
        if has_llvm_tools(&nested) {
            return Some(nested);
        }
    }
    None
}

fn has_llvm_tools(root: &Path) -> bool {
    let bin = root.join("bin");
    bin.join("lld-link.exe").exists()
        && bin.join("llvm-mc.exe").exists()
        && bin.join("llvm-lib.exe").exists()
        && root.join("lib").is_dir()
}

/// Run a tool with args; error message includes the program name on failure.

fn run_tool(name: &str, cmd: &mut Command) -> Result<(), String> {
    let output = cmd
        .output()
        .map_err(|e| format!("failed to spawn {}: {}", name, e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);

        let stdout = String::from_utf8_lossy(&output.stdout);

        return Err(format!(
            "{} failed (exit {:?})\nstdout:\n{}\nstderr:\n{}",
            name,
            output.status.code(),
            stdout,
            stderr
        ));
    }

    Ok(())
}

fn is_stale(out: &Path, sources: &[PathBuf]) -> bool {
    if !out.exists() {
        return true;
    }

    let out_mtime = out
        .metadata()
        .and_then(|m| m.modified())
        .unwrap_or(std::time::UNIX_EPOCH);

    sources.iter().any(|s| {
        s.metadata()
            .and_then(|m| m.modified())
            .map(|m| m > out_mtime)
            .unwrap_or(true)
    })
}

/// Regenerate crt_stub/*.obj from crt_stub/*.s via llvm-mc.

fn generate_crt_stub_objs(bin_dir: &Path, manifest: &Path) {
    let llvm_mc = bin_dir.join("llvm-mc.exe");

    let crt_stub = manifest.join("crt_stub");

    let jobs: &[(&str, &str)] = &[
        ("tls_stub.s", "tls_stub.obj"),
        ("round_stub.s", "round_stub.obj"),
        ("crt_stub.s", "crt_stub_stripped.obj"),
    ];

    for (src_name, out_name) in jobs {
        let src = crt_stub.join(src_name);

        let out = crt_stub.join(out_name);

        if !src.exists() {
            // Source missing: nothing to do for this job (keeps forward tolerance).

            continue;
        }

        println!("cargo:rerun-if-changed={}", src.display());

        if is_stale(&out, &[src.clone()]) {
            println!("cargo:rerun-if-changed={}", src.display());

            match run_tool(
                "llvm-mc",
                Command::new(&llvm_mc)
                    .arg("-triple=x86_64-pc-windows-msvc")
                    .arg("-filetype=obj")
                    .arg(&src)
                    .arg("-o")
                    .arg(&out),
            ) {
                Ok(()) => println!("generated {}", out.display()),

                Err(e) => fail(&format!("crt_stub generation failed: {}", e)),
            }
        }
    }
}

/// Regenerate dummy_libs/*.lib from dummy_libs/*.def via llvm-lib.

fn generate_dummy_libs(bin_dir: &Path, manifest: &Path) {
    let llvm_lib = bin_dir.join("llvm-lib.exe");

    let dummy_libs = manifest.join("dummy_libs");

    let defs = match std::fs::read_dir(&dummy_libs) {
        Ok(rd) => rd
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().map(|x| x == "def").unwrap_or(false))
            .collect::<Vec<_>>(),

        Err(_) => return, // dummy_libs dir absent: nothing to generate
    };

    for def in defs {
        let out = def.with_extension("lib");

        println!("cargo:rerun-if-changed={}", def.display());

        if is_stale(&out, &[def.clone()]) {
            match run_tool(
                "llvm-lib",
                Command::new(&llvm_lib)
                    .arg(format!("/def:{}", def.display()))
                    .arg("/machine:x64")
                    .arg(format!("/out:{}", out.display())),
            ) {
                Ok(()) => println!("generated {}", out.display()),

                Err(e) => fail(&format!("dummy_libs generation failed: {}", e)),
            }
        }
    }
}

/// Newest versioned subdirectory (e.g. 14.44.35207 or 10.0.26100.0) of `root`

/// that contains `marker`.

fn newest_version_dir(root: &Path, marker: &str) -> Option<PathBuf> {
    let mut versions: Vec<(Vec<u32>, PathBuf)> = std::fs::read_dir(root)
        .ok()?
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();

            let parts: Vec<u32> = name.split('.').filter_map(|p| p.parse().ok()).collect();

            if parts.is_empty() {
                None
            } else {
                Some((parts, e.path()))
            }
        })
        .collect();

    versions.sort_by(|a, b| a.0.cmp(&b.0));

    while let Some((_, dir)) = versions.pop() {
        if dir.join(marker).exists() {
            return Some(dir);
        }
    }

    None
}

/// Locate the MSVC C runtime library directory (holds vcruntime.lib).

fn msvc_runtime_lib_dir() -> Option<PathBuf> {
    if let Ok(program_files_x86) = env::var("ProgramFiles(x86)") {
        let vswhere = PathBuf::from(&program_files_x86)
            .join("Microsoft Visual Studio")
            .join("Installer")
            .join("vswhere.exe");

        if vswhere.exists() {
            if let Ok(output) = Command::new(&vswhere)
                .args([
                    "-latest",
                    "-products",
                    "*",
                    "-requires",
                    "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
                    "-property",
                    "installationPath",
                ])
                .output()
            {
                let install = String::from_utf8_lossy(&output.stdout).trim().to_string();
                if !install.is_empty() {
                    let tools = PathBuf::from(install).join("VC").join("Tools").join("MSVC");
                    if let Some(dir) = newest_version_dir(&tools, "lib/x64/vcruntime.lib") {
                        return Some(dir.join("lib").join("x64"));
                    }
                }
            }
        }
    }

    // Fallback when vswhere returns empty (e.g. restricted sandbox environments).
    for base in [
        env::var("ProgramFiles").ok(),
        Some(r"C:\Program Files".to_string()),
        env::var("ProgramFiles(x86)").ok(),
    ]
    .into_iter()
    .flatten()
    {
        for year in ["2022", "2019"] {
            for edition in ["Enterprise", "Professional", "Community", "BuildTools"] {
                let tools = PathBuf::from(&base)
                    .join("Microsoft Visual Studio")
                    .join(year)
                    .join(edition)
                    .join("VC")
                    .join("Tools")
                    .join("MSVC");
                if let Some(dir) = newest_version_dir(&tools, "lib/x64/vcruntime.lib") {
                    return Some(dir.join("lib").join("x64"));
                }
            }
        }
    }

    None
}

/// Locate the Windows SDK x64 import library directories (ucrt + um).

fn sdk_lib_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    let program_files_x86 = match env::var("ProgramFiles(x86)") {
        Ok(v) => v,

        Err(_) => return dirs,
    };

    let root = PathBuf::from(program_files_x86)
        .join("Windows Kits")
        .join("10")
        .join("Lib");

    let version = match newest_version_dir(&root, "ucrt/x64/ucrt.lib") {
        Some(v) => v,

        None => return dirs,
    };

    let ucrt = version.join("ucrt").join("x64");

    if ucrt.join("ucrt.lib").exists() {
        dirs.push(ucrt);
    }

    let um = version.join("um").join("x64");

    if um.join("synchronization.lib").exists() {
        dirs.push(um);
    }

    dirs
}

/// Linker search paths for the C runtime, in priority order.

fn runtime_lib_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();

    if let Some(msvc) = msvc_runtime_lib_dir() {
        dirs.push(msvc);
    }

    dirs.extend(sdk_lib_dirs());

    if dirs.is_empty() {
        println!(

            "cargo:warning=MSVC C runtime or Windows SDK libraries not found; MSVC links may fail on vcruntime/ucrt symbols"

        );
    }

    dirs
}

fn main() {
    // POSIX targets do not need the Windows/MSVC LLVM stub generation.
    if !cfg!(target_os = "windows") {
        return;
    }
    let manifest = manifest_dir();

    println!("cargo:rerun-if-changed=build.rs");

    println!("cargo:rerun-if-env-changed={}", LLVM_PREFIX_VAR);

    // Build script always runs; generation is guarded by freshness + rerun-if-changed.

    let llvm_root = resolve_llvm_root();

    let bin_dir = llvm_root.join("bin");

    let lib_dir = llvm_root.join("lib");

    // Emit LLVM bin path for runtime DLL access (kept for compatibility).

    println!("cargo:rustc-env=LLVM_BIN_PATH={}", bin_dir.display());

    // Linker search path for LLVM import/static libraries.

    if lib_dir.exists() {
        println!("cargo:rustc-link-search=native={}", lib_dir.display());
    }

    // Regenerate the stub artifacts the linker needs.

    generate_crt_stub_objs(&bin_dir, &manifest);

    generate_dummy_libs(&bin_dir, &manifest);

    // The real C runtime (vcruntime/ucrt) and the Windows SDK import libs must

    // come before the stub .lib files: the stubs only cover selected Win32

    // imports, not the CRT. They are emitted as linker search paths, because

    // rewriting `LIB` from a build script hides the shell's own MSVC and

    // Windows SDK paths from lld-link (that caused ``__vcrt_initialize`` and

    // ``synchronization.lib`` link failures).

    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        for dir in runtime_lib_dirs() {
            println!("cargo:rustc-link-search=native={}", dir.display());
        }
    }

    // The dummy import libs are also on the linker search path.

    let dummy_libs_dir = manifest.join("dummy_libs");

    if dummy_libs_dir.exists() {
        // The stub .lib files shadow the toolchain's real import libs when they

        // come first on the search path (msvcrt.lib vs libucrt.a), so keep the

        // stub search path msvc-only where lld-link needs it.

        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            println!(
                "cargo:rustc-link-search=native={}",
                dummy_libs_dir.display()
            );
        }
    }

    // Link-time TLS stub objects + /INCLUDE:_tls_used, as the old config's

    // rustflags did. These must be applied at every final link (bin + tests).

    if cfg!(target_os = "windows") {
        let crt_stub = manifest.join("crt_stub");

        let tls_stub = crt_stub.join("tls_stub.obj");

        let round_stub = crt_stub.join("round_stub.obj");

        // The stub objects duplicate TLS/round symbols that the mingw CRT and

        // UCRT already provide, so they are msvc/lld-link only.

        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc")
            && tls_stub.exists()
            && round_stub.exists()
        {

            // Stubs are supplied exclusively via RUSTFLAGS (exactly once per link).
            // build.rs deliberately does not emit them here to avoid duplicate symbols.
        }

        // System import libs used by shahin (resolved from the generated stubs).

        println!("cargo:rustc-link-lib=user32");

        println!("cargo:rustc-link-lib=shell32");

        println!("cargo:rustc-link-lib=ole32");

        println!("cargo:rustc-link-lib=ws2_32");

        // Windows-gnu link: rustc drives gcc with -nodefaultlibs, so the

        // UCRT import lib that the mingw CRT objects reference

        // (__acrt_iob_func, __p__fmode, _crt_atexit, ...) must be requested

        // explicitly. Harmless no-op for toolchains that already default to it.

        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
            println!("cargo:rustc-link-lib=ucrt");
        }
    }

    let core_header = llvm_root.join("include").join("llvm-c").join("Core.h");

    if core_header.exists() {
        println!("Found LLVM at: {}", llvm_root.display());
    } else {
        println!(
            "cargo:warning=LLVM include tree missing Core.h at: {}",
            core_header.display()
        );
    }

    println!("LLVM sysroot: {}", llvm_root.display());
}
