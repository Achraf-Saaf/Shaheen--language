p = 'src/drop_elaboration.rs'
s = open(p, encoding='utf-8', newline='').read()
needle = '        if std::env::var_os("SHAHIN_STYLE_DBG2").is_some() {'
add = '''        if std::env::var_os("SHAHIN_STYLE_DBG3").is_some()
            && mir.name.as_deref() == Some("w_x62ax642x62fx645")
        {
            std::fs::write("style3.txt", format!("{:#?}", mir)).ok();
        }
'''
if 'SHAHIN_STYLE_DBG3' not in s:
    assert s.count(needle) == 1, s.count(needle)
    s = s.replace(needle, add + needle)
    open(p, 'w', encoding='utf-8', newline='').write(s)
    print('patched')
else:
    print('already present')
