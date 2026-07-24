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
use crate::semantic::{EnumVariantInfo, GenericParamInfo, TraitInfo, ShahinType};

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

/// TypeId-based representation of a trait method (parallel to TraitMethodInfo).
/// Populated at registration time from TraitMethodInfo's ShahinType fields.
#[derive(Debug, Clone)]
pub struct ArenaTraitMethodTypeIds {
    pub name: String,
    pub parameters: Vec<TypeId>,
    pub return_type: TypeId,
    pub has_default_impl: bool,
}

/// TypeId-based representation of a trait impl method.
/// Parallel to `(Vec<ShahinType>, ShahinType)` in the legacy trait_impls HashMap.
#[derive(Debug, Clone)]
pub struct ArenaTraitImplMethod {
    pub parameters: Vec<TypeId>,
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
    /// Struct methods registry: maps struct SymbolId → method_name → FunctionSignature.
    /// Uses TypeId internally (canonical). Legacy APIs convert ShahinType at the boundary.
    pub struct_methods: HashMap<SymbolId, HashMap<String, FunctionSignature>>,
    /// Custom destructors registry: maps type name → destructor function name.
    /// Represents a Relationship (Type → Destructor), not a simple Entity.
    custom_destructors: HashMap<String, String>,
    // ── Phase 2.5: Trait / Generic registries (legacy storage) ─────────
    /// Trait registry: maps trait name → TraitInfo.
    trait_registry: HashMap<String, TraitInfo>,
    /// Trait method TypeId registry: trait name → methods with TypeId (populated at register time).
    /// Parallel to trait_registry for TypeId consumers. Eliminates ShahinType usage at the storage layer.
    trait_method_typeids: HashMap<String, Vec<ArenaTraitMethodTypeIds>>,
    /// Trait implementation registry: trait → struct → method → (params, return).
    trait_impls: HashMap<String, HashMap<String, HashMap<String, (Vec<ShahinType>, ShahinType)>>>,
    /// TypeId-based trait implementation registry (parallel to trait_impls).
    /// Populated at registration time from ShahinType fields.
    trait_impl_typeids: HashMap<String, HashMap<String, HashMap<String, ArenaTraitImplMethod>>>,
    /// Generic struct parameter registry: struct name → params.
    generic_structs: HashMap<String, Vec<GenericParamInfo>>,
    /// Generic function parameter registry: function name → params.
    generic_functions: HashMap<String, Vec<GenericParamInfo>>,
    /// Generic enum parameter registry: enum name → params.
    generic_enums: HashMap<String, Vec<GenericParamInfo>>,
    /// Current function's return type (for return checking)
    current_function_return: Option<TypeId>,
    /// Type parameter stack for generic instantiation
    #[allow(dead_code)]
    type_param_stack: Vec<HashMap<SymbolId, TypeId>>,
    /// Tracks calls to generic functions: (fn_name, [concrete_type_names])
    pub instantiation_requests: Vec<(String, Vec<String>)>,
    /// Stores capture information for closures: NodeId → Vec<(var_name, mode_str)>
    /// Populated during SemanticArena analysis by detecting outer-scope references.
    pub closure_captures: HashMap<NodeId, Vec<(String, String)>>,

    /// Maps TypeId → Copy/Move/Drop properties for ownership.
    pub type_prop_map: TypePropertyMap,

    // Closure capture detection state
    /// When Some(scope_id), we're walking a closure body and any identifier resolving
    /// to a declaration in a scope that is NOT scope_id (i.e. ancestor scope) is a capture.
    closure_capture_boundary: Option<ScopeId>,
    /// The closure's own scope, used to distinguish captures from locals.
    closure_own_scope: Option<ScopeId>,
    /// Temporary buffer for captures being collected during a closure body walk.
    active_captures: Option<Vec<(String, String)>>,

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
            struct_methods: HashMap::new(),
            custom_destructors: HashMap::new(),
            trait_registry: HashMap::new(),
            trait_method_typeids: HashMap::new(),
            trait_impls: HashMap::new(),
            trait_impl_typeids: HashMap::new(),
            generic_structs: HashMap::new(),
            generic_functions: HashMap::new(),
            generic_enums: HashMap::new(),
            diagnostics: Vec::new(),
            valid: true,
            current_function_return: None,
            type_param_stack: Vec::new(),
            instantiation_requests: Vec::new(),
            closure_captures: HashMap::new(),
            closure_capture_boundary: None,
            closure_own_scope: None,
            active_captures: None,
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

    /// Find a TypeId by matching its ArenaTypeKind variant.
    /// Useful for looking up primitives without needing the pool or name strings.
    pub fn find_type_id_by_kind(&self, kind: &ArenaTypeKind) -> Option<TypeId> {
        self.types.iter().position(|t| t == kind).map(TypeId)
    }

    // ========================================================================
    // E0: TypeId Convenience Helpers (replaces type_context.intern_type())
    // ========================================================================

    /// Get the TypeId for a primitive type, or panic if not registered.
    fn require_kind(&self, kind: &ArenaTypeKind) -> TypeId {
        self.find_type_id_by_kind(kind)
            .unwrap_or_else(|| panic!("SemanticArena: primitive type {:?} not registered", kind))
    }

    /// عدد (Number) — equivalent to ShahinType::Number
    pub fn number_type(&self) -> TypeId { self.require_kind(&ArenaTypeKind::Number) }

    /// صحيح32 (Int32)
    pub fn int32_type(&self) -> TypeId { self.require_kind(&ArenaTypeKind::Int32) }

    /// صحيح64 (Int64)
    pub fn int64_type(&self) -> TypeId { self.require_kind(&ArenaTypeKind::Int64) }

    /// عائم (Float) — equivalent to ShahinType::Float
    pub fn float_type(&self) -> TypeId { self.require_kind(&ArenaTypeKind::Float) }

    /// عائم32 (Float32)
    pub fn float32_type(&self) -> TypeId { self.require_kind(&ArenaTypeKind::Float32) }

    /// عائم64 (Float64)
    pub fn float64_type(&self) -> TypeId { self.require_kind(&ArenaTypeKind::Float64) }

    /// منطق (Boolean) — equivalent to ShahinType::Boolean
    pub fn boolean_type(&self) -> TypeId { self.require_kind(&ArenaTypeKind::Boolean) }

    /// حرف (Char)
    pub fn char_type(&self) -> TypeId { self.require_kind(&ArenaTypeKind::Char) }

    /// بايت (Byte)
    pub fn byte_type(&self) -> TypeId { self.require_kind(&ArenaTypeKind::Byte) }

    /// نص (Str) — equivalent to ShahinType::Str
    pub fn string_type(&self) -> TypeId { self.require_kind(&ArenaTypeKind::Str) }

    /// خلاء (Void) — equivalent to ShahinType::Void
    pub fn void_type(&self) -> TypeId { self.require_kind(&ArenaTypeKind::Void) }

    /// Unknown type
    pub fn unknown_type(&self) -> TypeId { self.require_kind(&ArenaTypeKind::Unknown) }

    // E0 Composite helpers (require &mut self for interning)

    /// مرجع &T or &mut T
    pub fn ref_type(&mut self, inner: TypeId, is_mut: bool) -> TypeId {
        self.intern_type(ArenaTypeKind::Ref(inner, is_mut))
    }

    /// مصفوفة [T]
    pub fn array_type(&mut self, element: TypeId) -> TypeId {
        self.intern_type(ArenaTypeKind::Array(element))
    }

    /// مؤشر *T
    pub fn pointer_type(&mut self, inner: TypeId) -> TypeId {
        self.intern_type(ArenaTypeKind::Pointer(inner))
    }

    /// اختياري T?
    pub fn optional_type(&mut self, inner: TypeId) -> TypeId {
        self.intern_type(ArenaTypeKind::Optional(inner))
    }

    /// دالة (T1, T2) -> R
    pub fn function_type(&mut self, params: Vec<TypeId>, ret: TypeId) -> TypeId {
        self.intern_type(ArenaTypeKind::Function(params, ret))
    }

    /// مستقبل Future<T>
    pub fn future_type(&mut self, inner: TypeId) -> TypeId {
        self.intern_type(ArenaTypeKind::Future(inner))
    }

    /// ShahinType → ArenaTypeKind conversion (for E2 dynamic types)
    pub fn shahin_type_to_kind(&mut self, ty: &ShahinType, pool: &mut InternPool) -> ArenaTypeKind {
        match ty {
            ShahinType::Number => ArenaTypeKind::Number,
            ShahinType::Int32 => ArenaTypeKind::Int32,
            ShahinType::Int64 => ArenaTypeKind::Int64,
            ShahinType::Float => ArenaTypeKind::Float,
            ShahinType::Float32 => ArenaTypeKind::Float32,
            ShahinType::Float64 => ArenaTypeKind::Float64,
            ShahinType::Boolean => ArenaTypeKind::Boolean,
            ShahinType::Char => ArenaTypeKind::Char,
            ShahinType::Byte => ArenaTypeKind::Byte,
            ShahinType::Str => ArenaTypeKind::Str,
            ShahinType::Void => ArenaTypeKind::Void,
            ShahinType::Send => ArenaTypeKind::Send,
            ShahinType::Sync => ArenaTypeKind::Sync,
            ShahinType::Unknown => ArenaTypeKind::Unknown,
            ShahinType::Ref(inner, is_mut) => {
                let inner_id = self.shahin_type_to_type_id(inner, pool);
                ArenaTypeKind::Ref(inner_id, *is_mut)
            }
            ShahinType::Pointer(inner) => {
                let inner_id = self.shahin_type_to_type_id(inner, pool);
                ArenaTypeKind::Pointer(inner_id)
            }
            ShahinType::Array(inner) => {
                let inner_id = self.shahin_type_to_type_id(inner, pool);
                ArenaTypeKind::Array(inner_id)
            }
            ShahinType::Optional(inner) => {
                let inner_id = self.shahin_type_to_type_id(inner, pool);
                ArenaTypeKind::Optional(inner_id)
            }
            ShahinType::Function(params, ret) => {
                let param_ids: Vec<TypeId> = params.iter().map(|p| self.shahin_type_to_type_id(p, pool)).collect();
                let ret_id = self.shahin_type_to_type_id(ret, pool);
                ArenaTypeKind::Function(param_ids, ret_id)
            }
            ShahinType::Future(inner) => {
                let inner_id = self.shahin_type_to_type_id(inner, pool);
                ArenaTypeKind::Future(inner_id)
            }
            ShahinType::Struct(name, fields) => {
                let name_sid = pool.intern(name);
                let field_ids: Vec<(SymbolId, TypeId)> = fields.iter().map(|(field_name, field_type)| {
                    let sid = pool.intern(field_name);
                    let tid = self.shahin_type_to_type_id(field_type, pool);
                    (sid, tid)
                }).collect();
                ArenaTypeKind::Struct(name_sid, field_ids)
            }
            ShahinType::Enum(name, variants) => {
                let name_sid = pool.intern(name);
                let arena_variants: Vec<ArenaEnumVariantInfo> = variants.iter().map(|v| {
                    let var_name_sid = pool.intern(&v.name);
                    ArenaEnumVariantInfo {
                        name: var_name_sid,
                        fields: v.fields.iter().map(|f| {
                            let sid = f.0.as_ref().map(|s| pool.intern(s));
                            let tid = self.shahin_type_to_type_id(&f.1, pool);
                            (sid, tid)
                        }).collect(),
                        discriminant: v.discriminant,
                    }
                }).collect();
                ArenaTypeKind::Enum(name_sid, arena_variants)
            }
            ShahinType::EnumVariant(enum_name, var_name) => {
                let enum_sid = pool.intern(enum_name);
                let var_sid = pool.intern(var_name);
                ArenaTypeKind::EnumVariant(enum_sid, var_sid)
            }
            ShahinType::TypeVar(id) => ArenaTypeKind::TypeVar(*id),
            ShahinType::Generic(name, args) => {
                let name_sid = pool.intern(name);
                let arg_ids: Vec<TypeId> = args.iter().map(|a| self.shahin_type_to_type_id(a, pool)).collect();
                ArenaTypeKind::Generic(name_sid, arg_ids)
            }
            ShahinType::Region(inner) => {
                let inner_id = self.shahin_type_to_type_id(inner, pool);
                ArenaTypeKind::Region(inner_id)
            }
        }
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

    // ── Legacy interop API (transitional) ──────────────────────────
    // These methods bridge the ShahinType-based world with the TypeId-based
    // SemanticArena. They will be removed once all consumers migrate to TypeId.

    /// Convert a ShahinType to a TypeId, interning any strings along the way.
    /// Temporarily needed by the legacy SemanticAnalyzer path.
    pub fn shahin_type_to_type_id(&mut self, ty: &ShahinType, pool: &mut InternPool) -> TypeId {
        let kind = match ty {
            ShahinType::Number => ArenaTypeKind::Number,
            ShahinType::Float => ArenaTypeKind::Float,
            ShahinType::Int32 => ArenaTypeKind::Int32,
            ShahinType::Int64 => ArenaTypeKind::Int64,
            ShahinType::Float32 => ArenaTypeKind::Float32,
            ShahinType::Float64 => ArenaTypeKind::Float64,
            ShahinType::Boolean => ArenaTypeKind::Boolean,
            ShahinType::Char => ArenaTypeKind::Char,
            ShahinType::Byte => ArenaTypeKind::Byte,
            ShahinType::Str => ArenaTypeKind::Str,
            ShahinType::Void => ArenaTypeKind::Void,
            ShahinType::Function(params, ret) => {
                let param_ids: Vec<TypeId> = params
                    .iter()
                    .map(|p| self.shahin_type_to_type_id(p, pool))
                    .collect();
                let ret_id = self.shahin_type_to_type_id(ret, pool);
                ArenaTypeKind::Function(param_ids, ret_id)
            }
            ShahinType::Future(inner) => {
                ArenaTypeKind::Future(self.shahin_type_to_type_id(inner, pool))
            }
            ShahinType::Array(inner) => {
                ArenaTypeKind::Array(self.shahin_type_to_type_id(inner, pool))
            }
            ShahinType::Pointer(inner) => {
                ArenaTypeKind::Pointer(self.shahin_type_to_type_id(inner, pool))
            }
            ShahinType::Ref(inner, is_mut) => {
                ArenaTypeKind::Ref(self.shahin_type_to_type_id(inner, pool), *is_mut)
            }
            ShahinType::Optional(inner) => {
                ArenaTypeKind::Optional(self.shahin_type_to_type_id(inner, pool))
            }
            ShahinType::Struct(name, fields) => {
                let symbol = pool.intern(name);
                let field_ids: Vec<(SymbolId, TypeId)> = fields
                    .iter()
                    .map(|(fname, fty)| {
                        (pool.intern(fname), self.shahin_type_to_type_id(fty, pool))
                    })
                    .collect();
                ArenaTypeKind::Struct(symbol, field_ids)
            }
            ShahinType::Enum(name, variants) => {
                let symbol = pool.intern(name);
                let arena_variants: Vec<ArenaEnumVariantInfo> = variants
                    .iter()
                    .map(|v| {
                        let vname = pool.intern(&v.name);
                        let field_ids: Vec<(Option<SymbolId>, TypeId)> = v
                            .fields
                            .iter()
                            .map(|(oname, fty)| {
                                (oname.as_ref().map(|n| pool.intern(n)),
                                 self.shahin_type_to_type_id(fty, pool))
                            })
                            .collect();
                        ArenaEnumVariantInfo {
                            name: vname,
                            fields: field_ids,
                            discriminant: v.discriminant,
                        }
                    })
                    .collect();
                ArenaTypeKind::Enum(symbol, arena_variants)
            }
            ShahinType::EnumVariant(type_name, variant_name) => {
                ArenaTypeKind::EnumVariant(pool.intern(type_name), pool.intern(variant_name))
            }
            ShahinType::TypeVar(id) => ArenaTypeKind::TypeVar(*id),
            ShahinType::Generic(name, params) => {
                let symbol = pool.intern(name);
                let param_ids: Vec<TypeId> = params
                    .iter()
                    .map(|p| self.shahin_type_to_type_id(p, pool))
                    .collect();
                ArenaTypeKind::Generic(symbol, param_ids)
            }
            ShahinType::Send => ArenaTypeKind::Send,
            ShahinType::Sync => ArenaTypeKind::Sync,
            ShahinType::Region(inner) => {
                ArenaTypeKind::Region(self.shahin_type_to_type_id(inner, pool))
            }
            ShahinType::Unknown => ArenaTypeKind::Unknown,
        };
        self.intern_type(kind)
    }

    /// Convert a TypeId back to a ShahinType (for legacy consumers).
    pub fn type_id_to_shahin_type(&self, id: TypeId, pool: &InternPool) -> ShahinType {
        match &self.types[id.0] {
            ArenaTypeKind::Number => ShahinType::Number,
            ArenaTypeKind::Float => ShahinType::Float,
            ArenaTypeKind::Int32 => ShahinType::Int32,
            ArenaTypeKind::Int64 => ShahinType::Int64,
            ArenaTypeKind::Float32 => ShahinType::Float32,
            ArenaTypeKind::Float64 => ShahinType::Float64,
            ArenaTypeKind::Boolean => ShahinType::Boolean,
            ArenaTypeKind::Char => ShahinType::Char,
            ArenaTypeKind::Byte => ShahinType::Byte,
            ArenaTypeKind::Str => ShahinType::Str,
            ArenaTypeKind::Void => ShahinType::Void,
            ArenaTypeKind::Function(param_ids, ret_id) => {
                let params: Vec<ShahinType> = param_ids
                    .iter()
                    .map(|tid| self.type_id_to_shahin_type(*tid, pool))
                    .collect();
                let ret = self.type_id_to_shahin_type(*ret_id, pool);
                ShahinType::Function(params, Box::new(ret))
            }
            ArenaTypeKind::Future(inner) => {
                ShahinType::Future(Box::new(self.type_id_to_shahin_type(*inner, pool)))
            }
            ArenaTypeKind::Array(inner) => {
                ShahinType::Array(Box::new(self.type_id_to_shahin_type(*inner, pool)))
            }
            ArenaTypeKind::Pointer(inner) => {
                ShahinType::Pointer(Box::new(self.type_id_to_shahin_type(*inner, pool)))
            }
            ArenaTypeKind::Ref(inner, is_mut) => {
                ShahinType::Ref(Box::new(self.type_id_to_shahin_type(*inner, pool)), *is_mut)
            }
            ArenaTypeKind::Optional(inner) => {
                ShahinType::Optional(Box::new(self.type_id_to_shahin_type(*inner, pool)))
            }
            ArenaTypeKind::Struct(sym, fields) => {
                let name = pool.get(*sym).to_string();
                let field_pairs: Vec<(String, ShahinType)> = fields
                    .iter()
                    .map(|(fsym, ftid)| {
                        (pool.get(*fsym).to_string(),
                         self.type_id_to_shahin_type(*ftid, pool))
                    })
                    .collect();
                ShahinType::Struct(name, field_pairs)
            }
            ArenaTypeKind::Enum(sym, variants) => {
                let name = pool.get(*sym).to_string();
                let shahin_variants: Vec<EnumVariantInfo> = variants
                    .iter()
                    .map(|v| {
                        let vname = pool.get(v.name).to_string();
                        let fields: Vec<(Option<String>, ShahinType)> = v
                            .fields
                            .iter()
                            .map(|(oname, ftid)| {
                                let sname = oname.map(|s| pool.get(s).to_string());
                                (sname, self.type_id_to_shahin_type(*ftid, pool))
                            })
                            .collect();
                        EnumVariantInfo {
                            name: vname,
                            fields,
                            discriminant: v.discriminant,
                        }
                    })
                    .collect();
                ShahinType::Enum(name, shahin_variants)
            }
            ArenaTypeKind::EnumVariant(tn, vn) => {
                ShahinType::EnumVariant(pool.get(*tn).to_string(), pool.get(*vn).to_string())
            }
            ArenaTypeKind::TypeVar(id) => ShahinType::TypeVar(*id),
            ArenaTypeKind::Generic(sym, params) => {
                let name = pool.get(*sym).to_string();
                let param_types: Vec<ShahinType> = params
                    .iter()
                    .map(|tid| self.type_id_to_shahin_type(*tid, pool))
                    .collect();
                ShahinType::Generic(name, param_types)
            }
            ArenaTypeKind::Send => ShahinType::Send,
            ArenaTypeKind::Sync => ShahinType::Sync,
            ArenaTypeKind::Region(inner) => {
                ShahinType::Region(Box::new(self.type_id_to_shahin_type(*inner, pool)))
            }
            ArenaTypeKind::Unknown => ShahinType::Unknown,
        }
    }

    /// Safe version of `type_id_to_shahin_type` — returns None if TypeId is out of bounds.
    pub fn type_id_to_shahin_type_opt(&self, id: TypeId, pool: &InternPool) -> Option<ShahinType> {
        if id.0 >= self.types.len() {
            return None;
        }
        Some(self.type_id_to_shahin_type(id, pool))
    }

    /// Legasy: register a function from ShahinType-based signature.
    /// Converts to TypeId internally — SSOT remains function_registry.
    pub fn register_function_legacy(
        &mut self,
        name: &str,
        params: Vec<ShahinType>,
        ret: ShahinType,
        pool: &mut InternPool,
    ) {
        let symbol = pool.intern(name);
        let param_ids: Vec<TypeId> = params
            .iter()
            .map(|p| self.shahin_type_to_type_id(p, pool))
            .collect();
        let ret_id = self.shahin_type_to_type_id(&ret, pool);
        self.function_registry
            .insert(symbol, FunctionSignature { param_types: param_ids, return_type: ret_id });
    }

    /// Legacy: look up a function by name, returning ShahinType-based signature.
    /// Iterates function_registry to avoid needing &mut InternPool for interning.
    pub fn lookup_function_legacy(
        &self,
        name: &str,
        pool: &InternPool,
    ) -> Option<(Vec<ShahinType>, ShahinType)> {
        self.function_registry
            .iter()
            .find(|(sym, _)| pool.get(**sym) == name)
            .map(|(_, sig)| {
                let params: Vec<ShahinType> = sig
                    .param_types
                    .iter()
                    .map(|tid| self.type_id_to_shahin_type(*tid, pool))
                    .collect();
                let ret = self.type_id_to_shahin_type(sig.return_type, pool);
                (params, ret)
            })
    }

    /// Legacy: check if a function is registered by name.
    pub fn has_function_legacy(&self, name: &str, pool: &InternPool) -> bool {
        self.function_registry
            .iter()
            .any(|(sym, _)| pool.get(*sym) == name)
    }

    /// Modern API: register a function using SymbolId + TypeId directly.
    /// This is the canonical registration path for the arena-based analyzer.
    pub fn register_function_id(
        &mut self,
        symbol: SymbolId,
        sig: FunctionSignature,
    ) {
        self.function_registry.insert(symbol, sig);
    }

    /// Modern API: look up a function by SymbolId.
    pub fn lookup_function_id(&self, symbol: SymbolId) -> Option<&FunctionSignature> {
        self.function_registry.get(&symbol)
    }

    /// Modern API: check if a function exists by SymbolId.
    pub fn has_function_id(&self, symbol: SymbolId) -> bool {
        self.function_registry.contains_key(&symbol)
    }

    /// Modern API: iterate all entries in the function registry.
    /// Returns pairs of (SymbolId, &FunctionSignature).
    pub fn iter_function_registry(&self) -> impl Iterator<Item = (&SymbolId, &FunctionSignature)> {
        self.function_registry.iter()
    }

    /// Legacy: look up a function's return type by name.
    /// Delegates to function_registry (the SSOT for return types).
    pub fn lookup_function_return_type_legacy(
        &self,
        name: &str,
        pool: &InternPool,
    ) -> Option<ShahinType> {
        for (sym, sig) in &self.function_registry {
            if pool.get(*sym) == name {
                return Some(self.type_id_to_shahin_type(sig.return_type, pool));
            }
        }
        None
    }

    /// Legacy: iterate all functions, returning ShahinType-based signatures.
    pub fn iter_function_registry_legacy(
        &self,
        pool: &InternPool,
    ) -> Vec<(String, Vec<ShahinType>, ShahinType)> {
        let mut result = Vec::new();
        for (sym, sig) in &self.function_registry {
            let name = pool.get(*sym).to_string();
            let params: Vec<ShahinType> = sig.param_types
                .iter()
                .map(|tid| self.type_id_to_shahin_type(*tid, pool))
                .collect();
            let ret = self.type_id_to_shahin_type(sig.return_type, pool);
            result.push((name, params, ret));
        }
        result
    }

    // ── Unified Type API (modern path) ─────────────────────────────

    /// Register any type in the types table. Returns its TypeId.
    pub fn register_type(&mut self, kind: ArenaTypeKind) -> TypeId {
        self.intern_type(kind)
    }

    /// Set the type for a node, populating both `node_types` and `node_type_ids`.
    /// This is the primary way to record a node's resolved type during semantic analysis.
    pub fn set_node_type(&mut self, node: NodeId, kind: ArenaTypeKind) {
        let tid = self.intern_type(kind.clone());
        self.node_types.insert(node, kind);
        self.node_type_ids.insert(node, tid);
    }

    /// Look up any named type by name. Handles Struct, Enum, Generic,
    /// and future named types.
    pub fn lookup_type(&self, name: &str, pool: &InternPool) -> Option<&ArenaTypeKind> {
        for ty in &self.types {
            match ty {
                ArenaTypeKind::Struct(sym, _)
                | ArenaTypeKind::Enum(sym, _)
                | ArenaTypeKind::Generic(sym, _) => {
                    if pool.get(*sym) == name {
                        return Some(ty);
                    }
                }
                _ => {}
            }
        }
        None
    }

    // ── Legacy interop: Struct API (thin wrappers ───────────────────

    /// Legacy: register a struct definition. Wraps register_type.
    pub fn register_struct_legacy(
        &mut self,
        name: &str,
        fields: Vec<(String, ShahinType)>,
        pool: &mut InternPool,
    ) {
        let symbol = pool.intern(name);
        let field_ids: Vec<(SymbolId, TypeId)> = fields
            .iter()
            .map(|(fname, fty)| (pool.intern(fname), self.shahin_type_to_type_id(fty, pool)))
            .collect();
        self.register_type(ArenaTypeKind::Struct(symbol, field_ids));
    }

    /// Legacy: look up a struct by name. Wraps lookup_type.
    pub fn lookup_struct_legacy(
        &self,
        name: &str,
        pool: &InternPool,
    ) -> Option<Vec<(String, ShahinType)>> {
        match self.lookup_type(name, pool)? {
            ArenaTypeKind::Struct(_, fields) => {
                let shahin_fields: Vec<(String, ShahinType)> = fields
                    .iter()
                    .map(|(fsym, ftid)| {
                        (pool.get(*fsym).to_string(),
                         self.type_id_to_shahin_type(*ftid, pool))
                    })
                    .collect();
                Some(shahin_fields)
            }
            _ => None,
        }
    }

    /// Legacy: check if a struct is registered. Wraps lookup_type.
    pub fn has_struct_legacy(&self, name: &str, pool: &InternPool) -> bool {
        matches!(self.lookup_type(name, pool), Some(ArenaTypeKind::Struct(_, _)))
    }

    /// Legacy: iterate all struct definitions.
    pub fn iter_structs_legacy(
        &self,
        pool: &InternPool,
    ) -> Vec<(String, Vec<(String, ShahinType)>)> {
        let mut result = Vec::new();
        for ty in &self.types {
            if let ArenaTypeKind::Struct(sym, fields) = ty {
                let name = pool.get(*sym).to_string();
                let shahin_fields: Vec<(String, ShahinType)> = fields
                    .iter()
                    .map(|(fsym, ftid)| {
                        (pool.get(*fsym).to_string(),
                         self.type_id_to_shahin_type(*ftid, pool))
                    })
                    .collect();
                result.push((name, shahin_fields));
            }
        }
        result
    }

    // ── Legacy interop: Enum API (thin wrappers) ────────────────────

    /// Legacy: register an enum definition. Wraps register_type.
    pub fn register_enum_legacy(
        &mut self,
        name: &str,
        variants: Vec<EnumVariantInfo>,
        pool: &mut InternPool,
    ) {
        let symbol = pool.intern(name);
        let arena_variants: Vec<ArenaEnumVariantInfo> = variants
            .iter()
            .map(|v| {
                let vname = pool.intern(&v.name);
                let field_ids: Vec<(Option<SymbolId>, TypeId)> = v
                    .fields
                    .iter()
                    .map(|(oname, fty)| {
                        (oname.as_ref().map(|n| pool.intern(n)),
                         self.shahin_type_to_type_id(fty, pool))
                    })
                    .collect();
                ArenaEnumVariantInfo {
                    name: vname,
                    fields: field_ids,
                    discriminant: v.discriminant,
                }
            })
            .collect();
        self.register_type(ArenaTypeKind::Enum(symbol, arena_variants));
    }

    /// Legacy: look up an enum by name. Wraps lookup_type.
    pub fn lookup_enum_legacy(
        &self,
        name: &str,
        pool: &InternPool,
    ) -> Option<Vec<EnumVariantInfo>> {
        match self.lookup_type(name, pool)? {
            ArenaTypeKind::Enum(_, variants) => {
                let shahin_variants: Vec<EnumVariantInfo> = variants
                    .iter()
                    .map(|v| {
                        let vname = pool.get(v.name).to_string();
                        let fields: Vec<(Option<String>, ShahinType)> = v
                            .fields
                            .iter()
                            .map(|(oname, ftid)| {
                                let sname = oname.map(|s| pool.get(s).to_string());
                                (sname, self.type_id_to_shahin_type(*ftid, pool))
                            })
                            .collect();
                        EnumVariantInfo {
                            name: vname,
                            fields,
                            discriminant: v.discriminant,
                        }
                    })
                    .collect();
                Some(shahin_variants)
            }
            _ => None,
        }
    }

    /// Legacy: check if an enum is registered. Wraps lookup_type.
    pub fn has_enum_legacy(&self, name: &str, pool: &InternPool) -> bool {
        matches!(self.lookup_type(name, pool), Some(ArenaTypeKind::Enum(_, _)))
    }

    /// Legacy: iterate all enum definitions.
    pub fn iter_enums_legacy(
        &self,
        pool: &InternPool,
    ) -> Vec<(String, Vec<EnumVariantInfo>)> {
        let mut result = Vec::new();
        for ty in &self.types {
            if let ArenaTypeKind::Enum(sym, variants) = ty {
                let name = pool.get(*sym).to_string();
                let shahin_variants: Vec<EnumVariantInfo> = variants
                    .iter()
                    .map(|v| {
                        let vname = pool.get(v.name).to_string();
                        let fields: Vec<(Option<String>, ShahinType)> = v
                            .fields
                            .iter()
                            .map(|(oname, ftid)| {
                                let sname = oname.map(|s| pool.get(s).to_string());
                                (sname, self.type_id_to_shahin_type(*ftid, pool))
                            })
                            .collect();
                        EnumVariantInfo {
                            name: vname,
                            fields,
                            discriminant: v.discriminant,
                        }
                    })
                    .collect();
                result.push((name, shahin_variants));
            }
        }
        result
    }

    // ── Legacy interop: Struct Methods API ──────────────────────────

    /// Legacy: register a struct method (single). Converts ShahinType → TypeId internally.
    pub fn register_struct_method_legacy(
        &mut self,
        struct_name: &str,
        method_name: &str,
        param_types: Vec<ShahinType>,
        return_type: ShahinType,
        pool: &mut InternPool,
    ) {
        let sym = pool.intern(struct_name);
        let param_ids: Vec<TypeId> = param_types
            .iter()
            .map(|p| self.shahin_type_to_type_id(p, pool))
            .collect();
        let ret_id = self.shahin_type_to_type_id(&return_type, pool);
        let sig = FunctionSignature { param_types: param_ids, return_type: ret_id };
        self.struct_methods
            .entry(sym)
            .or_default()
            .insert(method_name.to_string(), sig);
    }

    /// Legacy: register all methods for a struct at once (bulk insert).
    pub fn register_struct_methods_bulk_legacy(
        &mut self,
        struct_name: &str,
        methods: HashMap<String, (Vec<ShahinType>, ShahinType)>,
        pool: &mut InternPool,
    ) {
        let sym = pool.intern(struct_name);
        let converted: HashMap<String, FunctionSignature> = methods
            .into_iter()
            .map(|(name, (params, ret))| {
                let param_ids = params.iter().map(|p| self.shahin_type_to_type_id(p, pool)).collect();
                let ret_id = self.shahin_type_to_type_id(&ret, pool);
                (name, FunctionSignature { param_types: param_ids, return_type: ret_id })
            })
            .collect();
        self.struct_methods.insert(sym, converted);
    }

    /// Legacy: look up a specific method on a struct. Returns owned ShahinType data.
    pub fn lookup_struct_method_legacy(
        &self,
        struct_name: &str,
        method_name: &str,
        pool: &InternPool,
    ) -> Option<(Vec<ShahinType>, ShahinType)> {
        let sym = self.struct_methods
            .keys()
            .find(|sym| pool.get(**sym) == struct_name)?;
        self.struct_methods
            .get(sym)?
            .get(method_name)
            .map(|sig| {
                let params = sig.param_types.iter().map(|tid| self.type_id_to_shahin_type(*tid, pool)).collect();
                let ret = self.type_id_to_shahin_type(sig.return_type, pool);
                (params, ret)
            })
    }

    /// Legacy: check if a struct has any methods registered.
    pub fn has_struct_methods_legacy(&self, struct_name: &str, pool: &InternPool) -> bool {
        self.struct_methods
            .keys()
            .any(|sym| pool.get(*sym) == struct_name)
    }

    /// Legacy: get all methods for a struct. Returns owned ShahinType data.
    pub fn get_struct_methods_legacy(
        &self,
        struct_name: &str,
        pool: &InternPool,
    ) -> Option<HashMap<String, (Vec<ShahinType>, ShahinType)>> {
        let sym = self.struct_methods
            .keys()
            .find(|sym| pool.get(**sym) == struct_name)?;
        self.struct_methods.get(sym).map(|methods| {
            methods.iter().map(|(name, sig)| {
                let params = sig.param_types.iter().map(|tid| self.type_id_to_shahin_type(*tid, pool)).collect();
                let ret = self.type_id_to_shahin_type(sig.return_type, pool);
                (name.clone(), (params, ret))
            }).collect()
        })
    }

    /// Legacy: iterate all struct method entries (for import copying).
    pub fn iter_struct_methods_legacy(
        &self,
        pool: &InternPool,
    ) -> Vec<(String, HashMap<String, (Vec<ShahinType>, ShahinType)>)> {
        self.struct_methods
            .iter()
            .map(|(sym, methods)| {
                let name = pool.get(*sym).to_string();
                let converted = methods.iter().map(|(mname, sig)| {
                    let params = sig.param_types.iter().map(|tid| self.type_id_to_shahin_type(*tid, pool)).collect();
                    let ret = self.type_id_to_shahin_type(sig.return_type, pool);
                    (mname.clone(), (params, ret))
                }).collect();
                (name, converted)
            })
            .collect()
    }

    // ── Custom Destructors API ──────────────────────────────────────
    // Represents a Relationship: Type → Destructor Function.
    // Storage may change (HashMap → Index → DenseVec), but API stays stable.

    /// Register a custom destructor for a type.
    pub fn register_destructor(&mut self, type_name: &str, destructor_name: &str) {
        self.custom_destructors
            .insert(type_name.to_string(), destructor_name.to_string());
    }

    /// Look up the destructor function name for a type.
    pub fn lookup_destructor(&self, type_name: &str) -> Option<&str> {
        self.custom_destructors.get(type_name).map(|s| s.as_str())
    }

    /// Check if a type has a custom destructor.
    pub fn has_destructor(&self, type_name: &str) -> bool {
        self.custom_destructors.contains_key(type_name)
    }

    // ── Trait / Generic Legacy API ──────────────────────────────────

    pub fn register_trait_legacy(&mut self, name: &str, info: TraitInfo, pool: &mut InternPool) {
        // Store ShahinType version for legacy consumers
        self.trait_registry.insert(name.to_string(), info.clone());
        // Convert and store TypeId version for modern consumers
        let method_typeids: Vec<ArenaTraitMethodTypeIds> = info
            .methods
            .iter()
            .map(|m| ArenaTraitMethodTypeIds {
                name: m.name.clone(),
                parameters: m
                    .parameters
                    .iter()
                    .map(|p| self.shahin_type_to_type_id(p, pool))
                    .collect(),
                return_type: self.shahin_type_to_type_id(&m.return_type, pool),
                has_default_impl: m.has_default_impl,
            })
            .collect();
        self.trait_method_typeids
            .insert(name.to_string(), method_typeids);
    }

    pub fn lookup_trait_legacy(&self, name: &str) -> Option<&TraitInfo> {
        self.trait_registry.get(name)
    }

    /// Lookup trait methods as TypeId values (modern path).
    /// Returns empty slice if trait doesn't exist.
    pub fn lookup_trait_method_typeids(&self, name: &str) -> &[ArenaTraitMethodTypeIds] {
        self.trait_method_typeids
            .get(name)
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }

    pub fn has_trait_legacy(&self, name: &str) -> bool {
        self.trait_registry.contains_key(name)
    }

    pub fn iter_traits_legacy(&self) -> Vec<(String, TraitInfo)> {
        self.trait_registry.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
    }

    pub fn register_trait_impl_legacy(
        &mut self,
        trait_name: &str,
        struct_name: &str,
        methods: HashMap<String, (Vec<ShahinType>, ShahinType)>,
        pool: &mut InternPool,
    ) {
        // Convert ShahinType to TypeId for the modern path
        let typeids: HashMap<String, ArenaTraitImplMethod> = methods
            .iter()
            .map(|(name, (params, ret))| {
                (
                    name.clone(),
                    ArenaTraitImplMethod {
                        parameters: params.iter().map(|p| self.shahin_type_to_type_id(p, pool)).collect(),
                        return_type: self.shahin_type_to_type_id(ret, pool),
                    },
                )
            })
            .collect();
        self.trait_impl_typeids
            .entry(trait_name.to_string())
            .or_default()
            .insert(struct_name.to_string(), typeids);
        // Keep legacy storage for backward compatibility
        self.trait_impls
            .entry(trait_name.to_string())
            .or_default()
            .insert(struct_name.to_string(), methods);
    }

    pub fn lookup_trait_impl_legacy(
        &self,
        trait_name: &str,
        struct_name: &str,
    ) -> Option<&HashMap<String, (Vec<ShahinType>, ShahinType)>> {
        self.trait_impls.get(trait_name)?.get(struct_name)
    }

    pub fn has_trait_impl_legacy(&self, trait_name: &str, struct_name: &str) -> bool {
        self.trait_impls
            .get(trait_name)
            .and_then(|m| m.get(struct_name))
            .is_some()
    }

    /// Lookup trait impl methods as TypeId values (modern path).
    pub fn lookup_trait_impl_typeids(
        &self,
        trait_name: &str,
        struct_name: &str,
    ) -> Option<&HashMap<String, ArenaTraitImplMethod>> {
        self.trait_impl_typeids.get(trait_name)?.get(struct_name)
    }

    pub fn iter_trait_impls_legacy(
        &self,
    ) -> Vec<(String, HashMap<String, HashMap<String, (Vec<ShahinType>, ShahinType)>>)> {
        self.trait_impls.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
    }

    pub fn register_generic_struct_legacy(&mut self, name: &str, params: Vec<GenericParamInfo>) {
        self.generic_structs.insert(name.to_string(), params);
    }

    pub fn lookup_generic_struct_legacy(&self, name: &str) -> Option<&[GenericParamInfo]> {
        self.generic_structs.get(name).map(|v| v.as_slice())
    }

    pub fn has_generic_struct_legacy(&self, name: &str) -> bool {
        self.generic_structs.contains_key(name)
    }

    pub fn iter_generic_structs_legacy(&self) -> Vec<(String, Vec<GenericParamInfo>)> {
        self.generic_structs.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
    }

    pub fn register_generic_function_legacy(&mut self, name: &str, params: Vec<GenericParamInfo>) {
        self.generic_functions.insert(name.to_string(), params);
    }

    pub fn lookup_generic_function_legacy(&self, name: &str) -> Option<&[GenericParamInfo]> {
        self.generic_functions.get(name).map(|v| v.as_slice())
    }

    pub fn has_generic_function_legacy(&self, name: &str) -> bool {
        self.generic_functions.contains_key(name)
    }

    pub fn iter_generic_functions_legacy(&self) -> Vec<(String, Vec<GenericParamInfo>)> {
        self.generic_functions.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
    }

    pub fn register_generic_enum_legacy(&mut self, name: &str, params: Vec<GenericParamInfo>) {
        self.generic_enums.insert(name.to_string(), params);
    }

    pub fn lookup_generic_enum_legacy(&self, name: &str) -> Option<&[GenericParamInfo]> {
        self.generic_enums.get(name).map(|v| v.as_slice())
    }

    pub fn has_generic_enum_legacy(&self, name: &str) -> bool {
        self.generic_enums.contains_key(name)
    }

    pub fn iter_generic_enums_legacy(&self) -> Vec<(String, Vec<GenericParamInfo>)> {
        self.generic_enums.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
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

    /// Iterate all (NodeId, TypeId) pairs. Used by consumers that need bulk access.
    pub fn iter_node_type_ids(&self) -> impl Iterator<Item = (NodeId, TypeId)> + '_ {
        self.node_type_ids.iter().map(|(&n, &tid)| (n, tid))
    }

    /// Look up a type by its TypeId — safe access to the type table.
    /// Returns None if the TypeId is out of bounds.
    pub fn lookup_type_by_id(&self, id: TypeId) -> Option<&ArenaTypeKind> {
        self.types.get(id.0)
    }

    /// Look up a TypeId by type name (e.g. "Point", "عدد", etc.).
    /// Searches named_types via SymbolId, then falls back to string comparison.
    pub fn lookup_type_id_by_name(&self, name: &str, pool: &InternPool) -> Option<TypeId> {
        // Check named_types first (fast path for SymbolId-based lookup)
        for (sym, &tid) in &self.named_types {
            if pool.get(*sym) == name {
                return Some(tid);
            }
        }
        // Fallback: scan the types vec
        for (i, ty) in self.types.iter().enumerate() {
            match ty {
                ArenaTypeKind::Struct(sym, _)
                | ArenaTypeKind::Enum(sym, _)
                | ArenaTypeKind::Generic(sym, _) => {
                    if pool.get(*sym) == name {
                        return Some(TypeId(i));
                    }
                }
                _ => {}
            }
        }
        // Try primitive names (e.g. name_to_kind match)
        let kind = Self::type_name_to_kind(name);
        for (i, ty) in self.types.iter().enumerate() {
            if *ty == kind {
                return Some(TypeId(i));
            }
        }
        None
    }

    /// Extract the struct name from a TypeId, if it points to a Struct or Ref→Struct.
    pub fn struct_name(&self, id: TypeId, pool: &InternPool) -> Option<String> {
        match self.types.get(id.0)? {
            ArenaTypeKind::Struct(sym, _) => Some(pool.get(*sym).to_string()),
            ArenaTypeKind::Ref(inner, _) => {
                match self.types.get(inner.0)? {
                    ArenaTypeKind::Struct(sym, _) => Some(pool.get(*sym).to_string()),
                    ArenaTypeKind::Generic(sym, _) => Some(pool.get(*sym).to_string()),
                    _ => None,
                }
            }
            ArenaTypeKind::Generic(sym, _) => Some(pool.get(*sym).to_string()),
            _ => None,
        }
    }

    /// Query type properties (Copy/Move/Drop/etc.) for a given TypeId.
    pub fn type_properties_of(&self, id: TypeId) -> TypeProperties {
        self.type_prop_map.get(id.0)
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
    /// Convert an ArenaTypeKind to a simple type name string (for generic instantiation tracking)
    fn arena_type_kind_name(&self, kind: &ArenaTypeKind) -> String {
        match kind {
            ArenaTypeKind::Number => "عدد".to_string(),
            ArenaTypeKind::Float => "عائم".to_string(),
            ArenaTypeKind::Int32 => "صحيح32".to_string(),
            ArenaTypeKind::Int64 => "صحيح64".to_string(),
            ArenaTypeKind::Float32 => "عائم32".to_string(),
            ArenaTypeKind::Float64 => "عائم64".to_string(),
            ArenaTypeKind::Boolean => "منطق".to_string(),
            ArenaTypeKind::Char => "حرف".to_string(),
            ArenaTypeKind::Byte => "بايت".to_string(),
            ArenaTypeKind::Str => "نص".to_string(),
            ArenaTypeKind::Void => "خلاء".to_string(),
            ArenaTypeKind::Struct(sym, _) => self.pool_str(*sym).to_string(),
            ArenaTypeKind::Enum(sym, _) => self.pool_str(*sym).to_string(),
            ArenaTypeKind::Generic(sym, _) => self.pool_str(*sym).to_string(),
            ArenaTypeKind::EnumVariant(sym, _) => self.pool_str(*sym).to_string(),
            ArenaTypeKind::Array(inner) => format!("قائمة<{}>", self.arena_type_kind_name(&self.types.get(inner.0).cloned().unwrap_or(ArenaTypeKind::Unknown))),
            ArenaTypeKind::Ref(inner, _) => self.arena_type_kind_name(&self.types.get(inner.0).cloned().unwrap_or(ArenaTypeKind::Unknown)),
            _ => "غير_معروف".to_string(),
        }
    }

    /// Extract generic parameter type names from a name like "قائمة<عدد>"
    fn extract_generic_params(&self, name: &str) -> Vec<String> {
        if let Some(start) = name.find('<') {
            if let Some(end) = name.rfind('>') {
                let inner = &name[start+1..end];
                return inner.split(',').map(|s| s.trim().to_string()).collect();
            }
        }
        Vec::new()
    }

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
        // Check type parameter scope (for generic declarations)
        if let Some(tp_scope) = self.type_param_stack.last() {
            if let Some(&tid) = tp_scope.get(&name) {
                if let Some(ty) = self.types.get(tid.0) {
                    return ty.clone();
                }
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

    /// Build a snapshot of required instantiations in the legacy format
    /// (HashMap<String, HashSet<Vec<ShahinType>>>) for compatibility with MIR consumers.
    pub fn get_required_instantiations_snapshot_arena(&self, _pool: &InternPool) -> std::collections::HashMap<String, std::collections::HashSet<Vec<crate::semantic::ShahinType>>> {
        let mut result: std::collections::HashMap<String, std::collections::HashSet<Vec<crate::semantic::ShahinType>>> = std::collections::HashMap::new();
        for (fn_name, concrete_types) in &self.instantiation_requests {
            let types: Vec<crate::semantic::ShahinType> = concrete_types.iter()
                .map(|s| Self::string_to_shahin_type(s))
                .collect();
            result.entry(fn_name.clone()).or_default().insert(types);
        }
        result
    }

    /// Convert a type name string to a ShahinType (helper for snapshot APIs)
    fn string_to_shahin_type(s: &str) -> crate::semantic::ShahinType {
        match s {
            "عدد" => crate::semantic::ShahinType::Number,
            "عائم" => crate::semantic::ShahinType::Float,
            "صحيح32" => crate::semantic::ShahinType::Int32,
            "صحيح64" => crate::semantic::ShahinType::Int64,
            "عائم32" => crate::semantic::ShahinType::Float32,
            "عائم64" => crate::semantic::ShahinType::Float64,
            "منطق" => crate::semantic::ShahinType::Boolean,
            "حرف" => crate::semantic::ShahinType::Char,
            "بايت" => crate::semantic::ShahinType::Byte,
            "نص" => crate::semantic::ShahinType::Str,
            "خلاء" => crate::semantic::ShahinType::Void,
            _ => crate::semantic::ShahinType::Unknown,
        }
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
    pub fn is_numeric(&self) -> bool {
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
        _is_public: bool, _is_async: bool, generics: &[NodeId],
    ) -> ((), WalkControl) {
        self.register_declaration(DeclarationKind::Function, name, id);

        let is_generic = !generics.is_empty();

        // Process generic type parameters
        let mut type_param_map = HashMap::new();
        if is_generic {
            let mut generic_param_infos = Vec::new();
            for &g in generics {
                if let Node::Identifier { name: tp_name, .. } = arena.get(g) {
                    let var_id = self.next_type_var;
                    self.next_type_var += 1;
                    let type_var_kind = ArenaTypeKind::TypeVar(var_id);
                    let tid = self.intern_type(type_var_kind);
                    type_param_map.insert(*tp_name, tid);
                    let name_str = unsafe { (*self.pool.unwrap()).get(*tp_name).to_string() };
                    generic_param_infos.push(crate::semantic::GenericParamInfo {
                        name: name_str,
                        type_var: var_id,
                        bounds: Vec::new(),
                    });
                }
            }
            let fn_name_str = unsafe { (*self.pool.unwrap()).get(name).to_string() };
            self.register_generic_function_legacy(&fn_name_str, generic_param_infos);
            self.type_param_stack.push(type_param_map);
        }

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

        // Register function signature (only for non-generic functions)
        if !is_generic {
            let sig = FunctionSignature {
                param_types: param_type_ids.clone(),
                return_type: ret_tid,
            };
            self.function_registry.insert(name, sig);
        }

        // Save and set current function return type
        let old_ret = self.current_function_return;
        self.current_function_return = Some(ret_tid);

        self.push_scope();
        for &p in params {
            self.visit_node(arena, p);
        }
        self.visit_node(arena, body);
        self.pop_scope();

        if is_generic {
            self.type_param_stack.pop();
        }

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
            self.set_node_type(id, vt.clone());
        } else {
            self.set_node_type(id, ArenaTypeKind::Unknown);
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
            self.set_node_type(id, vt.clone());
        }
        ((), WalkControl::Continue)
    }

    fn visit_struct_declaration(
        &mut self, arena: &Arena<Node>, id: NodeId, name: SymbolId,
        fields: &[NodeId], _is_public: bool, generics: &[NodeId],
    ) -> ((), WalkControl) {
        self.register_declaration(DeclarationKind::Struct, name, id);

        // Process generic type parameters
        let mut type_param_map = HashMap::new();
        let mut generic_param_infos = Vec::new();
        if !generics.is_empty() {
            for &g in generics {
                if let Node::Identifier { name: tp_name, .. } = arena.get(g) {
                    let var_id = self.next_type_var;
                    self.next_type_var += 1;
                    let type_var_kind = ArenaTypeKind::TypeVar(var_id);
                    let tid = self.intern_type(type_var_kind);
                    type_param_map.insert(*tp_name, tid);
                    let name_str = unsafe { (*self.pool.unwrap()).get(*tp_name).to_string() };
                    generic_param_infos.push(crate::semantic::GenericParamInfo {
                        name: name_str,
                        type_var: var_id,
                        bounds: Vec::new(),
                    });
                }
            }
            let struct_name_str = unsafe { (*self.pool.unwrap()).get(name).to_string() };
            self.register_generic_struct_legacy(&struct_name_str, generic_param_infos);
        }

        // Push type parameters into scope for field resolution
        if !type_param_map.is_empty() {
            self.type_param_stack.push(type_param_map);
        }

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

        // Pop type parameters
        if !generics.is_empty() {
            self.type_param_stack.pop();
        }

        // Register the struct type
        let struct_type = ArenaTypeKind::Struct(name, field_types);
        let tid = self.intern_type(struct_type);
        self.named_types.insert(name, tid);

        ((), WalkControl::Continue)
    }

    fn visit_enum_declaration(
        &mut self, arena: &Arena<Node>, id: NodeId, name: SymbolId,
        variants: &[NodeId], _is_public: bool, generics: &[NodeId],
    ) -> ((), WalkControl) {
        self.register_declaration(DeclarationKind::Enum, name, id);

        // Process generic type parameters
        let mut type_param_map = HashMap::new();
        if !generics.is_empty() {
            let mut generic_param_infos = Vec::new();
            for &g in generics {
                if let Node::Identifier { name: tp_name, .. } = arena.get(g) {
                    let var_id = self.next_type_var;
                    self.next_type_var += 1;
                    let type_var_kind = ArenaTypeKind::TypeVar(var_id);
                    let tid = self.intern_type(type_var_kind);
                    type_param_map.insert(*tp_name, tid);
                    let name_str = unsafe { (*self.pool.unwrap()).get(*tp_name).to_string() };
                    generic_param_infos.push(crate::semantic::GenericParamInfo {
                        name: name_str,
                        type_var: var_id,
                        bounds: Vec::new(),
                    });
                }
            }
            let enum_name_str = unsafe { (*self.pool.unwrap()).get(name).to_string() };
            self.register_generic_enum_legacy(&enum_name_str, generic_param_infos);
            self.type_param_stack.push(type_param_map);
        }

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

        if !generics.is_empty() {
            self.type_param_stack.pop();
        }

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
                self.set_node_type(id, tk);
            }
        } else {
            let tv = self.new_type_var();
            self.set_node_type(id, tv);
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
            let decl_type = self.node_types.get(&decl.node).cloned();
            let decl_scope = decl.scope;
            if let Some(dt) = decl_type {
                self.set_node_type(id, dt);
            } else {
                self.set_node_type(id, ArenaTypeKind::Unknown);
            }
            if let (Some(own_scope), Some(ref mut caps)) =
                (self.closure_own_scope, &mut self.active_captures)
            {
                if decl_scope != own_scope {
                    let mut is_descendant = false;
                    let mut s = Some(own_scope);
                    while let Some(sid) = s {
                        if sid == decl_scope { is_descendant = true; break; }
                        s = self.scopes[sid.0].parent;
                    }
                    if !is_descendant {
                        let name_str = unsafe { (*self.pool.unwrap()).get(name) }.to_string();
                        if !caps.iter().any(|(n, _)| n == &name_str) {
                            caps.push((name_str, "borrow".to_string()));
                        }
                    }
                }
            }
        } else {
            // Check if it's a named type (for enum variants, struct names)
            if let Some(&tid) = self.named_types.get(&name) {
                if let Some(ty) = self.types.get(tid.0) {
                    self.set_node_type(id, ty.clone());
                } else {
                    self.set_node_type(id, ArenaTypeKind::Unknown);
                }
            } else {
                let name_str = unsafe { (*self.pool.unwrap()).get(name) };
                self.error(format!("متغير غير معرّف: {}", name_str), Some(id));
                self.set_node_type(id, ArenaTypeKind::Unknown);
            }
        }
        ((), WalkControl::Continue)
    }

    fn visit_number_literal(&mut self, _arena: &Arena<Node>, id: NodeId, _value: i64) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.set_node_type(id, ArenaTypeKind::Number);
        ((), WalkControl::Continue)
    }

    fn visit_float_literal(&mut self, _arena: &Arena<Node>, id: NodeId, _value: f64) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.set_node_type(id, ArenaTypeKind::Float);
        ((), WalkControl::Continue)
    }

    fn visit_string_literal(&mut self, _arena: &Arena<Node>, id: NodeId, _value: SymbolId) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.set_node_type(id, ArenaTypeKind::Str);
        ((), WalkControl::Continue)
    }

    fn visit_bool_literal(&mut self, _arena: &Arena<Node>, id: NodeId, _value: bool) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.set_node_type(id, ArenaTypeKind::Boolean);
        ((), WalkControl::Continue)
    }

    fn visit_char_literal(&mut self, _arena: &Arena<Node>, id: NodeId, _value: char) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.set_node_type(id, ArenaTypeKind::Char);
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
            self.set_node_type(id, et.clone());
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
                self.set_node_type(id, vt.clone());
                // Phase 3: Check return type matches function return type
                if let Some(expected_ret) = self.current_function_return {
                    let expected = self.types.get(expected_ret.0).cloned().unwrap_or(ArenaTypeKind::Unknown);
                    self.check_type_compatible(&expected, &vt, Some(id));
                }
            }
        } else {
            self.set_node_type(id, ArenaTypeKind::Void);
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
            self.set_node_type(variable, ArenaTypeKind::Number);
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

        // Check for generic function call
        if let Node::Identifier { name: fn_name, .. } = arena.get(function) {
            let fn_name_str = unsafe { (*self.pool.unwrap()).get(*fn_name) };
            if self.has_generic_function_legacy(&fn_name_str) {
                let concrete_types: Vec<String> = arg_types.iter()
                    .map(|t| self.arena_type_kind_name(t))
                    .collect();
                if !concrete_types.is_empty() {
                    self.instantiation_requests.push((fn_name_str.to_string(), concrete_types));
                }
            }
        }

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

        self.set_node_type(id, return_type);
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
            self.set_node_type(id, result);
        } else if lt != ArenaTypeKind::Unknown {
            self.set_node_type(id, lt);
        } else {
            self.set_node_type(id, rt);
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
                self.set_node_type(id, ArenaTypeKind::Boolean);
            },
            "-" => {
                if rt.is_numeric() || rt == ArenaTypeKind::Unknown {
                    self.set_node_type(id, rt);
                } else {
                    self.error(format!("عامل السالب (-) يتطلب رقماً وليس {:?}", rt), Some(right));
                    self.set_node_type(id, ArenaTypeKind::Unknown);
                }
            },
            _ => {
                self.set_node_type(id, rt);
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
            ArenaTypeKind::Ref(inner_tid, _) => {
                if let Some(inner_kind) = self.types.get(inner_tid.0) {
                    if let ArenaTypeKind::Struct(_sname, fields) = inner_kind {
                        fields.iter().find(|(fn_, _)| *fn_ == field)
                            .and_then(|(_, tid)| self.types.get(tid.0).cloned())
                            .unwrap_or(ArenaTypeKind::Unknown)
                    } else {
                        ArenaTypeKind::Unknown
                    }
                } else {
                    ArenaTypeKind::Unknown
                }
            },
            _ => ArenaTypeKind::Unknown,
        };
        self.set_node_type(id, field_type);
        ((), WalkControl::Continue)
    }

    fn visit_method_call(
        &mut self, arena: &Arena<Node>, id: NodeId, object: NodeId, method: SymbolId,
        arguments: &[NodeId],
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, object);
        for &a in arguments { self.visit_node(arena, a); }

        // Check for generic method call
        let method_name = self.pool_str(method).to_string();
        if self.has_generic_function_legacy(&method_name) {
            let arg_types: Vec<ArenaTypeKind> = arguments.iter()
                .filter_map(|a| self.node_types.get(a).cloned())
                .collect();
            let concrete_types: Vec<String> = arg_types.iter()
                .map(|t| self.arena_type_kind_name(t))
                .collect();
            if !concrete_types.is_empty() {
                self.instantiation_requests.push((method_name, concrete_types));
            }
        }

        self.set_node_type(id, ArenaTypeKind::Unknown);
        ((), WalkControl::Continue)
    }

    fn visit_struct_field_value(
        &mut self, arena: &Arena<Node>, id: NodeId, _name: SymbolId, value: NodeId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, value);
        let vt = self.node_types.get(&value).cloned().unwrap_or(ArenaTypeKind::Unknown);
        self.set_node_type(id, vt);
        ((), WalkControl::Continue)
    }

    fn visit_reference_expression(
        &mut self, arena: &Arena<Node>, id: NodeId, target: NodeId, _mutable: bool,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, target);
        let tt = self.node_types.get(&target).cloned().unwrap_or(ArenaTypeKind::Unknown);
        let tid = self.intern_type(tt);
        self.set_node_type(id, ArenaTypeKind::Ref(tid, _mutable));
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
        self.set_node_type(id, inner);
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

        // Check for generic struct instantiation
        let name_str = self.pool_str(name);
        if name_str.contains('<') && name_str.contains('>') {
            let concrete_type_names: Vec<String> = self.extract_generic_params(name_str);
            if !concrete_type_names.is_empty() {
                let base_name = name_str.split('<').next().unwrap_or("").to_string();
                self.instantiation_requests.push((base_name.clone(), concrete_type_names.clone()));

                // Build instantiated struct type and register in named_types
                if let Some(&base_tid) = self.named_types.values().find(|tid| {
                    if let ArenaTypeKind::Struct(sname, _) = &self.types[(*tid).0] {
                        self.pool_str(*sname) == base_name
                    } else if let ArenaTypeKind::Generic(sname, _) = &self.types[(*tid).0] {
                        self.pool_str(*sname) == base_name
                    } else {
                        false
                    }
                }) {
                    if let ArenaTypeKind::Struct(sname, base_fields) = self.types[base_tid.0].clone() {
                        let generic_infos = self.generic_structs.get(&base_name).cloned();
                        let mut substituted_fields = Vec::new();
                        for (f_name, f_tid) in &base_fields {
                            let mut new_tid = *f_tid;
                            if let Some(ref infos) = generic_infos {
                                for (pi, info) in infos.iter().enumerate() {
                                    {
                                    let vid = info.type_var;
                                        if self.types[f_tid.0] == ArenaTypeKind::TypeVar(vid) {
                                            if let Some(ref type_name) = concrete_type_names.get(pi) {
                                                let concrete_kind = Self::type_name_to_kind(type_name);
                                                new_tid = self.intern_type(concrete_kind);
                                            }
                                        }
                                    }
                                }
                            }
                            substituted_fields.push((*f_name, new_tid));
                        }
                        let instantiated = ArenaTypeKind::Struct(sname, substituted_fields);
                        let inst_tid = self.intern_type(instantiated);
                        self.named_types.insert(name, inst_tid);
                    }
                }
            }
        }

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
                self.set_node_type(id, resolved);
            },
            _ => {
                self.set_node_type(id, struct_type);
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
            self.set_node_type(id, tk);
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
        self.set_node_type(id, kind);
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
        self.set_node_type(id, array_type);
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
        self.set_node_type(id, elem_type);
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
        let _outer_scope = self.current_scope;
        let saved_boundary = self.closure_capture_boundary;
        let saved_own_scope = self.closure_own_scope;
        let saved_captures = self.active_captures.take();
        self.closure_capture_boundary = Some(self.scopes[self.current_scope.0].parent.unwrap_or(self.current_scope));
        self.closure_own_scope = Some(self.current_scope);
        self.active_captures = Some(Vec::new());
        self.visit_node(arena, body);
        if let Some(captures) = self.active_captures.take() {
            if !captures.is_empty() {
                self.closure_captures.insert(id, captures);
            }
        }
        self.closure_capture_boundary = saved_boundary;
        self.closure_own_scope = saved_own_scope;
        self.active_captures = saved_captures;
        self.pop_scope();
        let body_type = self.node_types.get(&body).cloned().unwrap_or(ArenaTypeKind::Void);
        let ret_tid = self.intern_type(body_type);
        let func_type = ArenaTypeKind::Function(param_types, ret_tid);
        self.set_node_type(id, func_type);
        ((), WalkControl::Continue)
    }

    fn visit_pattern_identifier(
        &mut self, _arena: &Arena<Node>, id: NodeId, name: SymbolId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.register_declaration(DeclarationKind::Variable, name, id);
        let tv = self.new_type_var();
        self.set_node_type(id, tv);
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
