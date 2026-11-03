import sys

PATH = 'src/nll.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

old = '''    for local in candidates {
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
    }'''
new = '''    for local in candidates {
        // The site is the END of the block that LEAVES the local's scope: the
        // last block (in layout order) that mentions it. That is either the
        // instruction that moves the value out again or the destructor scope the
        // value was handed to. Appending a drop to every initializing block
        // instead would destroy the value while later blocks still read it.
        let Some(block) = mir
            .blocks
            .iter()
            .rev()
            .find(|block| {
                block.instructions.iter().any(|instruction| match instruction {
                    Instruction::Assign(place, rvalue) => {
                        place.local() == local || rvalue_reads(rvalue, local)
                    }
                    Instruction::Drop(place, _) => place.local() == local,
                    _ => false,
                })
            })
            .map(|block| block.id)
        else {
            continue;
        };
        let Some(current) = mir.blocks.get(block) else {
            continue;
        };
        let existing_len = current.instructions.len();
        if matches!(
            current.instructions.last(),
            Some(Instruction::Drop(place, _)) if place.local() == local
        ) {
            continue;
        }
        let block_ref = mir.blocks.get_mut(block).expect("block exists");
        block_ref.instructions.push(Instruction::Drop(
            Place::local_only(local),
            crate::mir::DROP_ID_UNASSIGNED,
        ));
        // A site this pass scheduled may prune itself where the path holds
        // nothing; a last-use site never can.
        mir.escape_drop_sites
            .entry(local)
            .or_default()
            .push((block, existing_len));
        let map: Vec<Option<usize>> = (0..existing_len)
            .map(Some)
            .chain(std::iter::once(Some(existing_len + 1)))
            .collect();
        mir.apply_statement_remap(&[(block, map)]);
    }'''
if text.count(old) != 1:
    print('ABORT anchor', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('ok')
