//! Shared resolution of the LLVM 18 and w64devkit toolchain roots used by the
//! end-to-end test harnesses. The environment variables win when set; otherwise
//! the bundled layout next to the crate root is used, exactly as before.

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
