p = 'src/arena_to_mir.rs'
s = open(p, encoding='utf-8', newline='').read()
needle = 'std::fs::write("cast_debug.mir", &dbg).unwrap();'
if needle not in s:
    anchor = '''            .expect("cast MIR should lower to LLVM IR");
'''
    add = anchor + '''        std::fs::write("cast_debug.ll", &ir).unwrap();
        let mut dbg = String::new();
        for f in &functions {
            for l in &f.locals {
                dbg += &format!("local {:?} ty={} shahin={:?}\\n", l.name, l.ty.0, semantic.type_id_to_shahin_type_opt(l.ty));
            }
            for b in &f.blocks {
                for i in &b.instructions {
                    dbg += &format!("{:?}\\n", i);
                }
            }
        }
        std::fs::write("cast_debug.mir", &dbg).unwrap();
'''
    assert s.count(anchor) >= 1, s.count(anchor)
    s = s.replace(anchor, add, 1)
old = 'std::fs::write("cast_debug.mir", &dbg).unwrap();'
new = (old + '\n        for (i, k) in semantic.types.iter().enumerate() {\n'
       '            dbg += &format!("TYPE {} = {:?} props={:?}\\n", i, k, semantic.type_properties_of(crate::semantic_arena::TypeId(i)));\n'
       '        }\n'
       '        std::fs::write("cast_debug.types", &dbg).unwrap();')
s = s.replace(old, new, 1)
open(p, 'w', encoding='utf-8', newline='').write(s)
print('patched')
