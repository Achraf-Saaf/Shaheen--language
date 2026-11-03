p = 'src/drop_elaboration.rs'
s = open(p, encoding='utf-8', newline='').read()
needle = '        self.mir_before_elaboration = Some(mir.blocks.clone());\n'
add = needle + '''        if std::env::var_os("SHAHIN_STYLE_DBG3").is_some() {
            std::fs::write("style3.txt", format!("{:#?}\\n--- state ---\\n{:#?}", mir, self.point_states)).ok();
        }
'''
if 'SHAHIN_STYLE_DBG3"）.is_some()' in s or s.count('SHAHIN_STYLE_DBG3') > 1:
    print('already patched', s.count('SHAHIN_STYLE_DBG3'))
else:
    assert s.count(needle) == 1, s.count(needle)
    s = s.replace(needle, add)
    open(p, 'w', encoding='utf-8', newline='').write(s)
    print('patched')
