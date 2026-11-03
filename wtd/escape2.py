import sys

PATH = 'src/nll.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

start = text.find('/// Schedule destruction for a destructor-bearing local whose storage dies')
if start < 0:
    print('ABORT: helper not found')
    sys.exit(2)

new_helper = '''/// Schedule destruction for a destructor-bearing local whose last write is
/// followed only by the `StorageDead` run that closes its scope.
///
/// `insert_automatic_drops` places a drop (or none, when the value is
/// transferred) after the local's last USE. Two shapes escape that:
///  * the value is written inside a guarded scope (`اذا`/loop) into a local
///    declared outside it, so the walk's last-use point is not the path that
///    initialized it;
///  * the value is never read at all, so it has no last-use point and the
///    fallback only looks at return blocks.
///
/// Both end with the local's own `StorageDead` closing the scope while the value
/// is still there. That statement is therefore the candidate site. Whether the
/// local is really initialized on that path is drop elaboration's question, not
/// this pass's: the scheduled site is pruned where the per-point state says the
/// local holds nothing.
pub fn insert_escape_drops(mir: &mut MirFunction, semantic: &crate::semantic_arena::SemanticArena) {
    struct Insertion {
        block: usize,
        index: usize,
        local: LocalId,
    }
    let mut insertions: Vec<Insertion> = Vec::new();
    for block in &mir.blocks {
        for (idx, instruction) in block.instructions.iter().enumerate() {
            let Instruction::Assign(dest, rvalue) = instruction else {
                continue;
            };
            if !dest.is_simple() || !rvalue_is_plain_use(rvalue) {
                continue;
            }
            let local = dest.local();
            if local >= mir.locals.len()
                || !needs_drop(&mir.locals[local].ty, semantic)
                // A second write means the first value was already replaced;
                // only the final one is this site's responsibility.
                || block.instructions[..idx].iter().any(|earlier| {
                    matches!(earlier, Instruction::Assign(place, _)
                        if place.is_simple() && place.local() == local)
                })
            {
                continue;
            }
            let mut dead_idx = None;
            for (later_idx, later) in block.instructions[idx + 1..].iter().enumerate() {
                match later {
                    // The value is read: the last-use walk owns this local.
                    Instruction::Assign(_, later_rvalue) if rvalue_reads(later_rvalue, local) => break,
                    Instruction::Drop(place, _) if place.is_simple() && place.local() == local => {
                        break
                    }
                    Instruction::StorageDead(l) if *l == local => {
                        dead_idx = Some(idx + 1 + later_idx);
                        break
                    }
                    _ => {}
                }
            }
            if let Some(index) = dead_idx {
                insertions.push(Insertion {
                    block: block.id,
                    index,
                    local,
                });
            }
        }
    }

    // Group by block, insert from the highest index down, then re-anchor the
    // records of every mutated block through the same explicit map the other
    // inserters use.
    let mut blocks: Vec<usize> = insertions.iter().map(|i| i.block).collect();
    blocks.sort_unstable();
    blocks.dedup();
    for block_id in blocks {
        let Some(block) = mir.blocks.get(block_id) else {
            continue;
        };
        let existing_len = block.instructions.len();
        let mut mine: Vec<&Insertion> = insertions.iter().filter(|i| i.block == block_id).collect();
        mine.sort_by_key(|i| std::cmp::Reverse(i.index));
        let mut shifts: Vec<usize> = Vec::new();
        for insertion in mine {
            let Some(block) = mir.blocks.get_mut(block_id) else {
                continue;
            };
            block.instructions.insert(
                insertion.index,
                Instruction::Drop(
                    Place::local_only(insertion.local),
                    crate::mir::DROP_ID_UNASSIGNED,
                ),
            );
            shifts.push(insertion.index);
        }
        let map: Vec<Option<usize>> = (0..existing_len)
            .map(|original| {
                let added = shifts.iter().filter(|&&at| at <= original).count();
                Some(original + added)
            })
            .chain(std::iter::once(Some(existing_len + shifts.len())))
            .collect();
        mir.apply_statement_remap(&[(block_id, map)]);
    }
}

/// A plain `dest = source` copy/move (no aggregate rebuild, no arithmetic).
fn rvalue_is_plain_use(rvalue: &Rvalue) -> bool {
    matches!(rvalue, Rvalue::Use(_, _) | Rvalue::FieldAccess { .. })
}

/// Does `rvalue` read `local` anywhere (any operand, including moves)?
fn rvalue_reads(rvalue: &Rvalue, local: LocalId) -> bool {
    let reads = |op: &Operand| matches!(op, Operand::Copy(_, p) | Operand::Move(_, p) if p.local() == local);
    match rvalue {
        Rvalue::Use(_, op) => reads(op),
        Rvalue::BinaryOp(_, _, a, b) => reads(a) || reads(b),
        Rvalue::UnaryOp(_, _, a) => reads(a),
        Rvalue::Cast(_, op, _) => reads(op),
        Rvalue::Borrow(_, _, place) | Rvalue::Dereference(_, place) => place.local() == local,
        Rvalue::FieldAccess { object, .. } => reads(object),
        Rvalue::StructConstruct { fields, .. } => fields.iter().any(|(_, op)| reads(op)),
        Rvalue::VirtualCall { args, .. } => args.iter().any(|op| reads(op)),
    }
}
'''

# replace everything from the helper start to the doc of the previous version end
end = text.find('/// A plain `dest = source` copy/move', start)
if end > 0:
    end = text.find('\n}\n', end) + 3
    text = text[:start] + new_helper + text[end:]
else:
    text = text[:start] + new_helper

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('rewrote helper')
