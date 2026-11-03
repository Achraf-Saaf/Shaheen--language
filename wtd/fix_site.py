import sys

PATH = 'src/nll.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

old = '''        // Site: just before the `StorageDead` that ends this local's scope.
        // Carriers emit that marker in every terminating block (the exit block
        // and the return block), so each is a candidate; elaboration prunes the
        // ones whose per-point state holds nothing.
        let mut sites: Vec<(usize, usize)> = Vec::new();
        for block in &mir.blocks {
            for (idx, instruction) in block.instructions.iter().enumerate() {
                if matches!(instruction, Instruction::StorageDead(l) if *l == local) {
                    sites.push((block.id, idx));
                    break;
                }
            }
        }'''
new = '''        // Site: the END of the block that initializes the local.
        //
        // The carrier emits `StorageDead` at scope exit, but in this MIR shape
        // that marker lands in a later block/module (a destructor or the module
        // tail), not on the initialization path — and a site there would be
        // pruned by elaboration on every path, scheduling nothing. The last
        // write is the fact that cannot be wrong: the value exists from there
        // on, and the destruction belongs at the end of the block that wrote it
        // (elaboration prunes it where a path left the value moved).
        let mut sites: Vec<(usize, usize)> = Vec::new();
        for block in &mir.blocks {
            let last_write = block.instructions.iter().enumerate().rev().find(|(_, i)| {
                matches!(i, Instruction::Assign(place, _)
                    if place.local() == local && place.is_simple())
            });
            if let Some((idx, _)) = last_write {
                // Keep the drop before any storage marker that closes the block.
                let end = block.instructions[idx + 1..]
                    .iter()
                    .position(|i| matches!(i, Instruction::StorageDead(l) if *l == local))
                    .map(|offset| idx + 1 + offset)
                    .unwrap_or(block.instructions.len());
                sites.push((block.id, end));
            }
        }'''
if text.count(old) != 1:
    print('ABORT site', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('ok')
