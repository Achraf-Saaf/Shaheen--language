import sys

PATH = 'src/semantic_arena.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')


def replace_once(old, new, label):
    global text
    n = text.count(old)
    if n != 1:
        print(f'ABORT {label}: {n} matches')
        sys.exit(2)
    text = text.replace(old, new)
    print(f'ok {label}')


replace_once(
    """    Function(Vec<TypeId>, TypeId),
    Future(TypeId),""",
    """    Function(Vec<TypeId>, TypeId),
    /// An `extern` callable: same shape as `Function`, but calls through it
    /// (directly or via an alias) require an `unsafe` context. Kept distinct so
    /// a safe and an unsafe callable never unify (unsafe-boundary contract).
    UnsafeFunction(Vec<TypeId>, TypeId),
    Future(TypeId),""",
    'ArenaTypeKind::UnsafeFunction',
)

replace_once(
    """                if self.struct_implements_copy_marker(sym)""",
    """                if self.struct_implements_copy_marker(*sym)""",
    'marker deref',
)

replace_once(
    """                let tid = declared
                .or_else(|| self.resolve_value_type_ast(v.value.as_deref(), scopes.as_slice()));""",
    """                let tid = declared.or_else(|| match v.value.as_deref() {
                    Some(value) => self.resolve_value_type_ast(value, scopes.as_slice()),
                    None => None,
                });""",
    'call site A',
)

replace_once(
    """    fn resolve_value_type_ast(
        &self,
        value: Option<&dyn crate::ast::Expression>,
        scopes: &[HashMap<String, TypeId>],
    ) -> Option<TypeId> {""",
    """    fn resolve_value_type_ast(
        &mut self,
        value: Option<&dyn crate::ast::Expression>,
        scopes: &[HashMap<String, TypeId>],
    ) -> Option<TypeId> {""",
    'resolve_value_type_ast &mut self',
)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('written')
