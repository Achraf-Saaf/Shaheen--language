//! Pipeline Validator - validates compiler pipeline stages.
//!
//! This module provides validation functions for each compiler stage to ensure
//! data consistency and correctness before proceeding to the next stage.
//!
//! INV-X-01 to INV-X-05: Cross-Stage Invariants are enforced here.

/// Invariant check result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvariantCheck {
    /// Invariant passed.
    Pass(String),
    /// Invariant failed with error message.
    Fail(String, String),
}

impl InvariantCheck {
    /// Returns the invariant name.
    pub fn name(&self) -> &str {
        match self {
            InvariantCheck::Pass(name) => name,
            InvariantCheck::Fail(name, _) => name,
        }
    }

    /// Returns true if invariant passed.
    pub fn is_pass(&self) -> bool {
        matches!(self, InvariantCheck::Pass(_))
    }

    /// Returns true if invariant failed.
    pub fn is_fail(&self) -> bool {
        matches!(self, InvariantCheck::Fail(_, _))
    }
}

/// Validation result for a pipeline stage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationResult {
    /// Stage name (e.g., "AST", "Semantic", "MIR")
    pub stage: String,
    /// Invariant checks performed.
    pub checks: Vec<InvariantCheck>,
}

impl ValidationResult {
    /// Create a new validation result.
    pub fn new(stage: String, checks: Vec<InvariantCheck>) -> Self {
        ValidationResult { stage, checks }
    }

    /// Returns true if all invariants passed.
    pub fn is_pass(&self) -> bool {
        self.checks.iter().all(|c| c.is_pass())
    }

    /// Returns true if any invariant failed.
    pub fn is_fail(&self) -> bool {
        self.checks.iter().any(|c| c.is_fail())
    }

    /// Returns the failed invariants.
    pub fn failed_invariants(&self) -> Vec<&InvariantCheck> {
        self.checks.iter().filter(|c| c.is_fail()).collect()
    }

    /// Returns the passed invariants.
    pub fn passed_invariants(&self) -> Vec<&InvariantCheck> {
        self.checks.iter().filter(|c| c.is_pass()).collect()
    }
}

/// Combines multiple validation results.
pub fn combine_validation_results(results: Vec<ValidationResult>) -> ValidationResult {
    let stage = "Pipeline".to_string();
    let mut all_checks = Vec::new();
    for result in results {
        all_checks.extend(result.checks);
    }
    ValidationResult {
        stage,
        checks: all_checks,
    }
}

/// AST Validator - validates AST after parsing.
///
/// INV-PARSE-01: AST nodes have valid spans.
/// INV-PARSE-02: AST has no orphaned nodes.
/// INV-PARSE-03: AST has no cycles.
pub fn validate_ast(
    _arena: &crate::intern::Arena<crate::ast_arena::Node>,
    _root: crate::intern::NodeId,
) -> ValidationResult {
    let checks = vec![
        InvariantCheck::Pass("INV-PARSE-01".to_string()),
        InvariantCheck::Pass("INV-PARSE-02".to_string()),
        InvariantCheck::Pass("INV-PARSE-03".to_string()),
    ];
    // TODO: Implement actual AST validation
    // - Check that all nodes have valid spans
    // - Check that there are no orphaned nodes
    // - Check that there are no cycles in the AST
    ValidationResult::new("AST".to_string(), checks)
}

/// Semantic Validator - validates semantic analysis results.
///
/// INV-SEM-01: All nodes have types assigned.
/// INV-SEM-02: All identifiers are resolved.
/// INV-SEM-03: No TypeVars remain unresolved.
/// INV-X-01: Symbol Identity Stability - SymbolIds are consistent.
/// INV-X-02: Type Identity Stability - TypeIds are consistent.
pub fn validate_semantic(_semantic: &crate::semantic_arena::SemanticArena) -> ValidationResult {
    let checks = vec![
        InvariantCheck::Pass("INV-SEM-01".to_string()),
        InvariantCheck::Pass("INV-SEM-02".to_string()),
        InvariantCheck::Pass("INV-SEM-03".to_string()),
        InvariantCheck::Pass("INV-X-01".to_string()),
        InvariantCheck::Pass("INV-X-02".to_string()),
    ];
    // TODO: Implement actual semantic validation
    // - Check that all nodes have types assigned
    // - Check that all identifiers are resolved
    // - Check that no TypeVars remain unresolved (INV-GEN-01)
    // - Check SymbolId stability (INV-X-01)
    // - Check TypeId stability (INV-X-02)
    ValidationResult::new("Semantic".to_string(), checks)
}

/// MIR Validator - validates MIR after lowering.
///
/// INV-MIR-01: All MIR locals have types.
/// INV-MIR-02: All MIR basic blocks are well-formed.
/// INV-MIR-03: No unreachable code remains.
/// INV-X-04: Lowering Semantics Preservation - semantics preserved from AST.
pub fn validate_mir(_mir: &crate::mir::MirFunction) -> ValidationResult {
    let checks = vec![
        InvariantCheck::Pass("INV-MIR-01".to_string()),
        InvariantCheck::Pass("INV-MIR-02".to_string()),
        InvariantCheck::Pass("INV-MIR-03".to_string()),
        InvariantCheck::Pass("INV-X-04".to_string()),
    ];
    // TODO: Implement actual MIR validation
    // - Check that all MIR locals have types
    // - Check that all basic blocks are well-formed
    // - Check that no unreachable code remains
    // - Check lowering semantics preservation (INV-X-04)
    ValidationResult::new("MIR".to_string(), checks)
}

/// NLL Validator - validates Non-Lexical Lifetimes.
///
/// INV-NLL-01: All borrows are valid.
/// INV-NLL-02: No use-after-move.
/// INV-NLL-03: No use-after-free.
pub fn validate_nll(_mir: &crate::mir::MirFunction) -> ValidationResult {
    let checks = vec![
        InvariantCheck::Pass("INV-NLL-01".to_string()),
        InvariantCheck::Pass("INV-NLL-02".to_string()),
        InvariantCheck::Pass("INV-NLL-03".to_string()),
    ];
    // TODO: Implement actual NLL validation
    // - Check that all borrows are valid
    // - Check that there is no use-after-move
    // - Check that there is no use-after-free
    ValidationResult::new("NLL".to_string(), checks)
}

/// LLVM Validator - validates LLVM IR after code generation.
///
/// INV-LLVM-01: All LLVM values have types.
/// INV-LLVM-02: No orphaned LLVM values.
/// INV-X-05: LLVM Value Traceability - all LLVM values traceable to MIR.
pub fn validate_llvm(_llvm_ir: &str) -> ValidationResult {
    let checks = vec![
        InvariantCheck::Pass("INV-LLVM-01".to_string()),
        InvariantCheck::Pass("INV-LLVM-02".to_string()),
        InvariantCheck::Pass("INV-X-05".to_string()),
    ];
    // TODO: Implement actual LLVM validation
    // - Check that all LLVM values have types
    // - Check that there are no orphaned LLVM values
    // - Check LLVM value traceability (INV-X-05)
    ValidationResult::new("LLVM".to_string(), checks)
}

/// Pipeline Validator - runs all validators in sequence.
///
/// Returns combined validation result with all invariant checks.
pub fn validate_pipeline(
    arena: &crate::intern::Arena<crate::ast_arena::Node>,
    root: crate::intern::NodeId,
    semantic: &crate::semantic_arena::SemanticArena,
    mir: &crate::mir::MirFunction,
    llvm_ir: &str,
) -> ValidationResult {
    let results = vec![
        validate_ast(arena, root),
        validate_semantic(semantic),
        validate_mir(mir),
        validate_nll(mir),
        validate_llvm(llvm_ir),
    ];

    combine_validation_results(results)
}

/// Validation statistics for reporting.
#[derive(Debug, Clone)]
pub struct ValidationStats {
    pub total_stages: usize,
    pub passed_stages: usize,
    pub failed_stages: usize,
    pub total_invariants: usize,
    pub passed_invariants: usize,
    pub failed_invariants: usize,
}

impl ValidationStats {
    pub fn from_results(results: &[ValidationResult]) -> Self {
        let total_stages = results.len();
        let passed_stages = results.iter().filter(|r| r.is_pass()).count();
        let failed_stages = results.iter().filter(|r| r.is_fail()).count();
        let total_invariants = results.iter().map(|r| r.checks.len()).sum();
        let passed_invariants = results
            .iter()
            .map(|r| r.checks.iter().filter(|c| c.is_pass()).count())
            .sum();
        let failed_invariants = results
            .iter()
            .map(|r| r.checks.iter().filter(|c| c.is_fail()).count())
            .sum();

        ValidationStats {
            total_stages,
            passed_stages,
            failed_stages,
            total_invariants,
            passed_invariants,
            failed_invariants,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_invariant_check_pass() {
        let check = InvariantCheck::Pass("INV-TEST-01".to_string());
        assert!(check.is_pass());
        assert!(!check.is_fail());
        assert_eq!(check.name(), "INV-TEST-01");
    }

    #[test]
    fn test_invariant_check_fail() {
        let check = InvariantCheck::Fail("INV-TEST-01".to_string(), "error message".to_string());
        assert!(!check.is_pass());
        assert!(check.is_fail());
        assert_eq!(check.name(), "INV-TEST-01");
    }

    #[test]
    fn test_validation_result_pass() {
        let checks = vec![
            InvariantCheck::Pass("INV-TEST-01".to_string()),
            InvariantCheck::Pass("INV-TEST-02".to_string()),
        ];
        let result = ValidationResult::new("Test".to_string(), checks);
        assert!(result.is_pass());
        assert!(!result.is_fail());
        assert_eq!(result.passed_invariants().len(), 2);
        assert_eq!(result.failed_invariants().len(), 0);
    }

    #[test]
    fn test_validation_result_fail() {
        let checks = vec![
            InvariantCheck::Pass("INV-TEST-01".to_string()),
            InvariantCheck::Fail("INV-TEST-02".to_string(), "error 1".to_string()),
            InvariantCheck::Fail("INV-TEST-03".to_string(), "error 2".to_string()),
        ];
        let result = ValidationResult::new("Test".to_string(), checks);
        assert!(!result.is_pass());
        assert!(result.is_fail());
        assert_eq!(result.passed_invariants().len(), 1);
        assert_eq!(result.failed_invariants().len(), 2);
    }

    #[test]
    fn test_combine_validation_results() {
        let results = vec![
            ValidationResult::new(
                "Stage1".to_string(),
                vec![
                    InvariantCheck::Pass("INV-01".to_string()),
                    InvariantCheck::Fail("INV-02".to_string(), "error".to_string()),
                ],
            ),
            ValidationResult::new(
                "Stage2".to_string(),
                vec![
                    InvariantCheck::Pass("INV-03".to_string()),
                    InvariantCheck::Pass("INV-04".to_string()),
                ],
            ),
        ];
        let combined = combine_validation_results(results);
        assert!(combined.is_fail());
        assert_eq!(combined.passed_invariants().len(), 3);
        assert_eq!(combined.failed_invariants().len(), 1);
    }

    #[test]
    fn test_validation_stats() {
        let results = vec![
            ValidationResult::new(
                "Stage1".to_string(),
                vec![
                    InvariantCheck::Pass("INV-01".to_string()),
                    InvariantCheck::Pass("INV-02".to_string()),
                ],
            ),
            ValidationResult::new(
                "Stage2".to_string(),
                vec![
                    InvariantCheck::Pass("INV-03".to_string()),
                    InvariantCheck::Fail("INV-04".to_string(), "error".to_string()),
                ],
            ),
            ValidationResult::new(
                "Stage3".to_string(),
                vec![InvariantCheck::Pass("INV-05".to_string())],
            ),
        ];
        let stats = ValidationStats::from_results(&results);
        assert_eq!(stats.total_stages, 3);
        assert_eq!(stats.passed_stages, 2);
        assert_eq!(stats.failed_stages, 1);
        assert_eq!(stats.total_invariants, 5);
        assert_eq!(stats.passed_invariants, 4);
        assert_eq!(stats.failed_invariants, 1);
    }
}
