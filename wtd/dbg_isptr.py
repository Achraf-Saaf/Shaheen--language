p = 'src/semantic_arena.rs'
s = open(p, encoding='utf-8', newline='').read()
anchor = '                    // The raw text is what the program wrote; a normalization\n'
add = '''                    std::fs::write(
                        "cast_isptr.txt",
                        format!(
                            "text={:?} starts_ptr={} resolve={:?}",
                            text,
                            text.trim().starts_with(POINTER_KEYWORD),
                            self.resolve_named_type(*name, Some(&self.pool))
                        ),
                    )
                    .ok();
'''
assert s.count(anchor) == 1
s = s.replace(anchor, add + anchor)
open(p, 'w', encoding='utf-8', newline='').write(s)
print('patched')
