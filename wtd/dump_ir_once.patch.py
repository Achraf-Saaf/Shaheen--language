p = 'src/arena_to_mir.rs'
s = open(p, encoding='utf-8', newline='').read()
old = '        let ir = crate::mir_to_ir::MirToIr::new("cast", &semantic)\n            .generate_ir(&functions)\n            .expect("cast MIR should lower to LLVM IR");\n'
new = ('        let ir = crate::mir_to_ir::MirToIr::new("cast", &semantic)\n'
       '            .generate_ir(&functions)\n'
       '            .expect("cast MIR should lower to LLVM IR");\n'
       '        std::fs::write("cast_debug.ll", &ir).unwrap();\n')
assert s.count(old) == 1, s.count(old)
open(p, 'w', encoding='utf-8', newline='').write(s.replace(old, new))
print('patched')
