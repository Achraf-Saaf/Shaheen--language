import sys

PATH = 'src/borrow_check.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

start_marker = "    // Step 3: Find ref holders for each borrow (all blocks).\n"
end_marker = "    // If any borrow has no ref holder, return Unavailable (fail-closed).\n"
start = text.find(start_marker)
end = text.find(end_marker, start)
if start < 0 or end < 0:
    print('ABORT bounds', start, end)
    sys.exit(2)

block = '''    // Step 3: per-point borrow-holder state (SH-OWNSEC-ARENA-BORROW-HOLDER-FLOW-02).
    //
    // A borrow is LIVE at a point iff some local that HOLDS it is live there.
    // A single global holder set cannot express that: a holder overwritten on
    // one branch stayed a holder on every path, so a legal program was rejected
    // ("r = &mut x; r = 5; drop(x)" conflicted with a dead borrow). The state is
    // tracked per block through the CFG, with a may-analysis at joins:
    //   * `Borrow(dest, _, place)` at this borrow's location -> dest holds it
    //   * `dest = copy holder`                              -> dest holds it
    //   * `dest = move holder`                              -> dest holds it, the
    //                                                          source no longer does
    //   * any other write to dest                           -> dest stops holding it
    //   * a write/drop conflicting with the borrowed place  -> this borrow is dead
    let mut holders_in: Vec<Vec<std::collections::HashSet<LocalId>>> =
        vec![vec![std::collections::HashSet::new(); num_blocks]; mir.borrows.len()];
    let mut holders_out: Vec<Vec<std::collections::HashSet<LocalId>>> =
        vec![vec![std::collections::HashSet::new(); num_blocks]; mir.borrows.len()];
    let holder_max_iters = num_blocks * num_blocks + 10;
    let mut holder_iters = 0;
    let mut holders_changed = true;
    while holders_changed && holder_iters < holder_max_iters {
        holders_changed = false;
        holder_iters += 1;
        for b in 0..num_blocks {
            for (bid, borrow) in mir.borrows.iter().enumerate() {
                let mut state = std::collections::HashSet::new();
                for pred in 0..num_blocks {
                    if cfg.successors(pred).contains(&b) {
                        state.extend(holders_out[bid][pred].iter().cloned());
                    }
                }
                if state != holders_in[bid][b] {
                    holders_in[bid][b] = state.clone();
                    holders_changed = true;
                }
                for (stmt_idx, instr) in mir.blocks[b].instructions.iter().enumerate() {
                    apply_holder_transfer(bid, borrow, b, stmt_idx, instr, &mut state);
                }
                if state != holders_out[bid][b] {
                    holders_out[bid][b] = state;
                    holders_changed = true;
                }
            }
        }
    }
    if holder_iters >= holder_max_iters {
        return ArenaBorrowConflictResult::Unavailable {
            reason: "borrow-holder state did not converge".to_string(),
        };
    }

'''
text = text[:start] + block + text[end:]

old_loop = """    for (block_id, block) in mir.blocks.iter().enumerate() {
        let mut current_live: std::collections::HashSet<usize> = borrow_live_in[block_id].clone();
"""
new_loop = """    for (block_id, block) in mir.blocks.iter().enumerate() {
        let mut current_live: std::collections::HashSet<usize> = borrow_live_in[block_id].clone();
        // Holders at this point, maintained alongside the statement walk.
        let mut point_holders: Vec<std::collections::HashSet<LocalId>> = mir
            .borrows
            .iter()
            .enumerate()
            .map(|(bid, _)| holders_in[bid][block_id].clone())
            .collect();
"""
if text.count(old_loop) != 1:
    print('ABORT loop anchor', text.count(old_loop))
    sys.exit(2)
text = text.replace(old_loop, new_loop)

old_check = """                    let holders = &ref_holders[bid];
                    if holders.is_empty() {
                        // Cannot determine liveness -> UNAVAILABLE.
                        drop_conflict = Some(format!(
                            "UNAVAILABLE: drop of borrowed place, borrow {} liveness undetermined",
                            bid
                        ));
                        break;
                    }
                    // Check if any holder is live at this Drop point.
                    let mut is_live = false;
                    for h in holders {
                        if local_live.contains(h) {
                            is_live = true;
                            break;
                        }
                    }"""
new_check = """                    let holders = &point_holders[bid];
                    if holders.is_empty() {
                        // The borrow is reachable here yet no path carries a
                        // holder for it: undecidable, never "safe".
                        drop_conflict = Some(format!(
                            "UNAVAILABLE: drop of borrowed place, borrow {} liveness undetermined",
                            bid
                        ));
                        break;
                    }
                    // The borrow is live iff one of its holders is live here.
                    let is_live = holders.iter().any(|h| local_live.contains(h));"""
if text.count(old_check) != 1:
    print('ABORT check anchor', text.count(old_check))
    sys.exit(2)
text = text.replace(old_check, new_check)

old_tail = """            // Apply transfer: add borrows created at this instruction.
            if let Instruction::Assign(_, Rvalue::Borrow(_, _, _)) = instr {
                for (bid, borrow) in mir.borrows.iter().enumerate() {
                    if borrow.location.block == block_id && borrow.location.statement == stmt_idx {
                        current_live.insert(bid);
                    }
                }
            }
        }
    }
"""
new_tail = """            // Apply transfer: add borrows created at this instruction.
            if let Instruction::Assign(_, Rvalue::Borrow(_, _, _)) = instr {
                for (bid, borrow) in mir.borrows.iter().enumerate() {
                    if borrow.location.block == block_id && borrow.location.statement == stmt_idx {
                        current_live.insert(bid);
                    }
                }
            }
            // Keep the point's holder state in step with the dataflow's own
            // transfer, so a check always sees the state BEFORE the instruction.
            for (bid, borrow) in mir.borrows.iter().enumerate() {
                apply_holder_transfer(
                    bid,
                    borrow,
                    block_id,
                    stmt_idx,
                    instr,
                    &mut point_holders[bid],
                );
            }
        }
    }
"""
if text.count(old_tail) != 1:
    print('ABORT tail anchor', text.count(old_tail))
    sys.exit(2)
text = text.replace(old_tail, new_tail)

helper_anchor = "fn collect_rvalue_uses_arena(rvalue: &Rvalue, uses: &mut std::collections::HashSet<LocalId>) {"
helper = '''/// Transfer one borrow's holder set across one instruction.
///
/// `holders` are the locals that hold THIS borrow (`bid`, created at
/// `borrow.location`) at this point. The rule is point-wise, not global:
/// an overwritten holder stops holding, a moved-from holder stops holding,
/// and a write or drop of a conflicting place kills the borrow outright.
fn apply_holder_transfer(
    bid: usize,
    borrow: &BorrowData,
    block: usize,
    stmt: usize,
    instr: &Instruction,
    holders: &mut std::collections::HashSet<LocalId>,
) {
    let _ = bid;
    match instr {
        Instruction::Assign(dest, rvalue) => {
            let dest_local = dest.local();
            let mut gains = false;
            let mut moved_from: Option<LocalId> = None;
            match rvalue {
                Rvalue::Borrow(_, _, borrowed_place) => {
                    // The holder is created only at the borrow's own location.
                    if borrow.location.block == block
                        && borrow.location.statement == stmt
                        && *borrowed_place == borrow.place
                    {
                        gains = true;
                    }
                }
                Rvalue::Use(_, Operand::Copy(_, place)) => {
                    gains = holders.contains(&place.local());
                }
                Rvalue::Use(_, Operand::Move(_, place)) => {
                    gains = holders.contains(&place.local());
                    if gains && place.is_simple() {
                        moved_from = Some(place.local());
                    }
                }
                _ => {}
            }
            if let Some(src) = moved_from {
                holders.remove(&src);
            }
            // Whatever the destination held before is overwritten.
            holders.remove(&dest_local);
            if gains {
                holders.insert(dest_local);
            }
            // A conflicting write ends the borrow's life.
            if crate::polonius::borrow_place_conflicts(&borrow.place, dest, borrow.kind) {
                holders.clear();
            }
        }
        Instruction::Drop(place, _) => {
            if crate::polonius::borrow_place_conflicts(&borrow.place, place, borrow.kind) {
                holders.clear();
            }
        }
        _ => {}
    }
}

'''
if text.count(helper_anchor) != 1:
    print('ABORT helper anchor', text.count(helper_anchor))
    sys.exit(2)
text = text.replace(helper_anchor, helper + helper_anchor)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('patched')
