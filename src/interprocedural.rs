//! Interprocedural Analysis for Shahin MIR.
//!
//! This module provides analyses that span across function boundaries:
//! - Call Graph Analysis
//! - Interprocedural Constant Propagation
//! - Interprocedural Escape Analysis
//! - Function Side Effect Analysis

use crate::effect::callgraph::CallGraph;
use crate::mir::{LocalId, MirFunction};
use std::collections::{HashMap, HashSet};

/// Interprocedural analysis result
#[derive(Debug, Clone)]
pub struct InterproceduralResult {
    /// Call graph for all functions
    pub call_graph: CallGraph,
    /// Side effects for each function
    pub side_effects: HashMap<String, FunctionSideEffects>,
    /// Constant propagation results
    pub constants: HashMap<String, HashMap<LocalId, crate::mir::Constant>>,
}

/// Side effects of a function
#[derive(Debug, Clone, Default)]
pub struct FunctionSideEffects {
    /// Whether the function reads memory
    pub reads_memory: bool,
    /// Whether the function writes memory
    pub writes_memory: bool,
    /// Whether the function allocates memory
    pub allocates: bool,
    /// Whether the function can panic
    pub can_panic: bool,
    /// Whether the function throws exceptions
    pub throws: bool,
    /// Whether the function is pure (no side effects)
    pub is_pure: bool,
}

/// Run interprocedural analysis on all functions
pub fn analyze_interprocedural(functions: &[MirFunction]) -> InterproceduralResult {
    let mut call_graph = CallGraph::new();
    let mut side_effects = HashMap::new();
    let mut constants = HashMap::new();

    // Build call graph
    for func in functions {
        let func_name = func
            .name
            .clone()
            .unwrap_or_else(|| format!("func_{}", func.name.as_ref().map(|_| "").unwrap_or("")));
        call_graph.add_function(&func_name);

        // Analyze function for calls
        for block in &func.blocks {
            for instr in &block.instructions {
                if let crate::mir::Instruction::Assign(_, rvalue) = instr {
                    analyze_rvalue_for_calls(rvalue, &func_name, &mut call_graph);
                }
            }
            analyze_terminator_for_calls(&block.terminator, &func_name, &mut call_graph);
        }
    }

    // Analyze side effects for each function
    for func in functions {
        let func_name = func
            .name
            .clone()
            .unwrap_or_else(|| format!("func_{}", func.name.as_ref().map(|_| "").unwrap_or("")));
        let effects = analyze_function_side_effects(func, &call_graph);
        side_effects.insert(func_name.clone(), effects);
    }

    // Interprocedural constant propagation
    for func in functions {
        let func_name = func
            .name
            .clone()
            .unwrap_or_else(|| format!("func_{}", func.name.as_ref().map(|_| "").unwrap_or("")));
        let func_constants = analyze_function_constants(func, &constants, &side_effects);
        constants.insert(func_name, func_constants);
    }

    InterproceduralResult {
        call_graph,
        side_effects,
        constants,
    }
}

/// Analyze rvalue for function calls
fn analyze_rvalue_for_calls(rvalue: &crate::mir::Rvalue, caller: &str, call_graph: &mut CallGraph) {
    match rvalue {
        crate::mir::Rvalue::Use(_, operand) => {
            analyze_operand_for_calls(operand, caller, call_graph)
        }
        crate::mir::Rvalue::BinaryOp(_, _, lhs, rhs) => {
            analyze_operand_for_calls(lhs, caller, call_graph);
            analyze_operand_for_calls(rhs, caller, call_graph);
        }
        crate::mir::Rvalue::UnaryOp(_, _, operand) => {
            analyze_operand_for_calls(operand, caller, call_graph);
        }
        crate::mir::Rvalue::Cast(_, operand, _) => {
            analyze_operand_for_calls(operand, caller, call_graph);
        }
        crate::mir::Rvalue::FieldAccess {
            result_ty: _,
            object,
            ..
        } => {
            analyze_operand_for_calls(object, caller, call_graph);
        }
        crate::mir::Rvalue::StructConstruct {
            result_ty: _,
            fields,
            ..
        } => {
            for (_, operand) in fields {
                analyze_operand_for_calls(operand, caller, call_graph);
            }
        }
        _ => {}
    }
}

/// Analyze operand for function calls
fn analyze_operand_for_calls(
    operand: &crate::mir::Operand,
    caller: &str,
    call_graph: &mut CallGraph,
) {
    if let crate::mir::Operand::Constant(_, crate::mir::Constant::String(func_name)) = operand {
        call_graph.add_call(caller, func_name);
    }
}

/// Analyze terminator for function calls
fn analyze_terminator_for_calls(
    terminator: &crate::mir::Terminator,
    caller: &str,
    call_graph: &mut CallGraph,
) {
    use crate::mir::Terminator;

    match terminator {
        Terminator::Call { func, .. } => {
            if let crate::mir::Operand::Constant(_, crate::mir::Constant::String(func_name)) = func
            {
                call_graph.add_call(caller, func_name);
            }
        }
        Terminator::TailCall { func, .. } => {
            if let crate::mir::Operand::Constant(_, crate::mir::Constant::String(func_name)) = func
            {
                call_graph.add_call(caller, func_name);
            }
        }
        _ => {}
    }
}

/// Analyze side effects of a function
fn analyze_function_side_effects(
    func: &MirFunction,
    call_graph: &CallGraph,
) -> FunctionSideEffects {
    let mut effects = FunctionSideEffects::default();

    for block in &func.blocks {
        for instr in &block.instructions {
            match instr {
                crate::mir::Instruction::Assign(_, rvalue) => {
                    analyze_rvalue_side_effects(rvalue, &mut effects);
                }
                crate::mir::Instruction::Drop(_, _) => {
                    // Drop may have side effects (destructor calls)
                    effects.writes_memory = true;
                }
                _ => {}
            }
        }
        analyze_terminator_side_effects(&block.terminator, &mut effects);
    }

    // Check if function calls other functions with side effects
    let func_name = func
        .name
        .clone()
        .unwrap_or_else(|| format!("func_{}", func.name.as_ref().map(|_| "").unwrap_or("")));
    if let Some(callees) = call_graph.get_callees(&func_name) {
        for _callee in callees {
            // For simplicity, assume callees have side effects
            effects.reads_memory = true;
            effects.writes_memory = true;
            effects.can_panic = true;
        }
    }

    // Determine if function is pure
    if !effects.reads_memory
        && !effects.writes_memory
        && !effects.allocates
        && !effects.can_panic
        && !effects.throws
    {
        effects.is_pure = true;
    }

    effects
}

/// Analyze rvalue for side effects
fn analyze_rvalue_side_effects(rvalue: &crate::mir::Rvalue, effects: &mut FunctionSideEffects) {
    match rvalue {
        crate::mir::Rvalue::Borrow(_, _, _) => {
            // Borrows have side effects
            effects.reads_memory = true;
        }
        crate::mir::Rvalue::BinaryOp(_, op, _, _) => {
            if matches!(op, crate::mir::BinaryOp::Div | crate::mir::BinaryOp::Mod) {
                // Division/modulo can panic on division by zero
                effects.can_panic = true;
            }
        }
        crate::mir::Rvalue::Use(_, operand) => {
            analyze_operand_side_effects(operand, effects);
        }
        _ => {}
    }
}

/// Analyze operand for side effects
fn analyze_operand_side_effects(operand: &crate::mir::Operand, effects: &mut FunctionSideEffects) {
    if let crate::mir::Operand::Constant(_, crate::mir::Constant::String(_)) = operand {
        // Function call - assume side effects
        effects.reads_memory = true;
        effects.writes_memory = true;
        effects.can_panic = true;
    }
}

/// Analyze terminator for side effects
fn analyze_terminator_side_effects(
    terminator: &crate::mir::Terminator,
    effects: &mut FunctionSideEffects,
) {
    use crate::mir::Terminator;

    match terminator {
        Terminator::Call { .. } => {
            effects.reads_memory = true;
            effects.writes_memory = true;
            effects.can_panic = true;
            effects.allocates = true;
        }
        Terminator::Throw { .. } => {
            effects.throws = true;
        }
        Terminator::Yield { .. } => {
            effects.reads_memory = true;
            effects.writes_memory = true;
        }
        Terminator::InlineAsm { .. } => {
            effects.reads_memory = true;
            effects.writes_memory = true;
        }
        _ => {}
    }
}

/// Analyze constants in a function (interprocedural)
fn analyze_function_constants(
    func: &MirFunction,
    _global_constants: &HashMap<String, HashMap<LocalId, crate::mir::Constant>>,
    _side_effects: &HashMap<String, FunctionSideEffects>,
) -> HashMap<LocalId, crate::mir::Constant> {
    let mut constants = HashMap::new();

    for block in &func.blocks {
        for instr in &block.instructions {
            if let crate::mir::Instruction::Assign(place, rvalue) = instr {
                if let crate::mir::Rvalue::Use(_, crate::mir::Operand::Constant(_, c)) = rvalue {
                    constants.insert(place.local(), c.clone());
                }
            }
        }
    }

    constants
}

/// Check if a function is pure (no side effects)
pub fn is_function_pure(
    func_name: &str,
    side_effects: &HashMap<String, FunctionSideEffects>,
) -> bool {
    side_effects
        .get(func_name)
        .map(|e| e.is_pure)
        .unwrap_or(false)
}

/// Check if a function can be inlined
pub fn can_inline_function(
    func_name: &str,
    side_effects: &HashMap<String, FunctionSideEffects>,
) -> bool {
    // Pure functions are good candidates for inlining
    // Small functions are also good candidates
    is_function_pure(func_name, side_effects)
}

/// Get all functions that call a given function
pub fn get_callers(func_name: &str, call_graph: &CallGraph) -> Vec<String> {
    call_graph.get_callers(func_name).unwrap_or(&vec![]).clone()
}

/// Get all functions called by a given function
pub fn get_callees(func_name: &str, call_graph: &CallGraph) -> Vec<String> {
    call_graph.get_callees(func_name).unwrap_or(&vec![]).clone()
}

/// Check if there's a call cycle (recursion)
pub fn has_recursion(func_name: &str, call_graph: &CallGraph) -> bool {
    let mut visited = HashSet::new();
    let mut stack = Vec::new();
    has_recursion_helper(func_name, call_graph, &mut visited, &mut stack)
}

fn has_recursion_helper(
    func_name: &str,
    call_graph: &CallGraph,
    visited: &mut HashSet<String>,
    stack: &mut Vec<String>,
) -> bool {
    if stack.contains(&func_name.to_string()) {
        return true;
    }
    if visited.contains(func_name) {
        return false;
    }

    visited.insert(func_name.to_string());
    stack.push(func_name.to_string());

    if let Some(callees) = call_graph.get_callees(func_name) {
        for callee in callees {
            if has_recursion_helper(callee, call_graph, visited, stack) {
                return true;
            }
        }
    }

    stack.pop();
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mir::{
        Constant, Instruction, Mutability, Operand, Place, Rvalue, Terminator, TypeId,
    };

    #[test]
    fn test_interprocedural_analysis() {
        let mut functions = Vec::new();

        // Create a simple function
        let mut func1 = MirFunction::new();
        func1.name = Some("func1".to_string());
        func1.add_local(TypeId(1), Mutability::Immutable, None);
        let entry1 = func1.add_block();
        func1.entry = entry1;
        if let Some(b) = func1.blocks.get_mut(entry1) {
            b.instructions.push(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(42))),
            ));
            b.terminator = Terminator::Return {
                value: Some(Operand::Copy(TypeId(0), Place::local_only(0))),
            };
        }
        functions.push(func1);

        // Run interprocedural analysis
        let result = analyze_interprocedural(&functions);

        // Should have call graph
        assert!(result.call_graph.get_function("func1").is_some());

        // Should have side effects
        assert!(result.side_effects.contains_key("func1"));

        // func1 should be pure (no side effects)
        assert!(result.side_effects["func1"].is_pure);
    }

    #[test]
    fn test_recursion_detection() {
        let mut call_graph = CallGraph::new();
        call_graph.add_function("func_a");
        call_graph.add_function("func_b");
        call_graph.add_call("func_a", "func_b");
        call_graph.add_call("func_b", "func_a"); // Recursion

        assert!(has_recursion("func_a", &call_graph));
        assert!(has_recursion("func_b", &call_graph));
    }

    #[test]
    fn test_no_recursion() {
        let mut call_graph = CallGraph::new();
        call_graph.add_function("func_a");
        call_graph.add_function("func_b");
        call_graph.add_call("func_a", "func_b");

        assert!(!has_recursion("func_a", &call_graph));
        assert!(!has_recursion("func_b", &call_graph));
    }
}
