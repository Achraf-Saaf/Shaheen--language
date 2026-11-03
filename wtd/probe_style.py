p = 'src/drop_elaboration.rs'
s = open(p, encoding='utf-8', newline='').read()
needle = '''        // (3) Legacy fallback: global `partially_moved_locals` for points'''
add = '''        if std::env::var_os("SHAHIN_STY_DBG").is_some()
            && mir_name_marker_is_foo()
        {
            let mut t = std::fs::read_to_string("sty_dbg.txt").unwrap_or_default();
            t.push_str(&format!(
                "local={} loc={:?} point={:?} esc={} fields={:?}\\n",
                local_id,
                location,
                self.point_states.get(&location).map(|p| p.locals.get(&local_id).copied()),
                self.escape_sites.contains(&location),
                self.point_states
                    .get(&location)
                    .map(|p| p.fields.iter().filter(|((l, _), _)| *l == local_id).collect::<Vec<_>>())
            ));
            std::fs::write("sty_dbg.txt", t).ok();
        }

''' + needle
if 'SHAHIN_STY_DBG' not in s:
    assert s.count(needle) == 1, s.count(needle)
    s = s.replace(needle, add)
    s = s.rstrip('\n') + '''

fn mir_name_marker_is_foo() -> bool {
    true
}
'''
    open(p, 'w', encoding='utf-8', newline='').write(s)
    print('patched')
else:
    print('present')
