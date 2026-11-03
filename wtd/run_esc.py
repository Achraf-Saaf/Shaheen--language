p = 'src/nll.rs'
s = open(p, encoding='utf-8', newline='').read()
old = '''    for local in candidates {
        // Site: just before the `StorageDead` that ends this local's scope.'''
new = '''    if std::env::var_os("SHAHIN_ESC_DBG2").is_some() {
        std::fs::write("esc_cand.txt", format!("fn={:?} cand={:?}", mir.name, candidates)).ok();
    }
    for local in candidates {
        // Site: just before the `StorageDead` that ends this local's scope.'''
if 'SHAHIN_ESC_DBG2' not in s:
    assert s.count(old) == 1, s.count(old)
    s = s.replace(old, new)
    open(p, 'w', encoding='utf-8', newline='').write(s)
    print('patched')
else:
    print('present')
