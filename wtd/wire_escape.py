import sys

PATH = 'src/drop_elaboration.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

# 1. struct field
old = '''    /// A drop target whose field state is genuinely `MaybeInit` (conditional
    /// initialization that the scheduler cannot express).
    had_maybe_init_failure: bool,
}'''
new = '''    /// A drop target whose field state is genuinely `MaybeInit` (conditional
    /// initialization that the scheduler cannot express).
    had_maybe_init_failure: bool,
    /// Coordinates of the destruction sites the escape pass scheduled. These are
    /// prunable: a site the path never initialized is dropped there, not kept.
    escape_sites: std::collections::HashSet<Location>,
}'''
if text.count(old) != 1:
    print('ABORT field', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

old = '''            mir_before_elaboration: None,
            had_maybe_init_failure: false,
        }
    }'''
new = '''            mir_before_elaboration: None,
            had_maybe_init_failure: false,
            escape_sites: std::collections::HashSet::new(),
        }
    }'''
if text.count(old) != 1:
    print('ABORT init', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

# 2. populate before the drop walk
old = '''    fn elaborate_drops_in_mir(&mut self, mir: &mut MirFunction) {
'''
new = '''    fn elaborate_drops_in_mir(&mut self, mir: &mut MirFunction) {
        self.escape_sites = mir
            .escape_drop_sites
            .values()
            .flatten()
            .map(|&(block, statement)| Location { block, statement })
            .collect();
'''
if text.count(old) != 1:
    print('ABORT populate', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

# 3. disable the MaybeInit style for escape-scheduled sites only
old = '''        // (3) Legacy fallback: global `partially_moved_locals` for points'''
new = '''        // (2b) A site scheduled as a scope exit may hold nothing on this path:
        // the value was written inside a guarded scope that this path skipped,
        // so it is pruned here instead of being destroyed uninitialized. Last-use
        // sites never take this branch (a value that must be destroyed is
        // present there whenever it exists at all).
        if let Some(state) = self.point_states.get(&location) {
            if self.escape_sites.contains(&location)
                && state.locals.get(&local_id).copied() == Some(InitState::MaybeInit)
            {
                return DropStyle::Dead;
            }
        }

        // (3) Legacy fallback: global `partially_moved_locals` for points'''
if text.count(old) != 1:
    print('ABORT style', text.count(old))
    sys.exit(2)
text = text.replace(old, new)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('wired')
