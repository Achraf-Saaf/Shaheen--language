import sys

PATH = 'src/nll.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

old = '''            block.instructions.insert(
                idx,
                Instruction::Drop(Place::local_only(local), crate::mir::DROP_ID_UNASSIGNED),
            );
            let map: Vec<Option<usize>> = (0..existing_len)
                .map(|original| Some(if original >= idx { original + 1 } else { original }))
                .chain(std::iter::once(Some(existing_len + 1)))
                .collect();
            mir.apply_statement_remap(&[(block_id, map)]);'''
new = '''            block.instructions.insert(
                idx,
                Instruction::Drop(Place::local_only(local), crate::mir::DROP_ID_UNASSIGNED),
            );
            // Mark the site as one THIS pass scheduled: it may prune itself on
            // a path that did not initialize the value, which is exactly what
            // elaboration does with an ambiguous point.
            let inserted_at = idx;
            if let Some(note) = mir.escape_drop_sites.get_mut(&local) {
                note.push((block_id, inserted_at));
            } else {
                mir.escape_drop_sites
                    .insert(local, vec![(block_id, inserted_at)]);
            }
            let map: Vec<Option<usize>> = (0..existing_len)
                .map(|original| Some(if original >= idx { original + 1 } else { original }))
                .chain(std::iter::once(Some(existing_len + 1)))
                .collect();
            mir.apply_statement_remap(&[(block_id, map)]);'''
if text.count(old) != 1:
    print('ABORT anchor', text.count(old))
    sys.exit(2)
text = text.replace(old, new)
out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('ok nll')
