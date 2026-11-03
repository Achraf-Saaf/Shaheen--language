p = 'src/arena_to_mir.rs'
s = open(p, encoding='utf-8', newline='').read()
needle = '                let compiler_target = result_ty;'
if 'cast_debug.cast' not in s:
    assert s.count(needle) == 1, s.count(needle)
    add = needle + '''
                {
                    std::fs::write(
                        "cast_debug.cast",
                        format!(
                            "expr={:?} node_kind={:?} target={:?} target_node_kind={:?} result={:?} ty0={:?}\\n",
                            expr_id,
                            semantic.node_types.get(&expr_id),
                            target_type,
                            semantic.node_types.get(target_type),
                            result_ty,
                            semantic.types.get(0)
                        ),
                    )
                    .ok();
                }'''
    s = s.replace(needle, add)
    open(p, 'w', encoding='utf-8', newline='').write(s)
    print('patched')
else:
    print('present')
