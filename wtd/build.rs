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
    PathBuf::from(
        env::var("CARGO_MANIFEST_DIR")
            .expect("CARGO_MANIFEST_DIR must be set by cargo"),
    )
}

/// Locate the LLVM toolchain root from SHAHIN_LLVM_PREFIX.
/// For GNU target, we use MinGW gcc instead of LLVM lld-link.
fn resolve_llvm_root() -> PathBuf {
    // Check if default toolchain is GNU by running rustc
    let rustc_target = std::process::Command::new("rustc")
        .arg("-vV")
        .output();
    
    let is_gnu_target = if let Ok(output) = rustc_target {
        let output_str = String::from_utf8_lossy(&output.stdout);
        output_str.contains("x86_64-pc-windows-gnu")
    } else {
        false
    };
    
    // For GNU target, we don't need LLVM - use MinGW gcc
    if is_gnu_target {
        println!("cargo:warning=Detected GNU target - skipping LLVM toolchain setup");
        return PathBuf::from("");
    }
    
    // If SHAHIN_LLVM_PREFIX is not set and we're not on GNU target, fail
    let prefix = match env::var(LLVM_PREFIX_VAR) {
        Ok(p) if !p.trim().is_empty() => p,
        _ => fail(
            "SHAHIN_LLVM_PREFIX is not set. Set it to the root of the LLVM 18.1 \
             toolchain (must contain bin/lld-link.exe, bin/llc.exe, bin/clang.exe, \
             bin/llvm-lib.exe, bin/llvm-mc.exe and lib/). Example:\n  \
             PowerShell: $env:SHAHIN_LLVM_PREFIX = \"C:\\llvm\\clang+llvm-18.1.0-x86_64-pc-windows-msvc\"\n  \
             cmd: set SHAHIN_LLVM_PREFIX=C:\\llvm\\clang+llvm-18.1.0-x86_64-pc-windows-msvc",
        ),
    };
    let root = PathBuf::from(prefix);
    let bin = root.join("bin");
    if !bin.join("lld-link.exe").exists() {
        fail(&format!(
            "LLVM toolchain not found at '{}': {} does not exist. \
             Expected {} installed here.",
            root.display(),
            bin.join("lld-link.exe").display(),
            LLVM_VERSION_HINT
        ));
    }
    root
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

fn main() {
    let manifest = manifest_dir();

    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed={}", LLVM_PREFIX_VAR);

    // Check if we're building for GNU target
    // CARGO_CFG_TARGET is set by cargo for each build
    let target = env::var("CARGO_CFG_TARGET").unwrap_or_default();
    let mut is_gnu_target = target.contains("gnu");
    
    // Also check default toolchain
    if !is_gnu_target {
        let rustc_target = std::process::Command::new("rustc")
            .arg("-vV")
            .output();
        
        if let Ok(output) = rustc_target {
            let output_str = String::from_utf8_lossy(&output.stdout);
            is_gnu_target = output_str.contains("x86_64-pc-windows-gnu");
        }
    }
    
    // For GNU target, skip LLVM-specific build steps
    if is_gnu_target {
        println!("cargo:warning=Building for GNU target - skipping LLVM toolchain setup");
        return;
    }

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

    // The dummy import libs are also on the linker search path.
    let dummy_libs_dir = manifest.join("dummy_libs");
    if dummy_libs_dir.exists() {
        println!("cargo:rustc-link-search=native={}", dummy_libs_dir.display());
        // Mirror the original `LIB` env so lld-link resolves import libs the
        // same way it did with the previous .cargo/config.toml `LIB` entry.
        let lib_env = format!("{};{}", dummy_libs_dir.display(), lib_dir.display());
        println!("cargo:rustc-env=LIB={}", lib_env);
    }

    // Link-time TLS stub objects + /INCLUDE:_tls_used, as the old config's
    // rustflags did. These must be applied at every final link (bin + tests).
    if cfg!(target_os = "windows") {
        let crt_stub = manifest.join("crt_stub");
        let tls_stub = crt_stub.join("tls_stub.obj");
        let round_stub = crt_stub.join("round_stub.obj");
        if tls_stub.exists() && round_stub.exists() {
            println!("cargo:rustc-link-arg=/INCLUDE:_tls_used");
            println!("cargo:rustc-link-arg={}", tls_stub.display());
            println!("cargo:rustc-link-arg={}", round_stub.display());
        }
        // System import libs used by shahin (resolved from the generated stubs).
        println!("cargo:rustc-link-lib=user32");
        println!("cargo:rustc-link-lib=shell32");
        println!("cargo:rustc-link-lib=ole32");
        println!("cargo:rustc-link-lib=ws2_32");
    }

    let core_header = llvm_root.join("include").join("llvm-c").join("Core.h");
    if core_header.exists() {
        println!("Found LLVM at: {}", llvm_root.display());
    } else {
        println!("cargo:warning=LLVM include tree missing Core.h at: {}", core_header.display());
    }
    println!("LLVM sysroot: {}", llvm_root.display());
}
