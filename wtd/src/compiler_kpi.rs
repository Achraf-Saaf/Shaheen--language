// Compiler Quality KPI Tracking
// Weekly tracking of key performance indicators for compiler hardening

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// Compiler Quality KPI Metrics
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompilerKPI {
    /// Timestamp of this KPI report
    pub timestamp: String,
    /// Week number
    pub week: usize,

    // Gate 1: Zero ICE metrics
    pub ice_count: usize,
    pub ice_reachable: usize,
    pub ice_internal: usize,
    pub panic_in_production: usize,
    pub unwrap_in_production: usize,
    pub expect_in_production: usize,

    // ICE Severity breakdown
    pub ice_p0: usize,
    pub ice_p1: usize,
    pub ice_p2: usize,
    pub ice_p3: usize,
    pub ice_p4: usize,

    // ICE Resolution tracking
    pub ice_resolved: usize,
    pub ice_regression_tests: usize,

    // Gate 2: Legacy Removal metrics
    pub legacy_modules: usize,
    pub legacy_ast_usage: usize,
    pub legacy_semantic_usage: usize,
    pub legacy_mir_usage: usize,

    // Gate 3: Single Source of Truth metrics
    pub duplicate_type_resolvers: usize,
    pub duplicate_keyword_handlers: usize,
    pub duplicate_builtin_handlers: usize,

    // Gate 4: Compiler Never Lies metrics
    pub incorrect_errors: usize,
    pub incorrect_spans: usize,
    pub incorrect_suggestions: usize,

    // Gate 5: Certification metrics
    pub certified_features: usize,
    pub total_features: usize,
    pub certification_percentage: f64,

    // Gate 6: Stability metrics
    pub regressions: usize,
    pub new_warnings: usize,
    pub determinism_pass: bool,
    pub cross_pipeline_pass: bool,

    // Gate 7: Self Host Readiness metrics
    pub parser_ready: bool,
    pub semantic_ready: bool,
    pub borrow_ready: bool,
    pub llvm_ready: bool,
    pub diagnostics_ready: bool,
    pub packages_ready: bool,
    pub macros_ready: bool,

    // Overall metrics
    pub total_warnings: usize,
    pub total_tests: usize,
    pub passing_tests: usize,
    pub test_percentage: f64,
}

impl CompilerKPI {
    /// Create a new KPI report
    pub fn new(week: usize) -> Self {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();

        CompilerKPI {
            timestamp: timestamp.to_string(),
            week,

            // Gate 1: Zero ICE (initial values from current audit)
            ice_count: 46,
            ice_reachable: 11,
            ice_internal: 35,
            panic_in_production: 9,
            unwrap_in_production: 173,
            expect_in_production: 17,

            // ICE Severity breakdown
            ice_p0: 8,
            ice_p1: 5,
            ice_p2: 12,
            ice_p3: 15,
            ice_p4: 6,

            // ICE Resolution tracking
            ice_resolved: 0,
            ice_regression_tests: 0,

            // Gate 2: Legacy Removal
            legacy_modules: 84,
            legacy_ast_usage: 0,      // To be measured
            legacy_semantic_usage: 0, // To be measured
            legacy_mir_usage: 0,      // To be measured

            // Gate 3: Single Source of Truth
            duplicate_type_resolvers: 3,
            duplicate_keyword_handlers: 2,
            duplicate_builtin_handlers: 1,

            // Gate 4: Compiler Never Lies
            incorrect_errors: 0,
            incorrect_spans: 0,
            incorrect_suggestions: 0,

            // Gate 5: Certification
            certified_features: 7,
            total_features: 26,
            certification_percentage: (7.0 / 26.0) * 100.0,

            // Gate 6: Stability
            regressions: 0,
            new_warnings: 0,
            determinism_pass: true,
            cross_pipeline_pass: true,

            // Gate 7: Self Host Readiness
            parser_ready: true,
            semantic_ready: true,
            borrow_ready: true,
            llvm_ready: true,
            diagnostics_ready: true,
            packages_ready: false,
            macros_ready: false,

            // Overall metrics
            total_warnings: 0,
            total_tests: 689,
            passing_tests: 600,
            test_percentage: (600.0 / 689.0) * 100.0,
        }
    }

    /// Calculate overall health score (0-100)
    pub fn health_score(&self) -> f64 {
        let mut score = 100.0;

        // Gate 1: Zero ICE (weight: 25%)
        let ice_score = ((self.ice_count as f64) / 46.0) * 25.0;
        score -= ice_score;

        // Gate 2: Legacy Removal (weight: 20%)
        let legacy_score = ((self.legacy_modules as f64) / 84.0) * 20.0;
        score -= legacy_score;

        // Gate 5: Certification (weight: 15%)
        let cert_score = (100.0 - self.certification_percentage) * 0.15;
        score -= cert_score;

        // Gate 6: Stability (weight: 20%)
        if self.regressions > 0 {
            score -= 20.0;
        }
        if self.new_warnings > 0 {
            score -= 5.0;
        }
        if !self.determinism_pass {
            score -= 10.0;
        }

        // Gate 7: Self Host Readiness (weight: 10%)
        let ready_count = [
            self.parser_ready,
            self.semantic_ready,
            self.borrow_ready,
            self.llvm_ready,
            self.diagnostics_ready,
            self.packages_ready,
            self.macros_ready,
        ]
        .iter()
        .filter(|&&x| x)
        .count() as f64;
        let readiness_score = ((7.0 - ready_count) / 7.0) * 10.0;
        score -= readiness_score;

        // Overall tests (weight: 10%)
        let test_score = (100.0 - self.test_percentage) * 0.1;
        score -= test_score;

        score.max(0.0).min(100.0)
    }

    /// Calculate Compiler Confidence Index (weighted by component importance)
    pub fn confidence_index(&self) -> f64 {
        let mut score = 0.0;

        // Zero ICE (30% weight)
        let ice_progress = 1.0 - (self.ice_reachable as f64 / 11.0).min(1.0);
        score += ice_progress * 30.0;

        // Certification (20% weight)
        let cert_progress = self.certification_percentage / 100.0;
        score += cert_progress * 20.0;

        // Determinism (15% weight)
        let det_progress = if self.determinism_pass { 1.0 } else { 0.0 };
        score += det_progress * 15.0;

        // Diagnostics (10% weight) - Gate 4
        let diag_progress = if self.incorrect_errors == 0 && self.incorrect_spans == 0 {
            1.0
        } else {
            0.0
        };
        score += diag_progress * 10.0;

        // Legacy Removal (10% weight)
        let legacy_progress = 1.0 - (self.legacy_modules as f64 / 84.0).min(1.0);
        score += legacy_progress * 10.0;

        // Testing (10% weight)
        let test_progress = self.test_percentage / 100.0;
        score += test_progress * 10.0;

        // Documentation (5% weight) - based on invariants document
        let doc_progress = 1.0; // Invariants document created
        score += doc_progress * 5.0;

        score.min(100.0)
    }

    /// Get status for a metric
    pub fn metric_status(&self, current: usize, target: usize) -> &'static str {
        if current == 0 {
            "✅ PASS"
        } else if current <= target / 2 {
            "🟡 PROGRESS"
        } else {
            "🔴 FAIL"
        }
    }

    /// Generate KPI report as markdown
    pub fn generate_report(&self) -> String {
        let mut report = String::new();

        report.push_str("# Compiler Quality KPI Report\n\n");
        report.push_str(&format!("**Week:** {}\n", self.week));
        report.push_str(&format!("**Timestamp:** {}\n", self.timestamp));
        report.push_str(&format!("**Health Score:** {:.1}%\n", self.health_score()));
        report.push_str(&format!(
            "**Confidence Index:** {:.1}%\n\n",
            self.confidence_index()
        ));

        report.push_str("## Gate 1: Zero ICE\n\n");
        report.push_str("| Metric | Current | Target | Status |\n");
        report.push_str("|--------|---------|--------|--------|\n");
        report.push_str(&format!(
            "| ICE Count | {} | <30 | {} |\n",
            self.ice_count,
            if self.ice_count < 30 {
                "✅ PASS"
            } else {
                "🔴 FAIL"
            }
        ));
        report.push_str(&format!(
            "| panic! in Production | {} | <5 | {} |\n",
            self.panic_in_production,
            if self.panic_in_production < 5 {
                "✅ PASS"
            } else {
                "🔴 FAIL"
            }
        ));
        report.push_str(&format!(
            "| unwrap() in Production | {} | <120 | {} |\n",
            self.unwrap_in_production,
            if self.unwrap_in_production < 120 {
                "✅ PASS"
            } else {
                "🔴 FAIL"
            }
        ));
        report.push_str(&format!(
            "| expect() in Production | {} | 0 | {} |\n",
            self.expect_in_production,
            self.metric_status(self.expect_in_production, 0)
        ));

        report.push_str("\n### ICE Severity Breakdown\n\n");
        report.push_str("| Severity | Count | Priority |\n");
        report.push_str("|----------|-------|----------|\n");
        report.push_str(&format!(
            "| P0 (Critical - Compiler Crash) | {} | 🔴 IMMEDIATE |\n",
            self.ice_p0
        ));
        report.push_str(&format!(
            "| P1 (Wrong LLVM Output) | {} | 🔴 HIGH |\n",
            self.ice_p1
        ));
        report.push_str(&format!(
            "| P2 (Wrong Diagnostic) | {} | 🟡 MEDIUM |\n",
            self.ice_p2
        ));
        report.push_str(&format!(
            "| P3 (Impossible State) | {} | 🟡 MEDIUM |\n",
            self.ice_p3
        ));
        report.push_str(&format!(
            "| P4 (Developer Assertion) | {} | 🟢 LOW |\n",
            self.ice_p4
        ));

        report.push_str("\n### ICE Resolution Tracking\n\n");
        report.push_str("| Metric | Count |\n");
        report.push_str("|--------|-------|\n");
        report.push_str(&format!("| Reachable ICE | {} |\n", self.ice_reachable));
        report.push_str(&format!("| Internal Only ICE | {} |\n", self.ice_internal));
        report.push_str(&format!("| Resolved ICE | {} |\n", self.ice_resolved));
        report.push_str(&format!(
            "| Regression Tests Added | {} |\n",
            self.ice_regression_tests
        ));

        report.push_str("\n## Compiler Confidence Index\n\n");
        report.push_str("| Component | Weight | Progress | Contribution |\n");
        report.push_str("|-----------|--------|----------|--------------|\n");
        report.push_str(&format!(
            "| Zero ICE | 30% | {:.1}% | {:.1}% |\n",
            (1.0 - (self.ice_reachable as f64 / 11.0).min(1.0)) * 100.0,
            (1.0 - (self.ice_reachable as f64 / 11.0).min(1.0)) * 30.0
        ));
        report.push_str(&format!(
            "| Certification | 20% | {:.1}% | {:.1}% |\n",
            self.certification_percentage,
            self.certification_percentage * 0.2
        ));
        report.push_str(&format!(
            "| Determinism | 15% | {:.1}% | {:.1}% |\n",
            if self.determinism_pass { 100.0 } else { 0.0 },
            if self.determinism_pass { 15.0 } else { 0.0 }
        ));
        report.push_str(&format!(
            "| Diagnostics | 10% | {:.1}% | {:.1}% |\n",
            if self.incorrect_errors == 0 && self.incorrect_spans == 0 {
                100.0
            } else {
                0.0
            },
            if self.incorrect_errors == 0 && self.incorrect_spans == 0 {
                10.0
            } else {
                0.0
            }
        ));
        report.push_str(&format!(
            "| Legacy Removal | 10% | {:.1}% | {:.1}% |\n",
            (1.0 - (self.legacy_modules as f64 / 84.0).min(1.0)) * 100.0,
            (1.0 - (self.legacy_modules as f64 / 84.0).min(1.0)) * 10.0
        ));
        report.push_str(&format!(
            "| Testing | 10% | {:.1}% | {:.1}% |\n",
            self.test_percentage,
            self.test_percentage * 0.1
        ));
        report.push_str(&format!("| Documentation | 5% | 100% | 5.0% |\n"));
        report.push_str(&format!(
            "| **Total** | **100%** | **{:.1}%** | |\n\n",
            self.confidence_index()
        ));

        report.push_str("\n## Gate 2: Legacy Removal\n\n");
        report.push_str("| Metric | Current | Target | Status |\n");
        report.push_str("|--------|---------|--------|--------|\n");
        report.push_str(&format!(
            "| Legacy Modules | {} | 0 | {} |\n",
            self.legacy_modules,
            self.metric_status(self.legacy_modules, 0)
        ));

        report.push_str("\n## Gate 3: Single Source of Truth\n\n");
        report.push_str("| Metric | Current | Target | Status |\n");
        report.push_str("|--------|---------|--------|--------|\n");
        report.push_str(&format!(
            "| Duplicate Type Resolvers | {} | 0 | {} |\n",
            self.duplicate_type_resolvers,
            self.metric_status(self.duplicate_type_resolvers, 0)
        ));
        report.push_str(&format!(
            "| Duplicate Keyword Handlers | {} | 0 | {} |\n",
            self.duplicate_keyword_handlers,
            self.metric_status(self.duplicate_keyword_handlers, 0)
        ));

        report.push_str("\n## Gate 4: Compiler Never Lies\n\n");
        report.push_str("| Metric | Current | Target | Status |\n");
        report.push_str("|--------|---------|--------|--------|\n");
        report.push_str(&format!(
            "| Incorrect Errors | {} | 0 | {} |\n",
            self.incorrect_errors,
            self.metric_status(self.incorrect_errors, 0)
        ));
        report.push_str(&format!(
            "| Incorrect Spans | {} | 0 | {} |\n",
            self.incorrect_spans,
            self.metric_status(self.incorrect_spans, 0)
        ));

        report.push_str("\n## Gate 5: Certification\n\n");
        report.push_str("| Metric | Current | Target | Status |\n");
        report.push_str("|--------|---------|--------|--------|\n");
        report.push_str(&format!(
            "| Certified Features | {}/{} | 26/26 | {} |\n",
            self.certified_features,
            self.total_features,
            if self.certified_features == self.total_features {
                "✅ PASS"
            } else {
                "🟡 PROGRESS"
            }
        ));
        report.push_str(&format!(
            "| Certification Percentage | {:.1}% | 100% | {} |\n",
            self.certification_percentage,
            if self.certification_percentage >= 100.0 {
                "✅ PASS"
            } else {
                "🟡 PROGRESS"
            }
        ));

        report.push_str("\n## Gate 6: Stability\n\n");
        report.push_str("| Metric | Current | Target | Status |\n");
        report.push_str("|--------|---------|--------|--------|\n");
        report.push_str(&format!(
            "| Regressions | {} | 0 | {} |\n",
            self.regressions,
            self.metric_status(self.regressions, 0)
        ));
        report.push_str(&format!(
            "| New Warnings | {} | 0 | {} |\n",
            self.new_warnings,
            self.metric_status(self.new_warnings, 0)
        ));
        report.push_str(&format!(
            "| Determinism | {} | PASS | {} |\n",
            if self.determinism_pass {
                "PASS"
            } else {
                "FAIL"
            },
            if self.determinism_pass {
                "✅ PASS"
            } else {
                "🔴 FAIL"
            }
        ));

        report.push_str("\n## Gate 7: Self Host Readiness\n\n");
        report.push_str("| Component | Status |\n");
        report.push_str("|-----------|--------|\n");
        report.push_str(&format!(
            "| Parser | {} |\n",
            if self.parser_ready { "✅" } else { "❌" }
        ));
        report.push_str(&format!(
            "| Semantic | {} |\n",
            if self.semantic_ready { "✅" } else { "❌" }
        ));
        report.push_str(&format!(
            "| Borrow Checker | {} |\n",
            if self.borrow_ready { "✅" } else { "❌" }
        ));
        report.push_str(&format!(
            "| LLVM | {} |\n",
            if self.llvm_ready { "✅" } else { "❌" }
        ));
        report.push_str(&format!(
            "| Diagnostics | {} |\n",
            if self.diagnostics_ready { "✅" } else { "❌" }
        ));
        report.push_str(&format!(
            "| Packages | {} |\n",
            if self.packages_ready { "✅" } else { "❌" }
        ));
        report.push_str(&format!(
            "| Macros | {} |\n",
            if self.macros_ready { "✅" } else { "❌" }
        ));

        report.push_str("\n## Overall Metrics\n\n");
        report.push_str("| Metric | Current | Target | Status |\n");
        report.push_str("|--------|---------|--------|--------|\n");
        report.push_str(&format!(
            "| Total Warnings | {} | 0 | {} |\n",
            self.total_warnings,
            self.metric_status(self.total_warnings, 0)
        ));
        report.push_str(&format!(
            "| Tests | {}/{} ({:.1}%) | 100% | {} |\n",
            self.passing_tests,
            self.total_tests,
            self.test_percentage,
            if self.test_percentage >= 100.0 {
                "✅ PASS"
            } else {
                "🟡 PROGRESS"
            }
        ));

        report
    }

    /// Save KPI report to file
    pub fn save(&self, path: &PathBuf) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed to serialize KPI: {}", e))?;
        fs::write(path, json).map_err(|e| format!("Failed to write KPI file: {}", e))?;
        Ok(())
    }

    /// Load KPI report from file
    pub fn load(path: &PathBuf) -> Result<Self, String> {
        let json =
            fs::read_to_string(path).map_err(|e| format!("Failed to read KPI file: {}", e))?;
        serde_json::from_str(&json).map_err(|e| format!("Failed to deserialize KPI: {}", e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_kpi_creation() {
        let kpi = CompilerKPI::new(1);

        assert_eq!(kpi.week, 1);
        assert_eq!(kpi.ice_count, 46);
        assert_eq!(kpi.panic_in_production, 9);
    }

    #[test]
    fn test_health_score() {
        let kpi = CompilerKPI::new(1);
        let score = kpi.health_score();

        assert!(score >= 0.0);
        assert!(score <= 100.0);
    }

    #[test]
    fn test_metric_status() {
        let kpi = CompilerKPI::new(1);

        assert_eq!(kpi.metric_status(0, 0), "✅ PASS");
        assert_eq!(kpi.metric_status(10, 20), "🟡 PROGRESS");
        assert_eq!(kpi.metric_status(15, 20), "🔴 FAIL");
    }

    #[test]
    fn test_report_generation() {
        let kpi = CompilerKPI::new(1);
        let report = kpi.generate_report();

        assert!(report.contains("Compiler Quality KPI Report"));
        assert!(report.contains("Gate 1: Zero ICE"));
        assert!(report.contains("Gate 2: Legacy Removal"));
        assert!(report.contains("Health Score"));
    }

    #[test]
    fn test_generate_and_save_kpi() {
        let kpi = CompilerKPI::new(1);

        // Generate markdown report
        let report = kpi.generate_report();
        println!("{}", report);

        // Write test outputs to a temporary directory, never to tracked files.
        let out_dir = std::env::temp_dir().join(format!(
            "shahin_kpi_test_{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&out_dir).unwrap();

        // Save JSON report
        let json_path = out_dir.join("compiler_kpi_week1.json");
        let result = kpi.save(&json_path);
        assert!(result.is_ok());

        // Save markdown report
        let md_path = out_dir.join("compiler_kpi_week1.md");
        let result = std::fs::write(&md_path, report);
        assert!(result.is_ok());

        println!("\nKPI report saved to: {}", json_path.display());
        println!("Markdown report saved to: {}", md_path.display());

        let _ = std::fs::remove_dir_all(&out_dir);
    }
}
