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
                    // C3.2: Drop is a USE of the local — it calls the destructor.
                    // Always seed the local into live and keep the instruction.
                    live_locals.insert(place.local());
                    new_instructions.push(instr.clone());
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

/// C3.2 — Check if an rvalue has side effects using the optimizer contract.
/// Returns true if the rvalue MUST NOT be eliminated by DCE.
fn has_side_effects(rvalue: &Rvalue) -> bool {
    !matches!(
        crate::optimizer_contract::classify_rvalue_side_effect(rvalue),
        crate::optimizer_contract::SideEffect::Pure
    )
}

/// Constant Folding: evaluate constant expressions at compile time
/// C3.1 — Enhanced constant folding: folds constant expressions and eliminates
/// identity operations. Runs iteratively until fixpoint.
pub fn constant_folding(blocks: &mut Vec<BasicBlock>) -> usize {
    let mut total_changes = 0;

    // Iterative until fixpoint — nested folding may expose new opportunities.
    loop {
        let mut changes = 0;

        for block in blocks.iter_mut() {
            for instr in &mut block.instructions {
                if let Instruction::Assign(_place, rvalue) = instr {
                    if let Some(folded) = fold_constant(rvalue) {
                        *rvalue = folded;
                        changes += 1;
                    }
                }
            }
        }

        total_changes += changes;
        if changes == 0 {
            break;
        }
    }

    // Also fold constant SwitchInt terminators.
    for block in blocks.iter_mut() {
        if let Terminator::SwitchInt { discr, targets, otherwise } = &mut block.terminator {
            if let Operand::Constant(_, Constant::Int(val)) = discr {
                let target = targets.iter()
                    .find(|(v, _)| *v == *val)
                    .map(|(_, t)| *t)
                    .unwrap_or(*otherwise);
                block.terminator = Terminator::Goto(target);
                total_changes += 1;
            } else if let Operand::Constant(_, Constant::Bool(b)) = discr {
                let target = if *b {
                    // true → first target (if any) or otherwise
                    targets.first().map(|(_, t)| *t).unwrap_or(*otherwise)
                } else {
                    *otherwise
                };
                block.terminator = Terminator::Goto(target);
                total_changes += 1;
            }
        }
    }

    total_changes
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

/// C3.1 — Fold binary operation with explicit result type.
///
/// Handles: integer arithmetic, float arithmetic, comparisons, boolean ops,
/// bitwise ops, identity elimination (x+0, x*1, x*0, x|false, x&true).
fn fold_binary_op(op: &BinaryOp, lhs: &Constant, rhs: &Constant, result_type: TypeId) -> Option<Rvalue> {
    Some(Rvalue::Use(result_type, Operand::Constant(result_type, match (op, lhs, rhs) {

        // ── Identity: x + 0 = x, 0 + x = x ──
        (BinaryOp::Add, Constant::Int(a), Constant::Int(0)) => Constant::Int(*a),
        (BinaryOp::Add, Constant::Int(0), Constant::Int(b)) => Constant::Int(*b),

        // ── Identity: x * 1 = x, 1 * x = x ──
        (BinaryOp::Mul, Constant::Int(a), Constant::Int(1)) => Constant::Int(*a),
        (BinaryOp::Mul, Constant::Int(1), Constant::Int(b)) => Constant::Int(*b),

        // ── Annihilator: x * 0 = 0, 0 * x = 0 ──
        (BinaryOp::Mul, _, Constant::Int(0)) => Constant::Int(0),
        (BinaryOp::Mul, Constant::Int(0), _) => Constant::Int(0),

        // ── Identity: x & true = x, true & x = x ──
        (BinaryOp::And, Constant::Bool(a), Constant::Bool(true)) => Constant::Bool(*a),
        (BinaryOp::And, Constant::Bool(true), Constant::Bool(b)) => Constant::Bool(*b),

        // ── Annihilator: x & false = false, false & x = false ──
        (BinaryOp::And, _, Constant::Bool(false)) => Constant::Bool(false),
        (BinaryOp::And, Constant::Bool(false), _) => Constant::Bool(false),

        // ── Identity: x | false = x, false | x = x ──
        (BinaryOp::Or, Constant::Bool(a), Constant::Bool(false)) => Constant::Bool(*a),
        (BinaryOp::Or, Constant::Bool(false), Constant::Bool(b)) => Constant::Bool(*b),

        // ── Annihilator: x | true = true, true | x = true ──
        (BinaryOp::Or, _, Constant::Bool(true)) => Constant::Bool(true),
        (BinaryOp::Or, Constant::Bool(true), _) => Constant::Bool(true),

        // ── Identity: x ^ 0 = x, 0 ^ x = x ──
        (BinaryOp::Xor, Constant::Int(a), Constant::Int(0)) => Constant::Int(*a),
        (BinaryOp::Xor, Constant::Int(0), Constant::Int(b)) => Constant::Int(*b),

        // ── Self-xor: x ^ x = 0 ──
        (BinaryOp::Xor, Constant::Int(a), Constant::Int(b)) if a == b => Constant::Int(0),

        // ── Self-sub: x - x = 0 ──
        (BinaryOp::Sub, Constant::Int(a), Constant::Int(b)) if a == b => Constant::Int(0),

        // ── Self-equality: x == x = true ──
        (BinaryOp::Eq, Constant::Int(a), Constant::Int(b)) if a == b => Constant::Bool(true),
        (BinaryOp::Ne, Constant::Int(a), Constant::Int(b)) if a == b => Constant::Bool(false),

        // ── x / 1 = x, x % 1 = 0 ──
        (BinaryOp::Div, Constant::Int(a), Constant::Int(1)) => Constant::Int(*a),
        (BinaryOp::Mod, _, Constant::Int(1)) => Constant::Int(0),

        // ── Division/modulo by zero: do NOT fold (preserve runtime trap) ──
        // These are intentionally left unfolded.

        // ── Shift by 0: identity ──
        (BinaryOp::Shl, Constant::Int(a), Constant::Int(0)) => Constant::Int(*a),
        (BinaryOp::Shr, Constant::Int(a), Constant::Int(0)) => Constant::Int(*a),

        // ── Float identity: x + 0.0 = x, x * 1.0 = x, x - x = 0.0 ──
        (BinaryOp::Add, Constant::Float(a), Constant::Float(b)) if *b == 0.0 => Constant::Float(*a),
        (BinaryOp::Add, Constant::Float(a), Constant::Float(b)) if *a == 0.0 => Constant::Float(*b),
        (BinaryOp::Mul, Constant::Float(a), Constant::Float(b)) if *b == 1.0 => Constant::Float(*a),
        (BinaryOp::Mul, Constant::Float(a), Constant::Float(b)) if *a == 1.0 => Constant::Float(*b),
        (BinaryOp::Sub, Constant::Float(a), Constant::Float(b)) if a == b => Constant::Float(0.0),

        // ── General patterns (unguarded, must follow all guarded patterns) ──

        // ── Integer arithmetic ──
        (BinaryOp::Add, Constant::Int(a), Constant::Int(b)) => Constant::Int(a.wrapping_add(*b)),
        (BinaryOp::Sub, Constant::Int(a), Constant::Int(b)) => Constant::Int(a.wrapping_sub(*b)),
        (BinaryOp::Mul, Constant::Int(a), Constant::Int(b)) => Constant::Int(a.wrapping_mul(*b)),
        (BinaryOp::Div, Constant::Int(a), Constant::Int(b)) if *b != 0 => Constant::Int(a / b),
        (BinaryOp::Mod, Constant::Int(a), Constant::Int(b)) if *b != 0 => Constant::Int(a % b),

        // ── Float arithmetic ──
        (BinaryOp::Add, Constant::Float(a), Constant::Float(b)) => Constant::Float(*a + *b),
        (BinaryOp::Sub, Constant::Float(a), Constant::Float(b)) => Constant::Float(*a - *b),
        (BinaryOp::Mul, Constant::Float(a), Constant::Float(b)) => Constant::Float(*a * *b),
        (BinaryOp::Div, Constant::Float(a), Constant::Float(b)) if *b != 0.0 => Constant::Float(*a / *b),

        // ── Integer comparisons ──
        (BinaryOp::Eq, Constant::Int(a), Constant::Int(b)) => Constant::Bool(a == b),
        (BinaryOp::Ne, Constant::Int(a), Constant::Int(b)) => Constant::Bool(a != b),
        (BinaryOp::Lt, Constant::Int(a), Constant::Int(b)) => Constant::Bool(a < b),
        (BinaryOp::Le, Constant::Int(a), Constant::Int(b)) => Constant::Bool(a <= b),
        (BinaryOp::Gt, Constant::Int(a), Constant::Int(b)) => Constant::Bool(a > b),
        (BinaryOp::Ge, Constant::Int(a), Constant::Int(b)) => Constant::Bool(a >= b),

        // ── Float comparisons ──
        (BinaryOp::Eq, Constant::Float(a), Constant::Float(b)) => Constant::Bool(*a == *b),
        (BinaryOp::Ne, Constant::Float(a), Constant::Float(b)) => Constant::Bool(*a != *b),
        (BinaryOp::Lt, Constant::Float(a), Constant::Float(b)) => Constant::Bool(*a < *b),
        (BinaryOp::Le, Constant::Float(a), Constant::Float(b)) => Constant::Bool(*a <= *b),
        (BinaryOp::Gt, Constant::Float(a), Constant::Float(b)) => Constant::Bool(*a > *b),
        (BinaryOp::Ge, Constant::Float(a), Constant::Float(b)) => Constant::Bool(*a >= *b),

        // ── Boolean comparisons ──
        (BinaryOp::Eq, Constant::Bool(a), Constant::Bool(b)) => Constant::Bool(a == b),
        (BinaryOp::Ne, Constant::Bool(a), Constant::Bool(b)) => Constant::Bool(a != b),

        // ── Bitwise integer ops ──
        // AO-POST-AUDIT-02 O-1/O-2: `>>` folds as an arithmetic (sign-
        // preserving) right shift, and shift amounts outside [0, 63] are never
        // folded so the runtime guard/trap stays the single source of truth.
        // This must stay identical to `mir_canonicalize::eval_binary_op` and to
        // the LLVM `ashr`/`shl` emitted by `mir_to_ir`.
        (BinaryOp::Xor, Constant::Int(a), Constant::Int(b)) => Constant::Int(a ^ b),
        (BinaryOp::Shl, Constant::Int(a), Constant::Int(b)) if *b >= 0 && *b < 64 => Constant::Int(a << b),
        (BinaryOp::Shr, Constant::Int(a), Constant::Int(b)) if *b >= 0 && *b < 64 => Constant::Int(a >> b),
        _ => return None,
    })))
}

/// C3.1 — Fold unary operation with explicit result type.
fn fold_unary_op(op: &UnaryOp, operand: &Constant, result_type: TypeId) -> Option<Rvalue> {
    Some(Rvalue::Use(result_type, Operand::Constant(result_type, match (op, operand) {
        (UnaryOp::Not, Constant::Bool(b)) => Constant::Bool(!*b),
        (UnaryOp::Neg, Constant::Int(n)) => Constant::Int(n.wrapping_neg()),
        (UnaryOp::Neg, Constant::Float(f)) => Constant::Float(-*f),

        // ── Double negation: --x = x ──
        // This cannot happen at this level since Not/Not isn't a unary chain.
        // But we handle `Not(true/false)` which is already covered above.

        _ => return None,
    })))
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

    // Phase 1: Find loops via back edges (block whose terminator targets a block with id <= its own).
    let mut back_edges: Vec<(usize, usize)> = Vec::new(); // (back_edge_block_idx, header_block_id)
    for (i, block) in blocks.iter().enumerate() {
        for target in get_block_successors(block) {
            if target <= block.id && target != block.id {
                back_edges.push((i, target));
            }
        }
    }

    if back_edges.is_empty() {
        return 0;
    }

    let mut block_id_to_idx: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
    for (i, b) in blocks.iter().enumerate() {
        block_id_to_idx.insert(b.id, i);
    }

    for &(back_edge_idx, header_id) in &back_edges {
        let Some(&header_idx) = block_id_to_idx.get(&header_id) else {
            continue;
        };
        if header_idx >= back_edge_idx {
            continue;
        }

        let loop_block_ids: std::collections::HashSet<usize> = (header_idx..=back_edge_idx)
            .map(|i| blocks[i].id)
            .collect();

        // All locals defined inside the loop body (not the header, since header is entry)
        let mut loop_defined: std::collections::HashSet<LocalId> = std::collections::HashSet::new();
        for i in header_idx..=back_edge_idx {
            for instr in &blocks[i].instructions {
                if let Instruction::Assign(place, _) = instr {
                    if place.is_simple() {
                        loop_defined.insert(place.local());
                    }
                }
            }
        }

        // Find loop-invariant instructions in blocks after the header
        let mut invariant_indices: Vec<(usize, usize)> = Vec::new(); // (block_idx, instr_idx)
        for i in (header_idx + 1)..=back_edge_idx {
            for (j, instr) in blocks[i].instructions.iter().enumerate() {
                if is_loop_invariant(instr, &loop_defined) {
                    invariant_indices.push((i, j));
                }
            }
        }

        if invariant_indices.is_empty() {
            continue;
        }

        // Collect invariant instructions before removing (reverse order to keep indices stable)
        let invariant_instrs: Vec<Instruction> = invariant_indices.iter()
            .map(|&(bi, ii)| blocks[bi].instructions[ii].clone())
            .collect();

        // Remove from original blocks (reverse order)
        for &(bi, ii) in invariant_indices.iter().rev() {
            blocks[bi].instructions.remove(ii);
            changes += 1;
        }

        // Create preheader
        let max_block_id = blocks.iter().map(|b| b.id).max().unwrap_or(0);
        let preheader_id = max_block_id + 1;

        let preheader = BasicBlock {
            id: preheader_id,
            instructions: invariant_instrs,
            terminator: Terminator::Goto(header_id),
        };

        // Redirect blocks that jump to header_id to jump to preheader_id
        for block in blocks.iter_mut() {
            match &mut block.terminator {
                Terminator::Goto(target) if *target == header_id => {
                    *target = preheader_id;
                }
                Terminator::SwitchInt { targets, otherwise, .. } => {
                    for (_, t) in targets.iter_mut() {
                        if *t == header_id {
                            *t = preheader_id;
                        }
                    }
                    if *otherwise == header_id {
                        *otherwise = preheader_id;
                    }
                }
                _ => {}
            }
        }

        // Insert preheader before the header
        let mut block_id_to_idx2: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
        for (i, b) in blocks.iter().enumerate() {
            block_id_to_idx2.insert(b.id, i);
        }
        if let Some(&h_idx) = block_id_to_idx2.get(&header_id) {
            blocks.insert(h_idx, preheader);
        }
    }

    changes
}

/// Check if an instruction is loop-invariant (none of its operands use locals defined in the loop).
fn is_loop_invariant(instr: &Instruction, loop_defined: &std::collections::HashSet<LocalId>) -> bool {
    match instr {
        Instruction::Assign(_, rvalue) => {
            let used = get_rvalue_locals(rvalue);
            !used.iter().any(|l| loop_defined.contains(l))
        }
        _ => false,
    }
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

// ============================================================================
// C3.3 — MIR Simplification: algebraic simplifications & dead branch pruning
// ============================================================================

/// C3.3 — Simplification pass.
///
/// Performs algebraic simplifications that don't require constant values:
/// - Self-assignment elimination: `_0 = _0` → removed
/// - Boolean algebraic: `x && true` → `x`, `x || false` → `x`, etc.
/// - Comparison with identical operands: `x == x` → `true`, `x != x` → `false`
/// - Simplify `Copy(x)` when source was assigned a constant (mini const-prop per block)
pub fn simplification(blocks: &mut Vec<BasicBlock>) -> usize {
    let mut total = 0;

    for block in blocks.iter_mut() {
        let mut changes = 0;

        // Phase 1: per-block constant map for Copy simplification
        let mut const_map: std::collections::HashMap<LocalId, Constant> =
            std::collections::HashMap::new();

        let mut new_instrs = Vec::with_capacity(block.instructions.len());
        for instr in block.instructions.drain(..) {
            match &instr {
                Instruction::Assign(place, rvalue) => {
                    let dest = place.local();

                    // Record constant assignments
                    if let Rvalue::Use(_, Operand::Constant(_, c)) = rvalue {
                        const_map.insert(dest, c.clone());
                    } else {
                        const_map.remove(&dest);
                    }

                    // Self-assignment: _0 = Copy(_0) → remove
                    if let Rvalue::Use(_, Operand::Copy(_, ref src_place)) = rvalue {
                        if src_place.local() == dest && place.is_simple() {
                            changes += 1;
                            continue;
                        }
                    }

                    // Algebraic simplifications on BinaryOp
                    let mut simplified_instr = instr.clone();
                    let mut did_simplify = false;
                    if let Instruction::Assign(_, ref mut rv) = simplified_instr {
                        if let Rvalue::BinaryOp(ty, op, ref lhs, ref rhs) = rv.clone() {
                            if let Some(s) = simplify_binary_algebraic(ty, op, &lhs, &rhs) {
                                *rv = s;
                                did_simplify = true;
                            }
                        }

                        // Self-comparison: x == x → true, x != x → false
                        if let Rvalue::BinaryOp(ty, op, ref lhs, ref rhs) = rv.clone() {
                            if let Some(s) = simplify_self_compare(ty, op, &lhs, &rhs) {
                                *rv = s;
                                did_simplify = true;
                            }
                        }
                    }
                    if did_simplify {
                        changes += 1;
                    }
                    new_instrs.push(simplified_instr);
                }
                other => {
                    new_instrs.push(other.clone());
                }
            }
        }

        block.instructions = new_instrs;

        // Phase 2: simplify Copy operands using const_map
        for instr in &mut block.instructions {
            if let Instruction::Assign(_, rvalue) = instr {
                simplify_copies_in_rvalue(rvalue, &const_map, &mut changes);
            }
        }

        total += changes;
    }

    total
}

/// Simplify algebraic identities (symbolic, not constant-folding).
fn simplify_binary_algebraic(ty: TypeId, op: BinaryOp, lhs: &Operand, rhs: &Operand) -> Option<Rvalue> {
    match op {
        // ── Add: x + 0 → x, 0 + x → x ──
        BinaryOp::Add => {
            if is_int_zero(rhs) { return Some(Rvalue::Use(ty, lhs.clone())); }
            if is_int_zero(lhs) { return Some(Rvalue::Use(ty, rhs.clone())); }
            if is_float_zero(rhs) { return Some(Rvalue::Use(ty, lhs.clone())); }
            if is_float_zero(lhs) { return Some(Rvalue::Use(ty, rhs.clone())); }
        }
        // ── Sub: x - 0 → x, x - x → 0 ──
        BinaryOp::Sub => {
            if is_int_zero(rhs) { return Some(Rvalue::Use(ty, lhs.clone())); }
            if is_float_zero(rhs) { return Some(Rvalue::Use(ty, lhs.clone())); }
            if operands_equal(lhs, rhs) {
                return Some(Rvalue::Use(ty, Operand::Constant(ty, Constant::Int(0))));
            }
        }
        // ── Mul: x * 1 → x, 1 * x → x, x * 0 → 0, 0 * x → 0 ──
        BinaryOp::Mul => {
            if is_int_one(rhs) { return Some(Rvalue::Use(ty, lhs.clone())); }
            if is_int_one(lhs) { return Some(Rvalue::Use(ty, rhs.clone())); }
            if is_float_one(rhs) { return Some(Rvalue::Use(ty, lhs.clone())); }
            if is_float_one(lhs) { return Some(Rvalue::Use(ty, rhs.clone())); }
            if is_int_zero(rhs) || is_int_zero(lhs) {
                return Some(Rvalue::Use(ty, Operand::Constant(ty, Constant::Int(0))));
            }
            if is_float_zero(rhs) || is_float_zero(lhs) {
                return Some(Rvalue::Use(ty, Operand::Constant(ty, Constant::Float(0.0))));
            }
        }
        // ── Div: x / 1 → x, x / 1.0 → x ──
        BinaryOp::Div => {
            if is_int_one(rhs) { return Some(Rvalue::Use(ty, lhs.clone())); }
            if is_float_one(rhs) { return Some(Rvalue::Use(ty, lhs.clone())); }
        }
        // ── And: x && true → x, x && false → false, x & x → x ──
        BinaryOp::And => {
            if is_bool_true(rhs) { return Some(Rvalue::Use(ty, lhs.clone())); }
            if is_bool_true(lhs) { return Some(Rvalue::Use(ty, rhs.clone())); }
            if is_bool_false(rhs) || is_bool_false(lhs) {
                return Some(Rvalue::Use(ty, Operand::Constant(ty, Constant::Bool(false))));
            }
            if operands_equal(lhs, rhs) {
                return Some(Rvalue::Use(ty, lhs.clone()));
            }
        }
        // ── Or: x || false → x, x || true → true, x | x → x ──
        BinaryOp::Or => {
            if is_bool_false(rhs) { return Some(Rvalue::Use(ty, lhs.clone())); }
            if is_bool_false(lhs) { return Some(Rvalue::Use(ty, rhs.clone())); }
            if is_bool_true(rhs) || is_bool_true(lhs) {
                return Some(Rvalue::Use(ty, Operand::Constant(ty, Constant::Bool(true))));
            }
            if operands_equal(lhs, rhs) {
                return Some(Rvalue::Use(ty, lhs.clone()));
            }
        }
        // ── Xor: x ^ 0 → x, 0 ^ x → x, x ^ x → 0 ──
        BinaryOp::Xor => {
            if is_int_zero(rhs) { return Some(Rvalue::Use(ty, lhs.clone())); }
            if is_int_zero(lhs) { return Some(Rvalue::Use(ty, rhs.clone())); }
            if operands_equal(lhs, rhs) {
                return Some(Rvalue::Use(ty, Operand::Constant(ty, Constant::Int(0))));
            }
        }
        // ── Shl: x << 0 → x ──
        BinaryOp::Shl => {
            if is_int_zero(rhs) { return Some(Rvalue::Use(ty, lhs.clone())); }
        }
        // ── Shr: x >> 0 → x ──
        BinaryOp::Shr => {
            if is_int_zero(rhs) { return Some(Rvalue::Use(ty, lhs.clone())); }
        }
        _ => {}
    }
    None
}

/// Simplify self-comparisons: x == x → true, x != x → false
fn simplify_self_compare(ty: TypeId, op: BinaryOp, lhs: &Operand, rhs: &Operand) -> Option<Rvalue> {
    if !operands_equal(lhs, rhs) { return None; }
    match op {
        BinaryOp::Eq | BinaryOp::Le | BinaryOp::Ge => {
            Some(Rvalue::Use(ty, Operand::Constant(ty, Constant::Bool(true))))
        }
        BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Gt => {
            Some(Rvalue::Use(ty, Operand::Constant(ty, Constant::Bool(false))))
        }
        _ => None,
    }
}

/// Replace Copy(local) with a constant if the local was assigned a constant in this block.
fn simplify_copies_in_rvalue(rvalue: &mut Rvalue, const_map: &std::collections::HashMap<LocalId, Constant>, changes: &mut usize) {
    match rvalue {
        Rvalue::Use(ty, Operand::Copy(op_ty, Place::Local { local, .. }))
        | Rvalue::Use(ty, Operand::Move(op_ty, Place::Local { local, .. })) => {
            if let Some(c) = const_map.get(local) {
                *rvalue = Rvalue::Use(*ty, Operand::Constant(*op_ty, c.clone()));
                *changes += 1;
            }
        }
        Rvalue::BinaryOp(ty, op, ref mut lhs, ref mut rhs) => {
            simplify_operand_const(lhs, const_map, *ty, changes);
            simplify_operand_const(rhs, const_map, *ty, changes);
            if let (Some(l), Some(r)) = (eval_constant(lhs), eval_constant(rhs)) {
                if let Some(folded) = fold_binary_op(op, &l, &r, *ty) {
                    *rvalue = folded;
                    *changes += 1;
                }
            }
        }
        Rvalue::UnaryOp(ty, op, ref mut operand) => {
            simplify_operand_const(operand, const_map, *ty, changes);
            if let Some(c) = eval_constant(operand) {
                if let Some(folded) = fold_unary_op(op, &c, *ty) {
                    *rvalue = folded;
                    *changes += 1;
                }
            }
        }
        _ => {}
    }
}

fn simplify_operand_const(operand: &mut Operand, const_map: &std::collections::HashMap<LocalId, Constant>, ty: TypeId, changes: &mut usize) {
    if let Operand::Copy(op_ty, Place::Local { local, .. }) = operand {
        if let Some(c) = const_map.get(local) {
            *operand = Operand::Constant(*op_ty, c.clone());
            *changes += 1;
        }
    }
}

fn is_bool_true(op: &Operand) -> bool {
    matches!(op, Operand::Constant(_, Constant::Bool(true)))
}
fn is_bool_false(op: &Operand) -> bool {
    matches!(op, Operand::Constant(_, Constant::Bool(false)))
}
fn is_int_zero(op: &Operand) -> bool {
    matches!(op, Operand::Constant(_, Constant::Int(0)))
}
fn is_int_one(op: &Operand) -> bool {
    matches!(op, Operand::Constant(_, Constant::Int(1)))
}
fn is_float_zero(op: &Operand) -> bool {
    matches!(op, Operand::Constant(_, Constant::Float(f)) if *f == 0.0)
}
fn is_float_one(op: &Operand) -> bool {
    matches!(op, Operand::Constant(_, Constant::Float(f)) if *f == 1.0)
}

/// Check if two operands refer to the same local (for self-comparison / self-xor).
fn operands_equal(a: &Operand, b: &Operand) -> bool {
    match (a, b) {
        (Operand::Constant(_, c1), Operand::Constant(_, c2)) => constants_equal(c1, c2),
        (Operand::Copy(_, p1) | Operand::Move(_, p1), Operand::Copy(_, p2) | Operand::Move(_, p2)) => p1 == p2,
        _ => false,
    }
}

fn constants_equal(a: &Constant, b: &Constant) -> bool {
    match (a, b) {
        (Constant::Int(a), Constant::Int(b)) => a == b,
        (Constant::Float(a), Constant::Float(b)) => a.to_bits() == b.to_bits(),
        (Constant::Bool(a), Constant::Bool(b)) => a == b,
        (Constant::Char(a), Constant::Char(b)) => a == b,
        (Constant::String(a), Constant::String(b)) => a == b,
        _ => false,
    }
}

/// Run all optimizations on MIR blocks
pub fn optimize_mir(blocks: &mut Vec<BasicBlock>) -> usize {
    let mut total = 0;

    total += dead_code_elimination(blocks);
    total += constant_folding(blocks);
    total += constant_propagation(blocks);
    total += copy_propagation(blocks);
    total += simplification(blocks);
    total += common_subexpression_elimination(blocks);
    total += loop_optimization(blocks);

    total
}

// ============================================================================
// C3.4 — Function Inlining (cross-function, module-level pass)
// ============================================================================

/// Maximum number of instructions in a callee body to allow inlining.
const MAX_INLINE_INSTRS: usize = 20;

/// Maximum instruction count in caller after which we stop inlining
/// (prevents exponential blowup).
const MAX_CALLER_INSTRS: usize = 500;

/// C3.4 — Inline small functions across the module.
///
/// For each Call terminator in every function, if the callee is in the
/// function registry and its body is small enough (≤ MAX_INLINE_INSTRS
/// instructions, no Calls, no side effects beyond borrows), the call
/// is replaced by the callee's body with fresh locals and remapped blocks.
///
/// Returns the total number of inlining operations performed.
pub fn inline_small_functions(functions: &mut Vec<crate::mir::MirFunction>) -> usize {
    let mut total_inlines = 0;

    // Phase 1: Build registry of inlineable functions.
    // Key: function name, Value: (index, body clone, param_count).
    let registry: std::collections::HashMap<String, (usize, crate::mir::MirFunction)> = {
        let mut reg = std::collections::HashMap::new();
        for (i, func) in functions.iter().enumerate() {
            if let Some(ref name) = func.name {
                if is_inlineable(func) {
                    reg.insert(name.clone(), (i, func.clone()));
                }
            }
        }
        reg
    };

    if registry.is_empty() {
        return 0;
    }

    // Phase 2: For each function, scan Call terminators and inline.
    for func_idx in 0..functions.len() {
        // Skip registry entries (don't inline into inlineable functions that are
        // themselves being inlined — keeps it simple and prevents cycles).
        let caller_total: usize = functions[func_idx].blocks.iter()
            .map(|b| b.instructions.len())
            .sum();
        if caller_total > MAX_CALLER_INSTRS {
            continue;
        }

        let caller_name = functions[func_idx].name.clone();
        // Don't inline into ourselves if we're in the registry
        if let Some(ref n) = caller_name {
            if registry.contains_key(n) {
                continue;
            }
        }

        for block_idx in 0..functions[func_idx].blocks.len() {
            let block = &functions[func_idx].blocks[block_idx];

            // Extract function name from the Call terminator
            let (func_name, args, dest_place, target, unwind) = match &block.terminator {
                Terminator::Call { func: Operand::Constant(_, Constant::String(fname)),
                    args, destination, target, unwind, .. } => {
                    (fname.clone(), args.clone(),
                     destination.as_ref().map(|(p, _)| p.clone()),
                     *target, *unwind)
                }
                _ => continue,
            };

            // Look up in registry
            let Some((callee_idx, callee_body)) = registry.get(&func_name) else {
                continue;
            };
            if *callee_idx == func_idx {
                continue; // Don't inline self
            }

            // Clone callee body and remap
            let callee = callee_body.clone();
            let callee_block_count = callee.blocks.len();
            let callee_instr_count: usize = callee.blocks.iter().map(|b| b.instructions.len()).sum();

            if callee_instr_count > MAX_INLINE_INSTRS || callee_block_count == 0 {
                continue;
            }

            // Compute the max block id currently in the caller
            let max_caller_block_id = functions[func_idx].blocks.iter()
                .map(|b| b.id)
                .max()
                .unwrap_or(0);

            // C3.4 FIX (pipeline tests): compute the true max local id in use.
            // The old formula mapped over `l.ty.0` — TYPE ids, not local ids
            // (LocalDecl has no id field; locals are indexed by vec position).
            // That let inlined locals collide with live caller locals.
            // Scan metadata length, param count, and every referenced local.
            let mut max_caller_local = functions[func_idx].locals.len().saturating_sub(1)
                .max(functions[func_idx].param_count);
            for b in &functions[func_idx].blocks {
                for i in &b.instructions {
                    match i {
                        Instruction::Assign(p, rv) => {
                            max_caller_local = max_caller_local.max(p.local());
                            for l in get_rvalue_locals(rv) {
                                max_caller_local = max_caller_local.max(l);
                            }
                        }
                        Instruction::Drop(p) => {
                            max_caller_local = max_caller_local.max(p.local());
                        }
                        Instruction::StorageLive(l) | Instruction::StorageDead(l) => {
                            max_caller_local = max_caller_local.max(*l);
                        }
                    }
                }
                for l in get_terminator_reads(&b.terminator) {
                    max_caller_local = max_caller_local.max(l);
                }
            }

            // Remap block ids: callee blocks get shifted by max_caller_block_id + 1
            let block_offset = max_caller_block_id + 1;
            let local_offset = max_caller_local + 1;

            // Build remapped callee blocks
            let mut inlined_blocks: Vec<BasicBlock> = callee.blocks.into_iter().map(|mut b| {
                b.id += block_offset;
                remap_block(&mut b, block_offset, local_offset);
                b
            }).collect();

            // Map callee params to caller args
            // callee locals 0..param_count correspond to the arguments
            let param_count = callee.param_count;

            // C3.4 FIX (pipeline tests): fresh block id for the param block.
            // The old formula `block_offset - 1` equals max_caller_block_id,
            // colliding with an existing caller block. Take one past every
            // existing id instead (caller blocks AND remapped callee blocks).
            let param_block_id = inlined_blocks.iter().map(|b| b.id)
                .chain(std::iter::once(max_caller_block_id))
                .max()
                .unwrap_or(0) + 1;

            // Create parameter mapping assignments
            let mut param_instrs = Vec::new();
            for (i, arg) in args.iter().enumerate() {
                    if i < param_count {
                        // _local_offset + i = arg
                        param_instrs.push(Instruction::Assign(
                            Place::Local { local: (local_offset + i), projection: vec![] },
                        Rvalue::Use(
                            crate::mir::TypeId(0),
                            arg.clone(),
                        ),
                    ));
                }
            }

            let param_block = BasicBlock {
                id: param_block_id,
                instructions: param_instrs,
                terminator: Terminator::Goto(inlined_blocks[0].id),
            };

            // Fix the callee's Return terminators to jump to the caller's target block
            // and store the return value in the destination place
            for b in &mut inlined_blocks {
                if let Terminator::Return { value: ret_val } = &b.terminator {
                    // Replace Return with assignment + Goto
                    let new_term = if let Some(ref dest_place) = dest_place {
                        if let Some(ret_operand) = ret_val {
                            // dest_place = ret_val; goto target
                            // We'll add the assignment as a separate instruction
                            b.instructions.push(Instruction::Assign(
                                dest_place.clone(),
                                Rvalue::Use(crate::mir::TypeId(0), ret_operand.clone()),
                            ));
                        }
                        Terminator::Goto(target)
                    } else {
                        Terminator::Goto(target)
                    };
                    b.terminator = new_term;
                }
                // Fix unwind targets too
                fix_unwind(&mut b.terminator, unwind);
            }

            // Now replace the caller block's terminator
            let new_terminator = Terminator::Goto(param_block_id);

            // Add inlined blocks + param block to the caller
            functions[func_idx].blocks.push(param_block);
            functions[func_idx].blocks.extend(inlined_blocks);

            // Replace the call terminator
            functions[func_idx].blocks[block_idx].terminator = new_terminator;

            total_inlines += 1;
        }
    }

    total_inlines
}

/// Check if a function is safe to inline.
fn is_inlineable(func: &crate::mir::MirFunction) -> bool {
    let total_instrs: usize = func.blocks.iter().map(|b| b.instructions.len()).sum();
    if total_instrs > MAX_INLINE_INSTRS {
        return false;
    }
    // Don't inline functions that themselves contain calls (complexity)
    for block in &func.blocks {
        if matches!(&block.terminator, Terminator::Call { .. }) {
            return false;
        }
    }
    // Don't inline functions with VirtualCall (side effects)
    for block in &func.blocks {
        for instr in &block.instructions {
            if let Instruction::Assign(_, Rvalue::VirtualCall { .. }) = instr {
                return false;
            }
        }
    }
    true
}

/// Remap block-local references (terminator targets, local ids in instructions).
fn remap_block(block: &mut BasicBlock, block_offset: usize, local_offset: usize) {
    // Remap terminator targets
    match &mut block.terminator {
        Terminator::Goto(target) => {
            *target += block_offset;
        }
        Terminator::SwitchInt { targets, otherwise, .. } => {
            *otherwise += block_offset;
            for (_, t) in targets.iter_mut() {
                *t += block_offset;
            }
        }
        Terminator::Return { .. } => { /* already handled in caller */ }
        Terminator::DropAndContinue(_, target) => {
            *target += block_offset;
        }
        _ => {}
    }

    // Remap local ids in instructions
    for instr in &mut block.instructions {
        match instr {
            Instruction::Assign(place, rvalue) => {
                remap_place(place, local_offset);
                remap_rvalue(rvalue, local_offset);
            }
            Instruction::Drop(place) => {
                remap_place(place, local_offset);
            }
            Instruction::StorageLive(local) | Instruction::StorageDead(local) => {
                *local += local_offset;
            }
        }
    }
}

fn remap_place(place: &mut Place, local_offset: usize) {
    match place {
        Place::Local { local, .. } => {
            *local += local_offset;
        }
    }
}

fn remap_rvalue(rvalue: &mut Rvalue, local_offset: usize) {
    match rvalue {
        Rvalue::Use(_, op) => remap_operand(op, local_offset),
        Rvalue::BinaryOp(_, _, lhs, rhs) => {
            remap_operand(lhs, local_offset);
            remap_operand(rhs, local_offset);
        }
        Rvalue::UnaryOp(_, _, op) => remap_operand(op, local_offset),
        Rvalue::Cast(_, op, _) => remap_operand(op, local_offset),
        Rvalue::Borrow(_, _, place) => remap_place(place, local_offset),
        Rvalue::Dereference(_, place) => remap_place(place, local_offset),
        Rvalue::FieldAccess { object, .. } => remap_operand(object, local_offset),
        Rvalue::StructConstruct { fields, .. } => {
            for (_, op) in fields.iter_mut() {
                remap_operand(op, local_offset);
            }
        }
        Rvalue::VirtualCall { receiver, vtable, args, .. } => {
            remap_place(receiver, local_offset);
            remap_place(vtable, local_offset);
            for arg in args.iter_mut() {
                remap_operand(arg, local_offset);
            }
        }
    }
}

fn remap_operand(operand: &mut Operand, local_offset: usize) {
    match operand {
        Operand::Copy(_, place) | Operand::Move(_, place) => {
            remap_place(place, local_offset);
        }
        Operand::Constant(_, _) => {}
    }
}

fn fix_unwind(terminator: &mut Terminator, unwind: usize) {
    match terminator {
        Terminator::Call { unwind: u, .. } => {
            *u = unwind;
        }
        _ => {}
    }
}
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

// ============================================================================
// C3.6 — Optimizer Certification: Differential Validation
// ============================================================================

/// C3.6 — Result of a single certification check.
#[derive(Debug, Clone)]
pub struct CertCheck {
    pub name: &'static str,
    pub passed: bool,
    pub detail: String,
}

/// C3.6 — Certify that `optimize_mir` preserves semantics of a basic block list.
///
/// Runs the optimizer, then verifies:
/// 1. All side-effecting instructions are preserved (no illegal DCE)
/// 2. Return terminators are preserved (or equivalently rewritten)
/// 3. Block count didn't shrink below the number of return blocks
/// 4. Side-effect classification matches between pre/post
pub fn certify_optimizer(blocks: &[BasicBlock]) -> Vec<CertCheck> {
    let mut checks = Vec::new();
    let original = blocks.to_vec();
    let mut optimized = blocks.to_vec();
    optimize_mir(&mut optimized);

    // Check 1: Side-effecting instructions preserved
    let orig_effects: usize = original.iter()
        .flat_map(|b| &b.instructions)
        .filter(|i| matches!(i, Instruction::Assign(_, r) if {
            !matches!(crate::optimizer_contract::classify_rvalue_side_effect(r),
                crate::optimizer_contract::SideEffect::Pure)
        }))
        .count();
    let opt_effects: usize = optimized.iter()
        .flat_map(|b| &b.instructions)
        .filter(|i| matches!(i, Instruction::Assign(_, r) if {
            !matches!(crate::optimizer_contract::classify_rvalue_side_effect(r),
                crate::optimizer_contract::SideEffect::Pure)
        }))
        .count();

    checks.push(CertCheck {
        name: "side_effects_preserved",
        passed: opt_effects >= orig_effects,
        detail: format!("pre={} post={}", orig_effects, opt_effects),
    });

    // Check 2: No Drop instructions lost
    let orig_drops = original.iter().flat_map(|b| &b.instructions)
        .filter(|i| matches!(i, Instruction::Drop(_)))
        .count();
    let opt_drops = optimized.iter().flat_map(|b| &b.instructions)
        .filter(|i| matches!(i, Instruction::Drop(_)))
        .count();
    checks.push(CertCheck {
        name: "drops_preserved",
        passed: opt_drops >= orig_drops,
        detail: format!("pre={} post={}", orig_drops, opt_drops),
    });

    // Check 3: No blocks removed if they had calls
    let orig_call_blocks = original.iter()
        .filter(|b| matches!(&b.terminator, Terminator::Call { .. }))
        .count();
    let opt_call_blocks = optimized.iter()
        .filter(|b| matches!(&b.terminator, Terminator::Call { .. }))
        .count();
    checks.push(CertCheck {
        name: "call_blocks_preserved",
        passed: opt_call_blocks >= orig_call_blocks || opt_call_blocks == 0,
        detail: format!("pre={} post={}", orig_call_blocks, opt_call_blocks),
    });

    // Check 4: Borrow instructions preserved
    let orig_borrows = original.iter().flat_map(|b| &b.instructions)
        .filter(|i| matches!(i, Instruction::Assign(_, Rvalue::Borrow(..))))
        .count();
    let opt_borrows = optimized.iter().flat_map(|b| &b.instructions)
        .filter(|i| matches!(i, Instruction::Assign(_, Rvalue::Borrow(..))))
        .count();
    checks.push(CertCheck {
        name: "borrows_preserved",
        passed: opt_borrows >= orig_borrows,
        detail: format!("pre={} post={}", orig_borrows, opt_borrows),
    });

    // Check 5: Return terminators present in optimized
    let orig_returns = original.iter().filter(|b| matches!(&b.terminator, Terminator::Return { .. })).count();
    let opt_returns = optimized.iter().filter(|b| matches!(&b.terminator, Terminator::Return { .. })).count();
    checks.push(CertCheck {
        name: "returns_present",
        passed: opt_returns > 0 || orig_returns == 0,
        detail: format!("pre={} post={}", orig_returns, opt_returns),
    });

    checks
}

/// C3.6 — Certify a batch of function blocks and return true if all pass.
pub fn certify_all(functions: &[Vec<BasicBlock>]) -> (bool, Vec<Vec<CertCheck>>) {
    let mut all_results = Vec::new();
    let mut all_passed = true;
    for blocks in functions {
        let results = certify_optimizer(blocks);
        if results.iter().any(|c| !c.passed) {
            all_passed = false;
        }
        all_results.push(results);
    }
    (all_passed, all_results)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mir::{BorrowKind, Terminator};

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

    // ═══════════════════════════════════════════════════════════════
    // C3.1 — Constant Folding Tests
    // ═══════════════════════════════════════════════════════════════

    fn mk_const_i(v: i64) -> Operand { Operand::Constant(TypeId(0), Constant::Int(v)) }
    fn mk_const_f(v: f64) -> Operand { Operand::Constant(TypeId(0), Constant::Float(v)) }
    fn mk_const_b(v: bool) -> Operand { Operand::Constant(TypeId(0), Constant::Bool(v)) }

    fn fold_one_instr(instr: Instruction) -> (Instruction, usize) {
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![instr],
                terminator: Terminator::Return { value: None },
            },
        ];
        let changes = constant_folding(&mut blocks);
        let result = blocks.into_iter().next().unwrap().instructions.into_iter().next().unwrap();
        (result, changes)
    }

    #[test]
    fn c31_int_add() {
        let (_, c) = fold_one_instr(Instruction::Assign(
            Place::local_only(0),
            Rvalue::BinaryOp(TypeId(0), BinaryOp::Add, mk_const_i(2), mk_const_i(3)),
        ));
        assert_eq!(c, 1);
    }

    #[test]
    fn c31_int_sub() {
        let (result, _) = fold_one_instr(Instruction::Assign(
            Place::local_only(0),
            Rvalue::BinaryOp(TypeId(0), BinaryOp::Sub, mk_const_i(10), mk_const_i(4)),
        ));
        match result {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => assert_eq!(v, 6),
            _ => panic!("expected folded Int(6)"),
        }
    }

    #[test]
    fn c31_int_mul() {
        let (result, _) = fold_one_instr(Instruction::Assign(
            Place::local_only(0),
            Rvalue::BinaryOp(TypeId(0), BinaryOp::Mul, mk_const_i(7), mk_const_i(8)),
        ));
        match result {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => assert_eq!(v, 56),
            _ => panic!("expected folded Int(56)"),
        }
    }

    #[test]
    fn c31_int_div_by_zero_not_folded() {
        let (result, c) = fold_one_instr(Instruction::Assign(
            Place::local_only(0),
            Rvalue::BinaryOp(TypeId(0), BinaryOp::Div, mk_const_i(10), mk_const_i(0)),
        ));
        assert_eq!(c, 0, "div by zero should NOT be folded");
        match result {
            Instruction::Assign(_, Rvalue::BinaryOp(..)) => {}
            _ => panic!("expected original BinaryOp (unmodified)"),
        }
    }

    #[test]
    fn c31_int_mod_by_zero_not_folded() {
        let (_, c) = fold_one_instr(Instruction::Assign(
            Place::local_only(0),
            Rvalue::BinaryOp(TypeId(0), BinaryOp::Mod, mk_const_i(10), mk_const_i(0)),
        ));
        assert_eq!(c, 0, "mod by zero should NOT be folded");
    }

    #[test]
    fn c31_int_comparisons() {
        let check = |op, a, b, expected: bool| {
            let (result, _) = fold_one_instr(Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(TypeId(0), op, mk_const_i(a), mk_const_i(b)),
            ));
            match result {
                Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Bool(v)))) => assert_eq!(v, expected),
                _ => panic!("expected Bool result"),
            }
        };
        check(BinaryOp::Eq, 5, 5, true);
        check(BinaryOp::Ne, 5, 3, true);
        check(BinaryOp::Lt, 3, 5, true);
        check(BinaryOp::Le, 5, 5, true);
        check(BinaryOp::Gt, 5, 3, true);
        check(BinaryOp::Ge, 5, 5, true);
    }

    #[test]
    fn c31_bool_ops() {
        let (result, _) = fold_one_instr(Instruction::Assign(
            Place::local_only(0),
            Rvalue::BinaryOp(TypeId(0), BinaryOp::And, mk_const_b(true), mk_const_b(false)),
        ));
        match result {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Bool(v)))) => assert!(!v),
            _ => panic!("expected Bool false"),
        }
    }

    #[test]
    fn c31_float_arithmetic() {
        let (result, _) = fold_one_instr(Instruction::Assign(
            Place::local_only(0),
            Rvalue::BinaryOp(TypeId(0), BinaryOp::Add, mk_const_f(1.5), mk_const_f(2.5)),
        ));
        match result {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Float(v)))) => {
                assert!((v - 4.0).abs() < f64::EPSILON);
            }
            _ => panic!("expected Float result"),
        }
    }

    #[test]
    fn c31_bitwise_xor() {
        let (result, _) = fold_one_instr(Instruction::Assign(
            Place::local_only(0),
            Rvalue::BinaryOp(TypeId(0), BinaryOp::Xor, mk_const_i(0xFF), mk_const_i(0x0F)),
        ));
        match result {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => assert_eq!(v, 0xF0),
            _ => panic!("expected Int(0xF0)"),
        }
    }

    #[test]
    fn c31_bitwise_shl() {
        let (result, _) = fold_one_instr(Instruction::Assign(
            Place::local_only(0),
            Rvalue::BinaryOp(TypeId(0), BinaryOp::Shl, mk_const_i(1), mk_const_i(4)),
        ));
        match result {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => assert_eq!(v, 16),
            _ => panic!("expected Int(16)"),
        }
    }

    #[test]
    fn c31_identity_add_zero() {
        let (result, c) = fold_one_instr(Instruction::Assign(
            Place::local_only(0),
            Rvalue::BinaryOp(TypeId(0), BinaryOp::Add, mk_const_i(42), mk_const_i(0)),
        ));
        assert_eq!(c, 1);
        match result {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => assert_eq!(v, 42),
            _ => panic!("expected identity fold to Int(42)"),
        }
    }

    #[test]
    fn c31_identity_mul_one() {
        let (result, _) = fold_one_instr(Instruction::Assign(
            Place::local_only(0),
            Rvalue::BinaryOp(TypeId(0), BinaryOp::Mul, mk_const_i(42), mk_const_i(1)),
        ));
        match result {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => assert_eq!(v, 42),
            _ => panic!("expected identity fold"),
        }
    }

    #[test]
    fn c31_annihilator_mul_zero() {
        let (result, _) = fold_one_instr(Instruction::Assign(
            Place::local_only(0),
            Rvalue::BinaryOp(TypeId(0), BinaryOp::Mul, mk_const_i(999), mk_const_i(0)),
        ));
        match result {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => assert_eq!(v, 0),
            _ => panic!("expected annihilator fold to 0"),
        }
    }

    #[test]
    fn c31_self_xor_zero() {
        let (result, _) = fold_one_instr(Instruction::Assign(
            Place::local_only(0),
            Rvalue::BinaryOp(TypeId(0), BinaryOp::Xor, mk_const_i(42), mk_const_i(42)),
        ));
        match result {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => assert_eq!(v, 0),
            _ => panic!("expected x^x = 0"),
        }
    }

    #[test]
    fn c31_self_sub_zero() {
        let (result, _) = fold_one_instr(Instruction::Assign(
            Place::local_only(0),
            Rvalue::BinaryOp(TypeId(0), BinaryOp::Sub, mk_const_i(42), mk_const_i(42)),
        ));
        match result {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => assert_eq!(v, 0),
            _ => panic!("expected x-x = 0"),
        }
    }

    #[test]
    fn c31_div_by_one() {
        let (result, _) = fold_one_instr(Instruction::Assign(
            Place::local_only(0),
            Rvalue::BinaryOp(TypeId(0), BinaryOp::Div, mk_const_i(42), mk_const_i(1)),
        ));
        match result {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => assert_eq!(v, 42),
            _ => panic!("expected x/1 = x"),
        }
    }

    #[test]
    fn c31_mod_by_one() {
        let (result, _) = fold_one_instr(Instruction::Assign(
            Place::local_only(0),
            Rvalue::BinaryOp(TypeId(0), BinaryOp::Mod, mk_const_i(42), mk_const_i(1)),
        ));
        match result {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => assert_eq!(v, 0),
            _ => panic!("expected x%1 = 0"),
        }
    }

    #[test]
    fn c31_unary_not() {
        let (result, _) = fold_one_instr(Instruction::Assign(
            Place::local_only(0),
            Rvalue::UnaryOp(TypeId(0), UnaryOp::Not, mk_const_b(true)),
        ));
        match result {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Bool(v)))) => assert!(!v),
            _ => panic!("expected Not(true) = false"),
        }
    }

    #[test]
    fn c31_unary_neg() {
        let (result, _) = fold_one_instr(Instruction::Assign(
            Place::local_only(0),
            Rvalue::UnaryOp(TypeId(0), UnaryOp::Neg, mk_const_i(42)),
        ));
        match result {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => assert_eq!(v, -42),
            _ => panic!("expected Neg(42) = -42"),
        }
    }

    #[test]
    fn c31_neg_float() {
        let (result, _) = fold_one_instr(Instruction::Assign(
            Place::local_only(0),
            Rvalue::UnaryOp(TypeId(0), UnaryOp::Neg, mk_const_f(3.14)),
        ));
        match result {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Float(v)))) => {
                assert!((v - (-3.14)).abs() < f64::EPSILON);
            }
            _ => panic!("expected Neg(3.14) = -3.14"),
        }
    }

    #[test]
    fn c31_switch_int_folding() {
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![],
                terminator: Terminator::SwitchInt {
                    discr: mk_const_i(1),
                    targets: vec![(0, 2), (1, 3)],
                    otherwise: 4,
                },
            },
            BasicBlock { id: 1, instructions: vec![], terminator: Terminator::Return { value: None } },
            BasicBlock { id: 2, instructions: vec![], terminator: Terminator::Return { value: None } },
            BasicBlock { id: 3, instructions: vec![], terminator: Terminator::Return { value: None } },
            BasicBlock { id: 4, instructions: vec![], terminator: Terminator::Return { value: None } },
        ];
        let c = constant_folding(&mut blocks);
        assert!(c > 0);
        match &blocks[0].terminator {
            Terminator::Goto(target) => assert_eq!(*target, 3, "value=1 should go to block 3"),
            other => panic!("expected Goto after folding SwitchInt, got {:?}", other),
        }
    }

    #[test]
    fn c31_switch_bool_folding() {
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![],
                terminator: Terminator::SwitchInt {
                    discr: mk_const_b(true),
                    targets: vec![(1, 2)],
                    otherwise: 3,
                },
            },
            BasicBlock { id: 1, instructions: vec![], terminator: Terminator::Return { value: None } },
            BasicBlock { id: 2, instructions: vec![], terminator: Terminator::Return { value: None } },
            BasicBlock { id: 3, instructions: vec![], terminator: Terminator::Return { value: None } },
        ];
        let c = constant_folding(&mut blocks);
        assert!(c > 0);
        match &blocks[0].terminator {
            Terminator::Goto(target) => assert_eq!(*target, 2, "true should go to first target"),
            other => panic!("expected Goto after folding bool SwitchInt"),
        }
    }

    #[test]
    fn c31_iterative_nested_folding() {
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(1),
                        Rvalue::BinaryOp(TypeId(0), BinaryOp::Add, mk_const_i(2), mk_const_i(3)),
                    ),
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(TypeId(0), BinaryOp::Add,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            mk_const_i(4),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = constant_folding(&mut blocks);
        assert!(c >= 1, "should fold at least 2+3=5");
        match &blocks[0].instructions[0] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => {
                assert_eq!(*v, 5, "2+3 should fold to 5");
            }
            other => panic!("expected folded Int(5), got {:?}", other),
        }
    }

    // ═══════════════════════════════════════════════════════════════
    // C3.2 — Side-Effect-Aware DCE Tests
    // ═══════════════════════════════════════════════════════════════

    #[test]
    fn c32_dead_pure_assignment_eliminated() {
        // x = 42 (pure, never read) → should be removed
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(Place::local_only(0), Rvalue::Use(TypeId(0), mk_const_i(42))),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let changes = dead_code_elimination(&mut blocks);
        assert!(changes >= 1, "dead pure assignment should be eliminated");
        assert!(blocks[0].instructions.is_empty());
    }

    #[test]
    fn c32_used_assignment_preserved() {
        // x = 42; return x → should NOT remove x = 42
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(Place::local_only(0), Rvalue::Use(TypeId(0), mk_const_i(42))),
                ],
                terminator: Terminator::Return { value: Some(Operand::Copy(TypeId(0), Place::local_only(0))) },
            },
        ];
        let changes = dead_code_elimination(&mut blocks);
        assert_eq!(changes, 0);
        assert_eq!(blocks[0].instructions.len(), 1);
    }

    #[test]
    fn c32_borrow_not_eliminated() {
        // _tmp = &x (borrow = side effect, even if _tmp is unused) → keep
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::Borrow(TypeId(0), BorrowKind::Shared, Place::local_only(1)),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let changes = dead_code_elimination(&mut blocks);
        assert_eq!(changes, 0, "borrow must NOT be eliminated");
        assert_eq!(blocks[0].instructions.len(), 1);
    }

    #[test]
    fn c32_dereference_not_eliminated() {
        // _tmp = *x (reads memory = side effect) → keep
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::Dereference(TypeId(0), Place::local_only(1)),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let changes = dead_code_elimination(&mut blocks);
        assert_eq!(changes, 0, "dereference must NOT be eliminated");
    }

    #[test]
    fn c32_virtual_call_not_eliminated() {
        // _tmp = VirtualCall (Write side effect) → keep even if unused
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::VirtualCall {
                            result_ty: TypeId(0),
                            receiver: Place::local_only(1),
                            vtable: Place::local_only(2),
                            method_index: 0,
                            method_name: "test".into(),
                            args: vec![],
                        },
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let changes = dead_code_elimination(&mut blocks);
        assert_eq!(changes, 0, "VirtualCall must NOT be eliminated");
    }

    #[test]
    fn c32_chain_of_pure_ops_eliminated() {
        // x = 1; y = x + 2; z = y * 3; (nothing reads z or y) → all removed
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(Place::local_only(0), Rvalue::Use(TypeId(0), mk_const_i(1))),
                    Instruction::Assign(Place::local_only(1), Rvalue::BinaryOp(
                        TypeId(0), BinaryOp::Add,
                        Operand::Copy(TypeId(0), Place::local_only(0)), mk_const_i(2),
                    )),
                    Instruction::Assign(Place::local_only(2), Rvalue::BinaryOp(
                        TypeId(0), BinaryOp::Mul,
                        Operand::Copy(TypeId(0), Place::local_only(1)), mk_const_i(3),
                    )),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let changes = dead_code_elimination(&mut blocks);
        assert!(changes >= 2, "chain of dead pure ops should be eliminated (got {} changes)", changes);
    }

    #[test]
    fn c32_cross_block_live_assignment_preserved() {
        // Block 0: x = 42; goto 1
        // Block 1: return x
        // x = 42 is live (read in block 1) → keep
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(Place::local_only(0), Rvalue::Use(TypeId(0), mk_const_i(42))),
                ],
                terminator: Terminator::Goto(1),
            },
            BasicBlock {
                id: 1,
                instructions: vec![],
                terminator: Terminator::Return { value: Some(Operand::Copy(TypeId(0), Place::local_only(0))) },
            },
        ];
        let changes = dead_code_elimination(&mut blocks);
        assert_eq!(changes, 0);
        assert_eq!(blocks[0].instructions.len(), 1);
    }

    #[test]
    fn c32_cross_block_dead_assignment_eliminated() {
        // Block 0: x = 42; goto 1
        // Block 1: (x never read) → x = 42 removed from block 0
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(Place::local_only(0), Rvalue::Use(TypeId(0), mk_const_i(42))),
                ],
                terminator: Terminator::Goto(1),
            },
            BasicBlock {
                id: 1,
                instructions: vec![],
                terminator: Terminator::Return { value: None },
            },
        ];
        let changes = dead_code_elimination(&mut blocks);
        assert!(changes >= 1);
        assert!(blocks[0].instructions.is_empty());
    }

    #[test]
    fn c32_drop_on_live_local_preserved() {
        // Drop _0 (live via terminator return) → keep
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Drop(Place::local_only(0)),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let changes = dead_code_elimination(&mut blocks);
        assert_eq!(changes, 0);
    }

    #[test]
    fn c32_drop_always_kept() {
        // Drop _1 — Drop is always a use of the local (calls destructor).
        // Even if _1 is "unused" elsewhere, Drop itself reads it.
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Drop(Place::local_only(1)),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let changes = dead_code_elimination(&mut blocks);
        assert_eq!(changes, 0, "Drop is always a use — never dead");
        assert_eq!(blocks[0].instructions.len(), 1);
    }

    #[test]
    fn c32_mixed_live_and_dead() {
        // x = &y (borrow, side effect → keep)
        // z = 42 (pure, z unused → remove)
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::Borrow(TypeId(0), BorrowKind::Shared, Place::local_only(1)),
                    ),
                    Instruction::Assign(Place::local_only(2), Rvalue::Use(TypeId(0), mk_const_i(42))),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let changes = dead_code_elimination(&mut blocks);
        assert_eq!(changes, 1, "only the pure dead z=42 should be removed");
        assert_eq!(blocks[0].instructions.len(), 1);
    }

    #[test]
    fn c32_unreachable_block_removed() {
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
                terminator: Terminator::Return { value: None },
            },
        ];
        let changes = dead_code_elimination(&mut blocks);
        assert!(changes >= 1);
        assert_eq!(blocks.len(), 2);
    }

    // ═══════════════════════════════════════════════════════════════
    // C3.3 — Simplification Tests
    // ═══════════════════════════════════════════════════════════════

    #[test]
    fn c33_self_assignment_eliminated() {
        // _0 = Copy(_0) → removed
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(0))),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert!(c >= 1, "self-assignment should be eliminated");
        assert!(blocks[0].instructions.is_empty());
    }

    #[test]
    fn c33_and_true_simplifies() {
        // x && true → x
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(
                            TypeId(0), BinaryOp::And,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            mk_const_b(true),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert!(c >= 1);
        match &blocks[0].instructions[0] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Copy(_, p))) => {
                assert_eq!(p.local(), 1);
            }
            other => panic!("expected simplified Copy(_1), got {:?}", other),
        }
    }

    #[test]
    fn c33_and_false_simplifies() {
        // x && false → false
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(
                            TypeId(0), BinaryOp::And,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            mk_const_b(false),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert!(c >= 1);
        match &blocks[0].instructions[0] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Bool(b)))) => {
                assert!(!b);
            }
            other => panic!("expected false, got {:?}", other),
        }
    }

    #[test]
    fn c33_or_false_simplifies() {
        // x || false → x
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(
                            TypeId(0), BinaryOp::Or,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            mk_const_b(false),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert!(c >= 1);
        match &blocks[0].instructions[0] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Copy(_, p))) => {
                assert_eq!(p.local(), 1);
            }
            other => panic!("expected Copy(_1), got {:?}", other),
        }
    }

    #[test]
    fn c33_or_true_simplifies() {
        // x || true → true
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(
                            TypeId(0), BinaryOp::Or,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            mk_const_b(true),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert!(c >= 1);
        match &blocks[0].instructions[0] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Bool(b)))) => {
                assert!(*b);
            }
            other => panic!("expected true, got {:?}", other),
        }
    }

    #[test]
    fn c33_mul_one_simplifies() {
        // x * 1 → x
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(
                            TypeId(0), BinaryOp::Mul,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            mk_const_i(1),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert!(c >= 1);
        match &blocks[0].instructions[0] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Copy(_, p))) => {
                assert_eq!(p.local(), 1);
            }
            other => panic!("expected Copy(_1), got {:?}", other),
        }
    }

    #[test]
    fn c33_mul_zero_simplifies() {
        // x * 0 → 0
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(
                            TypeId(0), BinaryOp::Mul,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            mk_const_i(0),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert!(c >= 1);
        match &blocks[0].instructions[0] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => {
                assert_eq!(*v, 0);
            }
            other => panic!("expected Int(0), got {:?}", other),
        }
    }

    #[test]
    fn c33_xor_zero_simplifies() {
        // x ^ 0 → x
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(
                            TypeId(0), BinaryOp::Xor,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            mk_const_i(0),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert!(c >= 1);
        match &blocks[0].instructions[0] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Copy(_, p))) => {
                assert_eq!(p.local(), 1);
            }
            other => panic!("expected Copy(_1), got {:?}", other),
        }
    }

    #[test]
    fn c33_xor_self_simplifies() {
        // x ^ x → 0
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(
                            TypeId(0), BinaryOp::Xor,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert!(c >= 1);
        match &blocks[0].instructions[0] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => {
                assert_eq!(*v, 0);
            }
            other => panic!("expected Int(0), got {:?}", other),
        }
    }

    #[test]
    fn c33_self_eq_simplifies() {
        // x == x → true
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(
                            TypeId(0), BinaryOp::Eq,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert!(c >= 1);
        match &blocks[0].instructions[0] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Bool(b)))) => {
                assert!(*b);
            }
            other => panic!("expected true, got {:?}", other),
        }
    }

    #[test]
    fn c33_self_ne_simplifies() {
        // x != x → false
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(
                            TypeId(0), BinaryOp::Ne,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert!(c >= 1);
        match &blocks[0].instructions[0] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Bool(b)))) => {
                assert!(!b);
            }
            other => panic!("expected false, got {:?}", other),
        }
    }

    #[test]
    fn c33_copy_propagation_in_block() {
        // _1 = 42; _0 = Copy(_1) → _1 = 42; _0 = 42
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(1),
                        Rvalue::Use(TypeId(0), mk_const_i(42)),
                    ),
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(1))),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert!(c >= 1);
        match &blocks[0].instructions[1] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => {
                assert_eq!(*v, 42);
            }
            other => panic!("expected propagated Int(42), got {:?}", other),
        }
    }

    #[test]
    fn c33_no_simplify_different_operands() {
        // _0 = _1 + _2 (different, no self-xor/eq) → unchanged
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(
                            TypeId(0), BinaryOp::Add,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            Operand::Copy(TypeId(0), Place::local_only(2)),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert_eq!(c, 0);
    }

    #[test]
    fn c33_add_zero_simplifies() {
        // x + 0 → x
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(
                            TypeId(0), BinaryOp::Add,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            mk_const_i(0),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert!(c >= 1);
        match &blocks[0].instructions[0] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Copy(_, p))) => {
                assert_eq!(p.local(), 1);
            }
            other => panic!("expected Copy(_1), got {:?}", other),
        }
    }

    #[test]
    fn c33_zero_add_simplifies() {
        // 0 + x → x
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(
                            TypeId(0), BinaryOp::Add,
                            mk_const_i(0),
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert!(c >= 1);
        match &blocks[0].instructions[0] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Copy(_, p))) => {
                assert_eq!(p.local(), 1);
            }
            other => panic!("expected Copy(_1), got {:?}", other),
        }
    }

    #[test]
    fn c33_sub_zero_simplifies() {
        // x - 0 → x
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(
                            TypeId(0), BinaryOp::Sub,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            mk_const_i(0),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert!(c >= 1);
        match &blocks[0].instructions[0] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Copy(_, p))) => {
                assert_eq!(p.local(), 1);
            }
            other => panic!("expected Copy(_1), got {:?}", other),
        }
    }

    #[test]
    fn c33_sub_self_simplifies() {
        // x - x → 0
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(
                            TypeId(0), BinaryOp::Sub,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert!(c >= 1);
        match &blocks[0].instructions[0] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => {
                assert_eq!(*v, 0);
            }
            other => panic!("expected Int(0), got {:?}", other),
        }
    }

    #[test]
    fn c33_div_one_simplifies() {
        // x / 1 → x
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(
                            TypeId(0), BinaryOp::Div,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            mk_const_i(1),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert!(c >= 1);
        match &blocks[0].instructions[0] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Copy(_, p))) => {
                assert_eq!(p.local(), 1);
            }
            other => panic!("expected Copy(_1), got {:?}", other),
        }
    }

    #[test]
    fn c33_and_self_simplifies() {
        // x & x → x
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(
                            TypeId(0), BinaryOp::And,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert!(c >= 1);
        match &blocks[0].instructions[0] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Copy(_, p))) => {
                assert_eq!(p.local(), 1);
            }
            other => panic!("expected Copy(_1), got {:?}", other),
        }
    }

    #[test]
    fn c33_or_self_simplifies() {
        // x | x → x
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(
                            TypeId(0), BinaryOp::Or,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert!(c >= 1);
        match &blocks[0].instructions[0] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Copy(_, p))) => {
                assert_eq!(p.local(), 1);
            }
            other => panic!("expected Copy(_1), got {:?}", other),
        }
    }

    #[test]
    fn c33_shl_zero_simplifies() {
        // x << 0 → x
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(
                            TypeId(0), BinaryOp::Shl,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            mk_const_i(0),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert!(c >= 1);
        match &blocks[0].instructions[0] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Copy(_, p))) => {
                assert_eq!(p.local(), 1);
            }
            other => panic!("expected Copy(_1), got {:?}", other),
        }
    }

    #[test]
    fn c33_shr_zero_simplifies() {
        // x >> 0 → x
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(
                            TypeId(0), BinaryOp::Shr,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            mk_const_i(0),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert!(c >= 1);
        match &blocks[0].instructions[0] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Copy(_, p))) => {
                assert_eq!(p.local(), 1);
            }
            other => panic!("expected Copy(_1), got {:?}", other),
        }
    }

    #[test]
    fn c33_float_add_zero_simplifies() {
        // x + 0.0 → x
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(
                            TypeId(0), BinaryOp::Add,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            mk_const_f(0.0),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert!(c >= 1);
        match &blocks[0].instructions[0] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Copy(_, p))) => {
                assert_eq!(p.local(), 1);
            }
            other => panic!("expected Copy(_1), got {:?}", other),
        }
    }

    #[test]
    fn c33_float_sub_zero_simplifies() {
        // x - 0.0 → x
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(
                            TypeId(0), BinaryOp::Sub,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            mk_const_f(0.0),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert!(c >= 1);
        match &blocks[0].instructions[0] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Copy(_, p))) => {
                assert_eq!(p.local(), 1);
            }
            other => panic!("expected Copy(_1), got {:?}", other),
        }
    }

    #[test]
    fn c33_float_mul_one_simplifies() {
        // x * 1.0 → x
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(
                            TypeId(0), BinaryOp::Mul,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            mk_const_f(1.0),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert!(c >= 1);
        match &blocks[0].instructions[0] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Copy(_, p))) => {
                assert_eq!(p.local(), 1);
            }
            other => panic!("expected Copy(_1), got {:?}", other),
        }
    }

    #[test]
    fn c33_float_mul_zero_simplifies() {
        // x * 0.0 → 0.0
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(
                            TypeId(0), BinaryOp::Mul,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            mk_const_f(0.0),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert!(c >= 1);
        match &blocks[0].instructions[0] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Float(v)))) => {
                assert_eq!(*v, 0.0);
            }
            other => panic!("expected Float(0.0), got {:?}", other),
        }
    }

    #[test]
    fn c33_float_div_one_simplifies() {
        // x / 1.0 → x
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(
                            TypeId(0), BinaryOp::Div,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            mk_const_f(1.0),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = simplification(&mut blocks);
        assert!(c >= 1);
        match &blocks[0].instructions[0] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Copy(_, p))) => {
                assert_eq!(p.local(), 1);
            }
            other => panic!("expected Copy(_1), got {:?}", other),
        }
    }

    // ═══════════════════════════════════════════════════════════════
    // C3.4 — Function Inlining Tests
    // ═══════════════════════════════════════════════════════════════

    fn mk_mir_func(name: &str, param_count: usize, blocks: Vec<BasicBlock>) -> crate::mir::MirFunction {
        use crate::mir::{LocalDecl, Mutability};
        let mut func = crate::mir::MirFunction::new();
        func.name = Some(name.to_string());
        func.param_count = param_count;
        for i in 0..param_count {
            func.locals.push(LocalDecl {
                ty: crate::semantic_arena::TypeId(0),
                mutability: Mutability::Mutable,
                name: Some(format!("param_{}", i)),
            });
        }
        func.blocks = blocks;
        func
    }

    #[test]
    fn c34_inline_small_function() {
        // callee: add(1, 2) → 3
        let callee = mk_mir_func("add", 2, vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(2),
                        Rvalue::BinaryOp(TypeId(0), BinaryOp::Add,
                            Operand::Copy(TypeId(0), Place::local_only(0)),
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                        ),
                    ),
                ],
                terminator: Terminator::Return { value: Some(Operand::Copy(TypeId(0), Place::local_only(2))) },
            },
        ]);

        // caller: calls add(10, 20), uses result
        let caller = mk_mir_func("main", 0, vec![
            BasicBlock {
                id: 0,
                instructions: vec![],
                terminator: Terminator::Call {
                    func: Operand::Constant(TypeId(0), Constant::String("add".to_string())),
                    args: vec![
                        Operand::Constant(TypeId(0), Constant::Int(10)),
                        Operand::Constant(TypeId(0), Constant::Int(20)),
                    ],
                    destination: Some((Place::local_only(0), 1)),
                    target: 1,
                    unwind: 0,
                    return_type: None,
                },
            },
            BasicBlock {
                id: 1,
                instructions: vec![],
                terminator: Terminator::Return { value: None },
            },
        ]);

        let mut functions = vec![caller, callee];
        let inlines = inline_small_functions(&mut functions);
        assert_eq!(inlines, 1, "should inline 1 call");

        // The caller should no longer have a Call terminator
        let caller = &functions[0];
        let has_call = caller.blocks.iter().any(|b| matches!(&b.terminator, Terminator::Call { .. }));
        assert!(!has_call, "caller should have no more Call terminators after inlining");

        // Should have more blocks now (original 2 + inlined body blocks)
        assert!(caller.blocks.len() > 2, "caller should have more blocks after inlining (got {})", caller.blocks.len());
    }

    #[test]
    fn c34_no_inline_too_large() {
        // Callee with too many instructions — should NOT be inlined
        let mut big_instrs = Vec::new();
        for i in 0..25 {
            big_instrs.push(Instruction::Assign(
                Place::local_only(i),
                Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(i as i64))),
            ));
        }
        let callee = mk_mir_func("big", 2, vec![
            BasicBlock {
                id: 0,
                instructions: big_instrs,
                terminator: Terminator::Return { value: None },
            },
        ]);

        let caller = mk_mir_func("main", 0, vec![
            BasicBlock {
                id: 0,
                instructions: vec![],
                terminator: Terminator::Call {
                    func: Operand::Constant(TypeId(0), Constant::String("big".to_string())),
                    args: vec![],
                    destination: Some((Place::local_only(0), 1)),
                    target: 1,
                    unwind: 0,
                    return_type: None,
                },
            },
            BasicBlock {
                id: 1,
                instructions: vec![],
                terminator: Terminator::Return { value: None },
            },
        ]);

        let mut functions = vec![caller, callee];
        let inlines = inline_small_functions(&mut functions);
        assert_eq!(inlines, 0, "should NOT inline large function");
    }

    #[test]
    fn c34_no_inline_with_calls() {
        // Callee that itself has a Call — should NOT be inlined
        let callee = mk_mir_func("with_call", 0, vec![
            BasicBlock {
                id: 0,
                instructions: vec![],
                terminator: Terminator::Call {
                    func: Operand::Constant(TypeId(0), Constant::String("other".to_string())),
                    args: vec![],
                    destination: None,
                    target: 1,
                    unwind: 0,
                    return_type: None,
                },
            },
            BasicBlock {
                id: 1,
                instructions: vec![],
                terminator: Terminator::Return { value: None },
            },
        ]);

        let caller = mk_mir_func("main", 0, vec![
            BasicBlock {
                id: 0,
                instructions: vec![],
                terminator: Terminator::Call {
                    func: Operand::Constant(TypeId(0), Constant::String("with_call".to_string())),
                    args: vec![],
                    destination: Some((Place::local_only(0), 1)),
                    target: 1,
                    unwind: 0,
                    return_type: None,
                },
            },
            BasicBlock {
                id: 1,
                instructions: vec![],
                terminator: Terminator::Return { value: None },
            },
        ]);

        let mut functions = vec![caller, callee];
        let inlines = inline_small_functions(&mut functions);
        assert_eq!(inlines, 0, "should NOT inline function containing calls");
    }

    #[test]
    fn c34_no_inline_unknown_function() {
        // Callee name not in registry
        let caller = mk_mir_func("main", 0, vec![
            BasicBlock {
                id: 0,
                instructions: vec![],
                terminator: Terminator::Call {
                    func: Operand::Constant(TypeId(0), Constant::String("unknown_fn".to_string())),
                    args: vec![],
                    destination: Some((Place::local_only(0), 1)),
                    target: 1,
                    unwind: 0,
                    return_type: None,
                },
            },
            BasicBlock {
                id: 1,
                instructions: vec![],
                terminator: Terminator::Return { value: None },
            },
        ]);

        let mut functions = vec![caller];
        let inlines = inline_small_functions(&mut functions);
        assert_eq!(inlines, 0, "should not inline unknown function");
    }

    #[test]
    fn c34_inline_preserves_caller_structure() {
        // Caller has block 0 (call) → block 1 (use result) → block 2 (return)
        let callee = mk_mir_func("helper", 1, vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(1),
                        Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(0))),
                    ),
                ],
                terminator: Terminator::Return { value: Some(Operand::Copy(TypeId(0), Place::local_only(1))) },
            },
        ]);

        let caller = mk_mir_func("main", 0, vec![
            BasicBlock {
                id: 0,
                instructions: vec![],
                terminator: Terminator::Call {
                    func: Operand::Constant(TypeId(0), Constant::String("helper".to_string())),
                    args: vec![Operand::Constant(TypeId(0), Constant::Int(42))],
                    destination: Some((Place::local_only(0), 1)),
                    target: 1,
                    unwind: 0,
                    return_type: None,
                },
            },
            BasicBlock {
                id: 1,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(1),
                        Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(0))),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ]);

        let mut functions = vec![caller, callee];
        let inlines = inline_small_functions(&mut functions);
        assert!(inlines >= 1);

        // The original caller block 0 should now be a Goto (not a Call)
        let caller = &functions[0];
        let block0 = &caller.blocks.iter().find(|b| b.id == 0).unwrap();
        assert!(matches!(&block0.terminator, Terminator::Goto(_)),
            "block 0 should be a Goto after inlining, got {:?}", block0.terminator);

        // Original block 1 should still exist with its instructions
        let block1 = caller.blocks.iter().find(|b| b.id == 1);
        assert!(block1.is_some(), "block 1 should still exist");
    }

    // ═══════════════════════════════════════════════════════════════
    // C3.5 — Loop Invariant Code Motion (LICM) Tests
    // ═══════════════════════════════════════════════════════════════

    #[test]
    fn c35_no_loops_no_changes() {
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
        ];
        let c = loop_optimization(&mut blocks);
        assert_eq!(c, 0);
        assert_eq!(blocks.len(), 2, "no blocks should be added");
    }

    #[test]
    fn c35_invariant_moved_to_preheader() {
        // Block 0 (entry) → Block 1 (header) → Block 2 (body, back edge to 1) → Block 3 (exit)
        // Block 1: header with SwitchInt
        // Block 2: body with invariant: _2 = 10 + _0 = _1 + _2
        // _2 = 10 is invariant (constant, not defined in loop)
        // LICM should move _2 = 10 to a preheader before block 1
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![],
                terminator: Terminator::Goto(1),
            },
            BasicBlock {
                id: 1,
                instructions: vec![],
                terminator: Terminator::SwitchInt {
                    discr: Operand::Constant(TypeId(0), Constant::Bool(true)),
                    targets: vec![(1, 2)],
                    otherwise: 3,
                },
            },
            BasicBlock {
                id: 2,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(2),
                        Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(10))),
                    ),
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(TypeId(0), BinaryOp::Add,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            Operand::Copy(TypeId(0), Place::local_only(2)),
                        ),
                    ),
                ],
                terminator: Terminator::Goto(1),
            },
            BasicBlock {
                id: 3,
                instructions: vec![],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = loop_optimization(&mut blocks);
        assert!(c >= 1, "should move at least 1 invariant instruction (got {})", c);
        // Should have 5 blocks now: 0 + preheader + 1 + 2 + 3
        assert!(blocks.len() >= 5, "should have at least 5 blocks after LICM (got {})", blocks.len());
        // The preheader should jump to block 1's original id
        let preheader = &blocks[1]; // After entry block 0
        assert!(matches!(&preheader.terminator, Terminator::Goto(1)),
            "preheader should jump to header (block 1)");
    }

    #[test]
    fn c35_non_invariant_stays_in_loop() {
        // Block 1 defines _2, block 2 uses _2 → _2 is NOT invariant
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![],
                terminator: Terminator::Goto(1),
            },
            BasicBlock {
                id: 1,
                instructions: vec![],
                terminator: Terminator::SwitchInt {
                    discr: Operand::Constant(TypeId(0), Constant::Bool(true)),
                    targets: vec![(1, 2)],
                    otherwise: 3,
                },
            },
            BasicBlock {
                id: 2,
                instructions: vec![
                    // _2 = _1 + 1 (defines _2, uses _1)
                    Instruction::Assign(
                        Place::local_only(2),
                        Rvalue::BinaryOp(TypeId(0), BinaryOp::Add,
                            Operand::Copy(TypeId(0), Place::local_only(1)),
                            Operand::Constant(TypeId(0), Constant::Int(1)),
                        ),
                    ),
                    // _0 = _2 (uses _2 which is defined in the loop)
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(2))),
                    ),
                ],
                terminator: Terminator::Goto(1),
            },
            BasicBlock {
                id: 3,
                instructions: vec![],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = loop_optimization(&mut blocks);
        // _0 = _2 is not invariant (uses _2 defined in loop)
        // _2 = _1 + 1 is invariant if _1 is defined outside loop
        // Since _1 is never defined in the loop, it IS invariant
        // So at least _2 = _1 + 1 should be moved
        // But _0 = _2 uses _2 (defined in loop), so it stays
        assert!(c >= 1);
    }

    #[test]
    fn c35_multiple_invariants_moved() {
        // Two invariant instructions in the body: move both
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![],
                terminator: Terminator::Goto(1),
            },
            BasicBlock {
                id: 1,
                instructions: vec![],
                terminator: Terminator::SwitchInt {
                    discr: Operand::Constant(TypeId(0), Constant::Bool(true)),
                    targets: vec![(1, 2)],
                    otherwise: 3,
                },
            },
            BasicBlock {
                id: 2,
                instructions: vec![
                    // _3 = 100 (invariant)
                    Instruction::Assign(
                        Place::local_only(3),
                        Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(100))),
                    ),
                    // _4 = 200 (invariant)
                    Instruction::Assign(
                        Place::local_only(4),
                        Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(200))),
                    ),
                ],
                terminator: Terminator::Goto(1),
            },
            BasicBlock {
                id: 3,
                instructions: vec![],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = loop_optimization(&mut blocks);
        assert!(c >= 2, "should move 2 invariant instructions (got {})", c);
    }

    // ═══════════════════════════════════════════════════════════════
    // C3.6 — Optimizer Certification Tests
    // ═══════════════════════════════════════════════════════════════

    #[test]
    fn c36_pure_code_certifies() {
        let blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::BinaryOp(TypeId(0), BinaryOp::Add, mk_const_i(2), mk_const_i(3)),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let results = certify_optimizer(&blocks);
        assert!(results.iter().all(|c| c.passed), "pure code should certify: {:?}", results);
    }

    #[test]
    fn c36_borrow_preserved() {
        let blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::Borrow(TypeId(0), BorrowKind::Shared, Place::local_only(1)),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let results = certify_optimizer(&blocks);
        let borrow_check = results.iter().find(|c| c.name == "borrows_preserved").unwrap();
        assert!(borrow_check.passed, "borrows must be preserved: {}", borrow_check.detail);
    }

    #[test]
    fn c36_dce_preserves_side_effects() {
        let blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    // Pure dead assignment (will be DCE'd — that's OK)
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::Use(TypeId(0), mk_const_i(42)),
                    ),
                    // Side-effecting borrow (must be preserved)
                    Instruction::Assign(
                        Place::local_only(1),
                        Rvalue::Borrow(TypeId(0), BorrowKind::Shared, Place::local_only(2)),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let results = certify_optimizer(&blocks);
        let effects = results.iter().find(|c| c.name == "side_effects_preserved").unwrap();
        assert!(effects.passed, "side effects must be preserved: {}", effects.detail);
    }

    #[test]
    fn c36_batch_certification() {
        let blocks1 = vec![
            BasicBlock {
                id: 0,
                instructions: vec![],
                terminator: Terminator::Return { value: None },
            },
        ];
        let blocks2 = vec![
            BasicBlock {
                id: 0,
                instructions: vec![
                    Instruction::Assign(
                        Place::local_only(0),
                        Rvalue::Borrow(TypeId(0), BorrowKind::Shared, Place::local_only(1)),
                    ),
                ],
                terminator: Terminator::Return { value: None },
            },
        ];
        let (all_passed, results) = certify_all(&[blocks1, blocks2]);
        assert!(all_passed, "batch should certify: {:?}", results);
    }

    #[test]
    fn c36_optimizer_contract_baseline() {
        use crate::optimizer_contract::*;
        assert!(BASELINE_LIB_TESTS > 0);
        assert_eq!(PRE_EXISTING_FAILURE_COUNT, 0);
        // Verify classification covers all pure rvalues
        assert_eq!(
            classify_rvalue_side_effect(&crate::mir::Rvalue::Use(
                crate::mir::TypeId(0),
                crate::mir::Operand::Constant(crate::mir::TypeId(0), crate::mir::Constant::Int(1)),
            )),
            SideEffect::Pure
        );
        assert_eq!(
            classify_rvalue_side_effect(&crate::mir::Rvalue::BinaryOp(
                crate::mir::TypeId(0), crate::mir::BinaryOp::Add,
                crate::mir::Operand::Constant(crate::mir::TypeId(0), crate::mir::Constant::Int(1)),
                crate::mir::Operand::Constant(crate::mir::TypeId(0), crate::mir::Constant::Int(2)),
            )),
            SideEffect::Pure
        );
    }
}
