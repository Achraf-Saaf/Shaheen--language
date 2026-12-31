use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PanicAuditReport {
    pub total_unwrap: usize,
    pub total_expect: usize,
    pub total_panic: usize,
    pub total_unreachable: usize,
    pub classifications: Vec<PanicItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PanicItem {
    pub file: String,
    pub line: usize,
    pub kind: String,
    pub code: String,
    pub category: String,
    pub classification: String,
    pub suggested_fix: String,
}

fn classify_unwrap(file: &str, _line: usize, code: &str) -> (String, String) {
    let f = file.replace('\\', "/");

    // Test files
    if f.contains("/tests/")
        || f.contains("\\tests\\")
        || f.ends_with("_test.rs")
        || f.contains("tests/")
    {
        if code.contains("unwrap()") {
            return (
                "Test only".into(),
                "Replace with assert!() or ? operator in production code".into(),
            );
        }
    }

    // CLI/main
    if f.contains("main.rs") || f.contains("phase2.rs") {
        return (
            "CLI only".into(),
            "Replace with proper error message to user".into(),
        );
    }

    // Compiler core files
    if code.contains(".lock().unwrap()") || code.contains("lock().unwrap()") {
        return (
            "Internal invariant".into(),
            "Use .lock().expect(\"lock poisoned: ...\") with context".into(),
        );
    }

    if code.contains("get_mut(") && code.contains(".unwrap()") {
        return (
            "Internal invariant".into(),
            "Use .expect() with block index context".into(),
        );
    }

    if code.contains("find_path(") || code.contains("get_path(") {
        return (
            "Semantic invariant".into(),
            "Place path must exist — use expect() describing the place".into(),
        );
    }

    if code.contains("validate_lifetime(") {
        return (
            "Test only".into(),
            "Move to test utility with proper error handling".into(),
        );
    }

    if code.contains("move_variable(") {
        return ("Test only".into(), "Move to test utility".into());
    }

    if code.contains("clone_rc_variable(") {
        return ("Test only".into(), "Move to test utility".into());
    }

    if code.contains("rc_manager(") {
        return ("Test only".into(), "Move to test utility".into());
    }

    if code.contains(".sender.send(") || code.contains("sender.send(") {
        return (
            "Internal invariant".into(),
            "Channel send should not fail — use expect() with context".into(),
        );
    }

    if code.contains(".recv()") || code.contains("receiver.recv()") {
        return (
            "Internal invariant".into(),
            "Channel receive should not fail — use expect()".into(),
        );
    }

    if code.contains("thread.join(") {
        return (
            "Internal invariant".into(),
            "Thread join should not fail — use expect()".into(),
        );
    }

    if code.contains("results.lock()") {
        return (
            "Internal invariant".into(),
            "Use expect() with context".into(),
        );
    }

    if code.contains("pop().unwrap()") {
        return (
            "Internal invariant".into(),
            "Stack should not be empty — use expect() with context".into(),
        );
    }

    // Compiler session / source manager
    if code.contains("get_file") || code.contains("get(id") || code.contains("get_id") {
        return (
            "Parser invariant".into(),
            "File ID should exist — use expect() describing the file".into(),
        );
    }

    if code.contains("line_col(")
        || code.contains("snippet(")
        || code.contains("line_text(")
        || code.contains("display(")
    {
        return (
            "Parser invariant".into(),
            "Span should be valid — use expect() with span context".into(),
        );
    }

    if code.contains("find('") || (code.contains("rfind(") && code.contains("unwrap()")) {
        return (
            "Parser invariant".into(),
            "Expected delimiter should exist — use expect() with context".into(),
        );
    }

    // Default
    (
        "Needs review".into(),
        "Classify manually — add context or replace with ? operator".into(),
    )
}

fn classify_expect(_file: &str, _line: usize, code: &str) -> (String, String) {
    let trimmed = code.trim();
    if trimmed.starts_with("//") || trimmed.starts_with("///") {
        return ("Comment".into(), "N/A".into());
    }

    if trimmed.contains("read_to_string")
        || trimmed.contains("read_dir")
        || trimmed.contains("create_dir")
    {
        return (
            "CLI only".into(),
            "Replace with proper error message".into(),
        );
    }

    if trimmed.contains("serialize")
        || trimmed.contains("deserialize")
        || trimmed.contains("serde_json")
    {
        return (
            "Internal invariant".into(),
            "Serialization should not fail — use expect() with type context".into(),
        );
    }

    (
        "Needs review".into(),
        "Review expect() message and ensure it carries sufficient context".into(),
    )
}

fn classify_panic(file: &str, _line: usize, code: &str) -> (String, String) {
    let f = file.replace('\\', "/");
    let trimmed = code.trim();

    if f.contains("/tests/")
        || f.contains("\\tests\\")
        || f.ends_with("_test.rs")
        || f.contains("tests/")
    {
        return (
            "Test only".into(),
            "Test assertion — acceptable if properly descriptive".into(),
        );
    }

    if trimmed.contains("Expected") || trimmed.contains("expected") {
        return (
            "Parser invariant".into(),
            "Convert to formatted ICE with compiler version and stage".into(),
        );
    }

    if trimmed.contains("Unsupported")
        || trimmed.contains("unsupported")
        || trimmed.contains("Unknown")
        || trimmed.contains("unknown")
    {
        return (
            "ICE".into(),
            "This is an Internal Compiler Error — add ICE handler with bug report message".into(),
        );
    }

    if trimmed.contains("parser had errors") {
        return ("Parser invariant".into(), "This is a parser invariant violation — acceptable but should be a structured diagnostic".into());
    }

    (
        "Needs review".into(),
        "Review panic context — convert to ICE with formatted message if in compiler pipeline"
            .into(),
    )
}

pub fn run_panic_audit(source_dir: &str) -> PanicAuditReport {
    let mut report = PanicAuditReport {
        total_unwrap: 0,
        total_expect: 0,
        total_panic: 0,
        total_unreachable: 0,
        classifications: Vec::new(),
    };

    let path = Path::new(source_dir);
    if path.is_dir() {
        visit_dir(path, &mut report);
    }

    report
}

fn visit_dir(dir: &Path, report: &mut PanicAuditReport) {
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

fn scan_file(path: &Path, report: &mut PanicAuditReport) {
    let content = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(_) => return,
    };
    let file_name = path.to_string_lossy().to_string();
    let lines: Vec<&str> = content.lines().collect();

    for (i, line) in lines.iter().enumerate() {
        let lineno = i + 1;
        let trimmed = line.trim();

        // Skip comments
        if trimmed.starts_with("//") || trimmed.starts_with("///") || trimmed.starts_with("//!") {
            continue;
        }

        // unwrap()
        if trimmed.contains(".unwrap()") {
            report.total_unwrap += 1;
            let (cls, fix) = classify_unwrap(&file_name, lineno, trimmed);
            report.classifications.push(PanicItem {
                file: file_name.clone(),
                line: lineno,
                kind: "unwrap".into(),
                code: trimmed.into(),
                category: "Unwrap".into(),
                classification: cls,
                suggested_fix: fix,
            });
        }

        // expect()
        if trimmed.contains(".expect(") {
            report.total_expect += 1;
            let (cls, fix) = classify_expect(&file_name, lineno, trimmed);
            report.classifications.push(PanicItem {
                file: file_name.clone(),
                line: lineno,
                kind: "expect".into(),
                code: trimmed.into(),
                category: "Expect".into(),
                classification: cls,
                suggested_fix: fix,
            });
        }

        // panic!()
        if trimmed.contains("panic!(") {
            report.total_panic += 1;
            let (cls, fix) = classify_panic(&file_name, lineno, trimmed);
            report.classifications.push(PanicItem {
                file: file_name.clone(),
                line: lineno,
                kind: "panic!".into(),
                code: trimmed.into(),
                category: "Panic".into(),
                classification: cls,
                suggested_fix: fix,
            });
        }

        // unreachable!()
        if trimmed.contains("unreachable!(") {
            report.total_unreachable += 1;
            report.classifications.push(PanicItem {
                file: file_name.clone(),
                line: lineno,
                kind: "unreachable!".into(),
                code: trimmed.into(),
                category: "Unreachable".into(),
                classification: "Internal invariant".into(),
                suggested_fix: "Verify unreachability with a proof comment".into(),
            });
        }
    }
}

pub fn save_panic_audit(report: &PanicAuditReport, path: &str) -> Result<(), String> {
    let json = serde_json::to_string_pretty(report).map_err(|e| e.to_string())?;
    fs::write(path, &json).map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_panic_audit_generates() {
        let report = run_panic_audit("src");
        assert!(report.total_unwrap > 0 || report.total_panic > 0 || report.total_expect > 0);
        assert!(report.classifications.len() > 0);
        println!(
            "Panic Audit: unwrap={}, expect={}, panic={}, unreachable={}",
            report.total_unwrap, report.total_expect, report.total_panic, report.total_unreachable
        );
    }
}
