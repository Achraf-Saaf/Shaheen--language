import sys

PATH = 'src/drop_elaboration.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

old = '''        // Record the "before" state at each instruction point.
        //
        // The worklist only visits blocks reachable from the entry, and in this
        // carrier the second half of a function (the blocks after the first
        // return path, e.g. a destructor or a cleanup chain) is often not laid
        // out on an edge the walk follows. Those blocks still execute and their
        // drops must be evaluated path-correctly, so the entry state is used as
        // their incoming state: a local the walk never initialized is `Uninit`
        // there, which makes the drop `Dead` (pruned) rather than an
        // unconditional destruction of a value that may already be moved out.
        for block in &mir.blocks {
            let in_state = match block_in.get(block.id).and_then(|s| s.as_ref()) {
                Some(s) => s.clone(),
                None => self.entry_state(mir),
            };
            let mut cur = in_state;'''
new = '''        // Record the "before" state at each instruction point.
        //
        // A block the worklist never reached has no point state: the drop walk
        // then falls back to the global summary instead of inventing a state for
        // a point it never analyzed.
        for block in &mir.blocks {
            let Some(in_state) = block_in.get(block.id).and_then(|s| s.as_ref()) else {
                continue;
            };
            let mut cur = in_state.clone();'''
if text.count(old) != 1:
    print('ABORT anchor', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('ok')
