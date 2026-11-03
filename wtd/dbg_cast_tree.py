p = 'src/arena_to_mir.rs'
s = open(p, encoding='utf-8', newline='').read()
needle = '        std::fs::write("cast_debug.ll", &ir).unwrap();'
if 'cast_debug.tree' not in s:
    add = '''        {
            let mut tree = String::new();
            for i in 0..arena.len() {
                if let Some(n) = arena.get_opt(crate::intern::NodeId(i)) {
                    tree += &format!("{} {:?}\\n", i, n);
                }
            }
            std::fs::write("cast_debug.tree", tree).ok();
        }
'''
    assert s.count(needle) == 1
    s = s.replace(needle, add + needle)
    open(p, 'w', encoding='utf-8', newline='').write(s)
    print('patched')
else:
    print('present')
