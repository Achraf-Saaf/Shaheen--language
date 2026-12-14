use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnsafeAuditReport {
    pub total_unsafe_blocks: usize,
    pub with_safety_comment: usize,
    pub without_safety_comment: usize,
    pub items: Vec<UnsafeItem>,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnsafeItem {
    pub file: String,
    pub line: usize,
    pub code: String,
    pub has_safety_comment: bool,
    pub safety_comment: String,
    pub classification: String,
    pub required_action: String,
}

fn check_safety_comment(lines: &[&str], index: usize) -> (bool, String) {
    // Check up to 3 lines above for SAFETY: or Safety: comment
    let mut safety = String::new();
    let mut found = false;
    let start = if index >= 3 { index - 3 } else { 0 };
    for i in start..index {
        let trimmed = lines[i].trim();
        if trimmed.to_uppercase().contains("SAFETY:") {
            found = true;
            safety = trimmed.to_string();
            break;
        }
    }
    // Also check same line
    let trimmed = lines[index].trim();
    if trimmed.to_uppercase().contains("SAFETY:") {
        found = true;
        safety = trimmed.to_string();
    }
    (found, safety)
}

fn classify_unsafe(_file: &str, code: &str) -> (String, String) {
    if code.contains("CStr::from_ptr") {
        return (
            "FFI".into(),
            "Document that the pointer originates from a valid C string with null terminator"
                .into(),
        );
    }
    if code.contains("GlobalAlloc") || code.contains("GlobalAlloc for") {
        return (
            "Allocator".into(),
            "Document that the allocator implementation is thread-safe and correct".into(),
        );
    }
    if code.contains("&*self.pool") || code.contains("(*self.pool") {
        return (
            "Arena pool".into(),
            "Document lifetime guarantees: pool outlives all references, single-thread access"
                .into(),
        );
    }
    if code.contains("&*type_context") {
        return (
            "Type context".into(),
            "Document that TypeContext outlives AstToMir, exclusive access during lowering".into(),
        );
    }
    if code.contains("self.pool.map") && code.contains("&*p") {
        return (
            "Arena pool".into(),
            "Document that Option<NonNull<T>> is safely unwrapped and dereferenced".into(),
        );
    }

    (
        "Needs review".into(),
        "Classify unsafe block and add SAFETY: comment".into(),
    )
}

pub fn run_unsafe_audit(source_dir: &str) -> UnsafeAuditReport {
    let mut report = UnsafeAuditReport {
        total_unsafe_blocks: 0,
        with_safety_comment: 0,
        without_safety_comment: 0,
        items: Vec::new(),
        summary: String::new(),
    };

    let path = Path::new(source_dir);
    if path.is_dir() {
        visit_dir(path, &mut report);
    }

    let total = report.total_unsafe_blocks;
    let with = report.with_safety_comment;
    let without = report.without_safety_comment;
    let compliance = if total > 0 {
        (with as f64 / total as f64) * 100.0
    } else {
        100.0
    };
    report.summary = format!(
        "Unsafe blocks: {} total, {} with SAFETY comment ({:.1}% compliance), {} without",
        total, with, compliance, without
    );

    report
}

fn visit_dir(dir: &Path, report: &mut UnsafeAuditReport) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let p = path.to_string_lossy().replace('\\', "/");
                if !p.contains("/rust-") && !p.contains("/target/") {
                    visit_dir(&path, report);
                }
            } else if path.extension().map_or(false, |e| e == "rs") {
                let p = path.to_string_lossy().replace('\\', "/");
                if !p.contains("/rust-") && !p.contains("/target/") {
                    scan_file(&path, report);
                }
            }
        }
    }
}

fn scan_file(path: &Path, report: &mut UnsafeAuditReport) {
    let content = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return,
    };
    let file_name = path.to_string_lossy().to_string();
    let lines: Vec<&str> = content.lines().collect();

    for (i, line) in lines.iter().enumerate() {
        let trimmed = line.trim();

        if trimmed.starts_with("//") || trimmed.starts_with("///") || trimmed.starts_with("//!") {
            continue;
        }

        // Detect unsafe blocks/keywords
        let is_unsafe = trimmed.starts_with("unsafe ")
            || trimmed.starts_with("unsafe {")
            || trimmed.starts_with("unsafe fn")
            || trimmed.starts_with("unsafe impl")
            || trimmed.starts_with("unsafe trait")
            || trimmed.starts_with("} unsafe")
            || trimmed.contains(" unsafe {");

        if is_unsafe {
            report.total_unsafe_blocks += 1;
            let (has_safety, safety_comment) = check_safety_comment(&lines, i);
            if has_safety {
                report.with_safety_comment += 1;
            } else {
                report.without_safety_comment += 1;
            }
            let (cls, action) = classify_unsafe(&file_name, trimmed);
            report.items.push(UnsafeItem {
                file: file_name.clone(),
                line: i + 1,
                code: trimmed.into(),
                has_safety_comment: has_safety,
                safety_comment: if has_safety {
                    safety_comment
                } else {
                    String::new()
                },
                classification: cls,
                required_action: action,
            });
        }
    }
}

pub fn save_unsafe_audit(report: &UnsafeAuditReport, path: &str) -> Result<(), String> {
    let json = serde_json::to_string_pretty(report).map_err(|e| e.to_string())?;
    fs::write(path, &json).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_unsafe_audit_generates() {
        let report = run_unsafe_audit("src");
        println!("{}", report.summary);
        assert!(!report.summary.is_empty());
    }
}
