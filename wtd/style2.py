p = 'src/drop_elaboration.rs'
s = open(p, encoding='utf-8', newline='').read()
needle = '    fn elaborate_drops_in_mir(&mut self, mir: &mut MirFunction) {'
if 'style2.txt' not in s:
    add = needle + '''
        if std::env::var_os("SHAHIN_STYLE_DBG2").is_some() {
            let mut report = String::new();
            for block in &mir.blocks {
                for (i, instr) in block.instructions.iter().enumerate() {
                    if let Instruction::Drop(place, _) = instr {
                        let loc = Location { block: block.id, statement: i };
                        report.push_str(&format!(
                            "drop local={} proj={:?} loc={:?} point={:?} style={:?}\\n",
                            place.local(),
                            place.projection(),
                            loc,
                            self.point_states.get(&loc).map(|s| s.locals.get(&place.local()).copied()),
                            self.drop_style_at(place.local(), loc)
                        ));
                    }
                }
            }
            std::fs::write("style2.txt", report).ok();
        }
'''
    assert s.count(needle) == 1
    s = s.replace(needle, add)
    open(p, 'w', encoding='utf-8', newline='').write(s)
    print('patched')
else:
    print('present')
