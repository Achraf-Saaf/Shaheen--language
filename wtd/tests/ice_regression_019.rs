// ICE-019 Regression Tests
// FP-002: Lookup Assumption
// INV-S2: Scope Consistency
// AC-002: State Ownership Undefined

use shahin::semantic::*;

#[test]
fn test_inv_s2_ice019_check_read_no_panic() {
    let mut analyzer = SemanticAnalyzer::new();
    // check_read should not panic even for undefined variables
    let _ = analyzer.check_read("undefined_var");
}

#[test]
fn test_inv_s2_ice019_move_variable_no_panic() {
    let mut analyzer = SemanticAnalyzer::new();
    analyzer.move_variable("undefined_var");
}
