p = 'src/ast_to_mir.rs'
s = open(p, encoding='utf-8', newline='').read()
needle = '    fn generate_mir(&mut self, program: &\'a Program) -> Vec<MirFunction> {'
if 'drop_dbg.txt' not in s:
    add = '''    pub fn generate_mir(&mut self, program: &'a Program) -> Vec<MirFunction> {
        if std::env::var_os("SHAHIN_DROP_DBG").is_some() {
            std::fs::write("drop_dbg_before.txt", format!("{:#?}", self.functions.len())).ok();
        }
'''
    assert s.count(needle) == 1, s.count(needle)
    s = s.replace(needle, add)
    open(p, 'w', encoding='utf-8', newline='').write(s)
    print('patched')
else:
    print('present')
