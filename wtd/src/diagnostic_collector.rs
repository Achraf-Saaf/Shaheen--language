// ═══════════════════════════════════════════════════════════════════════
// Shahin Diagnostics Engine - Collector
// Collects diagnostics from all compiler stages
// ═══════════════════════════════════════════════════════════════════════

use crate::diagnostic::{Diagnostic, DiagnosticCategory, Severity};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

// ═══════════════════════════════════════════════════════════════════════
// Diagnostic Collector
// ═══════════════════════════════════════════════════════════════════════

#[derive(Clone, Debug)]
pub struct DiagnosticCollector {
    diagnostics: Vec<Diagnostic>,
    /// A fatal diagnostic marks a compiler-invariant violation that `--force`
    /// must not override (e.g. a store into an unaddressable place reaching
    /// lowering). Normal errors stay overridable so the escape hatch keeps
    /// working for development.
    fatal: bool,
    file_sources: Arc<Mutex<HashMap<usize, String>>>,
    file_names: Arc<Mutex<HashMap<usize, String>>>,
    next_file_id: Arc<Mutex<usize>>,
}

impl DiagnosticCollector {
    pub fn new() -> Self {
        Self {
            diagnostics: Vec::new(),
            fatal: false,
            file_sources: Arc::new(Mutex::new(HashMap::new())),
            file_names: Arc::new(Mutex::new(HashMap::new())),
            next_file_id: Arc::new(Mutex::new(0)),
        }
    }

    /// Register a file source for diagnostics
    pub fn register_file(&self, source: String, filename: String) -> usize {
        let mut file_sources = self.file_sources.lock().unwrap();
        let mut file_names = self.file_names.lock().unwrap();
        let mut next_file_id = self.next_file_id.lock().unwrap();

        let file_id = *next_file_id;
        *next_file_id += 1;

        file_sources.insert(file_id, source);
        file_names.insert(file_id, filename);

        file_id
    }

    /// Emit a diagnostic
    pub fn emit(&mut self, diagnostic: Diagnostic) {
        self.diagnostics.push(diagnostic);
    }

    /// Merge another collector's diagnostics into this one (transfers all diagnostics)
    pub fn extend(&mut self, other: &mut DiagnosticCollector) {
        self.diagnostics.append(&mut other.diagnostics);
        self.fatal |= other.fatal;
    }

    /// Emit a diagnostic that must stop the build even under `--force`.
    pub fn emit_fatal(&mut self, diagnostic: Diagnostic) {
        self.fatal = true;
        self.diagnostics.push(diagnostic);
    }

    /// Mark the collected diagnostics as non-overridable.
    pub fn mark_fatal(&mut self) {
        self.fatal = true;
    }

    /// True when a diagnostic was emitted that `--force` must not override.
    pub fn has_fatal(&self) -> bool {
        self.fatal
    }

    /// Emit a diagnostic from a builder
    pub fn emit_builder(&mut self, builder: crate::diagnostic::DiagnosticBuilder) {
        self.emit(builder.build());
    }

    /// Get all diagnostics
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Get mutable access to all diagnostics
    pub fn diagnostics_mut(&mut self) -> &mut [Diagnostic] {
        &mut self.diagnostics
    }

    /// Get diagnostics by severity
    pub fn diagnostics_by_severity(&self, severity: Severity) -> Vec<&Diagnostic> {
        self.diagnostics
            .iter()
            .filter(|d| d.severity == severity)
            .collect()
    }

    /// Get diagnostics by category
    pub fn diagnostics_by_category(&self, category: DiagnosticCategory) -> Vec<&Diagnostic> {
        self.diagnostics
            .iter()
            .filter(|d| d.category == category)
            .collect()
    }

    /// Check if there are any errors
    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error)
    }

    /// Check if there are any warnings
    pub fn has_warnings(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|d| d.severity == Severity::Warning)
    }

    /// Get error count
    pub fn error_count(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .count()
    }

    /// Get warning count
    pub fn warning_count(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Warning)
            .count()
    }

    /// Clear all diagnostics
    pub fn clear(&mut self) {
        self.diagnostics.clear();
        self.fatal = false;
    }

    /// Get file source by ID
    pub fn get_file_source(&self, file_id: usize) -> Option<String> {
        let file_sources = self.file_sources.lock().unwrap();
        file_sources.get(&file_id).cloned()
    }

    /// Get file name by ID
    pub fn get_file_name(&self, file_id: usize) -> Option<String> {
        let file_names = self.file_names.lock().unwrap();
        file_names.get(&file_id).cloned()
    }

    /// Get all file names
    pub fn get_all_file_names(&self) -> Vec<(usize, String)> {
        let file_names = self.file_names.lock().unwrap();
        file_names
            .iter()
            .map(|(id, name)| (*id, name.clone()))
            .collect()
    }

    /// Check if there are any diagnostics
    pub fn is_empty(&self) -> bool {
        self.diagnostics.is_empty()
    }

    /// Number of diagnostics
    pub fn len(&self) -> usize {
        self.diagnostics.len()
    }

    /// Push a string as a diagnostic message (used by legacy code transitioning to DiagnosticCollector)
    pub fn push_message(&mut self, message: String) {
        self.diagnostics.push(Diagnostic {
            code: crate::diagnostic::ErrorCode::new(
                0,
                crate::diagnostic::DiagnosticCategory::Parser,
            ),
            severity: Severity::Error,
            message,
            primary_span: None,
            labels: Vec::new(),
            notes: Vec::new(),
            suggestions: Vec::new(),
            category: crate::diagnostic::DiagnosticCategory::Parser,
            file_id: None,
        });
    }
}

impl Default for DiagnosticCollector {
    fn default() -> Self {
        Self::new()
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Diagnostic Emitter Trait
// ═══════════════════════════════════════════════════════════════════════

pub trait DiagnosticEmitter {
    fn emit(&mut self, diagnostic: Diagnostic);
    fn emit_builder(&mut self, builder: crate::diagnostic::DiagnosticBuilder);
}

impl DiagnosticEmitter for DiagnosticCollector {
    fn emit(&mut self, diagnostic: Diagnostic) {
        self.emit(diagnostic);
    }

    fn emit_builder(&mut self, builder: crate::diagnostic::DiagnosticBuilder) {
        self.emit_builder(builder);
    }
}

// ═══════════════════════════════════════════════════════════════════════
// Diagnostic Filter
// ═══════════════════════════════════════════════════════════════════════

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagnosticFilter {
    Allow(DiagnosticCategory),
    Warn(DiagnosticCategory),
    Deny(DiagnosticCategory),
}

pub struct DiagnosticFilterConfig {
    filters: Vec<DiagnosticFilter>,
}

impl DiagnosticFilterConfig {
    pub fn new() -> Self {
        Self {
            filters: Vec::new(),
        }
    }

    pub fn add_filter(&mut self, filter: DiagnosticFilter) {
        self.filters.push(filter);
    }

    pub fn should_emit(&self, diagnostic: &Diagnostic) -> bool {
        let category = diagnostic.category;
        let severity = diagnostic.severity;

        for filter in &self.filters {
            match filter {
                DiagnosticFilter::Allow(cat) if *cat == category => return true,
                DiagnosticFilter::Deny(cat) if *cat == category => return false,
                DiagnosticFilter::Warn(cat) if *cat == category => {
                    return severity != Severity::Error;
                }
                _ => {}
            }
        }

        // Default: emit everything
        true
    }
}

impl Default for DiagnosticFilterConfig {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostic::error_codes;

    #[test]
    fn test_collector_emit() {
        let mut collector = DiagnosticCollector::new();
        let diagnostic = Diagnostic::new(error_codes::SEM_UNDEFINED_VARIABLE, "test");
        collector.emit(diagnostic);
        assert_eq!(collector.diagnostics().len(), 1);
    }

    #[test]
    fn test_collector_has_errors() {
        let mut collector = DiagnosticCollector::new();
        collector.emit(Diagnostic::new(
            error_codes::SEM_UNDEFINED_VARIABLE,
            "error",
        ));
        assert!(collector.has_errors());
        assert_eq!(collector.error_count(), 1);
    }

    #[test]
    fn test_collector_register_file() {
        let collector = DiagnosticCollector::new();
        let file_id = collector.register_file("source".to_string(), "test.sha".to_string());
        assert_eq!(file_id, 0);
        assert_eq!(
            collector.get_file_source(file_id),
            Some("source".to_string())
        );
        assert_eq!(
            collector.get_file_name(file_id),
            Some("test.sha".to_string())
        );
    }

    #[test]
    fn test_filter_config() {
        let mut config = DiagnosticFilterConfig::new();
        config.add_filter(DiagnosticFilter::Deny(DiagnosticCategory::Lint));

        let lint_diag = Diagnostic::new(error_codes::LINT_UNUSED_VARIABLE, "unused");
        let sem_diag = Diagnostic::new(error_codes::SEM_UNDEFINED_VARIABLE, "undefined");

        assert!(!config.should_emit(&lint_diag));
        assert!(config.should_emit(&sem_diag));
    }
}
