p = 'src/ast_to_mir.rs'
s = open(p, encoding='utf-8', newline='').read()
needle = '        let fact = borrow_span.and_then(|span| self.semantic.borrow_fact_for_source_span(span));'
if 'borrow_dbg.txt' not in s:
    add = '''        let fact = borrow_span.and_then(|span| self.semantic.borrow_fact_for_source_span(span));
        if let Some(span) = borrow_span {
            let known: Vec<(usize, usize, usize)> = self
                .semantic
                .borrow_facts
                .iter()
                .map(|f| {
                    let sp = self.semantic.source_spans.get(f.span);
                    (sp.start_line, sp.end_line, sp.file_id.0)
                })
                .collect();
            std::fs::write(
                "borrow_dbg.txt",
                format!(
                    "ask=({}, {}, {}) fact={:?} known={:?}",
                    span.start.as_usize(),
                    span.end.as_usize(),
                    span.file.as_u32(),
                    fact,
                    known
                ),
            )
            .ok();
        }'''
    assert s.count(needle) == 1
    s = s.replace(needle, add)
    open(p, 'w', encoding='utf-8', newline='').write(s)
    print('patched')
else:
    print('present')
