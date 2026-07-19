//! Semantic analysis on the arena-based AST (`Arena<Node>`).
//!
//! Phased implementation matching the spec:
//!   Phase 1: Name Resolution + Scopes
//!   Phase 2: Type Resolution
//!   Phase 3: Type Checking
//!   Phase 4: Ownership
//!   Phase 5: Const Evaluation

use std::collections::HashMap;
use crate::arena_visitor::{ArenaVisitor, WalkControl};
use crate::ast_arena::{Node, ConditionalBranch, ConditionalBranchKind, LoopKind};
use crate::intern::{Arena, InternPool, NodeId, SymbolId};
use crate::type_properties::{TypeProperties, TypePropertyMap};

// ── IDs ───────────────────────────────────────────────────────────

/// A scope ID — index into the scope table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ScopeId(pub usize);

/// A declaration ID — index into a declaration table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DeclId(pub usize);

// ── Diagnostics ───────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub message: String,
    pub node: Option<NodeId>,
}

// ── Scopes ─────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct Scope {
    pub parent: Option<ScopeId>,
    pub declarations: Vec<(SymbolId, DeclId)>,
}

// ── Declarations ───────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ArenaEnumVariantInfo {
    pub name: SymbolId,
    pub fields: Vec<(Option<SymbolId>, TypeId)>,
    pub discriminant: i64,
}

/// A type ID — index into the type table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TypeId(pub usize);

/// Type kinds supported by our semantic analyzer
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ArenaTypeKind {
    Number,
    Float,
    Int32,
    Int64,
    Float32,
    Float64,
    Boolean,
    Char,
    Byte,
    Str,
    Void,
    Function(Vec<TypeId>, TypeId),
    Future(TypeId),
    Array(TypeId),
    Pointer(TypeId),
    Ref(TypeId, bool),
    Optional(TypeId),
    Struct(SymbolId, Vec<(SymbolId, TypeId)>),
    Enum(SymbolId, Vec<ArenaEnumVariantInfo>),
    EnumVariant(SymbolId, SymbolId),
    TypeVar(usize),
    Generic(SymbolId, Vec<TypeId>),
    Send,
    Sync,
    Region(TypeId),
    Unknown,
}

#[derive(Debug, Clone)]
pub enum DeclarationKind {
    Variable,
    Constant,
    Function,
    Struct,
    Enum,
    Trait,
    TypeAlias,
    Parameter,
}

#[derive(Debug, Clone)]
pub struct Declaration {
    pub kind: DeclarationKind,
    pub name: SymbolId,
    pub node: NodeId,
    pub scope: ScopeId,
}

#[derive(Debug, Clone)]
pub struct FunctionSignature {
    pub param_types: Vec<TypeId>,
    pub return_type: TypeId,
}

// ── SemanticArena ──────────────────────────────────────────────────

pub struct SemanticArena {
    /// All scopes in the program.
    pub scopes: Vec<Scope>,
    /// All declarations in the program.
    pub declarations: Vec<Declaration>,
    /// Maps NodeId → ScopeId (every node belongs to a scope).
    pub node_scopes: HashMap<NodeId, ScopeId>,
    /// Maps NodeId → DeclId (declaration nodes).
    pub node_decls: HashMap<NodeId, DeclId>,
    /// Maps SymbolId → Vec<DeclId> (all declarations of a name).
    pub symbol_decls: HashMap<SymbolId, Vec<DeclId>>,
    /// All types in the program — indexed by TypeId!
    pub types: Vec<ArenaTypeKind>,
    /// Maps NodeId → resolved TypeId (Phase 2: Type Resolution).
    pub node_type_ids: HashMap<NodeId, TypeId>,
    /// Maps NodeId → ArenaTypeKind (direct type caching).
    pub node_types: HashMap<NodeId, ArenaTypeKind>,
    /// Errors and warnings.
    pub diagnostics: Vec<Diagnostic>,
    /// Whether analysis was successful.
    pub valid: bool,

    // ── Phase 2: Type Resolution ──────────────────────────────────
    /// Named type registry: maps type name SymbolId → TypeId
    pub named_types: HashMap<SymbolId, TypeId>,
    /// Function signature registry: maps function name SymbolId → signature
    pub function_registry: HashMap<SymbolId, FunctionSignature>,
    /// Current function's return type (for return checking)
    current_function_return: Option<TypeId>,
    /// Type parameter stack for generic instantiation
    #[allow(dead_code)]
    type_param_stack: Vec<HashMap<SymbolId, TypeId>>,

    /// Maps TypeId → Copy/Move/Drop properties for ownership.
    pub type_prop_map: TypePropertyMap,

    // Internal state during traversal
    scope_stack: Vec<ScopeId>,
    current_scope: ScopeId,
    next_type_var: usize,
    pool: Option<*const InternPool>,
}

impl SemanticArena {
    pub fn new() -> Self {
        let global_scope = ScopeId(0);
        let mut sa = SemanticArena {
            scopes: vec![Scope { parent: None, declarations: Vec::new() }],
            declarations: Vec::new(),
            node_scopes: HashMap::new(),
            node_decls: HashMap::new(),
            symbol_decls: HashMap::new(),
            node_types: HashMap::new(),
            node_type_ids: HashMap::new(),
            types: Vec::new(),
            type_prop_map: TypePropertyMap::new(),
            named_types: HashMap::new(),
            function_registry: HashMap::new(),
            diagnostics: Vec::new(),
            valid: true,
            current_function_return: None,
            type_param_stack: Vec::new(),
            scope_stack: vec![global_scope],
            current_scope: global_scope,
            next_type_var: 0,
            pool: None,
        };
        sa.register_primitive_types();
        sa
    }

    fn register_primitive_types(&mut self) {
        // Register all named primitive types so they can be looked up by name
        // We need to defer SymbolId resolution until analyze() when we have the pool.
        // For now, type_name_to_kind() handles string matching as fallback.
        let primitives: &[ArenaTypeKind] = &[
            ArenaTypeKind::Number,
            ArenaTypeKind::Int32,
            ArenaTypeKind::Float,
            ArenaTypeKind::Float32,
            ArenaTypeKind::Boolean,
            ArenaTypeKind::Str,
            ArenaTypeKind::Char,
            ArenaTypeKind::Byte,
            ArenaTypeKind::Void,
        ];
        for kind in primitives {
            self.intern_type(kind.clone());
        }
    }

    /// Allocate a TypeId for a type kind (interning)
    pub fn intern_type(&mut self, kind: ArenaTypeKind) -> TypeId {
        // Check if this exact kind already exists (simple interning)
        // For complex types like Struct, we always allocate new entries
        for (i, existing) in self.types.iter().enumerate() {
            if *existing == kind {
                return TypeId(i);
            }
        }
        let id = TypeId(self.types.len());
        let type_id = id.0;
        let props = Self::type_properties_for_kind(&kind);
        self.type_prop_map.set(type_id, props);
        self.types.push(kind);
        id
    }

    /// Determine TypeProperties for a given ArenaTypeKind.
    fn type_properties_for_kind(kind: &ArenaTypeKind) -> TypeProperties {
        match kind {
            ArenaTypeKind::Number | ArenaTypeKind::Int32 | ArenaTypeKind::Int64
            | ArenaTypeKind::Float | ArenaTypeKind::Float32 | ArenaTypeKind::Float64
            | ArenaTypeKind::Boolean | ArenaTypeKind::Char | ArenaTypeKind::Byte
            | ArenaTypeKind::Str => TypeProperties {
                is_copy: true,
                is_move: true,
                is_drop: false,
                is_zero_sized: false,
                is_trivial: true,
            },
            ArenaTypeKind::Void => TypeProperties {
                is_copy: true,
                is_move: true,
                is_drop: false,
                is_zero_sized: true,
                is_trivial: true,
            },
            ArenaTypeKind::Ref(_, _) => TypeProperties {
                is_copy: true,
                is_move: true,
                is_drop: false,
                is_zero_sized: false,
                is_trivial: false,
            },
            ArenaTypeKind::Pointer(_) => TypeProperties {
                is_copy: true,
                is_move: true,
                is_drop: false,
                is_zero_sized: false,
                is_trivial: false,
            },
            // All other types (Struct, Enum, Array, Function, etc.) are move-only
            _ => TypeProperties {
                is_copy: false,
                is_move: true,
                is_drop: true,
                is_zero_sized: false,
                is_trivial: false,
            },
        }
    }

    /// Create a fresh type variable for inference
    fn new_type_var(&mut self) -> ArenaTypeKind {
        let id = self.next_type_var;
        self.next_type_var += 1;
        ArenaTypeKind::TypeVar(id)
    }

    /// Run full analysis on an Arena<Node> AST.
    pub fn analyze(&mut self, arena: &Arena<Node>, root: NodeId, pool: &InternPool) {
        self.pool = Some(pool as *const InternPool);
        // Register primitive types with their SymbolIds now that we have the pool
        self.register_primitive_types();
        self.visit_node(arena, root);
        self.pool = None;
    }

    fn pool_str(&self, sym: SymbolId) -> &str {
        unsafe {
            if let Some(pool) = self.pool {
                (*pool).get(sym)
            } else {
                ""
            }
        }
    }

    fn push_scope(&mut self) -> ScopeId {
        let id = ScopeId(self.scopes.len());
        self.scopes.push(Scope {
            parent: Some(self.current_scope),
            declarations: Vec::new(),
        });
        self.scope_stack.push(id);
        self.current_scope = id;
        id
    }

    fn pop_scope(&mut self) {
        self.scope_stack.pop();
        self.current_scope = *self.scope_stack.last().unwrap_or(&ScopeId(0));
    }

    fn register_declaration(&mut self, kind: DeclarationKind, name: SymbolId, node: NodeId) {
        let decl_id = DeclId(self.declarations.len());
        let decl = Declaration {
            kind,
            name,
            node,
            scope: self.current_scope,
        };
        self.declarations.push(decl);
        self.node_decls.insert(node, decl_id);
        self.node_scopes.insert(node, self.current_scope);
        self.symbol_decls.entry(name).or_default().push(decl_id);
        self.scopes[self.current_scope.0].declarations.push((name, decl_id));
    }

    fn error(&mut self, msg: String, node: Option<NodeId>) {
        self.valid = false;
        self.diagnostics.push(Diagnostic { message: msg, node });
    }

    /// Retrieve the resolved type for a given AST NodeId.
    pub fn type_of(&self, node: NodeId) -> Option<TypeId> {
        self.node_type_ids.get(&node).copied()
    }

    /// Look up a symbol in the current scope chain.
    pub fn resolve(&self, name: SymbolId) -> Option<&Declaration> {
        let mut scope = Some(self.current_scope);
        while let Some(sid) = scope {
            for &(sym, did) in &self.scopes[sid.0].declarations {
                if sym == name {
                    return Some(&self.declarations[did.0]);
                }
            }
            scope = self.scopes[sid.0].parent;
        }
        None
    }

    /// Resolve a type name string to ArenaTypeKind.
    fn type_name_to_kind(name: &str) -> ArenaTypeKind {
        match name {
            "عدد" | "Number" | "Int64" | "i64" => ArenaTypeKind::Number,
            "Int32" | "i32" => ArenaTypeKind::Int32,
            "عدد_عشري" | "Float" | "Float64" | "f64" => ArenaTypeKind::Float,
            "Float32" | "f32" => ArenaTypeKind::Float32,
            "منطق" | "Bool" | "Boolean" => ArenaTypeKind::Boolean,
            "نص" | "Str" | "String" => ArenaTypeKind::Str,
            "حرف" | "Char" => ArenaTypeKind::Char,
            "بايت" | "Byte" => ArenaTypeKind::Byte,
            "فارغ" | "Void" | "()" => ArenaTypeKind::Void,
            _ => ArenaTypeKind::Unknown,
        }
    }

    /// Look up a named type in the registry. Falls back to type_name_to_kind.
    fn resolve_named_type(&self, name: SymbolId, pool: Option<&InternPool>) -> ArenaTypeKind {
        if let Some(&tid) = self.named_types.get(&name) {
            if let Some(ty) = self.types.get(tid.0) {
                return ty.clone();
            }
        }
        // Fall back to string-based resolution
        if let Some(p) = pool {
            let name_str = p.get(name);
            Self::type_name_to_kind(name_str)
        } else {
            ArenaTypeKind::Unknown
        }
    }

    /// Look up a type by its registered name and return TypeId
    #[allow(dead_code)]
    fn lookup_type_id(&self, name: SymbolId) -> Option<TypeId> {
        self.named_types.get(&name).copied()
    }

    // ── Type Compatibility (Phase 3) ──────────────────────────────

    /// Check if two types are compatible for assignment/operation.
    /// Returns true if compatible, false if mismatch (also records error).
    fn check_type_compatible(&mut self, expected: &ArenaTypeKind, actual: &ArenaTypeKind, node: Option<NodeId>) -> bool {
        if *expected == ArenaTypeKind::Unknown || *actual == ArenaTypeKind::Unknown {
            return true; // Unknown is compatible with everything
        }
        if *expected == *actual {
            return true;
        }
        // Numeric compatibility: allow implicit conversion between numeric types
        if expected.is_numeric() && actual.is_numeric() {
            return true;
        }
        self.error(format!(
            "عدم تطابق النوع: توقع {:?} ولكن وجد {:?}",
            expected, actual
        ), node);
        false
    }

    /// Check that a condition expression is boolean
    fn check_condition_boolean(&mut self, cond_type: &ArenaTypeKind, node: Option<NodeId>) {
        if *cond_type != ArenaTypeKind::Boolean && *cond_type != ArenaTypeKind::Unknown {
            self.error(format!(
                "الشرط يجب أن يكون منطقياً (Boolean)، ولكن النوع هو {:?}",
                cond_type
            ), node);
        }
    }
}

impl Default for SemanticArena {
    fn default() -> Self {
        Self::new()
    }
}

// ── ArenaTypeKind helpers ─────────────────────────────────────────

impl ArenaTypeKind {
    fn is_numeric(&self) -> bool {
        matches!(self, ArenaTypeKind::Number | ArenaTypeKind::Int32 | ArenaTypeKind::Int64
                      | ArenaTypeKind::Float | ArenaTypeKind::Float32 | ArenaTypeKind::Float64
                      | ArenaTypeKind::Byte | ArenaTypeKind::Char)
    }

    fn result_type_for_operator(&self, other: &ArenaTypeKind, operator: &str) -> ArenaTypeKind {
        match operator {
            "+" | "-" | "*" | "/" | "%" => {
                if self.is_numeric() && other.is_numeric() {
                    // Promote to the wider type
                    if *self == ArenaTypeKind::Float || *other == ArenaTypeKind::Float
                        || *self == ArenaTypeKind::Float64 || *other == ArenaTypeKind::Float64 {
                        return ArenaTypeKind::Float;
                    }
                    ArenaTypeKind::Number
                } else {
                    ArenaTypeKind::Unknown
                }
            }
            "==" | "!=" | "<" | ">" | "<=" | ">=" => ArenaTypeKind::Boolean,
            "و" | "&&" | "أو" | "||" => ArenaTypeKind::Boolean,
            _ => ArenaTypeKind::Unknown,
        }
    }
}

// ── Visitor implementation ────────────────────────────────────────

impl ArenaVisitor for SemanticArena {
    type Output = ();

    // ── Declarations ──────────────────────────────────────────────

    fn visit_program(&mut self, arena: &Arena<Node>, id: NodeId, statements: &[NodeId]) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        for &stmt in statements {
            self.visit_node(arena, stmt);
        }
        ((), WalkControl::Continue)
    }

    fn visit_function_declaration(
        &mut self, arena: &Arena<Node>, id: NodeId, name: SymbolId,
        params: &[NodeId], return_type: Option<NodeId>, body: NodeId,
        _is_public: bool, _is_async: bool, _generics: &[NodeId],
    ) -> ((), WalkControl) {
        self.register_declaration(DeclarationKind::Function, name, id);

        // Resolve parameter types
        let mut param_type_ids = Vec::new();
        for &p in params {
            self.visit_node(arena, p);
            if let Some(pid) = self.node_decls.get(&p) {
                let decl = &self.declarations[pid.0];
                if let Some(pt) = self.node_types.get(&decl.node) {
                    let tid = self.intern_type(pt.clone());
                    param_type_ids.push(tid);
                }
            }
        }

        // Resolve return type
        let ret_tid = if let Some(rt) = return_type {
            self.visit_node(arena, rt);
            let rt_kind = self.node_types.get(&rt).cloned().unwrap_or(ArenaTypeKind::Void);
            self.intern_type(rt_kind)
        } else {
            self.intern_type(ArenaTypeKind::Void)
        };

        // Register function signature
        let sig = FunctionSignature {
            param_types: param_type_ids.clone(),
            return_type: ret_tid,
        };
        self.function_registry.insert(name, sig);

        // Save and set current function return type
        let old_ret = self.current_function_return;
        self.current_function_return = Some(ret_tid);

        self.push_scope();
        for &p in params {
            self.visit_node(arena, p);
        }
        self.visit_node(arena, body);
        self.pop_scope();

        self.current_function_return = old_ret;
        ((), WalkControl::Continue)
    }

    fn visit_let_statement(
        &mut self, arena: &Arena<Node>, id: NodeId, name: SymbolId,
        value: NodeId, _mutable: bool,
    ) -> ((), WalkControl) {
        self.register_declaration(DeclarationKind::Variable, name, id);
        self.visit_node(arena, value);
        if let Some(vt) = self.node_types.get(&value) {
            self.node_types.insert(id, vt.clone());
        } else {
            self.node_types.insert(id, ArenaTypeKind::Unknown);
        }
        ((), WalkControl::Continue)
    }

    fn visit_const_statement(
        &mut self, arena: &Arena<Node>, id: NodeId, name: SymbolId,
        value: NodeId,
    ) -> ((), WalkControl) {
        self.register_declaration(DeclarationKind::Constant, name, id);
        self.visit_node(arena, value);
        if let Some(vt) = self.node_types.get(&value) {
            self.node_types.insert(id, vt.clone());
        }
        ((), WalkControl::Continue)
    }

    fn visit_struct_declaration(
        &mut self, arena: &Arena<Node>, id: NodeId, name: SymbolId,
        fields: &[NodeId], _is_public: bool, _generics: &[NodeId],
    ) -> ((), WalkControl) {
        self.register_declaration(DeclarationKind::Struct, name, id);

        // Resolve field types and build the struct type
        let mut field_types = Vec::new();
        self.push_scope();
        for &f in fields {
            self.visit_node(arena, f);
            // Get the field name and type from the struct field visitor
            if let Some(ft) = self.node_types.get(&f) {
                // Field type is already resolved by visit_struct_field
                // We need to extract the field name too
                if let Node::StructField { name: fname, .. } = arena.get(f) {
                    let ftid = self.intern_type(ft.clone());
                    field_types.push((*fname, ftid));
                }
            }
        }
        self.pop_scope();

        // Register the struct type
        let struct_type = ArenaTypeKind::Struct(name, field_types);
        let tid = self.intern_type(struct_type);
        self.named_types.insert(name, tid);

        ((), WalkControl::Continue)
    }

    fn visit_enum_declaration(
        &mut self, arena: &Arena<Node>, id: NodeId, name: SymbolId,
        variants: &[NodeId], _is_public: bool, _generics: &[NodeId],
    ) -> ((), WalkControl) {
        self.register_declaration(DeclarationKind::Enum, name, id);

        let mut variant_infos = Vec::new();
        self.push_scope();
        for &v in variants {
            self.visit_node(arena, v);
            if let Node::EnumVariant { name: vname, fields, .. } = arena.get(v) {
                let mut field_info = Vec::new();
                for &f in fields {
                    if let Some(ft) = self.node_types.get(&f) {
                        // Get the field tuple from visitor data
                if let Node::StructField { name: fname, .. } = arena.get(f) {
                            let ftid = self.intern_type(ft.clone());
                            field_info.push((Some(*fname), ftid));
                        }
                    }
                }
                // Use a simple discriminant (0, 1, 2...)
                let disc = variant_infos.len() as i64;
                variant_infos.push(ArenaEnumVariantInfo {
                    name: *vname,
                    fields: field_info,
                    discriminant: disc,
                });
            }
        }
        self.pop_scope();

        let enum_type = ArenaTypeKind::Enum(name, variant_infos);
        let tid = self.intern_type(enum_type);
        self.named_types.insert(name, tid);

        ((), WalkControl::Continue)
    }

    fn visit_trait_declaration(
        &mut self, arena: &Arena<Node>, id: NodeId, name: SymbolId,
        methods: &[NodeId], _bounds: &[NodeId], _is_public: bool,
    ) -> ((), WalkControl) {
        self.register_declaration(DeclarationKind::Trait, name, id);
        self.push_scope();
        for &m in methods { self.visit_node(arena, m); }
        self.pop_scope();
        ((), WalkControl::Continue)
    }

    fn visit_type_alias_declaration(
        &mut self, arena: &Arena<Node>, id: NodeId, name: SymbolId,
        underlying: NodeId, _is_public: bool,
    ) -> ((), WalkControl) {
        self.register_declaration(DeclarationKind::TypeAlias, name, id);
        self.visit_node(arena, underlying);
        if let Some(ut) = self.node_types.get(&underlying) {
            let tid = self.intern_type(ut.clone());
            self.named_types.insert(name, tid);
        }
        ((), WalkControl::Continue)
    }

    fn visit_function_parameter(
        &mut self, arena: &Arena<Node>, id: NodeId, name: SymbolId,
        type_annotation: Option<NodeId>, _mutable: bool,
    ) -> ((), WalkControl) {
        self.register_declaration(DeclarationKind::Parameter, name, id);
        if let Some(t) = type_annotation {
            self.visit_node(arena, t);
            let tk = self.node_types.get(&t).cloned();
            if let Some(tk) = tk {
                self.node_types.insert(id, tk);
            }
        } else {
            let tv = self.new_type_var();
            self.node_types.insert(id, tv);
        }
        ((), WalkControl::Continue)
    }

    fn visit_impl_declaration(
        &mut self, arena: &Arena<Node>, id: NodeId, type_name: NodeId,
        _trait_name: Option<NodeId>, methods: &[NodeId], _is_public: bool,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.push_scope();
        self.visit_node(arena, type_name);
        // Bind `self` to the struct type for method bodies
        let _self_type = self.node_types.get(&type_name).cloned();
        for &m in methods {
            self.visit_node(arena, m);
        }
        self.pop_scope();
        ((), WalkControl::Continue)
    }

    // ── Expression nodes ──────────────────────────────────────────

    fn visit_identifier(&mut self, _arena: &Arena<Node>, id: NodeId, name: SymbolId) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);

        if let Some(decl) = self.resolve(name) {
            if let Some(dt) = self.node_types.get(&decl.node) {
                self.node_types.insert(id, dt.clone());
            } else {
                self.node_types.insert(id, ArenaTypeKind::Unknown);
            }
        } else {
            // Check if it's a named type (for enum variants, struct names)
            if let Some(&tid) = self.named_types.get(&name) {
                if let Some(ty) = self.types.get(tid.0) {
                    self.node_types.insert(id, ty.clone());
                } else {
                    self.node_types.insert(id, ArenaTypeKind::Unknown);
                }
            } else {
                let name_str = unsafe { (*self.pool.unwrap()).get(name) };
                self.error(format!("متغير غير معرّف: {}", name_str), Some(id));
                self.node_types.insert(id, ArenaTypeKind::Unknown);
            }
        }
        ((), WalkControl::Continue)
    }

    fn visit_number_literal(&mut self, _arena: &Arena<Node>, id: NodeId, _value: i64) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.node_types.insert(id, ArenaTypeKind::Number);
        ((), WalkControl::Continue)
    }

    fn visit_float_literal(&mut self, _arena: &Arena<Node>, id: NodeId, _value: f64) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.node_types.insert(id, ArenaTypeKind::Float);
        ((), WalkControl::Continue)
    }

    fn visit_string_literal(&mut self, _arena: &Arena<Node>, id: NodeId, _value: SymbolId) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.node_types.insert(id, ArenaTypeKind::Str);
        ((), WalkControl::Continue)
    }

    fn visit_bool_literal(&mut self, _arena: &Arena<Node>, id: NodeId, _value: bool) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.node_types.insert(id, ArenaTypeKind::Boolean);
        ((), WalkControl::Continue)
    }

    fn visit_char_literal(&mut self, _arena: &Arena<Node>, id: NodeId, _value: char) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.node_types.insert(id, ArenaTypeKind::Char);
        ((), WalkControl::Continue)
    }

    fn visit_block_statement(
        &mut self, arena: &Arena<Node>, id: NodeId, statements: &[NodeId],
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        for &s in statements { self.visit_node(arena, s); }
        ((), WalkControl::Continue)
    }

    fn visit_expression_statement(
        &mut self, arena: &Arena<Node>, id: NodeId, expression: NodeId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, expression);
        if let Some(et) = self.node_types.get(&expression) {
            self.node_types.insert(id, et.clone());
        }
        ((), WalkControl::Continue)
    }

    fn visit_return_statement(
        &mut self, arena: &Arena<Node>, id: NodeId, value: Option<NodeId>,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        if let Some(v) = value {
            self.visit_node(arena, v);
            let vt = self.node_types.get(&v).cloned();
            if let Some(vt) = vt {
                self.node_types.insert(id, vt.clone());
                // Phase 3: Check return type matches function return type
                if let Some(expected_ret) = self.current_function_return {
                    let expected = self.types.get(expected_ret.0).cloned().unwrap_or(ArenaTypeKind::Unknown);
                    self.check_type_compatible(&expected, &vt, Some(id));
                }
            }
        } else {
            self.node_types.insert(id, ArenaTypeKind::Void);
            // Check void return matches function return type
            if let Some(expected_ret) = self.current_function_return {
                let expected = self.types.get(expected_ret.0).cloned().unwrap_or(ArenaTypeKind::Unknown);
                if expected != ArenaTypeKind::Void && expected != ArenaTypeKind::Unknown {
                    self.error(format!(
                        "الدالة تتوقع قيمة مرجعة من النوع {:?} ولكن تم استخدام رجع بدون قيمة",
                        expected
                    ), Some(id));
                }
            }
        }
        ((), WalkControl::Continue)
    }

    fn visit_if_statement(
        &mut self, arena: &Arena<Node>, id: NodeId, condition: NodeId,
        consequence: NodeId, alternative: Option<NodeId>,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, condition);
        // Phase 3: Check condition is boolean
        let ct = self.node_types.get(&condition).cloned();
        if let Some(ct) = ct {
            self.check_condition_boolean(&ct, Some(id));
        }
        self.push_scope();
        self.visit_node(arena, consequence);
        if let Some(a) = alternative { self.visit_node(arena, a); }
        self.pop_scope();
        ((), WalkControl::Continue)
    }

    fn visit_if_expression(
        &mut self, arena: &Arena<Node>, id: NodeId, condition: NodeId,
        consequence: NodeId, alternative: Option<NodeId>,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, condition);
        // Phase 3: Check condition is boolean
        let ct = self.node_types.get(&condition).cloned();
        if let Some(ct) = ct {
            self.check_condition_boolean(&ct, Some(id));
        }
        self.push_scope();
        self.visit_node(arena, consequence);
        if let Some(a) = alternative { self.visit_node(arena, a); }
        self.pop_scope();
        ((), WalkControl::Continue)
    }

    fn visit_match_expression(
        &mut self, arena: &Arena<Node>, id: NodeId, value: NodeId, arms: &[NodeId],
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, value);
        for &a in arms { self.visit_node(arena, a); }
        ((), WalkControl::Continue)
    }

    fn visit_match_arm(
        &mut self, arena: &Arena<Node>, id: NodeId, pattern: NodeId,
        _guard: Option<NodeId>, body: NodeId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.push_scope();
        self.visit_node(arena, pattern);
        self.visit_node(arena, body);
        self.pop_scope();
        ((), WalkControl::Continue)
    }

    fn visit_conditional_expression(
        &mut self, arena: &Arena<Node>, id: NodeId,
        discriminant: Option<NodeId>, branches: &[ConditionalBranch],
        default: Option<NodeId>,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        if let Some(d) = discriminant {
            let _ = self.visit_node(arena, d);
        }
        for branch in branches {
            match &branch.kind {
                ConditionalBranchKind::Condition(c) => {
                    let _ = self.visit_node(arena, *c);
                    // Check condition is boolean
                    let ct = self.node_types.get(c).cloned();
                    if let Some(ct) = ct {
                        self.check_condition_boolean(&ct, Some(*c));
                    }
                },
                ConditionalBranchKind::IfLet(_name, init) => { let _ = self.visit_node(arena, *init); },
                ConditionalBranchKind::Pattern(p) => { let _ = self.visit_node(arena, *p); },
                ConditionalBranchKind::SwitchValue(v) => { let _ = self.visit_node(arena, *v); },
                ConditionalBranchKind::Default => {},
            }
            self.push_scope();
            let _ = self.visit_node(arena, branch.consequence);
            self.pop_scope();
        }
        if let Some(d) = default {
            self.push_scope();
            let _ = self.visit_node(arena, d);
            self.pop_scope();
        }
        ((), WalkControl::Continue)
    }

    fn visit_loop_expression(
        &mut self, arena: &Arena<Node>, id: NodeId, kind: LoopKind,
        body: NodeId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        match kind {
            LoopKind::Loop => {},
            LoopKind::While(c) => {
                let _ = self.visit_node(arena, c);
                // Phase 3: Check condition is boolean
                let ct = self.node_types.get(&c).cloned();
                if let Some(ct) = ct {
                    self.check_condition_boolean(&ct, Some(c));
                }
            },
            LoopKind::Repeat(count) => { let _ = self.visit_node(arena, count); },
            LoopKind::For(var, iter) => {
                let _ = self.visit_node(arena, var);
                let _ = self.visit_node(arena, iter);
            },
        }
        self.push_scope();
        let _ = self.visit_node(arena, body);
        self.pop_scope();
        ((), WalkControl::Continue)
    }

    fn visit_while_statement(
        &mut self, arena: &Arena<Node>, id: NodeId, condition: NodeId, body: NodeId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, condition);
        // Phase 3: Check condition is boolean
        let ct = self.node_types.get(&condition).cloned();
        if let Some(ct) = ct {
            self.check_condition_boolean(&ct, Some(id));
        }
        self.push_scope();
        self.visit_node(arena, body);
        self.pop_scope();
        ((), WalkControl::Continue)
    }

    fn visit_for_statement(
        &mut self, arena: &Arena<Node>, id: NodeId, variable: NodeId,
        iterable: NodeId, end: NodeId, body: NodeId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.push_scope();
        // Register loop variable (implicitly defined as Number)
        if let Node::Identifier { name, .. } = arena.get(variable) {
            self.register_declaration(DeclarationKind::Variable, *name, variable);
            self.node_types.insert(variable, ArenaTypeKind::Number);
        }
        self.visit_node(arena, iterable);
        self.visit_node(arena, end);
        self.visit_node(arena, body);
        self.pop_scope();
        ((), WalkControl::Continue)
    }

    fn visit_call_expression(
        &mut self, arena: &Arena<Node>, id: NodeId, function: NodeId, arguments: &[NodeId],
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);

        // Visit the function being called (identifier or complex expression)
        self.visit_node(arena, function);

        // Visit all arguments
        for &a in arguments {
            self.visit_node(arena, a);
        }

        // Collect argument types (clone to avoid borrow conflicts)
        let arg_types: Vec<ArenaTypeKind> = arguments.iter()
            .map(|a| self.node_types.get(a).cloned().unwrap_or(ArenaTypeKind::Unknown))
            .collect();

        // Try to resolve function return type
        let func_type = self.node_types.get(&function).cloned().unwrap_or(ArenaTypeKind::Unknown);

        let return_type = match func_type {
            ArenaTypeKind::Function(_, ret_tid) => {
                self.types.get(ret_tid.0).cloned().unwrap_or(ArenaTypeKind::Unknown)
            },
            // Try to look up by function name in the registry
            _ => {
                if let Node::Identifier { name, .. } = arena.get(function) {
                    let sig = self.function_registry.get(name).cloned();
                    if let Some(sig) = sig {
                        // Phase 3: Check argument count and types
                        let expected_count = sig.param_types.len();
                        let actual_count = arguments.len();
                        if expected_count != actual_count {
                            self.error(format!(
                                "عدد المعاملات غير صحيح: توقع {} لكن وجد {}",
                                expected_count, actual_count
                            ), Some(id));
                        } else {
                            // Check each argument type against parameter type
                            for (i, &arg_id) in arguments.iter().enumerate() {
                                if let Some(&expected_tid) = sig.param_types.get(i) {
                                    let expected = self.types.get(expected_tid.0).cloned();
                                    if let (Some(expected), Some(actual)) = (expected, arg_types.get(i)) {
                                        self.check_type_compatible(&expected, actual, Some(arg_id));
                                    }
                                }
                            }
                        }
                        self.types.get(sig.return_type.0).cloned().unwrap_or(ArenaTypeKind::Unknown)
                    } else {
                        ArenaTypeKind::Unknown
                    }
                } else {
                    ArenaTypeKind::Unknown
                }
            }
        };

        self.node_types.insert(id, return_type);
        ((), WalkControl::Continue)
    }

    fn visit_infix_expression(
        &mut self, arena: &Arena<Node>, id: NodeId, left: NodeId,
        operator: SymbolId, right: NodeId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, left);
        self.visit_node(arena, right);

        let op_str = self.pool_str(operator).to_string();
        let lt = self.node_types.get(&left).cloned().unwrap_or(ArenaTypeKind::Unknown);
        let rt = self.node_types.get(&right).cloned().unwrap_or(ArenaTypeKind::Unknown);
        let lt_is_num = lt.is_numeric();
        let rt_is_num = rt.is_numeric();
        let lt_is_bool = lt == ArenaTypeKind::Boolean;
        let rt_is_bool = rt == ArenaTypeKind::Boolean;

        // Phase 3: Check type compatibility for operators
        match op_str.as_str() {
            "=" => {
                if lt != ArenaTypeKind::Unknown {
                    self.check_type_compatible(&lt, &rt, Some(id));
                }
            },
            "+" | "-" | "*" | "/" | "%" => {
                if !lt_is_num && lt != ArenaTypeKind::Unknown {
                    self.error(format!("العملية '{}' تتطلب أرقاماً وليس {:?}", op_str, lt), Some(left));
                }
                if !rt_is_num && rt != ArenaTypeKind::Unknown {
                    self.error(format!("العملية '{}' تتطلب أرقاماً وليس {:?}", op_str, rt), Some(right));
                }
            },
            "==" | "!=" | "<" | ">" | "<=" | ">=" => {
                if lt != ArenaTypeKind::Unknown && rt != ArenaTypeKind::Unknown && lt != rt {
                    if !(lt_is_num && rt_is_num) {
                        self.error(format!("لا يمكن مقارنة {:?} مع {:?}", lt, rt), Some(id));
                    }
                }
            },
            "و" | "&&" | "أو" | "||" => {
                if !lt_is_bool && lt != ArenaTypeKind::Unknown {
                    self.error(format!("العملية '{}' تتطلب قيماً منطقية وليس {:?}", op_str, lt), Some(left));
                }
                if !rt_is_bool && rt != ArenaTypeKind::Unknown {
                    self.error(format!("العملية '{}' تتطلب قيماً منطقية وليس {:?}", op_str, rt), Some(right));
                }
            },
            _ => {},
        }

        // Determine result type
        let result = lt.result_type_for_operator(&rt, &op_str);
        if result != ArenaTypeKind::Unknown {
            self.node_types.insert(id, result);
        } else if lt != ArenaTypeKind::Unknown {
            self.node_types.insert(id, lt);
        } else {
            self.node_types.insert(id, rt);
        }

        ((), WalkControl::Continue)
    }

    fn visit_prefix_expression(
        &mut self, arena: &Arena<Node>, id: NodeId, operator: SymbolId, right: NodeId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, right);
        let op_str = self.pool_str(operator);
        let rt = self.node_types.get(&right).cloned().unwrap_or(ArenaTypeKind::Unknown);

        match op_str {
            "!" => {
                if rt != ArenaTypeKind::Boolean && rt != ArenaTypeKind::Unknown {
                    self.error(format!("عامل النفي (!) يتطلب قيمة منطقية وليس {:?}", rt), Some(right));
                }
                self.node_types.insert(id, ArenaTypeKind::Boolean);
            },
            "-" => {
                if rt.is_numeric() || rt == ArenaTypeKind::Unknown {
                    self.node_types.insert(id, rt);
                } else {
                    self.error(format!("عامل السالب (-) يتطلب رقماً وليس {:?}", rt), Some(right));
                    self.node_types.insert(id, ArenaTypeKind::Unknown);
                }
            },
            _ => {
                self.node_types.insert(id, rt);
            }
        }
        ((), WalkControl::Continue)
    }

    fn visit_field_access(
        &mut self, arena: &Arena<Node>, id: NodeId, object: NodeId, field: SymbolId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, object);

        let obj_type = self.node_types.get(&object).cloned().unwrap_or(ArenaTypeKind::Unknown);
        let field_type = match &obj_type {
            ArenaTypeKind::Struct(_sname, fields) => {
                fields.iter().find(|(fn_, _)| *fn_ == field)
                    .and_then(|(_, tid)| self.types.get(tid.0).cloned())
                    .unwrap_or(ArenaTypeKind::Unknown)
            },
            _ => ArenaTypeKind::Unknown,
        };
        self.node_types.insert(id, field_type);
        ((), WalkControl::Continue)
    }

    fn visit_method_call(
        &mut self, arena: &Arena<Node>, id: NodeId, object: NodeId, _method: SymbolId,
        arguments: &[NodeId],
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, object);
        for &a in arguments { self.visit_node(arena, a); }
        self.node_types.insert(id, ArenaTypeKind::Unknown);
        ((), WalkControl::Continue)
    }

    fn visit_struct_field_value(
        &mut self, arena: &Arena<Node>, id: NodeId, _name: SymbolId, value: NodeId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, value);
        let vt = self.node_types.get(&value).cloned().unwrap_or(ArenaTypeKind::Unknown);
        self.node_types.insert(id, vt);
        ((), WalkControl::Continue)
    }

    fn visit_reference_expression(
        &mut self, arena: &Arena<Node>, id: NodeId, target: NodeId, _mutable: bool,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, target);
        let tt = self.node_types.get(&target).cloned().unwrap_or(ArenaTypeKind::Unknown);
        let tid = self.intern_type(tt);
        self.node_types.insert(id, ArenaTypeKind::Ref(tid, _mutable));
        ((), WalkControl::Continue)
    }

    fn visit_dereference_expression(
        &mut self, arena: &Arena<Node>, id: NodeId, target: NodeId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, target);
        let tt = self.node_types.get(&target).cloned().unwrap_or(ArenaTypeKind::Unknown);
        let inner = match tt {
            ArenaTypeKind::Ref(tid, _) => self.types.get(tid.0).cloned().unwrap_or(ArenaTypeKind::Unknown),
            ArenaTypeKind::Pointer(tid) => self.types.get(tid.0).cloned().unwrap_or(ArenaTypeKind::Unknown),
            _ => ArenaTypeKind::Unknown,
        };
        self.node_types.insert(id, inner);
        ((), WalkControl::Continue)
    }

    fn visit_extern_statement(
        &mut self, arena: &Arena<Node>, id: NodeId, name: SymbolId,
        params: &[NodeId], return_type: Option<NodeId>,
    ) -> ((), WalkControl) {
        self.register_declaration(DeclarationKind::Function, name, id);
        self.push_scope();
        let mut param_type_ids = Vec::new();
        for &p in params {
            self.visit_node(arena, p);
            if let Some(pt) = self.node_types.get(&p) {
                param_type_ids.push(self.intern_type(pt.clone()));
            }
        }
        let ret_tid = if let Some(rt) = return_type {
            self.visit_node(arena, rt);
            let rk = self.node_types.get(&rt).cloned().unwrap_or(ArenaTypeKind::Void);
            self.intern_type(rk)
        } else {
            self.intern_type(ArenaTypeKind::Void)
        };
        self.function_registry.insert(name, FunctionSignature {
            param_types: param_type_ids,
            return_type: ret_tid,
        });
        self.pop_scope();
        ((), WalkControl::Continue)
    }

    fn visit_import_statement(
        &mut self, _arena: &Arena<Node>, id: NodeId,
        _module_path: &[SymbolId], _alias: Option<SymbolId>,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        ((), WalkControl::Continue)
    }

    fn visit_struct_literal(
        &mut self, arena: &Arena<Node>, id: NodeId, name: SymbolId, fields: &[NodeId],
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);

        // Extract (field_name, field_value_node) from StructFieldValue nodes
        let field_entries: Vec<(SymbolId, NodeId)> = fields.iter().map(|&fid| {
            if let Node::StructFieldValue { name: fname, value, .. } = arena.get(fid) {
                (*fname, *value)
            } else {
                // Should not happen, but fallback
                (SymbolId(usize::MAX), fid)
            }
        }).collect();

        // Visit all field values
        for &(_, fval) in &field_entries {
            self.visit_node(arena, fval);
        }

        // Collect field value types
        let field_value_types: Vec<(SymbolId, NodeId, ArenaTypeKind)> = field_entries.iter()
            .map(|&(fname, fval)| {
                let ftype = self.node_types.get(&fval).cloned().unwrap_or(ArenaTypeKind::Unknown);
                (fname, fval, ftype)
            }).collect();

        // Look up the struct type
        let struct_type = self.resolve_named_type(name, self.pool.map(|p| unsafe { &*p }));
        let mut field_types = Vec::new();

        match &struct_type {
            ArenaTypeKind::Struct(sname, expected_fields) => {
                // Check each field value against expected field types
                for &(fname, fval_node_id, ref val_type) in &field_value_types {
                    let found = expected_fields.iter().find(|(efn, _)| efn == &fname);
                    if let Some((_, expected_tid)) = found {
                        let expected = self.types.get(expected_tid.0).cloned();
                        if let Some(expected) = expected {
                            self.check_type_compatible(&expected, val_type, Some(fval_node_id));
                        }
                        field_types.push((fname, *expected_tid));
                    } else {
                        let fname_str = self.pool_str(fname).to_string();
                        let sname_str = self.pool_str(*sname).to_string();
                        self.error(format!(
                            "الحقل {} غير موجود في الهيكل {}",
                            fname_str, sname_str
                        ), Some(fval_node_id));
                    }
                }

                // Check for missing required fields
                let field_names: Vec<SymbolId> = field_entries.iter().map(|(fn_, _)| *fn_).collect();
                for (efn, _) in expected_fields {
                    if !field_names.contains(efn) {
                        let efn_str = self.pool_str(*efn).to_string();
                        let sname_str = self.pool_str(*sname).to_string();
                        self.error(format!(
                            "الحقل {} مطلوب في هيكل {}",
                            efn_str, sname_str
                        ), Some(id));
                    }
                }

                let resolved = ArenaTypeKind::Struct(*sname, field_types);
                self.node_types.insert(id, resolved);
            },
            _ => {
                self.node_types.insert(id, struct_type);
            }
        }

        ((), WalkControl::Continue)
    }

    fn visit_struct_field(
        &mut self, arena: &Arena<Node>, id: NodeId, _name: SymbolId,
        type_annotation: NodeId, _is_public: bool,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, type_annotation);
        let tk = self.node_types.get(&type_annotation).cloned();
        if let Some(tk) = tk {
            self.node_types.insert(id, tk);
        }
        ((), WalkControl::Continue)
    }

    fn visit_type_annotation(
        &mut self, _arena: &Arena<Node>, id: NodeId, name: SymbolId, _params: &[NodeId],
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        let pool_ref = self.pool.map(|p| unsafe { &*p });
        let kind = self.resolve_named_type(name, pool_ref);
        let _tid = self.intern_type(kind.clone());
        self.node_types.insert(id, kind);
        ((), WalkControl::Continue)
    }

    fn visit_array_literal(
        &mut self, arena: &Arena<Node>, id: NodeId, elements: &[NodeId],
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        let mut elem_type = ArenaTypeKind::Unknown;
        for &e in elements {
            self.visit_node(arena, e);
            if let Some(et) = self.node_types.get(&e) {
                if elem_type == ArenaTypeKind::Unknown {
                    elem_type = et.clone();
                } else if *et != elem_type && *et != ArenaTypeKind::Unknown {
                    self.error(format!("عناصر المصفوفة يجب أن تكون من نفس النوع (وجد {:?} و {:?})", elem_type, et), Some(e));
                }
            }
        }
        let array_type = ArenaTypeKind::Array(self.intern_type(elem_type));
        self.node_types.insert(id, array_type);
        ((), WalkControl::Continue)
    }

    fn visit_index_expression(
        &mut self, arena: &Arena<Node>, id: NodeId, left: NodeId, index: NodeId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, left);
        self.visit_node(arena, index);

        // Check index is a number
        if let Some(it) = self.node_types.get(&index) {
            if !it.is_numeric() && *it != ArenaTypeKind::Unknown {
                self.error(format!("فهرس المصفوفة يجب أن يكون رقماً وليس {:?}", it), Some(index));
            }
        }

        // Resolve element type from array type
        let elem_type = if let Some(lt) = self.node_types.get(&left) {
            match lt {
                ArenaTypeKind::Array(elem_tid) => {
                    self.types.get(elem_tid.0).cloned().unwrap_or(ArenaTypeKind::Unknown)
                },
                _ => ArenaTypeKind::Unknown,
            }
        } else {
            ArenaTypeKind::Unknown
        };
        self.node_types.insert(id, elem_type);
        ((), WalkControl::Continue)
    }

    fn visit_function_literal(
        &mut self, arena: &Arena<Node>, id: NodeId, params: &[NodeId],
        body: NodeId, _return_type: Option<NodeId>,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.push_scope();
        let mut param_types = Vec::new();
        for &p in params {
            self.visit_node(arena, p);
            if let Some(pt) = self.node_types.get(&p) {
                param_types.push(self.intern_type(pt.clone()));
            }
        }
        self.visit_node(arena, body);
        self.pop_scope();
        let body_type = self.node_types.get(&body).cloned().unwrap_or(ArenaTypeKind::Void);
        let ret_tid = self.intern_type(body_type);
        let func_type = ArenaTypeKind::Function(param_types, ret_tid);
        self.node_types.insert(id, func_type);
        ((), WalkControl::Continue)
    }

    fn visit_pattern_identifier(
        &mut self, _arena: &Arena<Node>, id: NodeId, name: SymbolId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.register_declaration(DeclarationKind::Variable, name, id);
        let tv = self.new_type_var();
        self.node_types.insert(id, tv);
        ((), WalkControl::Continue)
    }

    fn visit_pattern_wildcard(
        &mut self, _arena: &Arena<Node>, id: NodeId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        ((), WalkControl::Continue)
    }

    fn visit_enum_variant(
        &mut self, arena: &Arena<Node>, id: NodeId, _name: SymbolId, fields: &[NodeId],
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        for &f in fields {
            self.visit_node(arena, f);
        }
        ((), WalkControl::Continue)
    }

    // ── All remaining node types → just record scope ──────────────

    fn visit_default(&mut self, _arena: &Arena<Node>, id: NodeId) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        ((), WalkControl::Continue)
    }
}

// ── Tests ──────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compiler_session::CompilerSession;
use crate::source_manager::FileId;
    use crate::convert::convert_program;
    use crate::intern::SpanTable;
    use crate::lexer::Lexer;
    use crate::parser::Parser;

    fn analyze(source: &str) -> SemanticArena {
        let lexer = Lexer::new(source);
        let mut _session = CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut _session, FileId::new());
        let program = parser.parse_program();
        let mut pool = InternPool::new();
        let mut spans = SpanTable::new();
        let (arena, root) = convert_program(&program, &mut pool, &mut spans);
        let mut sa = SemanticArena::new();
        sa.analyze(&arena, root, &pool);
        sa
    }

    // ── Phase 1: Scope tests ──────────────────────────────────────

    #[test]
    fn test_semantic_arena_basic() {
        let sa = analyze("متغير س = 42");
        assert!(sa.valid, "Expected valid analysis");
        assert!(sa.scopes.len() >= 1, "Expected at least global scope");
        assert!(!sa.declarations.is_empty(), "Expected declarations");
    }

    #[test]
    fn test_semantic_arena_function_scope() {
        let sa = analyze("دالة foo() { متغير س = 1 }");
        assert!(sa.valid);
        assert_eq!(sa.scopes.len(), 2, "Expected global + function scopes");
    }

    #[test]
    fn test_semantic_arena_nested_scopes() {
        let sa = analyze("دالة foo() { إذا (صح) { متغير س = 1 } }");
        assert!(sa.valid);
        assert_eq!(sa.scopes.len(), 3, "Expected global + function + if scopes");
    }

    #[test]
    fn test_semantic_arena_declaration_count() {
        let sa = analyze("
            متغير س = 1
            متغير ص = 2
            دالة foo() -> عدد { رجع س }
        ");
        assert!(sa.valid);
        let global = &sa.scopes[0];
        assert_eq!(global.declarations.len(), 3, "Expected 3 declarations in global scope");
    }

    #[test]
    fn test_semantic_arena_symbol_resolution() {
        let sa = analyze("متغير س = 42");
        let s_id = sa.symbol_decls.keys().next().expect("Expected a symbol");
        let decls = sa.symbol_decls.get(s_id).expect("Expected declarations");
        assert_eq!(decls.len(), 1);
        let decl = &sa.declarations[decls[0].0];
        assert!(matches!(decl.kind, DeclarationKind::Variable));
    }

    // ── Phase 2: Type Resolution tests ─────────────────────────────

    #[test]
    fn test_type_resolution_number_literal() {
        let sa = analyze("متغير س = 42");
        assert!(sa.valid);
        // Find the let statement node and check its type
        for (_nid, ty) in &sa.node_types {
            if *ty == ArenaTypeKind::Number {
                return;
            }
        }
        panic!("Expected Number type to be assigned");
    }

    #[test]
    fn test_type_resolution_string_literal() {
        let sa = analyze("متغير س = \"مرحبا\"");
        assert!(sa.valid);
        let mut found_str = false;
        for (_, ty) in &sa.node_types {
            if *ty == ArenaTypeKind::Str {
                found_str = true;
                break;
            }
        }
        assert!(found_str, "Expected Str type to be assigned");
    }

    #[test]
    fn test_type_resolution_boolean_literal() {
        let sa = analyze("متغير س = صحيح");
        assert!(sa.valid);
        let mut found_bool = false;
        for (_, ty) in &sa.node_types {
            if *ty == ArenaTypeKind::Boolean {
                found_bool = true;
                break;
            }
        }
        assert!(found_bool, "Expected Boolean type to be assigned");
    }

    #[test]
    fn test_type_resolution_float_literal() {
        let sa = analyze("متغير س = 3.14");
        assert!(sa.valid);
        let mut found_float = false;
        for (_, ty) in &sa.node_types {
            if *ty == ArenaTypeKind::Float {
                found_float = true;
                break;
            }
        }
        assert!(found_float, "Expected Float type to be assigned");
    }

    #[test]
    fn test_type_resolution_infix_arithmetic() {
        let sa = analyze("متغير س = 5 + 3");
        assert!(sa.valid);
        // The result of 5 + 3 should be Number
        // Find the InfixExpression node in node_types and check it's Number
        for (_nid, ty) in &sa.node_types {
            if *ty == ArenaTypeKind::Number {
                return;
            }
        }
        panic!("Expected Number type from arithmetic");
    }

    #[test]
    fn test_type_resolution_infix_comparison() {
        let sa = analyze("متغير س = 5 > 3");
        assert!(sa.valid);
        // 5 > 3 should be Boolean
        let mut found_bool = false;
        for (_, ty) in &sa.node_types {
            if *ty == ArenaTypeKind::Boolean {
                found_bool = true;
            }
        }
        assert!(found_bool, "Expected Boolean type from comparison");
    }

    #[test]
    fn test_type_resolution_struct() {
        let sa = analyze("
            هيكل نقطة { س: عدد, ص: عدد }
            متغير ن = نقطة { س: 1, ص: 2 }
        ");
        assert!(sa.valid, "Struct analysis should succeed: {:?}", sa.diagnostics);
    }

    #[test]
    fn test_type_resolution_named_type_registry() {
        let sa = analyze("
            هيكل نقطة { س: عدد, ص: عدد }
        ");
        assert!(sa.valid);
        // Check that the struct type was registered
        assert!(!sa.named_types.is_empty(), "Expected named types to be registered");
        // We should have at least primitive types + our struct
        assert!(sa.types.len() >= 7, "Expected at least 7 types (primitives + struct)");
    }

    // ── Phase 3: Type Checking tests ───────────────────────────────

    #[test]
    fn test_type_check_undefined_variable() {
        let sa = analyze("متغير س = ص");
        assert!(!sa.valid, "Should detect undefined variable 'ص'");
        assert!(!sa.diagnostics.is_empty(), "Should have errors");
        let has_undefined = sa.diagnostics.iter().any(|d| d.message.contains("غير معرّف"));
        assert!(has_undefined, "Error should mention undefined variable");
    }

    #[test]
    fn test_type_check_return_type_mismatch() {
        // A function expecting a return but returning void (no value)
        let sa = analyze("
            دالة foo() كـ عدد {
                رجع
            }
        ");
        assert!(!sa.valid, "Should detect return type mismatch");
    }

    #[test]
    fn test_type_check_struct_field_type() {
        let sa = analyze("
            هيكل نقطة { س: عدد, ص: عدد }
            متغير ن = نقطة { س: 1, ص: \"خطأ\" }
        ");
        assert!(!sa.valid, "Should detect field type mismatch");
    }

    #[test]
    fn test_type_check_struct_missing_field() {
        let sa = analyze("
            هيكل نقطة { س: عدد, ص: عدد }
            متغير ن = نقطة { س: 1 }
        ");
        assert!(!sa.valid, "Should detect missing field");
    }

    #[test]
    fn test_type_check_boolean_condition() {
        let sa = analyze("اذا (5) { }");
        assert!(!sa.valid, "Should reject non-boolean if condition");
    }

    #[test]
    fn test_type_check_valid_boolean_condition() {
        let sa = analyze("اذا (صحيح) { }");
        assert!(sa.valid, "Should accept boolean if condition: {:?}", sa.diagnostics);
    }

    #[test]
    fn test_type_check_comparison_condition() {
        let sa = analyze("اذا (5 > 3) { }");
        assert!(sa.valid, "Should accept comparison as condition");
    }
}
