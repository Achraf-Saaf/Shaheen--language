p = 'src/nll.rs'
s = open(p, encoding='utf-8', newline='').read()
needle = '''            if let Some((idx, _)) = last_write {'''
add = '''            if std::env::var_os("SHAHIN_ESC_DBG6").is_some() && local == 0 {
                let mut t = std::fs::read_to_string("esc6.txt").unwrap_or_default();
                t.push_str(&format!(
                    "fn={:?} block={} last_write={:?} instrs={:?}\\n",
                    mir.name, block.id, last_write.map(|(i, _)| i),
                    block.instructions.iter().map(|i| match i {
                        Instruction::Assign(p, _) => format!("A{}", p.local()),
                        Instruction::Drop(p, _) => format!("D{}", p.local()),
                        Instruction::StorageLive(l) => format!("L{}", l),
                        Instruction::StorageDead(l) => format!("S{}", l),
                        other => format!("{:?}", other).chars().take(20).collect(),
                    }).collect::<Vec<_>>()
                ));
                std::fs::write("esc6.txt", t).ok();
            }
''' + needle
if 'SHAHIN_ESC_DBG6' not in s:
    assert s.count(needle) == 1, s.count(needle)
    s = s.replace(needle, add)
    open(p, 'w', encoding='utf-8', newline='').write(s)
    print('patched')
else:
    print('present')
