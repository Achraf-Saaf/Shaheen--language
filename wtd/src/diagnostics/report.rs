// T2.6: Bug Report Package
// Automatic crash report generation with compiler_build.json, diagnostics.json, source.sha, stacktrace.txt

use crate::diagnostics::diagnostic::Diagnostic;
use crate::diagnostics::formatter::JsonFormatter;
use crate::diagnostics::ice::Ice;
use serde_json::json;
use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

/// Bug report package
pub struct BugReportPackage {
    base_dir: PathBuf,
    timestamp: String,
}

impl BugReportPackage {
    /// Create a new bug report package
    pub fn new(base_dir: PathBuf) -> Self {
        let timestamp = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_secs()
            .to_string();

        BugReportPackage {
            base_dir,
            timestamp,
        }
    }

    /// Get the report directory
    pub fn report_dir(&self) -> PathBuf {
        self.base_dir.join("crash_reports").join(&self.timestamp)
    }

    /// Create the report directory
    pub fn create(&self) -> Result<(), std::io::Error> {
        fs::create_dir_all(self.report_dir())?;
        Ok(())
    }

    /// Generate a bug report for an ICE
    pub fn generate_ice_report(
        &self,
        ice: &Ice,
        source: Option<&str>,
    ) -> Result<PathBuf, std::io::Error> {
        self.create()?;

        let report_dir = self.report_dir();

        // 1. diagnostics.json
        let diagnostics_json = JsonFormatter::format_ice(ice);
        fs::write(report_dir.join("diagnostics.json"), diagnostics_json)?;

        // 2. source.sha (if source provided)
        if let Some(source) = source {
            fs::write(report_dir.join("source.sha"), source)?;
        }

        // 3. compiler_build.json
        let build_info = self.generate_build_info();
        fs::write(report_dir.join("compiler_build.json"), build_info)?;

        // 4. stacktrace.txt
        let stacktrace = self.capture_stacktrace();
        fs::write(report_dir.join("stacktrace.txt"), stacktrace)?;

        // 5. README.md
        let readme = self.generate_readme(ice);
        fs::write(report_dir.join("README.md"), readme)?;

        Ok(report_dir)
    }

    /// Generate a bug report for a diagnostic
    pub fn generate_diagnostic_report(
        &self,
        diagnostic: &Diagnostic,
        source: Option<&str>,
    ) -> Result<PathBuf, std::io::Error> {
        self.create()?;

        let report_dir = self.report_dir();

        // 1. diagnostics.json
        let diagnostics_json = JsonFormatter::format(diagnostic);
        fs::write(report_dir.join("diagnostics.json"), diagnostics_json)?;

        // 2. source.sha (if source provided)
        if let Some(source) = source {
            fs::write(report_dir.join("source.sha"), source)?;
        }

        // 3. compiler_build.json
        let build_info = self.generate_build_info();
        fs::write(report_dir.join("compiler_build.json"), build_info)?;

        Ok(report_dir)
    }

    /// Generate compiler build info
    fn generate_build_info(&self) -> String {
        let build_info = json!({
            "compiler": "Shahin",
            "version": env!("CARGO_PKG_VERSION"),
            "build_timestamp": self.timestamp,
            "rust_version": std::env::var("RUSTC_VERSION").unwrap_or_else(|_| "unknown".to_string()),
            "target": std::env::var("TARGET").unwrap_or_else(|_| "unknown".to_string()),
            "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
            "features": std::env::var("CARGO_FEATURES").unwrap_or_default(),
        });

        build_info.to_string()
    }

    /// Capture stacktrace
    fn capture_stacktrace(&self) -> String {
        // In a real implementation, this would use backtrace crate
        // For now, provide a placeholder
        let mut stacktrace = String::new();
        stacktrace.push_str("Stacktrace capture not yet implemented.\n");
        stacktrace.push_str("Consider adding 'backtrace' crate for full stacktrace support.\n");
        stacktrace
    }

    /// Generate README for the bug report
    fn generate_readme(&self, ice: &Ice) -> String {
        let mut readme = String::new();

        readme.push_str("# Shahin Compiler Bug Report\n\n");
        readme.push_str("## Internal Compiler Error\n\n");
        readme.push_str(&format!("**Code:** {}\n\n", ice.code_str()));
        readme.push_str(&format!("**Stage:** {}\n\n", ice.stage_name()));
        readme.push_str(&format!("**Reason:** {}\n\n", ice.reason));
        readme.push_str(&format!(
            "**Compiler Version:** Shahin {}\n\n",
            ice.compiler_version
        ));
        readme.push_str(&format!("**Pipeline:** {}\n\n", ice.pipeline_name()));

        if let Some(file) = &ice.source_file {
            readme.push_str(&format!("**Source File:** {}\n\n", file.display()));
        }

        if let Some(span) = &ice.span {
            readme.push_str(&format!(
                "**Location:** Line {}-{}\n\n",
                span.start_line, span.end_line
            ));
            readme.push_str(&format!(
                "**Source Snippet:**\n```\n{}\n```\n\n",
                span.source_snippet
            ));
        }

        if let Some(suggestion) = &ice.suggestion {
            readme.push_str(&format!("**Suggestion:** {}\n\n", suggestion));
        }

        if let Some(url) = &ice.bug_report_url {
            readme.push_str(&format!("**Bug Report URL:** {}\n\n", url));
        }

        readme.push_str("## Files in This Report\n\n");
        readme.push_str("- `diagnostics.json` - Structured diagnostic information\n");
        readme.push_str("- `source.sha` - Source code that triggered the error\n");
        readme.push_str("- `compiler_build.json` - Compiler build information\n");
        readme.push_str("- `stacktrace.txt` - Stack trace (if available)\n");

        readme.push_str("\n## Next Steps\n\n");
        readme.push_str("Please report this bug at the project issue tracker with the contents of this report.\n");

        readme
    }
}

/// Crash report manager
pub struct CrashReportManager {
    base_dir: PathBuf,
}

impl CrashReportManager {
    /// Create a new crash report manager
    pub fn new(base_dir: PathBuf) -> Self {
        CrashReportManager { base_dir }
    }

    /// Handle an ICE by generating a crash report
    pub fn handle_ice(&self, ice: &Ice, source: Option<&str>) -> Result<PathBuf, std::io::Error> {
        let package = BugReportPackage::new(self.base_dir.clone());
        let report_dir = package.generate_ice_report(ice, source)?;

        // Log the report location
        eprintln!("\nInternal Compiler Error occurred!");
        eprintln!("Crash report generated at: {}", report_dir.display());
        eprintln!("Please include this directory when reporting the bug.\n");

        Ok(report_dir)
    }

    /// Handle a diagnostic by generating a report
    pub fn handle_diagnostic(
        &self,
        diagnostic: &Diagnostic,
        source: Option<&str>,
    ) -> Result<PathBuf, std::io::Error> {
        let package = BugReportPackage::new(self.base_dir.clone());
        let report_dir = package.generate_diagnostic_report(diagnostic, source)?;

        Ok(report_dir)
    }

    /// Clean up old crash reports (keep last N)
    pub fn cleanup_old_reports(&self, keep: usize) -> Result<(), std::io::Error> {
        let crash_dir = self.base_dir.join("crash_reports");

        if !crash_dir.exists() {
            return Ok(());
        }

        let mut entries: Vec<_> = fs::read_dir(&crash_dir)?.filter_map(|e| e.ok()).collect();

        // Sort by modification time (newest first)
        entries.sort_by(|a, b| {
            let a_time = a
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            let b_time = b
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            b_time.cmp(&a_time)
        });

        // Remove old reports
        for entry in entries.iter().skip(keep) {
            let path = entry.path();
            if path.is_dir() {
                fs::remove_dir_all(&path)?;
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::codes::IceCode;
    use crate::diagnostics::error_builder::IceBuilder;
    use crate::diagnostics::ice::CompilerStage;
    use tempfile::TempDir;

    #[test]
    fn test_bug_report_package_creation() {
        let temp_dir = TempDir::new().unwrap();
        let package = BugReportPackage::new(temp_dir.path().to_path_buf());

        let report_dir = package.report_dir();
        assert!(report_dir.starts_with(temp_dir.path()));
        assert!(report_dir.to_string_lossy().contains("crash_reports"));
    }

    #[test]
    fn test_ice_report_generation() {
        let temp_dir = TempDir::new().unwrap();
        let package = BugReportPackage::new(temp_dir.path().to_path_buf());

        let ice = IceBuilder::new(
            IceCode::UnexpectedTypeId,
            CompilerStage::SemanticAnalysis,
            "Test ICE",
        )
        .build();

        let report_dir = package
            .generate_ice_report(&ice, Some("let x = 5"))
            .unwrap();

        assert!(report_dir.exists());
        assert!(report_dir.join("diagnostics.json").exists());
        assert!(report_dir.join("source.sha").exists());
        assert!(report_dir.join("compiler_build.json").exists());
        assert!(report_dir.join("stacktrace.txt").exists());
        assert!(report_dir.join("README.md").exists());
    }

    #[test]
    fn test_diagnostic_report_generation() {
        let temp_dir = TempDir::new().unwrap();
        let package = BugReportPackage::new(temp_dir.path().to_path_buf());

        let diagnostic =
            crate::diagnostics::error_builder::DiagnosticBuilder::error("Test error").build();

        let report_dir = package
            .generate_diagnostic_report(&diagnostic, Some("let x = 5"))
            .unwrap();

        assert!(report_dir.exists());
        assert!(report_dir.join("diagnostics.json").exists());
        assert!(report_dir.join("source.sha").exists());
    }
}
