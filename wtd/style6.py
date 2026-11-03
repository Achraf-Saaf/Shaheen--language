p = 'src/drop_elaboration.rs'
s = open(p, encoding='utf-8', newline='').read()
needle = '        self.mir_before_elaboration = Some(mir.blocks.clone());\n'
add = needle + '''        if std::env::var_os("SHAHIN_STYLE_DBG3").is_some() {
            let mut report = format!("{:#?}\\n=== POINTS ===\\n", mir);
            let mut keys: Vec<_> = self.point_states.iter().collect();
            keys.sort_by_key(|(l, _)| (l.block, l.statement));
            for (loc, st) in keys {
                report.push_str(&format!(
                    "{:?} local0={:?} local6={:?} l0fields={:?}\\n",
                    loc,
                    st.locals.get(&0),
                    st.locals.get(&6),
                    st.fields.iter().filter(|((l, _), _)| *l == 0 || *l == 6).collect::<Vec<_>>()
                ));
            }
            std::fs::write("style3.txt", report).ok();
        }
'''
if s.count('=== POINTS ===') > 0:
    print('already')
else:
    assert s.count(needle) == 1, s.count(needle)
    s = s.replace(needle, add)
    # remove the earlier debug block if present
    old = '''        if std::env::var_os("SHAHIN_STYLE_DBG3").is_some() {
            std::fs::write("style3.txt", format!("{:#?}\\n--- state ---\\n{:#?}", mir, self.point_states)).ok();
        }
'''
    s = s.replace(old, '')
    open(p, 'w', encoding='utf-8', newline='').write(s)
    print('patched')
