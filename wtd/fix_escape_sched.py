import sys

PATH = 'src/nll.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

old = '''    // Which locals already have a schedule? A local with a drop or a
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
'''
new = '''    // Which locals already have a schedule? Only a drop statement placed by
    // the last-use walk counts: `drop_records` are the consumer's schedule and
    // do not exist yet at this point, so consulting them would make the pass a
    // no-op on every function that will later receive records.
    let mut scheduled: std::collections::HashSet<LocalId> = std::collections::HashSet::new();
    for block in &mir.blocks {
        for instruction in &block.instructions {
            if let Instruction::Drop(place, _) = instruction {
                scheduled.insert(place.local());
            }
        }
    }
'''
if text.count(old) != 1:
    print('ABORT anchor', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('ok')
