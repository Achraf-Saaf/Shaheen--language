p = 'src/nll.rs'
s = open(p, encoding='utf-8', newline='').read()
needle = '''    let mut scheduled: std::collections::HashSet<LocalId> = std::collections::HashSet::new();'''
add = '''    if std::env::var_os("SHAHIN_ESC_DBG3").is_some() {
        std::fs::write(
            "esc_stage.txt",
            format!("fn={:?}\\n{:#?}\\n", mir.name, mir.locals),
        )
        .ok();
        std::fs::write(
            "esc_blocks.txt",
            format!("fn={:?}\\n{:#?}\\n", mir.name, mir.blocks),
        )
        .ok();
    }
''' + needle
if 'SHAHIN_ESC_DBG3' not in s:
    assert s.count(needle) == 1, s.count(needle)
    s = s.replace(needle, add)
    open(p, 'w', encoding='utf-8', newline='').write(s)
    print('patched')
else:
    print('present')
