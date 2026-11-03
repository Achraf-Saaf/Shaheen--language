p = 'src/ast_to_mir.rs'
s = open(p, encoding='utf-8', newline='').read()
old = '''                                    Place::local_only(local_id),
                                    borrow_block,
                                    0,
                                    Some(call.span),
                                );'''
new = '''                                    Place::local_only(local_id),
                                    borrow_block,
                                    0,
                                    Some(&call.span),
                                );'''
assert s.count(old) == 1, s.count(old)
open(p, 'w', encoding='utf-8', newline='').write(s.replace(old, new))
print('ok')
