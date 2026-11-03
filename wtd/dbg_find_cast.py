p = 'src/arena_to_mir.rs'
s = open(p, encoding='utf-8', newline='').read()
needle = '        std::fs::write("cast_debug.ll", &ir).unwrap();'
if 'cast_debug.all' not in s:
    add = '''        {
            let mut all = String::new();
            for (n, tid) in semantic.iter_node_type_ids() {
                all += &format!("node {:?} -> {:?} kind={:?}\\n", n, tid, semantic.types.get(tid.0));
            }
            for (k, v) in semantic.node_types.iter() {
                all += &format!("ntype {:?} = {:?}\\n", k, v);
            }
            std::fs::write("cast_debug.all", all).ok();
        }
'''
    assert s.count(needle) == 1
    s = s.replace(needle, add + needle)
    open(p, 'w', encoding='utf-8', newline='').write(s)
    print('patched')
else:
    print('present')
