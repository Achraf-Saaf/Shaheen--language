//! Escape Analysis for Shahin MIR.
//!
//! Determines whether values must live on the heap or can be placed on the stack/arena/region.
//! This is critical for optimization and memory management.

use crate::mir::{BlockId, LocalId, MirFunction, Place};
use std::collections::{HashMap, HashSet};

/// Escape status for a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscapeStatus {
    /// Value does not escape the function (can be on stack).
    NoEscape,
    /// Value escapes through return (must be on heap or caller-provided).
    ReturnEscape,
    /// Value escapes through a function call (must be on heap).
    CallEscape,
    /// Value escapes through a reference (must be on heap).
    ReferenceEscape,
    /// Value escapes through a global (must be on heap).
    GlobalEscape,
}

/// Escape analysis result for a local variable.
#[derive(Debug, Clone)]
pub struct EscapeInfo {
    /// The local variable being analyzed.
    pub local: LocalId,
    /// Escape status of this variable.
    pub status: EscapeStatus,
    /// Locations where this variable escapes.
    pub escape_locations: Vec<(BlockId, usize)>,
}

impl EscapeInfo {
    /// Create new escape info.
    pub fn new(local: LocalId, status: EscapeStatus) -> Self {
        EscapeInfo {
            local,
            status,
            escape_locations: Vec::new(),
        }
    }

    /// Add an escape location.
    pub fn add_escape_location(&mut self, block: BlockId, statement: usize) {
        self.escape_locations.push((block, statement));
    }

    /// Check if the value escapes.
    pub fn escapes(&self) -> bool {
        !matches!(self.status, EscapeStatus::NoEscape)
    }

    /// Check if the value must be on the heap.
    pub fn requires_heap(&self) -> bool {
        matches!(
            self.status,
            EscapeStatus::ReturnEscape | EscapeStatus::CallEscape | EscapeStatus::GlobalEscape
        )
    }
}

/// Escape analysis for a MIR function.
pub struct EscapeAnalysis {
    /// Escape information for each local.
    escape_info: HashMap<LocalId, EscapeInfo>,
    /// Call graph (if available) for interprocedural analysis.
    call_graph: Option<HashSet<String>>,
}

impl EscapeAnalysis {
    /// Create a new escape analysis.
    pub fn new() -> Self {
        EscapeAnalysis {
            escape_info: HashMap::new(),
            call_graph: None,
        }
    }

    /// Set the call graph for interprocedural analysis.
    pub fn set_call_graph(&mut self, call_graph: HashSet<String>) {
        self.call_graph = Some(call_graph);
    }

    /// Run escape analysis on a MIR function.
    pub fn analyze(&mut self, mir: &MirFunction) -> &HashMap<LocalId, EscapeInfo> {
        self.escape_info.clear();

        // Initialize all locals as NoEscape
        for local_id in 0..mir.locals.len() {
            self.escape_info
                .insert(local_id, EscapeInfo::new(local_id, EscapeStatus::NoEscape));
        }

        // Analyze each block
        for (block_id, block) in mir.blocks.iter().enumerate() {
            self.analyze_block(mir, block_id, block);
        }

        &self.escape_info
    }

    /// Analyze a single basic block.
    fn analyze_block(
        &mut self,
        mir: &MirFunction,
        block_id: BlockId,
        block: &crate::mir::BasicBlock,
    ) {
        for (stmt_id, instr) in block.instructions.iter().enumerate() {
            self.analyze_instruction(mir, block_id, stmt_id, instr);
        }

        // Analyze terminator
        self.analyze_terminator(mir, block_id, block);
    }

    /// Analyze an instruction.
    fn analyze_instruction(
        &mut self,
        mir: &MirFunction,
        block_id: BlockId,
        stmt_id: usize,
        instr: &crate::mir::Instruction,
    ) {
        use crate::mir::Instruction;

        match instr {
            Instruction::Assign(place, rvalue) => {
                self.analyze_assign(mir, block_id, stmt_id, place, rvalue);
            }
            Instruction::Drop(place, _) => {
                self.analyze_drop(mir, block_id, stmt_id, place);
            }
            Instruction::StorageLive(_) | Instruction::StorageDead(_) => {
                // Storage instructions don't affect escape analysis
            }
        }
    }

    /// Analyze an assignment instruction.
    fn analyze_assign(
        &mut self,
        mir: &MirFunction,
        block_id: BlockId,
        stmt_id: usize,
        place: &Place,
        rvalue: &crate::mir::Rvalue,
    ) {
        use crate::mir::Rvalue;

        // Check if the destination escapes
        let _dest_local = place.local();

        match rvalue {
            Rvalue::Borrow(_, _, borrowed_place) => {
                // Borrow creates a reference escape
                let borrowed_local = borrowed_place.local();
                if let Some(info) = self.escape_info.get_mut(&borrowed_local) {
                    info.status = EscapeStatus::ReferenceEscape;
                    info.add_escape_location(block_id, stmt_id);
                }
            }
            Rvalue::Use(_, operand) => {
                self.analyze_operand(mir, block_id, stmt_id, operand);
            }
            Rvalue::BinaryOp(_, _, left, right) => {
                self.analyze_operand(mir, block_id, stmt_id, left);
                self.analyze_operand(mir, block_id, stmt_id, right);
            }
            Rvalue::UnaryOp(_, _, operand) => {
                self.analyze_operand(mir, block_id, stmt_id, operand);
            }
            Rvalue::Cast(_, operand, _) => {
                self.analyze_operand(mir, block_id, stmt_id, operand);
            }
            Rvalue::FieldAccess {
                result_ty: _,
                object,
                ..
            } => {
                self.analyze_operand(mir, block_id, stmt_id, object);
            }
            Rvalue::StructConstruct {
                result_ty: _,
                fields,
                ..
            } => {
                for (_, operand) in fields {
                    self.analyze_operand(mir, block_id, stmt_id, operand);
                }
            }
            Rvalue::Dereference(_, place) => {
                self.analyze_place(mir, block_id, stmt_id, place);
            }
            Rvalue::VirtualCall { receiver, args, .. } => {
                self.analyze_place(mir, block_id, stmt_id, receiver);
                for arg in args {
                    self.analyze_operand(mir, block_id, stmt_id, arg);
                }
            }
        }
    }

    /// Analyze a drop instruction.
    fn analyze_drop(
        &mut self,
        mir: &MirFunction,
        block_id: BlockId,
        stmt_id: usize,
        place: &Place,
    ) {
        // Drop doesn't cause escape, but we need to track the place
        self.analyze_place(mir, block_id, stmt_id, place);
    }

    /// Analyze an operand.
    fn analyze_operand(
        &mut self,
        mir: &MirFunction,
        block_id: BlockId,
        stmt_id: usize,
        operand: &crate::mir::Operand,
    ) {
        use crate::mir::Operand;

        match operand {
            Operand::Copy(_, place) | Operand::Move(_, place) => {
                self.analyze_place(mir, block_id, stmt_id, place);
            }
            Operand::Constant(_, _) => {
                // Constants don't escape
            }
        }
    }

    /// Analyze a place.
    fn analyze_place(
        &mut self,
        _mir: &MirFunction,
        _block_id: BlockId,
        _stmt_id: usize,
        _place: &Place,
    ) {
        // Mark that this local is used
        // Escape status is determined by how it's used
    }

    /// Analyze a terminator.
    fn analyze_terminator(
        &mut self,
        mir: &MirFunction,
        block_id: BlockId,
        block: &crate::mir::BasicBlock,
    ) {
        use crate::mir::Terminator;

        match &block.terminator {
            Terminator::Call { destination, .. } => {
                // Check if any locals are passed as arguments
                // For now, we'll mark all locals as potentially escaping through calls
                for local_id in 0..mir.locals.len() {
                    if let Some(info) = self.escape_info.get_mut(&local_id) {
                        info.status = EscapeStatus::CallEscape;
                        info.add_escape_location(block_id, block.instructions.len());
                    }
                }

                // Check return value
                if let Some((place, _)) = destination {
                    let local = place.local();
                    if let Some(info) = self.escape_info.get_mut(&local) {
                        info.status = EscapeStatus::ReturnEscape;
                        info.add_escape_location(block_id, block.instructions.len());
                    }
                }
            }
            Terminator::Return { value } => {
                // Return value escapes
                if let Some(operand) = value {
                    self.analyze_operand(mir, block_id, block.instructions.len(), operand);

                    // Mark the local in the operand as escaping
                    if let crate::mir::Operand::Copy(_, place)
                    | crate::mir::Operand::Move(_, place) = operand
                    {
                        let local = place.local();
                        if let Some(info) = self.escape_info.get_mut(&local) {
                            info.status = EscapeStatus::ReturnEscape;
                            info.add_escape_location(block_id, block.instructions.len());
                        }
                    }
                }
            }
            Terminator::Goto(_) | Terminator::SwitchInt { .. } | Terminator::Unreachable => {
                // No escape
            }
            Terminator::Throw { value, .. } => {
                // Thrown value escapes
                self.analyze_operand(mir, block_id, block.instructions.len(), value);
            }
            Terminator::TailCall { func, args } => {
                // Tail call: arguments escape
                self.analyze_operand(mir, block_id, block.instructions.len(), func);
                for arg in args {
                    self.analyze_operand(mir, block_id, block.instructions.len(), arg);
                }
            }
            Terminator::Yield { value, .. } => {
                // Yielded value escapes (through coroutine)
                self.analyze_operand(mir, block_id, block.instructions.len(), value);
            }
            Terminator::InlineAsm { operands, .. } => {
                // Inline asm operands may escape
                for op in operands {
                    match op {
                        crate::mir::InlineAsmOperand::In { value, .. } => {
                            self.analyze_operand(mir, block_id, block.instructions.len(), value);
                        }
                        crate::mir::InlineAsmOperand::Out { place, .. } => {
                            if let Some(p) = place {
                                self.analyze_place(mir, block_id, block.instructions.len(), p);
                            }
                        }
                        crate::mir::InlineAsmOperand::InOut {
                            in_value,
                            out_place,
                            ..
                        } => {
                            self.analyze_operand(mir, block_id, block.instructions.len(), in_value);
                            if let Some(p) = out_place {
                                self.analyze_place(mir, block_id, block.instructions.len(), p);
                            }
                        }
                        _ => {}
                    }
                }
            }
            Terminator::CoroutineDrop { .. } => {
                // No escape
            }
            Terminator::Break { .. } | Terminator::Continue { .. } => {
                // No escape
            }
            Terminator::DropAndContinue(place, _) => {
                self.analyze_place(mir, block_id, block.instructions.len(), place);
            }
        }
    }

    /// Get escape info for a local.
    pub fn get_escape_info(&self, local: LocalId) -> Option<&EscapeInfo> {
        self.escape_info.get(&local)
    }

    /// Check if a local escapes.
    pub fn escapes(&self, local: LocalId) -> bool {
        self.escape_info
            .get(&local)
            .map(|info| info.escapes())
            .unwrap_or(false)
    }

    /// Check if a local requires heap allocation.
    pub fn requires_heap(&self, local: LocalId) -> bool {
        self.escape_info
            .get(&local)
            .map(|info| info.requires_heap())
            .unwrap_or(false)
    }

    /// Get all locals that escape.
    pub fn escaping_locals(&self) -> Vec<LocalId> {
        self.escape_info
            .iter()
            .filter(|(_, info)| info.escapes())
            .map(|(local, _)| *local)
            .collect()
    }

    /// Get all locals that require heap allocation.
    pub fn heap_locals(&self) -> Vec<LocalId> {
        self.escape_info
            .iter()
            .filter(|(_, info)| info.requires_heap())
            .map(|(local, _)| *local)
            .collect()
    }
}

impl Default for EscapeAnalysis {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mir::{
        Constant, Instruction, MirFunction, Mutability, Operand, Place, Rvalue, Terminator, TypeId,
    };

    #[test]
    fn test_escape_analysis_basic() {
        let mut mir = MirFunction::new();
        mir.add_local(TypeId(1), Mutability::Immutable, None);

        let entry = mir.add_block();
        mir.entry = entry;

        if let Some(block) = mir.blocks.get_mut(entry) {
            block.push_instruction(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(42))),
            ));
            block.terminator = Terminator::Return {
                value: Some(Operand::Copy(TypeId(0), Place::local_only(0))),
            };
        }

        let mut analysis = EscapeAnalysis::new();
        analysis.analyze(&mir);

        // Local 0 should escape through return
        assert!(analysis.escapes(0));
        assert!(analysis.requires_heap(0));
    }

    #[test]
    fn test_escape_analysis_no_escape() {
        let mut mir = MirFunction::new();
        mir.add_local(TypeId(1), Mutability::Immutable, None);

        let entry = mir.add_block();
        mir.entry = entry;

        if let Some(block) = mir.blocks.get_mut(entry) {
            block.push_instruction(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(42))),
            ));
            block.push_instruction(Instruction::Drop(
                Place::local_only(0),
                crate::mir::DROP_ID_UNASSIGNED,
            ));
            block.terminator = Terminator::Return { value: None };
        }

        let mut analysis = EscapeAnalysis::new();
        analysis.analyze(&mir);

        // Local 0 should not escape (dropped before return)
        assert!(!analysis.escapes(0));
    }

    #[test]
    fn test_escape_analysis_call_escape() {
        let mut mir = MirFunction::new();
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        mir.add_local(TypeId(1), Mutability::Immutable, None);

        let entry = mir.add_block();
        mir.entry = entry;

        if let Some(block) = mir.blocks.get_mut(entry) {
            block.push_instruction(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(42))),
            ));
            block.terminator = Terminator::Call {
                func: Operand::Constant(TypeId(0), Constant::Int(0)),
                args: vec![Operand::Copy(TypeId(0), Place::local_only(0))],
                destination: Some((Place::local_only(1), entry)),
                target: entry,
                unwind: entry,
                return_type: Some(TypeId(1)),
            };
        }

        let mut analysis = EscapeAnalysis::new();
        analysis.analyze(&mir);

        // Local 0 should escape through call
        assert!(analysis.escapes(0));
    }
}
