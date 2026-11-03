import sys

PATH = 'src/nll.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

start = text.find('pub fn insert_escape_drops(')
end = text.find('/// A plain `dest = source` copy/move', start)
if start < 0 or end < 0:
    print('ABORT bounds', start, end)
    sys.exit(2)

body = '''pub fn insert_escape_drops(mir: &mut MirFunction, semantic: &crate::semantic_arena::SemanticArena) {
    // Only a drop STATEMENT placed by the last-use walk counts as a schedule;
    // `drop_records` are the consumer's committed view and do not exist yet.
    let mut scheduled: std::collections::HashSet<LocalId> = std::collections::HashSet::new();
    for block in &mir.blocks {
        for instruction in &block.instructions {
            if let Instruction::Drop(place, _) = instruction {
                let local = place.local();
                scheduled.insert(local);
            }
        }
    }

    let mut candidates: Vec<LocalId> = Vec::new();
    for (local, declaration) in mir.locals.iter().enumerate() {
        if scheduled.contains(&local) || !needs_drop(&declaration.ty, semantic) {
            continue;
        }
        let written = mir.blocks.iter().any(|block| {
            block.instructions.iter().any(|instruction| {
                matches!(instruction, Instruction::Assign(place, _)
                    if place.local() == local && place.is_simple())
            })
        });
        if written {
            candidates.push(local);
        }
    }

    // Elaboration sees the executable END of each block as the terminator
    // boundary, i.e. index == instruction count, so a drop appended to the end
    // of a block is exactly what its state machine evaluates.
    for local in candidates {
        let mut blocks: Vec<usize> = mir
            .blocks
            .iter()
            .filter(|block| {
                block.instructions.iter().any(|instruction| {
                    matches!(instruction, Instruction::Assign(place, _)
                        if place.local() == local && place.is_simple())
                })
            })
            .map(|block| block.id)
            .collect();
        blocks.sort_unstable();
        for block_id in blocks.into_iter().rev() {
            let Some(block) = mir.blocks.get_mut(block_id) else {
                continue;
            };
            let existing_len = block.instructions.len();
            block.instructions.push(Instruction::Drop(
                Place::local_only(local),
                crate::mir::DROP_ID_UNASSIGNED,
            ));
            // A site this pass scheduled may prune itself where the path holds
            // nothing; a last-use site never can.
            mir.escape_drop_sites
                .entry(local)
                .or_default()
                .push((block_id, existing_len));
            let map: Vec<Option<usize>> = (0..existing_len)
                .map(|original| Some(original))
                .chain(std::iter::once(Some(existing_len + 1)))
                .collect();
            mir.apply_statement_remap(&[(block_id, map)]);
        }
    }
}

'''
text = text[:start] + body + text[end:]

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('rebuilt')
