import sys

PATH = 'src/nll.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

start = text.find('pub fn insert_escape_drops(mir: &mut MirFunction, semantic: &crate::semantic_arena::SemanticArena) {')
end = text.find('/// A plain `dest = source` copy/move', start)
if start < 0 or end < 0:
    print('ABORT bounds', start, end)
    sys.exit(2)

body = '''pub fn insert_escape_drops(mir: &mut MirFunction, semantic: &crate::semantic_arena::SemanticArena) {
    // Which locals already have a schedule? A local with a drop or a
    // destruction record is owned by the last-use walk (and by elaboration).
    let mut scheduled: std::collections::HashSet<LocalId> = mir
        .drop_records
        .iter()
        .map(|record| record.place.local())
        .collect();
    for block in &mir.blocks {
        for instruction in &block.instructions {
            if let Instruction::Drop(place, _) = instruction {
                scheduled.insert(place.local());
            }
        }
    }

    let mut candidates: Vec<LocalId> = Vec::new();
    for (local, declaration) in mir.locals.iter().enumerate() {
        if scheduled.contains(&local) || !needs_drop(&declaration.ty, semantic) {
            continue;
        }
        // Was the local ever written (a value exists to destroy)?
        let written = mir.blocks.iter().any(|block| {
            block.instructions.iter().any(|instruction| {
                matches!(instruction, Instruction::Assign(place, _)
                    if place.local() == local)
            })
        });
        if written {
            candidates.push(local);
        }
    }

    for local in candidates {
        // Site: just before the `StorageDead` that ends this local's scope.
        // The carriers emit scope-exit `StorageDead` in every terminating block
        // (the exit block and the return block), so each is a candidate; the
        // elaboration pass prunes the ones whose per-point state holds nothing.
        let mut sites: Vec<(usize, usize)> = Vec::new();
        for block in &mir.blocks {
            for (idx, instruction) in block.instructions.iter().enumerate() {
                if matches!(instruction, Instruction::StorageDead(l) if *l == local) {
                    sites.push((block.id, idx));
                    break;
                }
            }
        }
        for (block_id, idx) in sites.into_iter().rev() {
            let Some(block) = mir.blocks.get_mut(block_id) else {
                continue;
            };
            let existing_len = block.instructions.len();
            block.instructions.insert(
                idx,
                Instruction::Drop(Place::local_only(local), crate::mir::DROP_ID_UNASSIGNED),
            );
            let map: Vec<Option<usize>> = (0..existing_len)
                .map(|original| Some(if original >= idx { original + 1 } else { original }))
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
print('rewrote escape drops')
