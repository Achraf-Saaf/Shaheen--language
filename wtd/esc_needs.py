p = 'src/nll.rs'
s = open(p, encoding='utf-8', newline='').read()
old = '''        if scheduled.contains(&local) || !needs_drop(&declaration.ty, semantic) {
            continue;
        }'''
if 'needs_dbg' not in s:
    new = '''        let needs_dbg = needs_drop(&declaration.ty, semantic);
        if std::env::var_os("SHAHIN_ESC_DBG").is_some() {
            let mut t = std::fs::read_to_string("shape_dbg.txt").unwrap_or_default();
            t.push_str(&format!(
                "fn={:?} local={} ty={} needs={} scheduled={}\\n",
                mir.name,
                local,
                declaration.ty.0,
                needs_dbg,
                scheduled.contains(&local)
            ));
            std::fs::write("shape_dbg.txt", t).ok();
        }
        if scheduled.contains(&local) || !needs_dbg {
            continue;
        }'''
    assert s.count(old) == 1, s.count(old)
    s = s.replace(old, new)
    open(p, 'w', encoding='utf-8', newline='').write(s)
    print('patched')
else:
    print('present')
