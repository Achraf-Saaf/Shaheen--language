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
    """    pub fn shahin_type_to_type_id(&mut self, ty: &ShahinType) -> TypeId {
        let kind = match ty {
            ShahinType::Number => ArenaTypeKind::Number,""",
    """    pub fn shahin_type_to_type_id(&mut self, ty: &ShahinType) -> TypeId {
        let kind = match ty {
            ShahinType::Number => ArenaTypeKind::Number,""",
    'anchor check',
)

old_fn = """            ShahinType::Function(params, ret) => {
                let param_ids: Vec<TypeId> = params
                    .iter()
                    .map(|p| self.shahin_type_to_type_id(p))
                    .collect();
                let ret_id = self.shahin_type_to_type_id(ret);
                ArenaTypeKind::Function(param_ids, ret_id)
            }
            ShahinType::Future(inner) => ArenaTypeKind::Future(self.shahin_type_to_type_id(inner)),"""
new_fn = """            ShahinType::Function(params, ret) => {
                let param_ids: Vec<TypeId> = params
                    .iter()
                    .map(|p| self.shahin_type_to_type_id(p))
                    .collect();
                let ret_id = self.shahin_type_to_type_id(ret);
                ArenaTypeKind::Function(param_ids, ret_id)
            }
            ShahinType::UnsafeFunction(params, ret) => {
                let param_ids: Vec<TypeId> = params
                    .iter()
                    .map(|p| self.shahin_type_to_type_id(p))
                    .collect();
                let ret_id = self.shahin_type_to_type_id(ret);
                ArenaTypeKind::UnsafeFunction(param_ids, ret_id)
            }
            ShahinType::Future(inner) => ArenaTypeKind::Future(self.shahin_type_to_type_id(inner)),"""
replace_once(old_fn, new_fn, 'shahin_type_to_type_id UnsafeFunction')

replace_once(
    """            Node::StructFieldValue { value, .. } => out.push(*value),
        }
        out
    }""",
    """            Node::StructFieldValue { value, .. } => out.push(*value),
            // `غير_آمن { ... }` wraps a body the carrier lowers transparently.
            Node::UnsafeBlockStatement { body, .. } => out.push(*body),
            Node::CastExpression {
                expression,
                target_type,
                ..
            } => {
                out.push(*expression);
                out.push(*target_type);
            }
        }
        out
    }""",
    'arena_node_children unsafe/cast',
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
