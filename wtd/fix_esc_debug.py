p = 'src/nll.rs'
s = open(p, encoding='utf-8', newline='').read()
old = '''            if let Some(index) = dead_idx {
                insertions.push(Insertion {
'''
new = '''            if let Some(index) = dead_idx {
'''
assert s.count(old) == 1, s.count(old)
s = s.replace(old, new)

old2 = '''                insertions.push(Insertion {
                    block: block.id,
                    index,
                    local,
                });
            }'''
assert s.count(old2) == 1, s.count(old2)
open(p, 'w', encoding='utf-8', newline='').write(s)
print('ok')
