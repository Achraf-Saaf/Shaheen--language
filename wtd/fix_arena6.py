import sys
import re

PATH = 'src/semantic_arena.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')

start = text.find('    /// Pointee type of a reference target that the value walker did not type')
end = text.find('    fn visit_method_call(\n        &mut self,', start)
if start < 0 or end < 0:
    print('ABORT: block not found', start, end)
    sys.exit(2)
block = text[start:end]
text = text[:start] + text[end:]

# Re-target the moved helpers to &self on SemanticArena and place them next to
# the Copy-authority helpers, before the borrow-fact lookup section.
block = block.replace(
    '        let root_tid = self\n            .ast_scopes_snapshot()\n            .iter()\n            .rev()\n            .find_map(|scope| scope.get(&self.pool_str(root_symbol).to_string()).copied())?;',
    '        let root_name = self.pool.get(root_symbol).to_string();\n'
    '        let root_tid = self\n'
    '            .ast_local_type_scopes\n'
    '            .iter()\n'
    '            .rev()\n'
    '            .find_map(|scope| scope.get(&root_name).copied())?;',
)
block = block.replace(
    '        let wanted = self.pool_str(field).to_string();',
    '        let wanted = self.pool.get(field).to_string();',
)
block = block.replace(
    '                .find(|(f, _)| self.pool_str(*f) == wanted)',
    '                .find(|(f, _)| self.pool.get(*f) == wanted)',
)

anchor = '    // ========================================================================\n    // M5 (RES-5): canonical borrow-fact lookup by source span\n'
if text.count(anchor) != 1:
    print('ABORT: anchor count', text.count(anchor))
    sys.exit(2)
text = text.replace(anchor, block + anchor)

# Result of the AST type walker, so a projected reference can resolve its
# pointee without re-implementing the walk.
old_field = '    pub copy_marker_types: std::collections::HashSet<SymbolId>,'
if text.count(old_field) != 1:
    print('ABORT: field count', text.count(old_field))
    sys.exit(2)
text = text.replace(
    old_field,
    '    /// Result of the last legacy-AST walk: local name -> `TypeId`, one map\n'
    '    /// per live scope. Read-only input for host fact materialization.\n'
    '    pub ast_local_type_scopes: Vec<HashMap<String, TypeId>>,\n'
    '    pub copy_marker_types: std::collections::HashSet<SymbolId>,',
)

old_init = '            copy_marker_types: std::collections::HashSet::new(),'
if text.count(old_init) != 1:
    print('ABORT: init count', text.count(old_init))
    sys.exit(2)
text = text.replace(
    old_init,
    '            ast_local_type_scopes: Vec::new(),\n' + old_init,
)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('moved ok')
