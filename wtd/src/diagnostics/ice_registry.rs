// ICE Registry - Live tracking of Internal Compiler Errors
// Severity-based classification and resolution tracking

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// ICE Severity Levels
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IceSeverity {
    /// P0: Compiler crash (user-reachable)
    P0,
    /// P1: Wrong LLVM output
    P1,
    /// P2: Wrong diagnostic/error message
    P2,
    /// P3: Impossible state (internal invariant violation)
    P3,
    /// P4: Developer assertion (internal only)
    P4,
}

/// ICE Category
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IceCategory {
    /// Category A: User-reachable (e.g., parse → unwrap → panic)
    UserReachable,
    /// Category B: Source file reachable (e.g., Semantic → expect)
    SourceReachable,
    /// Category C: Internal compiler bugs only (e.g., Arena corruption)
    InternalOnly,
    /// Category D: Test code only
    TestOnly,
}

/// ICE Status
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum IceStatus {
    Open,
    InProgress,
    Resolved,
    Deferred,
}

/// ICE Entry in the registry
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IceEntry {
    /// ICE ID (e.g., ICE-001)
    pub id: String,
    /// ICE Code from codes.rs
    pub code: String,
    /// Description
    pub description: String,
    /// Severity level
    pub severity: IceSeverity,
    /// Category
    pub category: IceCategory,
    /// File location
    pub file: String,
    /// Line number
    pub line: usize,
    /// Current status
    pub status: IceStatus,
    /// Resolution commit hash
    pub resolved_commit: Option<String>,
    /// Resolution week
    pub resolved_week: Option<usize>,
    /// Regression test added
    pub regression_test: bool,
    /// Notes
    pub notes: String,
}

impl IceEntry {
    pub fn new(
        id: String,
        code: String,
        description: String,
        severity: IceSeverity,
        category: IceCategory,
        file: String,
        line: usize,
    ) -> Self {
        IceEntry {
            id,
            code,
            description,
            severity,
            category,
            file,
            line,
            status: IceStatus::Open,
            resolved_commit: None,
            resolved_week: None,
            regression_test: false,
            notes: String::new(),
        }
    }
    
    /// Check if this ICE is reachable by users
    pub fn is_reachable(&self) -> bool {
        matches!(self.category, IceCategory::UserReachable | IceCategory::SourceReachable)
    }
    
    /// Check if this is a P0 (critical) ICE
    pub fn is_critical(&self) -> bool {
        self.severity == IceSeverity::P0
    }
}

/// ICE Registry
pub struct IceRegistry {
    entries: HashMap<String, IceEntry>,
    #[allow(dead_code)]
    next_id: usize,
}

impl IceRegistry {
    /// Create a new ICE registry
    pub fn new() -> Self {
        IceRegistry {
            entries: HashMap::new(),
            next_id: 1,
        }
    }
    
    /// Register a new ICE
    pub fn register(&mut self, entry: IceEntry) {
        let id = entry.id.clone();
        self.entries.insert(id, entry);
    }
    
    /// Get an ICE entry by ID
    pub fn get(&self, id: &str) -> Option<&IceEntry> {
        self.entries.get(id)
    }
    
    /// Get mutable reference to an ICE entry
    pub fn get_mut(&mut self, id: &str) -> Option<&mut IceEntry> {
        self.entries.get_mut(id)
    }
    
    /// Mark an ICE as resolved
    pub fn resolve(&mut self, id: &str, commit: String, week: usize) -> Result<(), String> {
        let entry = self.entries.get_mut(id)
            .ok_or_else(|| format!("ICE {} not found", id))?;
        entry.status = IceStatus::Resolved;
        entry.resolved_commit = Some(commit);
        entry.resolved_week = Some(week);
        Ok(())
    }
    
    /// Mark an ICE as having regression test
    pub fn add_regression_test(&mut self, id: &str) -> Result<(), String> {
        let entry = self.entries.get_mut(id)
            .ok_or_else(|| format!("ICE {} not found", id))?;
        entry.regression_test = true;
        Ok(())
    }
    
    /// Get all ICE entries
    pub fn all(&self) -> Vec<&IceEntry> {
        self.entries.values().collect()
    }
    
    /// Get ICE entries by severity
    pub fn by_severity(&self, severity: IceSeverity) -> Vec<&IceEntry> {
        self.entries.values()
            .filter(|e| e.severity == severity)
            .collect()
    }
    
    /// Get ICE entries by category
    pub fn by_category(&self, category: IceCategory) -> Vec<&IceEntry> {
        self.entries.values()
            .filter(|e| e.category == category)
            .collect()
    }
    
    /// Get reachable ICE entries
    pub fn reachable(&self) -> Vec<&IceEntry> {
        self.entries.values()
            .filter(|e| e.is_reachable())
            .collect()
    }
    
    /// Get internal-only ICE entries
    pub fn internal_only(&self) -> Vec<&IceEntry> {
        self.entries.values()
            .filter(|e| e.category == IceCategory::InternalOnly)
            .collect()
    }
    
    /// Get open ICE entries
    pub fn open(&self) -> Vec<&IceEntry> {
        self.entries.values()
            .filter(|e| e.status == IceStatus::Open)
            .collect()
    }
    
    /// Get resolved ICE entries
    pub fn resolved(&self) -> Vec<&IceEntry> {
        self.entries.values()
            .filter(|e| e.status == IceStatus::Resolved)
            .collect()
    }
    
    /// Generate statistics
    pub fn statistics(&self) -> IceStatistics {
        let total = self.entries.len();
        let reachable = self.reachable().len();
        let internal = self.internal_only().len();
        let open = self.open().len();
        let resolved = self.resolved().len();
        let p0 = self.by_severity(IceSeverity::P0).len();
        let p1 = self.by_severity(IceSeverity::P1).len();
        let p2 = self.by_severity(IceSeverity::P2).len();
        let p3 = self.by_severity(IceSeverity::P3).len();
        let p4 = self.by_severity(IceSeverity::P4).len();
        
        let regression_tests = self.entries.values()
            .filter(|e| e.regression_test)
            .count();
        
        IceStatistics {
            total,
            reachable,
            internal,
            open,
            resolved,
            p0,
            p1,
            p2,
            p3,
            p4,
            regression_tests,
        }
    }
    
    /// Generate report
    pub fn generate_report(&self) -> String {
        let stats = self.statistics();
        let mut report = String::new();
        
        report.push_str("# ICE Registry Report\n\n");
        report.push_str("## Summary\n\n");
        report.push_str("| Metric | Count |\n");
        report.push_str("|--------|-------|\n");
        report.push_str(&format!("| Total ICE | {} |\n", stats.total));
        report.push_str(&format!("| Reachable ICE | {} |\n", stats.reachable));
        report.push_str(&format!("| Internal Only | {} |\n", stats.internal));
        report.push_str(&format!("| Open | {} |\n", stats.open));
        report.push_str(&format!("| Resolved | {} |\n", stats.resolved));
        report.push_str(&format!("| Regression Tests | {} |\n", stats.regression_tests));
        
        report.push_str("\n## Severity Breakdown\n\n");
        report.push_str("| Severity | Count |\n");
        report.push_str("|----------|-------|\n");
        report.push_str(&format!("| P0 (Critical) | {} |\n", stats.p0));
        report.push_str(&format!("| P1 (Wrong LLVM) | {} |\n", stats.p1));
        report.push_str(&format!("| P2 (Wrong Diagnostic) | {} |\n", stats.p2));
        report.push_str(&format!("| P3 (Impossible State) | {} |\n", stats.p3));
        report.push_str(&format!("| P4 (Developer Assertion) | {} |\n", stats.p4));
        
        report.push_str("\n## P0 Critical ICE (User Reachable)\n\n");
        let p0_reachable = self.entries.values()
            .filter(|e| e.severity == IceSeverity::P0 && e.is_reachable());
        
        for entry in p0_reachable {
            report.push_str(&format!("### {}\n", entry.id));
            report.push_str(&format!("- **Code:** {}\n", entry.code));
            report.push_str(&format!("- **Description:** {}\n", entry.description));
            report.push_str(&format!("- **File:** {}:{}\n", entry.file, entry.line));
            report.push_str(&format!("- **Status:** {:?}\n", entry.status));
            report.push_str(&format!("- **Regression Test:** {}\n", if entry.regression_test { "✅" } else { "❌" }));
            report.push_str("\n");
        }
        
        report
    }
    
    /// Save registry to file
    pub fn save(&self, path: &PathBuf) -> Result<(), String> {
        let json = serde_json::to_string_pretty(&self.entries)
            .map_err(|e| format!("Failed to serialize registry: {}", e))?;
        std::fs::write(path, json)
            .map_err(|e| format!("Failed to write registry file: {}", e))?;
        Ok(())
    }
    
    /// Load registry from file
    pub fn load(path: &PathBuf) -> Result<Self, String> {
        let json = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed to read registry file: {}", e))?;
        let entries: HashMap<String, IceEntry> = serde_json::from_str(&json)
            .map_err(|e| format!("Failed to deserialize registry: {}", e))?;
        
        let next_id = entries.len() + 1;
        
        Ok(IceRegistry { entries, next_id })
    }
}

impl Default for IceRegistry {
    fn default() -> Self {
        Self::new()
    }
}

/// Populate the registry with all known ICEs
pub fn all_known_ices() -> Vec<IceEntry> {
    vec![
        // === Parser ===
        IceEntry::new(
            "ICE-023".to_string(),
            "INV-P1".to_string(),
            "struct literal invariant".to_string(),
            IceSeverity::P3,
            IceCategory::InternalOnly,
            "src/parser.rs".to_string(),
            959,
        ),

        // === Converter ===
        IceEntry::new(
            "ICE-020".to_string(),
            "INV-C1".to_string(),
            "ExpressionStatement without expression".to_string(),
            IceSeverity::P3,
            IceCategory::InternalOnly,
            "src/convert.rs".to_string(),
            33,
        ),
        IceEntry::new(
            "ICE-021".to_string(),
            "INV-C2".to_string(),
            "Unknown statement type in converter".to_string(),
            IceSeverity::P3,
            IceCategory::InternalOnly,
            "src/convert.rs".to_string(),
            156,
        ),
        IceEntry::new(
            "ICE-022".to_string(),
            "INV-C3".to_string(),
            "Unknown expression type in converter".to_string(),
            IceSeverity::P3,
            IceCategory::InternalOnly,
            "src/convert.rs".to_string(),
            329,
        ),

        // === Semantic ===
        IceEntry::new(
            "ICE-019".to_string(),
            "INV-S2".to_string(),
            "Scope stack empty".to_string(),
            IceSeverity::P3,
            IceCategory::InternalOnly,
            "src/semantic.rs".to_string(),
            2099,
        ),

        // === MIR ===
        IceEntry::new(
            "ICE-024".to_string(),
            "INV-M1".to_string(),
            "Block not found in function".to_string(),
            IceSeverity::P3,
            IceCategory::InternalOnly,
            "src/mir.rs".to_string(),
            626,
        ),
        IceEntry::new(
            "ICE-025".to_string(),
            "INV-M2".to_string(),
            "StructLiteral downcast failed".to_string(),
            IceSeverity::P3,
            IceCategory::InternalOnly,
            "src/ast_to_mir.rs".to_string(),
            2042,
        ),
        IceEntry::new(
            "ICE-026".to_string(),
            "INV-M3".to_string(),
            "Generic return type parse".to_string(),
            IceSeverity::P3,
            IceCategory::InternalOnly,
            "src/ast_to_mir.rs".to_string(),
            2382,
        ),
        IceEntry::new(
            "ICE-027".to_string(),
            "INV-M4".to_string(),
            "src_local_id is None".to_string(),
            IceSeverity::P3,
            IceCategory::InternalOnly,
            "src/ast_to_mir.rs".to_string(),
            4869,
        ),

        // === Normalizer ===
        IceEntry::new(
            "ICE-028".to_string(),
            "INV-N1".to_string(),
            "unsupported canonical AST node reached Normalizer".to_string(),
            IceSeverity::P3,
            IceCategory::InternalOnly,
            "src/normalizer.rs".to_string(),
            366,
        ),
        IceEntry::new(
            "ICE-029".to_string(),
            "INV-N2".to_string(),
            "unsupported expression reached Normalizer".to_string(),
            IceSeverity::P3,
            IceCategory::InternalOnly,
            "src/normalizer.rs".to_string(),
            653,
        ),

        // === Polonius (Borrow Checker) ===
        IceEntry::new(
            "ICE-030".to_string(),
            "INV-B1".to_string(),
            "impossible BorrowKind reached Polonius".to_string(),
            IceSeverity::P3,
            IceCategory::InternalOnly,
            "src/polonius.rs".to_string(),
            768,
        ),
    ]
}

/// ICE Statistics
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IceStatistics {
    pub total: usize,
    pub reachable: usize,
    pub internal: usize,
    pub open: usize,
    pub resolved: usize,
    pub p0: usize,
    pub p1: usize,
    pub p2: usize,
    pub p3: usize,
    pub p4: usize,
    pub regression_tests: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ice_entry_creation() {
        let entry = IceEntry::new(
            "ICE-001".to_string(),
            "ICE0001".to_string(),
            "Unexpected token".to_string(),
            IceSeverity::P0,
            IceCategory::UserReachable,
            "parser.rs".to_string(),
            42,
        );
        
        assert_eq!(entry.id, "ICE-001");
        assert!(entry.is_reachable());
        assert!(entry.is_critical());
    }

    #[test]
    fn test_ice_registry() {
        let mut registry = IceRegistry::new();
        
        let entry = IceEntry::new(
            "ICE-001".to_string(),
            "ICE0001".to_string(),
            "Test ICE".to_string(),
            IceSeverity::P0,
            IceCategory::UserReachable,
            "test.rs".to_string(),
            10,
        );
        
        registry.register(entry);
        
        assert_eq!(registry.get("ICE-001").is_some(), true);
        assert_eq!(registry.reachable().len(), 1);
    }

    #[test]
    fn test_ice_resolution() {
        let mut registry = IceRegistry::new();
        
        let entry = IceEntry::new(
            "ICE-001".to_string(),
            "ICE0001".to_string(),
            "Test ICE".to_string(),
            IceSeverity::P0,
            IceCategory::UserReachable,
            "test.rs".to_string(),
            10,
        );
        
        registry.register(entry);
        
        registry.resolve("ICE-001", "abc123".to_string(), 2).unwrap();
        
        let resolved = registry.resolved();
        assert_eq!(resolved.len(), 1);
    }

    #[test]
    fn test_statistics() {
        let mut registry = IceRegistry::new();
        
        registry.register(IceEntry::new(
            "ICE-001".to_string(),
            "ICE0001".to_string(),
            "Test".to_string(),
            IceSeverity::P0,
            IceCategory::UserReachable,
            "test.rs".to_string(),
            10,
        ));
        
        let stats = registry.statistics();
        assert_eq!(stats.total, 1);
        assert_eq!(stats.reachable, 1);
        assert_eq!(stats.p0, 1);
    }
}
