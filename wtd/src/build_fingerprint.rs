use std::time::{SystemTime, UNIX_EPOCH};

use crate::determinism::{hash_bytes, DeterminismReport};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct BuildFingerprint {
    pub compiler_version: String,
    pub git_commit: String,
    pub pipeline: String,
    pub llvm_version: String,
    pub optimization: String,
    pub target_arch: String,
    pub target_os: String,
    pub deterministic: bool,
    pub binary_hash: String,
    pub input_hash: String,
    pub ast_hash: String,
    pub normalized_ast_hash: String,
    pub semantic_hash: String,
    pub mir_hash: String,
    pub mir_opt_hash: String,
    pub llvm_ir_hash: String,
    pub timestamp: String,
}

pub fn collect_fingerprint(report: &DeterminismReport, deterministic: bool) -> BuildFingerprint {
    let compiler_version = env!("CARGO_PKG_VERSION").to_string();
    let git_commit = git_commit_hash();
    let llvm_version = llvm_version();
    let target_arch = std::env::consts::ARCH.to_string();
    let target_os = std::env::consts::OS.to_string();
    let binary_hash = binary_self_hash();
    let timestamp = iso_timestamp();

    BuildFingerprint {
        compiler_version,
        git_commit,
        pipeline: "arena".into(),
        llvm_version,
        optimization: "O0".into(),
        target_arch,
        target_os,
        deterministic,
        binary_hash,
        input_hash: report.input_hash.clone(),
        ast_hash: report.ast_hash.clone(),
        normalized_ast_hash: report.normalized_ast_hash.clone(),
        semantic_hash: report.semantic_hash.clone(),
        mir_hash: report.mir_hash.clone(),
        mir_opt_hash: report.mir_opt_hash.clone(),
        llvm_ir_hash: report.llvm_ir_hash.clone(),
        timestamp,
    }
}

fn git_commit_hash() -> String {
    let output = std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .output();
    match output {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).trim().to_string(),
        _ => "unknown".to_string(),
    }
}

fn llvm_version() -> String {
    // Try LLVM version file
    if let Ok(content) = std::fs::read_to_string(
        "clang+llvm-18.1.0-x86_64-pc-windows-msvc/clang+llvm-18.1.0-x86_64-pc-windows-msvc/include/llvm-c/Core.h"
    ) {
        for line in content.lines() {
            if line.contains("LLVM_VERSION_STRING") {
                let s = line.trim();
                if let Some(v) = s.split('"').nth(1) {
                    return v.to_string();
                }
            }
        }
    }
    "18.1.0".to_string()
}

fn binary_self_hash() -> String {
    let exe_path = std::env::current_exe().ok();
    if let Some(path) = exe_path {
        if let Ok(data) = std::fs::read(&path) {
            return hash_bytes(&data);
        }
    }
    "unknown".to_string()
}

fn iso_timestamp() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let secs = now.as_secs();

    // Compute from Unix epoch using only std
    let days_since_epoch = secs / 86400;
    let time_secs = secs % 86400;
    let hours = time_secs / 3600;
    let minutes = (time_secs % 3600) / 60;
    let seconds = time_secs % 60;

    let year = 1970;
    let mut remaining_days = days_since_epoch as i64;
    let mut y = year as i64;
    loop {
        let days_in_year = if is_leap(y) { 366 } else { 365 };
        if remaining_days < days_in_year {
            break;
        }
        remaining_days -= days_in_year;
        y += 1;
    }
    let month_days = if is_leap(y) {
        [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    } else {
        [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    };
    let mut month = 1;
    for &md in &month_days {
        if remaining_days < md {
            break;
        }
        remaining_days -= md;
        month += 1;
    }

    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        y,
        month,
        remaining_days + 1,
        hours,
        minutes,
        seconds
    )
}

fn is_leap(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}
