p = 'src/nll.rs'
s = open(p, encoding='utf-8', newline='').read()
needle = '    for (local_id, local_decl) in mir.locals.iter().enumerate() {\n        if !needs_drop(&local_decl.ty, semantic) {'
if 'nll_dbg.txt' not in s:
    add = '''    if std::env::var_os("SHAHIN_NLL_DBG").is_some() {
        let mut r = String::new();
        for (l, d) in mir.locals.iter().enumerate() {
            r.push_str(&format!(
                "local {} ty={} needs_drop={} last_use={:?}\\n",
                l,
                d.ty.0,
                needs_drop(&d.ty, semantic),
                analyzer.last_use.get(&l)
            ));
        }
        r.push_str(&format!("fn={:?}\\n", mir.name));
        std::fs::write("nll_dbg.txt", r).ok();
    }
''' + needle
    assert s.count(needle) == 1, s.count(needle)
    s = s.replace(needle, add)
    open(p, 'w', encoding='utf-8', newline='').write(s)
    print('patched')
else:
    print('present')
