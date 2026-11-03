import sys

PATH = 'src/nll.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

old = '''    for local in candidates {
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
        };'''
new = '''    for local in candidates {
        // The site is the END of the block that first initializes the local.
        //
        // Within that block the last statement ... [never landed]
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
            .or_else(|| {
                mir.blocks
                    .iter()
                    .find(|block| {
                        block.instructions.iter().any(|instruction| {
                            matches!(instruction, Instruction::Assign(place, _)
                                if place.local() == local)
                        })
                    })
            })
            .map(|block| block.id)
        else {
            continue;
        };'''
if text.count(old) != 1:
    print('ABORT site anchor', text.count(old))
    sys.exit(2)
text = text.replace(old, new)
out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('ok')
