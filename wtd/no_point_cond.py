p = 'src/drop_elaboration.rs'
s = open(p, encoding='utf-8', newline='').read()
old = '''        // (2b) A site scheduled as a scope exit may hold nothing on this path:'''
new = '''        // (2a) A point the walk never reached (a destructor or cleanup scope
        // outside the entry's CFG walk) is not "definitely present": the value
        // may have been moved before the block runs, so an unconditional drop
        // there is unsound. The global summary is a static property of the local,
        // not a statement about this point, so the site stays conditional.
        if self.point_states.contains_key(&location) == false
            && self.drop_style(local_id) == DropStyle::Static
        {
            return DropStyle::Conditional;
        }

        // (2b) A site scheduled as a scope exit may hold nothing on this path:'''
assert s.count(old) == 1, s.count(old)
open(p, 'w', encoding='utf-8', newline='').write(s.replace(old, new))
print('ok')
