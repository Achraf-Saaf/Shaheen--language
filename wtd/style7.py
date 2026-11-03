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
            report.push_str(&format!("\\n=== STATIC ===\\n{:?}\\nPARTIAL {:?}\\nFIELDS {:?}\\n", self.init_states, self.partially_moved_locals, self.field_init_states));
            std::fs::write("style3.txt", report).ok();
        }
'''
assert s.count(needle) == 1, s.count(needle)
s = s.replace(needle, add)
open(p, 'w', encoding='utf-8', newline='').write(s)
print('patched')
