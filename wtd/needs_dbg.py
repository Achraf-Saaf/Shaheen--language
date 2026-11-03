p = 'src/nll.rs'
s = open(p, encoding='utf-8', newline='').read()
needle = '''fn needs_drop(ty: &TypeId, semantic: &crate::semantic_arena::SemanticArena) -> bool {'''
add = '''fn needs_drop_dbg(ty: &TypeId, semantic: &crate::semantic_arena::SemanticArena) -> String {
    let sh = semantic.type_id_to_shahin_type_opt(*ty);
    let reg = match &sh {
        Some(crate::semantic::ShahinType::Struct(name, _)) => {
            format!("{:?}", semantic.lookup_struct_legacy(name.as_str()))
        }
        _ => "-".to_string(),
    };
    format!("ty={} shahin={:?} reg={} needs={}\\n", ty.0, sh, reg, needs_drop(ty, semantic))
}

''' + needle
if 'needs_drop_dbg' not in s:
    assert s.count(needle) == 1, s.count(needle)
    s = s.replace(needle, add)
    old = '''        if scheduled.contains(&local) {
            continue;
        }
        if !needs_drop(&declaration.ty, semantic) {'''
    new = '''        if std::env::var_os("SHAHIN_ND_DBG").is_some() {
            let mut t = std::fs::read_to_string("nd_dbg.txt").unwrap_or_default();
            t.push_str(&needs_drop_dbg(&declaration.ty, semantic));
            std::fs::write("nd_dbg.txt", t).ok();
        }
        if scheduled.contains(&local) {
            continue;
        }
        if !needs_drop(&declaration.ty, semantic) {'''
    assert s.count(old) == 1, s.count(old)
    s = s.replace(old, new)
    open(p, 'w', encoding='utf-8', newline='').write(s)
    print('patched')
else:
    print('present')
