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
    dead_code_elimination_reporting(blocks).0
}

/// Like [`dead_code_elimination`], but also returns the `DropId`s of every
/// `Instruction::Drop` that was removed together with its (unreachable) block.
/// The DCE pass consumes these to EXPLICITLY retire the matching committed
/// destruction records (P2, owner condition 3) — a removed destruction site is
/// reported, never silently lost.
pub fn dead_code_elimination_reporting(
    blocks: &mut Vec<BasicBlock>,
) -> (usize, Vec<crate::mir::DropId>) {
    let (changes, removed_drops, _index_shifts) = dead_code_elimination_reporting_indexed(blocks);
    (changes, removed_drops)
}

/// Like [`dead_code_elimination_reporting`], but additionally returns the
/// explicit per-block instruction-index shift map (Stage 1A,
/// MIR-RECORD-LOCATION-SYNC-CONTRACT-01): for every surviving block whose
/// instruction list changed, `(block.id, sorted ascending removed old indices)`.
pub fn dead_code_elimination_reporting_indexed(
    blocks: &mut Vec<BasicBlock>,
) -> (
    usize,
    Vec<crate::mir::DropId>,
    Vec<(crate::mir::BlockId, Vec<usize>)>,
) {
    if blocks.is_empty() {
        return (0, Vec::new(), Vec::new());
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

    // P2: collect the identity of every destruction site that disappears with
    // its unreachable block, so the caller can retire it explicitly instead of
    // letting it become a silent orphan.
    let mut removed_drops: Vec<crate::mir::DropId> = Vec::new();
    // Stage 1A (MIR-RECORD-LOCATION-SYNC-CONTRACT-01): explicit per-block
    // instruction-index shift map. Each entry is `(block.id, removed old
    // indices, ascending)`. Populated in Phase 2 below.
    let mut index_shifts: Vec<(crate::mir::BlockId, Vec<usize>)> = Vec::new();
    for block in blocks.iter() {
        if !reachable.contains(&block.id) {
            for instr in &block.instructions {
                if let Instruction::Drop(_, id) = instr {
                    removed_drops.push(*id);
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
        let old_len = block.instructions.len();
        let mut new_instructions = Vec::new();
        let mut kept_old: Vec<usize> = Vec::new();
        for (old_idx, instr) in block.instructions.iter().enumerate().rev() {
            let before_len = new_instructions.len();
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
                        // A WHOLE-place write invalidates the previous value
                        // of the destination. A projection write does NOT kill
                        // the base local: its other fields still carry the
                        // earlier value, and a later whole-local use (e.g. a
                        // `Drop`) still depends on it. This mirrors the
                        // block-level rule in `compute_cfg_liveness`, where only
                        // a simple write contributes to `kill`. An unconditional
                        // kill here silently deleted the whole-place
                        // initialisation that a projection write's later `Drop`
                        // depends on (DBLFREE-R3 on a valid field-store program).
                        if place.is_simple() {
                            live_locals.remove(&dest_local);
                        } else {
                            live_locals.insert(dest_local);
                        }
                    } else {
                        changes += 1;
                    }
                }
                Instruction::Drop(place, _) => {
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
            if new_instructions.len() > before_len {
                kept_old.push(old_idx);
            }
        }

        // Reverse back to original order
        new_instructions.reverse();
        let new_len = new_instructions.len();
        block.instructions = new_instructions;

        // Stage 1A: emit the explicit per-block instruction-index shift map.
        // The new list is a subsequence of the pre-DCE list: only removals
        // happen here, and we recorded every survivor's old index, so the map is
        // exact even in the presence of duplicate instructions.
        if new_len < old_len {
            let mut kept = vec![false; old_len];
            for &oi in &kept_old {
                if oi < old_len {
                    kept[oi] = true;
                }
            }
            let removed: Vec<usize> = (0..old_len).filter(|&i| !kept[i]).collect();
            if !removed.is_empty() {
                index_shifts.push((block.id, removed));
            }
        }
    }

    (changes, removed_drops, index_shifts)
}

/// Compute whole-function backward liveness over the CFG.
/// Returns (live_out, live_in) indexed by position in the retained `blocks` slice.
fn compute_cfg_liveness(
    blocks: &[BasicBlock],
) -> (
    Vec<std::collections::HashSet<LocalId>>,
    Vec<std::collections::HashSet<LocalId>>,
) {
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
                Instruction::Drop(place, _) => {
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
            let mut new_out: std::collections::HashSet<LocalId> = std::collections::HashSet::new();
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
        Terminator::Return { value } => value.as_ref().map_or(vec![], |v| get_operand_locals(v)),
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
                    crate::mir::InlineAsmOperand::InOut {
                        in_value,
                        out_place,
                        ..
                    } => {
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
        Instruction::Drop(place, _) => get_place_locals(place),
    }
}

/// Get locals from a place
fn get_place_locals(place: &Place) -> Vec<LocalId> {
    match place {
        // D-8 (element places): an `Index` projection names a local that holds
        // the offset, so reading the place reads that local too. Reporting only
        // the base made DCE delete the assignment that materialised the index
        // (the borrow place "did not use" it), and the backend then loaded an
        // uninitialised slot.
        Place::Local { local, projection } => {
            let mut locals = vec![*local];
            for projection in projection {
                if let crate::mir::Projection::Index(index_local) = projection {
                    locals.push(*index_local);
                }
            }
            locals
        }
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
        Rvalue::FieldAccess {
            result_ty: _,
            object,
            ..
        } => get_operand_locals(object),
        Rvalue::StructConstruct {
            result_ty: _,
            fields,
            ..
        } => {
            let mut v = Vec::new();
            for (_, op) in fields {
                v.extend(get_operand_locals(op));
            }
            v
        }
        Rvalue::VirtualCall {
            receiver,
            vtable,
            args,
            ..
        } => {
            let mut v = get_place_locals(receiver);
            v.extend(get_place_locals(vtable));
            for arg in args {
                v.extend(get_operand_locals(arg));
            }
            v
        }
    }
}

/// C1-6 / I2 — locals consumed by a `Move` operand inside an instruction.
/// After such a move the local holds no value on the current path, so every
/// value map (constant / copy) MUST kill it; otherwise a later read of the
/// moved-from local is folded or substituted away and a genuine use-after-move
/// is silently hidden (false Accept). Mirrors `get_rvalue_locals` but keeps
/// only `Operand::Move` sources.
fn get_moved_from_locals_instr(instr: &Instruction) -> Vec<LocalId> {
    fn push_move(op: &Operand, out: &mut Vec<LocalId>) {
        if let Operand::Move(_, place) = op {
            out.extend(get_place_locals(place));
        }
    }
    let mut out = Vec::new();
    if let Instruction::Assign(_, rvalue) = instr {
        match rvalue {
            Rvalue::Use(_, op) => push_move(op, &mut out),
            Rvalue::BinaryOp(_, _, lhs, rhs) => {
                push_move(lhs, &mut out);
                push_move(rhs, &mut out);
            }
            Rvalue::UnaryOp(_, _, op) => push_move(op, &mut out),
            Rvalue::Cast(_, op, _) => push_move(op, &mut out),
            Rvalue::FieldAccess { object, .. } => push_move(object, &mut out),
            Rvalue::StructConstruct { fields, .. } => {
                for (_, op) in fields {
                    push_move(op, &mut out);
                }
            }
            Rvalue::VirtualCall { args, .. } => {
                for op in args {
                    push_move(op, &mut out);
                }
            }
            // A borrow/dereference never consumes its place.
            Rvalue::Borrow(..) | Rvalue::Dereference(..) => {}
        }
    }
    out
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
        if let Terminator::SwitchInt {
            discr,
            targets,
            otherwise,
        } = &mut block.terminator
        {
            if let Operand::Constant(_, Constant::Int(val)) = discr {
                let target = targets
                    .iter()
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
            // C1-6 / I2: a `Move` consumes its source; kill it from the map so
            // a later read of the moved-from local is not folded to a stale
            // constant (which would hide a real use-after-move).
            let moved_from = get_moved_from_locals_instr(instr);
            match instr {
                Instruction::Assign(place, rvalue) => {
                    let dest_local = place.local();

                    // D4 (AO-OWNERSHIP-DROP-SCHEDULE-D1 section 4.5): only a WHOLE-local
                    // assignment defines the local's value. A projected store
                    // (`local.field = 2`, the in-place construction used by array and
                    // struct literals) defines ONE field; recording it as the local's
                    // constant made the next `v = Copy(temp)` fold to that field's
                    // constant -- `متغير م = [1, 2]` became `م = 2` (a miscompile) and
                    // orphaned the aggregate temporary. A projected store therefore
                    // invalidates the entry instead.
                    if !place.is_simple() {
                        // A write through a reference may mutate ANY local this
                        // block still believes is a constant: the pointer's
                        // referent is not tracked here, and `*ر = 7` must not
                        // leave a later read of `س` folded to its old `5`.
                        // Discard every fact, exactly as `copy_propagation`
                        // does for the same aliasing reason.
                        if place
                            .projection()
                            .iter()
                            .any(|projection| matches!(projection, crate::mir::Projection::Deref))
                        {
                            const_map.clear();
                        } else {
                            const_map.remove(&dest_local);
                        }
                        if let Some(folded) = fold_constant_with_map(rvalue, &const_map) {
                            *rvalue = folded;
                            changes += 1;
                        }
                        for m in moved_from {
                            const_map.remove(&m);
                        }
                        continue;
                    }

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
                Instruction::Drop(place, _) => {
                    const_map.remove(&place.local());
                }
                Instruction::StorageDead(local) => {
                    const_map.remove(local);
                }
                _ => {}
            }
            for m in moved_from {
                const_map.remove(&m);
            }
        }
    }

    changes
}

/// Fold constant with known constant map
fn fold_constant_with_map(
    rvalue: &Rvalue,
    const_map: &std::collections::HashMap<LocalId, Constant>,
) -> Option<Rvalue> {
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
        // C1-6 / I2: a `Copy` of a known constant may be folded, but a `Move`
        // must NOT be. Erasing the move would orphan its carrier record
        // (OGA-MOVE false-Move) and defeat drop elision (DBLFREE-R3), turning a
        // *safe* program into a false Reject, and would hide the ownership
        // transfer from the real UAM check. The move therefore stays visible;
        // `Operand::Move` falls through to `_ => None`.
        Rvalue::Use(type_id, Operand::Copy(operand_type, place)) => {
            let result_type = *type_id;
            let Place::Local { local, .. } = place;
            if let Some(c) = const_map.get(local) {
                return Some(Rvalue::Use(
                    result_type,
                    Operand::Constant(*operand_type, c.clone()),
                ));
            }
            None
        }
        _ => None,
    }
}

/// Evaluate constant with known constant map
fn eval_constant_with_map(
    op: &Operand,
    const_map: &std::collections::HashMap<LocalId, Constant>,
) -> Option<Constant> {
    match op {
        Operand::Constant(_, c) => Some(c.clone()),
        Operand::Copy(_, place) => {
            let Place::Local { local, .. } = place;
            const_map.get(local).cloned()
        }
        // C1-6 / I2: never constant-fold *through* a `Move`. Folding an
        // enclosing expression whose operand is a move would erase that move's
        // ownership transfer (same false-Reject / hidden-UAM hazard as
        // `fold_constant_with_map`).
        Operand::Move(_, _) => None,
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
fn fold_binary_op(
    op: &BinaryOp,
    lhs: &Constant,
    rhs: &Constant,
    result_type: TypeId,
) -> Option<Rvalue> {
    Some(Rvalue::Use(
        result_type,
        Operand::Constant(
            result_type,
            match (op, lhs, rhs) {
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
                (BinaryOp::Eq, Constant::Int(a), Constant::Int(b)) if a == b => {
                    Constant::Bool(true)
                }
                (BinaryOp::Ne, Constant::Int(a), Constant::Int(b)) if a == b => {
                    Constant::Bool(false)
                }

                // ── x / 1 = x, x % 1 = 0 ──
                (BinaryOp::Div, Constant::Int(a), Constant::Int(1)) => Constant::Int(*a),
                (BinaryOp::Mod, _, Constant::Int(1)) => Constant::Int(0),

                // ── Division/modulo by zero: do NOT fold (preserve runtime trap) ──
                // These are intentionally left unfolded.

                // ── Shift by 0: identity ──
                (BinaryOp::Shl, Constant::Int(a), Constant::Int(0)) => Constant::Int(*a),
                (BinaryOp::Shr, Constant::Int(a), Constant::Int(0)) => Constant::Int(*a),

                // ── Float identity: x + 0.0 = x, x * 1.0 = x, x - x = 0.0 ──
                (BinaryOp::Add, Constant::Float(a), Constant::Float(b)) if *b == 0.0 => {
                    Constant::Float(*a)
                }
                (BinaryOp::Add, Constant::Float(a), Constant::Float(b)) if *a == 0.0 => {
                    Constant::Float(*b)
                }
                (BinaryOp::Mul, Constant::Float(a), Constant::Float(b)) if *b == 1.0 => {
                    Constant::Float(*a)
                }
                (BinaryOp::Mul, Constant::Float(a), Constant::Float(b)) if *a == 1.0 => {
                    Constant::Float(*b)
                }
                (BinaryOp::Sub, Constant::Float(a), Constant::Float(b)) if a == b => {
                    Constant::Float(0.0)
                }

                // ── General patterns (unguarded, must follow all guarded patterns) ──

                // ── Integer arithmetic ──
                (BinaryOp::Add, Constant::Int(a), Constant::Int(b)) => {
                    Constant::Int(a.wrapping_add(*b))
                }
                (BinaryOp::Sub, Constant::Int(a), Constant::Int(b)) => {
                    Constant::Int(a.wrapping_sub(*b))
                }
                (BinaryOp::Mul, Constant::Int(a), Constant::Int(b)) => {
                    Constant::Int(a.wrapping_mul(*b))
                }
                (BinaryOp::Div, Constant::Int(a), Constant::Int(b)) if *b != 0 => {
                    Constant::Int(a / b)
                }
                (BinaryOp::Mod, Constant::Int(a), Constant::Int(b)) if *b != 0 => {
                    Constant::Int(a % b)
                }

                // ── Float arithmetic ──
                (BinaryOp::Add, Constant::Float(a), Constant::Float(b)) => Constant::Float(*a + *b),
                (BinaryOp::Sub, Constant::Float(a), Constant::Float(b)) => Constant::Float(*a - *b),
                (BinaryOp::Mul, Constant::Float(a), Constant::Float(b)) => Constant::Float(*a * *b),
                (BinaryOp::Div, Constant::Float(a), Constant::Float(b)) if *b != 0.0 => {
                    Constant::Float(*a / *b)
                }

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
                (BinaryOp::Shl, Constant::Int(a), Constant::Int(b)) if *b >= 0 && *b < 64 => {
                    Constant::Int(a << b)
                }
                (BinaryOp::Shr, Constant::Int(a), Constant::Int(b)) if *b >= 0 && *b < 64 => {
                    Constant::Int(a >> b)
                }
                _ => return None,
            },
        ),
    ))
}

/// C3.1 — Fold unary operation with explicit result type.
fn fold_unary_op(op: &UnaryOp, operand: &Constant, result_type: TypeId) -> Option<Rvalue> {
    Some(Rvalue::Use(
        result_type,
        Operand::Constant(
            result_type,
            match (op, operand) {
                (UnaryOp::Not, Constant::Bool(b)) => Constant::Bool(!*b),
                (UnaryOp::Neg, Constant::Int(n)) => Constant::Int(n.wrapping_neg()),
                (UnaryOp::Neg, Constant::Float(f)) => Constant::Float(-*f),

                // ── Double negation: --x = x ──
                // This cannot happen at this level since Not/Not isn't a unary chain.
                // But we handle `Not(true/false)` which is already covered above.
                _ => return None,
            },
        ),
    ))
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
            // C1-6 / I2: locals this instruction moves are dead afterwards.
            let moved_from = get_moved_from_locals_instr(instr);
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

                    // A projected destination (`s.f = v`, `a[i] = v`) does NOT
                    // replace the whole local: `s` still holds the struct, only
                    // one field changed. Recording `s` as an alias of `v` made
                    // every later `FieldAccess{object: s}` read the field value
                    // as if it were the struct (a miscompile), so no alias is
                    // established here and existing aliases of the written root
                    // are invalidated — they no longer denote the same value.
                    if !place.is_simple() {
                        if place
                            .projection()
                            .iter()
                            .any(|projection| matches!(projection, crate::mir::Projection::Deref))
                        {
                            // A write through a reference may mutate the referent
                            // of any local previously copied into an alias. This
                            // pass has no borrow-origin map, so it cannot selectively
                            // invalidate owner-to-temporary aliases. Keeping one
                            // would retarget a later field read to stale data.
                            // Conservatively discard all copy facts in this block.
                            copy_map.clear();
                        } else {
                            copy_map.remove(&dest_local);
                            copy_map.retain(|_, v| *v != dest_local);
                        }
                        for m in moved_from {
                            copy_map.remove(&m);
                            copy_map.retain(|_, v| *v != m);
                        }
                        continue;
                    }

                    // C1-6 / I2: only a `Copy` establishes an alias. A `Move`
                    // is not an alias — propagating through it would read the
                    // (dead) moved-from local, hiding the use-after-move.
                    if let Rvalue::Use(_, Operand::Copy(_, src)) = rvalue {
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
                    // Any whole-local write makes previously recorded aliases of
                    // this local stale: `t = s; s = x;` must not retarget a read
                    // of `t` to `s`.
                    copy_map.retain(|_, v| *v != dest_local);
                }
                Instruction::Drop(place, _) => {
                    copy_map.remove(&place.local());
                }
                Instruction::StorageDead(local) => {
                    copy_map.remove(local);
                }
                _ => {}
            }
            // C1-6 / I2: a moved-from local is dead — drop its own alias and
            // any alias that points at it.
            for m in moved_from {
                copy_map.remove(&m);
                copy_map.retain(|_, v| *v != m);
            }
        }
    }

    changes
}

/// Replace operands in rvalue with copy sources
fn replace_operands_in_rvalue(
    rvalue: &mut Rvalue,
    copy_map: &std::collections::HashMap<LocalId, LocalId>,
    changes: &mut usize,
) {
    match rvalue {
        // C1-6 / I2: only a `Copy` source may be retargeted. The source of an
        // `Operand::Move` must never be rewritten: it would change which local
        // is moved-out (drop elision) and desync the committed `MirMoveRecord`,
        // whose `place` still names the original moved local.
        Rvalue::Use(_, Operand::Copy(_, place)) => {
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
        Rvalue::FieldAccess {
            result_ty: _,
            object,
            ..
        } => {
            replace_operand(object, copy_map, changes);
        }
        Rvalue::StructConstruct {
            result_ty: _,
            fields,
            ..
        } => {
            for (_, operand) in fields {
                replace_operand(operand, copy_map, changes);
            }
        }
        // C1-6 / I2 (extended): the `Place` of a `Borrow` is named by the
        // committed `BorrowData { place, .. }` record, and this pass has no
        // access to `mir.borrows`; retargeting it would desync the record from
        // the instruction. `Dereference` names no record and is a value-level
        // rewrite, so it is still propagated.
        Rvalue::Dereference(_, place) => {
            let Place::Local { local, .. } = place;
            if let Some(&src) = copy_map.get(local) {
                *local = src;
                *changes += 1;
            }
        }
        Rvalue::Borrow(_, _, _) => {}
        _ => {}
    }
}

/// Replace operand with copy source
fn replace_operand(
    operand: &mut Operand,
    copy_map: &std::collections::HashMap<LocalId, LocalId>,
    changes: &mut usize,
) {
    match operand {
        Operand::Copy(_, place) => {
            let Place::Local { local, .. } = place;
            if let Some(&src) = copy_map.get(local) {
                *local = src;
                *changes += 1;
            }
        }
        // C1-6 / I2: never retarget the source of a `Move` (see
        // `replace_operands_in_rvalue`).
        Operand::Move(_, _) => {}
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
    loop_optimization_reporting_indexed(blocks).0
}

/// Like [`loop_optimization`], but:
///   (a) never hoists an instruction that carries an `Operand::Move` — a linear
///       ownership transfer is never relocated (C1-6 / I2), which keeps its
///       committed carrier record valid and preserves drop elision; and
///   (b) returns the explicit per-block instruction-index shift map for every
///       instruction it removed, so the caller can keep the location-keyed
///       records in sync (WP-B3, AO-MIR-RECORD-LOCATION-SYNC-1B).
///
/// Back edges are tracked by *block id* and re-resolved to indices on each
/// iteration, so inserting a preheader for one loop no longer invalidates the
/// remaining back-edge entries (fixes a latent stale-index bug in the previous
/// index-based bookkeeping).
pub fn loop_optimization_reporting_indexed(
    blocks: &mut Vec<BasicBlock>,
) -> (usize, Vec<(crate::mir::BlockId, Vec<usize>)>) {
    let mut changes = 0;
    let mut all_shifts: Vec<(crate::mir::BlockId, Vec<usize>)> = Vec::new();

    // Phase 1: Find loops via back edges (block whose terminator targets a block with id <= its own).
    // Tracked by block id so a later preheader insertion cannot stale the entry.
    let mut back_edges: Vec<(crate::mir::BlockId, crate::mir::BlockId)> = Vec::new();
    for block in blocks.iter() {
        for target in get_block_successors(block) {
            if target <= block.id && target != block.id {
                back_edges.push((block.id, target));
            }
        }
    }

    if back_edges.is_empty() {
        return (0, all_shifts);
    }

    // P2-fix (SH-AUDIT-DROP-IDEMPOTENCY-P2-DETERMINATION-01): `target <= block.id`
    // is necessary but NOT sufficient for a back edge. A genuine back edge also
    // requires the target (the intended loop header) to *dominate* the source
    // (the latch). Without this test an ordinary forward edge to a
    // lower-numbered block -- e.g. a cleanup/`Drop` block that jumps to a shared
    // merge/return block with a lower id -- is misread as a cycle. The
    // natural-loop predecessor walk then sweeps in unrelated predecessors and
    // LICM hoists loop-invariant code onto a path the header does not dominate:
    // a miscompile that relocated an initialisation off its branch in
    // `CASE_BRANCH`, which the gate then caught as DBLFREE-R3.
    //
    // The test runs once against the *original* CFG, before any preheader is
    // inserted: a header that does not dominate its latch in the original CFG
    // never will, so filtering here is sound and stable across iterations.
    let original_dom = dominator_sets(blocks);
    back_edges.retain(|&(latch_id, header_id)| {
        original_dom
            .get(&latch_id)
            .is_some_and(|s| s.contains(&header_id))
    });

    if back_edges.is_empty() {
        return (0, all_shifts);
    }

    for &(back_edge_id, header_id) in &back_edges {
        let mut block_id_to_idx: std::collections::HashMap<usize, usize> =
            std::collections::HashMap::new();
        for (i, b) in blocks.iter().enumerate() {
            block_id_to_idx.insert(b.id, i);
        }
        let Some(&header_idx) = block_id_to_idx.get(&header_id) else {
            continue;
        };
        let Some(&back_edge_idx) = block_id_to_idx.get(&back_edge_id) else {
            continue;
        };
        if header_idx >= back_edge_idx {
            continue;
        }

        // WP-H+ (AO-OWNERSHIP-PROGRAM-01 §3.H): the loop body is the *natural loop*
        // of the back edge — the header plus every block that can reach the latch
        // without passing through the header — NOT the contiguous index range
        // `(header_idx ..= back_edge_idx]`. The index range is unsound whenever the
        // CFG is not laid out contiguously: a block merely *positioned* between the
        // header and the latch but not actually in the loop would have its
        // instructions hoisted into the preheader, which does not dominate that
        // block's other entry paths — a miscompile.
        let mut preds: std::collections::HashMap<crate::mir::BlockId, Vec<crate::mir::BlockId>> =
            std::collections::HashMap::new();
        for b in blocks.iter() {
            for s in get_block_successors(b) {
                preds.entry(s).or_default().push(b.id);
            }
        }
        let mut loop_ids: std::collections::HashSet<crate::mir::BlockId> =
            std::collections::HashSet::new();
        loop_ids.insert(header_id);
        loop_ids.insert(back_edge_id);
        let mut worklist: Vec<crate::mir::BlockId> = vec![back_edge_id];
        while let Some(n) = worklist.pop() {
            if let Some(ps) = preds.get(&n) {
                for &p in ps {
                    if p == header_id {
                        continue;
                    }
                    if loop_ids.insert(p) {
                        worklist.push(p);
                    }
                }
            }
        }

        // All locals defined inside the loop body (excluding the header, which is
        // the loop entry).
        let mut loop_defined: std::collections::HashSet<LocalId> = std::collections::HashSet::new();
        for b in blocks.iter() {
            if b.id == header_id || !loop_ids.contains(&b.id) {
                continue;
            }
            for instr in &b.instructions {
                if let Instruction::Assign(place, _) = instr {
                    if place.is_simple() {
                        loop_defined.insert(place.local());
                    }
                }
            }
        }

        // WP-H++ (R1): only predecessors *outside* the loop cycle may be
        // redirected into the preheader. Redirecting the latch's back edge too
        // (the previous behaviour) made the preheader part of the cycle, so the
        // "hoisted" code re-executed every iteration -- no benefit -- and it
        // kept an in-loop read re-exposed to the gate's forward reachability
        // scan. If the header has no out-of-loop predecessor (it is the function
        // entry, or the loop is entered only from within itself) no preheader
        // can be placed, so the loop is left completely untouched (fail-closed).
        let out_of_loop_preds: std::collections::HashSet<crate::mir::BlockId> = preds
            .get(&header_id)
            .map(|ps| {
                ps.iter()
                    .copied()
                    .filter(|p| !loop_ids.contains(p))
                    .collect()
            })
            .unwrap_or_default();
        if out_of_loop_preds.is_empty() {
            continue;
        }

        // Computed once per back edge and shared by every hoistability test below.
        let dom_sets = dominator_sets(blocks);
        let reachable_from_header = reachable_from(blocks, header_id);

        // WP-H++ (R2): two ownership-relevant events inside the loop are invisible
        // to `loop_defined` (which records only assignment *destinations*) and can
        // therefore be reordered across by a hoist:
        //
        //   * a local **moved from** inside the loop (an ownership transfer), and
        //   * a local **borrowed** inside the loop.
        //
        // Reordering a *read* of such a local above its move/borrow removes the
        // `OGA-UAM` / `OGA-BORROW` finding the shared gate would otherwise report
        // (`scan_use_after_move_p` is a forward CFG reachability scan, so removing
        // the reachability path removes the finding) -- a Reject -> Accept flip.
        // Reordering the *definition* of such a local above its move removes the
        // re-initialisation the gate relies on -- an Accept -> Reject (or dropped
        // carrier) flip. Both are forbidden, so both sets are computed here once
        // and consulted by every hoistability test below.
        let mut loop_moved_from: std::collections::HashSet<LocalId> =
            std::collections::HashSet::new();
        let mut loop_borrowed: std::collections::HashSet<LocalId> =
            std::collections::HashSet::new();
        // AO-OWNERSHIP-PROGRAM-01 (D1, INV-HOIST-DROP): a local **destroyed**
        // inside the loop is the third ownership-relevant event that is invisible
        // to `loop_defined` (which records only assignment *destinations*).
        //
        // Hoisting the *definition* of such a local into the preheader makes the
        // definition run once while its destruction keeps running once per
        // iteration. From the second iteration the loop therefore reads -- and
        // re-destroys -- a representation the first iteration already destroyed.
        // The emitted MIR carries `OGA-DBLFREE` R1/R3 counter-evidence, so the
        // ownership gate rejects a legal program; without the gate the very same
        // MIR would use-after-free. Proven end-to-end on the ordinary program
        // `لكل i من 0 الى 2 { متغير س = "أ" ; اطبع_نص(س) }`, which is `Accept`
        // under `SHAHIN_NO_MIR_OPT=1` and `Reject` after this pass had run.
        //
        // A destructor is a transfer, not a read: the guard is unconditional, so a
        // destination dropped inside the loop is never hoistable.
        let mut loop_dropped: std::collections::HashSet<LocalId> = std::collections::HashSet::new();
        for b in blocks.iter() {
            if b.id == header_id || !loop_ids.contains(&b.id) {
                continue;
            }
            for instr in &b.instructions {
                for l in get_moved_from_locals_instr(instr) {
                    loop_moved_from.insert(l);
                }
                if let Instruction::Assign(_, Rvalue::Borrow(_, _, place)) = instr {
                    for l in get_place_locals(place) {
                        loop_borrowed.insert(l);
                    }
                }
                if let Instruction::Drop(place, _) = instr {
                    for l in get_place_locals(place) {
                        loop_dropped.insert(l);
                    }
                }
            }
        }

        // Find hoistable loop-invariant instructions in true loop-body blocks
        // (never the header). An instruction is hoistable only when its rvalue is
        // `Pure` per the single-source-of-truth optimizer contract. This excludes,
        // with proof:
        //   * `Move` — an ownership transfer; relocating it orphans its carrier
        //     record and defeats drop elision (C1-6 / I2);
        //   * `Borrow` — relocating it leaves its borrow record anchored at a
        //     stale *block* (the index-shift map only fixes within-block shifts);
        //   * `VirtualCall` — observable side effects;
        //   * `Dereference` — a `Read`; the loop may mutate the pointee.
        let mut invariant_indices: Vec<(usize, usize)> = Vec::new(); // (block_idx, instr_idx)
        for (i, b) in blocks.iter().enumerate() {
            if b.id == header_id || !loop_ids.contains(&b.id) {
                continue;
            }
            for (j, instr) in b.instructions.iter().enumerate() {
                let rvalue_is_pure = match instr {
                    Instruction::Assign(_, rv) => {
                        crate::optimizer_contract::classify_rvalue_side_effect(rv)
                            == crate::optimizer_contract::SideEffect::Pure
                    }
                    _ => false,
                };
                if !rvalue_is_pure || !is_loop_invariant(instr, &loop_defined) {
                    continue;
                }
                // WP-H++ (R2): the destination must be a simple place (a
                // projection write is not a re-initialisation the gate can rely
                // on), the candidate's read locals must not be moved-from or
                // borrowed inside the loop, the destination must not be
                // moved-from or borrowed inside the loop, and every use of the
                // destination must be dominated by this definition.
                let Instruction::Assign(place, rv) = instr else {
                    continue;
                };
                if !place.is_simple() {
                    continue;
                }
                let dest = place.local();
                let reads = get_rvalue_locals(rv);
                if reads
                    .iter()
                    .any(|l| loop_moved_from.contains(l) || loop_borrowed.contains(l))
                {
                    continue;
                }
                if loop_moved_from.contains(&dest) || loop_borrowed.contains(&dest) {
                    continue;
                }
                // INV-HOIST-DROP: the destination is destroyed inside the loop, so
                // its definition must stay inside the loop too (see `loop_dropped`).
                if loop_dropped.contains(&dest) {
                    continue;
                }
                // WP-H++ (R2): the read locals must already hold the value the
                // hoisted expression needs where the preheader sits, and every use
                // of the destination must be dominated by this definition.
                if !read_defs_are_hoistable(blocks, &reads, &reachable_from_header) {
                    continue;
                }
                if !dest_uses_are_dominated(blocks, b.id, j, dest, &dom_sets) {
                    continue;
                }
                invariant_indices.push((i, j));
            }
        }

        if invariant_indices.is_empty() {
            continue;
        }

        // Collect invariant instructions before removing (reverse order to keep indices stable)
        let invariant_instrs: Vec<Instruction> = invariant_indices
            .iter()
            .map(|&(bi, ii)| blocks[bi].instructions[ii].clone())
            .collect();

        // Remove from original blocks (reverse order) and record the shift map.
        let mut per_block_removed: std::collections::HashMap<crate::mir::BlockId, Vec<usize>> =
            std::collections::HashMap::new();
        for &(bi, ii) in invariant_indices.iter().rev() {
            let bid = blocks[bi].id;
            per_block_removed.entry(bid).or_default().push(ii);
            blocks[bi].instructions.remove(ii);
            changes += 1;
        }
        for (bid, mut v) in per_block_removed {
            v.sort_unstable();
            all_shifts.push((bid, v));
        }

        // Create preheader
        let max_block_id = blocks.iter().map(|b| b.id).max().unwrap_or(0);
        let preheader_id = max_block_id + 1;

        let preheader = BasicBlock {
            id: preheader_id,
            instructions: invariant_instrs,
            terminator: Terminator::Goto(header_id),
        };

        // Redirect only the out-of-loop predecessors into the preheader (WP-H++,
        // R1). The latch keeps targeting the header, so the preheader is a true
        // preheader and the hoisted code executes once, not once per iteration.
        for block in blocks.iter_mut() {
            if !out_of_loop_preds.contains(&block.id) {
                continue;
            }
            match &mut block.terminator {
                Terminator::Goto(target) if *target == header_id => {
                    *target = preheader_id;
                }
                Terminator::SwitchInt {
                    targets, otherwise, ..
                } => {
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
        let mut block_id_to_idx2: std::collections::HashMap<usize, usize> =
            std::collections::HashMap::new();
        for (i, b) in blocks.iter().enumerate() {
            block_id_to_idx2.insert(b.id, i);
        }
        if let Some(&h_idx) = block_id_to_idx2.get(&header_id) {
            blocks.insert(h_idx, preheader);
        }
    }

    (changes, all_shifts)
}

/// WP-H++ (R2) -- dominator sets for a MIR block list.
///
/// Every predecessor-free block is its own root (a function may carry dead,
/// unreachable blocks). A block that is unreachable from any root keeps only
/// itself in its set, so nothing outside its component ever dominates into it.
fn dominator_sets(
    blocks: &[BasicBlock],
) -> std::collections::HashMap<crate::mir::BlockId, std::collections::HashSet<crate::mir::BlockId>>
{
    use std::collections::{HashMap, HashSet};

    let ids: HashSet<crate::mir::BlockId> = blocks.iter().map(|b| b.id).collect();
    let mut preds: HashMap<crate::mir::BlockId, Vec<crate::mir::BlockId>> = HashMap::new();
    let mut succs: HashMap<crate::mir::BlockId, Vec<crate::mir::BlockId>> = HashMap::new();
    for b in blocks {
        for s in get_block_successors(b) {
            if ids.contains(&s) {
                preds.entry(s).or_default().push(b.id);
                succs.entry(b.id).or_default().push(s);
            }
        }
    }

    let roots: Vec<crate::mir::BlockId> = blocks
        .iter()
        .map(|b| b.id)
        .filter(|id| preds.get(id).map_or(true, |p| p.is_empty()))
        .collect();

    // Reachability from any root.
    let mut reachable: HashSet<crate::mir::BlockId> = HashSet::new();
    let mut work: Vec<crate::mir::BlockId> = Vec::new();
    for r in &roots {
        if reachable.insert(*r) {
            work.push(*r);
        }
    }
    while let Some(x) = work.pop() {
        for s in succs.get(&x).cloned().unwrap_or_default() {
            if reachable.insert(s) {
                work.push(s);
            }
        }
    }

    let all: HashSet<crate::mir::BlockId> = ids.clone();
    let root_set: HashSet<crate::mir::BlockId> = roots.iter().copied().collect();
    let mut dom: HashMap<crate::mir::BlockId, HashSet<crate::mir::BlockId>> = HashMap::new();
    for &id in &ids {
        if root_set.contains(&id) || !reachable.contains(&id) {
            let mut s = HashSet::new();
            s.insert(id);
            dom.insert(id, s);
        } else {
            dom.insert(id, all.clone());
        }
    }
    loop {
        let mut changed = false;
        for &id in &ids {
            if root_set.contains(&id) || !reachable.contains(&id) {
                continue;
            }
            let ps = preds.get(&id).cloned().unwrap_or_default();
            let mut acc: Option<HashSet<crate::mir::BlockId>> = None;
            for p in ps {
                if !reachable.contains(&p) {
                    continue;
                }
                let dp = dom.get(&p).cloned().unwrap_or_default();
                acc = Some(match acc {
                    None => dp,
                    Some(s) => s.intersection(&dp).copied().collect(),
                });
            }
            let mut next = acc.unwrap_or_default();
            next.insert(id);
            if dom.get(&id) != Some(&next) {
                dom.insert(id, next);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    dom
}

/// BFS reachability over a MIR block list.
fn reachable_from(
    blocks: &[BasicBlock],
    start: crate::mir::BlockId,
) -> std::collections::HashSet<crate::mir::BlockId> {
    use std::collections::HashSet;
    let ids: HashSet<crate::mir::BlockId> = blocks.iter().map(|b| b.id).collect();
    let mut seen: HashSet<crate::mir::BlockId> = HashSet::new();
    if !ids.contains(&start) {
        return seen;
    }
    let mut work = vec![start];
    seen.insert(start);
    while let Some(x) = work.pop() {
        if let Some(b) = blocks.iter().find(|b| b.id == x) {
            for s in get_block_successors(b) {
                if ids.contains(&s) && seen.insert(s) {
                    work.push(s);
                }
            }
        }
    }
    seen
}

/// WP-H++ (R2) -- a read local must not be redefinable anywhere the loop can
/// reach.
///
/// The preheader runs immediately before the header, so a relocated read sees
/// whatever the local held on the way in. Every path from the preheader to the
/// original instruction begins at the header, so every block on such a path is
/// reachable from the header. Therefore, if no block reachable from the header
/// assigns the local, the value the preheader reads is exactly the value the
/// original instruction would have read, and the relocation is value-preserving.
///
/// This closes the hole `loop_defined` leaves open: it deliberately skips the
/// header, so a local assigned *in the header* still counts as "loop invariant"
/// -- yet the preheader would read the previous iteration's value. It equally
/// covers a definition outside the loop on a path the loop can re-enter.
///
/// A local that is never assigned anywhere has no definition to mis-order and is
/// accepted (zero-initialised / parameter value).
fn read_defs_are_hoistable(
    blocks: &[BasicBlock],
    read_locals: &[LocalId],
    reachable_from_header: &std::collections::HashSet<crate::mir::BlockId>,
) -> bool {
    for l in read_locals {
        for b in blocks {
            if !reachable_from_header.contains(&b.id) {
                continue;
            }
            let assigned_by_instr = b.instructions.iter().any(|instr| {
                matches!(instr, Instruction::Assign(p, _)
                    if p.is_simple() && p.local() == *l)
            });
            let assigned_by_call = matches!(&b.terminator,
                Terminator::Call { destination: Some((p, _)), .. }
                if p.is_simple() && p.local() == *l);
            if assigned_by_instr || assigned_by_call {
                return false;
            }
        }
    }
    true
}

/// WP-H++ (R2) -- the defining block must dominate every use of the destination.
///
/// A hoist moves `dest = e` into the preheader, which runs before the loop. That
/// is only value-preserving when every *use* of `dest` is already preceded by the
/// definition on every path: the defining block must dominate the use block, and
/// a use inside the defining block must be ordered after the definition. If a use
/// is reachable without passing the definition -- for example the header's own
/// exit edge, the 0-iteration path -- the hoisted value overwrites the value the
/// original program read there (a miscompile).
///
/// Fail-closed by construction: a use in a block that is unreachable from the
/// entry, or not dominated by the defining block, fails the obligation.
fn dest_uses_are_dominated(
    blocks: &[BasicBlock],
    def_block: crate::mir::BlockId,
    def_idx: usize,
    dest: LocalId,
    dom: &std::collections::HashMap<
        crate::mir::BlockId,
        std::collections::HashSet<crate::mir::BlockId>,
    >,
) -> bool {
    for b in blocks {
        for (idx, instr) in b.instructions.iter().enumerate() {
            if get_instruction_uses(instr).contains(&dest) {
                if b.id == def_block {
                    if idx <= def_idx {
                        return false;
                    }
                } else if !dom.get(&b.id).map_or(false, |s| s.contains(&def_block)) {
                    return false;
                }
            }
        }
        // A terminator is ordered after every instruction in its block, so a use
        // in the defining block's own terminator is always after the definition.
        if b.id != def_block
            && get_terminator_reads(&b.terminator).contains(&dest)
            && !dom.get(&b.id).map_or(false, |s| s.contains(&def_block))
        {
            return false;
        }
    }
    true
}

/// Check if an instruction is loop-invariant (none of its operands use locals defined in the loop).
fn is_loop_invariant(
    instr: &Instruction,
    loop_defined: &std::collections::HashSet<LocalId>,
) -> bool {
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
                // GVN must never touch a `Move`. Rewriting `Use(Move(x))` into
                // `Use(Copy(y))` erases the ownership transfer, orphans the
                // carrier `MirMoveRecord` (false-Copy), and — because the value
                // table is control-flow-insensitive — merges moves from
                // mutually-exclusive branches, fabricating a false Reject on a
                // legal program. Only Copy/constant-derived values are
                // value-numbered. (C1-6 / C2)
                if matches!(rvalue, Rvalue::Use(_, Operand::Move(..))) {
                    continue;
                }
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
        Rvalue::FieldAccess {
            result_ty: _,
            object,
            field,
            struct_type,
        } => {
            hash_operand(object, &mut hasher);
            field.hash(&mut hasher);
            struct_type.hash(&mut hasher);
        }
        Rvalue::StructConstruct {
            result_ty: _,
            struct_type,
            fields,
        } => {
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
        Rvalue::VirtualCall {
            method_name,
            method_index,
            receiver,
            vtable,
            args,
            result_ty: _,
        } => {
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
        Place::Local {
            local, projection, ..
        } => {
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

pub fn loop_invariant_code_motion(
    func: &mut crate::mir::MirFunction,
    cfg: &crate::mir_cfg::MirCfg,
) -> usize {
    let _ = (func, cfg);
    0
}

/// Get successor block IDs from a basic block's terminator
fn get_block_successors(block: &BasicBlock) -> Vec<usize> {
    match &block.terminator {
        Terminator::Goto(target) => vec![*target],
        Terminator::SwitchInt {
            targets, otherwise, ..
        } => {
            let mut result = vec![*otherwise];
            for (_, target) in targets {
                result.push(*target);
            }
            result
        }
        Terminator::Call {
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
        Terminator::Return { .. } => vec![],
        Terminator::DropAndContinue(_, target) => vec![*target],
        Terminator::Unreachable => vec![],
        Terminator::Throw {
            catch_block,
            cleanup_block,
            ..
        } => vec![*catch_block, *cleanup_block],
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
        Terminator::CoroutineDrop {
            continue_target,
            unwind_target,
        } => {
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
    simplification_reporting_indexed(blocks).0
}

/// Like [`simplification`], but additionally returns the explicit per-block
/// instruction-index shift map for every self-assignment it removed
/// (WP-B2, AO-MIR-RECORD-LOCATION-SYNC-1B). The caller applies the map to the
/// location-keyed records so none is left at a stale statement index.
pub fn simplification_reporting_indexed(
    blocks: &mut Vec<BasicBlock>,
) -> (usize, Vec<(crate::mir::BlockId, Vec<usize>)>) {
    let mut total = 0;
    let mut all_shifts: Vec<(crate::mir::BlockId, Vec<usize>)> = Vec::new();

    for block in blocks.iter_mut() {
        let mut changes = 0;
        let block_id = block.id;
        let mut removed_indices: Vec<usize> = Vec::new();

        // Phase 1: per-block constant map for Copy simplification
        let mut const_map: std::collections::HashMap<LocalId, Constant> =
            std::collections::HashMap::new();

        let mut new_instrs = Vec::with_capacity(block.instructions.len());
        let mut old_idx: usize = 0;
        for instr in block.instructions.drain(..) {
            let this_idx = old_idx;
            old_idx += 1;
            // C1-6 / I2: locals this instruction moves are dead afterwards.
            let moved_from = get_moved_from_locals_instr(&instr);
            match &instr {
                Instruction::Assign(place, rvalue) => {
                    let dest = place.local();

                    // D4: a projected store defines one FIELD, never the whole local
                    // (see `constant_propagation`). Recording it as the local's constant
                    // folds a later `Copy` of the aggregate into that field's constant.
                    // A `Deref` store is not a field write: it may mutate ANY local,
                    // so no fact in this block survives it (F1).
                    if !place.is_simple() {
                        if place
                            .projection()
                            .iter()
                            .any(|projection| matches!(projection, crate::mir::Projection::Deref))
                        {
                            const_map.clear();
                        } else {
                            const_map.remove(&dest);
                        }
                    } else if let Rvalue::Use(_, Operand::Constant(_, c)) = rvalue {
                        // Record constant assignments
                        const_map.insert(dest, c.clone());
                    } else {
                        const_map.remove(&dest);
                    }

                    // Self-assignment: _0 = Copy(_0) → remove
                    if let Rvalue::Use(_, Operand::Copy(_, ref src_place)) = rvalue {
                        if src_place.local() == dest && place.is_simple() {
                            changes += 1;
                            removed_indices.push(this_idx);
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
            // C1-6 / I2: kill moved-from locals so Phase 2 cannot fold a later
            // read of them to a stale constant.
            for m in moved_from {
                const_map.remove(&m);
            }
        }

        block.instructions = new_instrs;

        if !removed_indices.is_empty() {
            removed_indices.sort_unstable();
            all_shifts.push((block_id, removed_indices));
        }

        // Phase 2: simplify Copy operands using const_map
        for instr in &mut block.instructions {
            if let Instruction::Assign(_, rvalue) = instr {
                simplify_copies_in_rvalue(rvalue, &const_map, &mut changes);
            }
        }

        total += changes;
    }

    (total, all_shifts)
}

/// Simplify algebraic identities (symbolic, not constant-folding).
fn simplify_binary_algebraic(
    ty: TypeId,
    op: BinaryOp,
    lhs: &Operand,
    rhs: &Operand,
) -> Option<Rvalue> {
    match op {
        // ── Add: x + 0 → x, 0 + x → x ──
        BinaryOp::Add => {
            if is_int_zero(rhs) {
                return Some(Rvalue::Use(ty, lhs.clone()));
            }
            if is_int_zero(lhs) {
                return Some(Rvalue::Use(ty, rhs.clone()));
            }
            if is_float_zero(rhs) {
                return Some(Rvalue::Use(ty, lhs.clone()));
            }
            if is_float_zero(lhs) {
                return Some(Rvalue::Use(ty, rhs.clone()));
            }
        }
        // ── Sub: x - 0 → x, x - x → 0 ──
        BinaryOp::Sub => {
            if is_int_zero(rhs) {
                return Some(Rvalue::Use(ty, lhs.clone()));
            }
            if is_float_zero(rhs) {
                return Some(Rvalue::Use(ty, lhs.clone()));
            }
            if operands_equal(lhs, rhs) {
                return Some(Rvalue::Use(ty, Operand::Constant(ty, Constant::Int(0))));
            }
        }
        // ── Mul: x * 1 → x, 1 * x → x, x * 0 → 0, 0 * x → 0 ──
        BinaryOp::Mul => {
            if is_int_one(rhs) {
                return Some(Rvalue::Use(ty, lhs.clone()));
            }
            if is_int_one(lhs) {
                return Some(Rvalue::Use(ty, rhs.clone()));
            }
            if is_float_one(rhs) {
                return Some(Rvalue::Use(ty, lhs.clone()));
            }
            if is_float_one(lhs) {
                return Some(Rvalue::Use(ty, rhs.clone()));
            }
            if is_int_zero(rhs) || is_int_zero(lhs) {
                return Some(Rvalue::Use(ty, Operand::Constant(ty, Constant::Int(0))));
            }
            if is_float_zero(rhs) || is_float_zero(lhs) {
                return Some(Rvalue::Use(ty, Operand::Constant(ty, Constant::Float(0.0))));
            }
        }
        // ── Div: x / 1 → x, x / 1.0 → x ──
        BinaryOp::Div => {
            if is_int_one(rhs) {
                return Some(Rvalue::Use(ty, lhs.clone()));
            }
            if is_float_one(rhs) {
                return Some(Rvalue::Use(ty, lhs.clone()));
            }
        }
        // ── And: x && true → x, x && false → false, x & x → x ──
        BinaryOp::And => {
            if is_bool_true(rhs) {
                return Some(Rvalue::Use(ty, lhs.clone()));
            }
            if is_bool_true(lhs) {
                return Some(Rvalue::Use(ty, rhs.clone()));
            }
            if is_bool_false(rhs) || is_bool_false(lhs) {
                return Some(Rvalue::Use(
                    ty,
                    Operand::Constant(ty, Constant::Bool(false)),
                ));
            }
            if operands_equal(lhs, rhs) {
                return Some(Rvalue::Use(ty, lhs.clone()));
            }
        }
        // ── Or: x || false → x, x || true → true, x | x → x ──
        BinaryOp::Or => {
            if is_bool_false(rhs) {
                return Some(Rvalue::Use(ty, lhs.clone()));
            }
            if is_bool_false(lhs) {
                return Some(Rvalue::Use(ty, rhs.clone()));
            }
            if is_bool_true(rhs) || is_bool_true(lhs) {
                return Some(Rvalue::Use(ty, Operand::Constant(ty, Constant::Bool(true))));
            }
            if operands_equal(lhs, rhs) {
                return Some(Rvalue::Use(ty, lhs.clone()));
            }
        }
        // ── Xor: x ^ 0 → x, 0 ^ x → x, x ^ x → 0 ──
        BinaryOp::Xor => {
            if is_int_zero(rhs) {
                return Some(Rvalue::Use(ty, lhs.clone()));
            }
            if is_int_zero(lhs) {
                return Some(Rvalue::Use(ty, rhs.clone()));
            }
            if operands_equal(lhs, rhs) {
                return Some(Rvalue::Use(ty, Operand::Constant(ty, Constant::Int(0))));
            }
        }
        // ── Shl: x << 0 → x ──
        BinaryOp::Shl => {
            if is_int_zero(rhs) {
                return Some(Rvalue::Use(ty, lhs.clone()));
            }
        }
        // ── Shr: x >> 0 → x ──
        BinaryOp::Shr => {
            if is_int_zero(rhs) {
                return Some(Rvalue::Use(ty, lhs.clone()));
            }
        }
        _ => {}
    }
    None
}

/// Simplify self-comparisons: x == x → true, x != x → false
fn simplify_self_compare(ty: TypeId, op: BinaryOp, lhs: &Operand, rhs: &Operand) -> Option<Rvalue> {
    if !operands_equal(lhs, rhs) {
        return None;
    }
    match op {
        BinaryOp::Eq | BinaryOp::Le | BinaryOp::Ge => {
            Some(Rvalue::Use(ty, Operand::Constant(ty, Constant::Bool(true))))
        }
        BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Gt => Some(Rvalue::Use(
            ty,
            Operand::Constant(ty, Constant::Bool(false)),
        )),
        _ => None,
    }
}

/// Replace Copy(local) with a constant if the local was assigned a constant in this block.
fn simplify_copies_in_rvalue(
    rvalue: &mut Rvalue,
    const_map: &std::collections::HashMap<LocalId, Constant>,
    changes: &mut usize,
) {
    match rvalue {
        // C1-6 / I2: only a `Copy` may be replaced by a known constant. A
        // `Move` is an ownership transfer and must stay visible: folding it
        // would orphan the carrier record (OGA-MOVE false-Move) and defeat drop
        // elision (DBLFREE-R3), producing a false Reject on safe programs.
        Rvalue::Use(ty, Operand::Copy(op_ty, Place::Local { local, .. })) => {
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

fn simplify_operand_const(
    operand: &mut Operand,
    const_map: &std::collections::HashMap<LocalId, Constant>,
    _ty: TypeId,
    changes: &mut usize,
) {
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
        (
            Operand::Copy(_, p1) | Operand::Move(_, p1),
            Operand::Copy(_, p2) | Operand::Move(_, p2),
        ) => p1 == p2,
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

/// Record-maintaining variant of [`optimize_mir`] for the lowering path
/// (`ast_to_mir::generate_mir_from_program`). It runs the same pass pipeline,
/// but every sub-pass that removes instructions reports an explicit per-block
/// instruction-index shift map which is then applied to the location-keyed
/// move/drop/borrow records, so no record is left stranded at a stale statement
/// index (WP-B1/B2/B3, AO-MIR-RECORD-LOCATION-SYNC-1B).
///
/// Retirement of unreachable-block / removed-`Drop` records is intentionally
/// left to the caller, which already diffs `emitted_drop_ids()` around this
/// call. This function only keeps coordinates in sync.
pub fn optimize_mir_maintaining_records(func: &mut crate::mir::MirFunction) -> usize {
    let mut total = 0;

    // WP-B1: DCE — explicit shift reporting (Stage 1A discipline).
    let (ch, _removed_drops, shifts) = dead_code_elimination_reporting_indexed(&mut func.blocks);
    total += ch;
    if !shifts.is_empty() {
        func.apply_dce_index_shifts(&shifts);
    }

    // In-place passes (no instruction-index change): already safe for records.
    total += constant_folding(&mut func.blocks);
    total += constant_propagation(&mut func.blocks);
    total += copy_propagation(&mut func.blocks);

    // WP-B2: simplification (self-assignment removal) — explicit shift reporting.
    let (ch2, shifts2) = simplification_reporting_indexed(&mut func.blocks);
    total += ch2;
    if !shifts2.is_empty() {
        func.apply_dce_index_shifts(&shifts2);
    }

    total += common_subexpression_elimination(&mut func.blocks);

    // WP-B3: loop optimization — never hoists `Move` carriers; explicit shift
    // reporting for the invariant instructions it removes.
    let (ch3, shifts3) = loop_optimization_reporting_indexed(&mut func.blocks);
    total += ch3;
    if !shifts3.is_empty() {
        func.apply_dce_index_shifts(&shifts3);
    }

    total
}

#[cfg(test)]
mod wpb_record_sync_tests {
    use super::*;
    use crate::mir::{Location, MirFunction, MirMoveRecord, ORPHAN_SENTINEL};

    fn is_move_carrier(instr: &Instruction) -> bool {
        matches!(
            instr,
            Instruction::Assign(_, Rvalue::Use(_, Operand::Move(..)))
        )
    }

    /// WP-B1 (AO-MIR-RECORD-LOCATION-SYNC-1B): the *lowering* optimizer must
    /// maintain the location-keyed move records exactly like the pipeline DCE.
    /// A dead instruction removed ahead of a surviving `Move` carrier shifts the
    /// carrier; the committed record must follow it, never stay stranded at the
    /// stale index (which the gate reads as a `false_move` => false Reject).
    #[test]
    fn wp_b1_lowering_optimizer_shifts_move_records() {
        let mut mir = MirFunction::new();
        let b0 = mir.add_block();
        {
            let blk = mir
                .blocks
                .iter_mut()
                .find(|b| b.id == b0)
                .expect("block exists");
            // old index 0: dead assignment (dest local 9 never used) -> DCE removes it
            blk.instructions.push(Instruction::Assign(
                Place::local_only(9),
                Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(0))),
            ));
            // old index 1: move carrier `local 8 = move(local 0)` (SideEffect::Move) -> kept
            blk.instructions.push(Instruction::Assign(
                Place::local_only(8),
                Rvalue::Use(TypeId(0), Operand::Move(TypeId(0), Place::local_only(0))),
            ));
            blk.terminator = Terminator::Return { value: None };
        }
        // Committed carrier record anchored at the carrier's original index 1.
        mir.move_records.push(MirMoveRecord {
            place: Place::local_only(0),
            ty: TypeId(0),
            location: Location {
                block: b0,
                statement: 1,
            },
            terminal: false,
            fact: None,
        });

        let _ = optimize_mir_maintaining_records(&mut mir);

        let blk = mir
            .blocks
            .iter()
            .find(|b| b.id == b0)
            .expect("block survives");
        let carrier_pos = blk
            .instructions
            .iter()
            .position(is_move_carrier)
            .expect("the move carrier must survive the optimizer");
        assert_eq!(
            carrier_pos, 0,
            "the dead assignment ahead of the carrier is removed"
        );
        assert_eq!(
            mir.move_records[0].location,
            Location {
                block: b0,
                statement: 0
            },
            "the committed move record must follow its carrier, never stay stale"
        );
        assert_ne!(
            mir.move_records[0].location.statement, ORPHAN_SENTINEL,
            "the carrier was not removed, so the record must not be orphaned"
        );
    }

    /// WP-B2: `simplification` removes self-assignments and must report the
    /// per-block shift map so records anchored behind the removal follow it.
    #[test]
    fn wp_b2_simplification_reports_index_shifts() {
        let mut mir = MirFunction::new();
        let b0 = mir.add_block();
        {
            let blk = mir
                .blocks
                .iter_mut()
                .find(|b| b.id == b0)
                .expect("block exists");
            // index 0: self-assignment `local 0 = copy(local 0)` -> removed
            blk.instructions.push(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(0))),
            ));
            // index 1: an ordinary use (kept)
            blk.instructions.push(Instruction::Assign(
                Place::local_only(1),
                Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(0))),
            ));
        }
        mir.move_records.push(MirMoveRecord {
            place: Place::local_only(0),
            ty: TypeId(0),
            location: Location {
                block: b0,
                statement: 1,
            },
            terminal: false,
            fact: None,
        });

        let (removed, shifts) = simplification_reporting_indexed(&mut mir.blocks);
        assert_eq!(removed, 1, "the self-assignment is removed");
        assert_eq!(shifts, vec![(b0, vec![0usize])]);
        mir.apply_dce_index_shifts(&shifts);
        assert_eq!(
            mir.move_records[0].location,
            Location {
                block: b0,
                statement: 0
            },
            "the record must follow the removed self-assignment"
        );
    }

    /// WP-B3a: `loop_optimization` must never hoist a `Move` carrier, so a
    /// committed carrier record can never be orphaned by loop-invariant motion.
    #[test]
    fn wp_b3_loop_optimization_never_hoists_move_carriers() {
        let mut mir = MirFunction::new();
        let b0 = mir.add_block();
        let b1 = mir.add_block();
        {
            let blk0 = mir.blocks.iter_mut().find(|b| b.id == b0).expect("b0");
            blk0.terminator = Terminator::Goto(b1);
            let blk1 = mir.blocks.iter_mut().find(|b| b.id == b1).expect("b1");
            // loop-invariant move carrier: source local 0 is defined OUTSIDE the loop
            blk1.instructions.push(Instruction::Assign(
                Place::local_only(8),
                Rvalue::Use(TypeId(0), Operand::Move(TypeId(0), Place::local_only(0))),
            ));
            // loop-invariant *pure* instruction (legitimately hoistable)
            blk1.instructions.push(Instruction::Assign(
                Place::local_only(7),
                Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(0))),
            ));
            blk1.terminator = Terminator::Goto(b0); // back edge b1 -> b0
        }

        let _ = loop_optimization_reporting_indexed(&mut mir.blocks);

        let b1_carrier = mir
            .blocks
            .iter()
            .find(|b| b.id == b1)
            .expect("b1 survives")
            .instructions
            .iter()
            .any(is_move_carrier);
        assert!(
            b1_carrier,
            "a Move carrier must never be hoisted out of its block"
        );
        for blk in mir.blocks.iter().filter(|b| b.id != b1) {
            assert!(
                !blk.instructions.iter().any(is_move_carrier),
                "no relocated Move carrier may appear in block {}",
                blk.id
            );
        }
    }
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
// ===========================================================================
// WP-B+ (AO-OWNERSHIP-PROGRAM-01) — record-maintenance audit of the passes
// that are NOT covered by WP-B1/B2/B3.
// ===========================================================================
//
// Audit result (each pass, with the evidence that closes it):
//
//   | pass                          | mutates the insn vector | reports shifts |
//   |-------------------------------|-------------------------|----------------|
//   | dead_code_elimination         | YES (remove + retain)   | YES (WP-B1)    |
//   | simplification                | YES (remove)            | YES (WP-B2)    |
//   | loop_optimization             | YES (remove + PREHEADER)| YES (WP-B3)    |
//   | constant_folding              | no — rvalue/terminator  | n/a            |
//   | constant_propagation          | no — rvalue contents    | n/a            |
//   | copy_propagation              | no — operand contents   | n/a (WP-H+ H3/H4) |
//   | common_subexpression_elim.    | **NOTHING AT ALL**      | n/a — see P3   |
//
//   * "merge": there is no block-merging pass in the crate. Every `merge_block`
//     symbol is a *local join-block* built by the lowering for `if`/loop
//     control flow, never a transform that fuses blocks — so the merge half of
//     the audit is "not applicable", with the search as the evidence.
//   * "renumber": `mir_canonicalize::renumber_blocks` migrates all three
//     record kinds (`borrows`/`move_records`/`drop_records`) and ORPHANS a
//     record whose block was removed instead of silently re-pointing it.
//   * "fold": `eval_constant` accepts ONLY `Operand::Constant` (`_ => None`),
//     so neither a `Move` nor a `Copy` is foldable, and `constant_propagation`
//   * `fold_constant_with_map`/`eval_constant_with_map` carry the C1-6
//     `Operand::Move -> None` guards. P4 pins that through the pass pipeline.
#[cfg(test)]
mod wpbplus_record_integrity_property_tests {
    use super::*;
    use crate::mir::{Location, MirFunction, MirMoveRecord, ORPHAN_SENTINEL};

    fn is_move_carrier(instr: &Instruction) -> bool {
        matches!(
            instr,
            Instruction::Assign(_, Rvalue::Use(_, Operand::Move(..)))
        )
    }

    /// The exact per-function lowering sequence the driver performs
    /// (`ast_to_mir`): the record-maintaining optimizer, then the Design-C
    /// block renumbering. Every property below runs THIS sequence, because a
    /// coordinate invariant that holds for the optimizer alone does not hold
    /// for the shipping lowering path — the preheader inserted by
    /// `loop_optimization` shifts block indices, and only `renumber_blocks`
    /// migrates the records' `block` field afterwards.
    fn lower(func: &mut MirFunction) {
        let _ = optimize_mir_maintaining_records(func);
        crate::mir_canonicalize::renumber_blocks(func);
    }

    /// Entry → header → body (back edge) → exit. Two independent mutations
    /// fire on this fixture:
    ///   * DCE removes a dead assignment at the top of the EXIT block, shifting
    ///     the statement index of the move carrier anchored behind it (WP-B1);
    ///   * LICM hoists a PURE loop-invariant instruction out of the body and
    ///     INSERTS A PREHEADER, shifting the *block* index of the exit block —
    ///     a shift no statement-map can repair (WP-B3 + renumber).
    fn loop_then_exit_fixture() -> MirFunction {
        let mut mir = MirFunction::new();
        let b0 = mir.add_block();
        let b1 = mir.add_block();
        let b2 = mir.add_block();
        let b3 = mir.add_block();
        {
            let blk = mir.blocks.iter_mut().find(|b| b.id == b0).unwrap();
            blk.instructions.push(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(0))),
            ));
            // discr is a LOCAL, not a literal, so `constant_folding`'s
            // SwitchInt→Goto fold does not pre-empt the branch structure.
            blk.terminator = Terminator::SwitchInt {
                discr: Operand::Copy(TypeId(0), Place::local_only(3)),
                targets: vec![(0, b1)],
                otherwise: b3,
            };
        }
        {
            let blk = mir.blocks.iter_mut().find(|b| b.id == b1).unwrap();
            blk.terminator = Terminator::SwitchInt {
                discr: Operand::Copy(TypeId(0), Place::local_only(3)),
                targets: vec![(0, b2)],
                otherwise: b3,
            };
        }
        {
            let blk = mir.blocks.iter_mut().find(|b| b.id == b2).unwrap();
            // PURE + loop-invariant (no local operands) → hoisted to a preheader.
            blk.instructions.push(Instruction::Assign(
                Place::local_only(5),
                Rvalue::BinaryOp(
                    TypeId(0),
                    BinaryOp::Add,
                    Operand::Constant(TypeId(0), Constant::Int(1)),
                    Operand::Constant(TypeId(0), Constant::Int(2)),
                ),
            ));
            blk.terminator = Terminator::Goto(b1);
        }
        {
            let blk = mir.blocks.iter_mut().find(|b| b.id == b3).unwrap();
            // DEAD (local 9 is never used) → DCE removes it and shifts the rest.
            blk.instructions.push(Instruction::Assign(
                Place::local_only(9),
                Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(99))),
            ));
            // The move carrier; its record is committed at statement 1.
            blk.instructions.push(Instruction::Assign(
                Place::local_only(1),
                Rvalue::Use(TypeId(0), Operand::Move(TypeId(0), Place::local_only(0))),
            ));
            // Keeps local 5 live, so DCE does not delete the hoisted instruction.
            blk.instructions.push(Instruction::Assign(
                Place::local_only(2),
                Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(5))),
            ));
            blk.terminator = Terminator::Return { value: None };
        }
        mir.move_records.push(MirMoveRecord {
            place: Place::local_only(0),
            ty: TypeId(0),
            location: Location {
                block: b3,
                statement: 1,
            },
            terminal: false,
            fact: None,
        });
        mir
    }

    /// **The record ⇄ location property.** After the full lowering sequence, a
    /// surviving carrier record must sit at the *exact* `(block, statement)` of
    /// its serving instruction in the shipping MIR — after BOTH a statement
    /// shift and a block-index shift — and must never be orphaned while its
    /// carrier still exists.
    #[test]
    fn wpbplus_p1_record_coordinate_survives_statement_shift_and_preheader_insert() {
        let mut mir = loop_then_exit_fixture();
        let b3 = mir.blocks.iter().find(|b| b.id == 3).unwrap().id;
        lower(&mut mir);

        let rec = &mir.move_records[0];
        assert_ne!(
            rec.location.statement, ORPHAN_SENTINEL,
            "the carrier survives, so its record must NOT be orphaned"
        );

        let carrier_block = mir
            .blocks
            .iter()
            .find(|b| b.id == rec.location.block)
            .expect("the record's block id must still exist after the preheader insert + renumber");
        let carrier_idx = carrier_block
            .instructions
            .iter()
            .position(is_move_carrier)
            .expect("the move carrier must survive the optimizer");

        assert_eq!(
            rec.location.statement, carrier_idx,
            "the record must point at the carrier's POST-shift statement index \
             (dead assignment removed ahead of it)"
        );
        assert_eq!(
            rec.place,
            Place::local_only(0),
            "fold/propagation must never retarget the place named by a committed record"
        );

        // Witness the two shifts actually happened, so this cannot silently
        // degrade into a vacuous test:
        assert_eq!(
            carrier_idx, 0,
            "the dead assignment ahead of the carrier was removed"
        );
        assert_ne!(
            rec.location.block, b3,
            "LICM inserted a PREHEADER, so the exit block's index moved — the record's \
             `block` must have been migrated by `renumber_blocks`, not left stale"
        );
        assert_eq!(
            mir.blocks.iter().position(|b| b.id == rec.location.block),
            Some(rec.location.block as usize),
            "the `blocks[i].id == i` invariant must hold for records too"
        );
    }

    /// No record may be silently lost while its carrier still exists: the only
    /// legal loss of a record is an ORPHAN explicitly set by the transform that
    /// removed the carrier.
    #[test]
    fn wpbplus_p2_record_count_is_conserved_through_lowering() {
        let mut mir = loop_then_exit_fixture();
        assert_eq!(mir.move_records.len(), 1, "precondition");
        lower(&mut mir);
        assert_eq!(
            mir.move_records.len(),
            1,
            "a carrier record is never dropped by the optimizer — only re-anchored or orphaned"
        );
    }

    /// **The CSE hazard.** `common_subexpression_elimination` is called by
    /// `optimize_mir_maintaining_records` WITHOUT a shift map, and that is only
    /// safe because the pass mutates nothing at all — it counts duplicate
    /// expressions and returns. This pins that reality, and is the forward
    /// guard for the latent hazard: if anyone ever implements the elimination,
    /// every record anchored behind a removed duplicate goes stale and this
    /// (or P1) fails, forcing the pass to report shifts like DCE/simplification.
    #[test]
    fn wpbplus_p3_cse_counts_but_removes_nothing_and_owes_no_shift_map() {
        let mut mir = MirFunction::new();
        let b0 = mir.add_block();
        {
            let blk = mir.blocks.iter_mut().find(|b| b.id == b0).unwrap();
            blk.instructions.push(Instruction::Assign(
                Place::local_only(8),
                Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(0))),
            ));
            // identical rvalue → CSE counts one duplicate
            blk.instructions.push(Instruction::Assign(
                Place::local_only(9),
                Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(0))),
            ));
            blk.instructions.push(Instruction::Assign(
                Place::local_only(1),
                Rvalue::Use(TypeId(0), Operand::Move(TypeId(0), Place::local_only(0))),
            ));
            blk.terminator = Terminator::Return { value: None };
        }
        mir.move_records.push(MirMoveRecord {
            place: Place::local_only(0),
            ty: TypeId(0),
            location: Location {
                block: b0,
                statement: 2,
            },
            terminal: false,
            fact: None,
        });

        let changes = common_subexpression_elimination(&mut mir.blocks);

        assert!(
            changes > 0,
            "the pass reports duplicate subexpressions (this is its only observable effect)"
        );
        assert_eq!(
            mir.blocks
                .iter()
                .find(|b| b.id == b0)
                .unwrap()
                .instructions
                .len(),
            3,
            "it removes NOTHING today — hence no shift map is owed to the records. \
             Implementing the elimination without shift reporting would strand every \
             record anchored behind a removed duplicate (WP-B+ finding for the owner)"
        );
        assert_eq!(
            mir.move_records[0].location,
            Location {
                block: b0,
                statement: 2
            },
            "no removal, so no shift may be applied to the record"
        );
    }

    /// **The fold audit.** Neither `constant_folding` nor `constant_propagation`
    /// may retarget or erase a committed `Move` source (C1-6 / WP-H+). The
    /// discriminating property, over one pipeline:
    ///   * a `Copy` of a known constant IS folded (the optimization is real);
    ///   * the `Move` of the same local is left untouched (its carrier record
    ///     must keep naming the same place);
    ///   * a `Copy` AFTER the move is NOT folded — the move kills the map entry,
    ///     so no later read can be folded into a stale constant that would hide
    ///     a use-after-move.
    #[test]
    fn wpbplus_p4_fold_and_propagation_never_retarget_a_move_source() {
        let ty = TypeId(0);
        let use_const = |dest: usize, op: Operand| {
            Instruction::Assign(Place::local_only(dest), Rvalue::Use(ty, op))
        };
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![
                use_const(0, Operand::Constant(ty, Constant::Int(5))),
                use_const(2, Operand::Copy(ty, Place::local_only(0))),
                use_const(1, Operand::Move(ty, Place::local_only(0))),
                use_const(3, Operand::Copy(ty, Place::local_only(0))),
            ],
            terminator: Terminator::Return { value: None },
        }];

        constant_folding(&mut blocks);
        constant_propagation(&mut blocks);

        // `Instruction` is not `PartialEq`, so the shapes are compared through
        // their `Debug` rendering (the same rendering the MIR dumps use).
        let insns = &blocks[0].instructions;
        let show = |i: usize| format!("{:?}", insns[i]);
        assert_eq!(
            show(1),
            format!(
                "{:?}",
                Instruction::Assign(
                    Place::local_only(2),
                    Rvalue::Use(ty, Operand::Constant(ty, Constant::Int(5)))
                )
            ),
            "a COPY of a known constant is folded — the optimization is real, not a stub"
        );
        assert_eq!(
            show(2),
            format!(
                "{:?}",
                use_const(1, Operand::Move(ty, Place::local_only(0)))
            ),
            "a MOVE is never folded, erased or retargeted — its carrier record must keep \
             naming the same place (C1-6)"
        );
        assert_eq!(
            show(3),
            format!(
                "{:?}",
                use_const(3, Operand::Copy(ty, Place::local_only(0)))
            ),
            "a COPY after the move is not folded: the move killed the constant map, so no \
             later read can become a stale constant that hides a use-after-move (C1-6)"
        );
    }

    /// **Orphan discipline under block removal.** A record whose block is
    /// removed must be ORPHANED (`statement = ORPHAN_SENTINEL`), never silently
    /// re-pointed to a surviving neighbour — a re-pointed record would "serve"
    /// an instruction it never described and could fabricate an Accept.
    #[test]
    fn wpbplus_p5_record_of_a_removed_block_is_orphaned_never_repointed() {
        let mut mir = MirFunction::new();
        let b0 = mir.add_block();
        let b1 = mir.add_block();
        {
            let blk = mir.blocks.iter_mut().find(|b| b.id == b0).unwrap();
            blk.terminator = Terminator::Return { value: None };
        }
        // b1 is UNREACHABLE (nothing jumps to it) and holds a move carrier.
        {
            let blk = mir.blocks.iter_mut().find(|b| b.id == b1).unwrap();
            blk.instructions.push(Instruction::Assign(
                Place::local_only(1),
                Rvalue::Use(TypeId(0), Operand::Move(TypeId(0), Place::local_only(0))),
            ));
            blk.terminator = Terminator::Return { value: None };
        }
        mir.move_records.push(MirMoveRecord {
            place: Place::local_only(0),
            ty: TypeId(0),
            location: Location {
                block: b1,
                statement: 0,
            },
            terminal: false,
            fact: None,
        });

        lower(&mut mir);

        assert!(
            mir.blocks.iter().all(|b| b.id != b1),
            "DCE removed the unreachable block"
        );
        let rec = &mir.move_records[0];
        assert_eq!(
            rec.location.statement, ORPHAN_SENTINEL,
            "the record's block is gone: it must be ORPHANED explicitly, never silently \
             re-pointed at a neighbouring block (which would serve a foreign instruction)"
        );
    }

    /// **The `merge` audit.** `canonicalize` runs FIRST in the driver
    /// (`main.rs:1689` / `:2240`) and `merge_linear_blocks` FUSES a
    /// single-predecessor block into its predecessor. The instructions survive
    /// — appended at `pred.len()` as the base offset — so a record pointing
    /// into the merged-away block must be RE-ANCHORED (`block := pred`,
    /// `statement += base_offset`), never orphaned: orphaning a served carrier
    /// turns it into an unserved one and yields a fail-closed false Reject.
    /// This is the "merge" half of the WP-B+ audit.
    #[test]
    fn wpbplus_p6_canonicalize_merge_reanchors_records_onto_the_surviving_block() {
        let mut mir = MirFunction::new();
        let b0 = mir.add_block();
        let b1 = mir.add_block();
        {
            let blk = mir.blocks.iter_mut().find(|b| b.id == b0).unwrap();
            blk.instructions.push(Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(0))),
            ));
            blk.terminator = Terminator::Goto(b1);
        }
        // b1 has exactly ONE predecessor and that predecessor ends in a Goto,
        // so `merge_linear_blocks` fuses b1 into b0 (base_offset = 1).
        {
            let blk = mir.blocks.iter_mut().find(|b| b.id == b1).unwrap();
            blk.instructions.push(Instruction::Assign(
                Place::local_only(1),
                Rvalue::Use(TypeId(0), Operand::Move(TypeId(0), Place::local_only(0))),
            ));
            blk.terminator = Terminator::Return { value: None };
        }
        mir.move_records.push(MirMoveRecord {
            place: Place::local_only(0),
            ty: TypeId(0),
            location: Location {
                block: b1,
                statement: 0,
            },
            terminal: false,
            fact: None,
        });

        let merged = crate::mir_canonicalize::canonicalize(&mut mir);

        assert!(
            merged > 0,
            "the linear block must actually be merged (witness)"
        );
        assert_eq!(mir.blocks.len(), 1, "b1 was fused into b0");
        assert_eq!(
            mir.move_records.len(),
            1,
            "a merge never drops a record, it only re-anchors it"
        );
        let rec = &mir.move_records[0];
        let blk = mir
            .blocks
            .iter()
            .find(|b| b.id == rec.location.block)
            .expect("the re-anchored block must exist after the merge");
        let idx = blk
            .instructions
            .iter()
            .position(is_move_carrier)
            .expect("the carrier must survive the merge");
        assert_eq!(
            rec.location.statement, idx,
            "the record must be RE-ANCHORED onto the surviving block (base_offset = 1) \
             and still name its carrier exactly"
        );
    }
}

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
        let caller_total: usize = functions[func_idx]
            .blocks
            .iter()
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
                Terminator::Call {
                    func: Operand::Constant(_, Constant::String(fname)),
                    args,
                    destination,
                    target,
                    unwind,
                    ..
                } => (
                    fname.clone(),
                    args.clone(),
                    destination.as_ref().map(|(p, _)| p.clone()),
                    *target,
                    *unwind,
                ),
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
            let callee_instr_count: usize =
                callee.blocks.iter().map(|b| b.instructions.len()).sum();

            if callee_instr_count > MAX_INLINE_INSTRS || callee_block_count == 0 {
                continue;
            }

            // Compute the max block id currently in the caller
            let max_caller_block_id = functions[func_idx]
                .blocks
                .iter()
                .map(|b| b.id)
                .max()
                .unwrap_or(0);

            // C3.4 FIX (pipeline tests): compute the true max local id in use.
            // The old formula mapped over `l.ty.0` — TYPE ids, not local ids
            // (LocalDecl has no id field; locals are indexed by vec position).
            // That let inlined locals collide with live caller locals.
            // Scan metadata length, param count, and every referenced local.
            let mut max_caller_local = functions[func_idx]
                .locals
                .len()
                .saturating_sub(1)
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
                        Instruction::Drop(p, _) => {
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
            let mut inlined_blocks: Vec<BasicBlock> = callee
                .blocks
                .into_iter()
                .map(|mut b| {
                    b.id += block_offset;
                    remap_block(&mut b, block_offset, local_offset);
                    b
                })
                .collect();

            // Map callee params to caller args
            // callee locals 0..param_count correspond to the arguments
            let param_count = callee.param_count;

            // C3.4 FIX (pipeline tests): fresh block id for the param block.
            // The old formula `block_offset - 1` equals max_caller_block_id,
            // colliding with an existing caller block. Take one past every
            // existing id instead (caller blocks AND remapped callee blocks).
            let param_block_id = inlined_blocks
                .iter()
                .map(|b| b.id)
                .chain(std::iter::once(max_caller_block_id))
                .max()
                .unwrap_or(0)
                + 1;

            // Create parameter mapping assignments
            let mut param_instrs = Vec::new();
            for (i, arg) in args.iter().enumerate() {
                if i < param_count {
                    // _local_offset + i = arg
                    param_instrs.push(Instruction::Assign(
                        Place::Local {
                            local: (local_offset + i),
                            projection: vec![],
                        },
                        Rvalue::Use(crate::mir::TypeId(0), arg.clone()),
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
        Terminator::SwitchInt {
            targets, otherwise, ..
        } => {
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
            Instruction::Drop(place, _) => {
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
        Rvalue::VirtualCall {
            receiver,
            vtable,
            args,
            ..
        } => {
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
    let orig_effects: usize = original
        .iter()
        .flat_map(|b| &b.instructions)
        .filter(|i| {
            matches!(i, Instruction::Assign(_, r) if {
                !matches!(crate::optimizer_contract::classify_rvalue_side_effect(r),
                    crate::optimizer_contract::SideEffect::Pure)
            })
        })
        .count();
    let opt_effects: usize = optimized
        .iter()
        .flat_map(|b| &b.instructions)
        .filter(|i| {
            matches!(i, Instruction::Assign(_, r) if {
                !matches!(crate::optimizer_contract::classify_rvalue_side_effect(r),
                    crate::optimizer_contract::SideEffect::Pure)
            })
        })
        .count();

    checks.push(CertCheck {
        name: "side_effects_preserved",
        passed: opt_effects >= orig_effects,
        detail: format!("pre={} post={}", orig_effects, opt_effects),
    });

    // Check 2: No Drop instructions lost
    let orig_drops = original
        .iter()
        .flat_map(|b| &b.instructions)
        .filter(|i| matches!(i, Instruction::Drop(_, _)))
        .count();
    let opt_drops = optimized
        .iter()
        .flat_map(|b| &b.instructions)
        .filter(|i| matches!(i, Instruction::Drop(_, _)))
        .count();
    checks.push(CertCheck {
        name: "drops_preserved",
        passed: opt_drops >= orig_drops,
        detail: format!("pre={} post={}", orig_drops, opt_drops),
    });

    // Check 3: No blocks removed if they had calls
    let orig_call_blocks = original
        .iter()
        .filter(|b| matches!(&b.terminator, Terminator::Call { .. }))
        .count();
    let opt_call_blocks = optimized
        .iter()
        .filter(|b| matches!(&b.terminator, Terminator::Call { .. }))
        .count();
    checks.push(CertCheck {
        name: "call_blocks_preserved",
        passed: opt_call_blocks >= orig_call_blocks || opt_call_blocks == 0,
        detail: format!("pre={} post={}", orig_call_blocks, opt_call_blocks),
    });

    // Check 4: Borrow instructions preserved
    let orig_borrows = original
        .iter()
        .flat_map(|b| &b.instructions)
        .filter(|i| matches!(i, Instruction::Assign(_, Rvalue::Borrow(..))))
        .count();
    let opt_borrows = optimized
        .iter()
        .flat_map(|b| &b.instructions)
        .filter(|i| matches!(i, Instruction::Assign(_, Rvalue::Borrow(..))))
        .count();
    checks.push(CertCheck {
        name: "borrows_preserved",
        passed: opt_borrows >= orig_borrows,
        detail: format!("pre={} post={}", orig_borrows, opt_borrows),
    });

    // Check 5: Return terminators present in optimized
    let orig_returns = original
        .iter()
        .filter(|b| matches!(&b.terminator, Terminator::Return { .. }))
        .count();
    let opt_returns = optimized
        .iter()
        .filter(|b| matches!(&b.terminator, Terminator::Return { .. }))
        .count();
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![
                Instruction::Assign(
                    Place::local_only(0),
                    Rvalue::BinaryOp(
                        TypeId(0),
                        BinaryOp::Add,
                        Operand::Constant(TypeId(0), Constant::Int(5)),
                        Operand::Constant(TypeId(0), Constant::Int(3)),
                    ),
                ),
                Instruction::Assign(
                    Place::local_only(1),
                    Rvalue::BinaryOp(
                        TypeId(0),
                        BinaryOp::Sub,
                        Operand::Constant(TypeId(0), Constant::Int(10)),
                        Operand::Constant(TypeId(0), Constant::Int(4)),
                    ),
                ),
                Instruction::Assign(
                    Place::local_only(2),
                    Rvalue::BinaryOp(
                        TypeId(0),
                        BinaryOp::Mul,
                        Operand::Constant(TypeId(0), Constant::Int(6)),
                        Operand::Constant(TypeId(0), Constant::Int(7)),
                    ),
                ),
                Instruction::Assign(
                    Place::local_only(3),
                    Rvalue::BinaryOp(
                        TypeId(0),
                        BinaryOp::Div,
                        Operand::Constant(TypeId(0), Constant::Int(20)),
                        Operand::Constant(TypeId(0), Constant::Int(4)),
                    ),
                ),
                Instruction::Assign(
                    Place::local_only(4),
                    Rvalue::BinaryOp(
                        TypeId(0),
                        BinaryOp::Mod,
                        Operand::Constant(TypeId(0), Constant::Int(17)),
                        Operand::Constant(TypeId(0), Constant::Int(5)),
                    ),
                ),
            ],
            terminator: Terminator::Return { value: None },
        }];

        let changes = constant_folding(&mut blocks);
        assert_eq!(changes, 5);
    }

    // Verification Test: Constant Folding - Comparison Operations
    #[test]
    fn test_constant_folding_comparisons() {
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![
                Instruction::Assign(
                    Place::local_only(0),
                    Rvalue::BinaryOp(
                        TypeId(0),
                        BinaryOp::Eq,
                        Operand::Constant(TypeId(0), Constant::Int(5)),
                        Operand::Constant(TypeId(0), Constant::Int(5)),
                    ),
                ),
                Instruction::Assign(
                    Place::local_only(1),
                    Rvalue::BinaryOp(
                        TypeId(0),
                        BinaryOp::Lt,
                        Operand::Constant(TypeId(0), Constant::Int(3)),
                        Operand::Constant(TypeId(0), Constant::Int(7)),
                    ),
                ),
                Instruction::Assign(
                    Place::local_only(2),
                    Rvalue::BinaryOp(
                        TypeId(0),
                        BinaryOp::Gt,
                        Operand::Constant(TypeId(0), Constant::Int(10)),
                        Operand::Constant(TypeId(0), Constant::Int(5)),
                    ),
                ),
            ],
            terminator: Terminator::Return { value: None },
        }];

        let changes = constant_folding(&mut blocks);
        assert_eq!(changes, 3);
    }

    // Verification Test: Constant Folding - Boolean Operations
    #[test]
    fn test_constant_folding_boolean() {
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![
                Instruction::Assign(
                    Place::local_only(0),
                    Rvalue::BinaryOp(
                        TypeId(0),
                        BinaryOp::And,
                        Operand::Constant(TypeId(0), Constant::Bool(true)),
                        Operand::Constant(TypeId(0), Constant::Bool(false)),
                    ),
                ),
                Instruction::Assign(
                    Place::local_only(1),
                    Rvalue::BinaryOp(
                        TypeId(0),
                        BinaryOp::Or,
                        Operand::Constant(TypeId(0), Constant::Bool(true)),
                        Operand::Constant(TypeId(0), Constant::Bool(false)),
                    ),
                ),
                Instruction::Assign(
                    Place::local_only(2),
                    Rvalue::UnaryOp(
                        TypeId(0),
                        UnaryOp::Not,
                        Operand::Constant(TypeId(0), Constant::Bool(true)),
                    ),
                ),
            ],
            terminator: Terminator::Return { value: None },
        }];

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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![
                Instruction::Assign(
                    Place::local_only(0),
                    Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(42))),
                ),
                Instruction::Assign(
                    Place::local_only(1),
                    Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(42))),
                ), // Same
            ],
            terminator: Terminator::Return { value: None },
        }];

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
                instructions: vec![Instruction::Assign(
                    Place::local_only(0),
                    Rvalue::BinaryOp(
                        TypeId(0),
                        BinaryOp::Add,
                        Operand::Constant(TypeId(0), Constant::Int(2)),
                        Operand::Constant(TypeId(0), Constant::Int(3)),
                    ),
                )],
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

    fn mk_const_i(v: i64) -> Operand {
        Operand::Constant(TypeId(0), Constant::Int(v))
    }
    fn mk_const_f(v: f64) -> Operand {
        Operand::Constant(TypeId(0), Constant::Float(v))
    }
    fn mk_const_b(v: bool) -> Operand {
        Operand::Constant(TypeId(0), Constant::Bool(v))
    }

    fn fold_one_instr(instr: Instruction) -> (Instruction, usize) {
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![instr],
            terminator: Terminator::Return { value: None },
        }];
        let changes = constant_folding(&mut blocks);
        let result = blocks
            .into_iter()
            .next()
            .unwrap()
            .instructions
            .into_iter()
            .next()
            .unwrap();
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
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => {
                assert_eq!(v, 6)
            }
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
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => {
                assert_eq!(v, 56)
            }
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
                Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Bool(v)))) => {
                    assert_eq!(v, expected)
                }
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
            Rvalue::BinaryOp(
                TypeId(0),
                BinaryOp::And,
                mk_const_b(true),
                mk_const_b(false),
            ),
        ));
        match result {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Bool(v)))) => {
                assert!(!v)
            }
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
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => {
                assert_eq!(v, 0xF0)
            }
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
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => {
                assert_eq!(v, 16)
            }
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
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => {
                assert_eq!(v, 42)
            }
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
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => {
                assert_eq!(v, 42)
            }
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
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => {
                assert_eq!(v, 0)
            }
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
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => {
                assert_eq!(v, 0)
            }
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
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => {
                assert_eq!(v, 0)
            }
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
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => {
                assert_eq!(v, 42)
            }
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
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => {
                assert_eq!(v, 0)
            }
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
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Bool(v)))) => {
                assert!(!v)
            }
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
            Instruction::Assign(_, Rvalue::Use(_, Operand::Constant(_, Constant::Int(v)))) => {
                assert_eq!(v, -42)
            }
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
            BasicBlock {
                id: 3,
                instructions: vec![],
                terminator: Terminator::Return { value: None },
            },
            BasicBlock {
                id: 4,
                instructions: vec![],
                terminator: Terminator::Return { value: None },
            },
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
            BasicBlock {
                id: 3,
                instructions: vec![],
                terminator: Terminator::Return { value: None },
            },
        ];
        let c = constant_folding(&mut blocks);
        assert!(c > 0);
        match &blocks[0].terminator {
            Terminator::Goto(target) => assert_eq!(*target, 2, "true should go to first target"),
            _other => panic!("expected Goto after folding bool SwitchInt"),
        }
    }

    #[test]
    fn c31_iterative_nested_folding() {
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![
                Instruction::Assign(
                    Place::local_only(1),
                    Rvalue::BinaryOp(TypeId(0), BinaryOp::Add, mk_const_i(2), mk_const_i(3)),
                ),
                Instruction::Assign(
                    Place::local_only(0),
                    Rvalue::BinaryOp(
                        TypeId(0),
                        BinaryOp::Add,
                        Operand::Copy(TypeId(0), Place::local_only(1)),
                        mk_const_i(4),
                    ),
                ),
            ],
            terminator: Terminator::Return { value: None },
        }];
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), mk_const_i(42)),
            )],
            terminator: Terminator::Return { value: None },
        }];
        let changes = dead_code_elimination(&mut blocks);
        assert!(changes >= 1, "dead pure assignment should be eliminated");
        assert!(blocks[0].instructions.is_empty());
    }

    #[test]
    fn c32_used_assignment_preserved() {
        // x = 42; return x → should NOT remove x = 42
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), mk_const_i(42)),
            )],
            terminator: Terminator::Return {
                value: Some(Operand::Copy(TypeId(0), Place::local_only(0))),
            },
        }];
        let changes = dead_code_elimination(&mut blocks);
        assert_eq!(changes, 0);
        assert_eq!(blocks[0].instructions.len(), 1);
    }

    #[test]
    fn c32_borrow_not_eliminated() {
        // _tmp = &x (borrow = side effect, even if _tmp is unused) → keep
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::Borrow(TypeId(0), BorrowKind::Shared, Place::local_only(1)),
            )],
            terminator: Terminator::Return { value: None },
        }];
        let changes = dead_code_elimination(&mut blocks);
        assert_eq!(changes, 0, "borrow must NOT be eliminated");
        assert_eq!(blocks[0].instructions.len(), 1);
    }

    #[test]
    fn c32_dereference_not_eliminated() {
        // _tmp = *x (reads memory = side effect) → keep
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::Dereference(TypeId(0), Place::local_only(1)),
            )],
            terminator: Terminator::Return { value: None },
        }];
        let changes = dead_code_elimination(&mut blocks);
        assert_eq!(changes, 0, "dereference must NOT be eliminated");
    }

    #[test]
    fn c32_virtual_call_not_eliminated() {
        // _tmp = VirtualCall (Write side effect) → keep even if unused
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::VirtualCall {
                    result_ty: TypeId(0),
                    receiver: Place::local_only(1),
                    vtable: Place::local_only(2),
                    method_index: 0,
                    method_name: "test".into(),
                    args: vec![],
                },
            )],
            terminator: Terminator::Return { value: None },
        }];
        let changes = dead_code_elimination(&mut blocks);
        assert_eq!(changes, 0, "VirtualCall must NOT be eliminated");
    }

    #[test]
    fn c32_chain_of_pure_ops_eliminated() {
        // x = 1; y = x + 2; z = y * 3; (nothing reads z or y) → all removed
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![
                Instruction::Assign(Place::local_only(0), Rvalue::Use(TypeId(0), mk_const_i(1))),
                Instruction::Assign(
                    Place::local_only(1),
                    Rvalue::BinaryOp(
                        TypeId(0),
                        BinaryOp::Add,
                        Operand::Copy(TypeId(0), Place::local_only(0)),
                        mk_const_i(2),
                    ),
                ),
                Instruction::Assign(
                    Place::local_only(2),
                    Rvalue::BinaryOp(
                        TypeId(0),
                        BinaryOp::Mul,
                        Operand::Copy(TypeId(0), Place::local_only(1)),
                        mk_const_i(3),
                    ),
                ),
            ],
            terminator: Terminator::Return { value: None },
        }];
        let changes = dead_code_elimination(&mut blocks);
        assert!(
            changes >= 2,
            "chain of dead pure ops should be eliminated (got {} changes)",
            changes
        );
    }

    #[test]
    fn c32_cross_block_live_assignment_preserved() {
        // Block 0: x = 42; goto 1
        // Block 1: return x
        // x = 42 is live (read in block 1) → keep
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![Instruction::Assign(
                    Place::local_only(0),
                    Rvalue::Use(TypeId(0), mk_const_i(42)),
                )],
                terminator: Terminator::Goto(1),
            },
            BasicBlock {
                id: 1,
                instructions: vec![],
                terminator: Terminator::Return {
                    value: Some(Operand::Copy(TypeId(0), Place::local_only(0))),
                },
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
                instructions: vec![Instruction::Assign(
                    Place::local_only(0),
                    Rvalue::Use(TypeId(0), mk_const_i(42)),
                )],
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Drop(
                Place::local_only(0),
                crate::mir::DROP_ID_UNASSIGNED,
            )],
            terminator: Terminator::Return { value: None },
        }];
        let changes = dead_code_elimination(&mut blocks);
        assert_eq!(changes, 0);
    }

    #[test]
    fn c32_drop_always_kept() {
        // Drop _1 — Drop is always a use of the local (calls destructor).
        // Even if _1 is "unused" elsewhere, Drop itself reads it.
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Drop(
                Place::local_only(1),
                crate::mir::DROP_ID_UNASSIGNED,
            )],
            terminator: Terminator::Return { value: None },
        }];
        let changes = dead_code_elimination(&mut blocks);
        assert_eq!(changes, 0, "Drop is always a use — never dead");
        assert_eq!(blocks[0].instructions.len(), 1);
    }

    #[test]
    fn c32_mixed_live_and_dead() {
        // x = &y (borrow, side effect → keep)
        // z = 42 (pure, z unused → remove)
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![
                Instruction::Assign(
                    Place::local_only(0),
                    Rvalue::Borrow(TypeId(0), BorrowKind::Shared, Place::local_only(1)),
                ),
                Instruction::Assign(Place::local_only(2), Rvalue::Use(TypeId(0), mk_const_i(42))),
            ],
            terminator: Terminator::Return { value: None },
        }];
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(0))),
            )],
            terminator: Terminator::Return { value: None },
        }];
        let c = simplification(&mut blocks);
        assert!(c >= 1, "self-assignment should be eliminated");
        assert!(blocks[0].instructions.is_empty());
    }

    #[test]
    fn c33_and_true_simplifies() {
        // x && true → x
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(
                    TypeId(0),
                    BinaryOp::And,
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                    mk_const_b(true),
                ),
            )],
            terminator: Terminator::Return { value: None },
        }];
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(
                    TypeId(0),
                    BinaryOp::And,
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                    mk_const_b(false),
                ),
            )],
            terminator: Terminator::Return { value: None },
        }];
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(
                    TypeId(0),
                    BinaryOp::Or,
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                    mk_const_b(false),
                ),
            )],
            terminator: Terminator::Return { value: None },
        }];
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(
                    TypeId(0),
                    BinaryOp::Or,
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                    mk_const_b(true),
                ),
            )],
            terminator: Terminator::Return { value: None },
        }];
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(
                    TypeId(0),
                    BinaryOp::Mul,
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                    mk_const_i(1),
                ),
            )],
            terminator: Terminator::Return { value: None },
        }];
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(
                    TypeId(0),
                    BinaryOp::Mul,
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                    mk_const_i(0),
                ),
            )],
            terminator: Terminator::Return { value: None },
        }];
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(
                    TypeId(0),
                    BinaryOp::Xor,
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                    mk_const_i(0),
                ),
            )],
            terminator: Terminator::Return { value: None },
        }];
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(
                    TypeId(0),
                    BinaryOp::Xor,
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                ),
            )],
            terminator: Terminator::Return { value: None },
        }];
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(
                    TypeId(0),
                    BinaryOp::Eq,
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                ),
            )],
            terminator: Terminator::Return { value: None },
        }];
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(
                    TypeId(0),
                    BinaryOp::Ne,
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                ),
            )],
            terminator: Terminator::Return { value: None },
        }];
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![
                Instruction::Assign(Place::local_only(1), Rvalue::Use(TypeId(0), mk_const_i(42))),
                Instruction::Assign(
                    Place::local_only(0),
                    Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(1))),
                ),
            ],
            terminator: Terminator::Return { value: None },
        }];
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(
                    TypeId(0),
                    BinaryOp::Add,
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                    Operand::Copy(TypeId(0), Place::local_only(2)),
                ),
            )],
            terminator: Terminator::Return { value: None },
        }];
        let c = simplification(&mut blocks);
        assert_eq!(c, 0);
    }

    #[test]
    fn c33_add_zero_simplifies() {
        // x + 0 → x
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(
                    TypeId(0),
                    BinaryOp::Add,
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                    mk_const_i(0),
                ),
            )],
            terminator: Terminator::Return { value: None },
        }];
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(
                    TypeId(0),
                    BinaryOp::Add,
                    mk_const_i(0),
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                ),
            )],
            terminator: Terminator::Return { value: None },
        }];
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(
                    TypeId(0),
                    BinaryOp::Sub,
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                    mk_const_i(0),
                ),
            )],
            terminator: Terminator::Return { value: None },
        }];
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(
                    TypeId(0),
                    BinaryOp::Sub,
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                ),
            )],
            terminator: Terminator::Return { value: None },
        }];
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(
                    TypeId(0),
                    BinaryOp::Div,
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                    mk_const_i(1),
                ),
            )],
            terminator: Terminator::Return { value: None },
        }];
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(
                    TypeId(0),
                    BinaryOp::And,
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                ),
            )],
            terminator: Terminator::Return { value: None },
        }];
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(
                    TypeId(0),
                    BinaryOp::Or,
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                ),
            )],
            terminator: Terminator::Return { value: None },
        }];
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(
                    TypeId(0),
                    BinaryOp::Shl,
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                    mk_const_i(0),
                ),
            )],
            terminator: Terminator::Return { value: None },
        }];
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(
                    TypeId(0),
                    BinaryOp::Shr,
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                    mk_const_i(0),
                ),
            )],
            terminator: Terminator::Return { value: None },
        }];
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(
                    TypeId(0),
                    BinaryOp::Add,
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                    mk_const_f(0.0),
                ),
            )],
            terminator: Terminator::Return { value: None },
        }];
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(
                    TypeId(0),
                    BinaryOp::Sub,
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                    mk_const_f(0.0),
                ),
            )],
            terminator: Terminator::Return { value: None },
        }];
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(
                    TypeId(0),
                    BinaryOp::Mul,
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                    mk_const_f(1.0),
                ),
            )],
            terminator: Terminator::Return { value: None },
        }];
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(
                    TypeId(0),
                    BinaryOp::Mul,
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                    mk_const_f(0.0),
                ),
            )],
            terminator: Terminator::Return { value: None },
        }];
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
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(
                    TypeId(0),
                    BinaryOp::Div,
                    Operand::Copy(TypeId(0), Place::local_only(1)),
                    mk_const_f(1.0),
                ),
            )],
            terminator: Terminator::Return { value: None },
        }];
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

    fn mk_mir_func(
        name: &str,
        param_count: usize,
        blocks: Vec<BasicBlock>,
    ) -> crate::mir::MirFunction {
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
        let callee = mk_mir_func(
            "add",
            2,
            vec![BasicBlock {
                id: 0,
                instructions: vec![Instruction::Assign(
                    Place::local_only(2),
                    Rvalue::BinaryOp(
                        TypeId(0),
                        BinaryOp::Add,
                        Operand::Copy(TypeId(0), Place::local_only(0)),
                        Operand::Copy(TypeId(0), Place::local_only(1)),
                    ),
                )],
                terminator: Terminator::Return {
                    value: Some(Operand::Copy(TypeId(0), Place::local_only(2))),
                },
            }],
        );

        // caller: calls add(10, 20), uses result
        let caller = mk_mir_func(
            "main",
            0,
            vec![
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
            ],
        );

        let mut functions = vec![caller, callee];
        let inlines = inline_small_functions(&mut functions);
        assert_eq!(inlines, 1, "should inline 1 call");

        // The caller should no longer have a Call terminator
        let caller = &functions[0];
        let has_call = caller
            .blocks
            .iter()
            .any(|b| matches!(&b.terminator, Terminator::Call { .. }));
        assert!(
            !has_call,
            "caller should have no more Call terminators after inlining"
        );

        // Should have more blocks now (original 2 + inlined body blocks)
        assert!(
            caller.blocks.len() > 2,
            "caller should have more blocks after inlining (got {})",
            caller.blocks.len()
        );
    }

    #[test]
    fn c34_no_inline_too_large() {
        // Callee with too many instructions — should NOT be inlined
        let mut big_instrs = Vec::new();
        for i in 0..25 {
            big_instrs.push(Instruction::Assign(
                Place::local_only(i),
                Rvalue::Use(
                    TypeId(0),
                    Operand::Constant(TypeId(0), Constant::Int(i as i64)),
                ),
            ));
        }
        let callee = mk_mir_func(
            "big",
            2,
            vec![BasicBlock {
                id: 0,
                instructions: big_instrs,
                terminator: Terminator::Return { value: None },
            }],
        );

        let caller = mk_mir_func(
            "main",
            0,
            vec![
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
            ],
        );

        let mut functions = vec![caller, callee];
        let inlines = inline_small_functions(&mut functions);
        assert_eq!(inlines, 0, "should NOT inline large function");
    }

    #[test]
    fn c34_no_inline_with_calls() {
        // Callee that itself has a Call — should NOT be inlined
        let callee = mk_mir_func(
            "with_call",
            0,
            vec![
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
            ],
        );

        let caller = mk_mir_func(
            "main",
            0,
            vec![
                BasicBlock {
                    id: 0,
                    instructions: vec![],
                    terminator: Terminator::Call {
                        func: Operand::Constant(
                            TypeId(0),
                            Constant::String("with_call".to_string()),
                        ),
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
            ],
        );

        let mut functions = vec![caller, callee];
        let inlines = inline_small_functions(&mut functions);
        assert_eq!(inlines, 0, "should NOT inline function containing calls");
    }

    #[test]
    fn c34_no_inline_unknown_function() {
        // Callee name not in registry
        let caller = mk_mir_func(
            "main",
            0,
            vec![
                BasicBlock {
                    id: 0,
                    instructions: vec![],
                    terminator: Terminator::Call {
                        func: Operand::Constant(
                            TypeId(0),
                            Constant::String("unknown_fn".to_string()),
                        ),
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
            ],
        );

        let mut functions = vec![caller];
        let inlines = inline_small_functions(&mut functions);
        assert_eq!(inlines, 0, "should not inline unknown function");
    }

    #[test]
    fn c34_inline_preserves_caller_structure() {
        // Caller has block 0 (call) → block 1 (use result) → block 2 (return)
        let callee = mk_mir_func(
            "helper",
            1,
            vec![BasicBlock {
                id: 0,
                instructions: vec![Instruction::Assign(
                    Place::local_only(1),
                    Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(0))),
                )],
                terminator: Terminator::Return {
                    value: Some(Operand::Copy(TypeId(0), Place::local_only(1))),
                },
            }],
        );

        let caller = mk_mir_func(
            "main",
            0,
            vec![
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
                    instructions: vec![Instruction::Assign(
                        Place::local_only(1),
                        Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(0))),
                    )],
                    terminator: Terminator::Return { value: None },
                },
            ],
        );

        let mut functions = vec![caller, callee];
        let inlines = inline_small_functions(&mut functions);
        assert!(inlines >= 1);

        // The original caller block 0 should now be a Goto (not a Call)
        let caller = &functions[0];
        let block0 = &caller.blocks.iter().find(|b| b.id == 0).unwrap();
        assert!(
            matches!(&block0.terminator, Terminator::Goto(_)),
            "block 0 should be a Goto after inlining, got {:?}",
            block0.terminator
        );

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
                        Rvalue::BinaryOp(
                            TypeId(0),
                            BinaryOp::Add,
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
        assert!(
            c >= 1,
            "should move at least 1 invariant instruction (got {})",
            c
        );
        // Should have 5 blocks now: 0 + preheader + 1 + 2 + 3
        assert!(
            blocks.len() >= 5,
            "should have at least 5 blocks after LICM (got {})",
            blocks.len()
        );
        // The preheader should jump to block 1's original id
        let preheader = &blocks[1]; // After entry block 0
        assert!(
            matches!(&preheader.terminator, Terminator::Goto(1)),
            "preheader should jump to header (block 1)"
        );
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
                        Rvalue::BinaryOp(
                            TypeId(0),
                            BinaryOp::Add,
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
        let blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::BinaryOp(TypeId(0), BinaryOp::Add, mk_const_i(2), mk_const_i(3)),
            )],
            terminator: Terminator::Return { value: None },
        }];
        let results = certify_optimizer(&blocks);
        assert!(
            results.iter().all(|c| c.passed),
            "pure code should certify: {:?}",
            results
        );
    }

    #[test]
    fn c36_borrow_preserved() {
        let blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::Borrow(TypeId(0), BorrowKind::Shared, Place::local_only(1)),
            )],
            terminator: Terminator::Return { value: None },
        }];
        let results = certify_optimizer(&blocks);
        let borrow_check = results
            .iter()
            .find(|c| c.name == "borrows_preserved")
            .unwrap();
        assert!(
            borrow_check.passed,
            "borrows must be preserved: {}",
            borrow_check.detail
        );
    }

    #[test]
    fn c36_dce_preserves_side_effects() {
        let blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![
                // Pure dead assignment (will be DCE'd — that's OK)
                Instruction::Assign(Place::local_only(0), Rvalue::Use(TypeId(0), mk_const_i(42))),
                // Side-effecting borrow (must be preserved)
                Instruction::Assign(
                    Place::local_only(1),
                    Rvalue::Borrow(TypeId(0), BorrowKind::Shared, Place::local_only(2)),
                ),
            ],
            terminator: Terminator::Return { value: None },
        }];
        let results = certify_optimizer(&blocks);
        let effects = results
            .iter()
            .find(|c| c.name == "side_effects_preserved")
            .unwrap();
        assert!(
            effects.passed,
            "side effects must be preserved: {}",
            effects.detail
        );
    }

    #[test]
    fn c36_batch_certification() {
        let blocks1 = vec![BasicBlock {
            id: 0,
            instructions: vec![],
            terminator: Terminator::Return { value: None },
        }];
        let blocks2 = vec![BasicBlock {
            id: 0,
            instructions: vec![Instruction::Assign(
                Place::local_only(0),
                Rvalue::Borrow(TypeId(0), BorrowKind::Shared, Place::local_only(1)),
            )],
            terminator: Terminator::Return { value: None },
        }];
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
                crate::mir::TypeId(0),
                crate::mir::BinaryOp::Add,
                crate::mir::Operand::Constant(crate::mir::TypeId(0), crate::mir::Constant::Int(1)),
                crate::mir::Operand::Constant(crate::mir::TypeId(0), crate::mir::Constant::Int(2)),
            )),
            SideEffect::Pure
        );
    }
}

#[cfg(test)]
mod wph_optimizer_soundness_tests {
    use super::*;
    use crate::mir::{BorrowKind, Place, TypeId};

    fn mk_const(v: i64) -> Operand {
        Operand::Constant(TypeId(0), Constant::Int(v))
    }

    /// WP-H+: the loop body must be the natural loop of the back edge, not the
    /// contiguous *index* range. A block that merely sits between the header and
    /// the latch but is not actually in the loop must never have its instructions
    /// hoisted — the preheader does not dominate its other entry paths, so the
    /// definition would be lost on those paths (a miscompile).
    #[test]
    fn wph_does_not_hoist_from_non_loop_block_between_header_and_latch() {
        let mut blocks = vec![
            // 0: entry -> either the loop header (1) or the bypass block (3)
            BasicBlock {
                id: 0,
                instructions: vec![Instruction::Assign(
                    Place::local_only(0),
                    Rvalue::Use(TypeId(0), mk_const(1)),
                )],
                terminator: Terminator::SwitchInt {
                    discr: Operand::Copy(TypeId(0), Place::local_only(0)),
                    targets: vec![(1, 1)],
                    otherwise: 3,
                },
            },
            // 1: header
            BasicBlock {
                id: 1,
                instructions: vec![],
                terminator: Terminator::Goto(2),
            },
            // 2: loop body (jumps over 3 to the latch 4)
            BasicBlock {
                id: 2,
                instructions: vec![],
                terminator: Terminator::Goto(4),
            },
            // 3: NOT in the loop, but positioned between header and latch. Its
            //    assignment uses only local 0 (defined outside) — the old
            //    index-range heuristic wrongly treated it as loop-invariant.
            BasicBlock {
                id: 3,
                instructions: vec![Instruction::Assign(
                    Place::local_only(9),
                    Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(0))),
                )],
                terminator: Terminator::Goto(5),
            },
            // 4: latch -> back edge to header
            BasicBlock {
                id: 4,
                instructions: vec![],
                terminator: Terminator::Goto(1),
            },
            // 5: consumes the bypass definition
            BasicBlock {
                id: 5,
                instructions: vec![Instruction::Assign(
                    Place::local_only(10),
                    Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(9))),
                )],
                terminator: Terminator::Return { value: None },
            },
        ];

        let (changes, _shifts) = loop_optimization_reporting_indexed(&mut blocks);
        assert_eq!(
            changes, 0,
            "nothing in the actual loop is invariant; the non-loop block must not be hoisted"
        );
        assert_eq!(blocks.len(), 6, "no preheader may be inserted");
        let b3 = blocks.iter().find(|b| b.id == 3).expect("block 3 survives");
        assert_eq!(
            b3.instructions.len(),
            1,
            "block 3 (not in the loop) must keep its instruction"
        );
    }

    /// P2 (SH-AUDIT-DROP-IDEMPOTENCY-P2-DETERMINATION-01): an ordinary forward
    /// edge to a *lower-numbered* block is not a back edge. `CASE_BRANCH`'s raw
    /// MIR has a then-path cleanup block (id 4) that `Goto`s a shared return
    /// block (id 3); the old `target <= block.id` test misread `(4 -> 3)` as a
    /// cycle, swept blocks {0, 1} into a bogus natural loop, and hoisted the
    /// then-path initialisation onto the else path -- a miscompile the gate then
    /// caught as DBLFREE-R3. The header (3) does not dominate the latch (4), so
    /// the edge must be rejected and nothing may be hoisted.
    #[test]
    fn p2_forward_edge_to_lower_id_is_not_a_back_edge() {
        let mut blocks = vec![
            // 0: entry, branch on a local.
            BasicBlock {
                id: 0,
                instructions: vec![],
                terminator: Terminator::SwitchInt {
                    discr: Operand::Copy(TypeId(0), Place::local_only(0)),
                    targets: vec![(1, 1)],
                    otherwise: 2,
                },
            },
            // 1: then-path. Holds a loop-invariant initialisation of local 1.
            BasicBlock {
                id: 1,
                instructions: vec![Instruction::Assign(
                    Place::local_only(1),
                    Rvalue::Use(TypeId(0), mk_const(7)),
                )],
                terminator: Terminator::Goto(4),
            },
            // 2: else-path.
            BasicBlock {
                id: 2,
                instructions: vec![],
                terminator: Terminator::Goto(3),
            },
            // 3: shared return/merge block.
            BasicBlock {
                id: 3,
                instructions: vec![],
                terminator: Terminator::Return { value: None },
            },
            // 4: cleanup block, forward edge to the lower-numbered block 3
            //    (3 <= 4, but block 3 does not dominate block 4).
            BasicBlock {
                id: 4,
                instructions: vec![],
                terminator: Terminator::Goto(3),
            },
        ];

        let (changes, _shifts) = loop_optimization_reporting_indexed(&mut blocks);
        assert_eq!(
            changes, 0,
            "a non-dominating lower-id forward edge must not form a loop"
        );
        assert_eq!(blocks.len(), 5, "no preheader may be inserted");
        let b1 = blocks.iter().find(|b| b.id == 1).expect("block 1 survives");
        assert_eq!(
            b1.instructions.len(),
            1,
            "the then-path initialisation must stay on the then path"
        );
    }

    /// WP-H+: hoisting an invariant that creates a `Borrow` would re-anchor its
    /// borrow record to a stale *block* (the index-shift map only fixes
    /// within-block statement shifts), so borrow-carrying instructions must not
    /// be hoisted.
    #[test]
    fn wph_does_not_hoist_borrow_instructions() {
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![],
                terminator: Terminator::Goto(1),
            },
            BasicBlock {
                id: 1,
                instructions: vec![],
                terminator: Terminator::Goto(2),
            },
            BasicBlock {
                id: 2,
                instructions: vec![Instruction::Assign(
                    Place::local_only(9),
                    Rvalue::Borrow(TypeId(0), BorrowKind::Shared, Place::local_only(5)),
                )],
                terminator: Terminator::Goto(1), // back edge 2 -> 1
            },
        ];
        let (changes, _) = loop_optimization_reporting_indexed(&mut blocks);
        assert_eq!(
            changes, 0,
            "a borrow-carrying invariant must not be hoisted"
        );
        assert_eq!(blocks.len(), 3, "no preheader may be inserted");
    }

    /// WP-H+: hoisting an invariant `VirtualCall` would change the number of
    /// observable side effects executed, so it must not be hoisted.
    #[test]
    fn wph_does_not_hoist_virtual_calls() {
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![],
                terminator: Terminator::Goto(1),
            },
            BasicBlock {
                id: 1,
                instructions: vec![],
                terminator: Terminator::Goto(2),
            },
            BasicBlock {
                id: 2,
                instructions: vec![Instruction::Assign(
                    Place::local_only(9),
                    Rvalue::VirtualCall {
                        result_ty: TypeId(0),
                        receiver: Place::local_only(5),
                        vtable: Place::local_only(6),
                        method_index: 0,
                        method_name: "m".to_string(),
                        args: vec![],
                    },
                )],
                terminator: Terminator::Goto(1), // back edge 2 -> 1
            },
        ];
        let (changes, _) = loop_optimization_reporting_indexed(&mut blocks);
        assert_eq!(changes, 0, "a virtual call must not be hoisted");
        assert_eq!(blocks.len(), 3, "no preheader may be inserted");
    }

    /// WP-H+: two independent loops must both be optimised with no stale-index
    /// corruption of the second back edge (the earlier bookkeeping cached block
    /// indices once and went stale after the first preheader insertion).
    #[test]
    fn wph_multiple_back_edges_are_handled_without_index_corruption() {
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![],
                terminator: Terminator::Goto(1),
            },
            // loop A: header 1, latch 2
            BasicBlock {
                id: 1,
                instructions: vec![],
                terminator: Terminator::Goto(2),
            },
            BasicBlock {
                id: 2,
                instructions: vec![Instruction::Assign(
                    Place::local_only(9),
                    Rvalue::Use(TypeId(0), mk_const(1)),
                )],
                terminator: Terminator::SwitchInt {
                    discr: Operand::Copy(TypeId(0), Place::local_only(9)),
                    targets: vec![(1, 1)],
                    otherwise: 3,
                },
            },
            // loop B: header 3, latch 4
            BasicBlock {
                id: 3,
                instructions: vec![],
                terminator: Terminator::Goto(4),
            },
            BasicBlock {
                id: 4,
                instructions: vec![Instruction::Assign(
                    Place::local_only(10),
                    Rvalue::Use(TypeId(0), mk_const(2)),
                )],
                terminator: Terminator::Goto(3),
            },
            BasicBlock {
                id: 5,
                instructions: vec![],
                terminator: Terminator::Return { value: None },
            },
        ];

        let (changes, _) = loop_optimization_reporting_indexed(&mut blocks);
        assert_eq!(changes, 2, "each loop has exactly one hoistable invariant");
        assert_eq!(blocks.len(), 8, "two preheaders are inserted");
        for id in [2usize, 4usize] {
            let b = blocks
                .iter()
                .find(|b| b.id == id)
                .expect("body block survives");
            assert!(
                b.instructions.is_empty(),
                "block {} should have lost its hoisted invariant",
                id
            );
        }
    }

    /// WP-H+ (C1-6 / I2): `copy_propagation` must never retarget the source of
    /// an `Operand::Move`. Doing so would change which local is moved-out (drop
    /// elision) and desync the committed `MirMoveRecord`, whose `place` still
    /// names the original moved local. `Copy` sources are still propagated.
    #[test]
    fn wph_copy_propagation_never_retargets_move_sources() {
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![
                // _1 = Copy(_0)  -> establishes alias 1 -> 0
                Instruction::Assign(
                    Place::local_only(1),
                    Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(0))),
                ),
                // _2 = Copy(_1)  -> a Copy source must still be propagated
                Instruction::Assign(
                    Place::local_only(2),
                    Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(1))),
                ),
                // _3 = Move(_1)  -> a Move source must NOT be retargeted
                Instruction::Assign(
                    Place::local_only(3),
                    Rvalue::Use(TypeId(0), Operand::Move(TypeId(0), Place::local_only(1))),
                ),
            ],
            terminator: Terminator::Return { value: None },
        }];

        let changes = copy_propagation(&mut blocks);
        let b = &blocks[0];
        match &b.instructions[1] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Copy(_, p))) => {
                assert_eq!(p.local(), 0, "a Copy source must still be propagated");
            }
            other => panic!("unexpected instruction: {:?}", other),
        }
        match &b.instructions[2] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Move(_, p))) => {
                assert_eq!(p.local(), 1, "a Move source must never be retargeted");
            }
            other => panic!("unexpected instruction: {:?}", other),
        }
        assert!(
            changes >= 1,
            "the Copy propagation should still register a change"
        );
    }

    /// WP-H+ (C1-6 / I2 extended): `copy_propagation` must never retarget the
    /// `Place` of an `Rvalue::Borrow`. That place is named by the committed
    /// `BorrowData { place, .. }` record and this pass has no access to
    /// `mir.borrows`, so retargeting would desync the record from the
    /// instruction.
    #[test]
    fn wph_copy_propagation_never_retargets_borrow_places() {
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![
                // _1 = Copy(_0)  -> establishes alias 1 -> 0
                Instruction::Assign(
                    Place::local_only(1),
                    Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(0))),
                ),
                // _2 = Borrow(&_1)  -> the borrowed place must NOT be retargeted
                Instruction::Assign(
                    Place::local_only(2),
                    Rvalue::Borrow(TypeId(0), BorrowKind::Shared, Place::local_only(1)),
                ),
            ],
            terminator: Terminator::Return { value: None },
        }];

        let _ = copy_propagation(&mut blocks);
        match &blocks[0].instructions[1] {
            Instruction::Assign(_, Rvalue::Borrow(_, _, p)) => {
                assert_eq!(p.local(), 1, "a Borrow place must never be retargeted");
            }
            other => panic!("unexpected instruction: {:?}", other),
        }
    }

    /// Continuation 13: a field-projected write (`_0.0 = Copy(_1)`) does not
    /// replace the whole value of `_0`, so it must not establish a whole-local
    /// alias `0 -> 1` and must invalidate aliases of the written root. Before
    /// this fix `_2 = _0.0` was rewritten to read through the stored pointer
    /// (`_1`) — a real miscompile that made a struct field read the wrong base.
    #[test]
    fn copy_propagation_field_store_establishes_no_whole_local_alias() {
        let field_place = Place::Local {
            local: 0,
            projection: vec![crate::mir::Projection::Field(0)],
        };
        let mut blocks = vec![BasicBlock {
            id: 0,
            instructions: vec![
                // _2 = Copy(_0) — whole-struct alias of the value being written
                Instruction::Assign(
                    Place::local_only(2),
                    Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(0))),
                ),
                // _0.0 = Copy(_1) — partial write, not a replacement of _0
                Instruction::Assign(
                    field_place,
                    Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(1))),
                ),
                // _3 = _0.0 — the base must stay _0
                Instruction::Assign(
                    Place::local_only(3),
                    Rvalue::FieldAccess {
                        result_ty: TypeId(0),
                        object: Operand::Copy(TypeId(0), Place::local_only(0)),
                        field: "ع".to_string(),
                        struct_type: "صندوق".to_string(),
                    },
                ),
                // _4 = Copy(_2) — the pre-write whole-value alias is stale
                Instruction::Assign(
                    Place::local_only(4),
                    Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(2))),
                ),
            ],
            terminator: Terminator::Return { value: None },
        }];

        let _ = copy_propagation(&mut blocks);
        match &blocks[0].instructions[2] {
            Instruction::Assign(
                _,
                Rvalue::FieldAccess {
                    object: Operand::Copy(_, p),
                    ..
                },
            ) => assert_eq!(
                p.local(),
                0,
                "the struct base must not be rewritten to the stored pointer"
            ),
            other => panic!("unexpected instruction: {:?}", other),
        }
        match &blocks[0].instructions[3] {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Copy(_, p))) => assert_eq!(
                p.local(),
                2,
                "an alias of a partially written root must be invalidated"
            ),
            other => panic!("unexpected instruction: {:?}", other),
        }
    }
    /// WP-H++ probe (F-H++1, pre-existing): the preheader is inserted on the
    /// *entry* edge (`entry -> preheader -> header`), so a hoisted pure
    /// assignment executes even when the header immediately exits the loop (0
    /// body iterations). If the destination is read on that exit path, its value
    /// differs from the original program — a miscompile. Here the defining block
    /// (2) does not dominate the use (3), so this must NOT be hoisted.
    #[test]
    fn wphpp_dest_use_not_dominated_by_def_block_must_not_hoist() {
        let mut blocks = vec![
            // 0: entry: _1 = 5 ; -> header
            BasicBlock {
                id: 0,
                instructions: vec![Instruction::Assign(
                    Place::local_only(1),
                    Rvalue::Use(TypeId(0), mk_const(5)),
                )],
                terminator: Terminator::Goto(1),
            },
            // 1: header: enter the body (2) or exit (3). The 0-iteration path
            //    leaves the loop from HERE, i.e. *after* the preheader runs.
            BasicBlock {
                id: 1,
                instructions: vec![],
                terminator: Terminator::SwitchInt {
                    discr: Operand::Copy(TypeId(0), Place::local_only(2)),
                    targets: vec![(1, 2)],
                    otherwise: 3,
                },
            },
            // 2: body/latch: the loop-invariant candidate `_1 = 3`
            BasicBlock {
                id: 2,
                instructions: vec![Instruction::Assign(
                    Place::local_only(1),
                    Rvalue::Use(TypeId(0), mk_const(3)),
                )],
                terminator: Terminator::Goto(1), // back edge 2 -> 1
            },
            // 3: exit: reads `_1` on the 0-iteration path (must still see 5)
            BasicBlock {
                id: 3,
                instructions: vec![Instruction::Assign(
                    Place::local_only(3),
                    Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(1))),
                )],
                terminator: Terminator::Return { value: None },
            },
        ];

        let (changes, _shifts) = loop_optimization_reporting_indexed(&mut blocks);
        assert_eq!(
            changes, 0,
            "F-H++1: hoisting `_1 = 3` into an entry-edge preheader would overwrite \
             the value read on the 0-iteration exit path (block 2 does not dominate \
             block 3) — a miscompile"
        );
        assert_eq!(blocks.len(), 4, "no preheader may be inserted");
    }

    /// WP-H++ probe positive control (F-H++1): the same loop, but the sole use of
    /// `_1` is inside the defining block *after* the definition, so the defining
    /// block dominates the use. Hoisting is legal and must still happen — the
    /// newly added obligation must be precise, not a blanket ban.
    #[test]
    fn wphpp_dest_use_dominated_by_def_block_still_hoists() {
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
                    discr: Operand::Copy(TypeId(0), Place::local_only(2)),
                    targets: vec![(1, 2)],
                    otherwise: 3,
                },
            },
            BasicBlock {
                id: 2,
                instructions: vec![
                    // the candidate: `_1 = 3`
                    Instruction::Assign(Place::local_only(1), Rvalue::Use(TypeId(0), mk_const(3))),
                    // the use, AFTER the definition, in the same block
                    Instruction::Assign(
                        Place::local_only(4),
                        Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(1))),
                    ),
                ],
                terminator: Terminator::Goto(1), // back edge 2 -> 1
            },
            BasicBlock {
                id: 3,
                instructions: vec![],
                terminator: Terminator::Return { value: None },
            },
        ];

        let (changes, _shifts) = loop_optimization_reporting_indexed(&mut blocks);
        assert_eq!(
            changes, 1,
            "the invariant must still be hoisted (use is dominated by its def block)"
        );
        assert_eq!(blocks.len(), 5, "one preheader is inserted");
    }

    /// AO-OWNERSHIP-PROGRAM-01 (D1, INV-HOIST-DROP): a definition whose
    /// destructor runs *inside* the loop must stay inside the loop.
    ///
    /// Hoisting it executes the definition once while the destruction keeps
    /// running once per iteration, so from the second iteration the loop reads --
    /// and re-destroys -- a representation the first iteration already destroyed.
    /// The emitted MIR then carries `OGA-DBLFREE` R1/R3 counter-evidence and the
    /// gate rejects a legal program (and without the gate the same MIR would
    /// use-after-free). The control definition (local 7, never destroyed) must
    /// still be hoisted, which keeps this cell non-vacuous: before the guard,
    /// `changes == 2` and both definitions leave the body.
    #[test]
    fn d1_inv_hoist_drop_does_not_hoist_a_definition_destroyed_in_the_loop() {
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![],
                terminator: Terminator::Goto(1),
            },
            BasicBlock {
                id: 1,
                instructions: vec![],
                terminator: Terminator::Goto(2),
            },
            BasicBlock {
                id: 2,
                instructions: vec![
                    // the candidate whose destructor runs inside the loop
                    Instruction::Assign(Place::local_only(8), Rvalue::Use(TypeId(0), mk_const(5))),
                    Instruction::Drop(Place::local_only(8), crate::mir::DROP_ID_UNASSIGNED),
                    // the control invariant (never destroyed) -- still hoistable
                    Instruction::Assign(Place::local_only(7), Rvalue::Use(TypeId(0), mk_const(6))),
                ],
                terminator: Terminator::Goto(1), // back edge 2 -> 1
            },
        ];

        let (changes, _shifts) = loop_optimization_reporting_indexed(&mut blocks);
        assert_eq!(changes, 1, "only the control invariant is hoistable");
        assert_eq!(blocks.len(), 4, "one preheader is inserted for the control");

        for b in blocks.iter().filter(|b| b.id != 2) {
            assert!(
                !b.instructions.iter().any(|i| matches!(
                    i,
                    Instruction::Assign(p, _) if p.is_simple() && p.local() == 8
                )),
                "the definition of a local destroyed in the loop must not be hoisted (block {})",
                b.id
            );
        }
        let body = blocks
            .iter()
            .find(|b| b.id == 2)
            .expect("the body survives");
        assert!(
            body.instructions.iter().any(|i| matches!(
                i,
                Instruction::Assign(p, _) if p.is_simple() && p.local() == 8
            )),
            "the definition must stay inside the loop"
        );
        assert!(
            body.instructions
                .iter()
                .any(|i| matches!(i, Instruction::Drop(p, _) if p.is_simple() && p.local() == 8)),
            "the destructor must stay inside the loop"
        );
    }

    // =========================================================================
    // D4 (`AO-OWNERSHIP-DROP-SCHEDULE-D1` section 4.5): a projected store defines
    // ONE field, never the whole local. Recording it as the local's constant made
    // the following `whole = Copy(temp)` fold to that field's constant -- i.e.
    // `متغير م = [1, 2]` lowered to `م = 2` (a miscompile) and orphaned the
    // aggregate temporary, which the ownership gate then (correctly, for the MIR it
    // was given) reported as a missing destruction.
    // =========================================================================

    fn d4_fixture() -> Vec<BasicBlock> {
        let ty = TypeId(0);
        vec![BasicBlock {
            id: 0,
            instructions: vec![
                // temp.field[1] = 2   (in-place aggregate construction)
                Instruction::Assign(Place::local_only(1).field(1), Rvalue::Use(ty, mk_const(2))),
                // whole(2) = Copy(temp)  -- must NOT fold to the constant `2`
                Instruction::Assign(
                    Place::local_only(2),
                    Rvalue::Use(ty, Operand::Copy(ty, Place::local_only(1))),
                ),
            ],
            terminator: Terminator::Return { value: None },
        }]
    }

    fn d4_assert_copy_survives(blocks: &[BasicBlock], label: &str) {
        assert!(
            matches!(
                &blocks[0].instructions[1],
                Instruction::Assign(_, Rvalue::Use(_, Operand::Copy(..)))
            ),
            "{label}: the whole-local copy must survive a projected constant store, got {:?}",
            blocks[0].instructions[1]
        );
    }

    #[test]
    fn d4_constant_propagation_ignores_projected_stores() {
        let mut blocks = d4_fixture();
        let changes = constant_propagation(&mut blocks);
        assert_eq!(
            changes, 0,
            "no constant may be propagated from a projected store"
        );
        d4_assert_copy_survives(&blocks, "constant_propagation");
    }

    #[test]
    fn d4_simplification_ignores_projected_stores() {
        let mut blocks = d4_fixture();
        let (_changes, _shifts) = simplification_reporting_indexed(&mut blocks);
        d4_assert_copy_survives(&blocks, "simplification");
    }

    /// WP-H++ (R1): the preheader must be a *true* preheader. Only the header's
    /// out-of-loop predecessors are redirected into it; the latch's back edge
    /// keeps targeting the header. The previous behaviour redirected the back
    /// edge too, which put the preheader inside the loop cycle and re-executed
    /// the "hoisted" code once per iteration.
    #[test]
    fn wphpp_true_preheader_keeps_the_back_edge_on_the_header() {
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![],
                terminator: Terminator::Goto(1),
            },
            BasicBlock {
                id: 1,
                instructions: vec![],
                terminator: Terminator::Goto(2),
            },
            BasicBlock {
                id: 2,
                instructions: vec![Instruction::Assign(
                    Place::local_only(9),
                    Rvalue::Use(TypeId(0), mk_const(1)),
                )],
                terminator: Terminator::Goto(1), // back edge 2 -> 1
            },
        ];

        let (changes, _shifts) = loop_optimization_reporting_indexed(&mut blocks);
        assert_eq!(changes, 1, "the invariant is hoistable");
        assert_eq!(blocks.len(), 4, "one preheader is inserted");

        let pre = blocks
            .iter()
            .find(|b| !matches!(b.id, 0 | 1 | 2))
            .expect("the preheader exists");
        let succ_of = |id: crate::mir::BlockId| -> usize {
            blocks
                .iter()
                .find(|b| b.id == id)
                .and_then(|b| get_block_successors(b).into_iter().next())
                .unwrap_or(usize::MAX)
        };
        assert_eq!(
            succ_of(0),
            pre.id,
            "the out-of-loop entry edge is redirected into the preheader"
        );
        assert_eq!(
            succ_of(2),
            1,
            "R1: the latch MUST still target the header -- a preheader entered from \
             the latch sits inside the loop and re-executes the hoisted code every \
             iteration"
        );
        assert_eq!(succ_of(pre.id), 1, "the preheader jumps into the header");
        assert!(
            pre.instructions
                .iter()
                .any(|i| matches!(i, Instruction::Assign(p, _) if p.local() == 9)),
            "the hoisted invariant lands in the preheader"
        );
        assert!(
            blocks
                .iter()
                .find(|b| b.id == 2)
                .expect("the latch survives")
                .instructions
                .is_empty(),
            "the latch loses the hoisted instruction"
        );
    }

    /// WP-H++ (R2, ownership neutrality): a read of a local that is moved from
    /// elsewhere inside the loop must never be hoisted. `loop_defined` records
    /// only assignment *destinations*, so a moved-from local is invisible to the
    /// hoistability test; hoisting the read above the move would take it off the
    /// reachability path `scan_use_after_move_p` walks, hiding a real OGA-UAM
    /// finding (Reject -> Accept).
    #[test]
    fn wphpp_does_not_hoist_a_read_of_a_local_moved_from_inside_the_loop() {
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![],
                terminator: Terminator::Goto(1),
            },
            BasicBlock {
                id: 1,
                instructions: vec![],
                terminator: Terminator::Goto(2),
            },
            BasicBlock {
                id: 2,
                instructions: vec![
                    // `_3 = Move(_2)` -- an ownership transfer inside the loop
                    Instruction::Assign(
                        Place::local_only(3),
                        Rvalue::Use(TypeId(0), Operand::Move(TypeId(0), Place::local_only(2))),
                    ),
                    // `_5 = Copy(_2)` -- reads the local that was just moved from
                    Instruction::Assign(
                        Place::local_only(5),
                        Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(2))),
                    ),
                ],
                terminator: Terminator::Goto(1), // back edge 2 -> 1
            },
        ];

        let (changes, _shifts) = loop_optimization_reporting_indexed(&mut blocks);
        assert_eq!(
            changes, 0,
            "the read is `Pure` and loop-invariant, but `_2` is moved from inside \
             the loop: relocating the read above the move hides an OGA-UAM finding"
        );
        assert_eq!(blocks.len(), 3, "no preheader may be inserted");
    }

    /// WP-H++ (R2, ownership neutrality): a read of a local borrowed elsewhere
    /// inside the loop must never be hoisted either, for the same reason --
    /// relocating it changes which points are "while borrowed" (OGA-BORROW /
    /// OGA-NLL) and can silently drop the finding.
    #[test]
    fn wphpp_does_not_hoist_a_read_of_a_local_borrowed_inside_the_loop() {
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![],
                terminator: Terminator::Goto(1),
            },
            BasicBlock {
                id: 1,
                instructions: vec![],
                terminator: Terminator::Goto(2),
            },
            BasicBlock {
                id: 2,
                instructions: vec![
                    // `_4 = Borrow(shared) &_2` -- a borrow inside the loop
                    Instruction::Assign(
                        Place::local_only(4),
                        Rvalue::Borrow(TypeId(0), BorrowKind::Shared, Place::local_only(2)),
                    ),
                    // `_5 = Copy(_2)` -- reads the borrowed local
                    Instruction::Assign(
                        Place::local_only(5),
                        Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(2))),
                    ),
                ],
                terminator: Terminator::Goto(1), // back edge 2 -> 1
            },
        ];

        let (changes, _shifts) = loop_optimization_reporting_indexed(&mut blocks);
        assert_eq!(
            changes, 0,
            "the read is `Pure` and loop-invariant, but `_2` is borrowed inside the \
             loop: relocating the read changes the OGA-BORROW / OGA-NLL verdict"
        );
        assert_eq!(blocks.len(), 3, "no preheader may be inserted");
    }

    /// WP-H++ (R2): a read local that is assigned **in the header** must not be
    /// hoisted. `loop_defined` deliberately skips the header, so such a read still
    /// passes `is_loop_invariant` -- but the preheader runs before the header and
    /// would therefore read the *previous* iteration's value.
    #[test]
    fn wphpp_does_not_hoist_a_read_of_a_local_assigned_in_the_header() {
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![],
                terminator: Terminator::Goto(1),
            },
            BasicBlock {
                id: 1,
                instructions: vec![Instruction::Assign(
                    Place::local_only(2),
                    Rvalue::Use(TypeId(0), mk_const(5)),
                )],
                terminator: Terminator::Goto(2),
            },
            BasicBlock {
                id: 2,
                instructions: vec![Instruction::Assign(
                    Place::local_only(3),
                    Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(2))),
                )],
                terminator: Terminator::Goto(1), // back edge 2 -> 1
            },
        ];

        let (changes, _shifts) = loop_optimization_reporting_indexed(&mut blocks);
        assert_eq!(
            changes, 0,
            "`_2` is reassigned in the header on every iteration, so at the preheader \
             it still holds the previous iteration's value"
        );
        assert_eq!(blocks.len(), 3, "no preheader may be inserted");
    }

    /// WP-H++ (R2): a read local redefined on a path the loop can reach (here via
    /// an exit edge that re-enters) must not be hoisted -- the preheader would read
    /// the value from before that redefinition.
    #[test]
    fn wphpp_does_not_hoist_a_read_of_a_local_assigned_on_a_path_the_loop_can_reach() {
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
                    discr: Operand::Copy(TypeId(0), Place::local_only(5)),
                    targets: vec![(0, 2)],
                    otherwise: 4, // exit edge
                },
            },
            BasicBlock {
                id: 2,
                instructions: vec![Instruction::Assign(
                    Place::local_only(7),
                    Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(6))),
                )],
                terminator: Terminator::Goto(1), // back edge 2 -> 1
            },
            BasicBlock {
                id: 4,
                instructions: vec![Instruction::Assign(
                    Place::local_only(6),
                    Rvalue::Use(TypeId(0), mk_const(7)),
                )],
                terminator: Terminator::Goto(1), // re-enters the loop
            },
        ];

        let (changes, _shifts) = loop_optimization_reporting_indexed(&mut blocks);
        assert_eq!(
            changes, 0,
            "`_6` is redefined on a path reachable from the header, so the value the \
             preheader reads is not the value the original instruction would read"
        );
        assert_eq!(blocks.len(), 4, "no preheader may be inserted");
    }

    /// WP-H++ (R2) positive control: a read local assigned *before* the loop (so no
    /// path from the header can redefine it) stays hoistable. The obligation must
    /// not become a blanket ban.
    #[test]
    fn wphpp_hoists_a_read_of_a_local_assigned_before_the_loop() {
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![Instruction::Assign(
                    Place::local_only(2),
                    Rvalue::Use(TypeId(0), mk_const(5)),
                )],
                terminator: Terminator::Goto(1),
            },
            BasicBlock {
                id: 1,
                instructions: vec![],
                terminator: Terminator::Goto(2),
            },
            BasicBlock {
                id: 2,
                instructions: vec![Instruction::Assign(
                    Place::local_only(3),
                    Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(2))),
                )],
                terminator: Terminator::Goto(1), // back edge 2 -> 1
            },
        ];

        let (changes, _shifts) = loop_optimization_reporting_indexed(&mut blocks);
        assert_eq!(
            changes, 1,
            "`_2` is assigned in the dominating entry block and no path from the \
             header redefines it, so the read is value-preserving to hoist"
        );
        assert_eq!(blocks.len(), 4, "one preheader is inserted");
    }

    /// WP-H++ (R2) precision control: an assignment on a path the loop can
    /// **enter from** but can never **reach** (no exit edge returns to it) cannot
    /// change the value the preheader reads, so the read stays hoistable. The
    /// obligation is reachability from the header, not domination by the
    /// definition -- this cell pins that distinction.
    #[test]
    fn wphpp_hoists_a_read_of_a_local_assigned_on_a_bypass_path() {
        let mut blocks = vec![
            BasicBlock {
                id: 0,
                instructions: vec![],
                terminator: Terminator::SwitchInt {
                    discr: Operand::Copy(TypeId(0), Place::local_only(5)),
                    targets: vec![(0, 1)],
                    otherwise: 2, // bypass edge
                },
            },
            BasicBlock {
                id: 1,
                instructions: vec![],
                terminator: Terminator::Goto(3),
            },
            BasicBlock {
                id: 2,
                instructions: vec![Instruction::Assign(
                    Place::local_only(6),
                    Rvalue::Use(TypeId(0), mk_const(7)),
                )],
                terminator: Terminator::Goto(1), // enters the header; the loop never returns here
            },
            BasicBlock {
                id: 3,
                instructions: vec![Instruction::Assign(
                    Place::local_only(7),
                    Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(6))),
                )],
                terminator: Terminator::Goto(1), // back edge 3 -> 1
            },
        ];

        let (changes, _shifts) = loop_optimization_reporting_indexed(&mut blocks);
        assert_eq!(
            changes, 1,
            "`_6` is assigned only on a path the loop cannot reach, so the value \
             the preheader reads is the value the original instruction would read"
        );
        assert_eq!(blocks.len(), 5, "one preheader is inserted");
    }
}

#[cfg(test)]
mod wppmf_optimizer_property_tests {
    //! WP-PMF (optimizer side): property / fuzz layers for the record- and
    //! ownership-neutrality contract of the loop pass (`loop_optimization_*`).
    //! Deterministic and dependency-free; every case is exactly reproducible
    //! from its seed. The load-bearing property is P3: a *linear* transfer (a
    //! move source or a borrow) is never relocated into a newly inserted,
    //! once-executed preheader and is never erased or duplicated.
    use super::*;

    /// Deterministic SplitMix64 (integer-only).
    struct Rng(u64);
    impl Rng {
        fn new(s: u64) -> Self {
            Rng(s)
        }
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }
        fn below(&mut self, n: usize) -> usize {
            if n == 0 {
                0
            } else {
                (self.next() % n as u64) as usize
            }
        }
    }

    fn int_const(k: i64) -> Operand {
        Operand::Constant(TypeId(0), Constant::Int(k))
    }

    /// Instructions carrying a *linear* transfer: a move source or a borrow.
    fn is_linear_transfer(instr: &Instruction) -> bool {
        match instr {
            Instruction::Assign(_, Rvalue::Use(_, Operand::Move(..))) => true,
            Instruction::Assign(_, Rvalue::Borrow(..)) => true,
            _ => false,
        }
    }

    fn count_linear(blocks: &[BasicBlock]) -> usize {
        blocks
            .iter()
            .map(|b| {
                b.instructions
                    .iter()
                    .filter(|i| is_linear_transfer(i))
                    .count()
            })
            .sum()
    }

    /// A random instruction over locals 0..6, weighted toward the shapes the
    /// loop pass must be neutral about.
    fn gen_instr(rng: &mut Rng) -> Instruction {
        let l = rng.below(6);
        let m = rng.below(6);
        match rng.below(6) {
            0 => Instruction::Assign(
                Place::local_only(l),
                Rvalue::Use(TypeId(0), int_const(rng.below(9) as i64)),
            ),
            1 => Instruction::Assign(
                Place::local_only(l),
                Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(m))),
            ),
            2 => Instruction::Assign(
                Place::local_only(l),
                Rvalue::Use(TypeId(0), Operand::Move(TypeId(0), Place::local_only(m))),
            ),
            3 => Instruction::Assign(
                Place::local_only(l),
                Rvalue::Borrow(
                    TypeId(0),
                    crate::mir::BorrowKind::Shared,
                    Place::local_only(m),
                ),
            ),
            4 => Instruction::StorageLive(l),
            _ => Instruction::StorageDead(l),
        }
    }

    /// A canonical loop: 0 -> header(1) <-> latch(2), plus an exit(3). Block ids
    /// are canonical (`blocks[i].id == i`).
    fn gen_loop(rng: &mut Rng) -> Vec<BasicBlock> {
        let mk = |rng: &mut Rng| -> Vec<Instruction> {
            let n = rng.below(4);
            (0..n).map(|_| gen_instr(rng)).collect()
        };
        vec![
            BasicBlock {
                id: 0,
                instructions: mk(rng),
                terminator: Terminator::Goto(1),
            },
            BasicBlock {
                id: 1,
                instructions: mk(rng),
                terminator: Terminator::Goto(2),
            },
            BasicBlock {
                id: 2,
                instructions: mk(rng),
                terminator: Terminator::Goto(1), // back edge 2 -> 1
            },
            BasicBlock {
                id: 3,
                instructions: mk(rng),
                terminator: Terminator::Return { value: None },
            },
        ]
    }

    /// P1: the loop pass is deterministic over 400 random loops.
    #[test]
    fn wppmf_opt_p1_loop_pass_is_deterministic() {
        let mut rng = Rng::new(0x1111_2222_3333_4444);
        for i in 0..400usize {
            let base = gen_loop(&mut rng);
            let mut a = base.clone();
            let mut b = base.clone();
            let (ca, sa) = loop_optimization_reporting_indexed(&mut a);
            let (cb, sb) = loop_optimization_reporting_indexed(&mut b);
            assert_eq!(ca, cb, "case #{i}: change count differs");
            assert_eq!(
                format!("{sa:?}"),
                format!("{sb:?}"),
                "case #{i}: shift map differs"
            );
            assert_eq!(
                format!("{a:?}"),
                format!("{b:?}"),
                "case #{i}: output MIR differs"
            );
        }
    }

    /// P2 (insert-only): the loop pass never removes or renumbers an existing
    /// block; it only inserts preheaders, so every original id survives.
    #[test]
    fn wppmf_opt_p2_loop_pass_is_insert_only_on_blocks() {
        let mut rng = Rng::new(0x5555_6666_7777_8888);
        for i in 0..400usize {
            let base = gen_loop(&mut rng);
            let original: Vec<usize> = base.iter().map(|b| b.id).collect();
            let mut out = base.clone();
            let _ = loop_optimization_reporting_indexed(&mut out);
            let ids: Vec<usize> = out.iter().map(|b| b.id).collect();
            for id in &original {
                assert!(
                    ids.contains(id),
                    "case #{i}: original block {id} was removed"
                );
            }
            assert!(out.len() >= base.len(), "case #{i}: block count shrank");
        }
    }

    /// P3 (linear-transfer neutrality): the pass never relocates a move source
    /// or a borrow into an inserted (once-executed) block, and never changes the
    /// total number of linear transfers. This is the property form of the
    /// WP-H++ R2 ownership obligation ("never hoist an in-loop move/borrow").
    #[test]
    fn wppmf_opt_p3_loop_pass_never_relocates_a_linear_transfer() {
        let mut rng = Rng::new(0x9999_AAAA_BBBB_CCCC);
        for i in 0..400usize {
            let base = gen_loop(&mut rng);
            let original: std::collections::HashSet<usize> = base.iter().map(|b| b.id).collect();
            let before = count_linear(&base);
            let mut out = base.clone();
            let _ = loop_optimization_reporting_indexed(&mut out);

            assert_eq!(
                before,
                count_linear(&out),
                "case #{i}: a linear transfer was erased or duplicated"
            );

            for b in &out {
                if !original.contains(&b.id) {
                    let n = b
                        .instructions
                        .iter()
                        .filter(|i| is_linear_transfer(i))
                        .count();
                    assert_eq!(
                        n, 0,
                        "case #{i}: inserted block {} carries {n} linear transfer(s)",
                        b.id
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod deref_write_copy_invalidation_tests {
    use super::*;
    use crate::mir::Projection;

    #[test]
    fn dereference_projected_write_invalidates_owner_copy_aliases() {
        let mut block = BasicBlock::new(0);
        block.instructions.push(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(TypeId(0), Operand::Copy(TypeId(0), Place::local_only(1))),
        ));
        block.instructions.push(Instruction::Assign(
            Place::Local {
                local: 2,
                projection: vec![Projection::Deref, Projection::Field(0)],
            },
            Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(42))),
        ));
        block.instructions.push(Instruction::Assign(
            Place::local_only(3),
            Rvalue::FieldAccess {
                result_ty: TypeId(0),
                object: Operand::Copy(TypeId(0), Place::local_only(0)),
                field: "name".to_string(),
                struct_type: "Person".to_string(),
            },
        ));

        let mut blocks = vec![block];
        copy_propagation(&mut blocks);

        let Instruction::Assign(
            _,
            Rvalue::FieldAccess {
                object: Operand::Copy(_, place),
                ..
            },
        ) = &blocks[0].instructions[2]
        else {
            panic!("field read must remain a FieldAccess on its original owner");
        };
        assert_eq!(
            place.local(),
            0,
            "a write through a reference must not retarget the owner's later read to its stale construction temporary"
        );
    }
}
