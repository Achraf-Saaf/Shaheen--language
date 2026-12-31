//! SSA (Static Single Assignment) Construction for Shahin MIR.
//!
//! This module implements SSA construction using the Cytron et al. algorithm:
//! 1. Compute dominator tree
//! 2. Compute dominance frontiers
//! 3. Insert phi nodes
//! 4. Rename variables

use crate::mir::{BlockId, Instruction, LocalId, MirFunction, Operand, Place, Rvalue};
use std::collections::{HashMap, HashSet, VecDeque};

/// SSA construction result
#[derive(Debug, Clone)]
pub struct SsaResult {
    /// Number of phi nodes inserted
    pub phi_count: usize,
    /// Number of variable renames
    pub rename_count: usize,
}

/// Construct SSA form for a MIR function
pub fn construct_ssa(mir: &mut MirFunction) -> SsaResult {
    let mut result = SsaResult {
        phi_count: 0,
        rename_count: 0,
    };

    if mir.blocks.is_empty() {
        return result;
    }

    // Step 1: Compute dominator tree
    let idom = compute_immediate_dominators(mir);

    // Step 2: Compute dominance frontiers
    let df = compute_dominance_frontiers(mir, &idom);

    // Step 3: Insert phi nodes
    let phi_nodes = insert_phi_nodes(mir, &df);
    result.phi_count = phi_nodes.len();

    // Step 4: Rename variables
    let rename_result = rename_variables(mir, mir.entry, &idom);
    result.rename_count = rename_result;

    result
}

/// Compute immediate dominators using the iterative algorithm
fn compute_immediate_dominators(mir: &MirFunction) -> Vec<Option<BlockId>> {
    let n = mir.blocks.len();
    if n == 0 {
        return vec![];
    }

    let mut idom = vec![None; n];
    let mut changed = true;

    // Entry block dominates itself
    idom[mir.entry] = Some(mir.entry);

    // Initialize all other blocks to be dominated by entry
    for i in 0..n {
        if i != mir.entry {
            idom[i] = Some(mir.entry);
        }
    }

    // Iterative algorithm
    while changed {
        changed = false;

        for i in 0..n {
            if i == mir.entry {
                continue;
            }

            // Get predecessors of block i
            let preds = get_predecessors(mir, i);
            if preds.is_empty() {
                continue;
            }

            // Find the first processed predecessor
            let mut new_idom = None;
            for &pred in &preds {
                if idom[pred].is_some() || pred == mir.entry {
                    new_idom = Some(pred);
                    break;
                }
            }

            if let Some(mut first_pred) = new_idom {
                // Intersect with all other predecessors
                for &pred in &preds {
                    if pred == first_pred {
                        continue;
                    }
                    if idom[pred].is_some() || pred == mir.entry {
                        new_idom = Some(intersect(&idom, first_pred, pred));
                        first_pred = new_idom.unwrap();
                    }
                }

                if idom[i] != new_idom {
                    idom[i] = new_idom;
                    changed = true;
                }
            }
        }
    }

    idom
}

/// Intersect two dominator paths
fn intersect(idom: &[Option<BlockId>], n1: BlockId, n2: BlockId) -> BlockId {
    let mut finger1 = n1;
    let mut finger2 = n2;

    while finger1 != finger2 {
        while finger1 > finger2 {
            finger1 = idom[finger1].unwrap_or(finger1);
        }
        while finger2 > finger1 {
            finger2 = idom[finger2].unwrap_or(finger2);
        }
    }

    finger1
}

/// Get predecessors of a block
fn get_predecessors(mir: &MirFunction, block_id: BlockId) -> Vec<BlockId> {
    let mut preds = Vec::new();

    for (i, block) in mir.blocks.iter().enumerate() {
        let successors = get_block_successors(block);
        if successors.contains(&block_id) {
            preds.push(i);
        }
    }

    preds
}

/// Compute dominance frontiers
fn compute_dominance_frontiers(
    mir: &MirFunction,
    idom: &[Option<BlockId>],
) -> Vec<HashSet<BlockId>> {
    let n = mir.blocks.len();
    let mut df: Vec<HashSet<BlockId>> = vec![HashSet::new(); n];

    for i in 0..n {
        let preds = get_predecessors(mir, i);

        if preds.len() >= 2 {
            for &pred in &preds {
                let mut runner = pred;
                while runner != idom[i].unwrap_or(runner) {
                    df[runner].insert(i);
                    runner = idom[runner].unwrap_or(runner);
                }
            }
        }
    }

    df
}

/// Insert phi nodes at dominance frontiers
fn insert_phi_nodes(mir: &mut MirFunction, df: &[HashSet<BlockId>]) -> Vec<(BlockId, LocalId)> {
    let mut phi_nodes = Vec::new();

    // For each local, insert phi nodes at its dominance frontier
    for local_id in 0..mir.locals.len() {
        let mut worklist: Vec<BlockId> = Vec::new();
        let mut processed: HashSet<BlockId> = HashSet::new();

        // Find all blocks that define this local
        for (block_id, block) in mir.blocks.iter().enumerate() {
            for instr in &block.instructions {
                if let Instruction::Assign(place, _) = instr {
                    if place.local() == local_id {
                        worklist.push(block_id);
                        break;
                    }
                }
            }
        }

        // Process worklist
        while let Some(block_id) = worklist.pop() {
            for &frontier in &df[block_id] {
                if processed.contains(&frontier) {
                    continue;
                }

                // Insert phi node placeholder (using a copy as placeholder)
                // Clone local info before getting mutable borrow
                let local_ty = mir.locals[local_id].ty.clone();
                let local_mut = mir.locals[local_id].mutability.clone();

                // Add the new local first (before getting block borrow)
                let phi_local = mir.add_local(local_ty, local_mut, None);

                if let Some(block) = mir.blocks.get_mut(frontier) {
                    // Use a copy as placeholder for phi node
                    block.instructions.insert(
                        0,
                        Instruction::Assign(
                            Place::local_only(phi_local),
                            Rvalue::Use(
                                local_ty,
                                Operand::Copy(local_ty, Place::local_only(local_id)),
                            ),
                        ),
                    );

                    phi_nodes.push((frontier, phi_local));
                    processed.insert(frontier);
                    worklist.push(frontier);
                }
            }
        }
    }

    phi_nodes
}

/// Rename variables in SSA form
fn rename_variables(mir: &mut MirFunction, entry: BlockId, idom: &[Option<BlockId>]) -> usize {
    let mut rename_count = 0;

    // Stack for each local to track current version
    let mut stacks: Vec<Vec<LocalId>> = vec![vec![]; mir.locals.len()];

    // Initialize stacks with original locals
    for local_id in 0..mir.locals.len() {
        stacks[local_id].push(local_id);
    }

    // DFS traversal in dominator tree order
    let mut visited = HashSet::new();
    let mut worklist = VecDeque::new();
    worklist.push_back(entry);

    while let Some(block_id) = worklist.pop_front() {
        if visited.contains(&block_id) {
            continue;
        }
        visited.insert(block_id);

        if let Some(block) = mir.blocks.get_mut(block_id) {
            // Process phi nodes first (placeholder copies)
            for instr in &mut block.instructions {
                if let Instruction::Assign(place, Rvalue::Use(_, Operand::Copy(_, _))) = instr {
                    let local = place.local();
                    stacks[local].push(local);
                    rename_count += 1;
                }
            }

            // Process regular instructions (skip phi placeholders)
            let instructions_len = block.instructions.len();
            let mut renames: Vec<(usize, LocalId, crate::mir::TypeId, crate::mir::Mutability)> =
                Vec::new();

            for instr_idx in 0..instructions_len {
                let is_phi_placeholder = instr_idx == 0
                    && matches!(
                        block.instructions.get(0),
                        Some(Instruction::Assign(_, Rvalue::Use(_, Operand::Copy(_, _))))
                    );

                if is_phi_placeholder {
                    continue;
                }

                if let Some(instr) = block.instructions.get(instr_idx) {
                    if let Instruction::Assign(place, _rvalue) = instr {
                        let local = place.local();
                        let local_ty = mir.locals[local].ty.clone();
                        let local_mut = mir.locals[local].mutability.clone();
                        renames.push((instr_idx, local, local_ty, local_mut));
                    }
                }
            }

            // Drop block borrow before adding new locals

            // Add all new locals first
            let mut new_locals: Vec<(usize, LocalId)> = Vec::new();
            for (instr_idx, local, local_ty, local_mut) in &renames {
                let new_local = mir.add_local(local_ty.clone(), local_mut.clone(), None);
                stacks[*local].push(new_local);
                rename_count += 1;
                new_locals.push((*instr_idx, new_local));
            }

            // Re-acquire block borrow and apply renames
            if let Some(block) = mir.blocks.get_mut(block_id) {
                for (instr_idx, new_local) in new_locals {
                    if let Some(instr) = block.instructions.get_mut(instr_idx) {
                        if let Instruction::Assign(place, rvalue) = instr {
                            rename_uses_in_rvalue(rvalue, &mut stacks);
                            *place = Place::local_only(new_local);
                        }
                    }
                }

                // Process terminator
                rename_terminator(&mut block.terminator, &mut stacks);
            }
        }

        // Add children in dominator tree to worklist
        for (i, &dom) in idom.iter().enumerate() {
            if dom == Some(block_id) {
                worklist.push_back(i);
            }
        }
    }

    rename_count
}

/// Rename uses in an rvalue
fn rename_uses_in_rvalue(rvalue: &mut Rvalue, stacks: &mut [Vec<LocalId>]) {
    match rvalue {
        Rvalue::Use(_, operand) => rename_operand(operand, stacks),
        Rvalue::BinaryOp(_, _, lhs, rhs) => {
            rename_operand(lhs, stacks);
            rename_operand(rhs, stacks);
        }
        Rvalue::UnaryOp(_, _, operand) => {
            rename_operand(operand, stacks);
        }
        Rvalue::Cast(_, operand, _) => {
            rename_operand(operand, stacks);
        }
        Rvalue::FieldAccess {
            result_ty: _,
            object,
            ..
        } => {
            rename_operand(object, stacks);
        }
        Rvalue::StructConstruct {
            result_ty: _,
            fields,
            ..
        } => {
            for (_, operand) in fields {
                rename_operand(operand, stacks);
            }
        }
        Rvalue::Borrow(_, _, place) | Rvalue::Dereference(_, place) => {
            rename_place(place, stacks);
        }
        Rvalue::VirtualCall {
            receiver,
            vtable,
            args,
            ..
        } => {
            rename_place(receiver, stacks);
            rename_place(vtable, stacks);
            for arg in args {
                rename_operand(arg, stacks);
            }
        }
    }
}

/// Rename an operand
fn rename_operand(operand: &mut Operand, stacks: &mut [Vec<LocalId>]) {
    match operand {
        Operand::Copy(_, place) | Operand::Move(_, place) => {
            rename_place(place, stacks);
        }
        Operand::Constant(_, _) => {}
    }
}

/// Rename a place
fn rename_place(place: &mut Place, stacks: &mut [Vec<LocalId>]) {
    let Place::Local { local, .. } = place;
    if let Some(&top) = stacks[*local].last() {
        *local = top;
    }
}

/// Rename terminator
fn rename_terminator(terminator: &mut crate::mir::Terminator, stacks: &mut [Vec<LocalId>]) {
    use crate::mir::Terminator;

    match terminator {
        Terminator::SwitchInt { discr, .. } => {
            rename_operand(discr, stacks);
        }
        Terminator::Call {
            func,
            args,
            destination,
            ..
        } => {
            rename_operand(func, stacks);
            for arg in args {
                rename_operand(arg, stacks);
            }
            if let Some((place, _)) = destination {
                rename_place(place, stacks);
            }
        }
        Terminator::Return { value } => {
            if let Some(v) = value {
                rename_operand(v, stacks);
            }
        }
        Terminator::DropAndContinue(place, _) => {
            rename_place(place, stacks);
        }
        Terminator::Throw { value, .. } => {
            rename_operand(value, stacks);
        }
        Terminator::TailCall { func, args } => {
            rename_operand(func, stacks);
            for arg in args {
                rename_operand(arg, stacks);
            }
        }
        Terminator::Yield { value, .. } => {
            rename_operand(value, stacks);
        }
        Terminator::InlineAsm { operands, .. } => {
            for op in operands {
                match op {
                    crate::mir::InlineAsmOperand::In { value, .. } => {
                        rename_operand(value, stacks);
                    }
                    crate::mir::InlineAsmOperand::Out { place, .. } => {
                        if let Some(p) = place {
                            rename_place(p, stacks);
                        }
                    }
                    crate::mir::InlineAsmOperand::InOut {
                        in_value,
                        out_place,
                        ..
                    } => {
                        rename_operand(in_value, stacks);
                        if let Some(p) = out_place {
                            rename_place(p, stacks);
                        }
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

/// SSA destruction result
#[derive(Debug, Clone)]
pub struct SsaDestructionResult {
    /// Number of phi nodes removed
    pub phi_removed: usize,
    /// Number of copies inserted
    pub copies_inserted: usize,
}

/// Destroy SSA form (convert back to non-SSA)
pub fn destroy_ssa(mir: &mut MirFunction) -> SsaDestructionResult {
    let mut result = SsaDestructionResult {
        phi_removed: 0,
        copies_inserted: 0,
    };

    if mir.blocks.is_empty() {
        return result;
    }

    // Step 1: Resolve phi nodes by inserting copies on predecessor edges
    let phi_removal = resolve_phi_nodes(mir);
    result.phi_removed = phi_removal.0;
    result.copies_inserted = phi_removal.1;

    // Step 2: Coalesce variables (optional optimization)
    coalesce_variables(mir);

    result
}

/// Resolve phi nodes by inserting copies on predecessor edges
fn resolve_phi_nodes(mir: &mut MirFunction) -> (usize, usize) {
    let mut phi_removed = 0;
    let mut copies_inserted = 0;

    for block_id in 0..mir.blocks.len() {
        let mut phi_instructions = Vec::new();

        // Collect phi placeholder nodes at the beginning of the block (first copy instruction)
        if let Some(block) = mir.blocks.get(block_id) {
            if let Some(instr) = block.instructions.first() {
                if let Instruction::Assign(place, Rvalue::Use(ty, Operand::Copy(_, src))) = instr {
                    phi_instructions.push((place.clone(), src.clone(), *ty));
                }
            }
        }

        // For each phi placeholder, insert copies on predecessor edges
        for (phi_place, src_place, ty) in &phi_instructions {
            let preds = get_predecessors(mir, block_id);

            for pred_block in preds {
                // Insert a copy instruction at the end of the predecessor
                if let Some(pred_block_mut) = mir.blocks.get_mut(pred_block) {
                    // Insert before the terminator
                    let insert_pos = pred_block_mut.instructions.len();
                    pred_block_mut.instructions.insert(
                        insert_pos,
                        Instruction::Assign(
                            phi_place.clone(),
                            Rvalue::Use(*ty, Operand::Copy(*ty, src_place.clone())),
                        ),
                    );
                    copies_inserted += 1;
                }
            }
        }

        // Remove phi placeholders from the block
        if let Some(block) = mir.blocks.get_mut(block_id) {
            if !phi_instructions.is_empty() {
                block.instructions.remove(0);
                phi_removed += 1;
            }
        }
    }

    (phi_removed, copies_inserted)
}

/// Coalesce variables (simple version - just remove unused SSA versions)
fn coalesce_variables(mir: &mut MirFunction) {
    // Build a map from SSA versions back to original locals
    let mut version_map: HashMap<LocalId, LocalId> = HashMap::new();

    // Initialize with identity mapping
    for local_id in 0..mir.locals.len() {
        version_map.insert(local_id, local_id);
    }

    // For each block, replace SSA versions with original locals where possible
    for block in &mut mir.blocks {
        for instr in &mut block.instructions {
            if let Instruction::Assign(place, rvalue) = instr {
                // If this is a simple copy, we can coalesce
                if let Rvalue::Use(_, Operand::Copy(_, src_place)) = rvalue {
                    if place.local() != src_place.local() {
                        // Map destination to source
                        version_map.insert(place.local(), src_place.local());
                    }
                }
            }
        }
    }

    // Apply the mapping
    for block in &mut mir.blocks {
        for instr in &mut block.instructions {
            match instr {
                Instruction::Assign(place, rvalue) => {
                    if let Some(&mapped) = version_map.get(&place.local()) {
                        *place = Place::local_only(mapped);
                    }
                    replace_locals_in_rvalue(rvalue, &version_map);
                }
                Instruction::Drop(place, _) => {
                    if let Some(&mapped) = version_map.get(&place.local()) {
                        *place = Place::local_only(mapped);
                    }
                }
                _ => {}
            }
        }
        replace_locals_in_terminator(&mut block.terminator, &version_map);
    }
}

/// Replace locals in rvalue with mapped versions
fn replace_locals_in_rvalue(rvalue: &mut Rvalue, version_map: &HashMap<LocalId, LocalId>) {
    match rvalue {
        Rvalue::Use(_, operand) => replace_locals_in_operand(operand, version_map),
        Rvalue::BinaryOp(_, _, lhs, rhs) => {
            replace_locals_in_operand(lhs, version_map);
            replace_locals_in_operand(rhs, version_map);
        }
        Rvalue::UnaryOp(_, _, operand) => {
            replace_locals_in_operand(operand, version_map);
        }
        Rvalue::Cast(_, operand, _) => {
            replace_locals_in_operand(operand, version_map);
        }
        Rvalue::FieldAccess {
            result_ty: _,
            object,
            ..
        } => {
            replace_locals_in_operand(object, version_map);
        }
        Rvalue::StructConstruct {
            result_ty: _,
            fields,
            ..
        } => {
            for (_, operand) in fields {
                replace_locals_in_operand(operand, version_map);
            }
        }
        Rvalue::Borrow(_, _, place) | Rvalue::Dereference(_, place) => {
            replace_locals_in_place(place, version_map);
        }
        Rvalue::VirtualCall {
            receiver,
            vtable,
            args,
            ..
        } => {
            replace_locals_in_place(receiver, version_map);
            replace_locals_in_place(vtable, version_map);
            for arg in args {
                replace_locals_in_operand(arg, version_map);
            }
        }
    }
}

/// Replace locals in operand
fn replace_locals_in_operand(operand: &mut Operand, version_map: &HashMap<LocalId, LocalId>) {
    match operand {
        Operand::Copy(_, place) | Operand::Move(_, place) => {
            replace_locals_in_place(place, version_map);
        }
        Operand::Constant(_, _) => {}
    }
}

/// Replace locals in place
fn replace_locals_in_place(place: &mut Place, version_map: &HashMap<LocalId, LocalId>) {
    let Place::Local { local, .. } = place;
    if let Some(&mapped) = version_map.get(local) {
        *local = mapped;
    }
}

/// Replace locals in terminator
fn replace_locals_in_terminator(
    terminator: &mut crate::mir::Terminator,
    version_map: &HashMap<LocalId, LocalId>,
) {
    use crate::mir::Terminator;

    match terminator {
        Terminator::SwitchInt { discr, .. } => {
            replace_locals_in_operand(discr, version_map);
        }
        Terminator::Call {
            func,
            args,
            destination,
            ..
        } => {
            replace_locals_in_operand(func, version_map);
            for arg in args {
                replace_locals_in_operand(arg, version_map);
            }
            if let Some((place, _)) = destination {
                replace_locals_in_place(place, version_map);
            }
        }
        Terminator::Return { value } => {
            if let Some(v) = value {
                replace_locals_in_operand(v, version_map);
            }
        }
        Terminator::DropAndContinue(place, _) => {
            replace_locals_in_place(place, version_map);
        }
        Terminator::Throw { value, .. } => {
            replace_locals_in_operand(value, version_map);
        }
        Terminator::TailCall { func, args } => {
            replace_locals_in_operand(func, version_map);
            for arg in args {
                replace_locals_in_operand(arg, version_map);
            }
        }
        Terminator::Yield { value, .. } => {
            replace_locals_in_operand(value, version_map);
        }
        Terminator::InlineAsm { operands, .. } => {
            for op in operands {
                match op {
                    crate::mir::InlineAsmOperand::In { value, .. } => {
                        replace_locals_in_operand(value, version_map);
                    }
                    crate::mir::InlineAsmOperand::Out { place, .. } => {
                        if let Some(p) = place {
                            replace_locals_in_place(p, version_map);
                        }
                    }
                    crate::mir::InlineAsmOperand::InOut {
                        in_value,
                        out_place,
                        ..
                    } => {
                        replace_locals_in_operand(in_value, version_map);
                        if let Some(p) = out_place {
                            replace_locals_in_place(p, version_map);
                        }
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

/// Get successor block IDs from a basic block's terminator
fn get_block_successors(block: &crate::mir::BasicBlock) -> Vec<BlockId> {
    match &block.terminator {
        crate::mir::Terminator::Goto(target) => vec![*target],
        crate::mir::Terminator::SwitchInt {
            targets, otherwise, ..
        } => {
            let mut result = vec![*otherwise];
            for (_, target) in targets {
                result.push(*target);
            }
            result
        }
        crate::mir::Terminator::Call {
            destination,
            target,
            unwind,
            ..
        } => {
            let mut result = vec![*target, *unwind];
            if let Some((_, target_block)) = destination {
                result.push(*target_block);
            }
            result
        }
        crate::mir::Terminator::Return { .. } => vec![],
        crate::mir::Terminator::DropAndContinue(_, target) => vec![*target],
        crate::mir::Terminator::Unreachable => vec![],
        crate::mir::Terminator::Throw {
            catch_block,
            cleanup_block,
            ..
        } => vec![*catch_block, *cleanup_block],
        crate::mir::Terminator::TailCall { .. } => vec![],
        crate::mir::Terminator::Yield { resume, drop, .. } => {
            let mut result = vec![*resume];
            if let Some(d) = drop {
                result.push(*d);
            }
            result
        }
        crate::mir::Terminator::InlineAsm { target, unwind, .. } => {
            let mut result = vec![*target];
            if let Some(u) = unwind {
                result.push(*u);
            }
            result
        }
        crate::mir::Terminator::CoroutineDrop {
            continue_target,
            unwind_target,
        } => {
            let mut result = vec![*continue_target];
            if let Some(u) = unwind_target {
                result.push(*u);
            }
            result
        }
        crate::mir::Terminator::Break { target } | crate::mir::Terminator::Continue { target } => {
            vec![*target]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mir::{Mutability, Terminator, TypeId};

    #[test]
    fn test_ssa_construction_simple() {
        let mut mir = MirFunction::new();
        mir.name = Some("test_ssa".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);
        mir.add_local(TypeId(1), Mutability::Immutable, None);

        let entry = mir.add_block();
        mir.entry = entry;

        // Simple: x = 1; y = x; return y
        if let Some(b) = mir.blocks.get_mut(entry) {
            b.instructions.push(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(
                    TypeId(0),
                    Operand::Constant(TypeId(0), crate::mir::Constant::Int(1)),
                ),
            ));
            b.instructions.push(Instruction::Assign(
                Place::local_only(1),
                Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(0))),
            ));
            b.terminator = Terminator::Return {
                value: Some(Operand::Copy(TypeId(0), Place::local_only(1))),
            };
        }

        let _result = construct_ssa(&mut mir);
    }

    #[test]
    fn test_ssa_destruction() {
        let mut mir = MirFunction::new();
        mir.name = Some("test_ssa_destruct".to_string());
        mir.add_local(TypeId(1), Mutability::Immutable, None);

        let entry = mir.add_block();
        mir.entry = entry;

        if let Some(b) = mir.blocks.get_mut(entry) {
            b.instructions.push(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(
                    TypeId(0),
                    Operand::Constant(TypeId(0), crate::mir::Constant::Int(1)),
                ),
            ));
            b.terminator = Terminator::Return {
                value: Some(Operand::Copy(TypeId(0), Place::local_only(0))),
            };
        }

        // First construct SSA
        construct_ssa(&mut mir);

        // Then destroy SSA
        let _result = destroy_ssa(&mut mir);
    }

    #[test]
    fn test_dominator_tree() {
        let mut mir = MirFunction::new();
        mir.add_local(TypeId(1), Mutability::Immutable, None);

        let entry = mir.add_block();
        mir.entry = entry;
        let b1 = mir.add_block();

        if let Some(b) = mir.blocks.get_mut(entry) {
            b.terminator = Terminator::Goto(b1);
        }
        if let Some(b) = mir.blocks.get_mut(b1) {
            b.terminator = Terminator::Return { value: None };
        }

        let idom = compute_immediate_dominators(&mir);

        // Entry should dominate itself
        assert_eq!(idom[entry], Some(entry));
        // b1 should be dominated by entry
        assert_eq!(idom[b1], Some(entry));
    }
}
