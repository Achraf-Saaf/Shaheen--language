p = 'src/arena_to_mir.rs'
s = open(p, encoding='utf-8', newline='').read()
old = '        std::fs::write("cast_debug.ll", &ir).unwrap();'
new = ('        let scopes = semantic.ast_local_type_scopes.clone();\n'
       '        std::fs::write("cast_debug.scopes", format!("{:?}", scopes)).unwrap();\n')
line = '    fn unsafe_integer_pointer_cast_survives_arena_mir_and_llvm_lowering() {'
i = s.find(line)
j = s.find(old, i)
print('first', s.find(old), 'in-test', j)
if j > 0 and j < i + 3000:
    s = s[:j] + new + s[j + len(old):]
    open(p, 'w', encoding='utf-8', newline='').write(s)
    print('patched in-test')
else:
    print('not in test range')
