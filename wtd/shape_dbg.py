p = 'src/nll.rs'
s = open(p, encoding='utf-8', newline='').read()
needle = '''    let mut insertions: Vec<Insertion> = Vec::new();
    for block in &mir.blocks {'''
if 'shape_dbg.txt' not in s:
    add = '''    if std::env::var_os("SHAHIN_ESC_DBG").is_some() {
        let mut t = format!("fn={:?}\\n{:#?}\\n", mir.name, mir.blocks);
        t.push_str(&format!("param_count={} locals={}\\n", mir.param_count, mir.locals.len()));
        std::fs::write("shape_dbg.txt", t).ok();
    }
''' + needle
    assert s.count(needle) == 1, s.count(needle)
    s = s.replace(needle, add)
    open(p, 'w', encoding='utf-8', newline='').write(s)
    print('patched')
else:
    print('present')
