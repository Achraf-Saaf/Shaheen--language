p = 'src/drop_elaboration.rs'
s = open(p, encoding='utf-8', newline='').read()
needle = '        // (2) Even if whole-local says Init, check whether any tracked\n'
add = '''        if std::env::var_os("SHAHIN_STYLE_DBG4").is_some() && local_id == 0 {
            std::fs::write(
                "style4.txt",
                format!(
                    "{:#?}",
                    self.point_states.get(&location).map(|s| (
                        s.locals.get(&local_id).copied(),
                        s.fields
                            .iter()
                            .filter(|((l, _), _)| *l == local_id)
                            .map(|(k, v)| (k.1, *v))
                            .collect::<Vec<_>>()
                    ))
                ),
            )
            .ok();
        }
''' + needle
if 'SHAHIN_STYLE_DBG4' not in s:
    assert s.count(needle) == 1, s.count(needle)
    s = s.replace(needle, add)
    open(p, 'w', encoding='utf-8', newline='').write(s)
    print('patched')
else:
    print('present')
