//! Build script for Shahin compiler
//! Configures LLVM linking for the Qamar wrapper

use std::env;
use std::path::PathBuf;

/// Find LLVM installation and configure linking
fn main() {
    // Get the LLVM path from environment or use default
    let llvm_sys_prefix = env::var("LLVM_SYS_180_PREFIX")
        .unwrap_or_else(|_| {
            // Try default path
            let default_path = "a:\\wtd\\wtd\\clang+llvm-18.1.0-x86_64-pc-windows-msvc\\clang+llvm-18.1.0-x86_64-pc-windows-msvc";
            default_path.to_string()
        });

    let llvm_path = PathBuf::from(&llvm_sys_prefix);
    
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=LLVM_SYS_180_PREFIX");
    
    // Find the LLVM bin directory (for DLLs)
    let bin_dir = llvm_path.join("bin");
    if bin_dir.exists() {
        // Add bin directory to PATH for DLL access at runtime
        println!("cargo:rustc-env=LLVM_BIN_PATH={}", bin_dir.display());
        
        // Also tell the linker where to find the import libraries
        let lib_dir = llvm_path.join("lib");
        if lib_dir.exists() {
            // The lib directory contains both .lib import libraries and .a static libs
            println!("cargo:rustc-link-search=native={}", lib_dir.display());
        }
    }
    

    
    // Configure linker for Windows
    #[cfg(target_os = "windows")]
    {
        // NOTE: LLVM-C linking is handled by #[link(name = "LLVM-C")] in qamar/ffi/core.rs,
        // which is only compiled when the qamar module is included (cfg(not(test))).
        // build.rs must NOT add cargo:rustc-link-lib=LLVM-C because it would force the
        // dependency on ALL targets (including test binaries) regardless of cfg(test).
        
        // Add additional system libraries needed on Windows
        println!("cargo:rustc-link-lib=user32");
        println!("cargo:rustc-link-lib=shell32");
        println!("cargo:rustc-link-lib=ole32");
    }
    
    // Print LLVM version info for debugging
    let version_file = llvm_path.join("include").join("llvm-c").join("Core.h");
    if version_file.exists() {
        println!("cargo:info=Found LLVM at: {}", llvm_sys_prefix);
    } else {
        println!("cargo:warning=LLVM not found at expected path: {}", llvm_sys_prefix);
        println!("cargo:warning=Please set LLVM_SYS_180_PREFIX environment variable");
    }
    
    // Output the paths for cargo
    println!("cargo:info=LLVM sysroot: {}", llvm_sys_prefix);
}
