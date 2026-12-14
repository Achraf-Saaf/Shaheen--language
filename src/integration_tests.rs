//! Integration tests for MIR compiler components.
//!
//! This module tests the integration of all MIR components:
//! - Validation
//! - Optimization
//! - SSA construction/destruction
//! - Interprocedural analysis
//! - Property system
//! - Effect system
//! - Escape analysis
//!
//! I11.0.5: Crown Test for Identity Stability

#[cfg(test)]
use crate::escape_analysis::EscapeAnalysis;
#[cfg(test)]
use crate::interprocedural::analyze_interprocedural;
use crate::mir::{
    Constant, Instruction, MirFunction, Mutability, Operand, Place, Rvalue, Terminator, TypeId,
};
#[cfg(test)]
use crate::mir_optimize::{
    constant_folding, constant_propagation, dead_code_elimination, optimize_mir_iterative,
};
#[cfg(test)]
use crate::mir_validator::validate_mir_function;
#[cfg(test)]
use crate::properties::{FunctionProperties, FunctionProperty};
#[cfg(test)]
use crate::ssa::{construct_ssa, destroy_ssa};

#[test]
fn test_full_pipeline_simple_function() {
    // Create a simple function: x = 1; y = 2; z = x + y; return z
    let mut mir = create_simple_function();

    // Step 1: Validate initial MIR
    let result = validate_mir_function(&mir);
    assert!(result.valid, "Initial MIR should be valid");

    // Step 2: Optimize
    let _changes = optimize_mir_iterative(&mut mir.blocks, 10);

    // Step 3: Re-validate after optimization
    let result = validate_mir_function(&mir);
    assert!(result.valid, "Optimized MIR should be valid");

    // Step 4: Construct SSA
    let _ssa_result = construct_ssa(&mut mir);

    // Step 5: Validate SSA form
    let result = validate_mir_function(&mir);
    assert!(result.valid, "SSA form should be valid");

    // Step 6: Destroy SSA
    let _destruct_result = destroy_ssa(&mut mir);

    // Step 7: Final validation
    let result = validate_mir_function(&mir);
    assert!(result.valid, "Final MIR should be valid");
}

#[test]
fn test_optimization_pipeline() {
    let mut mir = create_function_with_constants();

    // Apply optimizations
    let _changes = optimize_mir_iterative(&mut mir.blocks, 5);

    // Constants should be folded
    let result = validate_mir_function(&mir);
    assert!(result.valid, "Optimized function should be valid");
}

#[test]
fn test_escape_analysis_integration() {
    let mir = create_function_with_escapes();

    // Run escape analysis
    let mut analysis = EscapeAnalysis::new();
    analysis.analyze(&mir);

    // Check results
    let _escaping = analysis.escaping_locals();
}

#[test]
fn test_property_system_integration() {
    let mut props = FunctionProperties::new();

    // Add properties
    props.add(FunctionProperty::Pure);
    props.add(FunctionProperty::Const);

    // Validate
    let errors = props.validate();
    assert!(errors.is_empty(), "Pure + Const should be valid");

    // Check consistency
    assert!(props.is_pure());
    assert!(props.is_const());
}

#[test]
fn test_interprocedural_integration() {
    let mut functions = Vec::new();

    // Create multiple functions
    let func1 = create_simple_function();
    let func2 = create_simple_function();

    functions.push(func1);
    functions.push(func2);

    // Run interprocedural analysis
    let result = analyze_interprocedural(&functions);

    // Check call graph
    assert!(
        result.call_graph.get_function("func1").is_some()
            || result.call_graph.get_function("func2").is_some()
    );

    // Check side effects
    assert!(!result.side_effects.is_empty());
}

#[test]
fn test_critical_edge_detection() {
    let mir = create_function_with_critical_edge();

    // Validate should warn about critical edge
    let result = validate_mir_function(&mir);
    // Critical edge is a warning now, not an error
    assert!(result.valid, "Critical edge should be a warning, not error");
    assert!(
        result.warnings.iter().any(|w| w.contains("Critical edge")),
        "Should warn about critical edge"
    );
}

#[test]
fn test_ownership_invariants() {
    let mir = create_function_with_moves();

    // Validate should check ownership
    let result = validate_mir_function(&mir);
    // If there's use after move, it should be detected
    // If valid, ownership is preserved
    assert!(
        result.valid
            || result
                .errors
                .iter()
                .any(|e| e.message.contains("used after move"))
    );
}

#[test]
fn test_constant_propagation_with_phi() {
    let mut mir = create_function_with_phi();

    // Construct SSA
    construct_ssa(&mut mir);

    // Apply constant propagation
    let _changes = constant_propagation(&mut mir.blocks);
}

#[test]
fn test_dead_code_elimination_integration() {
    let mut mir = create_function_with_dead_code();

    // Remove dead code
    let removed = dead_code_elimination(&mut mir.blocks);
    assert!(removed > 0, "Should remove dead blocks");

    // Validate after DCE
    let result = validate_mir_function(&mir);
    assert!(result.valid, "MIR after DCE should be valid");
}

#[test]
fn test_constant_folding_integration() {
    let mut mir = create_function_with_expressions();

    // Fold constants
    let folded = constant_folding(&mut mir.blocks);
    assert!(folded > 0, "Should fold some constants");

    // Validate after folding
    let result = validate_mir_function(&mir);
    assert!(result.valid, "MIR after constant folding should be valid");
}

// Helper functions to create test functions

#[allow(dead_code)]
fn create_simple_function() -> MirFunction {
    let mut mir = MirFunction::new();
    mir.name = Some("func1".to_string());
    mir.add_local(TypeId(1), Mutability::Immutable, None);
    mir.add_local(TypeId(1), Mutability::Immutable, None);
    mir.add_local(TypeId(1), Mutability::Immutable, None);

    let entry = mir.add_block();
    mir.entry = entry;

    if let Some(b) = mir.blocks.get_mut(entry) {
        b.instructions.push(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(1))),
        ));
        b.instructions.push(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(2))),
        ));
        b.instructions.push(Instruction::Assign(
            Place::local_only(2),
            Rvalue::BinaryOp(
                TypeId(0),
                crate::mir::BinaryOp::Add,
                Operand::Copy(TypeId(0), Place::local_only(0)),
                Operand::Copy(TypeId(0), Place::local_only(1)),
            ),
        ));
        b.terminator = Terminator::Return {
            value: Some(Operand::Copy(TypeId(0), Place::local_only(2))),
        };
    }

    mir
}

#[allow(dead_code)]
fn create_function_with_constants() -> MirFunction {
    let mut mir = MirFunction::new();
    mir.name = Some("func_constants".to_string());
    mir.add_local(TypeId(1), Mutability::Immutable, None);
    mir.add_local(TypeId(1), Mutability::Immutable, None);

    let entry = mir.add_block();
    mir.entry = entry;

    if let Some(b) = mir.blocks.get_mut(entry) {
        b.instructions.push(Instruction::Assign(
            Place::local_only(0),
            Rvalue::BinaryOp(
                TypeId(0),
                crate::mir::BinaryOp::Mul,
                Operand::Constant(TypeId(0), Constant::Int(5)),
                Operand::Constant(TypeId(0), Constant::Int(3)),
            ),
        ));
        b.instructions.push(Instruction::Assign(
            Place::local_only(1),
            Rvalue::BinaryOp(
                TypeId(0),
                crate::mir::BinaryOp::Add,
                Operand::Copy(TypeId(0), Place::local_only(0)),
                Operand::Constant(TypeId(0), Constant::Int(10)),
            ),
        ));
        b.terminator = Terminator::Return {
            value: Some(Operand::Copy(TypeId(0), Place::local_only(1))),
        };
    }

    mir
}

#[allow(dead_code)]
fn create_function_with_escapes() -> MirFunction {
    let mut mir = MirFunction::new();
    mir.name = Some("func_escapes".to_string());
    mir.add_local(TypeId(1), Mutability::Immutable, None);

    let entry = mir.add_block();
    mir.entry = entry;

    if let Some(b) = mir.blocks.get_mut(entry) {
        b.instructions.push(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(42))),
        ));
        b.terminator = Terminator::Return {
            value: Some(Operand::Copy(TypeId(0), Place::local_only(0))),
        };
    }

    mir
}

#[allow(dead_code)]
fn create_function_with_critical_edge() -> MirFunction {
    let mut mir = MirFunction::new();
    mir.name = Some("func_critical_edge".to_string());
    mir.add_local(TypeId(1), Mutability::Immutable, None);

    let entry = mir.add_block();
    mir.entry = entry;
    let b1 = mir.add_block();
    let b2 = mir.add_block();
    let b3 = mir.add_block();

    if let Some(b) = mir.blocks.get_mut(entry) {
        b.terminator = Terminator::SwitchInt {
            discr: Operand::Constant(TypeId(0), Constant::Int(1)),
            targets: vec![(1, b2)],
            otherwise: b3,
        };
    }
    if let Some(b) = mir.blocks.get_mut(b1) {
        b.terminator = Terminator::Goto(b3);
    }
    if let Some(b) = mir.blocks.get_mut(b2) {
        b.terminator = Terminator::Goto(b3);
    }
    if let Some(b) = mir.blocks.get_mut(b3) {
        b.terminator = Terminator::Return { value: None };
    }

    mir
}

#[allow(dead_code)]
fn create_function_with_moves() -> MirFunction {
    let mut mir = MirFunction::new();
    mir.name = Some("func_moves".to_string());
    mir.add_local(TypeId(1), Mutability::Immutable, None);
    mir.add_local(TypeId(1), Mutability::Immutable, None);

    let entry = mir.add_block();
    mir.entry = entry;

    if let Some(b) = mir.blocks.get_mut(entry) {
        b.instructions.push(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(42))),
        ));
        b.instructions.push(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(TypeId(0), Operand::Move(TypeId(0), Place::local_only(0))),
        ));
        b.terminator = Terminator::Return {
            value: Some(Operand::Copy(TypeId(0), Place::local_only(1))),
        };
    }

    mir
}

#[allow(dead_code)]
fn create_function_with_phi() -> MirFunction {
    let mut mir = MirFunction::new();
    mir.name = Some("func_phi".to_string());
    mir.add_local(TypeId(1), Mutability::Immutable, None);
    mir.add_local(TypeId(1), Mutability::Immutable, None);

    let entry = mir.add_block();
    mir.entry = entry;
    let b1 = mir.add_block();
    let b2 = mir.add_block();

    if let Some(b) = mir.blocks.get_mut(entry) {
        b.instructions.push(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(1))),
        ));
        b.terminator = Terminator::SwitchInt {
            discr: Operand::Constant(TypeId(0), Constant::Int(1)),
            targets: vec![(1, b1)],
            otherwise: b2,
        };
    }
    if let Some(b) = mir.blocks.get_mut(b1) {
        b.instructions.push(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(2))),
        ));
        b.terminator = Terminator::Goto(b2);
    }
    if let Some(b) = mir.blocks.get_mut(b2) {
        b.terminator = Terminator::Return {
            value: Some(Operand::Copy(TypeId(0), Place::local_only(0))),
        };
    }

    mir
}

#[allow(dead_code)]
fn create_function_with_dead_code() -> MirFunction {
    let mut mir = MirFunction::new();
    mir.name = Some("func_dead_code".to_string());
    mir.add_local(TypeId(1), Mutability::Immutable, None);

    let entry = mir.add_block();
    mir.entry = entry;
    let dead = mir.add_block();

    if let Some(b) = mir.blocks.get_mut(entry) {
        b.terminator = Terminator::Return { value: None };
    }
    if let Some(b) = mir.blocks.get_mut(dead) {
        b.instructions.push(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(42))),
        ));
        b.terminator = Terminator::Return { value: None };
    }

    mir
}

#[allow(dead_code)]
fn create_function_with_expressions() -> MirFunction {
    let mut mir = MirFunction::new();
    mir.name = Some("func_expressions".to_string());
    mir.add_local(TypeId(1), Mutability::Immutable, None);

    let entry = mir.add_block();
    mir.entry = entry;

    if let Some(b) = mir.blocks.get_mut(entry) {
        b.instructions.push(Instruction::Assign(
            Place::local_only(0),
            Rvalue::BinaryOp(
                TypeId(0),
                crate::mir::BinaryOp::Add,
                Operand::Constant(TypeId(0), Constant::Int(10)),
                Operand::Constant(TypeId(0), Constant::Int(20)),
            ),
        ));
        b.terminator = Terminator::Return {
            value: Some(Operand::Copy(TypeId(0), Place::local_only(0))),
        };
    }

    mir
}

/// I11.0.5 Crown Test: Identity Stability
/// Verifies that SymbolIds remain stable across multiple compilations.
/// This is a simplified version - full implementation requires file reordering.
#[test]
fn test_identity_stability_basic() {
    use crate::symbol_identity::CanonicalSymbolTable;

    // Build 1: Register symbols
    let mut table1 = CanonicalSymbolTable::new();
    let id1 = table1.register(
        "دالة".to_string(),
        crate::symbol_identity::SymbolKind::Function,
        None,
    );
    let id2 = table1.register(
        "نوع".to_string(),
        crate::symbol_identity::SymbolKind::Type,
        None,
    );

    // Build 2: Re-register in same order
    let mut table2 = CanonicalSymbolTable::new();
    let id1_again = table2.register(
        "دالة".to_string(),
        crate::symbol_identity::SymbolKind::Function,
        None,
    );
    let id2_again = table2.register(
        "نوع".to_string(),
        crate::symbol_identity::SymbolKind::Type,
        None,
    );

    // Verify: Same names map to same IDs
    assert_eq!(
        id1, id1_again,
        "Same function name should map to same SymbolId"
    );
    assert_eq!(id2, id2_again, "Same type name should map to same SymbolId");

    // Verify: Different names map to different IDs
    assert_ne!(
        id1, id2,
        "Different names should map to different SymbolIds"
    );
}
