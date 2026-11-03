p = 'src/nll.rs'
s = open(p, encoding='utf-8', newline='').read()
needle = '''    for local in candidates {
        // Site: just before the `StorageDead` that ends this local's scope.'''
add = '''    if std::env::var_os("SHAHIN_ESC_DBG4").is_some() {
        std::fs::write(
            "esc_dbg4.txt",
            format!(
                "fn={:?} cand={:?} scheduled={:?} types={:?}\\n",
                mir.name,
                candidates,
                scheduled,
                mir.locals.iter().map(|l| l.ty.0).collect::<Vec<_>>()
            ),
        )
        .ok();
    }
''' + needle
if 'SHAHIN_ESC_DBG4' not in s:
    assert s.count(needle) == 1, s.count(needle)
    s = s.replace(needle, add)
    open(p, 'w', encoding='utf-8', newline='').write(s)
    print('patched')
else:
    print('present')
