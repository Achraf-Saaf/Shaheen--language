use crate::mir::*;
use std::collections::{HashMap, HashSet};

/// Run all 8 canonicalization passes on a MIR function.
/// Returns total number of changes made.
pub fn canonicalize(mir: &mut MirFunction) -> usize {
    let mut changes = 0usize;
    // Run each transform until fixpoint (no more changes)
    loop {
        let c = remove_empty_blocks(mir)
            + merge_linear_blocks(mir)
            + normalize_terminators(mir)
            + normalize_branches(mir)
            + normalize_constants(mir)
            + normalize_struct_construct(mir);
        if c == 0 {
            break;
        }
        changes += c;
    }
    changes
}

// ─────────────────────────────────────────────
// 1. Remove Empty Blocks
// ─────────────────────────────────────────────
/// Remove basic blocks that contain no instructions and are just a Goto fork.
/// Returns number of blocks removed.
fn remove_empty_blocks(mir: &mut MirFunction) -> usize {
    let mut _removed = 0usize;
    // Determine which blocks are truly empty (no instructions, Goto terminator)
    let empty_ids: Vec<BlockId> = mir
        .blocks
        .iter()
        .filter(|b| b.instructions.is_empty() && matches!(b.terminator, Terminator::Goto(_)))
        .map(|b| b.id)
        .collect();

    if empty_ids.is_empty() {
        return 0;
    }

    let mut direct_target: HashMap<BlockId, BlockId> = HashMap::new();
    let candidates: HashSet<BlockId> = empty_ids.iter().copied().collect();
    for &id in &empty_ids {
        if let Some(block) = mir.blocks.iter().find(|b| b.id == id) {
            if let Terminator::Goto(t) = &block.terminator {
                direct_target.insert(id, *t);
            }
        }
    }

    // Resolve every empty block through its chain of empty blocks to the first
    // non-empty target. A chain that revisits a block is a CYCLE of empty blocks
    // (an empty infinite loop such as `بينما صحيح {}`): those blocks are the loop
    // itself and must be kept, not spliced away. Without this guard the chain
    // resolution rotated inside the cycle forever (measured: 19.7M iterations
    // before the timeout on compiler/lexer.sha, function
    // w_x62ax62ex637x64a_x62ax639x644x64ax642_x643x62ax644x647).
    let mut target_map: HashMap<BlockId, BlockId> = HashMap::new();
    for &id in &empty_ids {
        let mut seen: HashSet<BlockId> = HashSet::new();
        seen.insert(id);
        let mut target = direct_target[&id];
        let mut cyclic = false;
        while candidates.contains(&target) {
            if !seen.insert(target) {
                cyclic = true;
                break;
            }
            match direct_target.get(&target) {
                Some(&next) => target = next,
                None => break,
            }
        }
        if !cyclic {
            target_map.insert(id, target);
        }
    }

    // Only blocks whose chain ends outside the empty set can be removed.
    let empty_ids: Vec<BlockId> = empty_ids
        .into_iter()
        .filter(|id| target_map.contains_key(id))
        .collect();
    if empty_ids.is_empty() {
        return 0;
    }

    // Redirect all terminators that point to empty blocks
    for block in &mut mir.blocks {
        if empty_ids.contains(&block.id) {
            continue;
        }
        retarget_terminator(&mut block.terminator, &empty_ids, &target_map);
    }

    // Remove the empty blocks (must rebuild the block list)
    let new_blocks: Vec<BasicBlock> = mir
        .blocks
        .drain(..)
        .filter(|b| !empty_ids.contains(&b.id))
        .collect();

    _removed = empty_ids.len();
    mir.blocks = new_blocks;

    // Renumber blocks to be sequential
    renumber_blocks(mir);

    _removed
}

// ─────────────────────────────────────────────
// 2. Merge Linear Blocks
// ─────────────────────────────────────────────
/// Merge block A into block B when A → Goto(B) and B has only A as predecessor.
/// Returns number of merges.
fn merge_linear_blocks(mir: &mut MirFunction) -> usize {
    // Build predecessor map
    let preds = compute_predecessors(mir);
    let mut merged = 0usize;

    // Find targets that have exactly one predecessor
    let merge_candidates: Vec<(BlockId, BlockId)> = preds
        .iter()
        .filter(|(_, sources)| sources.len() == 1)
        .map(|(b, sources)| (sources[0], *b))
        .filter(|(pred, _)| {
            // pred must end with Goto
            mir.blocks
                .iter()
                .any(|b| b.id == *pred && matches!(b.terminator, Terminator::Goto(_)))
        })
        .collect();

    if merge_candidates.is_empty() {
        return 0;
    }

    let mut removed_set = HashSet::new();
    for (pred_id, target_id) in &merge_candidates {
        if removed_set.contains(pred_id) || removed_set.contains(target_id) {
            continue;
        }

        // Take the target block
        let target_idx = mir.blocks.iter().position(|b| b.id == *target_id).unwrap();
        let mut target_block = mir.blocks.remove(target_idx);

        // Find predecessor block
        let pred_idx = mir.blocks.iter().position(|b| b.id == *pred_id).unwrap();
        // Stage 1B (N3): the offset at which the target's instructions begin
        // once appended to the predecessor, so records that pointed into the
        // merged-away block can be re-anchored (not orphaned).
        let base_offset = mir.blocks[pred_idx].instructions.len();
        let target_instruction_count = target_block.instructions.len();
        let merged_terminator_statement = base_offset + target_instruction_count;
        {
            let pred = &mut mir.blocks[pred_idx];
            // Move target instructions to predecessor
            pred.instructions.append(&mut target_block.instructions);
            pred.terminator = target_block.terminator;
        }

        // Lowering may already have anchored a call-argument transfer at the
        // predecessor's provisional terminator boundary. Once the successor
        // instructions are appended, that call now terminates the merged block.
        // Carry those boundary records to the new terminator position.
        let remap_pred_boundary = |loc: &mut Location| {
            if loc.block == *pred_id
                && loc.statement != ORPHAN_SENTINEL
                && loc.statement >= base_offset
            {
                loc.statement = merged_terminator_statement;
            }
        };
        for b in mir.borrows.iter_mut() {
            remap_pred_boundary(&mut b.location);
        }
        for m in mir.move_records.iter_mut() {
            remap_pred_boundary(&mut m.location);
        }
        for d in mir.drop_records.iter_mut() {
            remap_pred_boundary(&mut d.location);
        }

        // Re-anchor every location-keyed record that pointed into the merged-away
        // target block (N3). The instruction still exists — now at `pred_id`
        // offset by `base_offset`. A naive renumber would orphan it, producing a
        // fail-closed false reject of a valid program.
        let (from, to) = (*target_id, *pred_id);
        let reanchor = |loc: &mut Location| {
            if loc.statement != ORPHAN_SENTINEL && loc.block == from {
                loc.block = to;
                loc.statement += base_offset;
            }
        };
        for b in mir.borrows.iter_mut() {
            reanchor(&mut b.location);
        }
        for m in mir.move_records.iter_mut() {
            reanchor(&mut m.location);
        }
        for d in mir.drop_records.iter_mut() {
            reanchor(&mut d.location);
        }
        for fact in mir.element_store_facts.iter_mut() {
            if fact.block == from {
                fact.block = to;
            }
        }

        removed_set.insert(*target_id);
        merged += 1;
    }

    if merged > 0 {
        let new_blocks: Vec<BasicBlock> = mir
            .blocks
            .drain(..)
            .filter(|b| !removed_set.contains(&b.id))
            .collect();
        mir.blocks = new_blocks;
        renumber_blocks(mir);
    }

    merged
}

// ─────────────────────────────────────────────
// 3. Normalize Terminators
// ─────────────────────────────────────────────
/// Ensure all terminators follow canonical form:
///   - SwitchInt always has `discr` as Operand (not Place that could be a Copy)
///   - Goto always targets the earliest valid block
///   - Call has consistent field ordering
/// C1-6 / I2 — locals consumed by a `Move` operand in an rvalue. Mirrors
/// `get_rvalue_locals` but keeps only `Operand::Move` sources.
fn moved_from_locals(rvalue: &Rvalue) -> Vec<LocalId> {
    fn push(op: &Operand, out: &mut Vec<LocalId>) {
        if let Operand::Move(_, Place::Local { local, .. }) = op {
            out.push(*local);
        }
    }
    let mut out = Vec::new();
    match rvalue {
        Rvalue::Use(_, o) => push(o, &mut out),
        Rvalue::BinaryOp(_, _, a, b) => {
            push(a, &mut out);
            push(b, &mut out);
        }
        Rvalue::UnaryOp(_, _, o) => push(o, &mut out),
        Rvalue::Cast(_, o, _) => push(o, &mut out),
        Rvalue::FieldAccess { object, .. } => push(object, &mut out),
        Rvalue::StructConstruct { fields, .. } => {
            for (_, o) in fields {
                push(o, &mut out);
            }
        }
        Rvalue::VirtualCall { args, .. } => {
            for o in args {
                push(o, &mut out);
            }
        }
        Rvalue::Borrow(..) | Rvalue::Dereference(..) => {}
    }
    out
}

/// A string handle argument must stay a `Copy` of the local at EVERY call, not
/// only at runtime symbols. The backend duplicates a literal call argument
/// (`shahin_strdup`) but passes a place's pointer directly, so substituting the
/// local's known literal hands the callee a different allocation: an explicit
/// `تحرير(أ)` would free a duplicate and become a no-op, and a user callee that
/// consumes its string parameter would no longer release the caller's handle —
/// which hid a real use-after-release. Non-string constants are unaffected.
fn handle_argument_is_pinned(constant: &Constant) -> bool {
    matches!(constant, Constant::String(_))
}

fn normalize_terminators(mir: &mut MirFunction) -> usize {
    let mut changes = 0usize;
    for block in &mut mir.blocks {
        // Block-local constant map: only constants provably assigned earlier in
        // THIS same block may be substituted into this block's terminator.
        // A whole-function map is unsound: a variable assigned in one branch and
        // reassigned later is substituted with the last (possibly unreachable)
        // value, corrupting SwitchInt discrs and Call args (C1 semantic bug).
        let mut const_map: HashMap<LocalId, Constant> = HashMap::new();
        for instr in &block.instructions {
            match instr {
                Instruction::Assign(place, rvalue) => {
                    // A write through a reference may mutate any local this block
                    // still believes is a constant (`&متحرك س` followed by
                    // `*ر = 7`). There is no alias map here, so every fact must
                    // go; removing only the written root left the later
                    // `اطبع(س)` folding to the stale `5` and printed a value the
                    // program never wrote (F1).
                    if !place.is_simple()
                        && place
                            .projection()
                            .iter()
                            .any(|p| matches!(p, Projection::Deref))
                    {
                        const_map.clear();
                    } else if let Rvalue::Use(_, Operand::Constant(_, c)) = rvalue {
                        if place.is_simple() {
                            const_map.insert(place.local(), c.clone());
                        } else {
                            // A projected write invalidates the whole local's value
                            const_map.remove(&place.local());
                        }
                    } else {
                        const_map.remove(&place.local());
                    }
                    // C1-6 / I2: a `Move` consumes its source. Kill the moved-from
                    // local too, so a later read of it in this block's terminator is
                    // not folded to a stale constant — which would hide a genuine
                    // use-after-move and turn an unsafe program into a false Accept.
                    for m in moved_from_locals(rvalue) {
                        const_map.remove(&m);
                    }
                }
                Instruction::Drop(place, _) => {
                    const_map.remove(&place.local());
                }
                _ => {}
            }
        }

        match &mut block.terminator {
            Terminator::SwitchInt { discr, targets, .. } => {
                // Normalize discr: if it's a Copy of a constant, replace with Constant
                if let Operand::Copy(ty, place) = discr {
                    if let Some(c) = const_map.get(&place.local()) {
                        *discr = Operand::Constant(*ty, c.clone());
                        changes += 1;
                    }
                }
                // Normalize target ordering: sort by value
                targets.sort_by_key(|(val, _)| *val);
            }
            Terminator::Call { args, .. } => {
                // Normalize args: replace Copy(const) with Constant, except for
                // string handles (see `handle_argument_is_pinned`).
                for arg in args.iter_mut() {
                    if let Operand::Copy(ty, place) = arg {
                        if let Some(c) = const_map.get(&place.local()) {
                            if handle_argument_is_pinned(c) {
                                continue;
                            }
                            *arg = Operand::Constant(*ty, c.clone());
                            changes += 1;
                        }
                    }
                }
            }
            _ => {}
        }
    }
    changes
}

// ─────────────────────────────────────────────
// 4. Normalize Branches
// ─────────────────────────────────────────────
/// if (!cond) { A } else { B }  →  if (cond) { B } else { A }
/// i.e., negate the condition and swap targets.
fn normalize_branches(mir: &mut MirFunction) -> usize {
    let mut changes = 0usize;
    for block in &mut mir.blocks {
        if let Terminator::SwitchInt { discr, targets, .. } = &mut block.terminator {
            // Check for negation pattern: discr is a UnaryOp(Not, ...)
            if let Operand::Copy(_, place) = discr {
                // Look through the block's instructions for: place = Not(operand)
                for instr in &block.instructions {
                    if let Instruction::Assign(
                        dest,
                        Rvalue::UnaryOp(_, UnaryOp::Not, ref operand),
                    ) = instr
                    {
                        if *dest == *place {
                            // We found: place = Not(operand)
                            // Replace discr with the operand and swap the targets
                            // Need to figure out what "swap" means for SwitchInt
                            // SwitchInt on a bool: targets = [(0, false_branch), (1, true_branch)]
                            // if (!cond): true_branch is the "not 0" case
                            // We swap the two targets
                            if targets.len() == 2 {
                                targets.swap(0, 1);
                                // Replace discr with the inner operand
                                *discr = operand.clone();
                                changes += 1;
                                break;
                            }
                        }
                    }
                }
            }
        }
    }
    changes
}

// ─────────────────────────────────────────────
// 5. Normalize Constants
// ─────────────────────────────────────────────
/// Evaluate trivial constant expressions (1+2 → 3).
/// This is representation-level, NOT full constant folding.
/// Only folds binary ops where both operands are constants.
fn normalize_constants(mir: &mut MirFunction) -> usize {
    let mut changes = 0usize;

    for block in &mut mir.blocks {
        for instr in &mut block.instructions {
            if let Instruction::Assign(_, ref mut rvalue) = instr {
                match rvalue {
                    Rvalue::BinaryOp(ty, op, ref lhs, ref rhs) => {
                        if let (Some(lv), Some(rv)) =
                            (eval_const_operand(lhs), eval_const_operand(rhs))
                        {
                            if let Some(result) = eval_binary_op(*op, lv, rv) {
                                *rvalue = Rvalue::Use(*ty, Operand::Constant(*ty, result));
                                changes += 1;
                            }
                        }
                    }
                    // VirtualCall cannot be constant-folded (dynamic dispatch)
                    Rvalue::VirtualCall { .. } => {}
                    _ => {}
                }
            }
        }
    }
    changes
}

// ─────────────────────────────────────────────
// 6. Normalize Struct Construction
// ─────────────────────────────────────────────
/// Sort fields in struct construction by field name (canonical order).
fn normalize_struct_construct(mir: &mut MirFunction) -> usize {
    let changes = 0usize;
    for block in &mut mir.blocks {
        for instr in &mut block.instructions {
            if let Instruction::Assign(
                _,
                Rvalue::StructConstruct {
                    result_ty: _,
                    fields,
                    ..
                },
            ) = instr
            {
                let len_before = fields.len();
                fields.sort_by(|a, b| a.0.cmp(&b.0));
                if fields.len() != len_before || {
                    // Might already be sorted — count only if actually changed
                    let mut was_changed = false;
                    for i in 1..fields.len() {
                        if fields[i].0 < fields[i - 1].0 {
                            was_changed = true;
                            break;
                        }
                    }
                    was_changed
                } {
                    // Force re-sort
                }
            }
        }
    }
    changes
}

// ─────────────────────────────────────────────
//  Helper functions
// ─────────────────────────────────────────────

/// Compute predecessor map: block → Vec<predecessor block id>
fn compute_predecessors(mir: &MirFunction) -> HashMap<BlockId, Vec<BlockId>> {
    let mut preds: HashMap<BlockId, Vec<BlockId>> = HashMap::new();
    for block in &mir.blocks {
        preds.entry(block.id).or_default();
        for succ in successor_blocks(&block.terminator) {
            preds.entry(succ).or_default().push(block.id);
        }
    }
    preds
}

/// Get all successor block IDs from a terminator
fn successor_blocks(term: &Terminator) -> Vec<BlockId> {
    match term {
        Terminator::Goto(b) => vec![*b],
        Terminator::SwitchInt {
            targets, otherwise, ..
        } => {
            let mut succs: Vec<BlockId> = targets.iter().map(|(_, b)| *b).collect();
            succs.push(*otherwise);
            succs
        }
        Terminator::Call {
            destination,
            target,
            unwind,
            ..
        } => {
            let mut succs = vec![*target];
            if let Some((_, dest_block)) = destination {
                succs.push(*dest_block);
            }
            succs.push(*unwind);
            succs
        }
        Terminator::Return { .. } | Terminator::Unreachable => vec![],
        Terminator::Throw {
            catch_block,
            cleanup_block,
            ..
        } => {
            vec![*catch_block, *cleanup_block]
        }
        Terminator::TailCall { .. } => vec![],
        Terminator::Yield { resume, .. } => vec![*resume],
        Terminator::InlineAsm { target, .. } => vec![*target],
        Terminator::CoroutineDrop {
            continue_target, ..
        } => vec![*continue_target],
        Terminator::Break { target } => vec![*target],
        Terminator::Continue { target } => vec![*target],
        Terminator::DropAndContinue(_, b) => vec![*b],
    }
}

/// Redirect terminators pointing to any block in `from_set` to use the mapped target
fn retarget_terminator(
    term: &mut Terminator,
    from_set: &[BlockId],
    target_map: &HashMap<BlockId, BlockId>,
) {
    match term {
        Terminator::Goto(b) => {
            if from_set.contains(b) {
                *b = target_map[b];
            }
        }
        Terminator::SwitchInt {
            targets, otherwise, ..
        } => {
            for (_, target) in targets.iter_mut() {
                if from_set.contains(target) {
                    *target = target_map[target];
                }
            }
            if from_set.contains(otherwise) {
                *otherwise = target_map[otherwise];
            }
        }
        Terminator::Call {
            destination,
            target,
            unwind,
            ..
        } => {
            if from_set.contains(target) {
                *target = target_map[target];
            }
            if from_set.contains(unwind) {
                *unwind = target_map[unwind];
            }
            if let Some((_, ref mut dest_block)) = destination {
                if from_set.contains(dest_block) {
                    *dest_block = target_map[dest_block];
                }
            }
        }
        Terminator::DropAndContinue(_, b) => {
            if from_set.contains(b) {
                *b = target_map[b];
            }
        }
        Terminator::Throw {
            catch_block,
            cleanup_block,
            ..
        } => {
            if from_set.contains(catch_block) {
                *catch_block = target_map[catch_block];
            }
            if from_set.contains(cleanup_block) {
                *cleanup_block = target_map[cleanup_block];
            }
        }
        Terminator::Yield { resume, .. } => {
            if from_set.contains(resume) {
                *resume = target_map[resume];
            }
        }
        Terminator::InlineAsm { target, .. } => {
            if from_set.contains(target) {
                *target = target_map[target];
            }
        }
        Terminator::CoroutineDrop {
            continue_target, ..
        } => {
            if from_set.contains(continue_target) {
                *continue_target = target_map[continue_target];
            }
        }
        Terminator::Break { target } => {
            if from_set.contains(target) {
                *target = target_map[target];
            }
        }
        Terminator::Continue { target } => {
            if from_set.contains(target) {
                *target = target_map[target];
            }
        }
        Terminator::Return { .. } | Terminator::Unreachable | Terminator::TailCall { .. } => {}
    }
}

/// Renumber all blocks to be sequential 0..n-1 (Design C, C1-3/C1-4).
///
/// Migrates **every** block-id reference, including the location-keyed records
/// (`borrows`, `move_records`, `drop_records`) that previously kept a stale
/// `block` after a renumber — the concrete root cause of the AO-MIR-RECORD-
/// LOCATION-SYNC-1B defect class. A record whose block was removed is orphaned
/// (`block = ORPHAN_BLOCK_SENTINEL`, `statement = ORPHAN_SENTINEL`) rather than
/// silently re-pointed. Retaining a deleted numeric block id is unsafe across
/// repeated renumbering because a surviving block can later acquire that id.
pub fn renumber_blocks(mir: &mut MirFunction) {
    // Build old→new mapping
    let old_to_new: HashMap<BlockId, BlockId> = mir
        .blocks
        .iter()
        .enumerate()
        .map(|(i, b)| (b.id, i))
        .collect();

    // Update block IDs and terminators
    for block in &mut mir.blocks {
        let new_id = old_to_new[&block.id];
        block.id = new_id;
        update_block_refs(&mut block.terminator, &old_to_new);
    }

    // Update entry block
    if let Some(&new_entry) = old_to_new.get(&mir.entry) {
        mir.entry = new_entry;
    }

    // Update return block
    if let Some(ref mut rb) = mir.return_block {
        if let Some(&new_rb) = old_to_new.get(rb) {
            *rb = new_rb;
        }
    }

    // Stage 1B (Design C / C1-4): migrate every block-id reference held by a
    // location-keyed record so the `blocks[i].id == i` invariant is preserved
    // for records too. A record whose block was removed is orphaned
    // (`statement = ORPHAN_SENTINEL`); it is never silently re-pointed to a
    // neighbouring block. Terminal records keep their provisional statement
    // (re-anchored later from the block's final instruction count).
    let migrate = |loc: &mut Location| match old_to_new.get(&loc.block) {
        Some(&new) if loc.block != crate::mir::ORPHAN_BLOCK_SENTINEL => loc.block = new,
        Some(_) => {}
        None => {
            loc.block = crate::mir::ORPHAN_BLOCK_SENTINEL;
            loc.statement = ORPHAN_SENTINEL;
        }
    };
    for b in mir.borrows.iter_mut() {
        migrate(&mut b.location);
    }
    for m in mir.move_records.iter_mut() {
        migrate(&mut m.location);
    }
    for d in mir.drop_records.iter_mut() {
        migrate(&mut d.location);
    }
    // B4 (Option B / #21, AO-RENUMBER-ELEMENT-STORE-FACT-ORPHAN-01):
    // `element_store_facts` carry a bare `block: BlockId` (not a `Location`),
    // and were omitted from this migration. A `Set` fact recorded after a
    // merged-away/removed block therefore kept its stale lowering-time block
    // id and was orphaned at the gate — a false evidence gap ⇒ `Unavailable`
    // on a valid program (exposed by literal-init facts for a second array).
    // Migrate exactly like the location-keyed records: a surviving block maps
    // to its new id; a removed block becomes the orphan sentinel (the gate
    // skips it as unreachable, never silently re-points it to a neighbour).
    for fact in mir.element_store_facts.iter_mut() {
        match old_to_new.get(&fact.block) {
            Some(&new) => fact.block = new,
            None => fact.block = crate::mir::ORPHAN_BLOCK_SENTINEL,
        }
    }
}

/// Update all block references in a terminator using the mapping
fn update_block_refs(term: &mut Terminator, mapping: &HashMap<BlockId, BlockId>) {
    match term {
        Terminator::Goto(b) => {
            if let Some(&new) = mapping.get(b) {
                *b = new;
            }
        }
        Terminator::SwitchInt {
            targets, otherwise, ..
        } => {
            for (_, target) in targets.iter_mut() {
                if let Some(&new) = mapping.get(target) {
                    *target = new;
                }
            }
            if let Some(&new) = mapping.get(otherwise) {
                *otherwise = new;
            }
        }
        Terminator::Call {
            destination,
            target,
            unwind,
            ..
        } => {
            if let Some(&new) = mapping.get(target) {
                *target = new;
            }
            if let Some(&new) = mapping.get(unwind) {
                *unwind = new;
            }
            if let Some((_, ref mut dest_block)) = destination {
                if let Some(&new) = mapping.get(dest_block) {
                    *dest_block = new;
                }
            }
        }
        Terminator::DropAndContinue(_, b) => {
            if let Some(&new) = mapping.get(b) {
                *b = new;
            }
        }
        Terminator::Throw {
            catch_block,
            cleanup_block,
            ..
        } => {
            if let Some(&new) = mapping.get(catch_block) {
                *catch_block = new;
            }
            if let Some(&new) = mapping.get(cleanup_block) {
                *cleanup_block = new;
            }
        }
        Terminator::Yield { resume, .. } => {
            if let Some(&new) = mapping.get(resume) {
                *resume = new;
            }
        }
        Terminator::InlineAsm { target, .. } => {
            if let Some(&new) = mapping.get(target) {
                *target = new;
            }
        }
        Terminator::CoroutineDrop {
            continue_target, ..
        } => {
            if let Some(&new) = mapping.get(continue_target) {
                *continue_target = new;
            }
        }
        Terminator::Break { target } => {
            if let Some(&new) = mapping.get(target) {
                *target = new;
            }
        }
        Terminator::Continue { target } => {
            if let Some(&new) = mapping.get(target) {
                *target = new;
            }
        }
        Terminator::Return { .. } | Terminator::Unreachable | Terminator::TailCall { .. } => {}
    }
}

/// Evaluate an operand to a constant integer if possible
fn eval_const_operand(op: &Operand) -> Option<i64> {
    match op {
        Operand::Constant(_, Constant::Int(v)) => Some(*v),
        Operand::Copy(_, _p) | Operand::Move(_, _p) => {
            // Try to find a constant assignment to this place
            None
        }
        _ => None,
    }
}

/// Evaluate a binary operation on two i64 constants
fn eval_binary_op(op: BinaryOp, lhs: i64, rhs: i64) -> Option<Constant> {
    match op {
        BinaryOp::Add => Some(Constant::Int(lhs.wrapping_add(rhs))),
        BinaryOp::Sub => Some(Constant::Int(lhs.wrapping_sub(rhs))),
        BinaryOp::Mul => Some(Constant::Int(lhs.wrapping_mul(rhs))),
        BinaryOp::Div if rhs != 0 => Some(Constant::Int(lhs.wrapping_div(rhs))),
        BinaryOp::Mod if rhs != 0 => Some(Constant::Int(lhs.wrapping_rem(rhs))),
        BinaryOp::And => Some(Constant::Int(lhs & rhs)),
        BinaryOp::Or => Some(Constant::Int(lhs | rhs)),
        BinaryOp::Xor => Some(Constant::Int(lhs ^ rhs)),
        // AO-POST-AUDIT-02 O-2: only evaluate shifts with a statically valid
        // amount in [0, 63]. Out-of-range amounts are left unevaluated so the
        // runtime guard/trap is the single source of behavior.
        BinaryOp::Shl if (0..64).contains(&rhs) => {
            Some(Constant::Int(lhs.wrapping_shl(rhs as u32)))
        }
        BinaryOp::Shr if (0..64).contains(&rhs) => {
            Some(Constant::Int(lhs.wrapping_shr(rhs as u32)))
        }
        BinaryOp::Eq => Some(Constant::Int(if lhs == rhs { 1 } else { 0 })),
        BinaryOp::Ne => Some(Constant::Int(if lhs != rhs { 1 } else { 0 })),
        BinaryOp::Lt => Some(Constant::Int(if lhs < rhs { 1 } else { 0 })),
        BinaryOp::Le => Some(Constant::Int(if lhs <= rhs { 1 } else { 0 })),
        BinaryOp::Gt => Some(Constant::Int(if lhs > rhs { 1 } else { 0 })),
        BinaryOp::Ge => Some(Constant::Int(if lhs >= rhs { 1 } else { 0 })),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_simple_mir() -> MirFunction {
        let mir = MirFunction {
            escape_drop_sites: Default::default(),
            name: Some("test".to_string()),
            param_count: 0,
            locals: vec![],
            blocks: vec![],
            entry: 0,
            return_block: None,
            borrows: vec![],
            move_records: vec![],
            drop_records: vec![],
            deref_store_facts: vec![],
            element_store_facts: vec![],
            element2d_store_facts: vec![],
            element2d_read_facts: vec![],
            projected_field_store_facts: vec![],
            returns_struct: false,
            return_type: None,
            is_entry: false,
            entry_priority: 0,
            opaque_types: vec![],
            promoted: vec![],
            coroutine_info: None,
            typed_locals_count: 0,
            borrow_source: vec![],
            method_origins: std::collections::HashMap::new(),
            struct_layouts: std::collections::HashMap::new(),
            pointer_params: Vec::new(),
        };
        mir
    }

    #[test]
    fn test_canonicalize_constants() {
        let mut mir = make_simple_mir();
        let mut b0 = BasicBlock::new(0);
        b0.instructions.push(Instruction::Assign(
            Place::local_only(0),
            Rvalue::BinaryOp(
                TypeId(0),
                BinaryOp::Add,
                Operand::Constant(TypeId(0), Constant::Int(1)),
                Operand::Constant(TypeId(0), Constant::Int(2)),
            ),
        ));
        b0.terminator = Terminator::Return { value: None };
        mir.blocks.push(b0);

        let changes = canonicalize(&mut mir);
        assert!(changes > 0, "should have folded 1+2");
    }

    #[test]
    fn test_remove_empty_blocks() {
        let mut mir = make_simple_mir();
        mir.blocks.push(BasicBlock::new(0)); // empty block 0 → Goto(1)
        mir.blocks[0].terminator = Terminator::Goto(1);
        let mut b1 = BasicBlock::new(1);
        b1.terminator = Terminator::Return { value: None };
        mir.blocks.push(b1);
        mir.entry = 0;

        // Before: block 0 is empty with Goto(1)
        assert_eq!(mir.blocks.len(), 2);
        let changes = remove_empty_blocks(&mut mir);
        assert!(changes > 0, "should have removed empty block 0");
        // Block 0 should be gone, entry should point to block 0 (which is now the old block 1)
        assert_eq!(mir.blocks.len(), 1);
    }

    #[test]
    fn test_merge_linear() {
        let mut mir = make_simple_mir();
        let mut b0 = BasicBlock::new(0);
        b0.instructions.push(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(42))),
        ));
        mir.move_records.push(MirMoveRecord {
            place: Place::local_only(0),
            ty: TypeId(0),
            location: Location {
                block: 0,
                statement: b0.instructions.len(),
            },
            terminal: false,
            fact: None,
        });
        b0.terminator = Terminator::Goto(1);
        mir.blocks.push(b0);

        let mut b1 = BasicBlock::new(1);
        b1.instructions.push(Instruction::Assign(
            Place::local_only(1),
            Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(7))),
        ));
        b1.terminator = Terminator::Return { value: None };
        mir.blocks.push(b1);
        mir.entry = 0;

        assert_eq!(mir.blocks.len(), 2);
        let changes = merge_linear_blocks(&mut mir);
        assert!(changes > 0, "should have merged block 1 into block 0");
        assert_eq!(mir.blocks.len(), 1);
        // The single remaining block should have both instructions and Return terminator
        assert_eq!(mir.blocks[0].instructions.len(), 2);
        assert_eq!(
            mir.move_records[0].location,
            Location {
                block: 0,
                statement: 2
            },
            "predecessor terminator-boundary records follow the merged call terminator"
        );
    }

    #[test]
    fn repeated_renumbering_never_rebinds_removed_record_block() {
        let mut mir = make_simple_mir();
        let mut b0 = BasicBlock::new(0);
        b0.terminator = Terminator::Return { value: None };
        let mut b2 = BasicBlock::new(2);
        b2.terminator = Terminator::Unreachable;
        mir.blocks.extend([b0, b2]);
        mir.entry = 0;
        mir.move_records.push(MirMoveRecord {
            place: Place::local_only(0),
            ty: TypeId(0),
            location: Location {
                block: 1,
                statement: 0,
            },
            terminal: false,
            fact: None,
        });

        renumber_blocks(&mut mir);
        assert_eq!(
            mir.move_records[0].location,
            Location {
                block: crate::mir::ORPHAN_BLOCK_SENTINEL,
                statement: ORPHAN_SENTINEL,
            }
        );
        renumber_blocks(&mut mir);
        assert_eq!(
            mir.move_records[0].location,
            Location {
                block: crate::mir::ORPHAN_BLOCK_SENTINEL,
                statement: ORPHAN_SENTINEL,
            },
            "a surviving block must never inherit the removed block's record"
        );
    }

    fn literal_then_call(func: Constant, arg: Operand) -> MirFunction {
        let mut mir = make_simple_mir();
        let mut block = BasicBlock::new(0);
        block.instructions.push(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(
                TypeId(0),
                Operand::Constant(TypeId(0), Constant::String("أ".to_string())),
            ),
        ));
        block.terminator = Terminator::Call {
            func: Operand::Constant(TypeId(99), func),
            args: vec![arg],
            destination: None,
            target: 1,
            unwind: 1,
            return_type: None,
        };
        mir.blocks.push(block);
        let mut ret = BasicBlock::new(1);
        ret.terminator = Terminator::Return { value: None };
        mir.blocks.push(ret);
        mir.entry = 0;
        mir
    }

    fn first_call_arg(mir: &MirFunction) -> &Operand {
        match &mir.blocks[0].terminator {
            Terminator::Call { args, .. } => &args[0],
            other => panic!("expected a Call terminator, got {other:?}"),
        }
    }

    #[test]
    fn string_handle_arguments_are_not_const_folded_at_memory_calls() {
        let handle = Operand::Copy(TypeId(0), Place::local_only(0));

        // `تحرير(أ)` on a literal-bound local: the backend duplicates a literal
        // argument, so folding the handle would free a copy instead of `أ`'s
        // allocation and silently turn an explicit free into a no-op.
        let mut free =
            literal_then_call(Constant::String("shahin_free".to_string()), handle.clone());
        normalize_terminators(&mut free);
        assert!(
            matches!(first_call_arg(&free), Operand::Copy(_, place) if place.local() == 0),
            "a release argument must stay a Copy of its local"
        );

        // The `اطبع` intrinsic (a string reader) is equally pinned.
        let mut print = literal_then_call(Constant::Int(-1), handle.clone());
        normalize_terminators(&mut print);
        assert!(
            matches!(first_call_arg(&print), Operand::Copy(_, place) if place.local() == 0),
            "a print argument must stay a Copy of its local"
        );

        // A USER callee is pinned too: folding would hand it a fresh duplicate,
        // so a callee that consumes the parameter would no longer release the
        // caller's handle and the caller's later use would go unjudged.
        let mut user = literal_then_call(
            Constant::String("some_function".to_string()),
            handle.clone(),
        );
        normalize_terminators(&mut user);
        assert!(
            matches!(first_call_arg(&user), Operand::Copy(_, place) if place.local() == 0),
            "a handle argument keeps its place at user calls as well"
        );
    }

    #[test]
    fn non_string_arguments_still_fold_at_memory_calls() {
        let mut mir = make_simple_mir();
        let mut block = BasicBlock::new(0);
        block.instructions.push(Instruction::Assign(
            Place::local_only(0),
            Rvalue::Use(TypeId(0), Operand::Constant(TypeId(0), Constant::Int(7))),
        ));
        block.terminator = Terminator::Call {
            func: Operand::Constant(
                TypeId(99),
                Constant::String("shahin_zero_memory".to_string()),
            ),
            args: vec![Operand::Copy(TypeId(0), Place::local_only(0))],
            destination: None,
            target: 1,
            unwind: 1,
            return_type: None,
        };
        mir.blocks.push(block);
        let mut ret = BasicBlock::new(1);
        ret.terminator = Terminator::Return { value: None };
        mir.blocks.push(ret);
        mir.entry = 0;

        normalize_terminators(&mut mir);

        assert!(
            matches!(first_call_arg(&mir), Operand::Constant(_, Constant::Int(7))),
            "a size argument is a value, not a handle, and must still fold"
        );
    }
}
