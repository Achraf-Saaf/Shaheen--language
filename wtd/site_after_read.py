import sys

PATH = 'src/nll.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

start = '    for local in candidates {\n        // The site is the END of the block that LEAVES the local\'s scope: the\n'
end = '/// A plain `dest = source` copy/move (no aggregate rebuild, no arithmetic).'
s = text.find(start)
e = text.find(end, s)
if s < 0 or e < 0:
    print('ABORT bounds', s, e)
    sys.exit(2)

new = '''    for local in candidates {
        // Site: the END of the last block (in layout order) that reads the value.
        //
        // That block consumes the value: the read is where it is still live, and
        // the destruction belongs immediately after it. Using a block that only
        // writes the value would destroy it while a later block still reads it.
        // "After the last read" is exactly the address the last-use walk would
        // have chosen — it simply did not reach this path.
        let read_blocks: Vec<usize> = mir
            .blocks
            .iter()
            .filter(|block| {
                block.instructions.iter().any(|instruction| match instruction {
                    Instruction::Assign(place, rvalue) => {
                        place.local() != local && rvalue_reads(rvalue, local)
                    }
                    _ => false,
                })
            })
            .map(|block| block.id)
            .collect();
        let last_block_mentioning = mir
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
            .map(|block| block.id);
        // A value that is written but never read is destroyed at the end of the
        // block that leaves its scope.
        let target = read_blocks
            .iter()
            .copied()
            .max()
            .or(last_block_mentioning);
        let Some(block) = target else {
            continue;
        };

        // Within that block the site is the first statement after the last read.
        let Some(current) = mir.blocks.get(block) else {
            continue;
        };
        let after_last_read = current
            .instructions
            .iter()
            .enumerate()
            .filter(|(_, instruction)| match instruction {
                Instruction::Assign(place, rvalue) => {
                    place.local() != local && rvalue_reads(rvalue, local)
                }
                _ => false,
            })
            .map(|(idx, _)| idx + 1)
            .max();
        let existing_len = current.instructions.len();
        let idx = after_last_read.unwrap_or(existing_len);
        if current
            .instructions
            .iter()
            .any(|instruction| matches!(instruction, Instruction::Drop(place, _) if place.local() == local))
        {
            continue;
        }
        let block_ref = mir.blocks.get_mut(block).expect("block exists");
        block_ref.instructions.insert(
            idx,
            Instruction::Drop(Place::local_only(local), crate::mir::DROP_ID_UNASSIGNED),
        );
        // A site this pass scheduled may prune itself where the path holds
        // nothing; a last-use site never can.
        mir.escape_drop_sites
            .entry(local)
            .or_default()
            .push((block, idx));
        let map: Vec<Option<usize>> = (0..existing_len)
            .map(|original| Some(if original >= idx { original + 1 } else { original }))
            .chain(std::iter::once(Some(existing_len + 1)))
            .collect();
        mir.apply_statement_remap(&[(block, map)]);
    }
}

'''
text = text[:s] + new + text[e:]
out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('ok')
