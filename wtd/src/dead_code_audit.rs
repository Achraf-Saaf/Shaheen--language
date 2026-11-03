use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeadCodeReport {
    pub total_dead_code: usize,
    pub total_allow_dead_code: usize,
    pub total_unused_imports: usize,
    pub items: Vec<DeadCodeItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeadCodeItem {
    pub file: String,
    pub line: usize,
    pub kind: String,
    pub code: String,
    pub classification: String,
    pub suggestion: String,
}

fn classify_dead_code(file: &str, code: &str) -> (String, String) {
    let f = file.replace('\\', "/");

    if f.contains("arena_to_mir") && code.contains("extract_enum_name_from_type_id") {
        return (
            "Removed".into(),
            "Function deleted in Batch 1 (F1 T1.3) — confirmed zero callers".into(),
        );
    }

    if f.contains("mir_to_ir") && code.contains("ir_type_for_place") {
        return (
            "Legacy".into(),
            "Remove — MIR type system handles this differently".into(),
        );
    }

    if f.contains("/tests/") || f.contains("\\tests\\") {
        return (
            "Forgotten".into(),
            "Review and either add test callers or remove".into(),
        );
    }

    if code.contains("#[allow(dead_code)]") || code.contains("#[warn(unused)]") {
        return ("Reserved".into(), "Remove annotation — either delete code or add #[allow(dead_code)] with justification comment".into());
    }

    if code.contains("fn ") && (code.contains("is never used") || code.contains("never used")) {
        return (
            "Forgotten".into(),
            "Check if this function is part of planned API surface".into(),
        );
    }

    (
        "Needs review".into(),
        "Manually classify: Legacy / Experimental / Reserved / Forgotten / Actually Used".into(),
    )
}

pub fn run_dead_code_audit(source_dir: &str) -> DeadCodeReport {
    let mut report = DeadCodeReport {
        total_dead_code: 0,
        total_allow_dead_code: 0,
        total_unused_imports: 0,
        items: Vec::new(),
    };

    let path = Path::new(source_dir);
    if path.is_dir() {
        visit_dir(path, &mut report);
    }

    report
}

fn visit_dir(dir: &Path, report: &mut DeadCodeReport) {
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

fn scan_file(path: &Path, report: &mut DeadCodeReport) {
    let content = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return,
    };
    let file_name = path.to_string_lossy().to_string();
    let lines: Vec<&str> = content.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let trimmed = lines[i].trim();

        // #[allow(dead_code)]
        if trimmed.contains("#[allow(dead_code)]") || trimmed.contains("#[warn(unused)]") {
            report.total_allow_dead_code += 1;
            let context = if i + 1 < lines.len() {
                lines[i + 1].trim()
            } else {
                ""
            };
            let code = format!("{} // next: {}", trimmed, context);
            let (cls, sug) = classify_dead_code(&file_name, trimmed);
            report.items.push(DeadCodeItem {
                file: file_name.clone(),
                line: i + 1,
                kind: "allow(dead_code)".into(),
                code,
                classification: cls,
                suggestion: sug,
            });
            report.total_dead_code += 1;
        }

        // Dead functions detected by 'fn' preceded by warnings
        if trimmed.starts_with("fn ") && trimmed.contains("(") && !trimmed.starts_with("fn main") {
            // Look for unused pattern: check if previous line is allow(dead_code)
            // or if the function is in a known dead-code context
            if i > 0 && lines[i - 1].trim() == "#[allow(dead_code)]" {
                report.total_dead_code += 1;
                let (cls, sug) = classify_dead_code(&file_name, trimmed);
                report.items.push(DeadCodeItem {
                    file: file_name.clone(),
                    line: i + 1,
                    kind: "unused_function".into(),
                    code: trimmed.into(),
                    classification: cls,
                    suggestion: sug,
                });
            }
        }

        // Unused import: use ... never used
        if trimmed.starts_with("use ") && i + 2 < lines.len() {
            let next2 = lines[i + 2].trim();
            if next2.contains("never used") || next2.contains("unused import") {
                report.total_unused_imports += 1;
                report.total_dead_code += 1;
                report.items.push(DeadCodeItem {
                    file: file_name.clone(),
                    line: i + 1,
                    kind: "unused_import".into(),
                    code: trimmed.into(),
                    classification: "Forgotten".into(),
                    suggestion:
                        "Remove unused import or add #[allow(unused_imports)] with justification"
                            .into(),
                });
            }
        }

        i += 1;
    }
}

pub fn save_dead_code_report(report: &DeadCodeReport, path: &str) -> Result<(), String> {
    let json = serde_json::to_string_pretty(report).map_err(|e| e.to_string())?;
    fs::write(path, &json).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dead_code_audit_generates() {
        let report = run_dead_code_audit("src");
        println!(
            "Dead Code Audit: allow(dead_code)={}, unused_imports={}",
            report.total_allow_dead_code, report.total_unused_imports
        );
        assert!(!report.items.is_empty());
    }
}
