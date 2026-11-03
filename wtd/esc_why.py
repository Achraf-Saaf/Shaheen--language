import sys

PATH = 'src/drop_elaboration.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

old = '''        if self.escape_sites.contains(&location) {
            return DropStyle::Static;
        }'''
new = '''        if self.escape_sites.contains(&location) {
            if std::env::var_os("SHAHIN_ESC_WHY").is_some() {
                let mut t = std::fs::read_to_string("esc_why.txt").unwrap_or_default();
                t.push_str(&format!(
                    "local={} loc={:?} point={:?} global={:?} partial={} fields={:?}\\n",
                    local_id,
                    location,
                    self.point_states.get(&location).map(|p| p.locals.get(&local_id).copied()),
                    self.init_states.get(&local_id),
                    self.partially_moved_locals.contains(&local_id),
                    self.point_states.get(&location).map(|p| p.fields.iter().filter(|((l, _), _)| *l == local_id).collect::<Vec<_>>())
                ));
                std::fs::write("esc_why.txt", t).ok();
            }
            return DropStyle::Static;
        }'''
if text.count(old) != 1:
    print('ABORT', text.count(old))
    sys.exit(2)
text = text.replace(old, new)
out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('ok')
