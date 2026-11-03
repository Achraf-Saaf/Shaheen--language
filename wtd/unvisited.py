import sys

PATH = 'src/drop_elaboration.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

# 1. Track which points the CFG walk actually reached.
old = '''    /// The MIR body as it was before this elaboration rebuilt it: the scan
    /// source for "was this field moved before that drop?" (a dominating move
    /// makes the field consumed at the drop point).'''
new = '''    /// Points no incoming edge reached during the CFG walk (destructor and
    /// cleanup scopes laid out off the entry's edges). The walk cannot say what
    /// the locals hold there: the value may already have been moved out, so a
    /// site there is destroyed CONDITIONALLY, never outright.
    unvisited_points: std::collections::HashSet<Location>,
    /// The MIR body as it was before this elaboration rebuilt it: the scan
    /// source for "was this field moved before that drop?" (a dominating move
    /// makes the field consumed at the drop point).'''
if text.count(old) != 1:
    print('ABORT field', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

old = '''            had_maybe_init_failure: false,
            escape_sites: std::collections::HashSet::new(),'''
new = '''            had_maybe_init_failure: false,
            unvisited_points: std::collections::HashSet::new(),
            escape_sites: std::collections::HashSet::new(),'''
if text.count(old) != 1:
    print('ABORT init', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

# 2. Populate it while recording the point states.
old = '''        for block in &mir.blocks {
            let Some(in_state) = block_in.get(block.id).and_then(|s| s.as_ref()) else {
                continue;
            };'''
new = '''        self.unvisited_points.clear();
        for block in &mir.blocks {
            let Some(in_state) = block_in.get(block.id).and_then(|s| s.as_ref()) else {
                // No incoming edge was ever joined into this block: record the
                // gap instead of pretending the local is absent.
                for (statement, _) in block.instructions.iter().enumerate() {
                    self.unvisited_points.insert(Location {
                        block: block.id,
                        statement,
                    });
                }
                continue;
            };'''
if text.count(old) != 1:
    print('ABORT points', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

# 3. Use the precise flag instead of "no point state".
old = '''        // (2a) A point the walk never reached (a destructor or cleanup scope
        // outside the entry's CFG walk) is not "definitely present": the value
        // may have been moved before the block runs, so an unconditional drop
        // there is unsound. The global summary is a static property of the local,
        // not a statement about this point, so the site stays conditional.
        if self.point_states.contains_key(&location) == false
            && self.drop_style(local_id) == DropStyle::Static
        {
            return DropStyle::Conditional;
        }

'''
new = ''
if text.count(old) != 1:
    print('NOTE: (2a) block not present', text.count(old))
else:
    text = text.replace(old, new)

old = '''                    // A value that is present on some paths only is destroyed
                    // conditionally: unconditional destruction would duplicate
                    // the owner's destruction on the path that moved it away.
                    InitState::MaybeInit => return DropStyle::Conditional,'''
new = '''                    // A value that is present on some paths only is destroyed
                    // conditionally: unconditional destruction would duplicate
                    // the owner's destruction on the path that moved it away.
                    InitState::MaybeInit => return DropStyle::Conditional,'''
text2 = text.replace(old, new)

# 4. Conditional for a site the CFG walk never reached.
old = '''        // (3) Legacy fallback: global `partially_moved_locals` for points'''
new = '''        // (2c) A point no edge reached during the walk: the local may already
        // be moved out there, so the destruction is conditional, never outright.
        if self.unvisited_points.contains(&location)
            && self.drop_style(local_id) == DropStyle::Static
        {
            return DropStyle::Conditional;
        }

        // (3) Legacy fallback: global `partially_moved_locals` for points'''
if text.count(old) != 1:
    print('ABORT 2c', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('ok')
