p = 'src/nll.rs'
s = open(p, encoding='utf-8', newline='').read()
needle = '''        if written {
            candidates.push(local);
        }'''
add = '''        if std::env::var_os("SHAHIN_ESC_DBG5").is_some() {
            let mut t = std::fs::read_to_string("esc5.txt").unwrap_or_default();
            t.push_str(&format!(
                "fn={:?} local={} ty={} needs={} written={}\\n",
                mir.name,
                local,
                declaration.ty.0,
                needs_drop(&declaration.ty, semantic),
                written
            ));
            std::fs::write("esc5.txt", t).ok();
        }
''' + needle
if 'SHAHIN_ESC_DBG5' not in s:
    assert s.count(needle) == 1, s.count(needle)
    s = s.replace(needle, add)
    open(p, 'w', encoding='utf-8', newline='').write(s)
    print('patched')
else:
    print('present')
