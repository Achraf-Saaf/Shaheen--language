// T2.4: Panic/Unwrap/Expect Classification
// Classify all unwrap/expect/panic by category for systematic replacement

use std::collections::HashMap;
use std::path::PathBuf;

/// Classification category for panic sites
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PanicCategory {
    /// Test code - leave as is
    Tests,
    /// CLI entry points - replace with user-friendly error
    CLI,
    /// Parser stage - replace with diagnostic
    Parser,
    /// Semantic analysis stage - replace with diagnostic
    Semantic,
    /// MIR stage - replace with diagnostic
    MIR,
    /// LLVM/backend stage - replace with diagnostic
    LLVM,
    /// True invariants - keep as panic but add ICE ID
    Invariants,
    /// Arena/Intern system - replace with diagnostic
    Arena,
    /// Other/Unknown
    Other,
}

/// Action to take for each category
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PanicAction {
    /// Leave unchanged (tests, true invariants)
    LeaveAsIs,
    /// Replace with user-facing error message
    ReplaceWithError,
    /// Replace with structured ICE
    ReplaceWithICE,
    /// Replace with diagnostic
    ReplaceWithDiagnostic,
}

/// Classified panic site
#[derive(Debug, Clone)]
pub struct ClassifiedPanic {
    pub file: PathBuf,
    pub line: usize,
    pub panic_type: PanicType,
    pub category: PanicCategory,
    pub action: PanicAction,
    pub reason: String,
}

/// Type of panic
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanicType {
    Unwrap,
    Expect,
    Panic,
    Unreachable,
    Todo,
}

impl PanicCategory {
    /// Get the recommended action for this category
    pub fn recommended_action(self) -> PanicAction {
        match self {
            PanicCategory::Tests => PanicAction::LeaveAsIs,
            PanicCategory::CLI => PanicAction::ReplaceWithError,
            PanicCategory::Parser => PanicAction::ReplaceWithDiagnostic,
            PanicCategory::Semantic => PanicAction::ReplaceWithDiagnostic,
            PanicCategory::MIR => PanicAction::ReplaceWithDiagnostic,
            PanicCategory::LLVM => PanicAction::ReplaceWithDiagnostic,
            PanicCategory::Invariants => PanicAction::ReplaceWithICE,
            PanicCategory::Arena => PanicAction::ReplaceWithDiagnostic,
            PanicCategory::Other => PanicAction::ReplaceWithICE,
        }
    }

    /// Get description for this category
    pub fn description(self) -> &'static str {
        match self {
            PanicCategory::Tests => "Test code - leave unchanged",
            PanicCategory::CLI => "CLI entry points - replace with user-friendly error",
            PanicCategory::Parser => "Parser stage - replace with diagnostic",
            PanicCategory::Semantic => "Semantic analysis - replace with diagnostic",
            PanicCategory::MIR => "MIR stage - replace with diagnostic",
            PanicCategory::LLVM => "LLVM/backend - replace with diagnostic",
            PanicCategory::Invariants => "True invariants - keep as panic with ICE ID",
            PanicCategory::Arena => "Arena/Intern system - replace with diagnostic",
            PanicCategory::Other => "Other/Unknown - replace with ICE",
        }
    }
}

/// Panic classifier
pub struct PanicClassifier {
    /// File-based classification rules
    file_rules: HashMap<String, PanicCategory>,
}

impl PanicClassifier {
    /// Create a new classifier with default rules
    pub fn new() -> Self {
        let mut file_rules = HashMap::new();

        // Test files
        file_rules.insert("tests/".to_string(), PanicCategory::Tests);
        file_rules.insert("integration_tests.rs".to_string(), PanicCategory::Tests);
        file_rules.insert("diagnostic_tests.rs".to_string(), PanicCategory::Tests);

        // CLI
        file_rules.insert("main.rs".to_string(), PanicCategory::CLI);
        file_rules.insert("bin/".to_string(), PanicCategory::CLI);

        // Parser
        file_rules.insert("parser.rs".to_string(), PanicCategory::Parser);

        // Semantic
        file_rules.insert("semantic.rs".to_string(), PanicCategory::Semantic);
        file_rules.insert("semantic_arena.rs".to_string(), PanicCategory::Semantic);

        // MIR
        file_rules.insert("mir.rs".to_string(), PanicCategory::MIR);
        file_rules.insert("mir_".to_string(), PanicCategory::MIR);

        // LLVM
        file_rules.insert("mir_to_ir.rs".to_string(), PanicCategory::LLVM);

        // Arena
        file_rules.insert("arena.rs".to_string(), PanicCategory::Arena);
        file_rules.insert("intern.rs".to_string(), PanicCategory::Arena);
        file_rules.insert("ast_arena.rs".to_string(), PanicCategory::Arena);

        PanicClassifier { file_rules }
    }

    /// Classify a panic site based on file path
    pub fn classify_by_file(&self, file: &PathBuf) -> PanicCategory {
        let file_str = file.to_string_lossy();

        for (pattern, category) in &self.file_rules {
            if file_str.contains(pattern) {
                return *category;
            }
        }

        // Default to Other for unknown files
        PanicCategory::Other
    }

    /// Generate classification report
    pub fn generate_report(&self, classified: &[ClassifiedPanic]) -> String {
        let mut report = String::new();

        report.push_str("=== Panic Classification Report ===\n\n");

        // Count by category
        let mut counts: HashMap<PanicCategory, usize> = HashMap::new();
        for panic in classified {
            *counts.entry(panic.category).or_insert(0) += 1;
        }

        report.push_str("--- Summary by Category ---\n");
        for category in [
            PanicCategory::Tests,
            PanicCategory::CLI,
            PanicCategory::Parser,
            PanicCategory::Semantic,
            PanicCategory::MIR,
            PanicCategory::LLVM,
            PanicCategory::Arena,
            PanicCategory::Invariants,
            PanicCategory::Other,
        ] {
            let count = counts.get(&category).unwrap_or(&0);
            report.push_str(&format!(
                "{}: {} ({})\n",
                format!("{:?}", category),
                count,
                category.description()
            ));
        }

        report.push_str(&format!("\nTotal: {}\n", classified.len()));

        // Count by action
        let mut action_counts: HashMap<PanicAction, usize> = HashMap::new();
        for panic in classified {
            *action_counts.entry(panic.action).or_insert(0) += 1;
        }

        report.push_str("\n--- Recommended Actions ---\n");
        for action in [
            PanicAction::LeaveAsIs,
            PanicAction::ReplaceWithError,
            PanicAction::ReplaceWithICE,
            PanicAction::ReplaceWithDiagnostic,
        ] {
            let count = action_counts.get(&action).unwrap_or(&0);
            report.push_str(&format!("{:?}: {}\n", action, count));
        }

        report.push_str("\n=============================\n");

        report
    }
}

impl Default for PanicClassifier {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_classification_rules() {
        let classifier = PanicClassifier::new();

        // Test file
        let test_file = PathBuf::from("tests/simple_test.rs");
        assert_eq!(
            classifier.classify_by_file(&test_file),
            PanicCategory::Tests
        );

        // Parser
        let parser_file = PathBuf::from("src/parser.rs");
        assert_eq!(
            classifier.classify_by_file(&parser_file),
            PanicCategory::Parser
        );

        // CLI
        let cli_file = PathBuf::from("src/main.rs");
        assert_eq!(classifier.classify_by_file(&cli_file), PanicCategory::CLI);

        // Unknown
        let unknown_file = PathBuf::from("src/unknown.rs");
        assert_eq!(
            classifier.classify_by_file(&unknown_file),
            PanicCategory::Other
        );
    }

    #[test]
    fn test_recommended_actions() {
        assert_eq!(
            PanicCategory::Tests.recommended_action(),
            PanicAction::LeaveAsIs
        );
        assert_eq!(
            PanicCategory::CLI.recommended_action(),
            PanicAction::ReplaceWithError
        );
        assert_eq!(
            PanicCategory::Parser.recommended_action(),
            PanicAction::ReplaceWithDiagnostic
        );
        assert_eq!(
            PanicCategory::Invariants.recommended_action(),
            PanicAction::ReplaceWithICE
        );
    }

    #[test]
    fn test_report_generation() {
        let classifier = PanicClassifier::new();

        let classified = vec![
            ClassifiedPanic {
                file: PathBuf::from("tests/test.rs"),
                line: 10,
                panic_type: PanicType::Unwrap,
                category: PanicCategory::Tests,
                action: PanicAction::LeaveAsIs,
                reason: "Test code".to_string(),
            },
            ClassifiedPanic {
                file: PathBuf::from("src/parser.rs"),
                line: 20,
                panic_type: PanicType::Expect,
                category: PanicCategory::Parser,
                action: PanicAction::ReplaceWithDiagnostic,
                reason: "Parser invariant".to_string(),
            },
        ];

        let report = classifier.generate_report(&classified);

        assert!(report.contains("Panic Classification Report"));
        assert!(report.contains("Tests: 1"));
        assert!(report.contains("Parser: 1"));
        assert!(report.contains("Total: 2"));
    }
}
