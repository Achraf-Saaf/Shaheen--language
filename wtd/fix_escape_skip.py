import sys

PATH = 'src/nll.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

old = '''            for (later_idx, later) in block.instructions[idx + 1..].iter().enumerate() {
                    match later {
                        // The value is read: the last-use walk owns this local.
                        Instruction::Assign(_, later_rvalue) if rvalue_reads(later_rvalue, local) => break,'''
new = '''            for (later_idx, later) in block.instructions[idx + 1..].iter().enumerate() {
                    match later {
                        // The value is read: the last-use walk owns this local.
                        Instruction::Assign(_, later_rvalue) if rvalue_reads(later_rvalue, local) => break,'''

# real patch: add a guard after finding dead_idx
anchor = '''            if let Some(index) = dead_idx {
                insertions.push(Insertion {
                    block: block.id,
                    index,
                    local,
                });
            }'''
new_anchor = '''            if let Some(index) = dead_idx {
                // Just before the `StorageDead` that a scope-exit drop already
                // precedes does NOT mean the value is alive: carrier scope-exit
                // drops are commented out, so their emission order says nothing
                // and the elaboration pass already finished with them. The site
                // is only trustworthy when the last-use walk left no drop (and
                // found no use) for the local at all.
                let walk_scheduled = mir.blocks.iter().any(|b| {
                    b.instructions.iter().any(|instruction| {
                        matches!(instruction, Instruction::Drop(place, _)
                            if place.is_simple() && place.local() == local)
                    })
                });
                if !walk_scheduled {
                    insertions.push(Insertion {
                        block: block.id,
                        index,
                        local,
                    });
                }
            }'''
if text.count(anchor) != 1:
    print('ABORT anchor', text.count(anchor))
    sys.exit(2)
text = text.replace(anchor, new_anchor)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('ok')
