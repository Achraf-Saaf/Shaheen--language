p = 'src/drop_elaboration.rs'
s = open(p, encoding='utf-8', newline='').read()
needle = '        // (1) Per-point whole-local state takes precedence.\n        if let Some(state) = self.point_states.get(&location) {'
if 'style_dbg.txt' not in s:
    add = '''        if std::env::var_os("SHAHIN_STYLE_DBG").is_some() && local_id == 6 {
            std::fs::write(
                "style_dbg.txt",
                format!(
                    "local={} loc={:?} has_point={} point={:?} global={:?} partial={}",
                    local_id,
                    location,
                    self.point_states.contains_key(&location),
                    self.point_states.get(&location).map(|s| s.locals.get(&local_id).copied()),
                    self.init_states.get(&local_id),
                    self.partially_moved_locals.contains(&local_id)
                ),
            )
            .ok();
        }
''' + needle
    assert s.count(needle) == 1
    s = s.replace(needle, add)
    open(p, 'w', encoding='utf-8', newline='').write(s)
    print('patched')
else:
    print('present')
