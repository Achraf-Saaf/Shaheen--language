p = 'src/semantic_arena.rs'
s = open(p, encoding='utf-8', newline='').read()
old = '''            let span = call.span;
            let already = self.borrow_facts.iter().any(|fact| {
                let recorded = self.source_spans.get(fact.span);
                recorded.start_line == span.start.as_usize()
                    && recorded.file_id.0 == span.file.as_u32() as usize
            });'''
new = '''            let span = call.span;
            let already = self.borrow_facts.iter().any(|fact| {
                let recorded = self.source_spans.get(fact.span);
                recorded.start_line == span.start.as_usize()
                    && recorded.file_id.0 == span.file.as_u32() as usize
            });
            // One fact per captured name is enough (the carrier emits one
            // borrow instruction per capture and resolves the same fact).'''
assert s.count(old) == 1, s.count(old)
open(p, 'w', encoding='utf-8', newline='').write(s.replace(old, new))
print('ok')
