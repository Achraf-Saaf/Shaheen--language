"""Restore the missing semantic_arena.rs pieces (copy-marker authority,
borrow-fact span lookup) and keep UnsafeFunction through the TypeId bridge.

Run from the workspace root. Pure-text insertion, CRLF-preserving, UTF-8 no BOM.
"""
import sys

PATH = 'src/semantic_arena.rs'
raw = open(PATH, encoding='utf-8', newline='').read()
crlf = '\r\n' in raw
text = raw.replace('\r\n', '\n')
orig_len = len(text)


def replace_once(old, new, label):
    global text
    n = text.count(old)
    if n != 1:
        print(f'ABORT {label}: {n} matches')
        sys.exit(2)
    text = text.replace(old, new)
    print(f'ok {label}')


# 1. intern_type: compute properties before the registration transaction so a
#    newly interned struct/enum is classified with the CURRENT field state.
replace_once(
    """        let id = TypeId(self.types.len());
        let type_id = id.0;
        let props = self.type_properties_for_kind(&kind);
""",
    """        let props = self.type_properties_for_kind(&kind);
        let id = TypeId(self.types.len());
        let type_id = id.0;
""",
    'intern_type order',
)

# 2. UnsafeFunction through the ShahinType -> ArenaTypeKind bridge.
replace_once(
    """            ShahinType::Optional(inner) => {
                let inner_id = self.shahin_type_to_type_id(inner);
                ArenaTypeKind::Optional(inner_id)
            }
            ShahinType::Function(params, ret) => {
                let param_ids: Vec<TypeId> = params
                    .iter()
                    .map(|p| self.shahin_type_to_type_id(p))
                    .collect();
                let ret_id = self.shahin_type_to_type_id(ret);
                ArenaTypeKind::Function(param_ids, ret_id)
            }
""",
    """            ShahinType::Optional(inner) => {
                let inner_id = self.shahin_type_to_type_id(inner);
                ArenaTypeKind::Optional(inner_id)
            }
            ShahinType::Function(params, ret) => {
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
    'shahin_type_to_type_id UnsafeFunction',
)

replace_once(
    """            ShahinType::Function(params, ret) => {
                let param_ids: Vec<TypeId> =
                    params.iter().map(|p| self.intern_shahin_type(p)).collect();
                let ret_id = self.intern_shahin_type(ret);
                ArenaTypeKind::Function(param_ids, ret_id)
            }
""",
    """            ShahinType::Function(params, ret) => {
                let param_ids: Vec<TypeId> =
                    params.iter().map(|p| self.intern_shahin_type(p)).collect();
                let ret_id = self.intern_shahin_type(ret);
                ArenaTypeKind::Function(param_ids, ret_id)
            }
            ShahinType::UnsafeFunction(params, ret) => {
                let param_ids: Vec<TypeId> =
                    params.iter().map(|p| self.intern_shahin_type(p)).collect();
                let ret_id = self.intern_shahin_type(ret);
                ArenaTypeKind::UnsafeFunction(param_ids, ret_id)
            }
""",
    'intern_shahin_type UnsafeFunction',
)

replace_once(
    """            ArenaTypeKind::Function(param_ids, ret_id) => {
                let params: Vec<ShahinType> = param_ids
                    .iter()
                    .map(|tid| self.type_id_to_shahin_type(*tid))
                    .collect();
                let ret = self.type_id_to_shahin_type(*ret_id);
                ShahinType::Function(params, Box::new(ret))
            }
""",
    """            ArenaTypeKind::Function(param_ids, ret_id) => {
                let params: Vec<ShahinType> = param_ids
                    .iter()
                    .map(|tid| self.type_id_to_shahin_type(*tid))
                    .collect();
                let ret = self.type_id_to_shahin_type(*ret_id);
                ShahinType::Function(params, Box::new(ret))
            }
            ArenaTypeKind::UnsafeFunction(param_ids, ret_id) => {
                let params: Vec<ShahinType> = param_ids
                    .iter()
                    .map(|tid| self.type_id_to_shahin_type(*tid))
                    .collect();
                let ret = self.type_id_to_shahin_type(*ret_id);
                ShahinType::UnsafeFunction(params, Box::new(ret))
            }
""",
    'type_id_to_shahin_type UnsafeFunction',
)

# 3. Copy authority: the Struct arm must require the `نسخ_مباشر` opt-in.
replace_once(
    """            ArenaTypeKind::Struct(_, fields) => {
                if fields
                    .iter()
                    .all(|&(_, ftid)| self.type_prop_map.is_copy(ftid.0))
                {
""",
    """            ArenaTypeKind::Struct(sym, fields) => {
                if self.struct_implements_copy_marker(sym)
                    && fields
                        .iter()
                        .all(|&(_, ftid)| self.type_prop_map.is_copy(ftid.0))
                {
""",
    'Struct Copy arm',
)

# 4. Move-fact materializer sees the marker registry, so re-derive properties
#    once after the walk (a marker impl may be declared after its first use).
replace_once(
    """        self.pre_register_functions(arena, root);
        self.visit_node(arena, root);
""",
    """        self.pre_register_functions(arena, root);
        self.visit_node(arena, root);
        // ADR-OWNERSHIP-COPY-AUTHORITY-01 (Option C): every `نسخ_مباشر` impl has
        // been registered by now, so re-derive the type properties before the
        // move-fact materializer classifies a transfer as Copy or Move.
        self.refresh_type_properties();
""",
    'analyze refresh',
)

# 5. New API: marker registry, property refresh, but the marker trait is
#    provisional here; registration hooks below keep it in sync.
anchor = """    /// M5 (RES-5): record one canonical structural borrow fact.
"""
new_api = '''    // ========================================================================
    // ADR-OWNERSHIP-COPY-AUTHORITY-01 (Option C): Copy/Move authority
    // ========================================================================

    /// The opt-in Copy marker trait (spec 04_ownership.md §4.1). Only a struct
    /// that implements it can ever be classified Copy.
    pub const COPY_MARKER_TRAIT: &'static str = "\\u{646}\\u{633}\\u{62e}_\\u{645}\\u{628}\\u{627}\\u{634}\\u{631}";

    fn is_copy_marker_trait(trait_name: &str) -> bool {
        crate::trait_checker::normalize_arabic_name(trait_name) == Self::COPY_MARKER_TRAIT
    }

    /// Struct symbols that implement the opt-in Copy marker `نسخ_مباشر`.
    ///
    /// Kept separate from `trait_impls` because the arena only records impls
    /// that carry methods, while a marker impl is typically method-less. It is
    /// a registry, not an authority over type identity: it only decides whether
    /// the `Struct` Copy arm may fire.
    pub copy_marker_types: std::collections::HashSet<SymbolId>,

    /// Record (or re-assert) that `struct_name` implements `نسخ_مباشر`.
    pub fn register_copy_marker(&mut self, struct_name: &str) -> bool {
        let symbol = self.pool.intern(struct_name);
        self.copy_marker_types.insert(symbol)
    }

    /// Does the struct identified by `struct_symbol` implement `نسخ_مباشر`?
    pub fn struct_implements_copy_marker(&self, struct_symbol: SymbolId) -> bool {
        self.copy_marker_types.contains(&struct_symbol)
    }

    /// Does the struct named `struct_name` implement `نسخ_مباشر`?
    ///
    /// Accepts the *normalized* name used by the legacy semantic path and the
    /// raw declared name used by the arena: both resolve to the same symbol.
    pub fn struct_has_copy_marker(&self, struct_name: &str) -> bool {
        if self.copy_marker_types.is_empty() {
            return false;
        }
        let wanted = crate::trait_checker::normalize_arabic_name(struct_name);
        self.copy_marker_types
            .iter()
            .any(|sym| crate::trait_checker::normalize_arabic_name(self.pool.get(*sym)) == wanted)
    }

    /// Re-derive every type property from the current type table.
    ///
    /// Idempotent. Used after the analysis walk (once every marker impl is
    /// registered) and whenever a type is interned with fields whose own
    /// properties may still change.
    pub fn refresh_type_properties(&mut self) {
        let kinds: Vec<ArenaTypeKind> = self.types.clone();
        for (i, kind) in kinds.iter().enumerate() {
            let props = self.type_properties_for_kind(kind);
            self.type_prop_map.set(i, props);
        }
    }

    // ========================================================================
    // M5 (RES-5): canonical borrow-fact lookup by source span
    // ========================================================================

    /// Look up the canonical `FactId` for the structural borrow that starts at
    /// `span`.
    ///
    /// Host-for-host parity door (AO-G4): a carrier that lowers a source borrow
    /// from a span rather than from the arena node (the AST carrier) resolves
    /// its provenance here, so a borrowed *field* (`&s.x`) carries the same
    /// canonical fact a borrowed *identifier* (`&s`) does. Returns `None` when
    /// no canonical fact exists for that span — absence is never fabricated.
    pub fn borrow_fact_for_span(&self, span: SpanId) -> Option<FactId> {
        self.borrow_facts
            .iter()
            .position(|fact| fact.span == span)
            .map(FactId)
    }

'''
replace_once(anchor, new_api + anchor, 'copy authority API')

# 6. Registration hook: record a method-less marker impl too.
replace_once(
    """        self.trait_impl_typeids
            .entry(trait_name.to_string())
            .or_default()
            .insert(struct_name.to_string(), typeids);
""",
    """        self.trait_impl_typeids
            .entry(trait_name.to_string())
            .or_default()
            .insert(struct_name.to_string(), typeids);
        // ADR-OWNERSHIP-COPY-AUTHORITY-01: the marker impl is recorded even when
        // it has no methods (an empty impl block is the normal form).
        if Self::is_copy_marker_trait(trait_name) {
            self.register_copy_marker(struct_name);
            self.refresh_type_properties();
        }
""",
    'register_trait_impl_legacy hook',
)

# 7. Field for the registry.
replace_once(
    """    /// M5 (RES-5): ReferenceExpression NodeId → canonical FactId, for
""",
    """    /// ADR-OWNERSHIP-COPY-AUTHORITY-01 (Option C): struct symbols that
    /// implement the opt-in Copy marker `نسخ_مباشر`. A struct is Copy only if
    /// it is in this set AND all of its fields are Copy.
    pub copy_marker_types: std::collections::HashSet<SymbolId>,
    /// M5 (RES-5): ReferenceExpression NodeId → canonical FactId, for
""",
    'copy_marker_types field',
)

# 8. Initializer.
replace_once(
    """            borrow_facts: Vec::new(),
""",
    """            borrow_facts: Vec::new(),
            copy_marker_types: std::collections::HashSet::new(),
""",
    'copy_marker_types init',
)

print(f'chars {orig_len} -> {len(text)}')
out = text.replace('\n', '\r\n') if crlf else text
open(PATH, 'w', encoding='utf-8', newline='').write(out)
print('written', PATH, 'crlf', crlf)
