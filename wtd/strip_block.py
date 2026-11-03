p = 'patch_arena.py'
s = open(p, encoding='utf-8').read()
marker = "PLACEHOLDER_REMOVE = None\n"
start = s.find("replace_once(\n    \"\"\"            ShahinType::Function(params, ret) => {\n                let param_ids: Vec<TypeId> =\n                    params.iter().map(|p| self.intern_shahin_type(p)).collect();\n                let ret_id = self.intern_shahin_type(ret);\n                ArenaTypeKind::Function(param_ids, ret_id)\n            }\n            ShahinType::UnsafeFunction")
end = s.find(marker)
print('start', start, 'end', end)
s = s[:start] + s[end + len(marker):]
open(p, 'w', encoding='utf-8', newline='').write(s)
print('ok')
