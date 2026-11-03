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


# 1. ArenaTypeKind: UnsafeFunction preserves the calling-safety bit.
replace_once(
    """    Function(Vec<TypeId>, TypeId),
    Future(TypeId),""",
    """    Function(Vec<TypeId>, TypeId),
    /// An `extern` callable: same shape as `Function`, but calls through it
    /// (directly or via an alias) require an `unsafe` context. Kept distinct so
    /// a safe and an unsafe callable never unify (AO unsafe-boundary evidence).
    UnsafeFunction(Vec<TypeId>, TypeId),
    Future(TypeId),""",
    'ArenaTypeKind::UnsafeFunction',
)

# 2. struct_implements_copy_marker takes the SymbolId by reference (the match on
#    &ArenaTypeKind yields &SymbolId).
replace_once(
    """    pub fn struct_implements_copy_marker(&self, struct_symbol: SymbolId) -> bool {
        self.copy_marker_types.contains(&struct_symbol)
    }""",
    """    pub fn struct_implements_copy_marker(&self, struct_symbol: SymbolId) -> bool {
        self.copy_marker_types.contains(&struct_symbol)
    }""",
    'marker signature check',
)
replace_once(
    """                if self.struct_implements_copy_marker(sym)""",
    """                if self.struct_implements_copy_marker(*sym)""",
    'marker deref',
)

# 3. `shahin_type_to_type_id` must also bridge UnsafeFunction.
replace_once(
    """            ShahinType::Function(params, ret) => {
                let param_ids: Vec<TypeId> = params
                    .iter()
                    .map(|p| self.shahin_type_to_type_id(p))
                    .collect();
                let ret_id = self.shahin_type_to_type_id(ret);
                ArenaTypeKind::Function(param_ids, ret_id)
            }
""",
    """            ShahinType::Function(params, ret) => {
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
""",
    'shahin_type_to_type_id UnsafeFunction (2)',
)

# 4. The move-fact walker descends into unsafe blocks and casts, like the carrier.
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

# 5. Borrow-fact lookup resolves the source position through the span table
#    instead of requiring the exact arena SpanId.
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
    ) -> Option<TypeId> {
        let v = value?;
        let any = v.as_any();""",
    """    fn resolve_value_type_ast(
        &mut self,
        value: Option<&dyn crate::ast::Expression>,
        scopes: &[HashMap<String, TypeId>],
    ) -> Option<TypeId> {
        let v = value?;
        let any = v.as_any();""",
    'resolve_value_type_ast &mut self',
)

out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('written')
