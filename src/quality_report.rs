use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QualityReport {
    pub quality_score: f64,
    pub total_warnings: usize,
    pub total_deprecated: usize,
    pub total_dead_code: usize,
    pub total_todos: usize,
    pub total_unwrap: usize,
    pub total_expect: usize,
    pub total_panic: usize,
    pub total_unsafe: usize,
    pub file_count: usize,
    pub line_count: usize,
    pub details: ReportDetails,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportDetails {
    pub warnings: Vec<IssueItem>,
    pub deprecated: Vec<IssueItem>,
    pub dead_code: Vec<IssueItem>,
    pub todos: Vec<IssueItem>,
    pub unwrap_calls: Vec<IssueItem>,
    pub expect_calls: Vec<IssueItem>,
    pub panic_calls: Vec<IssueItem>,
    pub unsafe_blocks: Vec<IssueItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IssueItem {
    pub file: String,
    pub line: usize,
    pub category: String,
    pub severity: String,
    pub description: String,
    pub suggestion: String,
}

fn is_project_source(path: &Path) -> bool {
    let p = path.to_string_lossy().replace('\\', "/");
    !p.contains("/rust-") && !p.contains("/target/") && !p.contains("/tests/")
}

fn scan_file(path: &Path, report: &mut QualityReport) {
    let content = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return,
    };
    let lines: Vec<&str> = content.lines().collect();
    report.line_count += lines.len();
    let file_name = path.to_string_lossy().to_string();

    for (i, line) in lines.iter().enumerate() {
        let lineno = i + 1;
        let trimmed = line.trim();

        // unwrap()
        if trimmed.contains(".unwrap()")
            && !trimmed.starts_with("//")
            && !trimmed.starts_with("///")
        {
            report.total_unwrap += 1;
            report.details.unwrap_calls.push(IssueItem {
                file: file_name.clone(),
                line: lineno,
                category: "Unwrap".into(),
                severity: "High".into(),
                description: trimmed.into(),
                suggestion: "Handle error explicitly or replace with ? operator".into(),
            });
        }

        // expect()
        if trimmed.contains(".expect(") && !trimmed.starts_with("//") && !trimmed.starts_with("///")
        {
            report.total_expect += 1;
            report.details.expect_calls.push(IssueItem {
                file: file_name.clone(),
                line: lineno,
                category: "Expect".into(),
                severity: "Medium".into(),
                description: trimmed.into(),
                suggestion: "Replace with proper error handling or contextual expect message"
                    .into(),
            });
        }

        // panic!()
        if trimmed.contains("panic!(") && !trimmed.starts_with("//") && !trimmed.starts_with("///")
        {
            report.total_panic += 1;
            report.details.panic_calls.push(IssueItem {
                file: file_name.clone(),
                line: lineno,
                category: "Panic".into(),
                severity: "Critical".into(),
                description: trimmed.into(),
                suggestion: "Convert to Internal Compiler Error (ICE) with formatted message"
                    .into(),
            });
        }

        // unsafe
        if !trimmed.starts_with("//") && !trimmed.starts_with("///") && !trimmed.starts_with("//!")
        {
            let is_unsafe = trimmed.starts_with("unsafe ")
                || trimmed.starts_with("unsafe {")
                || trimmed.starts_with("unsafe fn")
                || trimmed.starts_with("unsafe impl")
                || trimmed.starts_with("unsafe trait")
                || trimmed.starts_with("} unsafe")
                || trimmed.contains(" unsafe {");
            if is_unsafe {
                report.total_unsafe += 1;
                report.details.unsafe_blocks.push(IssueItem {
                    file: file_name.clone(),
                    line: lineno,
                    category: "Unsafe".into(),
                    severity: "Critical".into(),
                    description: trimmed.into(),
                    suggestion: "Add SAFETY: comment above each unsafe block (Rust policy)".into(),
                });
            }
        }

        // TODO / FIXME / HACK
        if (trimmed.contains("TODO") || trimmed.contains("FIXME") || trimmed.contains("HACK"))
            && !trimmed.starts_with("///")
        {
            report.total_todos += 1;
            let cat = if trimmed.contains("FIXME") {
                "FIXME"
            } else if trimmed.contains("HACK") {
                "HACK"
            } else {
                "TODO"
            };
            report.details.todos.push(IssueItem {
                file: file_name.clone(),
                line: lineno,
                category: cat.into(),
                severity: "Low".into(),
                description: trimmed.into(),
                suggestion: "Convert to technical debt ticket with owner and deadline".into(),
            });
        }

        // LEGACY: legacy_type_adapter
        if trimmed.contains("legacy_type_adapter") && !trimmed.starts_with("//") {
            report.total_deprecated += 1;
            report.details.deprecated.push(IssueItem {
                file: file_name.clone(),
                line: lineno,
                category: "Deprecated".into(),
                severity: "Medium".into(),
                description: trimmed.into(),
                suggestion: "Replace with SemanticArena::type_of(node_id)".into(),
            });
        }

        // #[allow(dead_code)] or #[warn(unused)] markers
        if trimmed.contains("#[allow(dead_code)]") || trimmed.contains("#[warn(unused)]") {
            report.total_dead_code += 1;
            report.details.dead_code.push(IssueItem {
                file: file_name.clone(),
                line: lineno,
                category: "DeadCode".into(),
                severity: "Low".into(),
                description: trimmed.into(),
                suggestion: "Classify as Legacy/Experimental/Reserved/Forgotten/ActuallyUsed"
                    .into(),
            });
        }

        // unreachable!(), todo!(), unimplemented!()
        if trimmed.contains("unreachable!(") {
            report.total_warnings += 1;
            report.details.warnings.push(IssueItem {
                file: file_name.clone(),
                line: lineno,
                category: "Unreachable".into(),
                severity: "Medium".into(),
                description: trimmed.into(),
                suggestion: "Verify this code path is truly unreachable".into(),
            });
        }
        if trimmed.contains("todo!(") && !trimmed.starts_with("//") {
            report.total_todos += 1;
            report.details.todos.push(IssueItem {
                file: file_name.clone(),
                line: lineno,
                category: "TodoMacro".into(),
                severity: "High".into(),
                description: trimmed.into(),
                suggestion: "Implement the missing functionality".into(),
            });
        }
        if trimmed.contains("unimplemented!(") && !trimmed.starts_with("//") {
            report.total_todos += 1;
            report.details.todos.push(IssueItem {
                file: file_name.clone(),
                line: lineno,
                category: "Unimplemented".into(),
                severity: "High".into(),
                description: trimmed.into(),
                suggestion: "Implement the missing functionality".into(),
            });
        }
    }
}

fn visit_dir(dir: &Path, report: &mut QualityReport) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let p = path.to_string_lossy().replace('\\', "/");
                if !p.contains("/rust-") && !p.contains("/target/") {
                    visit_dir(&path, report);
                }
            } else if path.extension().map_or(false, |e| e == "rs") {
                if is_project_source(&path) {
                    report.file_count += 1;
                    scan_file(&path, report);
                }
            }
        }
    }
}

pub fn generate_quality_report(source_dir: &str) -> QualityReport {
    let mut report = QualityReport {
        quality_score: 0.0,
        total_warnings: 0,
        total_deprecated: 0,
        total_dead_code: 0,
        total_todos: 0,
        total_unwrap: 0,
        total_expect: 0,
        total_panic: 0,
        total_unsafe: 0,
        file_count: 0,
        line_count: 0,
        details: ReportDetails {
            warnings: Vec::new(),
            deprecated: Vec::new(),
            dead_code: Vec::new(),
            todos: Vec::new(),
            unwrap_calls: Vec::new(),
            expect_calls: Vec::new(),
            panic_calls: Vec::new(),
            unsafe_blocks: Vec::new(),
        },
    };

    let path = Path::new(source_dir);
    if path.is_dir() {
        visit_dir(path, &mut report);
    }

    // Calculate quality score (0-100)
    let total_issues = (report.total_warnings * 2
        + report.total_deprecated * 3
        + report.total_dead_code * 1
        + report.total_todos * 1
        + report.total_unwrap * 4
        + report.total_expect * 3
        + report.total_panic * 5
        + report.total_unsafe * 5) as f64;

    let base = 100.0_f64;
    let penalty = (total_issues / (report.line_count.max(1) as f64) * 1000.0).min(90.0);
    report.quality_score = (base - penalty).max(0.0).round();

    report
}

pub fn save_quality_report(report: &QualityReport, path: &str) -> Result<(), String> {
    let json = serde_json::to_string_pretty(report).map_err(|e| e.to_string())?;
    fs::write(path, &json).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_quality_report_generates() {
        let report = generate_quality_report("src");
        assert!(report.file_count > 0);
        assert!(report.line_count > 0);
        // Quality score should be in valid range
        assert!(report.quality_score >= 0.0);
        assert!(report.quality_score <= 100.0);
        // Should have found at least some patterns in the codebase
        println!(
            "Quality Report: {} files, {} lines, score: {}",
            report.file_count, report.line_count, report.quality_score
        );
        println!(
            "  unwrap: {}, expect: {}, panic: {}, unsafe: {}, deprecated: {}, todos: {}",
            report.total_unwrap,
            report.total_expect,
            report.total_panic,
            report.total_unsafe,
            report.total_deprecated,
            report.total_todos
        );
    }

    #[test]
    fn test_quality_report_json_serializable() {
        let report = generate_quality_report("src");
        let json = serde_json::to_string_pretty(&report).expect("Should serialize to JSON");
        assert!(json.len() > 100);
        assert!(json.contains("quality_score"));
        // Verify it can be deserialized back
        let _deserialized: QualityReport =
            serde_json::from_str(&json).expect("Should deserialize from JSON");
    }
}
