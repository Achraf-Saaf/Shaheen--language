p = 'src/nll.rs'
s = open(p, encoding='utf-8', newline='').read()
needle = '            if let Some(index) = dead_idx {\n                insertions.push(Insertion {'
if 'esc_dbg.txt' not in s:
    add = needle + '''
                if std::env::var_os("SHAHIN_ESC_DBG").is_some() {
                    let mut t = std::fs::read_to_string("esc_dbg.txt").unwrap_or_default();
                    t.push_str(&format!(
                        "fn={:?} local={} block={} idx={}\\n",
                        mir.name, local, block.id, index
                    ));
                    std::fs::write("esc_dbg.txt", t).ok();
                }'''
    assert s.count(needle) == 1, s.count(needle)
    s = s.replace(needle, add)
    open(p, 'w', encoding='utf-8', newline='').write(s)
    print('patched')
else:
    print('present')
