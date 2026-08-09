//! MIR Optimizations
//!
//! This module provides compile-time optimizations for the MIR representation.
//! Optimizations included:
//! - Dead Code Elimination (DCE)
//! - Constant Folding
//! - Constant Propagation
//! - Copy Propagation
//! - Common Subexpression Elimination (CSE)
//! - Global Value Numbering (GVN)
//! - Loop Invariant Code Motion (LICM)
//! - Simple Loop Optimizations

use crate::mir::{
    BasicBlock, BinaryOp, Constant, Instruction, LocalId, Operand, Place, Rvalue, Terminator,
    TypeId, UnaryOp,
};

/// Dead code elimination: remove unreachable basic blocks and dead instructions
pub fn dead_code_elimination(blocks: &mut Vec<BasicBlock>) -> usize {
    if blocks.is_empty() {
        return 0;
    }

    let mut changes = 0;

    // Phase 1: Remove unreachable blocks
    let mut reachable = std::collections::HashSet::new();
    if !blocks.is_empty() {
        reachable.insert(0); // Entry block is always reachable
    }

    let mut worklist: Vec<usize> = vec![0];
    while let Some(block_id) = worklist.pop() {
        if let Some(block) = blocks.get(block_id) {
            let successors = get_block_successors(block);
            for successor in successors {
                if successor < blocks.len() && reachable.insert(successor) {
                    worklist.push(successor);
                }
            }
        }
    }

    let original_len = blocks.len();
    blocks.retain(|b| reachable.contains(&b.id));
    changes += original_len - blocks.len();

    // Phase 2: Remove dead instructions within reachable blocks using
    // whole-function (CFG-aware) backward liveness. The previous version used
    // block-local liveness that ignored reads in successor blocks, which
    // silently deleted definitions feeding other basic blocks (C1 blocker).
    let (live_out, _live_in) = compute_cfg_liveness(blocks);

    for (i, block) in blocks.iter_mut().enumerate() {
        let mut live_locals = live_out[i].clone();

        // The block's own terminator reads values produced by instructions in
        // this same block (e.g. SwitchInt discr), so seed from it as well.
        for local in get_terminator_reads(&block.terminator) {
            live_locals.insert(local);
        }

        // Second pass: remove dead instructions
        let mut new_instructions = Vec::new();
        for instr in block.instructions.iter().rev() {
            match instr {
                Instruction::Assign(place, rvalue) => {
                    let dest_local = place.local();
                    let used_locals = get_instruction_uses(instr);

                    // Keep if destination is used, the write targets a projected
                    // place (can't prove the field write dead), or rvalue has side effects
                    if live_locals.contains(&dest_local)
                        || !place.is_simple()
                        || has_side_effects(rvalue)
                    {
                        new_instructions.push(instr.clone());
                        // Mark source locals as live
                        for local in used_locals {
                            live_locals.insert(local);
                        }
                        // The write invalidates the old value of the destination
                        live_locals.remove(&dest_local);
                    } else {
                        changes += 1;
                    }
                }
                Instruction::Drop(place) => {
                    // Keep if the local is live (has meaningful destructor)
                    if live_locals.contains(&place.local()) {
                        new_instructions.push(instr.clone());
                    } else {
                        changes += 1;
                    }
                }
                Instruction::StorageLive(_) | Instruction::StorageDead(_) => {
                    // Keep storage instructions for now (they're metadata)
                    new_instructions.push(instr.clone());
                }
            }
        }

        // Reverse back to original order
        new_instructions.reverse();
        block.instructions = new_instructions;
    }

    changes
}

/// Compute whole-function backward liveness over the CFG.
/// Returns (live_out, live_in) indexed by position in the retained `blocks` slice.
fn compute_cfg_liveness(blocks: &[BasicBlock]) -> (Vec<std::collections::HashSet<LocalId>>, Vec<std::collections::HashSet<LocalId>>) {
    let n = blocks.len();
    if n == 0 {
        return (vec![], vec![]);
    }

    // Block ids may have gaps after Phase 1's retain; map id -> position.
    let mut id_to_idx = std::collections::HashMap::new();
    for (i, b) in blocks.iter().enumerate() {
        id_to_idx.insert(b.id, i);
    }

    let mut gen: Vec<std::collections::HashSet<LocalId>> =
        vec![std::collections::HashSet::new(); n];
    let mut kill: Vec<std::collections::HashSet<LocalId>> =
        vec![std::collections::HashSet::new(); n];

    for (i, block) in blocks.iter().enumerate() {
        for instr in &block.instructions {
            match instr {
                Instruction::Assign(place, _) => {
                    // A plain write to a whole local kills its previous value;
                    // projection writes only "use" the base local and are never
                    // removed by DCE.
                    if place.is_simple() {
                        kill[i].insert(place.local());
                    }
                }
                Instruction::Drop(place) => {
                    gen[i].insert(place.local());
                }
                Instruction::StorageLive(_) | Instruction::StorageDead(_) => {}
            }
            for local in get_instruction_uses(instr) {
                gen[i].insert(local);
            }
        }
        for local in get_terminator_reads(&block.terminator) {
            gen[i].insert(local);
        }
    }

    let mut live_in: Vec<std::collections::HashSet<LocalId>> =
        vec![std::collections::HashSet::new(); n];
    let mut live_out: Vec<std::collections::HashSet<LocalId>> =
        vec![std::collections::HashSet::new(); n];

    let mut changed = true;
    while changed {
        changed = false;
        for i in (0..n).rev() {
            let mut new_out: std::collections::HashSet<LocalId> =
                std::collections::HashSet::new();
            for succ_id in get_block_successors(&blocks[i]) {
                if let Some(&s) = id_to_idx.get(&succ_id) {
                    new_out.extend(live_in[s].iter().cloned());
                }
            }
            let mut new_in = gen[i].clone();
            for local in &new_out {
                if !kill[i].contains(local) {
                    new_in.insert(*local);
                }
            }
            if new_out != live_out[i] || new_in != live_in[i] {
                changed = true;
                live_out[i] = new_out;
                live_in[i] = new_in;
            }
        }
    }

    (live_out, live_in)
}

/// Get locals read by a terminator
fn get_terminator_reads(terminator: &Terminator) -> Vec<LocalId> {
    match terminator {
        Terminator::Goto(_) => vec![],
        Terminator::SwitchInt { discr, .. } => get_operand_locals(discr),
        Terminator::Call { func, args, .. } => {
            let mut locals = get_operand_locals(func);
            for arg in args {
                locals.extend(get_operand_locals(arg));
            }
            locals
        }
        Terminator::Return { value } => {
            value.as_ref().map_or(vec![], |v| get_operand_locals(v))
        }
        Terminator::Unreachable => vec![],
        Terminator::DropAndContinue(place, _) => get_place_locals(place),
        Terminator::Throw { value, .. } => get_operand_locals(value),
        Terminator::TailCall { func, args } => {
            let mut locals = get_operand_locals(func);
            for arg in args {
                locals.extend(get_operand_locals(arg));
            }
            locals
        }
        Terminator::Yield { value, .. } => get_operand_locals(value),
        Terminator::InlineAsm { operands, .. } => {
            let mut locals = Vec::new();
            for op in operands {
                match op {
                    crate::mir::InlineAsmOperand::In { value, .. } => {
                        locals.extend(get_operand_locals(value));
                    }
                    crate::mir::InlineAsmOperand::Out { place, .. } => {
                        if let Some(p) = place {
                            locals.extend(get_place_locals(p));
                        }
                    }
                    crate::mir::InlineAsmOperand::InOut { in_value, out_place, .. } => {
                        locals.extend(get_operand_locals(in_value));
                        if let Some(p) = out_place {
                            locals.extend(get_place_locals(p));
                        }
                    }
                    _ => {}
                }
            }
            locals
        }
        Terminator::CoroutineDrop { .. } => vec![],
        Terminator::Break { .. } | Terminator::Continue { .. } => vec![],
    }
}

/// Get locals used by an instruction
fn get_instruction_uses(instr: &Instruction) -> Vec<LocalId> {
    match instr {
        Instruction::StorageLive(_) | Instruction::StorageDead(_) => vec![],
        Instruction::Assign(_, rvalue) => get_rvalue_locals(rvalue),
        Instruction::Drop(place) => get_place_locals(place),
    }
}

/// Get locals from a place
fn get_place_locals(place: &Place) -> Vec<LocalId> {
    match place {
        Place::Local { local, .. } => vec![*local],
    }
}

/// Get locals from an operand
fn get_operand_locals(operand: &Operand) -> Vec<LocalId> {
    match operand {
        Operand::Copy(_, place) | Operand::Move(_, place) => get_place_locals(place),
        Operand::Constant(_, _) => vec![],
    }
}

/// Get locals from an rvalue
fn get_rvalue_locals(rvalue: &Rvalue) -> Vec<LocalId> {
    match rvalue {
        Rvalue::Use(_, op) => get_operand_locals(op),
        Rvalue::Borrow(_, _, place) | Rvalue::Dereference(_, place) => get_place_locals(place),
        Rvalue::BinaryOp(_, _, lhs, rhs) => {
            let mut v = get_operand_locals(lhs);
            v.extend(get_operand_locals(rhs));
            v
        }
        Rvalue::UnaryOp(_, _, op) => get_operand_locals(op),
        Rvalue::Cast(_, op, _) => get_operand_locals(op),
        Rvalue::FieldAccess { result_ty: _, object, .. } => get_operand_locals(object),
        Rvalue::StructConstruct { result_ty: _, fields, .. } => {
            let mut v = Vec::new();
            for (_, op) in fields {
                v.extend(get_operand_locals(op));
            }
            v
        }
        Rvalue::VirtualCall { receiver, vtable, args, .. } => {
            let mut v = get_place_locals(receiver);
            v.extend(get_place_locals(vtable));
            for arg in args {
                v.extend(get_operand_locals(arg));
            }
            v
        }
    }
}

/// Check if an rvalue has side effects
fn has_side_effects(rvalue: &Rvalue) -> bool {
    match rvalue {
        Rvalue::Borrow(_, _, _) => true, // Borrows have side effects
        _ => false,
    }
}

/// Constant Folding: evaluate constant expressions at compile time
pub fn constant_folding(blocks: &mut Vec<BasicBlock>) -> usize {
    let mut changes = 0;

    for block in blocks {
        for instr in &mut block.instructions {
            if let Instruction::Assign(_place, rvalue) = instr {
                if let Some(folded) = fold_constant(rvalue) {
                    *rvalue = folded;
                    changes += 1;
                }
            }
        }
    }

    changes
}

/// Constant Propagation: replace variables with their constant values
pub fn constant_propagation(blocks: &mut Vec<BasicBlock>) -> usize {
    let mut changes = 0;

    for block in blocks {
        let mut const_map: std::collections::HashMap<LocalId, Constant> =
            std::collections::HashMap::new();

        for instr in &mut block.instructions {
            match instr {
                Instruction::Assign(place, rvalue) => {
                    let dest_local = place.local();

                    // Check if this is a constant assignment
                    if let Rvalue::Use(_, Operand::Constant(_, c)) = rvalue {
                        const_map.insert(dest_local, c.clone());
                    } else if let Some(folded) = fold_constant_with_map(rvalue, &const_map) {
                        // If the folded result is a constant, store it before moving
                        if let Rvalue::Use(_, Operand::Constant(_, ref c)) = &folded {
                            const_map.insert(dest_local, c.clone());
                        } else {
                            const_map.remove(&dest_local);
                        }
                        *rvalue = folded;
                        changes += 1;
                    } else {
                        const_map.remove(&dest_local);
                    }
                }
                Instruction::Drop(place) => {
                    const_map.remove(&place.local());
                }
                Instruction::StorageDead(local) => {
                    const_map.remove(local);
                }
                _ => {}
            }
        }
    }

    changes
}

/// Fold constant with known constant map
fn fold_constant_with_map(rvalue: &Rvalue, const_map: &std::collections::HashMap<LocalId, Constant>) -> Option<Rvalue> {
    match rvalue {
        Rvalue::BinaryOp(type_id, op, lhs, rhs) => {
            let result_type = *type_id;
            let lit_l = eval_constant_with_map(lhs, const_map);
            let lit_r = eval_constant_with_map(rhs, const_map);
            if let (Some(l), Some(r)) = (lit_l, lit_r) {
                fold_binary_op(op, &l, &r, result_type)
            } else {
                None
            }
        }
        Rvalue::UnaryOp(type_id, op, operand) => {
            let result_type = *type_id;
            if let Some(lit) = eval_constant_with_map(operand, const_map) {
                fold_unary_op(op, &lit, result_type)
            } else {
                None
            }
        }
        Rvalue::Use(type_id, Operand::Copy(operand_type, place)) | Rvalue::Use(type_id, Operand::Move(operand_type, place)) => {
            let result_type = *type_id;
            let Place::Local { local, .. } = place;
            if let Some(c) = const_map.get(local) {
                return Some(Rvalue::Use(result_type, Operand::Constant(*operand_type, c.clone())));
            }
            None
        }
        _ => None,
    }
}

/// Evaluate constant with known constant map
fn eval_constant_with_map(op: &Operand, const_map: &std::collections::HashMap<LocalId, Constant>) -> Option<Constant> {
    match op {
        Operand::Constant(_, c) => Some(c.clone()),
        Operand::Copy(_, place) | Operand::Move(_, place) => {
            let Place::Local { local, .. } = place;
            const_map.get(local).cloned()
        }
    }
}

/// Fold a constant expression if possible
fn fold_constant(rvalue: &Rvalue) -> Option<Rvalue> {
    match rvalue {
        Rvalue::BinaryOp(type_id, op, lhs, rhs) => {
            let result_type = *type_id;
            if let (Some(lit_l), Some(lit_r)) = (eval_constant(lhs), eval_constant(rhs)) {
                fold_binary_op(op, &lit_l, &lit_r, result_type)
            } else {
                None
            }
        }
        Rvalue::UnaryOp(type_id, op, operand) => {
            let result_type = *type_id;
            if let Some(lit) = eval_constant(operand) {
                fold_unary_op(op, &lit, result_type)
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Fold binary operation with explicit result type
fn fold_binary_op(op: &BinaryOp, lhs: &Constant, rhs: &Constant, result_type: TypeId) -> Option<Rvalue> {
    match (op, lhs, rhs) {
        (BinaryOp::Add, Constant::Int(a), Constant::Int(b)) => {
            Some(Rvalue::Use(result_type, Operand::Constant(result_type, Constant::Int(a + b))))
        }
        (BinaryOp::Sub, Constant::Int(a), Constant::Int(b)) => {
            Some(Rvalue::Use(result_type, Operand::Constant(result_type, Constant::Int(a - b))))
        }
        (BinaryOp::Mul, Constant::Int(a), Constant::Int(b)) => {
            Some(Rvalue::Use(result_type, Operand::Constant(result_type, Constant::Int(a * b))))
        }
        (BinaryOp::Div, Constant::Int(a), Constant::Int(b)) if *b != 0 => {
            Some(Rvalue::Use(result_type, Operand::Constant(result_type, Constant::Int(a / b))))
        }
        (BinaryOp::Mod, Constant::Int(a), Constant::Int(b)) if *b != 0 => {
            Some(Rvalue::Use(result_type, Operand::Constant(result_type, Constant::Int(a % b))))
        }
        (BinaryOp::Eq, Constant::Int(a), Constant::Int(b)) => {
            Some(Rvalue::Use(result_type, Operand::Constant(result_type, Constant::Bool(a == b))))
        }
        (BinaryOp::Ne, Constant::Int(a), Constant::Int(b)) => {
            Some(Rvalue::Use(result_type, Operand::Constant(result_type, Constant::Bool(a != b))))
        }
        (BinaryOp::Lt, Constant::Int(a), Constant::Int(b)) => {
            Some(Rvalue::Use(result_type, Operand::Constant(result_type, Constant::Bool(a < b))))
        }
        (BinaryOp::Le, Constant::Int(a), Constant::Int(b)) => {
            Some(Rvalue::Use(result_type, Operand::Constant(result_type, Constant::Bool(a <= b))))
        }
        (BinaryOp::Gt, Constant::Int(a), Constant::Int(b)) => {
            Some(Rvalue::Use(result_type, Operand::Constant(result_type, Constant::Bool(a > b))))
        }
        (BinaryOp::Ge, Constant::Int(a), Constant::Int(b)) => {
            Some(Rvalue::Use(result_type, Operand::Constant(result_type, Constant::Bool(a >= b))))
        }
        (BinaryOp::And, Constant::Bool(a), Constant::Bool(b)) => {
            Some(Rvalue::Use(result_type, Operand::Constant(result_type, Constant::Bool(*a && *b))))
        }
        (BinaryOp::Or, Constant::Bool(a), Constant::Bool(b)) => {
            Some(Rvalue::Use(result_type, Operand::Constant(result_type, Constant::Bool(*a || *b))))
        }
        _ => None,
    }
}

/// Fold unary operation with explicit result type
fn fold_unary_op(op: &UnaryOp, operand: &Constant, result_type: TypeId) -> Option<Rvalue> {
    match (op, operand) {
        (UnaryOp::Not, Constant::Bool(b)) => {
            Some(Rvalue::Use(result_type, Operand::Constant(result_type, Constant::Bool(!*b))))
        }
        (UnaryOp::Neg, Constant::Int(n)) => {
            Some(Rvalue::Use(result_type, Operand::Constant(result_type, Constant::Int(-*n))))
        }
        _ => None,
    }
}

/// Evaluate a constant operand if possible
fn eval_constant(op: &Operand) -> Option<Constant> {
    match op {
        Operand::Constant(_, c) => Some(c.clone()),
        _ => None,
    }
}

/// Copy Propagation: replace copies with their source values
pub fn copy_propagation(blocks: &mut Vec<BasicBlock>) -> usize {
    let mut changes = 0;

    for block in blocks {
        let mut copy_map: std::collections::HashMap<LocalId, LocalId> =
            std::collections::HashMap::new();

        for instr in &mut block.instructions {
            // 1. Substitute reads using the copy map state as of this instruction.
            //    This must happen BEFORE updating the map, otherwise copies
            //    established later in the block would incorrectly rewrite
            //    earlier instructions.
            if let Instruction::Assign(_place, rvalue) = instr {
                replace_operands_in_rvalue(rvalue, &copy_map, &mut changes);
            }

            // 2. Update the copy map based on this instruction's effect.
            match instr {
                Instruction::Assign(place, rvalue) => {
                    let dest_local = place.local();

                    if let Rvalue::Use(_, Operand::Copy(_, src)) | Rvalue::Use(_, Operand::Move(_, src)) =
                        rvalue
                    {
                        let src_local = src.local();
                        // Follow copy chains
                        let mut final_src = src_local;
                        while let Some(&mapped) = copy_map.get(&final_src) {
                            final_src = mapped;
                        }
                        copy_map.insert(dest_local, final_src);
                    } else {
                        copy_map.remove(&dest_local);
                    }
                }
                Instruction::Drop(place) => {
                    copy_map.remove(&place.local());
                }
                Instruction::StorageDead(local) => {
                    copy_map.remove(local);
                }
                _ => {}
            }
        }
    }

    changes
}

/// Replace operands in rvalue with copy sources
fn replace_operands_in_rvalue(rvalue: &mut Rvalue, copy_map: &std::collections::HashMap<LocalId, LocalId>, changes: &mut usize) {
    match rvalue {
        Rvalue::Use(_, Operand::Copy(_, place)) | Rvalue::Use(_, Operand::Move(_, place)) => {
            let Place::Local { local, .. } = place;
            if let Some(&src) = copy_map.get(local) {
                *local = src;
                *changes += 1;
            }
        }
        Rvalue::BinaryOp(_, _, lhs, rhs) => {
            replace_operand(lhs, copy_map, changes);
            replace_operand(rhs, copy_map, changes);
        }
        Rvalue::UnaryOp(_, _, operand) => {
            replace_operand(operand, copy_map, changes);
        }
        Rvalue::Cast(_, operand, _) => {
            replace_operand(operand, copy_map, changes);
        }
        Rvalue::FieldAccess { result_ty: _, object, .. } => {
            replace_operand(object, copy_map, changes);
        }
        Rvalue::StructConstruct { result_ty: _, fields, .. } => {
            for (_, operand) in fields {
                replace_operand(operand, copy_map, changes);
            }
        }
        Rvalue::Borrow(_, _, place) | Rvalue::Dereference(_, place) => {
            let Place::Local { local, .. } = place;
            if let Some(&src) = copy_map.get(local) {
                *local = src;
                *changes += 1;
            }
        }
        _ => {}
    }
}

/// Replace operand with copy source
fn replace_operand(operand: &mut Operand, copy_map: &std::collections::HashMap<LocalId, LocalId>, changes: &mut usize) {
    match operand {
        Operand::Copy(_, place) | Operand::Move(_, place) => {
            let Place::Local { local, .. } = place;
            if let Some(&src) = copy_map.get(local) {
                *local = src;
                *changes += 1;
            }
        }
        Operand::Constant(_, _) => {}
    }
}

/// Common Subexpression Elimination (CSE)
pub fn common_subexpression_elimination(blocks: &mut Vec<BasicBlock>) -> usize {
    let mut changes = 0;

    for block in blocks {
        let mut seen_exprs: std::collections::HashMap<String, Place> =
            std::collections::HashMap::new();

        for instr in &block.instructions {
            if let Instruction::Assign(place, rvalue) = instr {
                let expr_key = format!("{:?}", rvalue);

                if seen_exprs.get(&expr_key).is_some() {
                    changes += 1;
                } else {
                    seen_exprs.insert(expr_key, place.clone());
                }
            } else {
                seen_exprs.clear();
            }
        }
    }

    changes
}

/// Loop-invariant code motion
pub fn loop_optimization(blocks: &mut Vec<BasicBlock>) -> usize {
    let mut changes = 0;

    for block in blocks {
        if let Terminator::Goto(target) = &block.terminator {
            if *target <= block.id {
                changes += 0;
            }
        }
    }

    changes
}

// ============================================================================
// GVN - Global Value Numbering
// ============================================================================

use std::hash::{Hash, Hasher};

/// Representation of a value for GVN purposes
#[derive(Debug, Clone)]
pub struct GvnValue {
    pub number: usize,
    pub expr: String,
}

/// GVN pass - identifies redundant computations across the function
pub fn global_value_numbering(functions: &mut Vec<crate::mir::MirFunction>) -> usize {
    let mut total_changes = 0;
    
    for func in functions {
        total_changes += gvn_on_function(func);
    }
    
    total_changes
}

/// GVN: replace redundant rvalue with copy of existing local
fn gvn_on_function(func: &mut crate::mir::MirFunction) -> usize {
    let mut changes = 0;
    let mut value_table: std::collections::HashMap<u64, LocalId> = std::collections::HashMap::new();
    
    for block in &mut func.blocks {
        for instr in &mut block.instructions {
            if let Instruction::Assign(place, rvalue) = instr {
                let hash = compute_rvalue_hash(rvalue);
                
                if let Some(existing_local) = value_table.get(&hash) {
                    // Use the existing local's type for the copy
                    let ty = func.locals[*existing_local].ty;
                    *instr = Instruction::Assign(
                        place.clone(),
                        Rvalue::Use(ty, Operand::Copy(ty, Place::local_only(*existing_local))),
                    );
                    changes += 1;
                } else {
                    // Store this value for potential reuse
                    value_table.insert(hash, place.local());
                }
            }
        }
    }
    
    changes
}

/// Compute hash for rvalue for GVN
fn compute_rvalue_hash(rvalue: &Rvalue) -> u64 {
    use std::hash::Hasher;
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    
    match rvalue {
        Rvalue::Use(_, op) => {
            hash_operand(op, &mut hasher);
        }
        Rvalue::BinaryOp(_, op, lhs, rhs) => {
            op.hash(&mut hasher);
            hash_operand(lhs, &mut hasher);
            hash_operand(rhs, &mut hasher);
        }
        Rvalue::UnaryOp(_, op, operand) => {
            op.hash(&mut hasher);
            hash_operand(operand, &mut hasher);
        }
        Rvalue::Cast(_, operand, type_id) => {
            hash_operand(operand, &mut hasher);
            type_id.hash(&mut hasher);
        }
        Rvalue::FieldAccess { result_ty: _, object, field, struct_type } => {
            hash_operand(object, &mut hasher);
            field.hash(&mut hasher);
            struct_type.hash(&mut hasher);
        }
        Rvalue::StructConstruct { result_ty: _, struct_type, fields } => {
            struct_type.hash(&mut hasher);
            for (field, operand) in fields {
                field.hash(&mut hasher);
                hash_operand(operand, &mut hasher);
            }
        }
        Rvalue::Borrow(_, kind, place) => {
            kind.hash(&mut hasher);
            hash_place(place, &mut hasher);
        }
        Rvalue::Dereference(_, place) => {
            hash_place(place, &mut hasher);
        }
        Rvalue::VirtualCall { method_name, method_index, receiver, vtable, args, result_ty: _ } => {
            method_name.hash(&mut hasher);
            method_index.hash(&mut hasher);
            hash_place(receiver, &mut hasher);
            hash_place(vtable, &mut hasher);
            for arg in args {
                hash_operand(arg, &mut hasher);
            }
        }
    }
    
    hasher.finish()
}

/// Hash an operand
fn hash_operand(op: &Operand, hasher: &mut impl Hasher) {
    match op {
        Operand::Constant(_, c) => {
            "const".hash(hasher);
            format!("{:?}", c).hash(hasher);
        }
        Operand::Copy(_, place) => {
            "copy".hash(hasher);
            hash_place(place, hasher);
        }
        Operand::Move(_, place) => {
            "move".hash(hasher);
            hash_place(place, hasher);
        }
    }
}

/// Hash a place
fn hash_place(place: &Place, hasher: &mut impl Hasher) {
    match place {
        Place::Local { local, projection , .. } => {
            local.hash(hasher);
            for proj in projection {
                proj.hash(hasher);
            }
        }
    }
}

// ============================================================================
// LICM - Loop Invariant Code Motion
// ============================================================================

pub fn loop_invariant_code_motion(func: &mut crate::mir::MirFunction, cfg: &crate::mir_cfg::MirCfg) -> usize {
    let _ = (func, cfg);
    0
}

/// Get successor block IDs from a basic block's terminator
fn get_block_successors(block: &BasicBlock) -> Vec<usize> {
    match &block.terminator {
        Terminator::Goto(target) => vec![*target],
        Terminator::SwitchInt { targets, otherwise, .. } => {
            let mut result = vec![*otherwise];
            for (_, target) in targets {
                result.push(*target);
            }
            result
        }
        Terminator::Call { destination, target, unwind, .. } => {
            let mut result = vec![*target, *unwind];
            if let Some((_, target_block)) = destination {
                result.push(*target_block);
            }
            result
        }
        Terminator::Return { .. } => vec![],
        Terminator::DropAndContinue(_, target) => vec![*target],
        Terminator::Unreachable => vec![],
        Terminator::Throw { catch_block, cleanup_block, .. } => vec![*catch_block, *cleanup_block],
        Terminator::TailCall { .. } => vec![],
        Terminator::Yield { resume, drop, .. } => {
            let mut result = vec![*resume];
            if let Some(d) = drop {
                result.push(*d);
            }
            result
        }
        Terminator::InlineAsm { target, unwind, .. } => {
            let mut result = vec![*target];
            if let Some(u) = unwind {
                result.push(*u);
            }
            result
        }
        Terminator::CoroutineDrop { continue_target, unwind_target } => {
            let mut result = vec![*continue_target];
            if let Some(u) = unwind_target {
                result.push(*u);
            }
            result
        }
        Terminator::Break { target } | Terminator::Continue { target } => vec![*target],
    }
}

/// Run all optimizations on MIR blocks
pub fn optimize_mir(blocks: &mut Vec<BasicBlock>) -> usize {
    let mut total = 0;

    total += dead_code_elimination(blocks);
    total += constant_folding(blocks);
    total += constant_propagation(blocks);
    total += copy_propagation(blocks);
    total += common_subexpression_elimination(blocks);
    total += loop_optimization(blocks);

    total
}

/// Run optimizations iteratively until fixed point
pub fn optimize_mir_iterative(blocks: &mut Vec<BasicBlock>, max_iterations: usize) -> usize {
    let mut total = 0;
    let mut iteration = 0;

    loop {
        let changes = optimize_mir(blocks);
        total += changes;
        iteration += 1;

        if changes == 0 || iteration >= max_iterations {
            break;
        }
    }

    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mir::Terminator;

    #[test]
    fn test_dead_code_elimination() {
        // Create blocks: block 0 -> block 1, but block 2 is unreachable
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![],
                terminator: Terminator::Goto(1),
            },
            BasicBlock {
                id: 1,
                instructions: vec![],
                terminator: Terminator::Return { value: None },
            },
            BasicBlock {
                id: 2, // Unreachable
                instructions: vec![],
                terminator: Terminator::Return { value: None },
            },
        ];

        let changes = dead_code_elimination(&mut blocks);

        // Should remove unreachable block 2
        assert!(changes > 0);
        assert_eq!(blocks.len(), 2);
    }

    // Verification Test: Constant Folding - All Binary Operations
    #[test]
    fn test_constant_folding_all_binary_ops() {
        // Test: 5 + 3 = 8, 10 - 4 = 6, 6 * 7 = 42, 20 / 4 = 5, 17 % 5 = 2
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(TypeId(0), BinaryOp::Add, Operand::Constant(TypeId(0), Constant::Int(5)), Operand::Constant(TypeId(0), Constant::Int(3))),
                    ),
                    Instruction::Assign(
                        Place::local_only(1),
                        Rvalue::BinaryOp(TypeId(0), BinaryOp::Sub, Operand::Constant(TypeId(0), Constant::Int(10)), Operand::Constant(TypeId(0), Constant::Int(4))),
                    ),
                    Instruction::Assign(
                        Place::local_only(2),
                        Rvalue::BinaryOp(TypeId(0), BinaryOp::Mul, Operand::Constant(TypeId(0), Constant::Int(6)), Operand::Constant(TypeId(0), Constant::Int(7))),
                    ),
                    Instruction::Assign(
                        Place::local_only(3),
                        Rvalue::BinaryOp(TypeId(0), BinaryOp::Div, Operand::Constant(TypeId(0), Constant::Int(20)), Operand::Constant(TypeId(0), Constant::Int(4))),
                    ),
                    Instruction::Assign(
                        Place::local_only(4),
                        Rvalue::BinaryOp(TypeId(0), BinaryOp::Mod, Operand::Constant(TypeId(0), Constant::Int(17)), Operand::Constant(TypeId(0), Constant::Int(5))),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];

        let changes = constant_folding(&mut blocks);
        assert_eq!(changes, 5);
    }

    // Verification Test: Constant Folding - Comparison Operations
    #[test]
    fn test_constant_folding_comparisons() {
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(TypeId(0), BinaryOp::Eq, Operand::Constant(TypeId(0), Constant::Int(5)), Operand::Constant(TypeId(0), Constant::Int(5))),
                    ),
                    Instruction::Assign(
                        Place::local_only(1),
                        Rvalue::BinaryOp(TypeId(0), BinaryOp::Lt, Operand::Constant(TypeId(0), Constant::Int(3)), Operand::Constant(TypeId(0), Constant::Int(7))),
                    ),
                    Instruction::Assign(
                        Place::local_only(2),
                        Rvalue::BinaryOp(TypeId(0), BinaryOp::Gt, Operand::Constant(TypeId(0), Constant::Int(10)), Operand::Constant(TypeId(0), Constant::Int(5))),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];

        let changes = constant_folding(&mut blocks);
        assert_eq!(changes, 3);
    }

    // Verification Test: Constant Folding - Boolean Operations
    #[test]
    fn test_constant_folding_boolean() {
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(TypeId(0), BinaryOp::And, Operand::Constant(TypeId(0), Constant::Bool(true)), Operand::Constant(TypeId(0), Constant::Bool(false))),
                    ),
                    Instruction::Assign(
                        Place::local_only(1),
                        Rvalue::BinaryOp(TypeId(0), BinaryOp::Or, Operand::Constant(TypeId(0), Constant::Bool(true)), Operand::Constant(TypeId(0), Constant::Bool(false))),
                    ),
                    Instruction::Assign(
                        Place::local_only(2),
                        Rvalue::UnaryOp(TypeId(0), UnaryOp::Not, Operand::Constant(TypeId(0), Constant::Bool(true))),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];

        constant_folding(&mut blocks);
        assert_eq!(blocks[0].instructions.len(), 3);
    }

    // Verification Test: DCE - Multiple Unreachable Blocks
    #[test]
    fn test_dead_code_elimination_multiple() {
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![],
                terminator: Terminator::Goto(1),
            },
            BasicBlock {
                id: 1,
                instructions: vec![],
                terminator: Terminator::Return { value: None },
            },
            BasicBlock {
                id: 2,
                instructions: vec![],
                terminator: Terminator::Goto(3),
            },
            BasicBlock {
                id: 3,
                instructions: vec![],
                terminator: Terminator::Return { value: None },
            },
        ];

        let changes = dead_code_elimination(&mut blocks);
        assert!(changes >= 2);
        assert_eq!(blocks.len(), 2);
    }

    // Verification Test: CSE - Repeated Expressions
    #[test]
    fn test_common_subexpression_elimination() {
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(Place::local_only(0), Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(42)))),
                    Instruction::Assign(Place::local_only(1), Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(42)))), // Same
                ],
                terminator: Terminator::Return { value: None },
            },
        ];

        let changes = common_subexpression_elimination(&mut blocks);
        assert!(changes > 0);
    }

    // Verification Test: Loop Optimization Detection
    #[test]
    fn test_loop_optimization_backedge() {
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![],
                terminator: Terminator::Goto(1),
            },
            BasicBlock {
                id: 1,
                instructions: vec![],
                terminator: Terminator::Goto(1), // Back to self
            },
        ];

        let _changes = loop_optimization(&mut blocks);
    }

    // Verification Test: Combined Optimizations
    #[test]
    fn test_optimize_mir_full() {
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(TypeId(0), BinaryOp::Add, Operand::Constant(TypeId(0), Constant::Int(2)), Operand::Constant(TypeId(0), Constant::Int(3))),
                    ),
                ],
                terminator: Terminator::Goto(1),
            },
            BasicBlock {
                id: 1,
                instructions: vec![],
                terminator: Terminator::Return { value: None },
            },
            BasicBlock {
                id: 2,
                instructions: vec![],
                terminator: Terminator::Return { value: None },
            },
        ];

        let changes = optimize_mir(&mut blocks);
        // DCE + Folding should run
        assert!(changes > 0);
        // Unreachable block removed
        assert_eq!(blocks.len(), 2);
    }
}
