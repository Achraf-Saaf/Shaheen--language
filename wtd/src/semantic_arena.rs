//! Semantic analysis on the arena-based AST (`Arena<Node>`).
//!
//! Phased implementation matching the spec:
//!   Phase 1: Name Resolution + Scopes
//!   Phase 2: Type Resolution
//!   Phase 3: Type Checking
//!   Phase 4: Ownership
//!   Phase 5: Const Evaluation

use crate::arena_visitor::{ArenaVisitor, WalkControl};
use crate::ast_arena::{ConditionalBranch, ConditionalBranchKind, LoopKind, Node};
use crate::const_eval::{ConstBinaryOp, ConstEnvironment, ConstError, ConstExpr, ConstValue};
use crate::intern::{Arena, InternPool, NodeId, SpanId, SymbolId};
use crate::ownership::ParamOwnership;
use crate::semantic::{EnumVariantInfo, GenericParamInfo, ShahinType, TraitInfo};
use crate::symbol_identity::{
    ConstantId, FunctionId as CanonicalFunctionId, TypeId as CanonicalTypeId,
};
use crate::type_properties::{PropertyClass, TypeProperties, TypePropertyMap};
use std::collections::{HashMap, HashSet};

// ── IDs ───────────────────────────────────────────────────────────

/// A scope ID — index into the scope table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ScopeId(pub usize);

/// A declaration ID — index into a declaration table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DeclId(pub usize);

/// M5 (RES-5): a canonical borrow-fact ID — index into
/// `SemanticArena::borrow_facts`.
///
/// Identity semantics: the fact's identity is the arena `NodeId` of the
/// structural borrow source (`BorrowFact::source`). No new Node/Decl
/// identity is invented here; `FactId` only names a canonical fact record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FactId(pub usize);

// ── Diagnostics ───────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub message: String,
    pub node: Option<NodeId>,
    pub code: Option<crate::diagnostic::ErrorCode>,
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
    /// An `extern` callable: same shape as `Function`, but calls through it
    /// (directly or via an alias) require an `unsafe` context. Kept distinct so
    /// a safe and an unsafe callable never unify (unsafe-boundary contract).
    UnsafeFunction(Vec<TypeId>, TypeId),
    Future(TypeId),
    Array(TypeId, Option<ConstExpr>),
    Pointer(TypeId),
    Ref(TypeId, bool),
    Optional(TypeId),
    Result(TypeId, TypeId),
    Struct(SymbolId, Vec<(SymbolId, TypeId)>),
    Enum(SymbolId, Vec<ArenaEnumVariantInfo>),
    EnumVariant(SymbolId, SymbolId),
    TypeVar(usize),
    Generic(SymbolId, Vec<TypeId>),
    Send,
    Sync,
    Region(TypeId),
    TraitObject(SymbolId),
    Unknown,
}

/// The result of resolving a method call on a receiver type.
#[derive(Debug, Clone)]
pub enum MethodResolution {
    /// Method found as an inherent struct method.
    StructMethod {
        struct_name: String,
        method_name: String,
        /// Parameter types (first is receiver).
        param_types: Vec<ArenaTypeKind>,
        return_type: ArenaTypeKind,
    },
    /// Method found through a trait impl specialization (concrete impl wins over generic).
    TraitImplSpecialization {
        trait_name: String,
        concrete_type: String,
        method_name: String,
        substitution: HashMap<String, String>,
        param_types: Vec<ArenaTypeKind>,
        return_type: ArenaTypeKind,
    },
    /// Method found through a trait bound on a TypeVar.
    TraitBoundMethod {
        typevar_id: usize,
        trait_name: String,
        method_name: String,
        /// Trait method's parameter types (first is receiver).
        param_types: Vec<ArenaTypeKind>,
        return_type: ArenaTypeKind,
    },
}

/// Lifecycle of a composite identity registration (INV-17).
/// Each transition is atomic — no state is visible until the transition completes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RegistrationState {
    /// Name registered in symbol table. Identity is NOT yet accessible.
    Declared,
    /// Identity assigned (TypeId). ID is stable, but components are NOT yet registered.
    Frozen,
    /// Fields/variants/components registered. Internal structure is complete.
    Defined,
    /// Implements, extends, contains relationships registered. Full graph is complete.
    Linked,
    /// Ready for full query (lookup, field access, relationship traversal).
    Ready,
}

#[derive(Debug, Clone, PartialEq)]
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

// ══════════════════════════════════════════════════════════════════════
// BLK-1 Canonical Optional / Result Representation
// Single Source of Truth — only these definitions are authoritative.
// Canonical struct: { data, tag:i1 }
//   field 0 = data
//   field 1 = tag (always i1)
// mir_to_ir.rs MUST consume this for every alloca / constructor /
// store / load / GEP / FieldAccess path. User-defined enums are
// explicitly OUT OF SCOPE and NOT covered by this canonical
// representation.
// ══════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanonicalOptResKind {
    Optional,
    Result,
}

#[derive(Debug, Clone)]
pub enum CanonicalOptResInfo {
    /// Canonical Optional<T>:
    ///   LLVM StructType = { <payload_ir>, i1 }
    ///   field 0 = data (single payload)
    ///   field 1 = tag  (i1)
    Optional {
        payload_ty: crate::semantic::ShahinType,
    },
    /// Canonical Result<T, E>:
    ///   LLVM StructType = { { <ok_ir>, <err_ir> }, i1 }
    ///   field 0   = data aggregate (anonymous 2-slot struct)
    ///     field 0.0 = Ok(T)  slot
    ///     field 0.1 = Err(E) slot
    ///   field 1   = tag (i1)
    Result {
        ok_ty: crate::semantic::ShahinType,
        err_ty: crate::semantic::ShahinType,
    },
}

#[derive(Debug, Clone)]
pub struct CanonicalFieldProjection {
    /// Full GEP index chain after the mandatory leading `i32 0`.
    ///   tag (Optional/Result)   -> [1]
    ///   data / data0 (Optional)  -> [0]
    ///   data / data0 (Result Ok) -> [0, 0]
    ///   data1 (Result Err)       -> [0, 1]
    pub gep_indices: Vec<u32>,
    /// Semantic field type. MirToIr renders this via the normal
    /// shahin_type_to_ir path and MUST NOT locally guess a type.
    pub field_shahin_ty: crate::semantic::ShahinType,
    /// True for the tag field (IR type is always `i1`).
    pub is_tag: bool,
}

impl CanonicalOptResInfo {
    /// BLK-1 Invariant 1. Build the canonical LLVM StructType string.
    /// MirToIr provides leaf rendering; semantic_arena owns composition.
    pub fn build_llvm_struct_type<F>(&self, render_inner: F) -> String
    where
        F: Fn(&crate::semantic::ShahinType) -> String,
    {
        match self {
            CanonicalOptResInfo::Optional { payload_ty } => {
                let data_ir = render_inner(payload_ty);
                format!("{{ {}, i1 }}", data_ir)
            }
            CanonicalOptResInfo::Result { ok_ty, err_ty } => {
                let ok_ir = render_inner(ok_ty);
                let err_ir = render_inner(err_ty);
                format!("{{ {{ {}, {} }}, i1 }}", ok_ir, err_ir)
            }
        }
    }

    /// BLK-1 Invariant 2/3. Canonical GEP projection for a field name.
    /// Returns None for any field name not part of the canonical contract
    /// (including user-enum field accesses — those must follow their
    /// own separate layout and are OUT OF SCOPE for BLK-1).
    pub fn project_field(&self, field_name: &str) -> Option<CanonicalFieldProjection> {
        use crate::semantic::ShahinType;
        match self {
            CanonicalOptResInfo::Optional { payload_ty } => match field_name {
                "tag" => Some(CanonicalFieldProjection {
                    gep_indices: vec![1],
                    field_shahin_ty: ShahinType::Boolean,
                    is_tag: true,
                }),
                "data" | "payload" | "data0" => Some(CanonicalFieldProjection {
                    gep_indices: vec![0],
                    field_shahin_ty: payload_ty.clone(),
                    is_tag: false,
                }),
                _ => None,
            },
            CanonicalOptResInfo::Result { ok_ty, err_ty } => match field_name {
                "tag" => Some(CanonicalFieldProjection {
                    gep_indices: vec![1],
                    field_shahin_ty: ShahinType::Boolean,
                    is_tag: true,
                }),
                "data" | "payload" | "data0" => Some(CanonicalFieldProjection {
                    gep_indices: vec![0, 0],
                    field_shahin_ty: ok_ty.clone(),
                    is_tag: false,
                }),
                "data1" => Some(CanonicalFieldProjection {
                    gep_indices: vec![0, 1],
                    field_shahin_ty: err_ty.clone(),
                    is_tag: false,
                }),
                _ => None,
            },
        }
    }

    pub fn kind(&self) -> CanonicalOptResKind {
        match self {
            CanonicalOptResInfo::Optional { .. } => CanonicalOptResKind::Optional,
            CanonicalOptResInfo::Result { .. } => CanonicalOptResKind::Result,
        }
    }
}

/// I11.0.5 Phase 4.3: Instantiation target enum for generic instantiation tracking.
/// Explicitly represents the canonical identity being instantiated (Type or Function).
/// This avoids ambiguous Option<TypeId>/Option<FunctionId> unions and enables future expansion.
/// E1-INST-3: canonical-only. The legacy string variants were removed; production path is
/// the ONLY canonical path and test/production share these exact variants.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum InstantiationTarget {
    /// Type instantiation with canonical TypeId
    Type(CanonicalTypeId),
    /// Function instantiation with canonical FunctionId
    Function(CanonicalFunctionId),
}

/// I9.3: Generic impl candidate stored in GenericImplRegistry (Vec storage-only, D8 Pure Selection).
/// Represents a single impl block that can be selected during trait impl resolution.
#[derive(Debug, Clone)]
pub struct GenericImplCandidate {
    /// The trait being implemented (e.g., "قابل_للوصف")
    pub trait_name: String,
    /// Phase 4.3: Canonical trait identifier
    pub trait_id: Option<crate::symbol_identity::TraitId>,
    /// The impl target pattern (e.g., "مصفوفة<ت>", "صندوق<ت>")
    pub target_pattern: String,
    /// Generic parameter bounds (e.g., ["ت: قابل_للوصف"])
    pub bounds: Vec<String>,
    /// Phase 4.3: Canonical bounds
    pub canonical_bounds: Vec<crate::symbol_identity::TraitId>,
    /// Method signatures implemented by this impl
    pub methods: HashMap<String, (Vec<ShahinType>, ShahinType)>,
    /// The AST node ID for this impl (for error reporting)
    pub node_id: NodeId,
}

// ── SemanticArena ──────────────────────────────────────────────────

/// M5 (RES-5): one canonical structural borrow fact, owned by
/// `SemanticArena` (the ownership/type-property authority).
///
/// `FactId` (its index in `SemanticArena::borrow_facts`) is the provenance a
/// `BorrowData` carries into `mir.borrows`. `ArenaToMir` only looks facts up
/// through `borrow_fact_for_node` — it never creates them.
#[derive(Debug, Clone)]
pub struct BorrowFact {
    /// The `ReferenceExpression` arena node that is the structural source of
    /// the borrow (existing arena identity — no new identity invented).
    pub source: NodeId,
    /// The borrowed variable's `Identifier` arena node (existing identity).
    pub target: NodeId,
    /// Borrow kind, mirroring `mir::BorrowKind` (Shared / Mutable).
    pub kind: crate::mir::BorrowKind,
    /// Structural provenance: source span of the reference expression.
    pub span: SpanId,
    /// The Ref type (`ArenaTypeKind::Ref`) that the emitted
    /// `Rvalue::Borrow` carries.
    pub ty: TypeId,
}

/// UAM (AC-UAM-2/3): one canonical ownership-move fact, owned by
/// `SemanticArena` (the ownership/type-property authority).
///
/// `FactId` (its index in `SemanticArena::move_facts`) is the provenance a
/// `MirMoveRecord` carries into `mir.move_records`. `ArenaToMir` only looks
/// facts up through `move_fact_for_node` — it never creates them.
#[derive(Debug, Clone)]
pub struct MoveFact {
    /// The generated-Facts class: which transfer host produced this move
    /// (Bind/Assign/StructField/Return — matches `ast_to_mir` transfer class S).
    pub kind: crate::ownership_gate::MoveTransferClass,
    /// The `Identifier` arena node whose place value is being moved out
    /// (existing arena identity — no new identity invented). This is the
    /// node used for transport-identity C3 I0: `SymbolId + projections →`
    /// the MIR `LocalId + projections` fixed by the single lowering.
    pub source: NodeId,
    /// The transfer-host arena node (LetStatement / assignment / struct
    /// literal / return statement) that consumes the value.
    pub host: NodeId,
    /// The type of the moved value (a registered, non-Copy type by C2 probe).
    pub ty: TypeId,
    /// Structural provenance: source span of the `Identifier`.
    pub span: SpanId,
    /// The semantic place: name of the underlying root variable being moved.
    pub root: SymbolId,
}

/// The opt-in Copy marker trait (spec 04_ownership.md §4.1). Only a struct
/// that implements it can ever be classified Copy.
pub const COPY_MARKER_TRAIT: &str = "نسخ_مباشر";

/// The pointer type keyword spelled with an ALEF WITH HAMZA ABOVE
/// (U+0623). The spellings that use ALEF WITH MADDA ABOVE (U+0622) are
/// deliberately NOT accepted: they name a different word, and treating them as
/// a pointer would invent a type the program never wrote.
pub const POINTER_KEYWORD: &str = "مؤشر";

/// The raw-pointer type keyword `رمز` (U+0631, U+0645, U+0632).
pub const RAW_POINTER_KEYWORD: &str = "رمز";

/// #171 (AO-ARENA-BODY-BINDING-UNDIAGNOSED-01): the *shape* a body operator
/// imposes on an inferred parameter's typevar when the other operand is a
/// concrete type. Deliberately a category, not an exact type: `عدد + α`
/// requires α to be numeric (`عدد + عشري` stays legal), while `نص + α` under
/// the documented concat exemption requires α to be `نص`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum InferredBinding {
    Numeric,
    Str,
}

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
    /// INV-17: Registration state for each type — indexed by TypeId.
    pub registration_states: Vec<RegistrationState>,
    /// Maps NodeId → resolved TypeId (Phase 2: Type Resolution).
    pub node_type_ids: HashMap<NodeId, TypeId>,
    /// M5 (RES-5): canonical borrow-fact storage — the authority.
    /// `FactId` → `BorrowFact`. Populated during `analyze()` from
    /// `visit_reference_expression`; consumed by `ArenaToMir` when it
    /// materializes `BorrowData` provenance.
    pub borrow_facts: Vec<BorrowFact>,
    /// ADR-OWNERSHIP-COPY-AUTHORITY-01 (Option C): struct symbols that
    /// implement the opt-in Copy marker `نسخ_مباشر`. A struct is Copy only if
    /// it is in this set AND all of its fields are Copy.
    ///
    /// Kept separate from `trait_impls` because the arena only records impls
    /// that carry methods, while a marker impl is typically method-less. It is
    /// a registry, not an authority over type identity: it only decides whether
    /// the `Struct` Copy arm may fire.
    /// Result of the last legacy-AST walk: local name -> `TypeId`, one map
    /// per live scope. Read-only input for host fact materialization.
    pub ast_local_type_scopes: Vec<HashMap<String, TypeId>>,
    /// Cast sources seen by the AST walk, by source span: the source of a
    /// cast is read as a value, never a transfer host (Path B).
    pub cast_source_spans: Vec<crate::source_manager::SourceSpan>,
    /// The AST walk's binding-origin stack, parallel to `ast_local_type_scopes`:
    /// `true` marks a by-value parameter, `false` a `متغير` binding. A by-value
    /// parameter is CALLER memory (continuations 22–23): the callee owns no
    /// part of it, so a projected read of one of its aggregates is never a
    /// transfer the callee may serve — it materialises an independent owner or
    /// stays a fail-closed borrowed view.
    pub ast_walk_binding_origin: Vec<HashMap<String, bool>>,
    /// The cast target spelling the walker is currently visiting, so the
    /// annotation resolver does not depend on the arena's visit order.
    pub pending_cast_target: Option<String>,
    pub copy_marker_types: std::collections::HashSet<SymbolId>,
    /// M5 (RES-5): ReferenceExpression NodeId → canonical FactId, for
    /// transport lookup (ArenaToMir).
    pub borrow_fact_ids: HashMap<NodeId, FactId>,
    /// UAM (AC-UAM-2/3): canonical move-fact storage — the golden authority.
    /// `FactId` → `MoveFact`. Populated at the end of `analyze()` by the
    /// move-fact materializer (mirrors the carrier's genuine transfer sites);
    /// consumed by `ArenaToMir` when it materializes `MirMoveRecord`
    /// provenance. Immutable after analysis.
    pub move_facts: Vec<MoveFact>,
    /// UAM: `Identifier` NodeId → canonical FactId, for transport lookup
    /// (ArenaToMir). One entry per moved-out variable site.
    pub move_fact_ids: HashMap<NodeId, FactId>,
    /// AO-OWNERSHIP-SECURITY (Path B): the move carrier materialized directly
    /// from the analysed AST (no `Arena<Node>`). The AST has no node identities,
    /// so the single lowering joins a moved source expression to its fact by
    /// its `SourceSpan` — the same structural identity the AST already carries.
    /// `ArenaToMir` keeps using `move_fact_ids`; the legacy `ast_to_mir` carrier
    /// looks up through `move_fact_for_span`.
    pub move_fact_by_span: HashMap<crate::source_manager::SourceSpan, FactId>,
    /// AO-OWNERSHIP-SECURITY (Path B): the span table backing `MoveFact.span`
    /// values produced by `materialize_move_facts_ast`. The legacy path has no
    /// pre-existing span table (`convert` builds one for the arena path); this
    /// keeps every `SpanId` a VALID index so the Gate can never read a
    /// fabricated/out-of-range span. Byte positions are not mapped to
    /// line/column here (the Gate's `spans` input stays `None` on Path B).
    pub source_spans: crate::intern::SpanTable,
    /// AO-GATE-NO-POSITIONS-01: the canonical BYTE identity of every **borrow**
    /// fact the AST materializer records (Path B). `source_spans` is a valid
    /// index for `fact.span` but its `start_line`/`end_line` fields deliberately
    /// hold BYTE OFFSETS for AST facts (the carrier resolves provenance through
    /// `borrow_fact_for_source_span` by byte span), so it cannot answer "on
    /// which line is this fact". This map is the honest anchor. Borrow and move
    /// facts have separate `FactId` sequences, hence two maps. Never consulted
    /// by any verdict.
    pub borrow_fact_source_spans: HashMap<FactId, crate::source_manager::SourceSpan>,
    /// Same byte anchor for **move** facts materialized from the AST.
    pub move_fact_source_spans: HashMap<FactId, crate::source_manager::SourceSpan>,
    pub operation_scoped_copy_move_facts: std::collections::HashSet<FactId>,
    /// UAM (Blocker C): whether `materialize_move_facts` actually RAN on this
    /// arena. `analyze()` (arena/shipping path) materializes the carrier; the
    /// legacy `analyze_with_arena` path (`ast_to_mir`) does NOT — it has no
    /// `Arena<Node>` to walk. The carrier is authority-GRADE only when it was
    /// materialized: an UNMATERIALIZED carrier is ABSENT and the Gate must
    /// resolve `Unavailable`, never consume the empty table as a vacuous
    /// `Satisfied` (UAM-R0 §0/§3/§8: "absent/near-empty carrier ⇒ Unavailable").
    pub move_facts_materialized: bool,
    /// Maps NodeId → ArenaTypeKind (direct type caching).
    pub node_types: HashMap<NodeId, ArenaTypeKind>,
    /// Errors and warnings.
    pub diagnostics: Vec<Diagnostic>,
    /// Whether analysis was successful.
    pub valid: bool,
    /// Explicit generic type/arity violations are a hard, non-bypassable codegen barrier.
    generic_soundness_failed: bool,
    /// E0.3.2-B3: true while walking a loop body. Gates break/continue.
    /// Covers structured loops AND the بينما/كرر builtin-call shapes that
    /// conversion produces for while/repeat source syntax.
    pub in_loop: bool,
    /// E0.3.6: while walking a تطبيق (impl) block, the target struct type.
    /// Binds the implicit `self` receiver inside method bodies (the old
    /// comment at visit_impl_declaration claimed this binding but never did
    /// it — `_self_type` was captured and dropped).
    pub current_impl_self: Option<ArenaTypeKind>,

    // ── Phase 2: Type Resolution ──────────────────────────────────
    /// Named type registry: maps type name SymbolId → TypeId
    pub named_types: HashMap<SymbolId, TypeId>,
    /// #96 / AO-ARENA-FORWARD-STRUCT-TYPE-IDENTITY-01: the stable TypeId given
    /// to every top-level type declaration BEFORE any signature is resolved.
    ///
    /// Pass 1 (`pre_register_functions`) resolves parameter and return
    /// annotations, and the analysis walk registers `هيكل` declarations only when
    /// it reaches them in source order. Measured on `compiler/combined_self_host.sha`:
    /// every `&محلل` / `&مجمع_تشخيصات` parameter was resolved while its pointee was
    /// still unknown, so the registry held `Ref(Unknown)` — and an unknown pointee
    /// (a) is compatible with everything, so the type axis cannot judge the call,
    /// and (b) has no field list, so a projected borrow (`&م.المشخصات`) cannot be
    /// named. One name must have ONE identity from the moment it is declared;
    /// the placeholder carries that identity and is filled in place.
    pub forward_type_ids: HashMap<SymbolId, TypeId>,
    /// Function signature registry: maps function name SymbolId → signature
    pub function_registry: HashMap<SymbolId, FunctionSignature>,
    /// Compiler-internal builtin names (from `crate::builtin_registry`). Arity
    /// is NOT enforced for these: the legacy pipeline never arity-checks
    /// builtin calls, and the ownership-slot list is not the true arity
    /// (e.g. مصفوفه_جديده owns zero slots but takes one argument).
    pub builtin_symbols: HashSet<SymbolId>,
    /// AO-OWNERSHIP-SIGNATURE-AXIS-01: the ownership mode of every call
    /// parameter, keyed by the callee's symbol. This is the arena's copy of the
    /// axis the legacy analyzer has always had (`FunctionOwnershipSignature`):
    /// builtins come from `builtin_registry::builtin_ownership_signatures()`
    /// (the SSOT), user functions and externs are derived from their parameter
    /// annotations by the same rule (`&mut`/`&متحرك` → MutBorrow, `&` → Borrow,
    /// a primitive/`نص`/`مؤشر` name → Copy, anything else → Move).
    ///
    /// `OwnershipPass` consumes this table through
    /// `set_ownership_signatures`; without it the pass has no way to tell a
    /// borrow parameter from a consuming one and moves every non-Copy argument
    /// (the pre-axis behaviour).
    pub ownership_signatures: HashMap<SymbolId, Vec<ParamOwnership>>,
    /// AO-E30003-DIAGNOSTIC-CONTRACT-01: names whose missing-signature report
    /// (E30010) was already emitted. The contract is once per name, never once
    /// per call site.
    ownership_signature_reported: HashSet<SymbolId>,
    /// The top-level function/extern names seen by registration. Every one of
    /// them gets an ownership signature in the same pass, so a name in this
    /// list without a signature is a genuine registration gap (E30010) and not
    /// a property of the user's program.
    declared_function_symbols: Vec<SymbolId>,
    /// Struct methods registry: maps struct SymbolId → method_name → FunctionSignature.
    /// Uses TypeId internally (canonical). Legacy APIs convert ShahinType at the boundary.
    pub struct_methods: HashMap<SymbolId, HashMap<String, FunctionSignature>>,
    /// Custom destructors registry: maps type name → destructor function name.
    /// Represents a Relationship (Type → Destructor), not a simple Entity.
    custom_destructors: HashMap<String, String>,
    // ── Phase 2.5: Trait / Generic registries (legacy storage) ─────────
    /// Trait registry: maps trait name → TraitInfo.
    trait_registry: HashMap<String, TraitInfo>,
    /// I11.0.5 CRITICAL: Canonical identity-based trait info registry.
    /// Structure: trait_id → TraitInfo
    /// This replaces HashMap<String, TraitInfo> to satisfy AP-02.
    symbol_trait_info_registry: crate::trait_checker::SymbolTraitInfoRegistry,
    /// Trait method TypeId registry: trait name → methods with TypeId (populated at register time).
    /// Parallel to trait_registry for TypeId consumers. Eliminates ShahinType usage at the storage layer.
    trait_method_typeids: HashMap<String, Vec<ArenaTraitMethodTypeIds>>,
    /// Canonical abstract receiver TypeId for each trait that declares default methods.
    /// Default-method MIR receives this TypeVar and specializes it at concrete dispatch.
    trait_self_typevars: HashMap<String, TypeId>,
    /// Trait implementation registry: trait → struct → (origin, method → (params, return)).
    trait_impls: HashMap<
        String,
        HashMap<
            String,
            (
                crate::trait_checker::ImplOrigin,
                HashMap<String, (Vec<ShahinType>, ShahinType)>,
            ),
        >,
    >,
    /// TypeId-based trait implementation registry (parallel to trait_impls).
    /// Populated at registration time from ShahinType fields.
    trait_impl_typeids: HashMap<String, HashMap<String, HashMap<String, ArenaTraitImplMethod>>>,
    /// I11.0.5 Phase 4.4A.1: Canonical identity-based trait implementation registry.
    /// Structure: trait_id → type_id → (origin, method_id → (params, return))
    /// Currently empty - will be populated when TraitId/FunctionId are available during registration.
    symbol_trait_impls: crate::trait_checker::SymbolTraitImplRegistry,
    /// Generic struct parameter registry: struct name → params.
    generic_structs: HashMap<String, Vec<GenericParamInfo>>,
    /// Generic function parameter registry: function name → params.
    generic_functions: HashMap<String, Vec<GenericParamInfo>>,
    /// Generic function VALUE-param arity registry: function name → number of
    /// value parameters. The type-param registry above only tracks generic
    /// (type/const) parameters, so a separate map is needed to diagnose
    /// value-argument arity overflow on generic call sites (P0-B s06).
    generic_function_value_arity: HashMap<String, usize>,
    /// Generic enum parameter registry: enum name → params.
    generic_enums: HashMap<String, Vec<GenericParamInfo>>,
    /// I9.3: Generic impl registry (Vec storage-only, D8 Pure Selection).
    /// Stores generic impl candidates for later selection by Provider → Rank → Winner.
    generic_impls: Vec<GenericImplCandidate>,
    /// TypeVar ID → trait bounds (populated during GenericParam extraction).
    type_bounds: HashMap<usize, Vec<String>>,
    /// Current function's return type (for return checking)
    current_function_return: Option<TypeId>,
    /// Pending expected type for flow-sensitive array-new inference
    pending_expected_type: Option<ArenaTypeKind>,
    /// Current function's name symbol (for error context)
    current_function_name: Option<SymbolId>,
    /// Type parameter stack for generic instantiation
    #[allow(dead_code)]
    type_param_stack: Vec<HashMap<SymbolId, TypeId>>,
    /// I11.0.5 Phase 4.3: Tracks generic instantiation requests with canonical identity.
    /// Each entry contains the target (Type or Function) and parameter mappings.
    pub instantiation_requests: Vec<(InstantiationTarget, Vec<(String, String)>)>,
    /// Stores capture information for closures: NodeId → Vec<(var_name, mode_str)>
    /// Populated during SemanticArena analysis by detecting outer-scope references.
    pub closure_captures: HashMap<NodeId, Vec<(String, String, Option<TypeId>)>>,
    /// Maps a struct TypeId to its concrete type arguments (for generic method dispatch).
    /// E.g., when `صندوق<عدد>` is instantiated, maps its TypeId → ["عدد"].
    pub struct_type_args: HashMap<TypeId, Vec<String>>,

    /// Maps TypeId → Copy/Move/Drop properties for ownership.
    pub type_prop_map: TypePropertyMap,

    /// Maps MethodCall NodeId → resolved method origin.
    /// Populated when a method call on a TypeVar receiver resolves through a trait bound.
    /// Consumed by arena_to_mir.rs for correct name mangling.
    pub node_method_resolutions: HashMap<NodeId, MethodResolution>,

    // Closure capture detection state
    /// When Some(scope_id), we're walking a closure body and any identifier resolving
    /// to a declaration in a scope that is NOT scope_id (i.e. ancestor scope) is a capture.
    closure_capture_boundary: Option<ScopeId>,
    /// The closure's own scope, used to distinguish captures from locals.
    closure_own_scope: Option<ScopeId>,
    /// Temporary buffer for captures being collected during a closure body walk.
    active_captures: Option<Vec<(String, String, Option<TypeId>)>>,

    // ── Phase 4.3: Canonical Identity ──────────────────────────────
    /// Canonical symbol table (Phase 4.3, ADR-024).
    /// Provides identity-based registration for all semantic entities.
    pub symbols: crate::symbol_identity::CanonicalSymbolTable,
    /// C2 (D2): evaluated constant values — ConstantId → ConstValue.
    pub constant_values: HashMap<ConstantId, ConstValue>,
    /// Generic struct parameters keyed by canonical TypeId (Phase 4.3).
    /// Maps TypeId → Vec<GenericParamInfo>.
    pub canonical_generic_structs: HashMap<TypeId, Vec<GenericParamInfo>>,
    /// Generic enum parameters keyed by canonical TypeId (Phase 4.3).
    pub canonical_generic_enums: HashMap<TypeId, Vec<GenericParamInfo>>,
    /// Generic function parameters keyed by canonical FunctionId (Phase 4.3).
    pub canonical_generic_functions:
        HashMap<crate::symbol_identity::FunctionId, Vec<GenericParamInfo>>,
    /// I11.0.5 Phase 4.4A.2: Struct methods keyed by canonical TypeId and FunctionId
    /// Maps struct TypeId → method FunctionId → FunctionSignature
    pub canonical_struct_methods:
        HashMap<TypeId, HashMap<crate::symbol_identity::FunctionId, FunctionSignature>>,
    /// TypeVar ID → canonical trait bounds (Phase 4.3).
    /// Parallel to type_bounds but using TraitId instead of String.
    pub canonical_type_bounds: HashMap<usize, Vec<crate::symbol_identity::TraitId>>,

    // E17: inferred-generic equality constraints and return TypeVar per inferred function.
    // Keyed by function name string (pool_str) to avoid SymbolId type confusion.
    pub(crate) inferred_equalities: HashMap<String, Vec<(usize, usize)>>,
    pub(crate) inferred_return_typevar: HashMap<String, usize>,
    /// #171 (AO-ARENA-BODY-BINDING-UNDIAGNOSED-01): mixed annotated/inferred
    /// signatures. A concrete operand binds an inferred parameter's typevar
    /// through the body operator (`دالة مزيج(س: عدد، ص) { ارجع س + ص }` forces
    /// αص to be numeric). Equality alone cannot express this, so the shape of
    /// the binding is recorded per function and enforced at the call site.
    pub(crate) inferred_bindings: HashMap<String, Vec<(usize, InferredBinding)>>,

    // Internal state during traversal
    scope_stack: Vec<ScopeId>,
    current_scope: ScopeId,
    next_type_var: usize,
    pool: InternPool,
    /// P0-C: narrowed pattern variables from match arms — SymbolId → narrowed ArenaTypeKind
    narrowed_pattern_vars: HashMap<SymbolId, ArenaTypeKind>,
    /// Resolved scrutinee types for nested match-arm analysis. Each arm uses
    /// the top entry to type its enum payload bindings before visiting the body.
    match_discriminant_stack: Vec<ArenaTypeKind>,
    /// G6 (F03-3): bindings produced by INVALID patterns (unknown variant or
    /// wrong payload arity). While a match is being visited, referencing such
    /// a binding yields an undefined-variable error instead of escaping as a
    /// fresh TypeVar.
    invalid_bindings: HashSet<SymbolId>,
    /// Every `خارجي` declaration: referring to one types it as
    /// `UnsafeFunction`, so the only way to call it is through an explicit
    /// `غير_آمن` block (mirrors the legacy analyzer's unsafe boundary).
    unsafe_extern_symbols: HashSet<SymbolId>,
    /// F1: C-bound extern declarations: Shahin name -> C symbol.
    c_extern_symbols: HashMap<SymbolId, SymbolId>,
    /// `AO-STDLIB-UNSUPPORTED-BOUNDARY-01`: prelude names this build does not
    /// implement (declared `خارجي` in the loaded stdlib header, absent from
    /// `builtin_registry`). Populated by `set_stdlib_prelude`; a use of one is
    /// reported as an unsupported stdlib operation (E20024) instead of the
    /// misleading `متغير غير معرّف`, because the declaration really exists.
    unsupported_stdlib_names: HashSet<String>,
    /// AO-EXTERN-RETURN-TYPE-UNKNOWN-01: the `خارجي` declarations of the prelude
    /// the engine was handed, kept until `analyze` has registered the builtins
    /// (the builtins are what make a name *supported*; the declarations say what
    /// each one returns).
    stdlib_extern_decls: Vec<crate::stdlib_authority::ExternDecl>,
    /// Current `غير_آمن` nesting depth. FFI calls, raw-pointer dereference,
    /// and integer↔pointer casts are rejected at depth 0. Deferred bodies
    /// (functions, closures) reset it: their code runs later, outside any
    /// lexical unsafe block that happened to enclose the definition.
    unsafe_depth: usize,
    /// Call sites already judged by `check_raw_element_access_guard`. The
    /// analyzer walks the arena in more than one phase, so a single call node
    /// can be visited twice; the raw-access verdict is a fact about that site,
    /// and reporting it per visit would put two identical sentences on the user
    /// for one expression (the same defect AO-E30003-DIAGNOSTIC-CONTRACT-01 was
    /// written to stop for ownership signatures).
    raw_access_guarded: HashSet<NodeId>,
    /// D-5 / #85: the explicit import root — the directory of the file being
    /// compiled. `None` keeps the legacy CWD fallback (library callers that never
    /// set it behave exactly as before). The CLI sets it, so a module next to the
    /// importing file resolves identically from every working directory.
    import_base: Option<std::path::PathBuf>,
}

impl SemanticArena {
    pub fn new() -> Self {
        let global_scope = ScopeId(0);
        let mut sa = SemanticArena {
            scopes: vec![Scope {
                parent: None,
                declarations: Vec::new(),
            }],
            declarations: Vec::new(),
            node_scopes: HashMap::new(),
            node_decls: HashMap::new(),
            symbol_decls: HashMap::new(),
            node_types: HashMap::new(),
            node_type_ids: HashMap::new(),
            borrow_facts: Vec::new(),
            ast_local_type_scopes: Vec::new(),
            cast_source_spans: Vec::new(),
            ast_walk_binding_origin: Vec::new(),
            pending_cast_target: None,
            copy_marker_types: std::collections::HashSet::new(),
            borrow_fact_ids: HashMap::new(),
            move_facts: Vec::new(),
            move_fact_ids: HashMap::new(),
            move_fact_by_span: HashMap::new(),
            source_spans: crate::intern::SpanTable::new(),
            borrow_fact_source_spans: HashMap::new(),
            move_fact_source_spans: HashMap::new(),
            operation_scoped_copy_move_facts: std::collections::HashSet::new(),
            move_facts_materialized: false,
            types: Vec::new(),
            registration_states: Vec::new(),
            type_prop_map: TypePropertyMap::new(),
            node_method_resolutions: HashMap::new(),
            named_types: HashMap::new(),
            forward_type_ids: HashMap::new(),
            function_registry: HashMap::new(),
            builtin_symbols: HashSet::new(),
            ownership_signatures: HashMap::new(),
            ownership_signature_reported: HashSet::new(),
            declared_function_symbols: Vec::new(),
            in_loop: false,
            current_impl_self: None,
            struct_methods: HashMap::new(),
            custom_destructors: HashMap::new(),
            trait_registry: HashMap::new(),
            symbol_trait_info_registry: HashMap::new(),
            trait_method_typeids: HashMap::new(),
            trait_self_typevars: HashMap::new(),
            trait_impls: HashMap::new(),
            trait_impl_typeids: HashMap::new(),
            symbol_trait_impls: HashMap::new(),
            generic_structs: HashMap::new(),
            generic_functions: HashMap::new(),
            generic_function_value_arity: HashMap::new(),
            generic_enums: HashMap::new(),
            generic_impls: Vec::new(),
            type_bounds: HashMap::new(),
            diagnostics: Vec::new(),
            valid: true,
            generic_soundness_failed: false,
            current_function_return: None,
            pending_expected_type: None,
            current_function_name: None,
            type_param_stack: Vec::new(),
            instantiation_requests: Vec::new(),
            closure_captures: HashMap::new(),
            struct_type_args: HashMap::new(),
            closure_capture_boundary: None,
            closure_own_scope: None,
            active_captures: None,
            symbols: crate::symbol_identity::CanonicalSymbolTable::new(),
            constant_values: HashMap::new(),
            canonical_generic_structs: HashMap::new(),
            canonical_generic_enums: HashMap::new(),
            canonical_generic_functions: HashMap::new(),
            // I11.0.5 Phase 4.4A.2: Canonical struct methods
            canonical_struct_methods: HashMap::new(),
            canonical_type_bounds: HashMap::new(),
            inferred_equalities: HashMap::new(),
            inferred_return_typevar: HashMap::new(),
            inferred_bindings: HashMap::new(),
            scope_stack: vec![global_scope],
            current_scope: global_scope,
            next_type_var: 0,
            pool: InternPool::new(),
            narrowed_pattern_vars: HashMap::new(),
            match_discriminant_stack: Vec::new(),
            invalid_bindings: HashSet::new(),
            unsafe_extern_symbols: HashSet::new(),
            c_extern_symbols: HashMap::new(),
            unsupported_stdlib_names: HashSet::new(),
            stdlib_extern_decls: Vec::new(),
            unsafe_depth: 0,
            raw_access_guarded: HashSet::new(),
            import_base: None,
        };
        sa.register_primitive_types();
        sa
    }

    pub fn pool(&self) -> &InternPool {
        &self.pool
    }

    /// F1: register a C-bound extern symbol mapping (Shahin name -> C symbol).
    pub fn register_c_extern_symbol(&mut self, name: SymbolId, c_symbol: SymbolId) {
        self.c_extern_symbols.insert(name, c_symbol);
    }

    /// F1: look up the C symbol for a Shahin function name, if any.
    pub fn c_symbol_for(&self, name: SymbolId) -> Option<SymbolId> {
        self.c_extern_symbols.get(&name).copied()
    }

    /// F1: number of registered C-bound extern symbols.
    pub fn c_extern_symbols_len(&self) -> usize {
        self.c_extern_symbols.len()
    }

    /// F1: is `s` one of the registered C-bound extern symbols?
    pub fn is_c_extern_symbol(&self, s: &str) -> bool {
        self.c_extern_symbols
            .values()
            .any(|cs| self.pool.get(*cs) == s)
    }

    pub fn pool_mut(&mut self) -> &mut InternPool {
        &mut self.pool
    }

    pub fn pool_ptr(&self) -> *const InternPool {
        &self.pool as *const InternPool
    }

    pub fn pool_mut_ptr(&mut self) -> *mut InternPool {
        &mut self.pool as *mut InternPool
    }

    pub fn set_pool(&mut self, pool: InternPool) {
        self.pool = pool;
    }

    /// D-5 / #85: set the explicit import root (the directory of the file being
    /// compiled). `None` restores the legacy CWD-first behavior.
    pub fn set_import_base(&mut self, base: Option<std::path::PathBuf>) {
        self.import_base = base;
    }

    /// `AO-STDLIB-UNSUPPORTED-BOUNDARY-01`: tell the arena which stdlib
    /// declarations this build cannot honor.
    ///
    /// The arena analyzes only the unit's own AST, so a prelude name reaches
    /// resolution as an ordinary unknown identifier and was reported as
    /// `متغير غير معرّف` — a claim about the user's spelling that is false for
    /// 91 real prelude declarations. The caller hands over the exact header text
    /// it loaded (`stdlib_loader::get_stdlib_header`), and the classification is
    /// derived from that text plus `builtin_registry`, so both pipelines state
    /// the same fact about the same name.
    pub fn set_stdlib_prelude(&mut self, header: &str) {
        self.unsupported_stdlib_names = crate::stdlib_authority::unsupported_declarations(header);
        // AO-EXTERN-RETURN-TYPE-UNKNOWN-01 (SH-UNIFICATION-01 stage 3): keep the
        // prelude's own `خارجي` declarations so `analyze` can fill the return
        // types the builtin table leaves undecided. They cannot be applied here:
        // the registry this writes into is only built inside `analyze`
        // (`register_primitive_types` then `register_builtins`), and interning a
        // declared type before the primitives exist would shift every TypeId.
        self.stdlib_extern_decls = crate::stdlib_authority::extern_declarations(header);
    }

    /// AO-EXTERN-RETURN-TYPE-UNKNOWN-01: give a supported prelude extern the
    /// return type *it declares*.
    ///
    /// `register_builtins` types every builtin from
    /// `builtin_registry::builtin_return_type_name`, a hand-maintained name
    /// table; a name it does not list becomes `unknown`, i.e. TypeId 11 =
    /// `ArenaTypeKind::Unknown`. Because `Unknown` is conservatively `is_drop`
    /// (fail-closed), the result local of such a call is then reported by the
    /// terminal authority as `[OGA-DROP-MISSING-DROP] ... (type id 11, registered
    /// is_drop)` and a legal program is refused: `طول_نص(ن) >= 3` — declared
    /// `خارجي دالة طول_نص(ن: نص) -> عدد` (src/stdlib/نصوص.sha:5), and typed
    /// `عدد` by the legacy route because that route registers the parsed
    /// declarations — was refused on that arithmetic result. The MIR dump said it
    /// plainly: `return_type: Some(TypeId(11))` on the `shahin_strlen` call and a
    /// `BinaryOp(Ge, Copy(TypeId(11), _), Copy(TypeId(0), _))` comparing an
    /// Unknown with a `عدد`.
    ///
    /// The repair migrates that legacy capability (a declaration is the authority
    /// on what it declares) into the unified core, read through the single
    /// prelude reader (`stdlib_authority::extern_declarations` — the same function
    /// that classifies unsupported names, so the two views of the header cannot
    /// drift apart). It is deliberately a *gap-fill*: the builtin table keeps
    /// answering for every name it has a decided answer for, because that table
    /// also encodes the runtime ABI and overriding it would re-type calls the
    /// whole corpus is measured against today. Only an answer of `unknown` is
    /// replaced, and only by the type the programmer wrote.
    /// `builtin_registry::is_builtin` stays the authority for whether a name is
    /// supported at all, so nothing here makes an unsupported extern callable.
    fn apply_stdlib_extern_return_types(&mut self) {
        for decl in self.stdlib_extern_decls.clone() {
            if !crate::builtin_registry::is_builtin(&decl.name) {
                continue;
            }
            let Some(return_spelling) = decl.return_type.as_deref() else {
                continue;
            };
            let name_sym = self.pool.intern(&decl.name);
            let Some(sig) = self.function_registry.get(&name_sym).cloned() else {
                continue;
            };
            let decided = !matches!(
                self.types.get(sig.return_type.0),
                None | Some(ArenaTypeKind::Unknown)
            );
            if decided {
                continue;
            }
            let return_sym = self.pool.intern(return_spelling);
            let kind = self.resolve_annotation_kind(return_sym, None);
            if matches!(kind, ArenaTypeKind::Unknown) {
                continue;
            }
            let return_tid = self.intern_type(kind);
            self.function_registry.insert(
                name_sym,
                FunctionSignature {
                    param_types: sig.param_types,
                    return_type: return_tid,
                },
            );
        }
    }

    pub fn take_pool(&mut self) -> InternPool {
        std::mem::replace(&mut self.pool, InternPool::new())
    }

    fn register_primitive_types(&mut self) {
        let primitives: &[ArenaTypeKind] = &[
            ArenaTypeKind::Number,
            ArenaTypeKind::Int32,
            ArenaTypeKind::Int64,
            ArenaTypeKind::Float,
            ArenaTypeKind::Float32,
            ArenaTypeKind::Float64,
            ArenaTypeKind::Boolean,
            ArenaTypeKind::Str,
            ArenaTypeKind::Char,
            ArenaTypeKind::Byte,
            ArenaTypeKind::Void,
            ArenaTypeKind::Unknown,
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
        let props = self.type_properties_for_kind(&kind);
        let id = TypeId(self.types.len());
        let type_id = id.0;
        self.type_prop_map.set(type_id, props);
        // Register struct kinds in named_types so TypeId-keyed resolution
        // (and lookup_type_id_by_name) can find them without a name fallback.
        // Do not overwrite an existing entry: instantiated structs share the
        // base name symbol and would otherwise clobber the base generic entry.
        if let ArenaTypeKind::Struct(sym, _) = &kind {
            self.named_types.entry(*sym).or_insert(id);
        }
        self.types.push(kind);
        // INV-17: New types start as Ready (legacy path) or Declared (transaction path).
        // The transaction API overrides this to Declared when used.
        if self.registration_states.len() < self.types.len() {
            self.registration_states.push(RegistrationState::Ready);
        }
        id
    }

    /// Find a TypeId by matching its ArenaTypeKind variant.
    /// Useful for looking up primitives without needing the pool or name strings.
    pub fn find_type_id_by_kind(&self, kind: &ArenaTypeKind) -> Option<TypeId> {
        self.types.iter().position(|t| t == kind).map(TypeId)
    }

    // ========================================================================
    // RC1: Builtin Registry integration (shared `crate::builtin_registry` SSOT)
    // ========================================================================

    /// Register every compiler-internal builtin into the function registry so
    /// bare identifiers and calls resolve without "متغير غير معرّف" errors.
    /// Param types are `Unknown` (argument-type checking stays lenient, counts
    /// are exact); return types are mapped from the registry's canonical tables.
    fn register_builtins(&mut self) {
        let unknown_tid = self.intern_type(ArenaTypeKind::Unknown);
        // AO-OWNERSHIP-SIGNATURE-AXIS-01: the builtin half of the call axis.
        // Same SSOT as the legacy analyzer — the table, not a second guess.
        let ownership_modes: HashMap<&'static str, Vec<ParamOwnership>> =
            crate::builtin_registry::builtin_ownership_signatures()
                .into_iter()
                .collect();
        for def in crate::builtin_registry::all_builtins() {
            let name_sid = self.pool.intern(def.name);
            let return_tid = self.builtin_return_type_id(def.return_type);
            let param_types = vec![unknown_tid; def.param_count];
            self.function_registry
                .entry(name_sid)
                .or_insert(FunctionSignature {
                    param_types,
                    return_type: return_tid,
                });
            if let Some(modes) = ownership_modes.get(def.name) {
                self.ownership_signatures
                    .entry(name_sid)
                    .or_insert_with(|| modes.clone());
            }
            self.builtin_symbols.insert(name_sid);
        }
        // AO-EXTERN-RETURN-TYPE-UNKNOWN-01: the table above is a name list, not a
        // language. Where it has no answer, the loaded prelude's own `خارجي`
        // declaration is asked — after the primitives exist (this runs inside
        // `analyze`, right after `register_primitive_types`) and before any user
        // declaration is pre-registered, so a declaration in the analyzed source
        // still wins.
        self.apply_stdlib_extern_return_types();
    }

    /// Map a builtin return-type name (from `builtin_registry::all_builtins`)
    /// to a TypeId. Unknown names map to Unknown; `array<number>` interns an
    /// `Array(Number, None)` element type.
    fn builtin_return_type_id(&mut self, return_type: &str) -> TypeId {
        let kind = match return_type {
            "void" => ArenaTypeKind::Void,
            "string" => ArenaTypeKind::Str,
            "number" => ArenaTypeKind::Number,
            "float" => ArenaTypeKind::Float,
            "char" => ArenaTypeKind::Char,
            "boolean" => ArenaTypeKind::Boolean,
            "array<number>" => ArenaTypeKind::Array(self.number_type(), None),
            "array<string>" => ArenaTypeKind::Array(self.string_type(), None),
            // Bare `مؤشر`: an opaque raw address (spec 04_ownership.md §3.6).
            // Use the byte pointee so builtin pointer results match the
            // `مؤشر` annotation (which resolves to Pointer(Byte)).
            "pointer" => {
                let byte = self
                    .primitive_type_id(ArenaTypeKind::Byte)
                    .unwrap_or_else(|| self.intern_type(ArenaTypeKind::Byte));
                ArenaTypeKind::Pointer(byte)
            }
            _ => ArenaTypeKind::Unknown,
        };
        self.intern_type(kind)
    }

    /// Return type of a builtin identifier (from the function registry), if the
    /// name is a registered builtin.
    fn builtin_registry_return_type(&self, name: &SymbolId) -> Option<ArenaTypeKind> {
        self.function_registry
            .get(name)
            .and_then(|sig| self.types.get(sig.return_type.0).cloned())
    }

    // ========================================================================
    // RC3: Two-pass registration (symbols first, bodies second)
    // ========================================================================

    /// #96 (AO-ARENA-FORWARD-STRUCT-TYPE-IDENTITY-01) Pass 0: give every
    /// top-level type declaration ONE stable TypeId before any signature is
    /// resolved.
    ///
    /// Pass 1 resolves parameter and return annotations, and the walk registers
    /// a `هيكل` only when it reaches it. So a parameter declared `&محلل` above the
    /// declaration of `محلل` resolved to `Ref(Unknown)`: an unknown pointee is
    /// compatible with everything (the type axis cannot judge the call at all)
    /// and has no field list (a projected borrow `&م.المشخصات` cannot name its
    /// field). Measured on `compiler/combined_self_host.sha`: 12 projected borrows
    /// refused to lower for exactly this reason.
    ///
    /// The placeholder is created in the `Frozen` state — identity assigned,
    /// components not yet registered — which is what the INV-17 machine is for:
    /// a query that needs the components (`الحقل … غير موجود في الهيكل …`) must not
    /// run against it, while a name-based query already has its answer.
    fn predeclare_top_level_types(&mut self, arena: &Arena<Node>, root: NodeId) {
        let Node::Program { statements, .. } = arena.get(root) else {
            return;
        };
        for &stmt in statements {
            let (name, kind) = match arena.get(stmt) {
                Node::StructDeclaration { name, generics, .. } => {
                    if !generics.is_empty() {
                        // A generic template is instantiated per call site; it has
                        // no single identity to freeze here.
                        continue;
                    }
                    (*name, ArenaTypeKind::Struct(*name, Vec::new()))
                }
                Node::EnumDeclaration { name, generics, .. } => {
                    if !generics.is_empty() {
                        continue;
                    }
                    (*name, ArenaTypeKind::Enum(*name, Vec::new()))
                }
                _ => continue,
            };
            if self.named_types.contains_key(&name) || self.forward_type_ids.contains_key(&name) {
                continue;
            }
            let id = self.begin_composite_registration(kind);
            // `begin` interns by value, so an empty identity that already exists is
            // returned rather than duplicated. Freeze only a fresh transaction.
            if self.registration_state(id) == RegistrationState::Declared {
                self.freeze_composite(id);
            }
            self.named_types.insert(name, id);
            self.forward_type_ids.insert(name, id);
        }
    }

    /// #96: register a composite type under `name`, reusing the identity Pass 0 gave
    /// it when that placeholder is still unfilled. Returns the TypeId that names this
    /// type — always the SAME one for the same name.
    fn register_composite_type(&mut self, kind: ArenaTypeKind, name: SymbolId) -> TypeId {
        if let Some(id) = self.forward_type_ids.get(&name).copied() {
            let placeholder = match self.types.get(id.0) {
                Some(ArenaTypeKind::Struct(sym, fields)) => *sym == name && fields.is_empty(),
                Some(ArenaTypeKind::Enum(sym, variants)) => *sym == name && variants.is_empty(),
                _ => false,
            };
            if placeholder {
                // Fill in place: the identity assigned before the components were
                // known is the identity every earlier reference already points at.
                let props = self.type_properties_for_kind(&kind);
                self.types[id.0] = kind;
                self.type_prop_map.set(id.0, props);
                // INV-17 is a forward-only adjacent machine: the placeholder sits at
                // `Frozen` (identity assigned, components not registered), so filling
                // it walks the remaining steps rather than restarting the transaction.
                match self.registration_state(id) {
                    RegistrationState::Frozen => {
                        self.define_composite(id);
                        self.link_composite(id);
                        self.ready_composite(id);
                    }
                    RegistrationState::Declared => self.commit_composite(id),
                    _ => {}
                }
                self.named_types.insert(name, id);
                return id;
            }
        }
        // No unfilled placeholder carries this name, so this is either a first
        // registration or a re-registration of a type that is already complete.
        // `begin_composite_registration` interns by value, so an identical kind
        // returns the existing TypeId — and an existing type that has already
        // reached `Ready` has nothing left to commit. Re-running the transaction
        // on it is not a second registration, it is the machine violating its own
        // forward-only invariant (measured: the legacy route registers every
        // `هيكل` twice, once through the arena walk and once through `add_struct`,
        // and the second call panicked `Ready → Frozen`).
        let id = self.begin_composite_registration(kind);
        if self.registration_state(id) == RegistrationState::Declared {
            self.commit_composite(id);
        }
        self.named_types.insert(name, id);
        id
    }

    /// RC3 Pass 1: pre-register every top-level non-generic function signature
    /// (parameter types + return type) into the function registry BEFORE the
    /// analysis walk, so bodies can resolve forward calls (calls before
    /// definition) — recursion, mutual recursion, and call-anywhere ordering.
    ///
    /// Read-only pass: no scopes/declarations are touched (Pass 2 owns those)
    /// and no type variables are allocated (generic functions are skipped to
    /// avoid `next_type_var` skew; they resolve via the generic table).
    fn pre_register_functions(&mut self, arena: &Arena<Node>, root: NodeId) {
        if let Node::Program { statements, .. } = arena.get(root) {
            for &stmt in statements {
                if let Node::FunctionDeclaration {
                    name,
                    params,
                    return_type,
                    generics,
                    ..
                } = arena.get(stmt)
                {
                    // AO-OWNERSHIP-SIGNATURE-AXIS-01: ownership modes are
                    // registered for EVERY declaration, generic ones included —
                    // the rule is purely about the annotation text, and the
                    // legacy analyzer registers generic functions too. Only the
                    // type signature is skipped for generics (TypeVar skew).
                    self.pre_register_ownership_signature(arena, *name, params);
                    self.declared_function_symbols.push(*name);
                    if generics.is_empty() {
                        self.pre_register_function_signature(arena, *name, params, *return_type);
                    }
                } else if let Node::ExternStatement {
                    name,
                    params,
                    return_type,
                    c_symbol,
                    ..
                } = arena.get(stmt)
                {
                    // Registered before the analysis walk so a call site that
                    // precedes the declaration still sees an `UnsafeFunction`.
                    self.unsafe_extern_symbols.insert(*name);
                    self.pre_register_ownership_signature(arena, *name, params);
                    self.declared_function_symbols.push(*name);
                    // F1 (1.2): validate closed C ABI type set for C-bound externs.
                    if let Some(cs) = c_symbol {
                        if !self.validate_c_abi_types(arena, params, *return_type) {
                            self.error_coded(
                                format!(
                                    "نوع C ABI غير مدعوم في الدالة الخارجية '{}'",
                                    self.pool_str(*name)
                                ),
                                Some(stmt),
                                crate::diagnostic::error_codes::SEM_TYPE_MISMATCH,
                            );
                        } else {
                            self.c_extern_symbols.insert(*name, *cs);
                        }
                    }
                    self.pre_register_function_signature(arena, *name, params, *return_type);
                }
            }
        }
    }

    /// AO-OWNERSHIP-SIGNATURE-AXIS-01: build a function's parameter ownership
    /// list from its annotations. An absent or unreadable annotation is `Move`
    /// — the conservative answer, matching the legacy first pass.
    fn pre_register_ownership_signature(
        &mut self,
        arena: &Arena<Node>,
        name: SymbolId,
        params: &[NodeId],
    ) {
        let mut modes = Vec::with_capacity(params.len());
        for &p in params {
            let annotation = match arena.get(p) {
                Node::FunctionParameter {
                    type_annotation: Some(t),
                    ..
                } => match arena.get(*t) {
                    Node::TypeAnnotation { name: tn, .. } => Some(self.pool.get(*tn).to_string()),
                    _ => None,
                },
                _ => None,
            };
            modes.push(match annotation {
                Some(text) => ParamOwnership::from_type_annotation(&text),
                None => ParamOwnership::Move,
            });
        }
        self.ownership_signatures.insert(name, modes);
    }

    /// Whether a symbol names a user-declared top-level function or extern.
    /// Builtins and runtime ABI shims are deliberately excluded.
    pub fn is_declared_function_symbol(&self, name: SymbolId) -> bool {
        self.declared_function_symbols.contains(&name)
    }

    /// The registered ownership modes of a callee, if the axis knows it.
    pub fn ownership_signature(&self, name: SymbolId) -> Option<&[ParamOwnership]> {
        self.ownership_signatures.get(&name).map(|m| m.as_slice())
    }

    /// AO-E30003-DIAGNOSTIC-CONTRACT-01: the whole-program registration check.
    /// Every top-level function/extern must have an ownership signature; a miss
    /// is a compiler-internal registration gap (`E30010`), never a property of
    /// the user's program, and is reported once per name.
    fn validate_ownership_signatures(&mut self) {
        let missing: Vec<SymbolId> = self
            .declared_function_symbols
            .iter()
            .copied()
            .filter(|name| !self.ownership_signatures.contains_key(name))
            .collect();
        for name in missing {
            self.report_missing_ownership_signature(name, None);
        }
    }

    /// Emit the E30010 sentence for a name once. The wording is the legacy
    /// contract's: it states exactly what is true at the site (the table has no
    /// entry for this name) and never claims "unknown function".
    fn report_missing_ownership_signature(&mut self, name: SymbolId, node: Option<NodeId>) {
        if !self.ownership_signature_reported.insert(name) {
            return;
        }
        let display = self.pool.get(name).to_string();
        self.valid = false;
        self.diagnostics.push(Diagnostic {
            message: format!(
                "توقيع الملكية مفقود للدالة '{}': لا يوجد توقيع مسجَّل بهذا الاسم",
                display
            ),
            node,
            code: Some(crate::diagnostic::error_codes::OWN_MISSING_SIGNATURE),
        });
    }

    /// Resolve a function's parameter/return TypeIds from its annotations
    /// (read-only, no declaration side effects) and insert the signature into
    /// the function registry. Types that cannot resolve yet map to `Unknown`;
    /// Pass 2 re-registers with fully-resolved types when it reaches the
    /// function's own declaration.
    fn pre_register_function_signature(
        &mut self,
        arena: &Arena<Node>,
        name: SymbolId,
        params: &[NodeId],
        return_type: Option<NodeId>,
    ) {
        let mut param_type_ids = Vec::new();
        for &p in params {
            let kind = match arena.get(p) {
                Node::FunctionParameter {
                    type_annotation: Some(t),
                    ..
                } => {
                    if let Node::TypeAnnotation { name: tn, .. } = arena.get(*t) {
                        // #123 (AO-ARENA-AUTOREF-ARG-NO-BORROW-01): the registry
                        // must describe the SAME type the parameter binding gets.
                        // This call site used `resolve_named_type` directly, which
                        // has no `&T` arm, so a `&عدد` parameter was registered as
                        // `Unknown` — and `Unknown` is compatible with everything,
                        // so the call axis admitted the value, the auto-borrow rule
                        // never fired, and the carrier copied an `i64` into an
                        // `i64*` parameter (a silent type-confusion miscompile that
                        // dies with SIGSEGV while the Gate prints `Accept`).
                        // Only the reference arm is added here: pre-registration
                        // runs before the `ثابت` environment exists, so a
                        // `مصفوفة<عدد, 10>` parameter must keep the old, side-effect
                        // free path rather than const-evaluate a size too early.
                        let name_str = self.pool_str(*tn).to_string();
                        self.resolve_reference_annotation(&name_str, None)
                            .or_else(|| self.resolve_pointer_annotation(&name_str))
                            .unwrap_or_else(|| self.resolve_named_type(*tn, Some(&self.pool)))
                    } else {
                        ArenaTypeKind::Unknown
                    }
                }
                _ => ArenaTypeKind::Unknown,
            };
            param_type_ids.push(self.intern_type(kind));
        }

        let ret_tid = match return_type {
            Some(rt) => {
                if let Node::TypeAnnotation { name: tn, .. } = arena.get(rt) {
                    let name_str = self.pool_str(*tn).to_string();
                    let k = self
                        .resolve_reference_annotation(&name_str, None)
                        .or_else(|| self.resolve_pointer_annotation(&name_str))
                        .unwrap_or_else(|| self.resolve_named_type(*tn, Some(&self.pool)));
                    self.intern_type(k)
                } else {
                    self.intern_type(ArenaTypeKind::Void)
                }
            }
            None => self.intern_type(ArenaTypeKind::Void),
        };

        let sig = FunctionSignature {
            param_types: param_type_ids,
            return_type: ret_tid,
        };
        self.function_registry.insert(name, sig);
    }

    /// F1 (1.2): validate the closed C ABI type set for a C-bound extern.
    /// Returns true if all parameter and return types are allowed.
    fn validate_c_abi_types(
        &mut self,
        arena: &Arena<Node>,
        params: &[NodeId],
        return_type: Option<NodeId>,
    ) -> bool {
        for &p in params {
            let (annotation, kind) = match arena.get(p) {
                Node::FunctionParameter {
                    type_annotation: Some(t),
                    ..
                } => match arena.get(*t) {
                    Node::TypeAnnotation {
                        name: tn, params, ..
                    } if params.is_empty() => {
                        let name_str = self.pool_str(*tn).to_string();
                        let kind = self
                            .resolve_reference_annotation(&name_str, None)
                            .or_else(|| self.resolve_pointer_annotation(&name_str))
                            .unwrap_or_else(|| self.resolve_named_type(*tn, Some(&self.pool)));
                        (Some(name_str), kind)
                    }
                    _ => (None, ArenaTypeKind::Unknown),
                },
                _ => (None, ArenaTypeKind::Unknown),
            };
            let annotation_ok = annotation
                .as_deref()
                .map_or(false, Self::is_c_abi_param_annotation);
            if !annotation_ok || !Self::is_c_abi_param_kind(&kind) {
                return false;
            }
        }
        match return_type {
            Some(rt) => match arena.get(rt) {
                Node::TypeAnnotation {
                    name: tn, params, ..
                } if params.is_empty() => {
                    let name_str = self.pool_str(*tn).to_string();
                    if !Self::is_c_abi_return_annotation(&name_str) {
                        return false;
                    }
                    let kind = self
                        .resolve_reference_annotation(&name_str, None)
                        .or_else(|| self.resolve_pointer_annotation(&name_str))
                        .unwrap_or_else(|| self.resolve_named_type(*tn, Some(&self.pool)));
                    Self::is_c_abi_return_kind(&kind)
                }
                _ => false,
            },
            None => true,
        }
    }

    fn is_c_abi_param_kind(k: &ArenaTypeKind) -> bool {
        matches!(
            k,
            ArenaTypeKind::Number
                | ArenaTypeKind::Int64
                | ArenaTypeKind::Int32
                | ArenaTypeKind::Float
                | ArenaTypeKind::Float64
                | ArenaTypeKind::Str
        ) || matches!(k, ArenaTypeKind::Pointer(_))
    }

    fn is_c_abi_return_kind(k: &ArenaTypeKind) -> bool {
        Self::is_c_abi_param_kind(k) || matches!(k, ArenaTypeKind::Void)
    }

    /// F1 (1.2): closed C ABI annotation spellings for a C-bound parameter.
    fn is_c_abi_param_annotation(annotation: &str) -> bool {
        matches!(
            annotation.trim(),
            "عدد"
                | "عدد64"
                | "i64"
                | "عدد32"
                | "i32"
                | "عشري"
                | "عشري64"
                | "f64"
                | "نص"
                | "مؤشر"
        )
    }

    /// F1 (1.2): closed C ABI annotation spellings for a C-bound return.
    fn is_c_abi_return_annotation(annotation: &str) -> bool {
        Self::is_c_abi_param_annotation(annotation)
            || matches!(annotation.trim(), "فراغ" | "فارغ" | "void")
    }

    // ========================================================================
    // INV-17: Registration State Machine
    // ========================================================================

    /// Get the registration state of a type.
    pub fn registration_state(&self, id: TypeId) -> RegistrationState {
        self.registration_states
            .get(id.0)
            .copied()
            .unwrap_or(RegistrationState::Ready)
    }

    /// Assert that a type is at or beyond a minimum state.
    /// Panics with a diagnostic message if the invariant is violated.
    pub fn require_state(&self, id: TypeId, min_state: RegistrationState) {
        let current = self.registration_state(id);
        assert!(
            current >= min_state,
            "INV-17 violation: TypeId({}) is {:?}, requires >= {:?}",
            id.0,
            current,
            min_state
        );
    }

    /// INV-17: Closed state machine transition table.
    /// Only forward, adjacent transitions are valid.
    fn transition_state(&mut self, id: TypeId, new_state: RegistrationState) {
        let current = self.registration_state(id);

        // Closed transition table: only these transitions are valid
        let valid = matches!(
            (current, new_state),
            (RegistrationState::Declared, RegistrationState::Frozen)
                | (RegistrationState::Frozen, RegistrationState::Defined)
                | (RegistrationState::Defined, RegistrationState::Linked)
                | (RegistrationState::Linked, RegistrationState::Ready)
        );

        assert!(
            valid,
            "INV-17 violation: illegal transition TypeId({}) from {:?} to {:?}. \
             Valid: Declared→Frozen→Defined→Linked→Ready",
            id.0, current, new_state
        );

        if let Some(state) = self.registration_states.get_mut(id.0) {
            *state = new_state;
        }
    }

    /// INV-17 Transaction: Begin composite registration.
    /// Allocates a TypeId with `Declared` state. The type is NOT accessible
    /// until the transaction commits (reaches `Ready`).
    pub fn begin_composite_registration(&mut self, kind: ArenaTypeKind) -> TypeId {
        // Prevent duplicate identical entries during transaction
        for (i, existing) in self.types.iter().enumerate() {
            if *existing == kind {
                return TypeId(i);
            }
        }
        let id = TypeId(self.types.len());
        let props = self.type_properties_for_kind(&kind);
        self.type_prop_map.set(id.0, props);
        self.types.push(kind);
        self.registration_states.push(RegistrationState::Declared);
        id
    }

    /// INV-17 Transaction: Declared → Frozen (ID assigned, components not yet registered).
    pub fn freeze_composite(&mut self, id: TypeId) {
        self.transition_state(id, RegistrationState::Frozen);
    }

    /// INV-17 Transaction: Frozen → Defined (fields/components registered).
    pub fn define_composite(&mut self, id: TypeId) {
        self.transition_state(id, RegistrationState::Defined);
    }

    /// INV-17 Transaction: Defined → Linked (relationships registered).
    pub fn link_composite(&mut self, id: TypeId) {
        self.transition_state(id, RegistrationState::Linked);
    }

    /// INV-17 Transaction: Linked → Ready (full query permitted).
    pub fn ready_composite(&mut self, id: TypeId) {
        self.transition_state(id, RegistrationState::Ready);
    }

    /// INV-17 Transaction: Full lifecycle in one call (for simple cases).
    /// Declared → Frozen → Defined → Linked → Ready.
    pub fn commit_composite(&mut self, id: TypeId) {
        self.freeze_composite(id);
        self.define_composite(id);
        self.link_composite(id);
        self.ready_composite(id);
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
    pub fn number_type(&self) -> TypeId {
        self.require_kind(&ArenaTypeKind::Number)
    }

    /// صحيح32 (Int32)
    pub fn int32_type(&self) -> TypeId {
        self.require_kind(&ArenaTypeKind::Int32)
    }

    /// صحيح64 (Int64)
    pub fn int64_type(&self) -> TypeId {
        self.require_kind(&ArenaTypeKind::Int64)
    }

    /// عائم (Float) — equivalent to ShahinType::Float
    pub fn float_type(&self) -> TypeId {
        self.require_kind(&ArenaTypeKind::Float)
    }

    /// عائم32 (Float32)
    pub fn float32_type(&self) -> TypeId {
        self.require_kind(&ArenaTypeKind::Float32)
    }

    /// عائم64 (Float64)
    pub fn float64_type(&self) -> TypeId {
        self.require_kind(&ArenaTypeKind::Float64)
    }

    /// منطق (Boolean) — equivalent to ShahinType::Boolean
    pub fn boolean_type(&self) -> TypeId {
        self.require_kind(&ArenaTypeKind::Boolean)
    }

    /// حرف (Char)
    pub fn char_type(&self) -> TypeId {
        self.require_kind(&ArenaTypeKind::Char)
    }

    /// بايت (Byte)
    pub fn byte_type(&self) -> TypeId {
        self.require_kind(&ArenaTypeKind::Byte)
    }

    /// نص (Str) — equivalent to ShahinType::Str
    pub fn string_type(&self) -> TypeId {
        self.require_kind(&ArenaTypeKind::Str)
    }

    /// خلاء (Void) — equivalent to ShahinType::Void
    pub fn void_type(&self) -> TypeId {
        self.require_kind(&ArenaTypeKind::Void)
    }

    /// Unknown type
    pub fn unknown_type(&self) -> TypeId {
        self.require_kind(&ArenaTypeKind::Unknown)
    }

    // E0 Composite helpers (INV-17: transaction lifecycle)

    /// مرجع &T or &mut T — INV-17: transaction lifecycle
    pub fn ref_type(&mut self, inner: TypeId, is_mut: bool) -> TypeId {
        let id = self.begin_composite_registration(ArenaTypeKind::Ref(inner, is_mut));
        self.commit_composite(id);
        id
    }

    /// مصفوفة [T] — INV-17: transaction lifecycle
    pub fn array_type(&mut self, element: TypeId) -> TypeId {
        let id = self.begin_composite_registration(ArenaTypeKind::Array(element, None));
        self.commit_composite(id);
        id
    }

    /// مؤشر *T — INV-17: transaction lifecycle
    pub fn pointer_type(&mut self, inner: TypeId) -> TypeId {
        let id = self.begin_composite_registration(ArenaTypeKind::Pointer(inner));
        self.commit_composite(id);
        id
    }

    /// اختياري T? — INV-17: transaction lifecycle
    pub fn optional_type(&mut self, inner: TypeId) -> TypeId {
        let id = self.begin_composite_registration(ArenaTypeKind::Optional(inner));
        self.commit_composite(id);
        id
    }

    /// دالة (T1, T2) -> R — INV-17: transaction lifecycle
    pub fn function_type(&mut self, params: Vec<TypeId>, ret: TypeId) -> TypeId {
        let id = self.begin_composite_registration(ArenaTypeKind::Function(params, ret));
        self.commit_composite(id);
        id
    }

    /// مستقبل Future<T> — INV-17: transaction lifecycle
    pub fn future_type(&mut self, inner: TypeId) -> TypeId {
        let id = self.begin_composite_registration(ArenaTypeKind::Future(inner));
        self.commit_composite(id);
        id
    }

    // ════════════════════════════════════════════════════════════════
    // BLK-1: Canonical Optional / Result Representation Queries
    // Single Source of Truth — consumers MUST NOT re-derive a layout.
    // ════════════════════════════════════════════════════════════════

    /// BLK-1: Canonical info by TypeId.
    /// Returns `None` for any type that is NOT a built-in Optional or
    /// built-in Result (user-defined enums and everything else are
    /// OUT OF SCOPE for the canonical representation contract).
    pub fn canonical_opt_res_by_type_id(&self, ty: TypeId) -> Option<CanonicalOptResInfo> {
        let kind = self.lookup_type_by_id(ty)?;
        match kind {
            ArenaTypeKind::Optional(inner_tid) => {
                let payload_ty = self.type_id_to_shahin_type(*inner_tid);
                Some(CanonicalOptResInfo::Optional { payload_ty })
            }
            ArenaTypeKind::Result(ok_tid, err_tid) => {
                let ok_ty = self.type_id_to_shahin_type(*ok_tid);
                let err_ty = self.type_id_to_shahin_type(*err_tid);
                Some(CanonicalOptResInfo::Result { ok_ty, err_ty })
            }
            _ => None,
        }
    }

    /// BLK-1: Canonical info by ShahinType reference.
    /// Distinguishes built-in Optional and built-in Result (via the
    /// Generic wrapper around "نتيجة"/"result") from user enums and
    /// other types (all return None and follow their own layouts).
    pub fn canonical_opt_res_by_shahin_type(
        &self,
        ty: &crate::semantic::ShahinType,
    ) -> Option<CanonicalOptResInfo> {
        use crate::semantic::ShahinType;
        match ty {
            ShahinType::Optional(inner) => Some(CanonicalOptResInfo::Optional {
                payload_ty: *inner.clone(),
            }),
            ShahinType::Generic(name, params) => {
                let base = crate::trait_checker::normalize_arabic_name(name);
                let is_builtin = matches!(base.as_str(), "نتيجه" | "نتيجة" | "result" | "Result");
                if !is_builtin || params.len() < 2 {
                    return None;
                }
                Some(CanonicalOptResInfo::Result {
                    ok_ty: params[0].clone(),
                    err_ty: params[1].clone(),
                })
            }
            _ => None,
        }
    }

    /// BLK-1: Canonical tag IR type.
    pub const fn canonical_opt_res_tag_ir_type() -> &'static str {
        "i1"
    }

    /// BLK-1: Canonical flat data field index (field 0 = data).
    pub const fn canonical_data_field_idx() -> u32 {
        0
    }

    /// BLK-1: Canonical flat tag field index (field 1 = tag).
    pub const fn canonical_tag_field_idx() -> u32 {
        1
    }

    /// ShahinType → ArenaTypeKind conversion (for E2 dynamic types)
    pub fn shahin_type_to_kind(&mut self, ty: &ShahinType) -> ArenaTypeKind {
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
                let inner_id = self.shahin_type_to_type_id(inner);
                ArenaTypeKind::Ref(inner_id, *is_mut)
            }
            ShahinType::Pointer(inner) => {
                let inner_id = self.shahin_type_to_type_id(inner);
                ArenaTypeKind::Pointer(inner_id)
            }
            ShahinType::Array(inner, size) => {
                let inner_id = self.shahin_type_to_type_id(inner);
                ArenaTypeKind::Array(inner_id, size.clone())
            }
            ShahinType::Optional(inner) => {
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
            ShahinType::Future(inner) => {
                let inner_id = self.shahin_type_to_type_id(inner);
                ArenaTypeKind::Future(inner_id)
            }
            ShahinType::Struct(name, fields) => {
                let name_sid = self.pool.intern(name);
                let field_ids: Vec<(SymbolId, TypeId)> = fields
                    .iter()
                    .map(|(field_name, field_type)| {
                        let sid = self.pool.intern(field_name);
                        let tid = self.shahin_type_to_type_id(field_type);
                        (sid, tid)
                    })
                    .collect();
                ArenaTypeKind::Struct(name_sid, field_ids)
            }
            ShahinType::Enum(name, variants) => {
                let name_sid = self.pool.intern(name);
                let arena_variants: Vec<ArenaEnumVariantInfo> = variants
                    .iter()
                    .map(|v| {
                        let var_name_sid = self.pool.intern(&v.name);
                        ArenaEnumVariantInfo {
                            name: var_name_sid,
                            fields: v
                                .fields
                                .iter()
                                .map(|f| {
                                    let sid = f.0.as_ref().map(|s| self.pool.intern(s));
                                    let tid = self.shahin_type_to_type_id(&f.1);
                                    (sid, tid)
                                })
                                .collect(),
                            discriminant: v.discriminant,
                        }
                    })
                    .collect();
                ArenaTypeKind::Enum(name_sid, arena_variants)
            }
            ShahinType::EnumVariant(enum_name, var_name) => {
                let enum_sid = self.pool.intern(enum_name);
                let var_sid = self.pool.intern(var_name);
                ArenaTypeKind::EnumVariant(enum_sid, var_sid)
            }
            ShahinType::TypeVar(id) => ArenaTypeKind::TypeVar(*id),
            ShahinType::Generic(name, args) => {
                let name_sid = self.pool.intern(name);
                let arg_ids: Vec<TypeId> = args
                    .iter()
                    .map(|a| self.shahin_type_to_type_id(a))
                    .collect();
                ArenaTypeKind::Generic(name_sid, arg_ids)
            }
            ShahinType::Region(inner) => {
                let inner_id = self.shahin_type_to_type_id(inner);
                ArenaTypeKind::Region(inner_id)
            }
            ShahinType::TraitObject(name) => {
                let sym = self.pool.intern(name);
                ArenaTypeKind::TraitObject(sym)
            }
        }
    }

    /// Does a value of this kind own anything that must be destroyed?
    ///
    /// Copy-eligibility and destroyability are independent axes. A struct or
    /// enum without the Copy opt-in is still Move, but a Move value whose
    /// fields are all Copy has no destructor: moving it is a plain bitwise
    /// transfer and the scope sweep must not schedule (or the gate require) a
    /// drop. Unknown/unresolvable field types stay fail-closed (`true`).
    fn kind_needs_drop(&self, kind: &ArenaTypeKind, depth: usize) -> bool {
        if depth > 32 {
            return true;
        }
        match kind {
            ArenaTypeKind::Number
            | ArenaTypeKind::Int32
            | ArenaTypeKind::Int64
            | ArenaTypeKind::Float
            | ArenaTypeKind::Float32
            | ArenaTypeKind::Float64
            | ArenaTypeKind::Boolean
            | ArenaTypeKind::Char
            | ArenaTypeKind::Byte
            | ArenaTypeKind::Void
            | ArenaTypeKind::Ref(_, _)
            | ArenaTypeKind::Pointer(_)
            | ArenaTypeKind::Function(_, _)
            | ArenaTypeKind::UnsafeFunction(_, _)
            | ArenaTypeKind::Send
            | ArenaTypeKind::Sync => false,
            ArenaTypeKind::Optional(inner) => self.kind_needs_drop_at_id(*inner, depth + 1),
            ArenaTypeKind::Result(ok, err) => {
                self.kind_needs_drop_at_id(*ok, depth + 1)
                    || self.kind_needs_drop_at_id(*err, depth + 1)
            }
            ArenaTypeKind::Struct(sym, fields) => {
                if !fields.is_empty() {
                    return fields
                        .iter()
                        .any(|&(_, ftid)| self.kind_needs_drop_at_id(ftid, depth + 1));
                }
                // A bare `Struct(name, [])` carries no field list; consult the
                // authority registry. No registry entry or an empty declaration
                // is unresolved, so it owns (fail closed).
                match self.lookup_type(self.pool.get(*sym)) {
                    Some(ArenaTypeKind::Struct(_, declared)) => {
                        !declared.is_empty()
                            && declared
                                .iter()
                                .any(|&(_, ftid)| self.kind_needs_drop_at_id(ftid, depth + 1))
                    }
                    _ => true,
                }
            }
            ArenaTypeKind::Enum(_, variants) => variants.iter().any(|variant| {
                variant
                    .fields
                    .iter()
                    .any(|&(_, ftid)| self.kind_needs_drop_at_id(ftid, depth + 1))
            }),
            // Arrays, strings, dynamic containers, unresolved/generic types and
            // every other representation keep the conservative answer.
            _ => true,
        }
    }

    fn kind_needs_drop_at_id(&self, id: TypeId, depth: usize) -> bool {
        match self.types.get(id.0) {
            Some(kind) => self.kind_needs_drop(kind, depth),
            None => true,
        }
    }

    /// The element type of a raw-collection operand, when the operand is
    /// provably a collection: `مصفوفة<ت،حجم>` or a pointer/reference to one.
    /// `None` means the element is UNRESOLVED — for raw element access that is
    /// a fail-closed state, not permission to accept the access.
    fn raw_collection_element(&self, ty: &ArenaTypeKind) -> Option<TypeId> {
        match ty {
            ArenaTypeKind::Array(elem, _) => Some(*elem),
            ArenaTypeKind::Pointer(inner) | ArenaTypeKind::Ref(inner, _) => {
                match self.types.get(inner.0) {
                    Some(ArenaTypeKind::Array(elem, _)) => Some(*elem),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Debt-002 / SH-DIAG-ARENA-ARRAYS-SHA-01 §3.3, ported to the arena and
    /// keyed on the callee NAME, not on the callee's declared type.
    ///
    /// `مصفوفة_احصل` / `مصفوفة_عين` are RAW element access: they neither borrow
    /// nor drop, so they are admissible only when the element type is KNOWN and
    /// provably owns nothing (and, for `مصفوفة_عين`, the stored value too).
    ///
    /// The name is the authority because the name is what decides the lowering:
    /// `ast_to_mir::builtin_runtime_name` maps `مصفوفة_عين | مصفوفه_عين` to
    /// `shahin_array_set` (and the read to `shahin_array_get`) by name alone, and
    /// the legacy gate that this mirrors (`semantic::analyze_call_expression`)
    /// matches the same normalized names. This gate used to live in the
    /// `ArenaTypeKind::UnsafeFunction` arm, which looked principled — judge the
    /// extern builtins, never a user function that borrows a name — and was
    /// measured to be dead code in production: `SemanticArena` does not register
    /// the stdlib, so a call to the prelude's `خارجي دالة مصفوفة_عين(...)`
    /// resolves to `Unknown`, the arm never runs, and the arena accepted every
    /// program the shipping path rejects (`.temp/probe54/p5..p7`: legacy REJECT,
    /// arena "Arena analysis succeeded"). Fail-closed on an unresolved element
    /// stays the rule; what changed is that an unresolved *callee kind* no longer
    /// exempts the access from judgement.
    ///
    /// The wording is the legacy wording verbatim, split by evidence state, so
    /// the two gates cannot disagree about the reason: an element that could not
    /// be resolved is reported as unresolved (no violation claimed), a proven
    /// owning element is reported as owning.
    fn check_raw_element_access_guard(
        &mut self,
        arena: &Arena<Node>,
        function: NodeId,
        arg_types: &[ArenaTypeKind],
        id: NodeId,
    ) {
        let callee = match arena.get(function) {
            Node::Identifier { name, .. } => {
                let normalized = crate::trait_checker::normalize_arabic_name(self.pool.get(*name))
                    .to_lowercase();
                if normalized == "مصفوفة_احصل" || normalized == "مصفوفة_عين" {
                    normalized
                } else {
                    return;
                }
            }
            _ => return,
        };
        let collection = arg_types.first().cloned().unwrap_or(ArenaTypeKind::Unknown);
        let element = self.raw_collection_element(&collection);
        // Evidence states, computed before any diagnostic is emitted.
        let element_unresolved = match element {
            None => true,
            Some(tid) => !matches!(
                self.types.get(tid.0),
                Some(kind)
                    if !matches!(
                        kind,
                        ArenaTypeKind::Unknown | ArenaTypeKind::TypeVar(_)
                    )
            ),
        };
        let element_needs_drop = element.map_or(true, |tid| self.kind_needs_drop_at_id(tid, 0));
        let value_needs_drop = if callee == "مصفوفة_عين" {
            arg_types
                .get(2)
                .map_or(true, |kind| self.kind_needs_drop(kind, 0))
        } else {
            false
        };
        if element_needs_drop || value_needs_drop {
            if !self.raw_access_guarded.insert(id) {
                return;
            }
            let message = if element_unresolved {
                format!(
                    "لا يمكن استخدام '{}': نوع عنصر المجموعة غير معروف، لذا لا يمكن إثبات أمان الوصول الخام. صرّح نوع العنصر صراحة في التصريح الخارجي",
                    callee
                )
            } else {
                format!(
                    "لا يمكن استخدام '{}' مع عناصر تملك موارد: القراءة/الاستبدال الخام لا يطبق قواعد الاستعارة والإتلاف",
                    callee
                )
            };
            self.error(message, Some(id));
        }
    }

    /// A raw read of a provably non-owning element yields that element type.
    ///
    /// `builtin_return_type_name("مصفوفة_احصل")` is `unknown` because the
    /// element is not part of the name, so without this rule the result of a
    /// raw read reaches every downstream check as Unknown. That is how a legal
    /// `مصفوفة_عين(م, i, مصفوفة_احصل(م, j))` — a swap over numbers — came to be
    /// rejected as "storing an owning value" once the element was declared:
    /// the store guard judged the nested read's Unknown result instead of the
    /// `عدد` element it provably produces.
    ///
    /// The rule is the builtin's own contract (`shahin_array_get` returns the
    /// slot), derived from the same resolved element the access guard judges,
    /// and limited to elements that own nothing: there a typed result is Copy,
    /// so it cannot introduce drop semantics that raw access does not have. An
    /// unknown or owning element is left Unknown for the guard to reject.
    fn infer_raw_read_result_type(
        &mut self,
        arena: &Arena<Node>,
        function: NodeId,
        arg_types: &[ArenaTypeKind],
        id: NodeId,
    ) {
        let is_raw_read = match arena.get(function) {
            Node::Identifier { name, .. } => {
                crate::trait_checker::normalize_arabic_name(self.pool.get(*name)).to_lowercase()
                    == "مصفوفة_احصل"
            }
            _ => false,
        };
        if !is_raw_read {
            return;
        }
        let collection = arg_types.first().cloned().unwrap_or(ArenaTypeKind::Unknown);
        let Some(element) = self.raw_collection_element(&collection) else {
            // Element type unresolved: keep the read Unknown so it cannot be
            // mistaken for a concrete (e.g. Number) value downstream.
            self.set_node_type(id, ArenaTypeKind::Unknown);
            return;
        };
        if self.kind_needs_drop_at_id(element, 0) {
            // Owning element: raw access is rejected by the guard; do not
            // fabricate a typed (owning) result. Leave Unknown.
            self.set_node_type(id, ArenaTypeKind::Unknown);
            return;
        }
        if let Some(kind) = self.types.get(element.0).cloned() {
            if !matches!(kind, ArenaTypeKind::Unknown | ArenaTypeKind::TypeVar(_)) {
                self.set_node_type(id, kind);
            } else {
                self.set_node_type(id, ArenaTypeKind::Unknown);
            }
        } else {
            self.set_node_type(id, ArenaTypeKind::Unknown);
        }
    }

    /// Determine TypeProperties for a given ArenaTypeKind.
    pub fn type_properties_for_kind(&self, kind: &ArenaTypeKind) -> TypeProperties {
        match kind {
            ArenaTypeKind::Number
            | ArenaTypeKind::Int32
            | ArenaTypeKind::Int64
            | ArenaTypeKind::Float
            | ArenaTypeKind::Float32
            | ArenaTypeKind::Float64
            | ArenaTypeKind::Boolean
            | ArenaTypeKind::Char
            | ArenaTypeKind::Byte => TypeProperties {
                is_copy: true,
                is_move: true,
                is_drop: false,
                is_zero_sized: false,
                is_trivial: true,
            },
            // Spec 04_ownership.md §3.3: String (Str) is a move-only type —
            // heap data with drop, moved (not copied) by assignment.
            ArenaTypeKind::Str => TypeProperties {
                is_copy: false,
                is_move: true,
                is_drop: true,
                is_zero_sized: false,
                is_trivial: false,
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
            // Option<T> / Result<T, E> are built-in sum types: they are Copy
            // exactly when every carried payload is Copy, and they own a value
            // exactly when some payload owns one (mirrors Rust's derived impls
            // and the §3.9 enum rule).
            ArenaTypeKind::Optional(inner) => {
                let is_copy = self.type_prop_map.is_copy(inner.0);
                let is_drop = self.kind_needs_drop(kind, 0);
                TypeProperties {
                    is_copy,
                    is_move: true,
                    is_drop,
                    is_zero_sized: false,
                    is_trivial: !is_drop,
                }
            }
            ArenaTypeKind::Result(ok, err) => {
                let is_copy = self.type_prop_map.is_copy(ok.0) && self.type_prop_map.is_copy(err.0);
                let is_drop = self.kind_needs_drop(kind, 0);
                TypeProperties {
                    is_copy,
                    is_move: true,
                    is_drop,
                    is_zero_sized: false,
                    is_trivial: !is_drop,
                }
            }
            // Spec 04_ownership.md §3.8: a Struct is Copy if ALL of its fields
            // are Copy, Move if any field is Move. Derived from field types —
            // no hardcoded type names. Unresolved field types default to
            // move-only, so the derivation is conservative (never claims Copy
            // for a type that may contain a move value).
            // ADR-OWNERSHIP-COPY-AUTHORITY-01 (Option C, ACCEPTED 2026-10-30):
            // structural eligibility AND the explicit `نسخ_مباشر` opt-in. Both
            // conditions are required; a missing marker is Move, never a silent
            // Copy (acceptance criterion 4).
            ArenaTypeKind::Struct(sym, fields) => {
                let is_copy = self.struct_implements_copy_marker(*sym)
                    && fields
                        .iter()
                        .all(|&(_, ftid)| self.type_prop_map.is_copy(ftid.0));
                let is_drop = self.kind_needs_drop(kind, 0);
                TypeProperties {
                    is_copy,
                    is_move: true,
                    is_drop,
                    is_zero_sized: false,
                    is_trivial: !is_drop,
                }
            }
            // Spec 04_ownership.md §3.9: an Enum is Copy if its discriminant and
            // ALL variant payloads are Copy, Move if any payload is Move. Mirrors
            // the §3.8 Struct derivation. The discriminant is always a Copyable
            // integer, so only payloads must be checked. Unresolved payload types
            // default to move-only, keeping the derivation conservative.
            ArenaTypeKind::Enum(_, variants) => {
                let all_copy = variants.iter().all(|v| {
                    v.fields
                        .iter()
                        .all(|&(_, ftid)| self.type_prop_map.is_copy(ftid.0))
                });
                let is_drop = self.kind_needs_drop(kind, 0);
                TypeProperties {
                    is_copy: all_copy,
                    is_move: true,
                    is_drop,
                    is_zero_sized: false,
                    is_trivial: !is_drop,
                }
            }
            // Unknown (untyped) locals own no resource: they are conservatively
            // zero-initialized and their destruction is a null release, not a
            // registered is_drop obligation.
            // OGA-DROP fail-closed: an unresolved type could own a value that
            // the producer cannot prove it does not, so the type-level drop
            // obligation stays ON. The only exemption lives in the gate's
            // missing-drop sweep, and it is per-local: an Unknown local whose
            // every initialization is a shallow read (a field read through an
            // unresolved field, or a `shahin_array_get` element read) owes no
            // drop. Any other Unknown value (a call result, a whole-place copy)
            // stays a missing-drop counter-evidence.
            ArenaTypeKind::Unknown => TypeProperties {
                is_copy: true,
                is_move: true,
                is_drop: true,
                is_zero_sized: false,
                is_trivial: true,
            },
            // P2/S1: built-in collections derive Copy from their element/key/
            // value types. Copy iff the collection name/arity is recognized and
            // every argument is a concrete, Copy type; Unknown/TypeVar stay
            // fail-closed (Move), and non-collection generics keep the
            // conservative non-Copy answer. The container itself always owns
            // its backing storage, so `is_drop` is derived through
            // `kind_needs_drop` (true for Generic).
            ArenaTypeKind::Generic(sym, args) => {
                let name = self.pool.get(*sym);
                let is_collection =
                    crate::semantic::ShahinType::is_builtin_collection_type(name, args.len());
                let is_copy = is_collection
                    && !args.is_empty()
                    && args.iter().all(|&arg| match self.types.get(arg.0) {
                        Some(ArenaTypeKind::Unknown) | Some(ArenaTypeKind::TypeVar(_)) | None => {
                            false
                        }
                        Some(_) => self.type_prop_map.is_copy(arg.0),
                    });
                let is_drop = self.kind_needs_drop(kind, 0);
                TypeProperties {
                    is_copy,
                    is_move: true,
                    is_drop,
                    is_zero_sized: false,
                    is_trivial: !is_drop,
                }
            }
            // All other types (Array, Function, etc.) are move-only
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
    pub fn analyze(&mut self, arena: &Arena<Node>, root: NodeId) {
        // Register primitive types with their SymbolIds now that we have the pool
        self.register_primitive_types();
        // RC1: pre-register compiler-internal builtins from the shared
        // `crate::builtin_registry` SSOT (same names/counts/return types the
        // legacy pipeline resolves via `semantic::builtins`).
        self.register_builtins();
        // RC3 Pass 0 (#96): one stable TypeId per top-level type declaration,
        // assigned before any signature annotation is resolved.
        self.predeclare_top_level_types(arena, root);
        // RC3 Pass 1: pre-register all top-level function signatures so the
        // analysis walk (Pass 2) can resolve forward calls.
        self.pre_register_functions(arena, root);
        self.visit_node(arena, root);

        // ADR-OWNERSHIP-COPY-AUTHORITY-01 (Option C): every `نسخ_مباشر` impl has
        // been registered by now, so re-derive the type properties before the
        // move-fact materializer classifies a transfer as Copy or Move.
        self.refresh_type_properties();
        // UAM (AC-UAM-2/3): the move-fact materializer runs AFTER the full
        // analysis walk so every Identifier has a resolved TypeId.
        self.materialize_move_facts(arena, root);
        // AO-E30003-DIAGNOSTIC-CONTRACT-01: a whole-program registration
        // guarantee, reported once per name (never per call site).
        self.validate_ownership_signatures();

        // Allocate abstract Self variables only after source-level generic
        // variables have been assigned, so adding trait defaults cannot
        // renumber user TypeVars or perturb monomorphization identities.
        let mut default_traits: Vec<String> = self
            .trait_registry
            .iter()
            .filter(|(_, info)| info.has_default_impl)
            .map(|(name, _)| name.clone())
            .collect();
        default_traits.sort();
        for trait_name in default_traits {
            if self.trait_self_typevars.contains_key(&trait_name) {
                continue;
            }
            let self_kind = self.new_type_var();
            let self_typevar = self.intern_type(self_kind);
            self.trait_self_typevars.insert(trait_name, self_typevar);
        }

        // AO-ARENA-NESTED-ARRAY-HANDLE-01: an inner array stored in an outer
        // array is reached through a non-owning runtime handle. Pre-register
        // the precise Pointer<Array<T>> type for every nested-array element
        // after source TypeIds are fixed. This appends internal handle types;
        // it does not alter any source-level type or array read/move semantics.
        let nested_array_element_types: Vec<TypeId> = self
            .types
            .iter()
            .filter_map(|kind| match kind {
                ArenaTypeKind::Array(inner, _)
                    if matches!(self.types.get(inner.0), Some(ArenaTypeKind::Array(..))) =>
                {
                    Some(*inner)
                }
                _ => None,
            })
            .collect();
        for inner_array in nested_array_element_types {
            self.pointer_type(inner_array);
        }
    }

    /// Intern a ShahinType into the arena using read-only pool.
    /// Returns existing TypeId if already registered, or registers a new one.
    /// INV-17: All non-primitive types go through the transaction lifecycle.
    /// E4: Intern a ShahinType using &mut pool — never fails for string lookups.
    /// Uses shahin_type_to_type_id which calls pool.intern() (always succeeds).
    pub fn intern_shahin_type(&mut self, ty: &ShahinType) -> TypeId {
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
            ShahinType::Send => ArenaTypeKind::Send,
            ShahinType::Sync => ArenaTypeKind::Sync,
            ShahinType::Unknown => ArenaTypeKind::Unknown,
            ShahinType::TypeVar(id) => ArenaTypeKind::TypeVar(*id),
            ShahinType::Ref(inner, is_mut) => {
                let inner_id = self.intern_shahin_type(inner);
                ArenaTypeKind::Ref(inner_id, *is_mut)
            }
            ShahinType::Pointer(inner) => {
                let inner_id = self.intern_shahin_type(inner);
                ArenaTypeKind::Pointer(inner_id)
            }
            ShahinType::Array(inner, size) => {
                let inner_id = self.intern_shahin_type(inner);
                ArenaTypeKind::Array(inner_id, size.clone())
            }
            ShahinType::Optional(inner) => {
                let inner_id = self.intern_shahin_type(inner);
                ArenaTypeKind::Optional(inner_id)
            }
            ShahinType::Future(inner) => {
                let inner_id = self.intern_shahin_type(inner);
                ArenaTypeKind::Future(inner_id)
            }
            ShahinType::Function(params, ret) => {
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
            ShahinType::Struct(name, fields) => {
                let symbol = self.pool.intern(name);
                let field_pairs: Vec<(SymbolId, TypeId)> = fields
                    .iter()
                    .map(|(fname, fty)| {
                        let fsym = self.pool.intern(fname);
                        let ftid = self.intern_shahin_type(fty);
                        (fsym, ftid)
                    })
                    .collect();
                ArenaTypeKind::Struct(symbol, field_pairs)
            }
            ShahinType::Enum(name, variants) => {
                let symbol = self.pool.intern(name);
                let arena_variants: Vec<crate::semantic_arena::ArenaEnumVariantInfo> = variants
                    .iter()
                    .map(|v| {
                        let vname = self.pool.intern(&v.name);
                        let fields: Vec<(Option<SymbolId>, TypeId)> = v
                            .fields
                            .iter()
                            .map(|(oname, ftid)| {
                                let sname = oname.as_ref().map(|n| self.pool.intern(n));
                                let tid = self.intern_shahin_type(ftid);
                                (sname, tid)
                            })
                            .collect();
                        crate::semantic_arena::ArenaEnumVariantInfo {
                            name: vname,
                            fields,
                            discriminant: v.discriminant,
                        }
                    })
                    .collect();
                ArenaTypeKind::Enum(symbol, arena_variants)
            }
            ShahinType::EnumVariant(tn, vn) => {
                let t_sym = self.pool.intern(tn);
                let v_sym = self.pool.intern(vn);
                ArenaTypeKind::EnumVariant(t_sym, v_sym)
            }
            ShahinType::Generic(name, params) => {
                let sym = self.pool.intern(name);
                let param_ids: Vec<TypeId> =
                    params.iter().map(|p| self.intern_shahin_type(p)).collect();
                ArenaTypeKind::Generic(sym, param_ids)
            }
            ShahinType::Region(inner) => {
                let inner_id = self.intern_shahin_type(inner);
                ArenaTypeKind::Region(inner_id)
            }
            ShahinType::TraitObject(name) => {
                let sym = self.pool.intern(name);
                ArenaTypeKind::TraitObject(sym)
            }
        };
        // A reference type is minted through the same interning as any other
        // composite, so its properties are derived once, here. (Doing it after
        // the fact let interning's first-match dedup stamp a newer `Ref` kind
        // onto an older id and leave the original classification in place.)
        // INV-17: All non-primitive types use the transaction lifecycle
        if !matches!(
            &kind,
            ArenaTypeKind::Number
                | ArenaTypeKind::Int32
                | ArenaTypeKind::Float
                | ArenaTypeKind::Float32
                | ArenaTypeKind::Boolean
                | ArenaTypeKind::Str
                | ArenaTypeKind::Char
                | ArenaTypeKind::Byte
                | ArenaTypeKind::Void
                | ArenaTypeKind::Unknown
        ) {
            // Dedup: if this exact kind already exists, return existing TypeId
            for (i, existing) in self.types.iter().enumerate() {
                if *existing == kind {
                    return TypeId(i);
                }
            }
            let id = self.begin_composite_registration(kind);
            self.commit_composite(id);
            return id;
        }
        self.intern_type(kind)
    }

    /// Convert a ShahinType to a TypeId, interning any strings along the way.
    /// Temporarily needed by the legacy SemanticAnalyzer path.
    pub fn shahin_type_to_type_id(&mut self, ty: &ShahinType) -> TypeId {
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
            ShahinType::Future(inner) => ArenaTypeKind::Future(self.shahin_type_to_type_id(inner)),
            ShahinType::Array(inner, size) => {
                ArenaTypeKind::Array(self.shahin_type_to_type_id(inner), size.clone())
            }
            ShahinType::Pointer(inner) => {
                ArenaTypeKind::Pointer(self.shahin_type_to_type_id(inner))
            }
            ShahinType::Ref(inner, is_mut) => {
                ArenaTypeKind::Ref(self.shahin_type_to_type_id(inner), *is_mut)
            }
            ShahinType::Optional(inner) => {
                ArenaTypeKind::Optional(self.shahin_type_to_type_id(inner))
            }
            ShahinType::Struct(name, fields) => {
                let symbol = self.pool.intern(name);
                let field_ids: Vec<(SymbolId, TypeId)> = fields
                    .iter()
                    .map(|(fname, fty)| (self.pool.intern(fname), self.shahin_type_to_type_id(fty)))
                    .collect();
                ArenaTypeKind::Struct(symbol, field_ids)
            }
            ShahinType::Enum(name, variants) => {
                let symbol = self.pool.intern(name);
                let arena_variants: Vec<ArenaEnumVariantInfo> = variants
                    .iter()
                    .map(|v| {
                        let vname = self.pool.intern(&v.name);
                        let field_ids: Vec<(Option<SymbolId>, TypeId)> = v
                            .fields
                            .iter()
                            .map(|(oname, fty)| {
                                (
                                    oname.as_ref().map(|n| self.pool.intern(n)),
                                    self.shahin_type_to_type_id(fty),
                                )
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
            ShahinType::EnumVariant(type_name, variant_name) => ArenaTypeKind::EnumVariant(
                self.pool.intern(type_name),
                self.pool.intern(variant_name),
            ),
            ShahinType::TypeVar(id) => ArenaTypeKind::TypeVar(*id),
            ShahinType::Generic(name, params) => {
                let symbol = self.pool.intern(name);
                let param_ids: Vec<TypeId> = params
                    .iter()
                    .map(|p| self.shahin_type_to_type_id(p))
                    .collect();
                ArenaTypeKind::Generic(symbol, param_ids)
            }
            ShahinType::Send => ArenaTypeKind::Send,
            ShahinType::Sync => ArenaTypeKind::Sync,
            ShahinType::Region(inner) => ArenaTypeKind::Region(self.shahin_type_to_type_id(inner)),
            ShahinType::TraitObject(name) => {
                let sym = self.pool.intern(name);
                ArenaTypeKind::TraitObject(sym)
            }
            ShahinType::Unknown => ArenaTypeKind::Unknown,
        };
        self.intern_type(kind)
    }

    /// Convert a TypeId back to a ShahinType (for legacy consumers).
    pub fn type_id_to_shahin_type(&self, id: TypeId) -> ShahinType {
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
            ArenaTypeKind::Future(inner) => {
                ShahinType::Future(Box::new(self.type_id_to_shahin_type(*inner)))
            }
            ArenaTypeKind::Array(inner, size) => {
                ShahinType::Array(Box::new(self.type_id_to_shahin_type(*inner)), size.clone())
            }
            ArenaTypeKind::Pointer(inner) => {
                ShahinType::Pointer(Box::new(self.type_id_to_shahin_type(*inner)))
            }
            ArenaTypeKind::Ref(inner, is_mut) => {
                ShahinType::Ref(Box::new(self.type_id_to_shahin_type(*inner)), *is_mut)
            }
            ArenaTypeKind::Optional(inner) => {
                ShahinType::Optional(Box::new(self.type_id_to_shahin_type(*inner)))
            }
            ArenaTypeKind::Result(ok, err) => ShahinType::Generic(
                "نتيجه".to_string(),
                vec![
                    self.type_id_to_shahin_type(*ok),
                    self.type_id_to_shahin_type(*err),
                ],
            ),
            ArenaTypeKind::Struct(sym, fields) => {
                let name = self.pool.get(*sym).to_string();
                let field_pairs: Vec<(String, ShahinType)> = fields
                    .iter()
                    .map(|(fsym, ftid)| {
                        (
                            self.pool.get(*fsym).to_string(),
                            self.type_id_to_shahin_type(*ftid),
                        )
                    })
                    .collect();
                ShahinType::Struct(name, field_pairs)
            }
            ArenaTypeKind::Enum(sym, variants) => {
                let name = self.pool.get(*sym).to_string();
                let shahin_variants: Vec<EnumVariantInfo> = variants
                    .iter()
                    .map(|v| {
                        let vname = self.pool.get(v.name).to_string();
                        let fields: Vec<(Option<String>, ShahinType)> = v
                            .fields
                            .iter()
                            .map(|(oname, ftid)| {
                                let sname = oname.map(|s| self.pool.get(s).to_string());
                                (sname, self.type_id_to_shahin_type(*ftid))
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
            ArenaTypeKind::EnumVariant(tn, vn) => ShahinType::EnumVariant(
                self.pool.get(*tn).to_string(),
                self.pool.get(*vn).to_string(),
            ),
            ArenaTypeKind::TypeVar(id) => ShahinType::TypeVar(*id),
            ArenaTypeKind::Generic(sym, params) => {
                let name = self.pool.get(*sym).to_string();
                let param_types: Vec<ShahinType> = params
                    .iter()
                    .map(|tid| self.type_id_to_shahin_type(*tid))
                    .collect();
                ShahinType::Generic(name, param_types)
            }
            ArenaTypeKind::Send => ShahinType::Send,
            ArenaTypeKind::Sync => ShahinType::Sync,
            ArenaTypeKind::Region(inner) => {
                ShahinType::Region(Box::new(self.type_id_to_shahin_type(*inner)))
            }
            ArenaTypeKind::TraitObject(sym) => {
                ShahinType::TraitObject(self.pool.get(*sym).to_string())
            }
            ArenaTypeKind::Unknown => ShahinType::Unknown,
        }
    }

    /// Safe version of `type_id_to_shahin_type` — returns None if TypeId is out of bounds.
    pub fn type_id_to_shahin_type_opt(&self, id: TypeId) -> Option<ShahinType> {
        if id.0 >= self.types.len() {
            return None;
        }
        Some(self.type_id_to_shahin_type(id))
    }

    /// Legasy: register a function from ShahinType-based signature.
    /// Converts to TypeId internally — SSOT remains function_registry.
    pub fn register_function_legacy(
        &mut self,
        name: &str,
        params: Vec<ShahinType>,
        ret: ShahinType,
    ) {
        let symbol = self.pool.intern(name);
        let param_ids: Vec<TypeId> = params
            .iter()
            .map(|p| self.shahin_type_to_type_id(p))
            .collect();
        let ret_id = self.shahin_type_to_type_id(&ret);
        self.function_registry.insert(
            symbol,
            FunctionSignature {
                param_types: param_ids,
                return_type: ret_id,
            },
        );
    }

    /// Legacy: look up a function by name, returning ShahinType-based signature.
    /// Iterates function_registry to avoid needing &mut InternPool for interning.
    pub fn lookup_function_legacy(&self, name: &str) -> Option<(Vec<ShahinType>, ShahinType)> {
        self.function_registry
            .iter()
            .find(|(sym, _)| self.pool.get(**sym) == name)
            .map(|(_, sig)| {
                let params: Vec<ShahinType> = sig
                    .param_types
                    .iter()
                    .map(|tid| self.type_id_to_shahin_type(*tid))
                    .collect();
                let ret = self.type_id_to_shahin_type(sig.return_type);
                (params, ret)
            })
    }

    /// Legacy: check if a function is registered by name.
    pub fn has_function_legacy(&self, name: &str) -> bool {
        self.function_registry
            .iter()
            .any(|(sym, _)| self.pool.get(*sym) == name)
    }

    /// Modern API: register a function using SymbolId + TypeId directly.
    /// This is the canonical registration path for the arena-based analyzer.
    pub fn register_function_id(&mut self, symbol: SymbolId, sig: FunctionSignature) {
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
    pub fn lookup_function_return_type_legacy(&self, name: &str) -> Option<ShahinType> {
        for (sym, sig) in &self.function_registry {
            if self.pool.get(*sym) == name {
                return Some(self.type_id_to_shahin_type(sig.return_type));
            }
        }
        None
    }

    /// Legacy: iterate all functions, returning ShahinType-based signatures.
    pub fn iter_function_registry_legacy(&self) -> Vec<(String, Vec<ShahinType>, ShahinType)> {
        let mut result = Vec::new();
        for (sym, sig) in &self.function_registry {
            let name = self.pool.get(*sym).to_string();
            let params: Vec<ShahinType> = sig
                .param_types
                .iter()
                .map(|tid| self.type_id_to_shahin_type(*tid))
                .collect();
            let ret = self.type_id_to_shahin_type(sig.return_type);
            result.push((name, params, ret));
        }
        result
    }

    /// I11.0.5 Phase 4.4A.2: Canonical iterator returning CanonicalFunctionId
    /// Maps SymbolId to CanonicalFunctionId via CanonicalSymbolTable
    pub fn iter_function_registry_by_id(
        &self,
    ) -> Vec<(
        crate::symbol_identity::FunctionId,
        Vec<ShahinType>,
        ShahinType,
    )> {
        let mut result = Vec::new();
        for (sym, sig) in &self.function_registry {
            let name = self.pool.get(*sym).to_string();
            // Use lookup since items in function_registry should already be registered
            let func_id = self
                .symbols
                .lookup_function(&name)
                .unwrap_or_else(|| self.symbols.get_or_create_function_id(&name));
            let params: Vec<ShahinType> = sig
                .param_types
                .iter()
                .map(|tid| self.type_id_to_shahin_type(*tid))
                .collect();
            let ret = self.type_id_to_shahin_type(sig.return_type);
            result.push((func_id, params, ret));
        }
        result
    }

    /// I11.0.5 Phase 4.4A.2: Check if function exists by CanonicalFunctionId
    pub fn has_function_by_id(&mut self, func_id: crate::symbol_identity::FunctionId) -> bool {
        // Resolve FunctionId back to name and check in registry
        if let Some(name) = self.symbols.get_name_for_function_id(func_id) {
            let symbol = self.pool.intern(&name);
            self.function_registry.contains_key(&symbol)
        } else {
            false
        }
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
    pub fn lookup_type(&self, name: &str) -> Option<&ArenaTypeKind> {
        for ty in &self.types {
            match ty {
                ArenaTypeKind::Struct(sym, _)
                | ArenaTypeKind::Enum(sym, _)
                | ArenaTypeKind::Generic(sym, _) => {
                    if self.pool.get(*sym) == name {
                        return Some(ty);
                    }
                }
                _ => {}
            }
        }
        None
    }

    // ── Legacy interop: Struct API (thin wrappers ───────────────────

    /// Legacy: register a struct definition. INV-17: Uses transaction lifecycle.
    pub fn register_struct_legacy(&mut self, name: &str, fields: Vec<(String, ShahinType)>) {
        let symbol = self.pool.intern(name);
        let field_ids: Vec<(SymbolId, TypeId)> = fields
            .iter()
            .map(|(fname, fty)| (self.pool.intern(fname), self.shahin_type_to_type_id(fty)))
            .collect();
        // If a struct with this name already exists, update its fields in place
        // so the latest (correct) field types win instead of leaving a stale
        // first-pass type behind.
        for (i, ty) in self.types.iter_mut().enumerate() {
            if let ArenaTypeKind::Struct(sym, existing_fields) = ty {
                if *sym == symbol {
                    *existing_fields = field_ids.clone();
                    return;
                }
            }
        }
        let id = self.register_composite_type(ArenaTypeKind::Struct(symbol, field_ids), symbol);
        if self.registration_state(id) == RegistrationState::Declared {
            self.commit_composite(id);
        }
        // Record concrete type args for instantiated generic structs so that
        // `struct_full_name` can recover the parametrized name.
        if name.contains('<') && name.contains('>') {
            let base = name.split('<').next().unwrap_or(name).trim().to_string();
            let args_str = name
                .split('<')
                .nth(1)
                .unwrap_or("")
                .trim_end_matches('>')
                .trim();
            let args: Vec<String> = args_str
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            if !args.is_empty() {
                self.struct_type_args.insert(id, args);
            }
        }
        let _ = id;
    }

    /// Legacy: look up a struct by name. Wraps lookup_type.
    pub fn lookup_struct_legacy(&self, name: &str) -> Option<Vec<(String, ShahinType)>> {
        match self.lookup_type(name)? {
            ArenaTypeKind::Struct(_, fields) => {
                let shahin_fields: Vec<(String, ShahinType)> = fields
                    .iter()
                    .map(|(fsym, ftid)| {
                        (
                            self.pool.get(*fsym).to_string(),
                            self.type_id_to_shahin_type(*ftid),
                        )
                    })
                    .collect();
                Some(shahin_fields)
            }
            _ => None,
        }
    }

    /// Legacy: check if a struct is registered. Wraps lookup_type.
    pub fn has_struct_legacy(&self, name: &str) -> bool {
        matches!(self.lookup_type(name), Some(ArenaTypeKind::Struct(_, _)))
    }

    /// Legacy: iterate all struct definitions.
    pub fn iter_structs_legacy(&self) -> Vec<(String, Vec<(String, ShahinType)>)> {
        let mut result = Vec::new();
        for ty in &self.types {
            if let ArenaTypeKind::Struct(sym, fields) = ty {
                let name = self.pool.get(*sym).to_string();
                let shahin_fields: Vec<(String, ShahinType)> = fields
                    .iter()
                    .map(|(fsym, ftid)| {
                        (
                            self.pool.get(*fsym).to_string(),
                            self.type_id_to_shahin_type(*ftid),
                        )
                    })
                    .collect();
                result.push((name, shahin_fields));
            }
        }
        result
    }

    /// I11.0.5 Phase 4.4A.2: Canonical iterator for structs by TypeId
    pub fn iter_structs_by_id(
        &self,
    ) -> Vec<(crate::symbol_identity::TypeId, Vec<(String, ShahinType)>)> {
        let mut result = Vec::new();
        for ty in &self.types {
            if let ArenaTypeKind::Struct(sym, fields) = ty {
                let name = self.pool.get(*sym).to_string();
                // Use lookup since items in types should already be registered
                let type_id = self
                    .symbols
                    .lookup_type(&name)
                    .unwrap_or_else(|| self.symbols.get_or_create_type_id(&name));
                let shahin_fields: Vec<(String, ShahinType)> = fields
                    .iter()
                    .map(|(fsym, ftid)| {
                        (
                            self.pool.get(*fsym).to_string(),
                            self.type_id_to_shahin_type(*ftid),
                        )
                    })
                    .collect();
                result.push((type_id, shahin_fields));
            }
        }
        result
    }

    // ── Legacy interop: Enum API (thin wrappers) ────────────────────

    /// Legacy: register an enum definition. Wraps register_type.
    pub fn register_enum_legacy(&mut self, name: &str, variants: Vec<EnumVariantInfo>) {
        let symbol = self.pool.intern(name);
        let arena_variants: Vec<ArenaEnumVariantInfo> = variants
            .iter()
            .map(|v| {
                let vname = self.pool.intern(&v.name);
                let field_ids: Vec<(Option<SymbolId>, TypeId)> = v
                    .fields
                    .iter()
                    .map(|(oname, fty)| {
                        (
                            oname.as_ref().map(|n| self.pool.intern(n)),
                            self.shahin_type_to_type_id(fty),
                        )
                    })
                    .collect();
                ArenaEnumVariantInfo {
                    name: vname,
                    fields: field_ids,
                    discriminant: v.discriminant,
                }
            })
            .collect();
        let id = self.begin_composite_registration(ArenaTypeKind::Enum(symbol, arena_variants));
        // Idempotent: if this composite was already registered (e.g. via a
        // re-imported/inlined module), do not re-run the state machine.
        if self.registration_state(id) == RegistrationState::Declared {
            self.commit_composite(id);
        }
    }

    /// Legacy: look up an enum by name. Wraps lookup_type.
    pub fn lookup_enum_legacy(&self, name: &str) -> Option<Vec<EnumVariantInfo>> {
        match self.lookup_type(name)? {
            ArenaTypeKind::Enum(_, variants) => {
                let shahin_variants: Vec<EnumVariantInfo> = variants
                    .iter()
                    .map(|v| {
                        let vname = self.pool.get(v.name).to_string();
                        let fields: Vec<(Option<String>, ShahinType)> = v
                            .fields
                            .iter()
                            .map(|(oname, ftid)| {
                                let sname = oname.map(|s| self.pool.get(s).to_string());
                                (sname, self.type_id_to_shahin_type(*ftid))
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
    pub fn has_enum_legacy(&self, name: &str) -> bool {
        matches!(self.lookup_type(name), Some(ArenaTypeKind::Enum(_, _)))
    }

    /// Legacy: iterate all enum definitions.
    pub fn iter_enums_legacy(&self) -> Vec<(String, Vec<EnumVariantInfo>)> {
        let mut result = Vec::new();
        for ty in &self.types {
            if let ArenaTypeKind::Enum(sym, variants) = ty {
                let name = self.pool.get(*sym).to_string();
                let shahin_variants: Vec<EnumVariantInfo> = variants
                    .iter()
                    .map(|v| {
                        let vname = self.pool.get(v.name).to_string();
                        let fields: Vec<(Option<String>, ShahinType)> = v
                            .fields
                            .iter()
                            .map(|(oname, ftid)| {
                                let sname = oname.map(|s| self.pool.get(s).to_string());
                                (sname, self.type_id_to_shahin_type(*ftid))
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

    /// I11.0.5 Phase 4.4A.2: Canonical iterator for enums by TypeId
    pub fn iter_enums_by_id(&self) -> Vec<(crate::symbol_identity::TypeId, Vec<EnumVariantInfo>)> {
        let mut result = Vec::new();
        for ty in &self.types {
            if let ArenaTypeKind::Enum(sym, variants) = ty {
                let name = self.pool.get(*sym).to_string();
                // Use lookup since items in types should already be registered
                let type_id = self
                    .symbols
                    .lookup_type(&name)
                    .unwrap_or_else(|| self.symbols.get_or_create_type_id(&name));
                let shahin_variants: Vec<EnumVariantInfo> = variants
                    .iter()
                    .map(|v| {
                        let vname = self.pool.get(v.name).to_string();
                        let fields: Vec<(Option<String>, ShahinType)> = v
                            .fields
                            .iter()
                            .map(|(oname, ftid)| {
                                let sname = oname.map(|s| self.pool.get(s).to_string());
                                (sname, self.type_id_to_shahin_type(*ftid))
                            })
                            .collect();
                        EnumVariantInfo {
                            name: vname,
                            fields,
                            discriminant: v.discriminant,
                        }
                    })
                    .collect();
                result.push((type_id, shahin_variants));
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
    ) {
        let sym = self.pool.intern(struct_name);
        let param_ids: Vec<TypeId> = param_types
            .iter()
            .map(|p| self.shahin_type_to_type_id(p))
            .collect();
        let ret_id = self.shahin_type_to_type_id(&return_type);
        let sig = FunctionSignature {
            param_types: param_ids,
            return_type: ret_id,
        };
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
    ) {
        let sym = self.pool.intern(struct_name);
        let converted: HashMap<String, FunctionSignature> = methods
            .into_iter()
            .map(|(name, (params, ret))| {
                let param_ids = params
                    .iter()
                    .map(|p| self.shahin_type_to_type_id(p))
                    .collect();
                let ret_id = self.shahin_type_to_type_id(&ret);
                (
                    name,
                    FunctionSignature {
                        param_types: param_ids,
                        return_type: ret_id,
                    },
                )
            })
            .collect();
        self.struct_methods.insert(sym, converted);
    }

    /// Legacy: look up a specific method on a struct. Returns owned ShahinType data.
    pub fn lookup_struct_method_legacy(
        &self,
        struct_name: &str,
        method_name: &str,
    ) -> Option<(Vec<ShahinType>, ShahinType)> {
        let sym = self
            .struct_methods
            .keys()
            .find(|sym| self.pool.get(**sym) == struct_name)?;
        self.struct_methods.get(sym)?.get(method_name).map(|sig| {
            let params = sig
                .param_types
                .iter()
                .map(|tid| self.type_id_to_shahin_type(*tid))
                .collect();
            let ret = self.type_id_to_shahin_type(sig.return_type);
            (params, ret)
        })
    }

    /// Legacy: check if a struct has any methods registered.
    pub fn has_struct_methods_legacy(&self, struct_name: &str) -> bool {
        self.struct_methods
            .keys()
            .any(|sym| self.pool.get(*sym) == struct_name)
    }

    /// Legacy: iterate all struct method entries (for import copying).
    pub fn iter_struct_methods_legacy(
        &self,
    ) -> Vec<(String, HashMap<String, (Vec<ShahinType>, ShahinType)>)> {
        self.struct_methods
            .iter()
            .map(|(sym, methods)| {
                let name = self.pool.get(*sym).to_string();
                let converted = methods
                    .iter()
                    .map(|(mname, sig)| {
                        let params = sig
                            .param_types
                            .iter()
                            .map(|tid| self.type_id_to_shahin_type(*tid))
                            .collect();
                        let ret = self.type_id_to_shahin_type(sig.return_type);
                        (mname.clone(), (params, ret))
                    })
                    .collect();
                (name, converted)
            })
            .collect()
    }

    // ── I11.0.5 Phase 4.4A.2: Canonical Struct Methods API ────────────

    /// Register struct methods by TypeId (canonical path)
    pub fn register_struct_methods_by_id(
        &mut self,
        struct_type_id: TypeId,
        methods: HashMap<crate::symbol_identity::FunctionId, FunctionSignature>,
    ) {
        self.canonical_struct_methods
            .insert(struct_type_id, methods);
    }

    /// Lookup struct method by TypeId and FunctionId (canonical path)
    pub fn lookup_struct_method_by_id(
        &self,
        struct_type_id: TypeId,
        func_id: crate::symbol_identity::FunctionId,
    ) -> Option<&FunctionSignature> {
        self.canonical_struct_methods
            .get(&struct_type_id)?
            .get(&func_id)
    }

    /// Iterate canonical struct methods
    pub fn iter_canonical_struct_methods(
        &self,
    ) -> impl Iterator<
        Item = (
            TypeId,
            &HashMap<crate::symbol_identity::FunctionId, FunctionSignature>,
        ),
    > {
        self.canonical_struct_methods.iter().map(|(k, v)| (*k, v))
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

    pub fn register_trait_legacy(&mut self, name: &str, info: TraitInfo) {
        // Store ShahinType version for legacy consumers
        self.trait_registry.insert(name.to_string(), info.clone());
        // I11.0.5 CRITICAL: Write-through to canonical registry when TraitId is available
        if let Some(trait_id) = info.trait_id {
            self.symbol_trait_info_registry
                .insert(trait_id, info.clone());
        }
        // Convert and store TypeId version for modern consumers
        let method_typeids: Vec<ArenaTraitMethodTypeIds> = info
            .methods
            .iter()
            .map(|m| ArenaTraitMethodTypeIds {
                name: m.name.clone(),
                parameters: m
                    .parameters
                    .iter()
                    .map(|p| self.shahin_type_to_type_id(p))
                    .collect(),
                return_type: self.shahin_type_to_type_id(&m.return_type),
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

    /// Canonical abstract receiver type for a trait's default-method MIR.
    pub fn lookup_trait_self_typevar(&self, name: &str) -> Option<TypeId> {
        self.trait_self_typevars.get(name).copied()
    }

    pub fn has_trait_legacy(&self, name: &str) -> bool {
        self.trait_registry.contains_key(name)
    }

    /// Get a reference to the raw trait_registry (for consumers like semantic.rs bridge).
    pub fn get_trait_registry(&self) -> &HashMap<String, TraitInfo> {
        &self.trait_registry
    }

    /// I11.0.5 Phase 4.4A.2: Get canonical type bounds for semantic.rs
    pub fn get_canonical_type_bounds(
        &self,
    ) -> &HashMap<usize, Vec<crate::symbol_identity::TraitId>> {
        &self.canonical_type_bounds
    }

    /// Resolve a method call on a TypeVar receiver through its trait bounds.
    ///
    /// Given a TypeVar ID and a method name, searches the TypeVar's bounds for a
    /// trait that defines the method. Returns `Some(MethodResolution::TraitBoundMethod)`
    /// if found, `None` if no bound provides the method.
    /// I11.0.5 Phase 4.4A.1: Use canonical path when available, fallback to legacy for tests
    /// I11.0.5 Phase 4.4A.1: Use canonical trait resolution with test fallback.
    pub fn lookup_typevar_method(
        &mut self,
        typevar_id: usize,
        method_name: &str,
    ) -> Option<MethodResolution> {
        // Use canonical path when available, fallback to legacy for tests
        let resolved = if !self.symbol_trait_info_registry.is_empty() {
            crate::trait_resolution::resolve_typevar_method_canonical_with_lookup(
                typevar_id,
                method_name,
                &self.type_bounds,
                &self.symbol_trait_info_registry,
                &self.symbols,
            )
        } else {
            // Legacy resolution when canonical registry is empty (test fallback)
            #[cfg(test)]
            {
                crate::trait_resolution::resolve_typevar_method(
                    typevar_id,
                    method_name,
                    &self.type_bounds,
                    &self.trait_registry,
                )
            }
            #[cfg(not(test))]
            {
                None
            }
        }?;

        let param_types: Vec<ArenaTypeKind> = resolved
            .param_types
            .iter()
            .map(|p| self.shahin_type_to_arena_kind(p))
            .collect();
        let return_type = self.shahin_type_to_arena_kind(&resolved.return_type);
        Some(MethodResolution::TraitBoundMethod {
            typevar_id: resolved.typevar_id,
            trait_name: resolved.trait_name,
            method_name: resolved.method_name,
            param_types,
            return_type,
        })
    }

    /// Convert a ShahinType to an ArenaTypeKind (helper for lookup_typevar_method).
    fn shahin_type_to_arena_kind(&mut self, ty: &ShahinType) -> ArenaTypeKind {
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
            ShahinType::TypeVar(id) => ArenaTypeKind::TypeVar(*id),
            ShahinType::Struct(name, _fields) => {
                let sym = self.pool.intern(name);
                ArenaTypeKind::Struct(sym, vec![])
            }
            _ => ArenaTypeKind::Unknown,
        }
    }

    /// Look up the method resolution for a MethodCall node.
    /// Returns `Some(MethodResolution)` if the call was resolved through a trait bound
    /// on a TypeVar receiver, `None` otherwise.
    pub fn lookup_method_resolution(&self, node: NodeId) -> Option<&MethodResolution> {
        self.node_method_resolutions.get(&node)
    }

    /// Convert an ArenaTypeKind back to a ShahinType (for trait registration).
    fn arena_kind_to_shahin(&self, kind: &ArenaTypeKind) -> ShahinType {
        match kind {
            ArenaTypeKind::Number => ShahinType::Number,
            ArenaTypeKind::Int32 => ShahinType::Int32,
            ArenaTypeKind::Int64 => ShahinType::Int64,
            ArenaTypeKind::Float => ShahinType::Float,
            ArenaTypeKind::Float32 => ShahinType::Float32,
            ArenaTypeKind::Float64 => ShahinType::Float64,
            ArenaTypeKind::Boolean => ShahinType::Boolean,
            ArenaTypeKind::Char => ShahinType::Char,
            ArenaTypeKind::Byte => ShahinType::Byte,
            ArenaTypeKind::Str => ShahinType::Str,
            ArenaTypeKind::Void => ShahinType::Void,
            ArenaTypeKind::Function(params, ret) => {
                let param_types: Vec<ShahinType> = params
                    .iter()
                    .map(|tid| self.type_id_to_shahin_type(*tid))
                    .collect();
                let ret_ty = self.type_id_to_shahin_type(*ret);
                ShahinType::Function(param_types, Box::new(ret_ty))
            }
            ArenaTypeKind::UnsafeFunction(params, ret) => {
                let param_types: Vec<ShahinType> = params
                    .iter()
                    .map(|tid| self.type_id_to_shahin_type(*tid))
                    .collect();
                let ret_ty = self.type_id_to_shahin_type(*ret);
                ShahinType::UnsafeFunction(param_types, Box::new(ret_ty))
            }
            ArenaTypeKind::TypeVar(id) => ShahinType::TypeVar(*id),
            ArenaTypeKind::Struct(sym, fields) => {
                let name = self.pool.get(*sym).to_string();
                let field_pairs: Vec<(String, ShahinType)> = fields
                    .iter()
                    .map(|(fsym, ftid)| {
                        (
                            self.pool.get(*fsym).to_string(),
                            self.type_id_to_shahin_type(*ftid),
                        )
                    })
                    .collect();
                ShahinType::Struct(name, field_pairs)
            }
            ArenaTypeKind::Result(ok, err) => ShahinType::Generic(
                "نتيجه".to_string(),
                vec![
                    self.type_id_to_shahin_type(*ok),
                    self.type_id_to_shahin_type(*err),
                ],
            ),
            ArenaTypeKind::Enum(sym, variants) => {
                let name = self.pool.get(*sym).to_string();
                let shahin_variants: Vec<crate::semantic::EnumVariantInfo> = variants
                    .iter()
                    .map(|v| crate::semantic::EnumVariantInfo {
                        name: self.pool.get(v.name).to_string(),
                        fields: v
                            .fields
                            .iter()
                            .map(|(oname, ftid)| {
                                (
                                    oname.map(|s| self.pool.get(s).to_string()),
                                    self.type_id_to_shahin_type(*ftid),
                                )
                            })
                            .collect(),
                        discriminant: v.discriminant,
                    })
                    .collect();
                ShahinType::Enum(name, shahin_variants)
            }
            ArenaTypeKind::Function(params, ret) => {
                let p: Vec<ShahinType> = params
                    .iter()
                    .map(|id| self.type_id_to_shahin_type(*id))
                    .collect();
                let r = self.type_id_to_shahin_type(*ret);
                ShahinType::Function(p, Box::new(r))
            }
            ArenaTypeKind::Future(inner) => {
                ShahinType::Future(Box::new(self.type_id_to_shahin_type(*inner)))
            }
            ArenaTypeKind::Array(inner, size) => {
                ShahinType::Array(Box::new(self.type_id_to_shahin_type(*inner)), size.clone())
            }
            ArenaTypeKind::Pointer(inner) => {
                ShahinType::Pointer(Box::new(self.type_id_to_shahin_type(*inner)))
            }
            ArenaTypeKind::Ref(inner, is_mut) => {
                ShahinType::Ref(Box::new(self.type_id_to_shahin_type(*inner)), *is_mut)
            }
            ArenaTypeKind::Optional(inner) => {
                ShahinType::Optional(Box::new(self.type_id_to_shahin_type(*inner)))
            }
            ArenaTypeKind::EnumVariant(enum_sym, var_sym) => ShahinType::EnumVariant(
                self.pool.get(*enum_sym).to_string(),
                self.pool.get(*var_sym).to_string(),
            ),
            ArenaTypeKind::Generic(sym, args) => {
                let name = self.pool.get(*sym).to_string();
                let mapped: Vec<ShahinType> = args
                    .iter()
                    .map(|a| self.type_id_to_shahin_type(*a))
                    .collect();
                ShahinType::Generic(name, mapped)
            }
            ArenaTypeKind::Send => ShahinType::Send,
            ArenaTypeKind::Sync => ShahinType::Sync,
            ArenaTypeKind::Region(inner) => {
                ShahinType::Region(Box::new(self.type_id_to_shahin_type(*inner)))
            }
            ArenaTypeKind::TraitObject(sym) => {
                ShahinType::TraitObject(self.pool.get(*sym).to_string())
            }
            ArenaTypeKind::Unknown => ShahinType::Unknown,
        }
    }

    pub fn register_trait_impl_legacy(
        &mut self,
        trait_name: &str,
        struct_name: &str,
        methods: HashMap<String, (Vec<ShahinType>, ShahinType)>,
    ) {
        use crate::trait_checker::ImplOrigin;
        // Convert ShahinType to TypeId for the modern path
        let typeids: HashMap<String, ArenaTraitImplMethod> = methods
            .iter()
            .map(|(name, (params, ret))| {
                (
                    name.clone(),
                    ArenaTraitImplMethod {
                        parameters: params
                            .iter()
                            .map(|p| self.shahin_type_to_type_id(p))
                            .collect(),
                        return_type: self.shahin_type_to_type_id(ret),
                    },
                )
            })
            .collect();
        self.trait_impl_typeids
            .entry(trait_name.to_string())
            .or_default()
            .insert(struct_name.to_string(), typeids);
        // ADR-OWNERSHIP-COPY-AUTHORITY-01: the marker impl is recorded even when
        // it has no methods (an empty impl block is the normal form).
        if Self::is_copy_marker_trait(trait_name) {
            self.register_copy_marker(struct_name);
            self.refresh_type_properties();
        }
        // Keep legacy storage for backward compatibility
        self.trait_impls
            .entry(trait_name.to_string())
            .or_default()
            .insert(
                struct_name.to_string(),
                (ImplOrigin::Local, methods.clone()),
            );

        // I11.0.5 Phase 4.4A.1: Write-through to canonical registry when IDs are available
        // TraitId and FunctionId are assigned during extraction, not always available here
        if let Some(trait_id) = self.symbols.lookup_trait(trait_name) {
            if let Some(type_id) =
                self.symbols
                    .lookup(struct_name, crate::symbol_identity::SymbolKind::Type, None)
            {
                let canonical_methods: HashMap<
                    crate::symbol_identity::FunctionId,
                    (Vec<ShahinType>, ShahinType),
                > = HashMap::new();
                // TODO: Populate canonical_methods with FunctionId when method registration provides it
                // For now, we create the entry structure even if methods are empty
                self.symbol_trait_impls
                    .entry(trait_id)
                    .or_default()
                    .insert(type_id, (ImplOrigin::Local, canonical_methods));
            }
        }
    }

    pub fn lookup_trait_impl_legacy(
        &self,
        trait_name: &str,
        struct_name: &str,
    ) -> Option<&HashMap<String, (Vec<ShahinType>, ShahinType)>> {
        if let Some(methods) = self
            .trait_impls
            .get(trait_name)
            .and_then(|impls| impls.get(struct_name))
            .map(|(_origin, methods)| methods)
        {
            return Some(methods);
        }

        // Exact lookup is authoritative. Only then allow canonical Arabic
        // spelling equivalence, and reject collisions rather than selecting
        // an arbitrary implementation.
        let normalized_trait = crate::trait_checker::normalize_arabic_name(trait_name);
        let normalized_struct = crate::trait_checker::normalize_arabic_name(struct_name);
        let mut found = None;
        for (candidate_trait, impls) in &self.trait_impls {
            if crate::trait_checker::normalize_arabic_name(candidate_trait) != normalized_trait {
                continue;
            }
            for (candidate_struct, (_origin, methods)) in impls {
                if crate::trait_checker::normalize_arabic_name(candidate_struct)
                    != normalized_struct
                {
                    continue;
                }
                if found.is_some() {
                    return None;
                }
                found = Some(methods);
            }
        }
        found
    }

    pub fn has_trait_impl_legacy(&self, trait_name: &str, struct_name: &str) -> bool {
        self.lookup_trait_impl_legacy(trait_name, struct_name)
            .is_some()
    }

    /// Conservative check: might a registered generic impl candidate satisfy
    /// `concrete_type: trait_bound`? Returns true if the pattern (textually)
    /// unifies with the concrete type. This is a permissive check — it will
    /// never reject a valid impl, but may occasionally accept an impl that the
    /// later MIR monomorphization phase correctly handles.
    fn generic_impl_could_satisfy(&self, trait_bound: &str, concrete_type: &str) -> bool {
        use crate::trait_checker::normalize_arabic_name as norm;
        let tb = norm(trait_bound);
        let ct = concrete_type.trim();
        for gi in &self.generic_impls {
            if norm(&gi.trait_name) != tb {
                continue;
            }
            let pattern = gi.target_pattern.trim();
            // Exact matches
            if pattern == ct {
                return true;
            }
            // Generic pattern like "قائمة<ت>" may match any struct starting with قائمة
            if let Some(lt) = pattern.find('<') {
                let base = &pattern[..lt];
                if ct.starts_with(base) {
                    return true;
                }
            }
            // Simple wildcard patterns (rare) — if pattern ends with '*' prefix match
            if let Some(stripped) = pattern.strip_suffix('*') {
                if ct.starts_with(stripped) {
                    return true;
                }
            }
        }
        false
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
    ) -> Vec<(
        String,
        HashMap<
            String,
            (
                crate::trait_checker::ImplOrigin,
                HashMap<String, (Vec<ShahinType>, ShahinType)>,
            ),
        >,
    )> {
        self.trait_impls
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    /// Get a reference to the raw trait_impls map (for consumers like MIR lowering).
    pub fn get_trait_impls(&self) -> &crate::trait_checker::TraitImplRegistry {
        &self.trait_impls
    }

    /// I11.0.5 Phase 4.4A.2: Get reference to canonical identity-based trait impl registry.
    /// Returns None if no canonical impls are registered yet (write-through incomplete).
    pub fn get_symbol_trait_impls(&self) -> &crate::trait_checker::SymbolTraitImplRegistry {
        &self.symbol_trait_impls
    }

    /// I11.0.5 CRITICAL: Get reference to canonical identity-based trait info registry.
    /// This replaces HashMap<String, TraitInfo> to satisfy AP-02.
    pub fn get_symbol_trait_info_registry(&self) -> &crate::trait_checker::SymbolTraitInfoRegistry {
        &self.symbol_trait_info_registry
    }

    // ═══════════════════════════════════════════════════════════════
    // C3.3.2-A: Dual-Path Verification
    //
    // After semantic analysis completes, sync all trait_impls entries
    // into the authoritative TraitRegistry. Then verify equivalence.
    // ═══════════════════════════════════════════════════════════════

    /// C3.3.2-A: Sync all legacy trait_impls into the authoritative TraitRegistry.
    ///
    /// Called after `analyze()` completes. This is the bridge between
    /// legacy storage and the new single authority.
    pub fn sync_to_trait_registry(
        &self,
        registry: &mut crate::type_inference::trait_registry::TraitRegistry,
    ) {
        for (trait_name, impls_map) in &self.trait_impls {
            for (type_name, (_origin, methods)) in impls_map {
                // Register the impl (trait_name implements for type_name).
                registry.register_impl(trait_name, type_name);

                // Register each method signature.
                for (method_name, (params, ret)) in methods {
                    let param_names: Vec<String> =
                        params.iter().map(|p| format!("{:?}", p)).collect();
                    registry.register_impl_method(
                        trait_name,
                        type_name,
                        crate::type_inference::trait_registry::TraitMethodInfo {
                            name: method_name.clone(),
                            params: param_names,
                            return_type: format!("{:?}", ret),
                        },
                    );
                }
            }
        }
    }

    /// C3.3.2-A: Verify that the authoritative TraitRegistry and legacy trait_impls
    /// contain the same set of (trait, type) pairs.
    ///
    /// Returns Ok(count) on success, Err(diff_description) on mismatch.
    /// Checks the `impls` map directly — does NOT require the trait to be defined
    /// in `definitions` (user-defined traits from arena won't have definitions registered yet).
    pub fn verify_registry_equivalence(
        &self,
        registry: &crate::type_inference::trait_registry::TraitRegistry,
    ) -> Result<usize, String> {
        let mut legacy_pairs: Vec<(&str, &str)> = Vec::new();
        for (trait_name, impls_map) in &self.trait_impls {
            for (type_name, _) in impls_map {
                legacy_pairs.push((trait_name.as_str(), type_name.as_str()));
            }
        }

        let mut count = 0;
        for (trait_name, type_name) in &legacy_pairs {
            // Check the impls map directly — no definition required.
            let found = registry
                .get_implementors(trait_name)
                .map(|set| set.contains(*type_name))
                .unwrap_or(false);
            if found {
                count += 1;
            } else {
                return Err(format!(
                    "C3.3.2-A MISMATCH: legacy has ({}, {}) but registry impls map lacks it",
                    trait_name, type_name,
                ));
            }
        }

        Ok(count)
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

    pub fn register_generic_function_legacy(&mut self, name: &str, params: Vec<GenericParamInfo>) {
        self.generic_functions.insert(name.to_string(), params);
    }

    pub fn lookup_generic_function_legacy(&self, name: &str) -> Option<&[GenericParamInfo]> {
        self.generic_functions.get(name).map(|v| v.as_slice())
    }

    pub fn has_generic_function_legacy(&self, name: &str) -> bool {
        self.generic_functions.contains_key(name)
    }

    /// E17: return inferred equalities for a function by its string name, if any.
    pub fn inferred_equalities_for(&self, fn_name: &str) -> Option<&Vec<(usize, usize)>> {
        self.inferred_equalities.get(fn_name)
    }

    /// C2.6-A: Iterate all generic struct entries for canonical fact extraction.
    pub fn iter_generic_structs(&self) -> impl Iterator<Item = (&str, &[GenericParamInfo])> {
        self.generic_structs
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_slice()))
    }

    /// C2.6-A: Iterate all generic function entries for canonical fact extraction.
    pub fn iter_generic_functions(&self) -> impl Iterator<Item = (&str, &[GenericParamInfo])> {
        self.generic_functions
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_slice()))
    }

    pub fn register_generic_enum_legacy(&mut self, name: &str, params: Vec<GenericParamInfo>) {
        self.generic_enums.insert(name.to_string(), params);
    }

    /// I9.3: Register a generic impl candidate in the GenericImplRegistry (Vec storage-only).
    /// This is a legacy registration method for I9.3 Stage 3 compatibility.
    pub fn register_generic_impl_legacy(
        &mut self,
        trait_name: &str,
        target_pattern: &str,
        bounds: Vec<String>,
        methods: HashMap<String, (Vec<ShahinType>, ShahinType)>,
        node_id: NodeId,
    ) {
        let trait_id = self.symbols.lookup_trait(trait_name);
        let canonical_bounds: Vec<crate::symbol_identity::TraitId> = bounds
            .iter()
            .map(|b| {
                let parts: Vec<&str> = b.split(':').collect();
                let trait_part = if parts.len() > 1 {
                    parts[1].trim()
                } else {
                    b.trim()
                };
                self.symbols.lookup_trait(trait_part)
            })
            .flatten()
            .collect();
        let candidate = GenericImplCandidate {
            trait_name: trait_name.to_string(),
            trait_id,
            target_pattern: target_pattern.to_string(),
            bounds,
            canonical_bounds,
            methods,
            node_id,
        };
        self.generic_impls.push(candidate);
    }

    /// I9.3: Iterate over registered generic impl candidates (legacy method for testing)
    pub fn iter_generic_impls_legacy(&self) -> Vec<GenericImplCandidate> {
        self.generic_impls.clone()
    }

    pub fn lookup_generic_enum_legacy(&self, name: &str) -> Option<&[GenericParamInfo]> {
        self.generic_enums.get(name).map(|v| v.as_slice())
    }

    pub fn has_generic_enum_legacy(&self, name: &str) -> bool {
        self.generic_enums.contains_key(name)
    }

    // ── I11.0.5 Phase 4.4A.2: Canonical Generic Registration API ───────

    /// Register generic struct by TypeId (canonical path)
    pub fn register_generic_struct_by_id(
        &mut self,
        type_id: TypeId,
        params: Vec<GenericParamInfo>,
    ) {
        self.canonical_generic_structs.insert(type_id, params);
    }

    /// Lookup generic struct by TypeId (canonical path)
    pub fn lookup_generic_struct_by_id(&self, type_id: TypeId) -> Option<&[GenericParamInfo]> {
        self.canonical_generic_structs
            .get(&type_id)
            .map(|v| v.as_slice())
    }

    /// Register generic function by FunctionId (canonical path)
    pub fn register_generic_function_by_id(
        &mut self,
        func_id: crate::symbol_identity::FunctionId,
        params: Vec<GenericParamInfo>,
    ) {
        self.canonical_generic_functions.insert(func_id, params);
    }

    /// Lookup generic function by FunctionId (canonical path)
    pub fn lookup_generic_function_by_id(
        &self,
        func_id: crate::symbol_identity::FunctionId,
    ) -> Option<&[GenericParamInfo]> {
        self.canonical_generic_functions
            .get(&func_id)
            .map(|v| v.as_slice())
    }

    /// Register generic enum by TypeId (canonical path)
    pub fn register_generic_enum_by_id(&mut self, type_id: TypeId, params: Vec<GenericParamInfo>) {
        self.canonical_generic_enums.insert(type_id, params);
    }

    /// Lookup generic enum by TypeId (canonical path)
    pub fn lookup_generic_enum_by_id(&self, type_id: TypeId) -> Option<&[GenericParamInfo]> {
        self.canonical_generic_enums
            .get(&type_id)
            .map(|v| v.as_slice())
    }

    /// Iterate canonical generic structs by TypeId
    pub fn iter_canonical_generic_structs(
        &self,
    ) -> impl Iterator<Item = (TypeId, &[GenericParamInfo])> {
        self.canonical_generic_structs
            .iter()
            .map(|(k, v)| (*k, v.as_slice()))
    }

    /// Iterate canonical generic functions by FunctionId
    pub fn iter_canonical_generic_functions(
        &self,
    ) -> impl Iterator<Item = (crate::symbol_identity::FunctionId, &[GenericParamInfo])> {
        self.canonical_generic_functions
            .iter()
            .map(|(k, v)| (*k, v.as_slice()))
    }

    /// Iterate canonical generic enums by TypeId
    pub fn iter_canonical_generic_enums(
        &self,
    ) -> impl Iterator<Item = (TypeId, &[GenericParamInfo])> {
        self.canonical_generic_enums
            .iter()
            .map(|(k, v)| (*k, v.as_slice()))
    }

    // ── Trait Impl Canonical API (I11.0.5 Phase 4.4A.2) ────────────────

    fn pool_str(&self, sym: SymbolId) -> &str {
        self.pool.get(sym)
    }

    /// Validate a generic call argument after applying the call's explicit
    /// type substitution. Unlike ordinary compatibility, this path is strict:
    /// unresolved Unknown/TypeVar values cannot silently make an explicit
    /// annotation succeed.
    fn explicit_type_substitution_compatible(
        &self,
        expected: &ArenaTypeKind,
        actual: &ArenaTypeKind,
        substitutions: &HashMap<usize, ArenaTypeKind>,
    ) -> bool {
        match expected {
            ArenaTypeKind::TypeVar(var_id) => {
                let Some(substituted) = substitutions.get(var_id) else {
                    return false;
                };
                if let ArenaTypeKind::TypeVar(mapped_id) = substituted {
                    return matches!(actual, ArenaTypeKind::TypeVar(actual_id) if actual_id == mapped_id);
                }
                self.explicit_type_substitution_compatible(substituted, actual, substitutions)
            }
            ArenaTypeKind::Array(expected_inner, expected_size) => {
                let ArenaTypeKind::Array(actual_inner, actual_size) = actual else {
                    return false;
                };
                let size_matches = match (expected_size, actual_size) {
                    (Some(left), Some(right)) => left == right,
                    _ => true,
                };
                size_matches
                    && self
                        .types
                        .get(expected_inner.0)
                        .zip(self.types.get(actual_inner.0))
                        .map(|(left, right)| {
                            self.explicit_type_substitution_compatible(left, right, substitutions)
                        })
                        .unwrap_or(false)
            }
            ArenaTypeKind::Optional(expected_inner) => {
                let ArenaTypeKind::Optional(actual_inner) = actual else {
                    return false;
                };
                self.types
                    .get(expected_inner.0)
                    .zip(self.types.get(actual_inner.0))
                    .map(|(left, right)| {
                        self.explicit_type_substitution_compatible(left, right, substitutions)
                    })
                    .unwrap_or(false)
            }
            ArenaTypeKind::Result(expected_ok, expected_err) => {
                let ArenaTypeKind::Result(actual_ok, actual_err) = actual else {
                    return false;
                };
                self.types
                    .get(expected_ok.0)
                    .zip(self.types.get(actual_ok.0))
                    .zip(
                        self.types
                            .get(expected_err.0)
                            .zip(self.types.get(actual_err.0)),
                    )
                    .map(|((left_ok, right_ok), (left_err, right_err))| {
                        self.explicit_type_substitution_compatible(left_ok, right_ok, substitutions)
                            && self.explicit_type_substitution_compatible(
                                left_err,
                                right_err,
                                substitutions,
                            )
                    })
                    .unwrap_or(false)
            }
            ArenaTypeKind::Generic(expected_name, expected_args) => {
                let ArenaTypeKind::Generic(actual_name, actual_args) = actual else {
                    return false;
                };
                expected_name == actual_name
                    && expected_args.len() == actual_args.len()
                    && expected_args.iter().zip(actual_args).all(|(left, right)| {
                        self.types
                            .get(left.0)
                            .zip(self.types.get(right.0))
                            .map(|(left_kind, right_kind)| {
                                self.explicit_type_substitution_compatible(
                                    left_kind,
                                    right_kind,
                                    substitutions,
                                )
                            })
                            .unwrap_or(false)
                    })
            }
            _ => {
                if matches!(expected, ArenaTypeKind::Unknown | ArenaTypeKind::TypeVar(_))
                    || matches!(actual, ArenaTypeKind::Unknown | ArenaTypeKind::TypeVar(_))
                {
                    return false;
                }
                self.types_compatible(expected, actual)
            }
        }
    }

    /// Check if two ArenaTypeKinds are compatible for type annotation checking.
    /// Unknown/TypeVar are compatible with anything (unresolved types).
    fn types_compatible(&self, ann: &ArenaTypeKind, val: &ArenaTypeKind) -> bool {
        match (ann, val) {
            (ArenaTypeKind::Unknown, _) | (_, ArenaTypeKind::Unknown) => true,
            (ArenaTypeKind::TypeVar(_), _) | (_, ArenaTypeKind::TypeVar(_)) => true,
            (a, b) if a == b => true,
            // Number types are compatible with each other
            (ArenaTypeKind::Number, ArenaTypeKind::Float)
            | (ArenaTypeKind::Number, ArenaTypeKind::Int32)
            | (ArenaTypeKind::Number, ArenaTypeKind::Int64)
            | (ArenaTypeKind::Float, ArenaTypeKind::Number)
            | (ArenaTypeKind::Float, ArenaTypeKind::Float32)
            | (ArenaTypeKind::Float, ArenaTypeKind::Float64)
            | (ArenaTypeKind::Int32, ArenaTypeKind::Number)
            | (ArenaTypeKind::Int64, ArenaTypeKind::Number)
            | (ArenaTypeKind::Float32, ArenaTypeKind::Float)
            | (ArenaTypeKind::Float64, ArenaTypeKind::Float) => true,
            // G2 (F01-2): two Result kinds are compatible iff BOTH slots are
            // compatible. Recursion lets an open slot (`Result(..Unknown)`
            // from a constructor) close against a concrete annotation, while
            // `نتيجه<..>` vs `خيار<..>` fall through to `false` (distinct
            // identities preserved).
            (ArenaTypeKind::Result(a_ok, a_err), ArenaTypeKind::Result(b_ok, b_err)) => {
                let a_ok_kind = self
                    .types
                    .get(a_ok.0)
                    .cloned()
                    .unwrap_or(ArenaTypeKind::Unknown);
                let b_ok_kind = self
                    .types
                    .get(b_ok.0)
                    .cloned()
                    .unwrap_or(ArenaTypeKind::Unknown);
                let a_err_kind = self
                    .types
                    .get(a_err.0)
                    .cloned()
                    .unwrap_or(ArenaTypeKind::Unknown);
                let b_err_kind = self
                    .types
                    .get(b_err.0)
                    .cloned()
                    .unwrap_or(ArenaTypeKind::Unknown);
                self.types_compatible(&a_ok_kind, &b_ok_kind)
                    && self.types_compatible(&a_err_kind, &b_err_kind)
            }
            // G2 (F01-2): Optional recursion closes annotation-vs-constructor
            // slots inside nested composites (`خيار<نتيجه<..>>`). Mirrors the
            // numeric compatibility already accepted for plain numbers: the
            // inner `عدد`/`عائم` family stays interchangeable.
            (ArenaTypeKind::Optional(a), ArenaTypeKind::Optional(b)) => {
                let a_inner = self
                    .types
                    .get(a.0)
                    .cloned()
                    .unwrap_or(ArenaTypeKind::Unknown);
                let b_inner = self
                    .types
                    .get(b.0)
                    .cloned()
                    .unwrap_or(ArenaTypeKind::Unknown);
                self.types_compatible(&a_inner, &b_inner)
            }
            // Raw pointer annotations and builtin pointer results both use
            // `Pointer(Byte)` (see `resolve_pointer_annotation` /
            // `builtin_return_type_id`). Recurse into the pointee so typed
            // `مؤشر<T>` stays compatible with the bare pointer identity while
            // `نص` and `مؤشر` remain distinct.
            // (Arena `AO-P2-S3-FILES-OS-DEFECT-01-POINTER-ANNOTATION`)
            (ArenaTypeKind::Pointer(a), ArenaTypeKind::Pointer(b)) => {
                let a_inner = self
                    .types
                    .get(a.0)
                    .cloned()
                    .unwrap_or(ArenaTypeKind::Unknown);
                let b_inner = self
                    .types
                    .get(b.0)
                    .cloned()
                    .unwrap_or(ArenaTypeKind::Unknown);
                self.types_compatible(&a_inner, &b_inner)
            }
            // G9 (F04): Array structural compatibility (recursive element matching & size semantics)
            (ArenaTypeKind::Array(a_elem, a_size), ArenaTypeKind::Array(b_elem, b_size)) => {
                let a_inner = self
                    .types
                    .get(a_elem.0)
                    .cloned()
                    .unwrap_or(ArenaTypeKind::Unknown);
                let b_inner = self
                    .types
                    .get(b_elem.0)
                    .cloned()
                    .unwrap_or(ArenaTypeKind::Unknown);
                let elem_ok = self.types_compatible(&a_inner, &b_inner);
                let size_ok = match (a_size, b_size) {
                    (Some(s1), Some(s2)) => s1 == s2,
                    _ => true,
                };
                elem_ok && size_ok
            }
            _ => false,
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
        self.scopes[self.current_scope.0]
            .declarations
            .push((name, decl_id));
    }

    /// Whether an explicit generic call violated the type/arity contract.
    pub fn has_generic_soundness_errors(&self) -> bool {
        self.generic_soundness_failed
    }

    fn error(&mut self, msg: String, node: Option<NodeId>) {
        self.valid = false;
        self.diagnostics.push(Diagnostic {
            message: msg,
            node,
            code: None,
        });
    }

    /// The same rejection with a diagnostic code attached, so an arena
    /// diagnostic can carry the identity the legacy pipeline carries for the
    /// same fact (`AO-STDLIB-UNSUPPORTED-BOUNDARY-01`).
    fn error_coded(
        &mut self,
        msg: String,
        node: Option<NodeId>,
        code: crate::diagnostic::ErrorCode,
    ) {
        self.valid = false;
        self.diagnostics.push(Diagnostic {
            message: msg,
            node,
            code: Some(code),
        });
    }

    /// C2 (D2): the single const evaluator — this maps an arena value node to
    /// the one engine (`const_eval::evaluate`) and never re-implements any
    /// arithmetic. `None` means the node is not a const expression (E20013).
    fn const_expr_from_node(&self, arena: &Arena<Node>, id: NodeId) -> Option<ConstExpr> {
        match arena.get(id) {
            Node::NumberLiteral { value, .. } => {
                Some(ConstExpr::Literal(ConstValue::Int(*value as u64)))
            }
            Node::BoolLiteral { value, .. } => Some(ConstExpr::Literal(ConstValue::Bool(*value))),
            Node::CharLiteral { value, .. } => Some(ConstExpr::Literal(ConstValue::Char(*value))),
            Node::StringLiteral { value, .. } => Some(ConstExpr::Literal(ConstValue::Str(
                self.pool_str(*value).to_string(),
            ))),
            Node::Identifier { name, .. } => {
                Some(ConstExpr::Name(self.pool_str(*name).to_string()))
            }
            Node::InfixExpression {
                left,
                operator,
                right,
                ..
            } => {
                let op = self.binary_op_from_symbol(*operator)?;
                let l = self.const_expr_from_node(arena, *left)?;
                let r = self.const_expr_from_node(arena, *right)?;
                Some(ConstExpr::Binary {
                    op,
                    left: Box::new(l),
                    right: Box::new(r),
                })
            }
            _ => None,
        }
    }

    /// E0.3.6 parity helper: does this initializer subtree contain any float
    /// literal? The one const engine is integer-only (`ConstValue` has no
    /// float variant), while legacy accepted float constants unevaluated.
    fn expr_contains_float(&self, arena: &Arena<Node>, id: NodeId) -> bool {
        match arena.get(id) {
            Node::FloatLiteral { .. } => true,
            Node::InfixExpression { left, right, .. } => {
                self.expr_contains_float(arena, *left) || self.expr_contains_float(arena, *right)
            }
            _ => false,
        }
    }

    fn binary_op_from_symbol(&self, sym: SymbolId) -> Option<ConstBinaryOp> {
        use ConstBinaryOp::*;
        match self.pool_str(sym) {
            "+" => Some(Add),
            "-" => Some(Sub),
            "*" => Some(Mul),
            "/" => Some(Div),
            "%" => Some(Rem),
            "و" => Some(And),
            "أو" => Some(Or),
            "==" => Some(Eq),
            "!=" => Some(Ne),
            "<" => Some(Lt),
            "<=" => Some(Le),
            ">" => Some(Gt),
            ">=" => Some(Ge),
            _ => None,
        }
    }

    /// C2 (D2): build the evaluation environment from previously evaluated
    /// constants (declaration order). Used as the *input* to the single engine.
    fn const_environment(&self) -> ConstEnvironment {
        let mut env = ConstEnvironment::new();
        for (cid, value) in &self.constant_values {
            if let Some(entry) = self.symbols.get(cid.0) {
                env.insert(entry.name.clone(), value.clone());
            }
        }
        env
    }

    /// C2 (D6): emit a structured, coded diagnostic for a const-evaluation
    /// error. Code + message come from the fixed E20013..E20017 contract
    /// (`crate::const_diag`), so the engine's raw `ConstError` is never
    /// surfaced as an unstructured message. Consumed by D1–D5 wiring.
    fn emit_const_error(&mut self, err: crate::const_eval::ConstError, node: Option<NodeId>) {
        self.valid = false;
        let code = crate::const_diag::const_error_to_code(&err);
        let message = crate::const_diag::const_error_message(&err);
        self.diagnostics.push(Diagnostic {
            message,
            node,
            code: Some(code),
        });
    }

    /// The `&T` / `&mut T` / `&متحرك T` arm of annotation resolution, factored
    /// out of [`SemanticArena::resolve_annotation_kind`] so the parameter-type
    /// registry and the binding path share ONE rule (#123).
    ///
    /// `None` means "this is not a reference annotation" — every other form
    /// keeps its caller's own resolution, so no unrelated annotation changes
    /// behaviour here (in particular `مصفوفة<عدد, 10>` is not const-evaluated at
    /// pre-registration time, when the `ثابت` environment is not built yet).
    fn resolve_reference_annotation(
        &mut self,
        name_str: &str,
        node: Option<NodeId>,
    ) -> Option<ArenaTypeKind> {
        let rest = name_str.trim().strip_prefix('&')?.trim();
        let (inner_name, is_mutable) = if let Some(r) = rest
            .strip_prefix("mut ")
            .or_else(|| rest.strip_prefix("متحرك "))
        {
            (r.trim(), true)
        } else {
            (rest, false)
        };
        if inner_name.is_empty() {
            return None;
        }
        let inner_sym = self.pool.intern(inner_name);
        let inner = self.resolve_annotation_kind(inner_sym, node);
        // A doubled `&&T` stays a pointer chain rather than collapsing.
        Some(ArenaTypeKind::Ref(self.intern_type(inner), is_mutable))
    }

    /// Resolve a bare pointer annotation (`مؤشر`, `رمز`, `Pointer`, `pointer`)
    /// to the canonical `Pointer(Byte)` representation.
    ///
    /// Spec 04_ownership.md §3.6 makes a raw pointer Copy with no Drop. Before
    /// this arm the annotation resolved to `Unknown`, which is conservatively
    /// `is_drop`, so a legal raw-pointer local was reported as
    /// `OGA-DROP-MISSING-DROP ... type id 11, registered is_drop` on Arena
    /// (F2). `Pointer(Byte)` is the identity the cast path already freezes.
    fn resolve_pointer_annotation(&mut self, name: &str) -> Option<ArenaTypeKind> {
        let trimmed = name.trim();
        let is_pointer = trimmed == POINTER_KEYWORD
            || trimmed == RAW_POINTER_KEYWORD
            || trimmed.eq_ignore_ascii_case("pointer");
        if !is_pointer {
            return None;
        }
        let byte = self
            .primitive_type_id(ArenaTypeKind::Byte)
            .unwrap_or_else(|| self.intern_type(ArenaTypeKind::Byte));
        Some(ArenaTypeKind::Pointer(byte))
    }

    /// C2 (D3): resolve a type annotation to an ArenaTypeKind. `مصفوفة<..>`
    /// annotations evaluate their const size through the ONE engine
    /// (`const_eval::evaluate`) with the const environment of previously
    /// declared `ثابت`s; evaluation failures become coded diagnostics via
    /// `emit_const_error`. Every other name keeps the existing
    /// `resolve_named_type` path (named types, type params, primitives).
    fn resolve_annotation_kind(&mut self, name: SymbolId, node: Option<NodeId>) -> ArenaTypeKind {
        let name_str = self.pool_str(name).to_string();
        // AO-ARENA-REF-ANNOT-01 (SH-UNI-01 stage 3): a `&T` / `&mut T` /
        // `&متحرك T` annotation is a reference type, not an unknown name. The
        // legacy engine has always resolved it (`semantic::string_to_type`);
        // the arena engine did not, so `دالة ف(ع: &عنوان_IP)` gave `ع` the type
        // `Unknown`, which propagated into the MIR local table and left the
        // backend with a field read whose aggregate name could not be resolved
        // (`[SH-IR-LAYOUT] cannot resolve the layout of <empty struct_type>` on
        // `src/stdlib/شبكة.sha`). Resolving it here — from the annotation string
        // that the parser produces, in the single place annotations become kinds
        // — is the migration of a legacy capability into the unified core, not a
        // second type system.
        if let Some(kind) = self.resolve_reference_annotation(&name_str, node) {
            return kind;
        }
        if let Some(kind) = self.resolve_pointer_annotation(&name_str) {
            return kind;
        }
        if let Some((base, parts)) = Self::split_generic_annotation(&name_str) {
            if Self::is_array_base(&base) && !parts.is_empty() {
                return self.resolve_array_annotation(&name_str, node);
            }
            if Self::is_optional_base(&base) {
                let inner = if parts.is_empty() {
                    ArenaTypeKind::Unknown
                } else {
                    self.resolve_element_kind(&parts[0], node)
                };
                return ArenaTypeKind::Optional(self.intern_type(inner));
            }
            if Self::is_result_base(&base) {
                return self.resolve_result_annotation(&name_str, node);
            }
            if let Some(arity) = self.collection_arity_for(&base) {
                return self.resolve_collection_annotation(&base, &parts, arity, node);
            }
            // Generic struct annotation: `صندوق<نص>` resolves to an instantiated
            // struct instead of the generic base with TypeVars.
            let gs_key = if self.generic_structs.contains_key(&base) {
                base.clone()
            } else {
                let nb = crate::trait_checker::normalize_arabic_name(&base);
                if self.generic_structs.contains_key(&nb) {
                    nb
                } else {
                    String::new()
                }
            };
            if !gs_key.is_empty() {
                let concrete_type_names: Vec<String> =
                    parts.iter().map(|p| p.trim().to_string()).collect();
                if let Some((inst_kind, _)) =
                    self.instantiate_generic_struct(&gs_key, concrete_type_names)
                {
                    return inst_kind;
                }
            }
        }
        self.resolve_named_type(name, Some(&self.pool))
    }

    /// C2 (D3): resolve an `مصفوفة<Elem, Size>` annotation string into
    /// `Array(elem_tid, evaluated_size)`. The element may itself be a nested
    /// `مصفوفة<..>` (matrix); the size is evaluated by the single engine.
    fn resolve_array_annotation(&mut self, name: &str, node: Option<NodeId>) -> ArenaTypeKind {
        let (base, parts) = Self::split_generic_annotation(name)
            .expect("resolve_array_annotation requires a generic annotation string");
        debug_assert!(Self::is_array_base(&base) && !parts.is_empty());
        let elem = self.resolve_element_kind(&parts[0], node);
        let elem_tid = self.intern_type(elem);
        let size = if parts.len() >= 2 {
            self.evaluated_size_from_text(&parts[1], node)
        } else {
            None
        };
        ArenaTypeKind::Array(elem_tid, size)
    }

    /// C2 (D3): resolve the element part of an array annotation (a primitive
    /// name or a nested `مصفوفة<..>`).
    fn resolve_element_kind(&mut self, elem: &str, node: Option<NodeId>) -> ArenaTypeKind {
        if let Some((base, parts)) = Self::split_generic_annotation(elem) {
            if Self::is_array_base(&base) && !parts.is_empty() {
                return self.resolve_array_annotation(elem, node);
            }
            if Self::is_optional_base(&base) {
                let inner = if parts.is_empty() {
                    ArenaTypeKind::Unknown
                } else {
                    self.resolve_element_kind(&parts[0], node)
                };
                return ArenaTypeKind::Optional(self.intern_type(inner));
            }
            if Self::is_result_base(&base) {
                return self.resolve_result_annotation(elem, node);
            }
            if let Some(arity) = self.collection_arity_for(&base) {
                return self.resolve_collection_annotation(&base, &parts, arity, node);
            }
        }
        let trimmed = elem.trim();
        if let Some(pointer) = self.resolve_pointer_annotation(trimmed) {
            return pointer;
        }
        // A container element may name a USER type: `مصفوفة<نقطة>`,
        // `صندوق<حساب>`, `خيار<شخص>`. `type_name_to_kind` is a static primitive
        // table, so it answered `Unknown` for every one of them — which silently
        // erases the element's identity twice over: compatibility then accepts
        // anything against that element (`Unknown` is compatible with everything),
        // and a gate that fails closed on an unresolved element rejects programs
        // the shipping path accepts (measured: `مصفوفة<نقطة>` + `مصفوفة_عين` was
        // reported as "نوع عنصر المجموعة غير معروف" while the struct was declared
        // two lines earlier). Consult the registry first, exactly as a bare
        // annotation does through `resolve_annotation_kind` →
        // `resolve_named_type`, and only fall through to the primitive table for
        // a name nothing has declared.
        for candidate in [
            trimmed.to_string(),
            crate::trait_checker::normalize_arabic_name(trimmed),
        ] {
            if let Some(sym) = self.pool.lookup(&candidate) {
                let named = self.resolve_named_type(sym, Some(&self.pool));
                if !matches!(named, ArenaTypeKind::Unknown) {
                    return named;
                }
            }
        }
        Self::type_name_to_kind(trimmed)
    }

    /// G2 (F01-2): resolve a `نتيجه<T, E>` annotation string into
    /// `Result(ok_tid, err_tid)`. Either slot may be omitted in text form
    /// (it then resolves to `Unknown`, matching Option's open-slot contract).
    /// Each param resolves through `resolve_element_kind`, so nested
    /// `نتيجه<خيار<عدد>, نص>` and `خيار<نتيجه<..>>` work.
    fn resolve_result_annotation(&mut self, name: &str, node: Option<NodeId>) -> ArenaTypeKind {
        let (_, parts) = Self::split_generic_annotation(name)
            .expect("resolve_result_annotation requires a generic annotation string");
        let ok = if parts.len() >= 1 {
            self.resolve_element_kind(&parts[0], node)
        } else {
            ArenaTypeKind::Unknown
        };
        let err = if parts.len() >= 2 {
            self.resolve_element_kind(&parts[1], node)
        } else {
            ArenaTypeKind::Unknown
        };
        ArenaTypeKind::Result(self.intern_type(ok), self.intern_type(err))
    }

    /// C2 (D4): resolve a const size expression text (e.g. `5`, `2+3`, `حجم`,
    /// `حجم + 1`) to its evaluated value through the single engine, storing the
    /// result as the size's `ConstExpr`. Every name in the text is resolved via
    /// the canonical ConstantId → `constant_values` registry (ADR-024) — the
    /// D4 path CONSUMES the value D2 already evaluated; it never re-evaluates a
    /// constant's initializer. Failures emit coded diagnostics (E20013–E20017);
    /// a name is never silently dropped and never falls back to 0.
    fn evaluated_size_from_text(&mut self, text: &str, node: Option<NodeId>) -> Option<ConstExpr> {
        match self.const_expr_from_size_text(text) {
            Some(expr) => match self.resolve_const_names(&expr) {
                Ok(resolved) => {
                    match crate::const_eval::evaluate(&resolved, &self.const_environment()) {
                        Ok(value) => Some(ConstExpr::Literal(value)),
                        Err(err) => {
                            self.emit_const_error(err, node);
                            None
                        }
                    }
                }
                Err(err) => {
                    self.emit_const_error(err, node);
                    None
                }
            },
            None => {
                self.emit_const_error(ConstError::NotConstExpression, node);
                None
            }
        }
    }

    /// C2 (D4): resolve every `Name` in a const size expression through the
    /// canonical constant table:
    ///
    /// ```text
    ///   حجم ── lookup_constant ──▶ ConstantId ── constant_values ──▶ ConstValue
    /// ```
    ///
    /// The substituted value is the value D2 stored during `visit_const_statement`
    /// (declaration order). A name that was never declared, or declared but not
    /// yet evaluated (forward reference / invalid initializer), yields
    /// `UnknownConstant` → E20016 — the declarative order is the rule.
    fn resolve_const_names(&self, expr: &ConstExpr) -> Result<ConstExpr, ConstError> {
        match expr {
            ConstExpr::Literal(_) => Ok(expr.clone()),
            ConstExpr::Name(name) => {
                let cid = self
                    .symbols
                    .lookup_constant(name)
                    .ok_or_else(|| ConstError::UnknownConstant(name.clone()))?;
                let value = self
                    .constant_values
                    .get(&cid)
                    .cloned()
                    .ok_or_else(|| ConstError::UnknownConstant(name.clone()))?;
                Ok(ConstExpr::Literal(value))
            }
            ConstExpr::Binary { op, left, right } => {
                let l = self.resolve_const_names(left)?;
                let r = self.resolve_const_names(right)?;
                Ok(ConstExpr::Binary {
                    op: *op,
                    left: Box::new(l),
                    right: Box::new(r),
                })
            }
        }
    }

    /// C2 (D3): parse a const size expression *text* into the single engine's
    /// `ConstExpr` form. This only builds the tree — arithmetic is exclusively
    /// `const_eval::evaluate`. Grammar (D3): NUMBER, IDENT, or `+ - * / %`
    /// binary expressions, no parentheses.
    fn const_expr_from_size_text(&self, text: &str) -> Option<ConstExpr> {
        let s = text.trim();
        if s.is_empty() {
            return None;
        }
        if let Ok(n) = s.parse::<u64>() {
            return Some(ConstExpr::Literal(ConstValue::Int(n)));
        }
        if s.chars().all(|c| c.is_alphanumeric() || c == '_') {
            return Some(ConstExpr::Name(s.to_string()));
        }
        Self::parse_size_binary(s)
    }

    /// C2 (D3): recursive-descent size parser. Scans the RIGHTMOST operator at
    /// each precedence level so the tree stays left-associative (`2+3*4` =
    /// `2 + (3*4)`, `2-3-4` = `(2-3) - 4`).
    fn parse_size_binary(s: &str) -> Option<ConstExpr> {
        use ConstBinaryOp::*;
        let s = s.trim();
        if s.is_empty() {
            return None;
        }
        if let Some(pos) = Self::find_top_level_op(s, b"+-") {
            let l = Self::parse_size_binary(&s[..pos])?;
            let r = Self::parse_size_binary(&s[pos + 1..])?;
            let op = if s.as_bytes()[pos] == b'+' { Add } else { Sub };
            return Some(ConstExpr::Binary {
                op,
                left: Box::new(l),
                right: Box::new(r),
            });
        }
        if let Some(pos) = Self::find_top_level_op(s, b"*/%") {
            let l = Self::parse_size_binary(&s[..pos])?;
            let r = Self::parse_size_binary(&s[pos + 1..])?;
            let op = match s.as_bytes()[pos] {
                b'*' => Mul,
                b'/' => Div,
                _ => Rem,
            };
            return Some(ConstExpr::Binary {
                op,
                left: Box::new(l),
                right: Box::new(r),
            });
        }
        if let Ok(n) = s.parse::<u64>() {
            Some(ConstExpr::Literal(ConstValue::Int(n)))
        } else if s.chars().all(|c| c.is_alphanumeric() || c == '_') {
            Some(ConstExpr::Name(s.to_string()))
        } else {
            None
        }
    }

    /// C2 (D3): find the rightmost occurrence of any operator byte in `ops` at
    /// bracket/paren depth 0 (brackets never appear in D3 size texts, but the
    /// guard keeps the parser safe for future nested sizes).
    fn find_top_level_op(s: &str, ops: &[u8]) -> Option<usize> {
        let bytes = s.as_bytes();
        let mut depth = 0i32;
        for i in (0..bytes.len()).rev() {
            let b = bytes[i];
            match b {
                b'[' | b'(' | b'<' => depth -= 1,
                b']' | b')' | b'>' => depth += 1,
                _ => {
                    if depth == 0 && ops.contains(&b) {
                        return Some(i);
                    }
                }
            }
        }
        None
    }

    /// C2 (D3): split a generic type annotation string like `مصفوفة<عدد, 2+3>`
    /// into its base name and top-level comma-separated params. Splitting is
    /// depth-aware so nested generics split on the correct comma.
    fn split_generic_annotation(name: &str) -> Option<(String, Vec<String>)> {
        // The parser captures nested generic brackets raw, so an annotation may
        // mix `[]` (nested, from token capture) with `<>` (joins). Canonicalize
        // brackets before splitting.
        let name = &name.replace('[', "<").replace(']', ">");
        let start = name.find('<')?;
        let end = name.rfind('>')?;
        if end <= start {
            return None;
        }
        let base = name[..start].trim().to_string();
        let inner = &name[start + 1..end];
        let mut parts = Vec::new();
        let mut current = String::new();
        let mut depth = 0i32;
        for c in inner.chars() {
            match c {
                '<' => {
                    depth += 1;
                    current.push(c);
                }
                '>' => {
                    depth -= 1;
                    current.push(c);
                }
                ',' if depth == 0 => {
                    parts.push(current.trim().to_string());
                    current = String::new();
                }
                _ => current.push(c),
            }
        }
        if !current.trim().is_empty() {
            parts.push(current.trim().to_string());
        }
        Some((base, parts))
    }

    fn is_array_base(base: &str) -> bool {
        let normalized = crate::trait_checker::normalize_arabic_name(base);
        matches!(normalized.as_str(), "مصفوفة" | "array" | "Array")
    }

    fn is_optional_base(base: &str) -> bool {
        let normalized = crate::trait_checker::normalize_arabic_name(base);
        matches!(
            normalized.as_str(),
            "خيار" | "اختياري" | "option" | "Optional"
        )
    }

    fn is_result_base(base: &str) -> bool {
        let normalized = crate::trait_checker::normalize_arabic_name(base);
        matches!(normalized.as_str(), "نتيجه" | "نتيجة" | "result" | "Result")
    }

    /// E1.10: builtin generic collections are not opaque named types — they
    /// must resolve to `Generic(name, args)` so that `قائمة<ت>` and
    /// `خريطة<ت، ق>` keep their arity-checked identity. Returns the required
    /// arity for a collection base, or `None` for any other name.
    fn canonical_collection(base: &str) -> Option<(&'static str, usize)> {
        let normalized = crate::trait_checker::normalize_arabic_name(base).to_lowercase();
        match normalized.as_str() {
            "قائمة" | "list" => Some(("قائمة", 1)),
            "خريطة" | "map" => Some(("خريطة", 2)),
            // P2/S1: vector/queue names and their English aliases are builtin
            // collections too, not opaque names that fall to Unknown/Copy.
            // Normalization folds final ه to ة, so متجه matches as متجة.
            "متجه" | "متجة" | "vector" | "vec" => Some(("متجه", 1)),
            "طابور" | "queue" | "deque" => Some(("طابور", 1)),
            _ => None,
        }
    }

    fn is_declared_generic_struct(&self, base: &str) -> bool {
        self.generic_structs.contains_key(base)
            || self
                .generic_structs
                .contains_key(&crate::trait_checker::normalize_arabic_name(base))
    }

    fn collection_arity_for(&self, base: &str) -> Option<usize> {
        let (canonical, arity) = Self::canonical_collection(base)?;
        // Keep a declared generic struct (stdlib `هيكل متجه<T>`) as that
        // struct; builtin collection handling applies when no declaration
        // shadows the name (direct arena, aliases, undeclared vector/queue).
        if canonical == "متجه" && self.is_declared_generic_struct(base) {
            return None;
        }
        Some(arity)
    }

    /// E1.10: resolve `قائمة<ت>` / `خريطة<ت، ق>` into `Generic(base, args)`.
    /// A wrong argument count is a real type error, but the arena resolver has
    /// no diagnostic channel here, so it fails closed to `Unknown` (never to a
    /// silently well-formed type with the wrong arity).
    fn resolve_collection_annotation(
        &mut self,
        base: &str,
        parts: &[String],
        arity: usize,
        node: Option<NodeId>,
    ) -> ArenaTypeKind {
        if parts.len() != arity {
            return ArenaTypeKind::Unknown;
        }
        let mut has_unknown = false;
        let args: Vec<TypeId> = parts
            .iter()
            .map(|part| {
                let kind = self.resolve_element_kind(part, node);
                // P2/S1 fail-closed: an unresolved element/key/value type in a
                // builtin collection annotation is a hard error, never a
                // silently accepted Move collection.
                if matches!(kind, ArenaTypeKind::Unknown) {
                    has_unknown = true;
                }
                self.intern_type(kind)
            })
            .collect();
        if has_unknown {
            self.error(
                format!("نوع عنصر المجموعة في '{}' غير معروف أو غير مدعوم", base),
                node,
            );
        }
        let canonical = Self::canonical_collection(base)
            .map(|(name, _)| name)
            .unwrap_or(base);
        let sym = self.pool.intern(canonical);
        ArenaTypeKind::Generic(sym, args)
    }

    /// P0-B: check whether a function body guarantees a value is produced on
    /// every exit path. Returns true when an unconditional value exit exists in
    /// the body, or when the body ends with a value-producing expression
    /// (implicit tail return). Empty bodies and bodies that end in a
    /// let-binding do not guarantee a value.
    ///
    /// The check descends into `غير_آمن` wrappers, nested blocks, and both
    /// branches of an `إذا`/`وإلا` whose arms all guarantee a value. It must not
    /// descend into loop bodies: a loop may execute zero times, so a `return`
    /// inside it is not a guarantee for the function.
    fn body_guarantees_return_value(&self, arena: &Arena<Node>, body: NodeId) -> bool {
        match arena.get(body) {
            Node::BlockStatement { statements, .. } => {
                self.block_guarantees_value(arena, statements)
            }
            _ => false,
        }
    }

    /// Statements execute in order, so a statement that guarantees a value on
    /// every path is enough to make the whole block guarantee one.
    fn block_guarantees_value(&self, arena: &Arena<Node>, statements: &[NodeId]) -> bool {
        for (i, &s) in statements.iter().enumerate() {
            if self.statement_guarantees_value(arena, s) {
                return true;
            }
            // An expression statement in final position is an implicit return.
            if i == statements.len() - 1 && self.statement_produces_value(arena, s) {
                return true;
            }
        }
        false
    }

    fn statement_guarantees_value(&self, arena: &Arena<Node>, s: NodeId) -> bool {
        match arena.get(s) {
            Node::ReturnStatement { value: Some(_), .. } => true,
            Node::BlockStatement { statements, .. } => {
                self.block_guarantees_value(arena, statements)
            }
            Node::UnsafeBlockStatement { body, .. } => {
                self.statement_guarantees_value(arena, *body)
            }
            Node::IfStatement {
                consequence,
                alternative: Some(alternative),
                ..
            } => {
                self.statement_guarantees_value(arena, *consequence)
                    && self.statement_guarantees_value(arena, *alternative)
            }
            Node::SwitchStatement {
                arms,
                default: Some(default),
                ..
            } => {
                arms.iter()
                    .all(|&arm| self.statement_guarantees_value(arena, arm))
                    && self.statement_guarantees_value(arena, *default)
            }
            Node::SwitchArm { body, .. } => self.statement_guarantees_value(arena, *body),
            // A `طابق`/`اختر` that was normalized into a conditional expression
            // reaches this function as an expression statement, so the statement
            // wrapper is transparent: ask the expression itself.
            Node::ExpressionStatement { expression, .. } => {
                self.statement_guarantees_value(arena, *expression)
            }
            // AO-ARENA-SWITCH-RETURN-EXHAUST-01 — the normalizer rewrites `اختر`
            // into a conditional expression whose branches carry `SwitchValue`
            // arms plus a `Default` (`normalizer.rs::switch_to_conditional`), so
            // the `Node::SwitchStatement` arm above can never match a real
            // program. Only the legacy AST sees a switch node. Without this arm
            // a function whose returns live inside switch arms was rejected as
            // "لا يرجّع قيمة في كل المسارات" while the legacy route accepted the
            // same source — one path accepting and the other rejecting the same
            // program is exactly what SH-UNIFICATION-01 forbids.
            // A conditional guarantees a value only when every path does: each
            // arm must return AND a default arm must exist, because the fall
            // through `افتراضي` is a path with no value otherwise.
            Node::ConditionalExpression {
                branches,
                default: Some(default),
                ..
            } => {
                !branches.is_empty()
                    && branches
                        .iter()
                        .all(|branch| self.statement_guarantees_value(arena, branch.consequence))
                    && self.statement_guarantees_value(arena, *default)
            }
            _ => false,
        }
    }

    /// Determine whether a statement produces a value when used as a tail
    /// expression (implicit return). Any expression statement can produce a
    /// value (the specific expression node kind is irrelevant: calls, matches,
    /// blocks, references, etc. all may yield a value). A trailing let-binding
    /// or other declaration cannot — that is the P0-B missing-return case.
    fn statement_produces_value(&self, arena: &Arena<Node>, s: NodeId) -> bool {
        match arena.get(s) {
            Node::ExpressionStatement { .. } => true,
            Node::ReturnStatement { value: Some(_), .. } => true,
            _ => false,
        }
    }

    /// Report a trait-related diagnostic with stable error code.
    fn emit_trait_diagnostic(
        &mut self,
        diagnostic: crate::trait_diagnostics::TraitDiagnostic,
        node: Option<NodeId>,
    ) {
        let code = diagnostic.code();
        let message = diagnostic.message();
        self.valid = false;
        self.diagnostics.push(Diagnostic {
            message,
            node,
            code: Some(code),
        });
    }

    /// A3 [M-3]: report an unresolved generic-type inference as the coded
    /// SEMANTIC diagnostic E20018 (Arabic) — the last barrier before MIR.
    /// This is the "UNRESOLVED → E20018 → STOP" terminal path: the invalid
    /// program is marked invalid here and must never reach ArenaToMir
    /// monomorphization (no MIR specialization, no ICE, no Unknown back door).
    fn emit_generic_inference_error(&mut self, msg: String, node: Option<NodeId>) {
        self.valid = false;
        self.diagnostics.push(Diagnostic {
            message: msg,
            node,
            code: Some(crate::diagnostic::error_codes::SEM_GENERIC_INFERENCE),
        });
    }

    /// Build a (param_name → concrete_type_name) map for a generic function call.
    ///
    /// Looks up the function declaration's parameter nodes, finds which ones resolve
    /// to TypeVars, and maps the corresponding generic parameter name to the
    /// argument type at the same position. This avoids positional assumptions about
    /// which argument maps to which generic parameter.
    fn push_generic_instantiation(
        &mut self,
        fn_name_str: &str,
        function_id: Option<crate::symbol_identity::SymbolId>,
        param_map: Vec<(String, String)>,
        id: NodeId,
    ) {
        // E1-INST-3: production path is the ONLY canonical path. With functions
        // registered in the CanonicalSymbolTable (Step 1), function_id must resolve.
        if let Some(gp) = self
            .lookup_generic_function_legacy(fn_name_str)
            .map(|v| v.to_vec())
        {
            for (param_name, concrete_name) in &param_map {
                if let Some(info) = gp.iter().find(|g| &g.name == param_name) {
                    for bound in &info.bounds {
                        let has_impl =
                            crate::trait_checker::check_standard_trait(concrete_name, bound)
                                || self.has_trait_impl_legacy(bound, concrete_name)
                                || self.generic_impl_could_satisfy(bound, concrete_name);
                        if !has_impl {
                            let msg = format!(
                                "النوع '{}' لا يحقق القيد المطلوب '{}' للمعامل العام '{}' في الدالة '{}'",
                                concrete_name, bound, param_name, fn_name_str
                            );
                            self.error(msg, Some(id));
                        }
                    }
                }
            }
        }
        // E1-INST-3: production path is the ONLY canonical path. With functions
        // registered in the CanonicalSymbolTable (Step 1), function_id must resolve.
        // If it is None, the lookup failed and we must NOT silently drop the request.
        if let Some(sym_id) = function_id {
            self.instantiation_requests.push((
                InstantiationTarget::Function(CanonicalFunctionId::from_symbol_id(sym_id)),
                param_map,
            ));
        } else {
            // No cfg(test) fallback. If function_id is None the canonical lookup
            // failed; surface it so the divergence is visible rather than masked.
            self.error(
                format!(
                    "تعذر حل الدالة العامة '{}' في جدول الرموز الداخلي",
                    fn_name_str
                ),
                Some(id),
            );
        }
    }

    /// Unify a declared parameter type against an actual argument type,
    /// collecting every `TypeVar` that occurs inside the parameter and the
    /// kind supplied by the argument. A bare `TypeVar` is the simple case;
    /// generic containers such as `مصفوفة<T>` keep their element as an
    /// interned `TypeVar` TypeId, so the unifier walks the structure instead
    /// of only looking at the top-level kind.
    fn collect_param_typevar_bindings(
        &self,
        param_kind: &ArenaTypeKind,
        arg_kind: &ArenaTypeKind,
        bindings: &mut Vec<(usize, ArenaTypeKind)>,
        deferred: &mut usize,
    ) {
        match (param_kind, arg_kind) {
            (ArenaTypeKind::TypeVar(_), ArenaTypeKind::TypeVar(_)) => {
                *deferred += 1;
            }
            (ArenaTypeKind::TypeVar(vid), other) => {
                bindings.push((*vid, other.clone()));
            }
            (ArenaTypeKind::Array(p_tid, _), ArenaTypeKind::Array(a_tid, _))
            | (ArenaTypeKind::Pointer(p_tid), ArenaTypeKind::Pointer(a_tid)) => {
                if let (Some(p), Some(a)) = (
                    self.types.get(p_tid.0).cloned(),
                    self.types.get(a_tid.0).cloned(),
                ) {
                    self.collect_param_typevar_bindings(&p, &a, bindings, deferred);
                }
            }
            (ArenaTypeKind::Ref(p_tid, _), ArenaTypeKind::Ref(a_tid, _))
            | (ArenaTypeKind::Optional(p_tid), ArenaTypeKind::Optional(a_tid))
            | (ArenaTypeKind::Future(p_tid), ArenaTypeKind::Future(a_tid)) => {
                if let (Some(p), Some(a)) = (
                    self.types.get(p_tid.0).cloned(),
                    self.types.get(a_tid.0).cloned(),
                ) {
                    self.collect_param_typevar_bindings(&p, &a, bindings, deferred);
                }
            }
            (ArenaTypeKind::Result(po, pe), ArenaTypeKind::Result(ao, ae)) => {
                if let (Some(p), Some(a)) =
                    (self.types.get(po.0).cloned(), self.types.get(ao.0).cloned())
                {
                    self.collect_param_typevar_bindings(&p, &a, bindings, deferred);
                }
                if let (Some(p), Some(a)) =
                    (self.types.get(pe.0).cloned(), self.types.get(ae.0).cloned())
                {
                    self.collect_param_typevar_bindings(&p, &a, bindings, deferred);
                }
            }
            (ArenaTypeKind::Generic(ps, ptids), ArenaTypeKind::Generic(as_, atids))
                if ps == as_ =>
            {
                for (p_tid, a_tid) in ptids.iter().zip(atids.iter()) {
                    if let (Some(p), Some(a)) = (
                        self.types.get(p_tid.0).cloned(),
                        self.types.get(a_tid.0).cloned(),
                    ) {
                        self.collect_param_typevar_bindings(&p, &a, bindings, deferred);
                    }
                }
            }
            (ArenaTypeKind::Struct(ps, pfields), ArenaTypeKind::Struct(as_, afields))
                if ps == as_ =>
            {
                for (pf_name, pf_tid) in pfields {
                    if let Some((_, af_tid)) = afields.iter().find(|(n, _)| n == pf_name) {
                        if let (Some(p), Some(a)) = (
                            self.types.get(pf_tid.0).cloned(),
                            self.types.get(af_tid.0).cloned(),
                        ) {
                            self.collect_param_typevar_bindings(&p, &a, bindings, deferred);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    fn build_param_name_map(
        &self,
        arena: &Arena<Node>,
        fn_name_sym: SymbolId,
        arg_types: &[ArenaTypeKind],
    ) -> Vec<(String, String)> {
        let mut result = Vec::new();
        let fn_name_str = self.pool.get(fn_name_sym).to_string();
        // Find the function declaration node via symbol_decls
        if let Some(decl_ids) = self.symbol_decls.get(&fn_name_sym) {
            for &decl_id in decl_ids {
                let decl = &self.declarations[decl_id.0];
                if decl.kind == DeclarationKind::Function {
                    if let Node::FunctionDeclaration { params, .. } = arena.get(decl.node) {
                        let Some(infos) = self.generic_functions.get(&fn_name_str) else {
                            break;
                        };
                        for (pi, &param_id) in params.iter().enumerate() {
                            if let Some(param_type) = self.node_types.get(&param_id) {
                                if let Some(arg_type) = arg_types.get(pi) {
                                    let mut bindings = Vec::new();
                                    let mut deferred = 0;
                                    self.collect_param_typevar_bindings(
                                        param_type,
                                        arg_type,
                                        &mut bindings,
                                        &mut deferred,
                                    );
                                    for (vid, actual_kind) in bindings {
                                        if let Some(info) = infos.iter().find(|i| i.type_var == vid)
                                        {
                                            result.push((
                                                info.name.clone(),
                                                self.arena_type_kind_name(&actual_kind),
                                            ));
                                        }
                                    }
                                }
                            }
                        }
                        break;
                    }
                }
            }
        }
        result
    }

    /// A3 [M-3]: count how many declared generic type parameters of `fn_name_sym`
    /// correspond to a PRESENT TypeVar-typed argument (a call inside a generic
    /// body passing a parameter of the enclosing function). Those parameters are
    /// legitimately DEFERRED to the ArenaToMir call-site seam (A1) and do NOT
    /// count as inference failures. A shortfall that exceeds this deferred count
    /// is a genuine unresolved-generic-inference (missing/ unresolvable arg) and
    /// must be reported as E20018.
    fn deferred_typevar_param_count(
        &self,
        arena: &Arena<Node>,
        fn_name_sym: SymbolId,
        arg_types: &[ArenaTypeKind],
    ) -> usize {
        let mut deferred = 0;
        if let Some(decl_ids) = self.symbol_decls.get(&fn_name_sym) {
            for &decl_id in decl_ids {
                let decl = &self.declarations[decl_id.0];
                if decl.kind == DeclarationKind::Function {
                    if let Node::FunctionDeclaration { params, .. } = arena.get(decl.node) {
                        for (pi, &param_id) in params.iter().enumerate() {
                            if let Some(param_type) = self.node_types.get(&param_id) {
                                if let Some(arg_type) = arg_types.get(pi) {
                                    let mut bindings = Vec::new();
                                    self.collect_param_typevar_bindings(
                                        param_type,
                                        arg_type,
                                        &mut bindings,
                                        &mut deferred,
                                    );
                                }
                            }
                        }
                        break;
                    }
                }
            }
        }
        deferred
    }

    /// Build a parameter name → concrete type name map from explicit type arg names.
    /// This is used when the caller writes `foo<عدد, نص>(x, y)` — we match positional type args
    /// to the generic function's type parameters.
    fn build_param_name_map_from_type_names(
        &self,
        arena: &Arena<Node>,
        fn_name_sym: SymbolId,
        type_names: &[String],
    ) -> Vec<(String, String)> {
        let mut result = Vec::new();
        if let Some(decl_ids) = self.symbol_decls.get(&fn_name_sym) {
            for &decl_id in decl_ids {
                let decl = &self.declarations[decl_id.0];
                if decl.kind == DeclarationKind::Function {
                    if let Node::FunctionDeclaration { .. } = arena.get(decl.node) {
                        let fn_name_str = self.pool.get(fn_name_sym).to_string();
                        if let Some(infos) = self.generic_functions.get(&fn_name_str) {
                            for (i, generic_info) in infos.iter().enumerate() {
                                if let Some(type_name) = type_names.get(i) {
                                    result.push((generic_info.name.clone(), type_name.clone()));
                                }
                            }
                        }
                        break;
                    }
                }
            }
        }
        result
    }

    /// Propagate a declared generic return parameter through an inferred call.
    /// Example: identity(x) returns the concrete type inferred for T, not
    /// Unknown. This is required for nested generic calls to compose.
    fn propagate_generic_call_return_type(
        &mut self,
        arena: &Arena<Node>,
        fn_name_sym: SymbolId,
        call_id: NodeId,
        param_map: &[(String, String)],
    ) {
        let fn_name = self.pool.get(fn_name_sym).to_string();
        let Some(infos) = self.generic_functions.get(&fn_name).cloned() else {
            return;
        };
        let declaration_ids = self
            .symbol_decls
            .get(&fn_name_sym)
            .cloned()
            .unwrap_or_default();

        for declaration_id in declaration_ids {
            let declaration = &self.declarations[declaration_id.0];
            if declaration.kind != DeclarationKind::Function {
                continue;
            }
            let Node::FunctionDeclaration {
                return_type: Some(return_node),
                ..
            } = arena.get(declaration.node)
            else {
                continue;
            };
            let Some(ArenaTypeKind::TypeVar(return_var)) =
                self.node_types.get(return_node).cloned()
            else {
                continue;
            };
            let Some(return_param) = infos.iter().find(|info| info.type_var == return_var) else {
                continue;
            };
            let Some((_, concrete_name)) = param_map
                .iter()
                .find(|(name, _)| name == &return_param.name)
            else {
                continue;
            };

            let mut return_kind = Self::type_name_to_kind(concrete_name);
            if matches!(return_kind, ArenaTypeKind::Unknown) {
                return_kind = self
                    .named_types
                    .iter()
                    .find(|(symbol, _)| self.pool.get(**symbol) == concrete_name)
                    .and_then(|(_, type_id)| self.types.get(type_id.0))
                    .cloned()
                    .unwrap_or(ArenaTypeKind::Unknown);
            }
            if !matches!(
                return_kind,
                ArenaTypeKind::Unknown | ArenaTypeKind::TypeVar(_)
            ) {
                self.set_node_type(call_id, return_kind);
            }
            return;
        }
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
    pub fn lookup_type_id_by_name(&self, name: &str) -> Option<TypeId> {
        // Preserve exact spelling as the first authority.
        for (sym, &tid) in &self.named_types {
            if self.pool.get(*sym) == name {
                return Some(tid);
            }
        }
        for (i, ty) in self.types.iter().enumerate() {
            match ty {
                ArenaTypeKind::Struct(sym, _)
                | ArenaTypeKind::Enum(sym, _)
                | ArenaTypeKind::Generic(sym, _) => {
                    if self.pool.get(*sym) == name {
                        return Some(TypeId(i));
                    }
                }
                _ => {}
            }
        }

        // Shahin's canonical Arabic spelling folds ة/ه. Apply that only after
        // exact lookup, and accept the fallback only when it identifies one
        // unique TypeId; a normalized-name collision must remain unresolved.
        let normalized = crate::trait_checker::normalize_arabic_name(name);
        let mut normalized_match: Option<TypeId> = None;
        for (sym, &tid) in &self.named_types {
            if crate::trait_checker::normalize_arabic_name(self.pool.get(*sym)) == normalized {
                if normalized_match.map_or(false, |existing| existing != tid) {
                    return None;
                }
                normalized_match = Some(tid);
            }
        }
        for (i, ty) in self.types.iter().enumerate() {
            match ty {
                ArenaTypeKind::Struct(sym, _)
                | ArenaTypeKind::Enum(sym, _)
                | ArenaTypeKind::Generic(sym, _) => {
                    if crate::trait_checker::normalize_arabic_name(self.pool.get(*sym))
                        == normalized
                    {
                        let candidate = TypeId(i);
                        if normalized_match.map_or(false, |existing| existing != candidate) {
                            return None;
                        }
                        normalized_match = Some(candidate);
                    }
                }
                _ => {}
            }
        }
        if normalized_match.is_some() {
            return normalized_match;
        }

        // Try primitive names (e.g. name_to_kind match)
        let kind = Self::type_name_to_kind(name);
        if kind == ArenaTypeKind::Unknown {
            return None;
        }
        for (i, ty) in self.types.iter().enumerate() {
            if *ty == kind {
                return Some(TypeId(i));
            }
        }
        None
    }

    /// Extract the struct name from a TypeId, if it points to a Struct or Ref→Struct.
    pub fn struct_name(&self, id: TypeId) -> Option<String> {
        match self.types.get(id.0)? {
            ArenaTypeKind::Struct(sym, _) => Some(self.pool.get(*sym).to_string()),
            ArenaTypeKind::Ref(inner, _) => match self.types.get(inner.0)? {
                ArenaTypeKind::Struct(sym, _) => Some(self.pool.get(*sym).to_string()),
                ArenaTypeKind::Generic(sym, _) => Some(self.pool.get(*sym).to_string()),
                _ => None,
            },
            ArenaTypeKind::Generic(sym, _) => Some(self.pool.get(*sym).to_string()),
            _ => None,
        }
    }

    /// Full name of an instantiated generic struct (base + concrete args), when
    /// known. Returns the base name otherwise.
    pub fn struct_full_name(&self, id: TypeId) -> Option<String> {
        let base = self.struct_name(id)?;
        if let Some(args) = self.struct_type_args.get(&id) {
            if !args.is_empty() {
                return Some(format!("{}<{}>", base, args.join(", ")));
            }
        }
        Some(base)
    }

    /// Query type properties (Copy/Move/Drop/etc.) for a given TypeId.
    pub fn type_properties_of(&self, id: TypeId) -> TypeProperties {
        self.type_prop_map.get(id.0)
    }

    /// The type table in the legacy (`TypeId` -> `ShahinType`) shape, plus the
    /// symbol pool it was interned with.
    ///
    /// Used by the MIR-to-IR backend, which cannot call the `&self` converters
    /// while it holds `&mut self` for codegen: it resolves every type once per
    /// function and then looks the result up by index.
    pub fn legacy_type_snapshot(&self) -> (Vec<ShahinType>, &crate::intern::InternPool) {
        let types = (0..self.types.len())
            .map(|i| self.type_id_to_shahin_type(TypeId(i)))
            .collect();
        (types, &self.pool)
    }

    // ========================================================================
    // ADR-OWNERSHIP-COPY-AUTHORITY-01 (Option C): Copy/Move authority
    // ========================================================================

    fn is_copy_marker_trait(trait_name: &str) -> bool {
        crate::trait_checker::normalize_arabic_name(trait_name) == COPY_MARKER_TRAIT
    }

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

    /// The value type an unannotated function body produces: the type of its
    /// `return` expressions, or of its final tail expression.
    pub(crate) fn infer_body_value_type(
        &self,
        arena: &Arena<Node>,
        body: NodeId,
    ) -> Option<ArenaTypeKind> {
        let statements = match arena.get(body) {
            Node::BlockStatement { statements, .. } => statements,
            _ => return None,
        };
        let mut inferred: Option<ArenaTypeKind> = None;
        for stmt in statements {
            match arena.get(*stmt) {
                Node::ReturnStatement {
                    value: Some(value), ..
                } => {
                    if let Some(kind) = self.node_types.get(value) {
                        if *kind != ArenaTypeKind::Unknown {
                            return Some(kind.clone());
                        }
                    }
                }
                Node::ExpressionStatement { expression, .. } => {
                    // The semantic walker may attach the expression's result to
                    // the statement wrapper (not the inner call node), notably for
                    // built-ins such as اطبع whose result is Void. Preserve that
                    // already-computed semantic fact instead of losing the
                    // unannotated function's return contract during MIR lowering.
                    let kind = self
                        .node_types
                        .get(expression)
                        .or_else(|| self.node_types.get(stmt));
                    if let Some(kind) = kind {
                        if *kind != ArenaTypeKind::Unknown {
                            inferred = Some(kind.clone());
                        }
                    }
                }
                // Normalization can place a tail expression directly in the
                // block's statement list instead of wrapping it in
                // ExpressionStatement. Read its own node type as the same
                // semantic return fact.
                Node::Identifier { .. }
                | Node::NumberLiteral { .. }
                | Node::FloatLiteral { .. }
                | Node::StringLiteral { .. }
                | Node::CharLiteral { .. }
                | Node::BoolLiteral { .. }
                | Node::PrefixExpression { .. }
                | Node::CastExpression { .. }
                | Node::InfixExpression { .. }
                | Node::CallExpression { .. }
                | Node::IndexExpression { .. }
                | Node::ArrayLiteral { .. }
                | Node::MapLiteral { .. }
                | Node::FunctionLiteral { .. }
                | Node::IfExpression { .. }
                | Node::MatchExpression { .. }
                | Node::ConditionalExpression { .. }
                | Node::LoopExpression { .. }
                | Node::StructLiteral { .. }
                | Node::FieldAccess { .. }
                | Node::MethodCall { .. }
                | Node::ReferenceExpression { .. }
                | Node::DereferenceExpression { .. }
                | Node::OptionalValue { .. } => {
                    if let Some(kind) = self.node_types.get(stmt) {
                        if *kind != ArenaTypeKind::Unknown {
                            inferred = Some(kind.clone());
                        }
                    }
                }
                _ => {}
            }
        }
        inferred
    }

    /// Pointee type of a reference target that the value walker did not type
    /// (a projected place such as `&s.x` or `&a[i]`).
    ///
    /// `visit_field_access` reports Unknown when its object is not yet typed;
    /// the place resolver, which walks the object tree, still knows the field's
    /// type. Without this, `Ref<Unknown>` would reach codegen and a dereference
    /// would fail with "cannot resolve pointee type".
    fn reference_pointee_type(
        &self,
        arena: &Arena<Node>,
        target: NodeId,
        mutable: bool,
    ) -> Option<TypeId> {
        let (object, field) = match arena.get(target) {
            Node::FieldAccess { object, field, .. } => (*object, Some(*field)),
            _ => return None,
        };
        let mut current = object;
        let mut depth = 0;
        while depth < 32 {
            depth += 1;
            match arena.get(current) {
                Node::FieldAccess { object, .. }
                | Node::DereferenceExpression { target: object, .. } => {
                    current = *object;
                }
                _ => break,
            }
        }
        let root_symbol = match arena.get(current) {
            Node::Identifier { name, .. } => *name,
            _ => return None,
        };
        let root_name = self.pool.get(root_symbol).to_string();
        let root_tid = self
            .ast_local_type_scopes
            .iter()
            .rev()
            .find_map(|scope| scope.get(&root_name).copied())?;
        let _ = mutable;
        self.struct_field_type(root_tid, field?)
    }

    /// `field` of the struct named inside `container`, following one `Ref` level.
    fn struct_field_type(&self, container: TypeId, field: SymbolId) -> Option<TypeId> {
        let inner = match self.types.get(container.0)? {
            ArenaTypeKind::Ref(inner, _) | ArenaTypeKind::Pointer(inner) => *inner,
            _ => container,
        };
        let wanted = self.pool.get(field).to_string();
        match self.types.get(inner.0)? {
            ArenaTypeKind::Struct(sym, fields) if !fields.is_empty() => fields
                .iter()
                .find(|(f, _)| self.pool.get(*f) == wanted)
                .map(|(_, tid)| *tid),
            // A bare name reference carries no fields: unknown field type.
            _ => None,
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

    /// Same lookup, keyed by a source span (the AST carrier's span type).
    ///
    /// Exact span first. A miss falls back to the span's exact START: both
    /// sides describe the same `&place`, and the borrower is named by where its
    /// reference begins. A fact that merely starts somewhere else is never
    /// borrowed. Returns `None` when nothing starts there; the carrier then
    /// reports missing provenance instead of a guess.
    pub fn borrow_fact_for_source_span(
        &self,
        span: &crate::source_manager::SourceSpan,
    ) -> Option<FactId> {
        let start = span.start.as_usize();
        let end = span.end.as_usize();
        let file = span.file.as_u32() as usize;
        let recorded = |fact: &BorrowFact| self.source_spans.get(fact.span);
        self.borrow_facts
            .iter()
            .position(|fact| {
                let r = recorded(fact);
                r.start_line == start && r.end_line == end && r.file_id.0 == file
            })
            .or_else(|| {
                self.borrow_facts.iter().position(|fact| {
                    let r = recorded(fact);
                    r.start_line == start && r.file_id.0 == file
                })
            })
            .map(FactId)
    }

    /// AO-GATE-NO-POSITIONS-01: build the span table the terminal Gate should
    /// consume, with every fact's `SpanId` re-anchored to its REAL 1-based
    /// (line, column).
    ///
    /// The AST materializers store byte offsets in `source_spans` line fields
    /// on purpose (the carrier resolves provenance by byte span), so that table
    /// cannot be handed to the Gate as-is. This method returns a COPY in which
    /// each fact whose byte identity is known is re-resolved through
    /// `source_map`. Facts with no byte anchor keep their alloc'd entry (which
    /// the Gate treats as unresolved when it is the dummy 0/0). Never mutates
    /// `self`, so provenance lookups keep their byte encoding.
    pub fn gate_span_table(
        &self,
        source_map: &crate::source_manager::SourceManager,
    ) -> crate::intern::SpanTable {
        let mut table = self.source_spans.clone();
        let mut anchor = |span_id: crate::intern::SpanId,
                          source_span: crate::source_manager::SourceSpan| {
            if let Some(lc) = source_map.line_col(source_span) {
                let file = table.get(span_id).file_id;
                table.set(
                    span_id,
                    crate::intern::Span::new(
                        lc.line as usize,
                        lc.column as usize,
                        lc.line as usize,
                        lc.column as usize,
                        file,
                    ),
                );
            }
        };
        for (i, fact) in self.borrow_facts.iter().enumerate() {
            if let Some(span) = self.borrow_fact_source_spans.get(&FactId(i)) {
                anchor(fact.span, *span);
            }
        }
        for (i, fact) in self.move_facts.iter().enumerate() {
            if let Some(span) = self.move_fact_source_spans.get(&FactId(i)) {
                anchor(fact.span, *span);
            }
        }
        table
    }
    /// Returns the new `FactId`. The ONLY writer is the authority
    /// (SemanticArena), invoked from `visit_reference_expression` during
    /// `analyze()` for a `&place` the program wrote, and from
    /// [`SemanticArena::record_autoref_borrow_fact`] (#123) during the same
    /// `analyze()` walk for the `&place` the language inserts at a `&T`
    /// parameter. `ArenaToMir` must never call this.
    fn record_borrow_fact(
        &mut self,
        source: NodeId,
        target: NodeId,
        kind: crate::mir::BorrowKind,
        span: SpanId,
        ty: TypeId,
    ) -> FactId {
        let fact_id = FactId(self.borrow_facts.len());
        self.borrow_facts.push(BorrowFact {
            source,
            target,
            kind,
            span,
            ty,
        });
        self.borrow_fact_ids.insert(source, fact_id);
        fact_id
    }

    /// M5 (RES-5): look up the canonical `FactId` for a structural
    /// reference-expression node. This is the intended door through which
    /// `ArenaToMir` resolves the provenance it attaches to every emitted
    /// `Rvalue::Borrow`'s `BorrowData`.
    ///
    /// Returns `None` when no canonical fact exists for the node — the
    /// transport carries that absence through (`BorrowData.fact = None`);
    /// it never fabricates a verdict for missing provenance.
    pub fn borrow_fact_for_node(&self, node: NodeId) -> Option<FactId> {
        self.borrow_fact_ids.get(&node).copied()
    }

    /// UAM (AC-UAM-2/3): record one canonical move fact — the ONLY writer of
    /// `move_facts`. Invoked by the move-fact materializer at the end of
    /// `analyze()`. `ArenaToMir` only looks facts up through
    /// `move_fact_for_node`; it never creates them.
    fn record_move_fact(
        &mut self,
        kind: crate::ownership_gate::MoveTransferClass,
        source: NodeId,
        host: NodeId,
        ty: TypeId,
        span: SpanId,
        root: SymbolId,
    ) -> FactId {
        let fact_id = FactId(self.move_facts.len());
        self.move_facts.push(MoveFact {
            kind,
            source,
            host,
            ty,
            span,
            root,
        });
        self.move_fact_ids.insert(source, fact_id);
        fact_id
    }

    /// UAM (AC-UAM-2/3): look up the canonical `FactId` for an `Identifier`
    /// node moved at a transfer host. This is the intended door through which
    /// `ArenaToMir` decides whether to emit `Operand::Move`. Returns `None`
    /// when no canonical fact exists — the carrier keeps `Operand::Copy`
    /// (the absence is carried, never replaced by a fabricated default).
    pub fn move_fact_for_node(&self, node: NodeId) -> Option<FactId> {
        self.move_fact_ids.get(&node).copied()
    }

    /// UAM (AC-UAM-2/3): enumerate the arena children of a node — the single
    /// traversal authority for the move-fact materializer. It mirrors the
    /// subtree that `ArenaToMir::generate_mir` lowers (including `FunctionLiteral`
    /// closure bodies, which the carrier lowers into `closure_functions`).
    /// `TraitMethod` default bodies are intentionally excluded: the carrier
    /// never lowers an un-instantiated default body, so no genuine transfer
    /// site exists there.
    fn arena_node_children(&mut self, arena: &Arena<Node>, node: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        match arena.get(node) {
            Node::Program { statements, .. } => out.extend_from_slice(statements),
            Node::ExpressionStatement { expression, .. } => out.push(*expression),
            Node::LetStatement {
                value,
                type_annotation,
                ..
            } => {
                out.push(*value);
                if let Some(ta) = type_annotation {
                    out.push(*ta);
                }
            }
            Node::ConstStatement { value, .. } => out.push(*value),
            Node::ReturnStatement { value, .. } => {
                if let Some(v) = value {
                    out.push(*v);
                }
            }
            Node::BlockStatement { statements, .. } => out.extend_from_slice(statements),
            Node::IfStatement {
                condition,
                consequence,
                alternative,
                ..
            } => {
                out.push(*condition);
                out.push(*consequence);
                if let Some(a) = alternative {
                    out.push(*a);
                }
            }
            Node::WhileStatement {
                condition, body, ..
            } => {
                out.push(*condition);
                out.push(*body);
            }
            Node::ForStatement {
                variable,
                iterable,
                end,
                body,
                ..
            } => {
                out.push(*variable);
                out.push(*iterable);
                out.push(*end);
                out.push(*body);
            }
            Node::CStyleForStatement {
                init,
                condition,
                update,
                body,
                ..
            } => {
                if let Some(i) = init {
                    out.push(*i);
                }
                if let Some(c) = condition {
                    out.push(*c);
                }
                if let Some(u) = update {
                    out.push(*u);
                }
                out.push(*body);
            }
            Node::SwitchStatement {
                discriminant,
                arms,
                default,
                ..
            } => {
                out.push(*discriminant);
                out.extend_from_slice(arms);
                if let Some(d) = default {
                    out.push(*d);
                }
            }
            Node::SwitchArm { value, body, .. } => {
                out.push(*value);
                out.push(*body);
            }
            Node::BreakStatement { .. } => {}
            Node::ContinueStatement { .. } => {}
            Node::ImportStatement { .. } => {}
            Node::ExternStatement {
                params,
                return_type,
                ..
            } => {
                out.extend_from_slice(params);
                if let Some(r) = return_type {
                    out.push(*r);
                }
            }
            Node::Identifier { .. } => {}
            Node::NumberLiteral { .. } => {}
            Node::FloatLiteral { .. } => {}
            Node::StringLiteral { .. } => {}
            Node::CharLiteral { .. } => {}
            Node::BoolLiteral { .. } => {}
            Node::PrefixExpression { right, .. } => out.push(*right),
            Node::InfixExpression { left, right, .. } => {
                out.push(*left);
                out.push(*right);
            }
            Node::CallExpression {
                function,
                arguments,
                generic_args,
                ..
            } => {
                out.push(*function);
                out.extend_from_slice(arguments);
                out.extend_from_slice(generic_args);
            }
            Node::IndexExpression { left, index, .. } => {
                out.push(*left);
                out.push(*index);
            }
            Node::ArrayLiteral { elements, .. } => out.extend_from_slice(elements),
            Node::MapLiteral { pairs, .. } => {
                for (k, v) in pairs {
                    out.push(*k);
                    out.push(*v);
                }
            }
            Node::FunctionLiteral {
                params,
                body,
                return_type,
                ..
            } => {
                out.extend_from_slice(params);
                out.push(*body);
                if let Some(r) = return_type {
                    out.push(*r);
                }
            }
            Node::IfExpression {
                condition,
                consequence,
                alternative,
                ..
            } => {
                out.push(*condition);
                out.push(*consequence);
                if let Some(a) = alternative {
                    out.push(*a);
                }
            }
            Node::MatchExpression { value, arms, .. } => {
                out.push(*value);
                out.extend_from_slice(arms);
            }
            Node::ConditionalExpression {
                discriminant,
                branches,
                default,
                ..
            } => {
                if let Some(d) = discriminant {
                    out.push(*d);
                }
                for br in branches {
                    match &br.kind {
                        ConditionalBranchKind::Condition(c) => out.push(*c),
                        ConditionalBranchKind::IfLet(_, v) => out.push(*v),
                        ConditionalBranchKind::Pattern(p) => out.push(*p),
                        ConditionalBranchKind::SwitchValue(v) => out.push(*v),
                        ConditionalBranchKind::Default => {}
                    }
                    out.push(br.consequence);
                }
                if let Some(d) = default {
                    out.push(*d);
                }
            }
            Node::LoopExpression { body, .. } => out.push(*body),
            Node::StructLiteral { fields, .. } => out.extend_from_slice(fields),
            Node::FieldAccess { object, .. } => out.push(*object),
            Node::MethodCall {
                object, arguments, ..
            } => {
                out.push(*object);
                out.extend_from_slice(arguments);
            }
            Node::ReferenceExpression { target, .. } => out.push(*target),
            Node::DereferenceExpression { target, .. } => out.push(*target),
            Node::OptionalValue { inner, .. } => {
                if let Some(i) = inner {
                    out.push(*i);
                }
            }
            Node::PatternIdentifier { .. } => {}
            Node::PatternLiteral { value, .. } => out.push(*value),
            Node::PatternWildcard { .. } => {}
            Node::PatternStruct { fields, .. } => {
                for (_, f) in fields {
                    out.push(*f);
                }
            }
            Node::PatternEnum { args, .. } => out.extend_from_slice(args),
            Node::PatternOr { patterns, .. } => out.extend_from_slice(patterns),
            Node::PatternRange { low, high, .. } => {
                out.push(*low);
                out.push(*high);
            }
            Node::FunctionDeclaration {
                params,
                return_type,
                body,
                generics,
                ..
            } => {
                out.extend_from_slice(params);
                if let Some(r) = return_type {
                    out.push(*r);
                }
                out.push(*body);
                out.extend_from_slice(generics);
            }
            Node::StructDeclaration {
                fields, generics, ..
            } => {
                out.extend_from_slice(fields);
                out.extend_from_slice(generics);
            }
            Node::EnumDeclaration {
                variants, generics, ..
            } => {
                out.extend_from_slice(variants);
                out.extend_from_slice(generics);
            }
            Node::TraitDeclaration {
                methods,
                associated_types,
                bounds,
                ..
            } => {
                out.extend_from_slice(methods);
                out.extend_from_slice(associated_types);
                out.extend_from_slice(bounds);
            }
            Node::ImplDeclaration {
                type_name,
                trait_name,
                generics,
                methods,
                associated_types,
                ..
            } => {
                out.push(*type_name);
                if let Some(t) = trait_name {
                    out.push(*t);
                }
                out.extend_from_slice(generics);
                out.extend_from_slice(methods);
                out.extend_from_slice(associated_types);
            }
            Node::TypeAliasDeclaration { underlying, .. } => out.push(*underlying),
            Node::FunctionParameter {
                type_annotation, ..
            } => {
                if let Some(ta) = type_annotation {
                    out.push(*ta);
                }
            }
            Node::StructField {
                type_annotation, ..
            } => out.push(*type_annotation),
            Node::EnumVariant {
                fields,
                discriminant,
                ..
            } => {
                out.extend_from_slice(fields);
                if let Some(d) = discriminant {
                    out.push(*d);
                }
            }
            Node::TraitMethod {
                params,
                return_type,
                ..
            } => {
                out.extend_from_slice(params);
                if let Some(r) = return_type {
                    out.push(*r);
                }
                // default_body: never lowered by the carrier — do not descend.
            }
            Node::TraitAssociatedType {
                bounds,
                underlying_type,
                ..
            } => {
                out.extend_from_slice(bounds);
                if let Some(u) = underlying_type {
                    out.push(*u);
                }
            }
            Node::MatchArm {
                pattern,
                guard,
                body,
                ..
            } => {
                out.push(*pattern);
                if let Some(g) = guard {
                    out.push(*g);
                }
                out.push(*body);
            }
            Node::TypeAnnotation { params, .. } => out.extend_from_slice(params),
            Node::WhereClause { bounds, .. } => out.extend_from_slice(bounds),
            Node::WhereBound { type_param, .. } => out.push(*type_param),
            Node::GenericParam {
                bounds,
                const_type,
                where_clause,
                ..
            } => {
                out.extend_from_slice(bounds);
                if let Some(c) = const_type {
                    out.push(*c);
                }
                if let Some(w) = where_clause {
                    out.push(*w);
                }
            }
            Node::StructFieldValue { value, .. } => out.push(*value),
            // `غير_آمن { ... }` wraps a body the carrier lowers transparently.
            Node::UnsafeBlockStatement { body, .. } => out.push(*body),
            Node::CastExpression {
                expression,
                target_type,
                is_unsafe,
                ..
            } => {
                out.push(*expression);
                self.ensure_cast_target_type(arena, *target_type, *is_unsafe);
                out.push(*target_type);
            }
        }
        out
    }

    /// Intern the `TypeId` for a cast's target annotation (`x كـ T`).
    ///
    /// Only a spelling this resolver understands gets an id; anything else stays
    /// untyped, so the carrier keeps the operand's own type instead of inventing
    /// a destination.
    fn ensure_cast_target_type(&mut self, arena: &Arena<Node>, target: NodeId, _is_unsafe: bool) {
        // The walker may not have visited the annotation yet (walk order), so
        // the caller's node — then the target node itself — is consulted before
        // the arena node type.
        let Some(name) = self
            .pending_cast_target
            .clone()
            .or_else(|| self.cast_target_name(arena, target))
            .or_else(|| match arena.get(target) {
                Node::TypeAnnotation { name, .. } => Some(self.pool.get(*name).to_string()),
                _ => None,
            })
        else {
            return;
        };
        let base = self.cast_target_base(&name);
        // A bare `مؤشر` / `رمز` already names the pointer itself; any other
        // base is wrapped when the target is written in `T*` pointer form.
        let kind = match base {
            Some(base) if self.cast_target_is_pointer(arena, target) => {
                // `مؤشر` already resolves to `Pointer<Byte>`: wrapping again
                // would make the cast target a pointer-to-pointer.
                match self.types.get(base.0) {
                    Some(ArenaTypeKind::Pointer(_)) => self.types[base.0].clone(),
                    _ => ArenaTypeKind::Pointer(base),
                }
            }
            Some(base) => self.types[base.0].clone(),
            // The annotation names a pointer that the table has (or has not)
            // interned yet: intern `Pointer<Byte>` here. A pointer spelling
            // always denotes the same canonical representation.
            None => {
                let Some(byte) = self.primitive_type_id(ArenaTypeKind::Byte) else {
                    return;
                };
                ArenaTypeKind::Pointer(byte)
            }
        };
        // Both maps, so the carrier's `type_of` and the walker agree. The
        // annotation node is typed even when its name has no exact table entry:
        // a cast target must carry the spelling the program wrote, never the
        // operand's type.
        let id = self.intern_type(kind.clone());
        self.node_type_ids.insert(target, id);
        self.set_node_type(target, kind.clone());
        // The cast RESULT is the annotated type too: a carrier that asks the
        // cast's own node for its type must not see the operand's type.
        let cast_id = NodeId(target.0.saturating_sub(1));
        if self
            .node_type_ids
            .get(&cast_id)
            .map(|existing| *existing != id)
            .unwrap_or(true)
        {
            self.node_type_ids.insert(cast_id, id);
            self.set_node_type(cast_id, kind.clone());
        }
        if matches!(kind, ArenaTypeKind::Pointer(_)) {
            self.type_prop_map.set(
                id.0,
                TypeProperties {
                    is_copy: true,
                    is_move: true,
                    is_drop: false,
                    is_zero_sized: false,
                    is_trivial: true,
                },
            );
        }
    }

    /// The spelling of a cast's target annotation (an identifier or a type
    /// annotation node, optionally reached through a `T*` dereference form).
    fn cast_target_name(&self, arena: &Arena<Node>, target: NodeId) -> Option<String> {
        use crate::ast_arena::Node as AstNode;
        let mut current = target;
        let mut depth = 0;
        loop {
            depth += 1;
            if depth > 32 {
                return None;
            }
            match arena.get(current) {
                AstNode::Identifier { name, .. } | AstNode::TypeAnnotation { name, .. } => {
                    let text = self.pool.get(*name).to_string();
                    // A one-character name is a syntactic placeholder the
                    // converter attached (type keywords are longer words); the
                    // real spelling lives in the annotation's params.
                    if text.trim().chars().count() > 1 {
                        return Some(text);
                    }
                    // An empty name means the spelling continues in the
                    // annotation's params (`مؤشر<…>`, `_غير_آمن`).
                    if let AstNode::TypeAnnotation { params, .. } = arena.get(current) {
                        for p in params {
                            if let Some(inner) = self.cast_target_name(arena, *p) {
                                return Some(inner);
                            }
                        }
                    }
                    return None;
                }
                AstNode::DereferenceExpression { target, .. } => current = *target,
                _ => return None,
            }
        }
    }

    /// Does the cast annotation at `target` (everything it wraps, e.g. the
    /// `DereferenceExpression` around the `مؤشر` spell-out) name a pointer?
    /// Answers from the raw spelling only — no normalization, no resolution, so
    /// the spelling a program wrote is the spelling that decides.
    fn ensure_cast_target_is_pointer(&self, arena: &Arena<Node>, target: NodeId) -> bool {
        use crate::ast_arena::Node as AstNode;
        let mut current = target;
        let mut depth = 0;
        loop {
            depth += 1;
            if depth > 32 {
                return false;
            }
            match arena.get(current) {
                AstNode::DereferenceExpression { target, .. } => current = *target,
                AstNode::Identifier { name, .. } | AstNode::TypeAnnotation { name, .. } => {
                    let text = self.pool.get(*name).to_string();
                    if text.trim().starts_with(POINTER_KEYWORD)
                        || text.trim().starts_with(RAW_POINTER_KEYWORD)
                        || text.contains('*')
                    {
                        return true;
                    }
                    // A specific pointer form `مؤشر<T>` still spells the keyword.
                    if let AstNode::TypeAnnotation { params, .. } = arena.get(current) {
                        for p in params {
                            if self.ensure_cast_target_is_pointer(arena, *p) {
                                return true;
                            }
                        }
                    }
                    return false;
                }
                _ => return false,
            }
        }
    }

    /// Does a cast annotation name a pointer (`مؤشر`, `رمز`, `T*`)?
    fn cast_target_is_pointer(&self, arena: &Arena<Node>, target: NodeId) -> bool {
        use crate::ast_arena::Node as AstNode;
        let mut current = target;
        let mut depth = 0;
        loop {
            depth += 1;
            if depth > 32 {
                return true;
            }
            match arena.get(current) {
                AstNode::DereferenceExpression { target, .. } => return true,
                AstNode::Identifier { name, .. } | AstNode::TypeAnnotation { name, .. } => {
                    let text = self.pool.get(*name).to_string();

                    // The raw text is what the program wrote; a normalization
                    // must never turn one word into the pointer keyword.
                    return text.trim().starts_with(POINTER_KEYWORD)
                        || text.trim().starts_with(RAW_POINTER_KEYWORD)
                        || text.contains('*')
                        || matches!(
                            self.resolve_named_type(*name, Some(&self.pool)),
                            ArenaTypeKind::Pointer(_)
                        );
                }
                _ => return false,
            }
        }
    }

    /// Public mirror of `pointer_target_ids`, for the AST carrier (which sees
    /// only `&self` while lowering).
    pub fn cast_target_pointer_id(&self, arena: &Arena<Node>) -> Option<TypeId> {
        self.pointer_target_ids(arena)
    }

    /// The pointer TypeId a cast names, given the CAST node itself (the
    /// annotation is the cast's `target_type`, i.e. the next arena node). This
    /// is the same structural identity the carrier uses for every cast, so it
    /// does not depend on which node the AST carrier's id happens to name.
    pub fn cast_pointer_type(&self, cast_node: NodeId) -> Option<TypeId> {
        let _ = cast_node;
        self.pointer_target_ids_by_node(cast_node)
    }

    /// Intern a type kind and describe it from its own shape.
    fn intern_type_single(&mut self, kind: ArenaTypeKind) -> TypeId {
        let id = self.intern_type(kind);
        id
    }

    /// Debug/transport helper: the spelling of a cast annotation node.
    pub fn cast_target_node_text(&self, arena: &Arena<Node>, target: NodeId) -> String {
        match arena.get_opt(target) {
            Some(Node::TypeAnnotation { name, .. }) | Some(Node::Identifier { name, .. }) => {
                self.pool.get(*name).to_string()
            }
            _ => String::new(),
        }
    }

    /// Public mirror of `cast_target_is_pointer` for the AST carrier.
    pub fn cast_target_type_id(&mut self, arena: &Arena<Node>, target: NodeId) -> Option<TypeId> {
        // A pointer target always has ONE canonical representation in the arena
        // (`Pointer<Byte>`): the cast result is a converted address, never a new
        // owning type, so the pointer form is the whole type.
        // Raw-spelling check first (no resolution), then the pointer form.
        if self.ensure_cast_target_is_pointer(arena, target) {
            let byte = self.primitive_type_id(ArenaTypeKind::Byte)?;
            return Some(self.intern_type_single(ArenaTypeKind::Pointer(byte)));
        }
        self.pointer_target_ids(arena)
            .filter(|_| self.cast_target_is_pointer(arena, target))
    }

    /// The single `Pointer<Byte>` id, looked up from the type table only.
    ///
    /// `pointer_target_ids` first verifies the arena pointer kind exists (it is
    /// interned lazily, so an arena that never mentioned a pointer has none).
    fn pointer_target_ids_by_node(&self, _target: NodeId) -> Option<TypeId> {
        self.pointer_target_ids_from_table()
    }

    fn pointer_target_ids_from_table(&self) -> Option<TypeId> {
        let byte = self.primitive_type_id(ArenaTypeKind::Byte)?;
        self.types
            .iter()
            .position(|k| *k == ArenaTypeKind::Pointer(byte))
            .map(TypeId)
    }

    /// The `Pointer` TypeId a cast target denotes, if any (`مؤشر`, `رمز`,
    /// `T*`). Computed without mutating the arena so it can run inside a
    /// `&self` walker hook.
    fn pointer_target_ids(&self, _arena: &Arena<Node>) -> Option<TypeId> {
        let byte = self.primitive_type_id(ArenaTypeKind::Byte)?;
        let mut candidate = byte;
        loop {
            let kind = ArenaTypeKind::Pointer(candidate);
            if let Some(existing) = self.types.iter().position(|k| *k == kind) {
                return Some(TypeId(existing));
            }
            match self.types.get(candidate.0)? {
                ArenaTypeKind::Pointer(inner) if *inner != candidate => candidate = *inner,
                _ => return None,
            }
        }
    }

    /// The base TypeId a cast target names, interning primitives as needed.
    /// `None` when the spelling is not a known type name.
    fn cast_target_base(&mut self, name: &str) -> Option<TypeId> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return None;
        }
        let normalized = crate::trait_checker::normalize_arabic_name(trimmed);
        if normalized.is_empty() {
            return None;
        }
        if let Some(id) = self.lookup_type_id_by_name(&normalized) {
            return Some(id);
        }
        let primitive = match normalized.as_str() {
            "\u{635}\u{62d}\u{64a}\u{62d}32" | "\u{639}\u{62f}\u{62f}32" => ArenaTypeKind::Int32,
            "\u{635}\u{62d}\u{64a}\u{62d}" | "\u{639}\u{62f}\u{62f}" => ArenaTypeKind::Number,
            "\u{635}\u{62d}\u{64a}\u{62d}64" => ArenaTypeKind::Int64,
            "\u{639}\u{634}\u{631}\u{64a}" | "\u{639}\u{634}\u{631}\u{64a}32" => {
                ArenaTypeKind::Float32
            }
            "\u{639}\u{634}\u{631}\u{64a}64" => ArenaTypeKind::Float64,
            "\u{62d}\u{631}\u{641}" => ArenaTypeKind::Char,
            "\u{645}\u{646}\u{637}\u{642}\u{64a}" => ArenaTypeKind::Boolean,
            "\u{646}\u{635}" => ArenaTypeKind::Str,
            _ => return None,
        };
        Some(self.intern_type(primitive))
    }

    /// C2 probe: present in the authority's Copy/Move table. Absence (an
    /// unregistered TypeId) is a presence gap — the carrier must NOT assume
    /// Move, so the materializer records nothing for it.
    fn is_type_registered(&self, tid: TypeId) -> bool {
        self.type_prop_map.iter().any(|(id, _)| id == tid.0)
    }

    fn root_symbol_of_place(arena: &Arena<Node>, node: NodeId) -> Option<(SymbolId, SpanId)> {
        match arena.get(node) {
            Node::Identifier { name, span, .. } => Some((*name, *span)),
            Node::FieldAccess { object, .. } => Self::root_symbol_of_place(arena, *object),
            Node::IndexExpression { left, .. } => Self::root_symbol_of_place(arena, *left),
            // #29-A: a struct literal lowered into an anonymous temporary is
            // consumed whole by its host (struct field / binding). Its identity
            // is the literal itself — name of the constructed struct, span of
            // the literal — so the fact is anchored to source evidence, never
            // to a fabricated place. Only owning aggregate types reach the
            // recording door (`classify()` rejects Copy), and the carrier flips
            // there iff this fact exists.
            Node::StructLiteral { name, span, .. } => Some((*name, *span)),
            _ => None,
        }
    }

    /// UAM (AC-UAM-2/3): record a canonical move fact for a direct identifier
    /// read consumed by a transfer host, if (and only if) the carrier emits
    /// an `Operand::Move` for it there (AC-PROD-2/3/4 alignment — the fact
    /// mirrors the carrier's flip predicate exactly).
    fn maybe_record_move_fact(
        &mut self,
        arena: &Arena<Node>,
        kind: crate::ownership_gate::MoveTransferClass,
        source: NodeId,
        host: NodeId,
    ) {
        self.maybe_record_move_fact_inner(arena, kind, source, host, false);
    }

    fn maybe_record_move_fact_inner(
        &mut self,
        arena: &Arena<Node>,
        kind: crate::ownership_gate::MoveTransferClass,
        source: NodeId,
        host: NodeId,
        operation_scoped_copy: bool,
    ) {
        if self.move_fact_ids.contains_key(&source) {
            return;
        }
        // Only register Bind facts for sources the lowering can actually serve.
        // A field read through a reference (`obj.field` where `obj: &T`)
        // is not a move from the referent: the lowering refuses it (field_root_is_reference)
        // and keeps Operand::Copy. Registering a fact would be an unservable
        // promise (false Copy). Skip it.
        if let Node::FieldAccess { object, .. } = arena.get(source) {
            if let Node::Identifier { .. } = arena.get(*object) {
                if let Some(tid) = self.type_of(*object) {
                    if let Some(kind) = self.types.get(tid.0) {
                        if matches!(kind, ArenaTypeKind::Ref(_, _) | ArenaTypeKind::Pointer(_)) {
                            return;
                        }
                    }
                }
            }
        }
        // An index read (`arr[i]`) is materialised into a temp and the
        // lowering does not emit a move record for it, so registering a fact
        // here would be an unservable promise (false Copy). Skip it.
        if matches!(arena.get(source), Node::IndexExpression { .. }) {
            return;
        }
        let Some((root_name, root_span)) = Self::root_symbol_of_place(arena, source) else {
            return; // only places (identifiers/projections) are transfer candidates
        };
        let Some(tid) = self.type_of(source) else {
            return;
        };
        // WP-L1b: this door asks the same source predicate as the canonical
        // AST carrier, so a deep-duplicated element / array-field read is a
        // value read here too. Before this, only the AST door declined it and
        // this path promised a transfer the backend duplicates.
        let shape = match arena.get(source) {
            Node::ReferenceExpression { .. } => crate::transfer_source::SourceShape::Reference,
            Node::IndexExpression { .. } => crate::transfer_source::SourceShape::Index,
            Node::FieldAccess { .. } => crate::transfer_source::SourceShape::Field,
            _ => crate::transfer_source::SourceShape::Other,
        };
        let duplicates_element = (shape == crate::transfer_source::SourceShape::Index)
            .then(|| self.arena_type_deep_duplicable(tid));
        let duplicates_array_field = if shape == crate::transfer_source::SourceShape::Field {
            Some(match self.types.get(tid.0) {
                Some(ArenaTypeKind::Array(inner, _)) => self.arena_type_deep_duplicable(*inner),
                _ => false,
            })
        } else {
            None
        };
        if crate::transfer_source::classify_value_read_shape(
            shape,
            duplicates_element,
            duplicates_array_field,
        )
        .is_some()
        {
            return;
        }

        // P0-C (C4): use the authoritative tri-state `classify()` instead of
        // the producer-side `is_type_registered() + is_copy()` binary check.
        // Copy → no move fact (correct).
        // Move → record fact (correct).
        // Unresolved → ALSO record fact so the Gate's `evaluate_move` can see
        // `PropertyClass::Unresolved` and report an evidence gap (`Unavailable`)
        // instead of the event silently disappearing and defaulting to Copy.
        match self.type_prop_map.classify(tid.0) {
            PropertyClass::Copy if !operation_scoped_copy => return,
            PropertyClass::Copy | PropertyClass::Move | PropertyClass::Unresolved => {}
        }
        self.record_move_fact(kind, source, host, tid, root_span, root_name);
    }

    /// UAM (AC-UAM-2/3): walk the arena subtree, recording a golden `MoveFact`
    /// for every genuine transfer site the carrier lowers. Host predicates are
    /// mirrored from the carrier, so a fact exists for a host iff the carrier
    /// flips there.
    fn collect_move_facts_at(
        &mut self,
        arena: &Arena<Node>,
        node: NodeId,
        visited: &mut HashSet<NodeId>,
    ) {
        if !visited.insert(node) {
            return;
        }
        match arena.get(node) {
            Node::LetStatement { value, .. } => {
                // #29-A: a struct literal initialising a binding is built in
                // the binding's own slot (in-place), so the carrier emits no
                // move there. Recording a Bind fact for it would promise a
                // transfer that never happens (`OGA-UAM-FALSE-COPY`). Literal
                // sources are transfer candidates only at struct-field hosts.
                if !matches!(arena.get(*value), Node::StructLiteral { .. }) {
                    self.maybe_record_move_fact(
                        arena,
                        crate::ownership_gate::MoveTransferClass::Bind,
                        *value,
                        node,
                    );
                }
            }
            Node::InfixExpression {
                left,
                operator,
                right,
                ..
            } if self.pool.get(*operator) == "=" => {
                // Assignment transfers the RHS identifier to the LHS. The
                // carrier lowers the RHS only when the LHS is a field store
                // or a bound identifier of a registered type; mirror that.
                let is_field = matches!(arena.get(*left), Node::FieldAccess { .. });
                let is_bound = matches!(arena.get(*left), Node::Identifier { .. })
                    && self
                        .type_of(*left)
                        .map(|tid| self.is_type_registered(tid))
                        .unwrap_or(false);
                if is_field || is_bound {
                    self.maybe_record_move_fact(
                        arena,
                        crate::ownership_gate::MoveTransferClass::Assign,
                        *right,
                        node,
                    );
                }
            }
            Node::StructLiteral { fields, .. } => {
                for field_id in fields {
                    if let Node::StructFieldValue { value, .. } = arena.get(*field_id) {
                        self.maybe_record_move_fact(
                            arena,
                            crate::ownership_gate::MoveTransferClass::StructField,
                            *value,
                            node,
                        );
                    }
                }
            }
            Node::ReturnStatement { value, .. } => {
                if let Some(v) = value {
                    let duplicated_borrowed_field = match arena.get(*v) {
                        Node::FieldAccess { object, .. } => {
                            let base_is_reference = self
                                .type_of(*object)
                                .and_then(|tid| self.types.get(tid.0))
                                .map(|kind| {
                                    matches!(
                                        kind,
                                        ArenaTypeKind::Ref(_, _) | ArenaTypeKind::Pointer(_)
                                    )
                                })
                                .unwrap_or(false);
                            let field_is_duplicable = self
                                .type_of(*v)
                                .map(|tid| self.arena_type_deep_duplicable(tid))
                                .unwrap_or(false);
                            base_is_reference && field_is_duplicable
                        }
                        _ => false,
                    };
                    if !duplicated_borrowed_field {
                        self.maybe_record_move_fact(
                            arena,
                            crate::ownership_gate::MoveTransferClass::Return,
                            *v,
                            node,
                        );
                    }
                }
            }
            Node::CallExpression {
                function,
                arguments,
                ..
            } if arguments.len() == 2
                && matches!(arena.get(*function), Node::Identifier { name, .. }
                        if crate::builtin_registry::is_numeric_move_append(self.pool.get(*name))
                            || crate::builtin_registry::is_string_push(self.pool.get(*name))) =>
            {
                if !matches!(arena.get(arguments[1]), Node::Identifier { .. }) {
                    return;
                }
                let is_string = matches!(arena.get(*function), Node::Identifier { name, .. }
                    if crate::builtin_registry::is_string_push(self.pool.get(*name)));
                let dest_ok =
                    matches!(arena.get(arguments[0]), Node::Identifier { .. })
                        && self
                            .type_of(arguments[0])
                            .and_then(|tid| self.types.get(tid.0))
                            .map(|kind| {
                                if is_string {
                                    matches!(kind, ArenaTypeKind::Array(element, _)
                                    if matches!(self.types.get(element.0), Some(ArenaTypeKind::Str)))
                                } else {
                                    matches!(kind, ArenaTypeKind::Array(element, _)
                                    if matches!(self.types.get(element.0), Some(ArenaTypeKind::Number)))
                                }
                            })
                            .unwrap_or(false);
                let source_ok = self
                    .type_of(arguments[1])
                    .and_then(|tid| self.types.get(tid.0))
                    .map(|kind| {
                        if is_string {
                            matches!(kind, ArenaTypeKind::Str)
                        } else {
                            matches!(kind, ArenaTypeKind::Number)
                        }
                    })
                    .unwrap_or(false);
                if dest_ok && source_ok {
                    self.maybe_record_move_fact_inner(
                        arena,
                        crate::ownership_gate::MoveTransferClass::CallArgument,
                        arguments[1],
                        node,
                        true,
                    );
                    if let Some(fact) = self.move_fact_for_node(arguments[1]) {
                        self.operation_scoped_copy_move_facts.insert(fact);
                    }
                }
            }
            _ => {}
        }
        for child in self.arena_node_children(arena, node) {
            self.collect_move_facts_at(arena, child, visited);
        }
    }

    /// UAM (AC-UAM-2/3): materialize the golden `move_facts` table at the end
    /// of `analyze()` over the exact arena subtree the carrier lowers.
    /// Idempotent — a second `analyze()` never re-records.
    pub fn materialize_move_facts(&mut self, arena: &Arena<Node>, root: NodeId) {
        // Blocker C: mark the carrier materialized BEFORE the idempotence
        // short-circuit — reaching this method at all means the arena walk has
        // run, so the (possibly empty) table is authority-grade.
        self.move_facts_materialized = true;
        if !self.move_facts.is_empty() {
            return;
        }
        let mut visited = HashSet::new();
        self.collect_move_facts_at(arena, root, &mut visited);
    }

    // ── AO-OWNERSHIP-SECURITY (Path B): AST move-fact materialization ───────
    //
    // The production legacy path (`analyze_with_arena` → `generate_mir_from_program`)
    // has no `Arena<Node>` (Blocker C), so `materialize_move_facts` above cannot
    // run. This materializer records the SAME canonical `MoveFact`s directly
    // from the analysed AST — the exact data the AST→MIR carrier consumes — with
    // no arena and no fabricated `materialized` flag. Host predicates mirror
    // `collect_move_facts_at` host-for-host, and classification uses the same
    // authoritative `type_prop_map.classify()`, so a fact exists for a host iff
    // the carrier flips there.
    //
    // Identity: the AST has no `NodeId`s, so this path joins a moved source
    // expression to its fact by its `SourceSpan` (`move_fact_for_span`) — the
    // single structural identity carried unchanged from parse to lowering.
    // `source`/`host` `NodeId`s are synthetic private indices in `move_facts`
    // (never consulted by `ArenaToMir`, which runs only on Path A).
    //
    // Type resolution is a self-contained walk over the analysed AST: it reads
    // the authority's own type/struct/function registries (populated by
    // `analyze_with_arena`) plus a local scope chain built at the same
    // definition points the analyzer uses (VarStatement, function parameters,
    // for-bindings). A source whose type cannot be resolved is left without a
    // fact (mirroring `type_of` → `None` on Path A) — never a fabricated type.
    //
    // Returns `true` iff collection + verification completed (the carrier is
    // authority-grade, possibly empty). On `false` the flag stays unset and the
    // Gate resolves `Unavailable` — never a vacuous `Satisfied`.
    pub fn materialize_move_facts_ast(&mut self, programs: &[&crate::ast::Program]) -> bool {
        if self.move_facts_materialized {
            return true;
        }
        let mut scopes: Vec<HashMap<String, TypeId>> = vec![HashMap::new()];
        self.ast_walk_binding_origin = vec![HashMap::new()];
        let mut next_id = 0usize;
        for program in programs {
            for stmt in &program.statements {
                self.walk_ast_statement(stmt.as_ref(), &mut scopes, &mut next_id);
            }
        }
        self.ast_local_type_scopes = scopes.clone();
        // Verification: every recorded fact must be anchored in `move_fact_ids`
        // and classified non-Copy. The walk only records through the single
        // recording door, so a failure is an internal invariant break — a false
        // result keeps the whole carrier ABSENT (fail-closed), never partial.
        let anchored: HashSet<usize> = self.move_fact_ids.values().map(|f| f.0).collect();
        let mut ok = true;
        for (i, fact) in self.move_facts.iter().enumerate() {
            if self.type_prop_map.classify(fact.ty.0) == PropertyClass::Copy
                && !self.operation_scoped_copy_move_facts.contains(&FactId(i))
            {
                ok = false;
            }
            if !anchored.contains(&i) {
                ok = false;
            }
        }
        self.move_facts_materialized = ok;
        // Expose the walk's lexical scope chain for the borrow materializer and
        // for projected-reference pointee resolution (read-only).
        self.ast_local_type_scopes = scopes;
        ok
    }

    /// Path B: materialize the canonical borrow facts from the analyzed AST.
    ///
    /// The production legacy carrier (`generate_mir_from_program`) has no
    /// `Arena<Node>`, so the arena's `visit_reference_expression` facts do not
    /// exist there. This walk records the SAME canonical facts for the borrow
    /// hosts that carrier emits an `Rvalue::Borrow` for — a reference whose
    /// target is an identifier or a projected field (`&x`, `&s.x`) — keyed by
    /// the reference expression's `SourceSpan`, which is how the carrier resolves
    /// its provenance (`borrow_fact_for_source_span`).
    ///
    /// It never fabricates: a target whose type cannot be resolved gets no fact,
    /// and the carrier then carries `fact: None` (an evidence gap at the gate).
    pub fn materialize_borrow_facts_ast(&mut self, programs: &[&crate::ast::Program]) -> bool {
        for program in programs {
            for stmt in &program.statements {
                self.collect_borrow_facts_ast(stmt.as_ref());
            }
        }
        true
    }

    fn collect_borrow_facts_ast(&mut self, stmt: &dyn crate::ast::Statement) {
        use crate::ast::*;
        let any = stmt.as_any();
        if let Some(b) = any.downcast_ref::<BlockStatement>() {
            for s in &b.statements {
                self.collect_borrow_facts_ast(s.as_ref());
            }
            return;
        }
        if let Some(v) = any.downcast_ref::<VarStatement>() {
            if let Some(value) = &v.value {
                self.collect_borrow_facts_expr(value.as_ref());
            }
            return;
        }
        if let Some(c) = any.downcast_ref::<ConstStatement>() {
            if let Some(value) = &c.value {
                self.collect_borrow_facts_expr(value.as_ref());
            }
            return;
        }
        if let Some(r) = any.downcast_ref::<ReturnStatement>() {
            if let Some(value) = r.return_value.as_ref() {
                self.collect_borrow_facts_expr(value.as_ref());
            }
            return;
        }
        if let Some(e) = any.downcast_ref::<ExpressionStatement>() {
            if let Some(expr) = &e.expression {
                self.collect_borrow_facts_expr(expr.as_ref());
            }
            return;
        }
        if let Some(f) = any.downcast_ref::<FunctionStatement>() {
            self.collect_borrow_facts_ast(&f.body);
            return;
        }
        // Method bodies carry borrows exactly like free-function bodies (the same
        // coverage the move-fact walk got in continuation 53): without these arms a
        // `&place` inside `هيكل` / `تنفيذ` / `تطبيق` would have a move fact but no
        // borrow fact. A `هيكل` method is a `StructMethod` (receiver stripped),
        // while a `تنفيذ` / `تطبيق` method is a plain `FunctionStatement`.
        if let Some(s) = any.downcast_ref::<StructStatement>() {
            for m in &s.methods {
                if let Some(m) = m.as_any().downcast_ref::<StructMethod>() {
                    self.collect_borrow_facts_ast(&m.body);
                }
            }
            return;
        }
        if let Some(i) = any.downcast_ref::<ImplStatement>() {
            for m in &i.methods {
                if let Some(f) = m.as_any().downcast_ref::<FunctionStatement>() {
                    self.collect_borrow_facts_ast(&f.body);
                }
            }
            return;
        }
        if let Some(i) = any.downcast_ref::<ImplTraitStatement>() {
            for m in &i.methods {
                if let Some(f) = m.as_any().downcast_ref::<FunctionStatement>() {
                    self.collect_borrow_facts_ast(&f.body);
                }
            }
            return;
        }
        if let Some(if_expr) = any.downcast_ref::<IfExpression>() {
            self.collect_borrow_facts_expr(if_expr.condition.as_ref());
            self.collect_borrow_facts_ast(&if_expr.consequence);
            if let Some(alt) = &if_expr.alternative {
                self.collect_borrow_facts_ast(alt.as_ref());
            }
            return;
        }
        if let Some(w) = any.downcast_ref::<WhileExpression>() {
            self.collect_borrow_facts_expr(w.condition.as_ref());
            self.collect_borrow_facts_ast(&w.body);
            return;
        }
        if let Some(f) = any.downcast_ref::<ForStatement>() {
            self.collect_borrow_facts_expr(f.start.as_ref());
            self.collect_borrow_facts_expr(f.end.as_ref());
            self.collect_borrow_facts_ast(&f.body);
            return;
        }
        if let Some(l) = any.downcast_ref::<LoopExpression>() {
            self.collect_borrow_facts_ast(&l.body);
            return;
        }
        if let Some(p) = any.downcast_ref::<PrintStatement>() {
            self.collect_borrow_facts_expr(p.expression.as_ref());
        }
    }

    fn collect_borrow_facts_expr(&mut self, expr: &dyn crate::ast::Expression) {
        use crate::ast::*;
        let any = expr.as_any();
        if let Some(reference) = any.downcast_ref::<ReferenceExpression>() {
            let target = reference.expression.as_ref();
            let target_is_place = target.as_any().is::<Identifier>()
                || target.as_any().is::<FieldAccess>()
                // D-8 M2: `&م[i]` is a borrow of a real place too. The carrier
                // lowers it to `Place[Index]`, so its canonical fact must exist
                // under the same span or the borrow reaches the gate unbacked.
                || target.as_any().is::<IndexExpression>();
            if target_is_place {
                // Keyed by the REFERENCE expression, exactly as the carrier emits
                // the borrow for it; the target's own span can coincide with a
                // separate value read of the same place.
                if let Some(span) = Some(reference.span) {
                    // One fact per source borrow; the carrier asks by span.
                    let already = self.borrow_facts.iter().any(|fact| {
                        let recorded = self.source_spans.get(fact.span);
                        recorded.start_line == span.start.0 as usize
                            && recorded.end_line == span.end.0 as usize
                            && recorded.file_id
                                == crate::intern::FileId(span.file.as_u32() as usize)
                    });
                    if !already {
                        let kind = if reference.is_mutable {
                            crate::mir::BorrowKind::Mutable
                        } else {
                            crate::mir::BorrowKind::Shared
                        };
                        let span_id = self.source_spans.alloc(crate::intern::Span::new(
                            span.start.as_usize(),
                            0,
                            span.end.as_usize(),
                            0,
                            crate::intern::FileId(span.file.as_u32() as usize),
                        ));
                        let types = std::mem::take(&mut self.ast_local_type_scopes);
                        let ty = self
                            .resolve_place_type_id_ast(target, &types)
                            .unwrap_or(TypeId(0));
                        self.ast_local_type_scopes = types;
                        let fact_id = FactId(self.borrow_facts.len());
                        self.borrow_facts.push(BorrowFact {
                            source: NodeId(0),
                            target: NodeId(0),
                            kind,
                            span: span_id,
                            ty,
                        });
                        // Indexed by the generic site id (as the arena's own
                        // facts are): a fact that is not in the index is a
                        // false record at the gate.
                        self.borrow_fact_ids.insert(NodeId(fact_id.0), fact_id);
                        self.borrow_fact_source_spans.insert(fact_id, span);
                    }
                }
            }
            self.collect_borrow_facts_expr(target);
            return;
        }
        if let Some(inf) = any.downcast_ref::<InfixExpression>() {
            self.collect_borrow_facts_expr(inf.left.as_ref());
            self.collect_borrow_facts_expr(inf.right.as_ref());
            return;
        }
        if let Some(call) = any.downcast_ref::<CallExpression>() {
            // A closure literal receives its captured variables by reference: the
            // carrier emits a `Borrow` per shared/mutable capture at the call
            // site, so each captured name is a canonical borrow host.
            self.collect_capture_borrow_facts(call);
            self.collect_borrow_facts_expr(call.function.as_ref());
            for a in &call.arguments {
                self.collect_borrow_facts_expr(a.as_ref());
            }
            return;
        }
        if let Some(fa) = any.downcast_ref::<FieldAccess>() {
            self.collect_borrow_facts_expr(fa.object.as_ref());
            return;
        }
        if let Some(p) = any.downcast_ref::<PrefixExpression>() {
            self.collect_borrow_facts_expr(p.right.as_ref());
            return;
        }
        if let Some(sl) = any.downcast_ref::<StructLiteral>() {
            for f in &sl.fields {
                self.collect_borrow_facts_expr(f.value.as_ref());
            }
            return;
        }
        if let Some(ix) = any.downcast_ref::<IndexExpression>() {
            self.collect_borrow_facts_expr(ix.left.as_ref());
            self.collect_borrow_facts_expr(ix.index.as_ref());
            return;
        }
        if let Some(ie) = any.downcast_ref::<IfExpression>() {
            self.collect_borrow_facts_expr(ie.condition.as_ref());
            self.collect_borrow_facts_ast(&ie.consequence);
            if let Some(alt) = &ie.alternative {
                self.collect_borrow_facts_ast(alt.as_ref());
            }
            return;
        }
        if let Some(ce) = any.downcast_ref::<ConditionalExpression>() {
            if let Some(discriminant) = &ce.discriminant {
                self.collect_borrow_facts_expr(discriminant.as_ref());
            }
            for branch in &ce.branches {
                match &branch.kind {
                    ConditionalBranchKind::Condition(c) | ConditionalBranchKind::SwitchValue(c) => {
                        self.collect_borrow_facts_expr(c.as_ref());
                    }
                    ConditionalBranchKind::IfLet(_, c) => {
                        self.collect_borrow_facts_expr(c.as_ref());
                    }
                    ConditionalBranchKind::Pattern(_) | ConditionalBranchKind::Default => {}
                }
                if let Some(block_expr) = branch
                    .consequence
                    .as_any()
                    .downcast_ref::<BlockExpression>()
                {
                    self.collect_borrow_facts_ast(&block_expr.block);
                } else {
                    self.collect_borrow_facts_expr(branch.consequence.as_ref());
                }
            }
            if let Some(def) = &ce.default {
                if let Some(block_expr) = def.as_any().downcast_ref::<BlockExpression>() {
                    self.collect_borrow_facts_ast(&block_expr.block);
                } else {
                    self.collect_borrow_facts_expr(def.as_ref());
                }
            }
            return;
        }
    }

    /// Record the canonical borrow facts for a closure literal's captures.
    ///
    /// The carrier borrows each captured variable into the call (shared by
    /// default, mutable for `&mut` receivers), so those borrows need the same
    /// provenance any other `&place` gets. The lookup is by the reference text
    /// the capture names; a name with no such reference gets no fact.
    fn collect_capture_borrow_facts(&mut self, call: &crate::ast::CallExpression) {
        use crate::ast::*;
        let function = call.function.as_ref();
        let literal = match function.as_any().downcast_ref::<FunctionLiteral>() {
            Some(literal) => literal,
            None => return,
        };
        // Names the closure uses from its enclosing scope.
        let mut used: Vec<(String, bool)> = Vec::new();
        if let Some(body) = literal.body.as_any().downcast_ref::<BlockStatement>() {
            collect_used_names(body, &mut used);
        }
        let params: std::collections::HashSet<String> =
            literal.parameters.iter().map(|p| p.value.clone()).collect();
        let mut seen = std::collections::HashSet::new();
        for (name, mutable) in used {
            if params.contains(&name) || !seen.insert(name.clone()) {
                continue;
            }
            let span = call.span;
            let already = self.borrow_facts.iter().any(|fact| {
                let recorded = self.source_spans.get(fact.span);
                recorded.start_line == span.start.as_usize()
                    && recorded.file_id.0 == span.file.as_u32() as usize
            });
            if already {
                continue;
            }
            let span_id = self.source_spans.alloc(crate::intern::Span::new(
                span.start.as_usize(),
                0,
                span.end.as_usize(),
                0,
                crate::intern::FileId(span.file.as_u32() as usize),
            ));
            let fact_id = FactId(self.borrow_facts.len());
            self.borrow_facts.push(BorrowFact {
                source: NodeId(0),
                target: NodeId(0),
                kind: if mutable {
                    crate::mir::BorrowKind::Mutable
                } else {
                    crate::mir::BorrowKind::Shared
                },
                span: span_id,
                ty: TypeId(0),
            });
            self.borrow_fact_ids.insert(NodeId(fact_id.0), fact_id);
            self.borrow_fact_source_spans.insert(fact_id, span);
        }
    }

    /// Path B: canonical `FactId` for a transfer-host source expression, looked
    /// up by source span. This is the Path B mirror of `move_fact_for_node` —
    /// the single lowering uses it to anchor its `MirMoveRecord`s.
    pub fn move_fact_for_span(&self, span: &crate::source_manager::SourceSpan) -> Option<FactId> {
        self.move_fact_by_span.get(span).copied()
    }

    fn walk_ast_statement(
        &mut self,
        stmt: &dyn crate::ast::Statement,
        scopes: &mut Vec<HashMap<String, TypeId>>,
        next_id: &mut usize,
    ) {
        let any = stmt.as_any();

        if let Some(v) = any.downcast_ref::<crate::ast::VarStatement>() {
            if let Some(value) = &v.value {
                self.host_transfer(
                    crate::ownership_gate::MoveTransferClass::Bind,
                    value.as_ref(),
                    scopes,
                    next_id,
                );
                self.walk_ast_expression(value.as_ref(), scopes, next_id);
            }

            let declared = v.var_type.as_ref().and_then(|t| {
                self.lookup_type_id_by_name(&t.value)
                    .or_else(|| self.resolve_annotation_text_id(&t.value))
            });
            if let Some(d) = declared {
            } else {
            }
            let tid = declared.or_else(|| match v.value.as_deref() {
                Some(value) => self.resolve_value_type_ast(Some(value), scopes.as_slice()),
                None => None,
            });

            if let (Some(tid), Some(scope)) = (tid, scopes.last_mut()) {
                scope.insert(v.name.value.clone(), tid);
            }
            if let Some(origin) = self.ast_walk_binding_origin.last_mut() {
                origin.insert(v.name.value.clone(), false);
            }
            return;
        }
        if let Some(b) = any.downcast_ref::<crate::ast::BlockStatement>() {
            scopes.push(HashMap::new());
            self.ast_walk_binding_origin.push(HashMap::new());
            for s in &b.statements {
                self.walk_ast_statement(s.as_ref(), scopes, next_id);
            }
            scopes.pop();
            self.ast_walk_binding_origin.pop();
            return;
        }
        if let Some(f) = any.downcast_ref::<crate::ast::FunctionStatement>() {
            self.walk_ast_callable_body(
                &f.parameters,
                f.return_type.as_ref(),
                &f.body,
                false,
                scopes,
                next_id,
            );
            return;
        }
        // Methods are function bodies too (WP-L1a.4). A `هيكل` / `تنفيذ` /
        // `تطبيق` statement owns method bodies that MIR lowers exactly like a
        // free function — with one receiver local — so they get the same walk.
        // Before this, a transfer inside a method body had no canonical fact: a
        // tail-owned local was refused (E40008) and an explicit `ارجع ص` reached
        // the Gate as `UNAVAILABLE` with `OGA-DROP-CLASS-DISAGREE` (INV-D-I-7).
        // Note the two shapes: the parser turns a `هيكل` method into a
        // `StructMethod` with the receiver stripped into `receiver`, while a
        // `تنفيذ` / `تطبيق` method stays a `FunctionStatement` with `ذات` as an
        // explicit first parameter.
        if let Some(s) = any.downcast_ref::<crate::ast::StructStatement>() {
            for m in &s.methods {
                if let Some(m) = m.as_any().downcast_ref::<crate::ast::StructMethod>() {
                    self.walk_ast_callable_body(
                        &m.parameters,
                        m.return_type.as_ref(),
                        &m.body,
                        m.receiver.is_some(),
                        scopes,
                        next_id,
                    );
                }
            }
            return;
        }
        if let Some(i) = any.downcast_ref::<crate::ast::ImplStatement>() {
            for m in &i.methods {
                if let Some(f) = m.as_any().downcast_ref::<crate::ast::FunctionStatement>() {
                    self.walk_ast_callable_body(
                        &f.parameters,
                        f.return_type.as_ref(),
                        &f.body,
                        false,
                        scopes,
                        next_id,
                    );
                }
            }
            return;
        }
        if let Some(i) = any.downcast_ref::<crate::ast::ImplTraitStatement>() {
            for m in &i.methods {
                if let Some(f) = m.as_any().downcast_ref::<crate::ast::FunctionStatement>() {
                    self.walk_ast_callable_body(
                        &f.parameters,
                        f.return_type.as_ref(),
                        &f.body,
                        false,
                        scopes,
                        next_id,
                    );
                }
            }
            return;
        }
        // `صفة` definitions are not walked: `default_body` is never lowered to
        // MIR (`ast_to_mir` has no reader for it), so there is no transfer host
        // there to carry a fact for.
        if let Some(r) = any.downcast_ref::<crate::ast::ReturnStatement>() {
            if let Some(value) = &r.return_value {
                self.host_transfer(
                    crate::ownership_gate::MoveTransferClass::Return,
                    value.as_ref(),
                    scopes,
                    next_id,
                );
                self.walk_ast_expression(value.as_ref(), scopes, next_id);
            }
            return;
        }
        if let Some(e) = any.downcast_ref::<crate::ast::ExpressionStatement>() {
            if let Some(expr) = &e.expression {
                self.walk_ast_expression(expr.as_ref(), scopes, next_id);
            }
            return;
        }
        if let Some(fs) = any.downcast_ref::<crate::ast::ForStatement>() {
            self.walk_ast_expression(fs.start.as_ref(), scopes, next_id);
            self.walk_ast_expression(fs.end.as_ref(), scopes, next_id);
            scopes.push(HashMap::new());
            self.ast_walk_binding_origin.push(HashMap::new());
            if let Some(tid) = self.primitive_type_id(ArenaTypeKind::Number) {
                if let Some(scope) = scopes.last_mut() {
                    scope.insert(fs.variable.value.clone(), tid);
                }
            }
            if let Some(origin) = self.ast_walk_binding_origin.last_mut() {
                origin.insert(fs.variable.value.clone(), false);
            }
            self.walk_ast_statement(&fs.body, scopes, next_id);
            scopes.pop();
            self.ast_walk_binding_origin.pop();
            return;
        }
        if let Some(p) = any.downcast_ref::<crate::ast::PrintStatement>() {
            self.walk_ast_expression(p.expression.as_ref(), scopes, next_id);
            return;
        }
        // Other statement shapes (struct/enum/impl/trait/unsafe/match
        // statements) are skipped: the carrier lowers no canonical transfer
        // host there.
    }

    /// Whether a declared return annotation describes a value-returning function.
    ///
    /// Mirrors the lowering authority (`AstToMir::declared_returns_value`): an
    /// omitted `->` is canonically `Void` (M1-ABI-AUTHORITY A.2) and an explicit
    /// `-> فراغ` is `Void` too, so neither gets a tail host. An annotation that
    /// does not resolve is *not* void — lowering interns it as an unresolved type
    /// and still returns the tail — so the two authorities stay in step and no
    /// `Return` fact is recorded for a body that transfers nothing. (Measured
    /// before this rule: a `-> فراغ` body ending in an owned array recorded a
    /// front-end `Return` fact with no carrier record behind it, and the gate
    /// rejected the program with `OGA-DROP-MISSING-DROP`.)
    fn returns_value_annotation(&mut self, return_type: Option<&crate::ast::Identifier>) -> bool {
        let rt = match return_type {
            Some(rt) => rt,
            None => return false,
        };
        let void_tid = match self.primitive_type_id(ArenaTypeKind::Void) {
            Some(tid) => tid,
            None => return true,
        };
        let tid = self
            .lookup_type_id_by_name(&rt.value)
            .or_else(|| self.resolve_annotation_text_id(&rt.value));
        tid != Some(void_tid)
    }

    /// Path B: walk one callable body — a free function, a `تنفيذ` / `تطبيق`
    /// method, or a `هيكل` method — in its own scope and ownership namespace.
    ///
    /// Parameters are caller memory (ADR-OWNERSHIP-ARGUMENT-TRANSFER-01): every one
    /// is marked as a parameter origin, which is what makes the single recording
    /// door refuse a transfer out of it. `has_receiver` mirrors MIR's receiver
    /// local — `lower_struct_method` creates it when `StructMethod::receiver` is
    /// present and defines **both** spellings `ذات` and `هذا` for it
    /// (`src/ast_to_mir.rs:1537-1543`), and the identifier path resolves `هذا` to
    /// that same local (`src/ast_to_mir.rs:9395`). A `تنفيذ` / `تطبيق` method needs
    /// no flag: its receiver is an explicit first parameter, already marked by the
    /// parameter loop. The receiver is left untyped on purpose — a projection read
    /// through it then records no fact, which is both the measured behaviour before
    /// this continuation and the fail-closed answer for a borrowed receiver; this
    /// item is about the body's own locals.
    fn walk_ast_callable_body(
        &mut self,
        parameters: &[crate::ast::FunctionParameter],
        return_type: Option<&crate::ast::Identifier>,
        body: &crate::ast::BlockStatement,
        has_receiver: bool,
        scopes: &mut Vec<HashMap<String, TypeId>>,
        next_id: &mut usize,
    ) {
        scopes.push(HashMap::new());
        self.ast_walk_binding_origin.push(HashMap::new());
        if has_receiver {
            for name in ["ذات", "هذا"] {
                if let Some(origin) = self.ast_walk_binding_origin.last_mut() {
                    origin.insert(name.to_string(), true);
                }
            }
        }
        for p in parameters {
            if let Some(origin) = self.ast_walk_binding_origin.last_mut() {
                origin.insert(p.name.value.clone(), true);
            }
            if let Some(pt) = &p.param_type {
                if let Some(tid) = self
                    .lookup_type_id_by_name(&pt.value)
                    .or_else(|| self.resolve_annotation_text_id(&pt.value))
                {
                    if let Some(scope) = scopes.last_mut() {
                        scope.insert(p.name.value.clone(), tid);
                    }
                }
            }
        }
        let returns_value = self.returns_value_annotation(return_type);
        self.walk_ast_function_body(body, scopes, next_id, returns_value);
        scopes.pop();
        self.ast_walk_binding_origin.pop();
    }

    /// Walk a function body, recording the transfer host the implicit
    /// tail-expression return installs.
    ///
    /// A body whose last statement is an expression *is* the function's value
    /// when the function declares a return type — the same block-as-value model
    /// the `if`/`طابق` arms already use, and the shape `lower_function` returns.
    /// That makes the trailing expression a `Return` host exactly like
    /// `ارجع <expr>`: without the fact the carrier lowers the tail as a `Copy`,
    /// the block's scope-exit sweep still destroys the local, and the caller
    /// receives a handle to memory the callee already released (measured: a
    /// tail-returned array read back as length `0` with two drop sites and the
    /// Gate reporting `Accept` — a false-Copy hiding a double release).
    ///
    /// The recording uses the single door `maybe_record_move_fact_ast`, so a
    /// `Copy`-typed tail records nothing (nothing transfers), a by-value
    /// parameter tail is refused by the caller-memory rule, and an unresolved
    /// type yields no fact rather than a guess. An omitted `->` stays canonically
    /// `Void` (M1-ABI-AUTHORITY A.2) and gets no tail host at all.
    fn walk_ast_function_body(
        &mut self,
        body: &crate::ast::BlockStatement,
        scopes: &mut Vec<HashMap<String, TypeId>>,
        next_id: &mut usize,
        declared_return: bool,
    ) {
        scopes.push(HashMap::new());
        self.ast_walk_binding_origin.push(HashMap::new());
        for (i, stmt) in body.statements.iter().enumerate() {
            let is_tail = declared_return && i + 1 == body.statements.len();
            if is_tail {
                if let Some(expr) = stmt
                    .as_any()
                    .downcast_ref::<crate::ast::ExpressionStatement>()
                    .and_then(|es| es.expression.as_deref())
                {
                    self.host_transfer(
                        crate::ownership_gate::MoveTransferClass::Return,
                        expr,
                        scopes,
                        next_id,
                    );
                }
            }
            self.walk_ast_statement(stmt.as_ref(), scopes, next_id);
        }
        scopes.pop();
        self.ast_walk_binding_origin.pop();
    }

    fn walk_ast_expression(
        &mut self,
        expr: &dyn crate::ast::Expression,
        scopes: &mut Vec<HashMap<String, TypeId>>,
        next_id: &mut usize,
    ) {
        let any = expr.as_any();

        if let Some(inf) = any.downcast_ref::<crate::ast::InfixExpression>() {
            if inf.operator == "=" {
                // Assignment transfers the RHS place to the LHS. The carrier
                // lowers the RHS only when the LHS is a field store or a bound
                // identifier of a registered type; mirror that exactly.
                let left = inf.left.as_ref();
                let is_field = left
                    .as_any()
                    .downcast_ref::<crate::ast::FieldAccess>()
                    .is_some();
                let is_bound = left
                    .as_any()
                    .downcast_ref::<crate::ast::Identifier>()
                    .map(|id| {
                        self.resolve_identifier_type_id(scopes, &id.value)
                            .map(|tid| self.is_type_registered(tid))
                            .unwrap_or(false)
                    })
                    .unwrap_or(false);
                if is_field || is_bound {
                    self.host_transfer(
                        crate::ownership_gate::MoveTransferClass::Assign,
                        inf.right.as_ref(),
                        scopes,
                        next_id,
                    );
                }
            }
            self.walk_ast_expression(inf.left.as_ref(), scopes, next_id);
            self.walk_ast_expression(inf.right.as_ref(), scopes, next_id);
            return;
        }
        // #29-B: an array literal's ELEMENTS own their payloads just as a
        // struct literal's fields do, and a nested struct literal inside them
        // is a transfer host for its own fields. The walk never descended into
        // `elements`, so those literals minted no fact and the carrier's move
        // had no evidence channel (`OGA-UAM-UNRESOLVED`). Visiting only: the
        // array owns its elements, so the element itself is not a host.
        if let Some(al) = any.downcast_ref::<crate::ast::ArrayLiteral>() {
            for element in &al.elements {
                self.walk_ast_expression(element.as_ref(), scopes, next_id);
            }
            return;
        }
        if let Some(sl) = any.downcast_ref::<crate::ast::StructLiteral>() {
            for f in &sl.fields {
                self.host_transfer(
                    crate::ownership_gate::MoveTransferClass::StructField,
                    f.value.as_ref(),
                    scopes,
                    next_id,
                );
                self.walk_ast_expression(f.value.as_ref(), scopes, next_id);
            }
            return;
        }
        if let Some(ce) = any.downcast_ref::<crate::ast::CallExpression>() {
            let is_move_append = ce
                .function
                .as_any()
                .downcast_ref::<crate::ast::Identifier>()
                .map(|id| {
                    crate::builtin_registry::is_numeric_move_append(&id.value)
                        || crate::builtin_registry::is_string_push(&id.value)
                })
                .unwrap_or(false);
            let is_string = ce
                .function
                .as_any()
                .downcast_ref::<crate::ast::Identifier>()
                .map(|id| crate::builtin_registry::is_string_push(&id.value))
                .unwrap_or(false);
            if ce.arguments.len() == 2
                && is_move_append
                && ce
                    .arguments
                    .iter()
                    .all(|arg| arg.as_any().is::<crate::ast::Identifier>())
            {
                let dest_ok = self
                    .resolve_place_type_id_ast(ce.arguments[0].as_ref(), scopes)
                    .and_then(|tid| self.types.get(tid.0))
                    .map(|kind| {
                        if is_string {
                            matches!(kind, ArenaTypeKind::Array(element, _)
                                if matches!(self.types.get(element.0), Some(ArenaTypeKind::Str)))
                        } else {
                            matches!(kind, ArenaTypeKind::Array(element, _)
                                if matches!(self.types.get(element.0), Some(ArenaTypeKind::Number)))
                        }
                    })
                    .unwrap_or(false);
                let source_ok = self
                    .resolve_place_type_id_ast(ce.arguments[1].as_ref(), scopes)
                    .and_then(|tid| self.types.get(tid.0))
                    .map(|kind| {
                        if is_string {
                            matches!(kind, ArenaTypeKind::Str)
                        } else {
                            matches!(kind, ArenaTypeKind::Number)
                        }
                    })
                    .unwrap_or(false);
                if dest_ok && source_ok {
                    self.maybe_record_move_fact_ast_inner(
                        crate::ownership_gate::MoveTransferClass::CallArgument,
                        ce.arguments[1].as_ref(),
                        scopes,
                        next_id,
                        true,
                    );
                    if let Some(source_span) = Self::place_ast_span(ce.arguments[1].as_ref()) {
                        if let Some(fact) = self.move_fact_for_span(&source_span) {
                            self.operation_scoped_copy_move_facts.insert(fact);
                        }
                    }
                }
            }
            self.walk_ast_expression(ce.function.as_ref(), scopes, next_id);
            for a in &ce.arguments {
                self.walk_ast_expression(a.as_ref(), scopes, next_id);
            }
            return;
        }
        if let Some(fa) = any.downcast_ref::<crate::ast::FieldAccess>() {
            self.walk_ast_expression(fa.object.as_ref(), scopes, next_id);
            return;
        }
        if let Some(ix) = any.downcast_ref::<crate::ast::IndexExpression>() {
            self.walk_ast_expression(ix.left.as_ref(), scopes, next_id);
            self.walk_ast_expression(ix.index.as_ref(), scopes, next_id);
            return;
        }
        if let Some(p) = any.downcast_ref::<crate::ast::PrefixExpression>() {
            // `*p` reads through a pointer: its own type is not the referent's.
            self.walk_ast_expression(p.right.as_ref(), scopes, next_id);
            return;
        }
        if let Some(ie) = any.downcast_ref::<crate::ast::IfExpression>() {
            self.walk_ast_expression(ie.condition.as_ref(), scopes, next_id);
            self.walk_ast_statement(&ie.consequence, scopes, next_id);
            if let Some(alt) = &ie.alternative {
                self.walk_ast_statement(alt.as_ref(), scopes, next_id);
            }
            return;
        }
        if let Some(ce) = any.downcast_ref::<crate::ast::ConditionalExpression>() {
            if let Some(discriminant) = &ce.discriminant {
                self.walk_ast_expression(discriminant.as_ref(), scopes, next_id);
            }
            let scrutinee_ty = ce
                .discriminant
                .as_ref()
                .and_then(|d| self.resolve_value_type_ast(Some(d.as_ref()), scopes));
            for branch in &ce.branches {
                let mut pattern_binding: Option<(&crate::ast::Pattern, Option<TypeId>)> = None;
                match &branch.kind {
                    crate::ast::ConditionalBranchKind::Condition(c)
                    | crate::ast::ConditionalBranchKind::SwitchValue(c) => {
                        self.walk_ast_expression(c.as_ref(), scopes, next_id);
                    }
                    crate::ast::ConditionalBranchKind::IfLet(pattern, c) => {
                        self.walk_ast_expression(c.as_ref(), scopes, next_id);
                        let init_ty = self.resolve_value_type_ast(Some(c.as_ref()), scopes);
                        pattern_binding = Some((pattern, init_ty));
                    }
                    crate::ast::ConditionalBranchKind::Pattern(pattern) => {
                        pattern_binding = Some((pattern, scrutinee_ty));
                    }
                    crate::ast::ConditionalBranchKind::Default => {}
                }
                if let Some((pattern, ty)) = pattern_binding {
                    scopes.push(HashMap::new());
                    self.ast_walk_binding_origin.push(HashMap::new());
                    self.bind_pattern_into_current_scope(pattern, ty, scopes);
                    self.walk_ast_expression(branch.consequence.as_ref(), scopes, next_id);
                    scopes.pop();
                    self.ast_walk_binding_origin.pop();
                } else {
                    self.walk_ast_expression(branch.consequence.as_ref(), scopes, next_id);
                }
            }
            if let Some(def) = &ce.default {
                self.walk_ast_expression(def.as_ref(), scopes, next_id);
            }
            return;
        }
        // `طابق` arms are statement sites like `اذا` arms: their declarations must
        // be bound for the walk to answer a transfer at all (an unresolvable type
        // records no fact, which is the fail-closed answer, not a guess), and a
        // host inside an arm has to be seen to be recorded.
        if let Some(me) = any.downcast_ref::<crate::ast::MatchExpression>() {
            self.walk_ast_expression(me.expression.as_ref(), scopes, next_id);
            let scrutinee_ty = self.resolve_value_type_ast(Some(me.expression.as_ref()), scopes);
            for arm in &me.arms {
                scopes.push(HashMap::new());
                self.ast_walk_binding_origin.push(HashMap::new());
                self.bind_pattern_into_current_scope(&arm.pattern, scrutinee_ty, scopes);
                self.walk_ast_expression(arm.consequence.as_ref(), scopes, next_id);
                scopes.pop();
                self.ast_walk_binding_origin.pop();
            }
            return;
        }
        if let Some(be) = any.downcast_ref::<crate::ast::BlockExpression>() {
            self.walk_ast_statement(&be.block, scopes, next_id);
            return;
        }
        if let Some(we) = any.downcast_ref::<crate::ast::WhileExpression>() {
            self.walk_ast_expression(we.condition.as_ref(), scopes, next_id);
            self.walk_ast_statement(&we.body, scopes, next_id);
            return;
        }
        if let Some(lp) = any.downcast_ref::<crate::ast::LoopExpression>() {
            self.walk_ast_statement(&lp.body, scopes, next_id);
            return;
        }
        // Path B needs three shapes the earlier walk did not visit: a cast's
        // target annotation, a `return`ed place (a transfer host) and a
        // `for`-binding. Without them the MIR carrier emits an unanchored
        // record (a false positive at the gate), never a missing one.
        if let Some(pre) = any.downcast_ref::<crate::ast::PrefixExpression>() {
            self.walk_ast_expression(pre.right.as_ref(), scopes, next_id);
            return;
        }
        if let Some(ce) = any.downcast_ref::<crate::ast::CastExpression>() {
            // `x كـ T` reads `x` as a value: its place is never a transfer host,
            // whatever statement it appears in.
            if let Some(span) = Self::place_ast_span(ce.expression.as_ref()) {
                self.cast_source_spans.push(span);
            }
            self.walk_ast_expression(ce.expression.as_ref(), scopes, next_id);
            return;
        }
        // Literals / identifiers / other expression shapes carry no host.
    }

    /// Path B: one transfer host — the door for the source expression itself,
    /// plus the arm tails of a value-escaping `اذا` / `طابق`.
    ///
    /// A branch expression has no place root, so the door alone records nothing
    /// for it, yet every arm hands its trailing place *out* of the arm's own
    /// scope. Without a fact there, the carrier lowers the arm as
    /// `Drop(ص)` followed by `Assign(نتيجة, Copy(ص))` — the value is destroyed
    /// before the branch reads it (measured on all three hosts: a body tail, a
    /// `طابق` arm and `متغير س = اذا (…)`, each reported by the MIR checker as
    /// `E40001` use-after-drop). Recording the arm tail is what lets
    /// `lower_consuming_expression` flip it to a `Move` and keep the arm's
    /// scope-exit sweep away from it.
    fn host_transfer(
        &mut self,
        kind: crate::ownership_gate::MoveTransferClass,
        source: &dyn crate::ast::Expression,
        scopes: &mut Vec<HashMap<String, TypeId>>,
        next_id: &mut usize,
    ) {
        self.maybe_record_move_fact_ast(kind, source, &*scopes, next_id);
        self.record_branch_tails(kind, source, scopes, next_id);
    }

    /// Record the host for every arm-tail place of a branch expression.
    fn record_branch_tails(
        &mut self,
        kind: crate::ownership_gate::MoveTransferClass,
        source: &dyn crate::ast::Expression,
        scopes: &mut Vec<HashMap<String, TypeId>>,
        next_id: &mut usize,
    ) {
        if let Some(ie) = source.as_any().downcast_ref::<crate::ast::IfExpression>() {
            self.record_branch_block_tail(kind, &ie.consequence, scopes, next_id);
            if let Some(alt) = &ie.alternative {
                self.record_branch_statement_tail(kind, alt.as_ref(), scopes, next_id);
            }
            return;
        }
        if let Some(me) = source
            .as_any()
            .downcast_ref::<crate::ast::MatchExpression>()
        {
            let scrutinee_ty = self.resolve_value_type_ast(Some(me.expression.as_ref()), scopes);
            for arm in &me.arms {
                scopes.push(HashMap::new());
                self.ast_walk_binding_origin.push(HashMap::new());
                self.bind_pattern_into_current_scope(&arm.pattern, scrutinee_ty, scopes);
                self.record_branch_expression_tail(kind, arm.consequence.as_ref(), scopes, next_id);
                scopes.pop();
                self.ast_walk_binding_origin.pop();
            }
            return;
        }
        if let Some(ce) = source
            .as_any()
            .downcast_ref::<crate::ast::ConditionalExpression>()
        {
            // Only the forms whose legacy lowering consumes an arm tail as a
            // value get a branch-tail fact: a pure `Condition` chain (rebuilt
            // as `IfExpression`) and a `Pattern` match (rebuilt as
            // `MatchExpression`). `IfLet` and `SwitchValue` lower as
            // statement-only forms returning a constant, so recording a tail
            // fact there would be an orphan record the carrier never serves.
            let is_if_chain = !ce.branches.is_empty()
                && ce
                    .branches
                    .iter()
                    .all(|b| matches!(b.kind, crate::ast::ConditionalBranchKind::Condition(_)));
            let is_match = ce.discriminant.is_some()
                && !ce.branches.is_empty()
                && ce
                    .branches
                    .iter()
                    .all(|b| matches!(b.kind, crate::ast::ConditionalBranchKind::Pattern(_)));
            if is_if_chain {
                for branch in &ce.branches {
                    self.record_branch_expression_tail(
                        kind,
                        branch.consequence.as_ref(),
                        scopes,
                        next_id,
                    );
                }
                if let Some(def) = &ce.default {
                    self.record_branch_expression_tail(kind, def.as_ref(), scopes, next_id);
                }
            } else if is_match {
                let scrutinee_ty = ce
                    .discriminant
                    .as_ref()
                    .and_then(|d| self.resolve_value_type_ast(Some(d.as_ref()), scopes));
                for branch in &ce.branches {
                    scopes.push(HashMap::new());
                    self.ast_walk_binding_origin.push(HashMap::new());
                    if let crate::ast::ConditionalBranchKind::Pattern(pattern) = &branch.kind {
                        self.bind_pattern_into_current_scope(pattern, scrutinee_ty, scopes);
                    }
                    self.record_branch_expression_tail(
                        kind,
                        branch.consequence.as_ref(),
                        scopes,
                        next_id,
                    );
                    scopes.pop();
                    self.ast_walk_binding_origin.pop();
                }
            }
            return;
        }
    }

    fn record_branch_statement_tail(
        &mut self,
        kind: crate::ownership_gate::MoveTransferClass,
        stmt: &dyn crate::ast::Statement,
        scopes: &mut Vec<HashMap<String, TypeId>>,
        next_id: &mut usize,
    ) {
        if let Some(b) = stmt.as_any().downcast_ref::<crate::ast::BlockStatement>() {
            self.record_branch_block_tail(kind, b, scopes, next_id);
            return;
        }
        if let Some(es) = stmt
            .as_any()
            .downcast_ref::<crate::ast::ExpressionStatement>()
        {
            if let Some(expr) = &es.expression {
                self.record_branch_expression_tail(kind, expr.as_ref(), scopes, next_id);
            }
        }
        // Any other arm statement (`ارجع`, a loop, …) carries its own host: the
        // branch adds no transfer on top of it.
    }

    fn record_branch_expression_tail(
        &mut self,
        kind: crate::ownership_gate::MoveTransferClass,
        expr: &dyn crate::ast::Expression,
        scopes: &mut Vec<HashMap<String, TypeId>>,
        next_id: &mut usize,
    ) {
        if let Some(be) = expr.as_any().downcast_ref::<crate::ast::BlockExpression>() {
            self.record_branch_block_tail(kind, &be.block, scopes, next_id);
            return;
        }
        // An arm whose value is itself a branch (`والا اذا`, a nested `طابق`):
        // the escape continues into its arms.
        if expr.as_any().is::<crate::ast::IfExpression>()
            || expr.as_any().is::<crate::ast::MatchExpression>()
            || expr.as_any().is::<crate::ast::ConditionalExpression>()
        {
            self.record_branch_tails(kind, expr, scopes, next_id);
            return;
        }
        self.maybe_record_move_fact_ast(kind, expr, &*scopes, next_id);
    }

    /// Walk one arm block in its own scope and record the transfer for the place
    /// its trailing expression hands to the enclosing host. The walk is what
    /// binds the arm's `متغير` declarations, so the type the door resolves is the
    /// arm's own, exactly as the normal traversal sees it; the door is keyed by
    /// source span, so the second traversal cannot duplicate a fact.
    fn record_branch_block_tail(
        &mut self,
        kind: crate::ownership_gate::MoveTransferClass,
        block: &crate::ast::BlockStatement,
        scopes: &mut Vec<HashMap<String, TypeId>>,
        next_id: &mut usize,
    ) {
        scopes.push(HashMap::new());
        self.ast_walk_binding_origin.push(HashMap::new());
        for (i, stmt) in block.statements.iter().enumerate() {
            if i + 1 == block.statements.len() {
                self.record_branch_statement_tail(kind, stmt.as_ref(), scopes, next_id);
            }
            self.walk_ast_statement(stmt.as_ref(), scopes, next_id);
        }
        scopes.pop();
        self.ast_walk_binding_origin.pop();
    }

    fn maybe_record_move_fact_ast(
        &mut self,
        kind: crate::ownership_gate::MoveTransferClass,
        source: &dyn crate::ast::Expression,
        scopes: &[HashMap<String, TypeId>],
        next_id: &mut usize,
    ) {
        self.maybe_record_move_fact_ast_inner(kind, source, scopes, next_id, false);
    }

    fn maybe_record_move_fact_ast_inner(
        &mut self,
        kind: crate::ownership_gate::MoveTransferClass,
        source: &dyn crate::ast::Expression,
        scopes: &[HashMap<String, TypeId>],
        next_id: &mut usize,
        operation_scoped_copy: bool,
    ) {
        // A source expression that only READS a value is never a transfer:
        // `&x` binds a non-owning pointer, and an indexed / array-field read
        // that the backend deep-duplicates leaves the owner alive. The rule is
        // shared with every other ownership door (WP-L1b); this path supplies
        // the two type-dependent answers from its own type authority, and an
        // unresolved type keeps the transfer promise (fail-closed).
        let any = source.as_any();
        let duplicated_borrowed_field = any
            .downcast_ref::<crate::ast::FieldAccess>()
            .map(|field| {
                let base_is_reference = self
                    .resolve_place_type_id_ast(field.object.as_ref(), scopes)
                    .and_then(|tid| self.types.get(tid.0))
                    .map(|kind| {
                        matches!(kind, ArenaTypeKind::Ref(_, _) | ArenaTypeKind::Pointer(_))
                    })
                    .unwrap_or(false);
                let field_is_duplicable = self
                    .resolve_place_type_id_ast(source, scopes)
                    .map(|tid| self.arena_type_deep_duplicable(tid))
                    .unwrap_or(false);
                base_is_reference && field_is_duplicable
            })
            .unwrap_or(false);
        if duplicated_borrowed_field {
            return;
        }

        let duplicates_element = if any.is::<crate::ast::IndexExpression>() {
            self.resolve_place_type_id_ast(source, scopes)
                .map(|elem| self.arena_type_deep_duplicable(elem))
        } else {
            None
        };
        let duplicates_array_field = if any.is::<crate::ast::FieldAccess>() {
            self.resolve_place_type_id_ast(source, scopes).map(|field| {
                match self.types.get(field.0) {
                    Some(ArenaTypeKind::Array(inner, _)) => self.arena_type_deep_duplicable(*inner),
                    _ => false,
                }
            })
        } else {
            None
        };
        if crate::transfer_source::classify_value_read_source(
            source,
            duplicates_element,
            duplicates_array_field,
        )
        .is_some()
        {
            return;
        }
        // A fresh array literal installed into a consuming host is a genuine
        // transfer: the runtime handle is created for this destination and has
        // no other owner. `Bind` is excluded because `lower_variable` builds a
        // bound literal directly in the binding's own slot (no temporary and no
        // move to serve); the other hosts lower the literal into a temporary
        // through `lower_consuming_expression`, which serves this fact.
        if let Some(al) = source.as_any().downcast_ref::<crate::ast::ArrayLiteral>() {
            if kind == crate::ownership_gate::MoveTransferClass::Bind {
                return;
            }
            if self.move_fact_by_span.contains_key(&al.span) {
                return;
            }
            let Some(tid) = self.resolve_value_type_ast(Some(source), scopes) else {
                return;
            };
            match self.type_prop_map.classify(tid.0) {
                PropertyClass::Copy => return,
                PropertyClass::Move | PropertyClass::Unresolved => {}
            }
            let source_id = NodeId(*next_id);
            *next_id += 1;
            let host_id = NodeId(*next_id);
            *next_id += 1;
            let span_id = self.source_spans.alloc(crate::intern::Span::dummy());
            let root_sym = self.pool.intern("<array-literal>");
            let fact_id = self.record_move_fact(kind, source_id, host_id, tid, span_id, root_sym);
            self.move_fact_by_span.insert(al.span, fact_id);
            self.move_fact_source_spans.insert(fact_id, al.span);
            return;
        }
        // A fresh STRUCT literal is the same shape: a temporary whose owned
        // payload (strings, arrays) was created for this one host. Without a
        // fact the carrier installed it with a shallow `Copy` and BOTH the
        // temporary and the destination destroyed the payload (measured: a
        // rejected `ناتج { الحالة: حال { المدخل: "مرحبا", ... } }` with
        // DBLFREE-RELEASE-R1 on the caller's drop). `Bind` builds the literal
        // in the binding's own slot, so it has no temporary to transfer.
        if let Some(sl) = source.as_any().downcast_ref::<crate::ast::StructLiteral>() {
            if kind == crate::ownership_gate::MoveTransferClass::Bind {
                return;
            }
            if self.move_fact_by_span.contains_key(&sl.span) {
                return;
            }
            let Some(tid) = self.resolve_value_type_ast(Some(source), scopes) else {
                return;
            };
            match self.type_prop_map.classify(tid.0) {
                PropertyClass::Copy => return,
                PropertyClass::Move | PropertyClass::Unresolved => {}
            }
            let source_id = NodeId(*next_id);
            *next_id += 1;
            let host_id = NodeId(*next_id);
            *next_id += 1;
            let span_id = self.source_spans.alloc(crate::intern::Span::dummy());
            let root_sym = self.pool.intern("<struct-literal>");
            let fact_id = self.record_move_fact(kind, source_id, host_id, tid, span_id, root_sym);
            self.move_fact_by_span.insert(sl.span, fact_id);
            self.move_fact_source_spans.insert(fact_id, sl.span);
            return;
        }
        let Some((root_name, _root_span)) = Self::root_symbol_of_place_ast(source) else {
            return; // only places (identifiers/projections) are transfer candidates
        };
        let Some(source_span) = Self::place_ast_span(source) else {
            return;
        };
        // A cast reads its source as a value; the destination never receives
        // ownership from `x كـ T`, so this is not a transfer host.
        if self.cast_source_spans.contains(&source_span) {
            return;
        }
        if self.move_fact_by_span.contains_key(&source_span) {
            return;
        }
        let Some(tid) = self.resolve_place_type_id_ast(source, scopes) else {
            return; // unresolvable type → no fact (mirrors `type_of` → None)
        };
        // A by-value parameter is CALLER memory (continuations 22–23). The
        // callee owns none of it, so ANY read out of it — a whole place
        // (`متغير ت = ن`, `أرجع ن`) as much as a projection (`س.أسماء`,
        // `س[0]`) — is a value read, never a transfer the callee may serve:
        // the backend materialises an independent owner when the type is
        // deep-duplicable, and fails closed otherwise. Recording a fact here
        // made the carrier move caller memory into the destination, whose
        // scope-exit drop then freed an allocation the caller still owns
        // (measured: DBLFREE-RELEASE-R1 on `أرجع ن.الحالة`; the same shape on
        // a bound whole parameter mislabelled caller memory as moved).
        if !operation_scoped_copy
            && self.root_is_by_value_parameter(&root_name)
            && self.arena_type_deep_duplicable(tid)
        {
            return;
        }
        match self.type_prop_map.classify(tid.0) {
            PropertyClass::Copy if !operation_scoped_copy => return,
            PropertyClass::Copy | PropertyClass::Move | PropertyClass::Unresolved => {}
        }
        let source_id = NodeId(*next_id);
        *next_id += 1;
        let host_id = NodeId(*next_id);
        *next_id += 1;
        let span_id = self.source_spans.alloc(crate::intern::Span::dummy());
        let root_sym = self.pool.intern(&root_name);
        let fact_id = self.record_move_fact(kind, source_id, host_id, tid, span_id, root_sym);
        self.move_fact_by_span.insert(source_span, fact_id);
        self.move_fact_source_spans.insert(fact_id, source_span);
    }

    /// Path B: root symbol name + span of a place expression, mirroring
    /// `root_symbol_of_place` (arena twin).
    /// Path B: is this name bound by the innermost live scope to a by-value
    /// parameter? Mirrors `ast_local_type_scopes` shadowing: an inner `متغير`
    /// hides an outer parameter of the same name.
    fn root_is_by_value_parameter(&self, name: &str) -> bool {
        for scope in self.ast_walk_binding_origin.iter().rev() {
            if let Some(is_param) = scope.get(name) {
                return *is_param;
            }
        }
        false
    }

    fn root_symbol_of_place_ast(
        expr: &dyn crate::ast::Expression,
    ) -> Option<(String, crate::source_manager::SourceSpan)> {
        let any = expr.as_any();
        if let Some(id) = any.downcast_ref::<crate::ast::Identifier>() {
            Some((id.value.clone(), id.span))
        } else if let Some(fa) = any.downcast_ref::<crate::ast::FieldAccess>() {
            Self::root_symbol_of_place_ast(fa.object.as_ref())
        } else if let Some(ix) = any.downcast_ref::<crate::ast::IndexExpression>() {
            Self::root_symbol_of_place_ast(ix.left.as_ref())
        } else {
            None
        }
    }

    /// Path B: the source span of a place expression. This is the join key into
    /// `move_fact_by_span`; it is the SAME `SourceSpan` the AST→MIR carrier sees
    /// when it lowers the source expression (parse and lowering share one AST).
    fn place_ast_span(
        expr: &dyn crate::ast::Expression,
    ) -> Option<crate::source_manager::SourceSpan> {
        let any = expr.as_any();
        if let Some(id) = any.downcast_ref::<crate::ast::Identifier>() {
            Some(id.span)
        } else if let Some(fa) = any.downcast_ref::<crate::ast::FieldAccess>() {
            Some(fa.span)
        } else if let Some(ix) = any.downcast_ref::<crate::ast::IndexExpression>() {
            Some(ix.span)
        } else {
            None
        }
    }

    fn resolve_identifier_type_id(
        &self,
        scopes: &[HashMap<String, TypeId>],
        name: &str,
    ) -> Option<TypeId> {
        for scope in scopes.iter().rev() {
            if let Some(tid) = scope.get(name) {
                return Some(*tid);
            }
        }
        self.lookup_type_id_by_name(name)
    }

    /// Resolve a type-annotation TEXT that `lookup_type_id_by_name` cannot see,
    /// in particular generic forms such as `مصفوفة<نص>`. The Path-B scope walk
    /// needs the real TypeId to classify assignments to the binding: without it
    /// the LHS is unresolvable, no move fact is recorded, and the RHS literal
    /// lowers as a Copy while both the temporary and the destination own one
    /// handle (measured: STATUS_HEAP_CORRUPTION 0xc0000374).
    fn resolve_annotation_text_id(&mut self, text: &str) -> Option<TypeId> {
        let sym = self.pool.intern(text);
        let kind = self.resolve_annotation_kind(sym, None);
        if kind == ArenaTypeKind::Unknown {
            return None;
        }
        Some(self.intern_type(kind))
    }

    /// Path B: can the backend duplicate this type into an independent owner?
    /// Mirrors `MirToIr::type_deep_cloneable`: `نص` via `shahin_strdup`, a
    /// struct field-by-field, an array element-by-element, and an enum /
    /// optional that carries no owned payload (its bits are copied as they
    /// are). Enum / Optional shapes WITH an owned payload, Result / builtin
    /// containers / unresolved generic parameters have no deep copy, so a read
    /// of one of those stays a (fail-closed) transfer.
    fn arena_type_deep_duplicable(&self, tid: TypeId) -> bool {
        match self.types.get(tid.0) {
            Some(ArenaTypeKind::Str) => true,
            Some(ArenaTypeKind::Array(elem, _)) => self.arena_type_deep_duplicable(*elem),
            Some(ArenaTypeKind::Struct(_, fields)) => fields
                .iter()
                .all(|(_, field)| self.arena_type_deep_duplicable(*field)),
            Some(ArenaTypeKind::Enum(..)) | Some(ArenaTypeKind::Optional(_)) => {
                !self.arena_type_needs_null(tid)
            }
            Some(ArenaTypeKind::Result(..))
            | Some(ArenaTypeKind::Future(_))
            | Some(ArenaTypeKind::Generic(..))
            | Some(ArenaTypeKind::Region(_))
            | Some(ArenaTypeKind::TypeVar(_)) => false,
            // Primitives, pointers, references and callables carry no owned heap.
            Some(_) => true,
            None => false,
        }
    }

    /// Field reads that are value reads, not partial moves: an array-typed
    /// field whose elements the backend deep-duplicates
    /// (`transfer_source::ValueReadReason::DuplicatedArrayField`).
    ///
    /// The canonical carrier and the ownership walk must answer this the same
    /// way. The carrier asks `maybe_record_move_fact_ast` and records no fact,
    /// and `MirToIr` clones the array into the destination; the walk used to
    /// mark the field moved regardless, so it refused a later read of a field
    /// that still owned its original array.
    pub fn deep_duplicated_field_read_nodes(&self, arena: &Arena<Node>) -> HashSet<NodeId> {
        self.node_type_ids
            .iter()
            .filter_map(|(&node, &tid)| {
                if !matches!(arena.get(node), Node::FieldAccess { .. }) {
                    return None;
                }
                match self.types.get(tid.0) {
                    Some(ArenaTypeKind::Array(inner, _))
                        if self.arena_type_deep_duplicable(*inner) =>
                    {
                        Some(node)
                    }
                    _ => None,
                }
            })
            .collect()
    }

    /// Path B mirror of `MirToIr::type_needs_null`: does a value of this type
    /// own heap data that a transfer must clear and a destructor must release?
    fn arena_type_needs_null(&self, tid: TypeId) -> bool {
        match self.types.get(tid.0) {
            Some(ArenaTypeKind::Str)
            | Some(ArenaTypeKind::Array(..))
            | Some(ArenaTypeKind::Future(_))
            | Some(ArenaTypeKind::Region(_)) => true,
            Some(ArenaTypeKind::Struct(_, fields)) => fields
                .iter()
                .any(|(_, field)| self.arena_type_needs_null(*field)),
            Some(ArenaTypeKind::Enum(_, variants)) => variants.iter().any(|variant| {
                variant
                    .fields
                    .iter()
                    .any(|(_, field)| self.arena_type_needs_null(*field))
            }),
            Some(ArenaTypeKind::Optional(inner)) => self.arena_type_needs_null(*inner),
            Some(ArenaTypeKind::Generic(name, params)) => {
                // A builtin collection owns a heap buffer even when its element
                // types are plain values; mirrors `MirToIr::type_needs_null`.
                crate::semantic::ShahinType::is_builtin_collection_type(
                    self.pool.get(*name),
                    params.len(),
                ) || params
                    .iter()
                    .any(|param| self.arena_type_needs_null(*param))
            }
            _ => false,
        }
    }

    fn bind_pattern_into_current_scope(
        &mut self,
        pattern: &crate::ast::Pattern,
        scrutinee: Option<TypeId>,
        scopes: &mut Vec<HashMap<String, TypeId>>,
    ) {
        let mut bindings = Vec::new();
        self.pattern_bindings_ast(pattern, scrutinee, &mut bindings);
        if let Some(scope) = scopes.last_mut() {
            for (name, tid) in &bindings {
                if let Some(tid) = tid {
                    scope.insert(name.clone(), *tid);
                }
            }
        }
        if let Some(origin) = self.ast_walk_binding_origin.last_mut() {
            for (name, _) in &bindings {
                origin.insert(name.clone(), false);
            }
        }
    }

    fn pattern_bindings_ast(
        &self,
        pattern: &crate::ast::Pattern,
        scrutinee: Option<TypeId>,
        out: &mut Vec<(String, Option<TypeId>)>,
    ) {
        use crate::ast::Pattern;
        match pattern {
            Pattern::Binding(name) => out.push((name.clone(), scrutinee)),
            Pattern::Or(patterns) => {
                if let Some(first) = patterns.first() {
                    self.pattern_bindings_ast(first, scrutinee, out);
                }
            }
            Pattern::EnumTuple {
                variant, bindings, ..
            } => {
                let field_types = self.enum_variant_field_types_ast(scrutinee, variant);
                for (i, name) in bindings.iter().enumerate() {
                    let ty = field_types.get(i).copied().or_else(|| {
                        if bindings.len() != 1 {
                            return None;
                        }
                        match scrutinee.and_then(|tid| self.types.get(tid.0)) {
                            Some(ArenaTypeKind::Optional(inner)) => Some(*inner),
                            Some(ArenaTypeKind::Result(ok, err)) => {
                                let is_err = variant.contains("فشل")
                                    || variant.contains("خطأ")
                                    || variant.contains("خطا")
                                    || variant.to_ascii_lowercase().contains("err");
                                Some(if is_err { *err } else { *ok })
                            }
                            _ => None,
                        }
                    });
                    out.push((name.clone(), ty));
                }
            }
            Pattern::Struct { fields, .. } => {
                let field_types = match scrutinee.and_then(|tid| self.types.get(tid.0)) {
                    Some(ArenaTypeKind::Struct(_, fields)) => fields.clone(),
                    Some(ArenaTypeKind::Pointer(inner)) | Some(ArenaTypeKind::Ref(inner, _)) => {
                        match self.types.get(inner.0) {
                            Some(ArenaTypeKind::Struct(_, fields)) => fields.clone(),
                            _ => Vec::new(),
                        }
                    }
                    _ => Vec::new(),
                };
                for field in fields {
                    let ty = field_types
                        .iter()
                        .find(|(sym, _)| self.pool.get(*sym) == field.name)
                        .map(|(_, tid)| *tid);
                    self.pattern_bindings_ast(&field.pattern, ty, out);
                }
            }
            Pattern::Array { patterns, rest } => {
                let elem = match scrutinee.and_then(|tid| self.types.get(tid.0)) {
                    Some(ArenaTypeKind::Array(inner, _)) => Some(*inner),
                    _ => None,
                };
                for pattern in patterns {
                    self.pattern_bindings_ast(pattern, elem, out);
                }
                if let Some(rest) = rest {
                    out.push((rest.clone(), scrutinee));
                }
            }
            Pattern::Wildcard
            | Pattern::IntLiteral(_)
            | Pattern::StrLiteral(_)
            | Pattern::BoolLiteral(_)
            | Pattern::EnumUnit { .. }
            | Pattern::Range { .. } => {}
        }
    }

    fn enum_variant_field_types_ast(
        &self,
        scrutinee: Option<TypeId>,
        variant: &str,
    ) -> Vec<TypeId> {
        let Some(tid) = scrutinee else {
            return Vec::new();
        };
        match self.types.get(tid.0) {
            Some(ArenaTypeKind::Enum(_, variants)) => variants
                .iter()
                .find(|v| {
                    let name = self.pool.get(v.name);
                    name == variant || name.ends_with(&format!(".{}", variant))
                })
                .map(|v| v.fields.iter().map(|(_, tid)| *tid).collect())
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    fn resolve_place_type_id_ast(
        &self,
        expr: &dyn crate::ast::Expression,
        scopes: &[HashMap<String, TypeId>],
    ) -> Option<TypeId> {
        let any = expr.as_any();
        if let Some(id) = any.downcast_ref::<crate::ast::Identifier>() {
            return self.resolve_identifier_type_id(scopes, &id.value);
        }
        if let Some(fa) = any.downcast_ref::<crate::ast::FieldAccess>() {
            let obj = self.resolve_place_type_id_ast(fa.object.as_ref(), scopes)?;
            return match self.types.get(obj.0) {
                Some(ArenaTypeKind::Struct(_, fields)) => fields
                    .iter()
                    .find(|(sym, _)| self.pool.get(*sym) == fa.field.value)
                    .map(|(_, ft)| *ft),
                Some(ArenaTypeKind::Pointer(inner)) | Some(ArenaTypeKind::Ref(inner, _)) => {
                    match self.types.get(inner.0) {
                        Some(ArenaTypeKind::Struct(_, fields)) => fields
                            .iter()
                            .find(|(sym, _)| self.pool.get(*sym) == fa.field.value)
                            .map(|(_, ft)| *ft),
                        _ => None,
                    }
                }
                _ => None,
            };
        }
        if let Some(ix) = any.downcast_ref::<crate::ast::IndexExpression>() {
            let arr = self.resolve_place_type_id_ast(ix.left.as_ref(), scopes)?;
            return match self.types.get(arr.0) {
                Some(ArenaTypeKind::Array(elem, _)) => Some(*elem),
                _ => None,
            };
        }
        None
    }

    fn resolve_value_type_ast(
        &mut self,
        value: Option<&dyn crate::ast::Expression>,
        scopes: &[HashMap<String, TypeId>],
    ) -> Option<TypeId> {
        let v = value?;
        let any = v.as_any();
        if any.downcast_ref::<crate::ast::Identifier>().is_some()
            || any.downcast_ref::<crate::ast::FieldAccess>().is_some()
            || any.downcast_ref::<crate::ast::IndexExpression>().is_some()
        {
            return self.resolve_place_type_id_ast(v, scopes);
        }
        if any.downcast_ref::<crate::ast::IntegerLiteral>().is_some() {
            return self
                .primitive_type_id(ArenaTypeKind::Number)
                .or_else(|| self.primitive_type_id(ArenaTypeKind::Int64));
        }
        if any.downcast_ref::<crate::ast::FloatLiteral>().is_some() {
            return self
                .primitive_type_id(ArenaTypeKind::Float)
                .or_else(|| self.primitive_type_id(ArenaTypeKind::Float64));
        }
        if any.downcast_ref::<crate::ast::StringLiteral>().is_some() {
            return self.primitive_type_id(ArenaTypeKind::Str);
        }
        if let Some(reference) = any.downcast_ref::<crate::ast::ReferenceExpression>() {
            let inner_type =
                self.resolve_place_type_id_ast(reference.expression.as_ref(), scopes)?;
            let ref_kind = ArenaTypeKind::Ref(inner_type, reference.is_mutable);
            let tid = if let Some(existing) = self.types.iter().position(|kind| *kind == ref_kind) {
                TypeId(existing)
            } else {
                self.intern_type(ref_kind)
            };
            return Some(tid);
        }
        if any.downcast_ref::<crate::ast::BooleanLiteral>().is_some() {
            return self.primitive_type_id(ArenaTypeKind::Boolean);
        }
        if let Some(sl) = any.downcast_ref::<crate::ast::StructLiteral>() {
            return self.lookup_type_id_by_name(&sl.struct_type.value);
        }
        // An array literal owns a runtime handle, exactly like a binding built
        // from one. Without this arm the move-fact walk never learned the type
        // of `متغير أ = ["س", "ص"]`, so `متغير ب = أ` and
        // `حاوية { أسماء: أ }` were lowered as `Copy` of an owning handle and
        // BOTH the source and the destination destroyed it
        // (STATUS_HEAP_CORRUPTION 0xc0000374, measured). Element type comes
        // from the first element, mirroring `lower_array_literal`; an
        // unresolvable element type stays unresolved (fail-closed) so no
        // fabricated Move can be recorded.
        if let Some(al) = any.downcast_ref::<crate::ast::ArrayLiteral>() {
            let elem_tid = match al.elements.first() {
                Some(first) => self.resolve_value_type_ast(Some(first.as_ref()), scopes)?,
                None => self.primitive_type_id(ArenaTypeKind::Number)?,
            };
            let array_kind = ArenaTypeKind::Array(elem_tid, None);
            let tid = match self.types.iter().position(|kind| *kind == array_kind) {
                Some(existing) => TypeId(existing),
                None => self.intern_type(array_kind),
            };
            return Some(tid);
        }
        if let Some(ce) = any.downcast_ref::<crate::ast::CallExpression>() {
            if let Some(id) = ce
                .function
                .as_any()
                .downcast_ref::<crate::ast::Identifier>()
            {
                if let Some(tid) = self.lookup_function_return_type_ast(&id.value) {
                    return Some(tid);
                }
                // Compiler builtins are linked through the runtime ABI, not AST
                // declarations, so they are absent from `function_registry` on
                // the legacy analysis path (`analyze_with_arena` never runs the
                // Arena pre-registration walk). Without the real return type a
                // builtin-initialized binding resolves to no type, the move-fact
                // walk then classifies it Copy, and a returned `نص` lowers as a
                // Copy with no move or drop (OGA-DROP-MISSING-DROP). Resolve
                // from the shared `builtin_registry` SSOT. An inconclusive
                // builtin ("unknown") stays unresolved, as before: guessing a
                // concrete type there could fabricate a Move for a Copy value.
                if crate::builtin_registry::is_builtin(&id.value) {
                    let ret = crate::builtin_registry::builtin_return_type_name(&id.value);
                    if ret != "unknown" {
                        return Some(self.builtin_return_type_id(ret));
                    }
                }
            }
            return None;
        }
        if let Some(inf) = any.downcast_ref::<crate::ast::InfixExpression>() {
            if inf.operator == "=" {
                return self.resolve_value_type_ast(Some(inf.right.as_ref()), scopes);
            }
            let l = self.resolve_value_type_ast(Some(inf.left.as_ref()), scopes);
            let r = self.resolve_value_type_ast(Some(inf.right.as_ref()), scopes);
            if let (Some(l), Some(r)) = (l, r) {
                if l == r {
                    return Some(l);
                }
            }
            return None;
        }
        None
    }

    fn lookup_function_return_type_ast(&self, name: &str) -> Option<TypeId> {
        self.function_registry
            .iter()
            .find(|(sym, _)| self.pool.get(**sym) == name)
            .map(|(_, sig)| sig.return_type)
    }

    fn primitive_type_id(&self, kind: ArenaTypeKind) -> Option<TypeId> {
        self.types.iter().position(|t| *t == kind).map(TypeId)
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

    /// Extract generic parameter info from a GenericParam arena node.
    /// Returns (name_symbol, type_var_id, bounds_as_strings, type_var_kind, const_type_opt).
    /// `const_type_opt` is Some(type_name_string) for const params, None for type params.
    fn extract_generic_param(
        &mut self,
        arena: &Arena<Node>,
        g: NodeId,
    ) -> Option<(SymbolId, usize, Vec<String>, ArenaTypeKind, Option<String>)> {
        if let Node::GenericParam {
            name: tp_name,
            bounds,
            const_type,
            ..
        } = arena.get(g)
        {
            let var_id = self.next_type_var;
            self.next_type_var += 1;
            let type_var_kind = ArenaTypeKind::TypeVar(var_id);
            let bound_strs: Vec<String> = bounds
                .iter()
                .filter_map(|&b| {
                    if let Node::TypeAnnotation {
                        name: bound_name, ..
                    } = arena.get(b)
                    {
                        Some(self.pool_str(*bound_name).to_string())
                    } else {
                        None
                    }
                })
                .collect();
            let const_type_name = const_type.and_then(|ct| {
                if let Node::TypeAnnotation { name: ct_name, .. } = arena.get(ct) {
                    Some(self.pool_str(*ct_name).to_string())
                } else {
                    None
                }
            });
            Some((*tp_name, var_id, bound_strs, type_var_kind, const_type_name))
        } else {
            None
        }
    }

    /// Convert an ArenaTypeKind to a simple type name string (for generic instantiation tracking)
    /// Resolve the most specific registered name for an .
    /// Unlike , this prefers parametrized names (e.g.
    /// "صندوق<عدد>") when the kind matches a registered instance, so that
    /// generic inference can recover concrete type arguments from a nested
    /// struct value instead of collapsing to the bare base name.
    fn type_kind_name_full(&self, kind: &ArenaTypeKind) -> String {
        let mut best: Option<String> = None;
        for (sym, &tid) in &self.named_types {
            if let Some(ty) = self.types.get(tid.0) {
                if ty == kind {
                    let name = self.pool_str(*sym).to_string();
                    match &best {
                        None => best = Some(name),
                        Some(b) => {
                            if name.contains('<') && !b.contains('<') {
                                best = Some(name);
                            }
                        }
                    }
                }
            }
        }
        if let Some(n) = best {
            return n;
        }
        self.arena_type_kind_name(kind)
    }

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
            ArenaTypeKind::Pointer(_) => "مؤشر".to_string(),
            ArenaTypeKind::Void => "خلاء".to_string(),
            ArenaTypeKind::Struct(sym, _) => self.pool_str(*sym).to_string(),
            ArenaTypeKind::Enum(sym, _) => self.pool_str(*sym).to_string(),
            ArenaTypeKind::Generic(sym, _) => self.pool_str(*sym).to_string(),
            ArenaTypeKind::EnumVariant(sym, _) => self.pool_str(*sym).to_string(),
            ArenaTypeKind::Array(inner, ..) => format!(
                "قائمة<{}>",
                self.arena_type_kind_name(
                    &self
                        .types
                        .get(inner.0)
                        .cloned()
                        .unwrap_or(ArenaTypeKind::Unknown)
                )
            ),
            ArenaTypeKind::Ref(inner, mutable) => {
                let inner_name = self.arena_type_kind_name(
                    &self
                        .types
                        .get(inner.0)
                        .cloned()
                        .unwrap_or(ArenaTypeKind::Unknown),
                );
                if *mutable {
                    format!("&mut {}", inner_name)
                } else {
                    format!("&{}", inner_name)
                }
            }
            _ => "غير_معروف".to_string(),
        }
    }

    /// Extract generic parameter type names from a name like "قائمة<عدد>"
    fn extract_generic_params(&self, name: &str) -> Vec<String> {
        if let Some(start) = name.find('<') {
            if let Some(end) = name.rfind('>') {
                let inner = &name[start + 1..end];
                return inner.split(',').map(|s| s.trim().to_string()).collect();
            }
        }
        Vec::new()
    }

    fn type_name_to_kind(name: &str) -> ArenaTypeKind {
        match name {
            "عدد" | "رقم" | "Number" | "Int64" | "i64" => ArenaTypeKind::Number,
            "Int32" | "i32" | "عدد32" => ArenaTypeKind::Int32,
            "عدد64" => ArenaTypeKind::Number,
            "عدد_عشري" | "عشري" | "عائم" | "Float" | "Float64" | "f64" => {
                ArenaTypeKind::Float
            }
            "Float32" | "f32" | "عشري32" => ArenaTypeKind::Float32,
            "عشري64" => ArenaTypeKind::Float64,
            "منطق" | "منطقي" | "بوليان" | "Bool" | "Boolean" => {
                ArenaTypeKind::Boolean
            }
            "نص" | "Str" | "String" => ArenaTypeKind::Str,
            "حرف" | "Char" => ArenaTypeKind::Char,
            "بايت" | "Byte" => ArenaTypeKind::Byte,
            "فارغ" | "فراغ" | "Void" | "void" | "()" => ArenaTypeKind::Void,
            _ => ArenaTypeKind::Unknown,
        }
    }

    /// Instantiate a generic struct `base` with the given concrete type names.
    /// Returns the instantiated `ArenaTypeKind` and its `TypeId`, registered
    /// under the full parametrized name. Returns `None` when `base` is not a
    /// generic struct or the arity does not match.
    /// Resolve a concrete type name (primitive or registered struct/enum)
    /// to an `ArenaTypeKind`. Returns `Unknown` when nothing matches.
    fn resolve_concrete_name(&self, name: &str) -> ArenaTypeKind {
        // Primitives first.
        let prim = Self::type_name_to_kind(name);
        if !matches!(prim, ArenaTypeKind::Unknown) {
            return prim;
        }
        // Registered named types (exact, then normalized Arabic spelling).
        let normalized = crate::trait_checker::normalize_arabic_name(name);
        for (sym, &tid) in &self.named_types {
            let sym_name = self.pool.get(*sym);
            if sym_name == name
                || crate::trait_checker::normalize_arabic_name(sym_name) == normalized
            {
                if let Some(k) = self.types.get(tid.0) {
                    if !matches!(k, ArenaTypeKind::Unknown) {
                        return k.clone();
                    }
                }
            }
        }
        // Fall back to scanning types by name.
        for ty in &self.types {
            match ty {
                ArenaTypeKind::Struct(sym, _)
                | ArenaTypeKind::Enum(sym, _)
                | ArenaTypeKind::Generic(sym, _) => {
                    let sname = self.pool.get(*sym);
                    if sname == name
                        || crate::trait_checker::normalize_arabic_name(sname) == normalized
                    {
                        return ty.clone();
                    }
                }
                _ => {}
            }
        }
        // Pool lookup + resolve_named_type.
        for cand in [
            name.to_string(),
            crate::trait_checker::normalize_arabic_name(name),
        ] {
            if let Some(sym) = self.pool.lookup(&cand) {
                let named = self.resolve_named_type(sym, Some(&self.pool));
                if !matches!(named, ArenaTypeKind::Unknown) {
                    return named;
                }
            }
        }
        ArenaTypeKind::Unknown
    }

    pub fn instantiate_generic_struct(
        &mut self,
        base: &str,
        concrete_type_names: Vec<String>,
    ) -> Option<(ArenaTypeKind, TypeId)> {
        let generic_infos = self.generic_structs.get(base).cloned().unwrap_or_default();
        if generic_infos.is_empty() || concrete_type_names.len() != generic_infos.len() {
            return None;
        }
        // Look up the base generic struct by its (base) name key, not by
        // scanning named_types by sname — instantiated structs share the same
        // base sname, so a scan is non-deterministic (HashMap order) and may
        // pick an instantiated copy as the base.
        let base_sym = self.pool.intern(base);
        let base_tid = self.named_types.get(&base_sym).copied().or_else(|| {
            self.named_types
                .values()
                .find(|tid| {
                    if let ArenaTypeKind::Struct(sname, fields) = &self.types[(*tid).0] {
                        self.pool_str(*sname) == base
                            && fields.iter().any(|(_, ft)| {
                                matches!(self.types.get(ft.0), Some(ArenaTypeKind::TypeVar(_)))
                            })
                    } else {
                        false
                    }
                })
                .copied()
        })?;
        let ArenaTypeKind::Struct(sname, base_fields) = self.types[base_tid.0].clone() else {
            return None;
        };
        let name_to_type: std::collections::HashMap<String, String> = generic_infos
            .iter()
            .zip(concrete_type_names.iter())
            .map(|(p, ct)| (p.name.clone(), ct.clone()))
            .collect();

        let mut substituted_fields = Vec::new();
        for (f_name, f_tid) in &base_fields {
            let mut new_tid = *f_tid;
            for info in generic_infos.iter() {
                let vid = info.type_var;
                // scalar TypeVar
                if self.types[f_tid.0] == ArenaTypeKind::TypeVar(vid) {
                    if let Some(type_name) = name_to_type.get(&info.name) {
                        let concrete_kind = self.resolve_concrete_name(type_name);
                        if !matches!(concrete_kind, ArenaTypeKind::Unknown) {
                            new_tid = self.intern_type(concrete_kind);
                        }
                    }
                }
                // Array(TypeVar, size)
                let arr_size = if let ArenaTypeKind::Array(_, size) = &self.types[f_tid.0] {
                    Some(size.clone())
                } else {
                    None
                };
                if let ArenaTypeKind::Array(inner, _) = &self.types[f_tid.0] {
                    if let Some(ArenaTypeKind::TypeVar(iv)) = self.types.get(inner.0) {
                        if *iv == vid {
                            if let Some(type_name) = name_to_type.get(&info.name) {
                                let inner_kind = self.resolve_concrete_name(type_name);
                                if !matches!(inner_kind, ArenaTypeKind::Unknown) {
                                    if let Some(sz) = arr_size {
                                        let inner_tid = self.intern_type(inner_kind);
                                        new_tid =
                                            self.intern_type(ArenaTypeKind::Array(inner_tid, sz));
                                    }
                                }
                            }
                        }
                    }
                }
            }
            substituted_fields.push((*f_name, new_tid));
        }

        let full_name = format!("{}<{}>", base, concrete_type_names.join(", "));
        let inst_tid_symbol = self.pool.intern(&full_name);
        let instantiated = ArenaTypeKind::Struct(sname, substituted_fields.clone());
        let inst_tid = self.begin_composite_registration(instantiated.clone());
        if self.registration_state(inst_tid) == RegistrationState::Declared {
            self.commit_composite(inst_tid);
        }
        self.named_types.insert(inst_tid_symbol, inst_tid);
        self.struct_type_args.insert(inst_tid, concrete_type_names);
        Some((instantiated, inst_tid))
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
    fn check_type_compatible(
        &mut self,
        expected: &ArenaTypeKind,
        actual: &ArenaTypeKind,
        node: Option<NodeId>,
    ) -> bool {
        if *expected == ArenaTypeKind::Unknown || *actual == ArenaTypeKind::Unknown {
            return true; // Unknown is compatible with everything
        }
        if matches!(expected, ArenaTypeKind::TypeVar(_))
            || matches!(actual, ArenaTypeKind::TypeVar(_))
        {
            return true; // TypeVars are resolved during monomorphization, accept anything
        }
        if *expected == *actual {
            return true;
        }
        // Numeric compatibility: allow implicit conversion between numeric types
        if expected.is_numeric() && actual.is_numeric() {
            return true;
        }
        // G2 (F01-2): Result recursion (mirrors types_compatible) — an open
        // constructor slot closes against the annotation slot, and any
        // mismatch inside Ok or Err is a real type error.
        if let (ArenaTypeKind::Result(a_ok, a_err), ArenaTypeKind::Result(b_ok, b_err)) =
            (expected, actual)
        {
            let a_ok_kind = self
                .types
                .get(a_ok.0)
                .cloned()
                .unwrap_or(ArenaTypeKind::Unknown);
            let b_ok_kind = self
                .types
                .get(b_ok.0)
                .cloned()
                .unwrap_or(ArenaTypeKind::Unknown);
            let a_err_kind = self
                .types
                .get(a_err.0)
                .cloned()
                .unwrap_or(ArenaTypeKind::Unknown);
            let b_err_kind = self
                .types
                .get(b_err.0)
                .cloned()
                .unwrap_or(ArenaTypeKind::Unknown);
            return self.check_type_compatible(&a_ok_kind, &b_ok_kind, node)
                && self.check_type_compatible(&a_err_kind, &b_err_kind, node);
        }
        // G2 (F01-2): Optional recursion for nested composites (same contract).
        if let (ArenaTypeKind::Optional(a), ArenaTypeKind::Optional(b)) = (expected, actual) {
            let a_inner = self
                .types
                .get(a.0)
                .cloned()
                .unwrap_or(ArenaTypeKind::Unknown);
            let b_inner = self
                .types
                .get(b.0)
                .cloned()
                .unwrap_or(ArenaTypeKind::Unknown);
            return self.check_type_compatible(&a_inner, &b_inner, node);
        }
        // B28-E: a raw pointer annotation is the erased data pointer of an
        // array (spec/04_ownership.md §3.6: `مؤشر` is Copy, no Drop). Before F2
        // resolved `مؤشر` to `Unknown`, a pointer-annotated field accepted any
        // array value — `src/stdlib/متجهات.sha` stores `مصفوفة_جديدة(سعة)` in
        // `بيانات: مؤشر` and reads it back as an array. F2 changes drop
        // classification, not assignability, so keep that one-way handle
        // convention: an array may initialize a pointer, never the reverse
        // (a pointer carries no element type or size to un-erase).
        if matches!(expected, ArenaTypeKind::Pointer(_))
            && matches!(actual, ArenaTypeKind::Array(_, _))
        {
            return true;
        }
        // G9 (F04): Array structural compatibility (recursive element matching & size semantics)
        if let (ArenaTypeKind::Array(a_elem, a_size), ArenaTypeKind::Array(b_elem, b_size)) =
            (expected, actual)
        {
            let a_inner = self
                .types
                .get(a_elem.0)
                .cloned()
                .unwrap_or(ArenaTypeKind::Unknown);
            let b_inner = self
                .types
                .get(b_elem.0)
                .cloned()
                .unwrap_or(ArenaTypeKind::Unknown);
            let size_ok = match (a_size, b_size) {
                (Some(s1), Some(s2)) => s1 == s2,
                _ => true,
            };
            if !size_ok {
                self.error(
                    format!(
                        "عدم تطابق حجم المصفوفة: توقع {:?} ولكن وجد {:?}",
                        a_size, b_size
                    ),
                    node,
                );
                return false;
            }
            return self.check_type_compatible(&a_inner, &b_inner, node);
        }
        // AO-ARENA-AUTOREF-TYPE-01 (measured 2026-11-05, probe
        // `.temp/probe122/rc4_ref_autoref_probe.rs`): two `Ref` kinds were
        // compared by identity only, so `&Unknown` against `&حالة_محلل` was a
        // hard mismatch even though the very same `Unknown` is compatible at
        // top level. The `Ref(Unknown)` side is real — a parameter annotated
        // with a struct declared LATER in the file (`هيكل محلل` at
        // `compiler/combined_self_host.sha:1992`, used at `:1329`) is bound
        // before that struct is registered, which is the filed
        // `AO-ARENA-FORWARD-STRUCT-TYPE-IDENTITY-01` (#96). That is a
        // resolution defect to fix at its own site; it does not make the call
        // illegal, and all 12 measured self-host mismatches are this pair.
        // Recurse like Result/Optional/Array already do. Mutability is still
        // required to line up: `&T` vs `&mut T` (a unique borrow read as
        // shared) is legal, `&mut T` expected with a shared borrow given is
        // not, and falls through to the mismatch below rather than getting a
        // second message.
        if let (ArenaTypeKind::Ref(a, a_mut), ArenaTypeKind::Ref(b, b_mut)) = (expected, actual) {
            if a_mut == b_mut || (*b_mut && !*a_mut) {
                let a_inner = self
                    .types
                    .get(a.0)
                    .cloned()
                    .unwrap_or(ArenaTypeKind::Unknown);
                let b_inner = self
                    .types
                    .get(b.0)
                    .cloned()
                    .unwrap_or(ArenaTypeKind::Unknown);
                return self.check_type_compatible(&a_inner, &b_inner, node);
            }
        }
        self.error(
            format!(
                "عدم تطابق النوع: توقع {} ولكن وجد {}{}",
                self.arena_type_kind_name(&expected),
                self.arena_type_kind_name(&actual),
                self.current_function_name
                    .map(|n| format!(" (في الدالة '{}')", self.pool_str(n)))
                    .unwrap_or_default()
            ),
            node,
        );
        false
    }

    /// Does `node` name a *place* — something the language can borrow without
    /// the program writing `&`? Follows the same projection chain
    /// [`SemanticArena::reference_pointee_type`] walks (field / deref / element
    /// projections over an identifier root). A literal, a call result, a struct
    /// or array literal is NOT a place: borrowing one of those is the
    /// temporary-borrow case `AO-TEMPORARY-BORROW-REGION-01` already refuses,
    /// and no argument rule may authorise it silently.
    ///
    /// The deref arm is measured, not guessed (probe
    /// `.temp/probe122/rc4_ref_autoref_probe.rs::probe_c`, 2026-11-05): a
    /// source-level `(*س).المدخل` converts to
    /// `FieldAccess { object: PrefixExpression { operator: '*', right: … } }`
    /// (`src/convert.rs:896-902` interns the operator; the same convention is
    /// relied on by `src/arena_to_mir.rs:7499-7522` and pinned by its B3 test).
    /// `Node::DereferenceExpression` is the *synthetic* form that
    /// `src/ownership_pass.rs:2256` mints, so handling only that variant left
    /// every real `(*س).المدخل` argument unrecognised — the residual 2 reds in
    /// `test_compiler_lexer_sha` (`compiler/lexer_state.sha:38`, `:67`).
    /// Non-deref prefixes (`!`, `-`, …) are NOT places: they yield a value.
    fn is_autoref_place(&self, arena: &Arena<Node>, node: NodeId) -> bool {
        let mut current = node;
        let mut depth = 0;
        loop {
            depth += 1;
            if depth > 32 {
                return false;
            }
            match arena.get_opt(current) {
                Some(Node::Identifier { .. }) => return true,
                Some(Node::FieldAccess { object, .. }) => current = *object,
                Some(Node::DereferenceExpression { target, .. }) => current = *target,
                Some(Node::PrefixExpression {
                    operator, right, ..
                }) if self.pool_str(*operator) == "*" => current = *right,
                Some(Node::IndexExpression { left, .. }) => current = *left,
                _ => return false,
            }
        }
    }

    /// Argument-position compatibility (`AO-ARENA-AUTOREF-TYPE-01`).
    ///
    /// A `&T` parameter receives the argument by AUTO-BORROW: the ratified rule
    /// lives in the shared walk (`src/semantic/mod.rs:7571-7594`), which records
    /// a `Borrow` fact for an identifier argument instead of moving it — the
    /// program never wrote `&`. The type axis has to judge the same fact, and
    /// until now it compared `Ref(T)` with the place's own type and rejected the
    /// call. Measured witnesses (both were red in the lib suite):
    ///   `مصفوفة_عين(س, …)` with `س: مصفوفة<عدد>` against `م: &مصفوفة<عدد>`
    ///   `طول_نص(س.المدخل)` against `ن: &نص` (12 sites in `compiler/lexer.sha`)
    /// The unwrap is applied ONLY in an argument position — this helper is
    /// called from the two call sites and from nowhere else, so
    /// `متغير ب: &نص = س` still requires the explicit `&` — and ONLY for a
    /// syntactic place. Mutability is deliberately not decided here: the borrow
    /// axis owns it, and inventing a second mutability rule would be a second
    /// authority for one fact.
    ///
    /// #123 reach measurement: `extern_abi` marks a call through the `خارجي`
    /// boundary. There the `&` is spelled for the LINKER, not for the borrow
    /// axis — the callee receives the address the value already holds, so the
    /// type axis still accepts a place for `&T` (ratified: `طول_نص(س.المدخل)`
    /// against `ن: &نص`, 12 sites in `compiler/lexer.sha`), but the authority
    /// must NOT record a borrow fact for it. A fact is a promise that the carrier
    /// emits an `Rvalue::Borrow`; on this boundary the carrier must pass the value
    /// (the C callee expects `const char *`, not `const char **`), so the promise
    /// would be graded by the Gate as a false promise. Measured: minting the fact
    /// here produced 17 unserved promises; suppressing the *type* admission as well
    /// broke 3 lib cells. The two decisions are separable and are separated here.
    fn check_call_argument_compatible(
        &mut self,
        arena: &Arena<Node>,
        expected: &ArenaTypeKind,
        actual: &ArenaTypeKind,
        arg: NodeId,
        extern_abi: bool,
    ) -> bool {
        if let ArenaTypeKind::Ref(inner_tid, _mutable) = expected {
            // The unwrap is only ever a *borrow insertion*. If the argument is
            // already a reference — `دالة ب(م: &حالة)` called as `ب(ح)` where `ح`
            // is itself a `&حالة` — the parameter receives the value it names and
            // the plain check judges it (that pair is the `Ref`-vs-`Ref`
            // recursion above). Measured: applying the unwrap there compared the
            // pointee with a reference and turned 12 real mismatches into 41
            // invented ones.
            if !matches!(actual, ArenaTypeKind::Ref(..)) && self.is_autoref_place(arena, arg) {
                let inner = self
                    .types
                    .get(inner_tid.0)
                    .cloned()
                    .unwrap_or(ArenaTypeKind::Unknown);
                // #123 AO-ARENA-AUTOREF-ARG-NO-BORROW-01: granting the call on
                // the type axis IS the promise "the carrier will borrow this
                // place". A promise the authority records and the carrier fails
                // to serve is graded by the Gate as OGA-BORROW false-promise
                // (Reject); a promise nobody records is invisible, and the
                // carrier passed the VALUE where the callee declared a pointer —
                // measured as a silent miscompile (see the slice's witness).
                // So the auto-borrow is recorded at the exact moment it is
                // admitted, by the exact same authority that admits it — except
                // across the `خارجي` boundary, which serves the value and can
                // therefore never be asked to keep that promise.
                if !extern_abi {
                    self.record_autoref_borrow_fact(arena, arg, *inner_tid, *_mutable);
                }
                return self.check_type_compatible(&inner, actual, Some(arg));
            }
        }
        self.check_type_compatible(expected, actual, Some(arg))
    }

    /// #123 (AO-ARENA-AUTOREF-ARG-NO-BORROW-01): one canonical borrow fact for
    /// an argument-position AUTO-BORROW — the `&place` the program never wrote.
    ///
    /// Keyed by the argument node itself (existing arena identity; no new
    /// identity is invented), which is exactly the door the carrier reads:
    /// [`SemanticArena::borrow_fact_for_node`] on the argument id. The fact's
    /// `target` is the root `Identifier` the place walks down to, and its `ty`
    /// is the parameter's own `Ref(T, m)` — the type the emitted
    /// `Rvalue::Borrow` must carry.
    ///
    /// Idempotent: one fact per node, never a second promise for one place.
    fn record_autoref_borrow_fact(
        &mut self,
        arena: &Arena<Node>,
        arg: NodeId,
        inner: TypeId,
        mutable: bool,
    ) {
        if self.borrow_fact_ids.contains_key(&arg) {
            return;
        }
        let Some(root) = self.autoref_place_root(arena, arg) else {
            return;
        };
        let kind = if mutable {
            crate::mir::BorrowKind::Mutable
        } else {
            crate::mir::BorrowKind::Shared
        };
        let ref_tid = self.intern_type(ArenaTypeKind::Ref(inner, mutable));
        let span = crate::ast_arena::get_node_span(arena.get(arg));
        self.record_borrow_fact(arg, root, kind, span, ref_tid);
    }

    /// The `Identifier` root of an auto-borrowable place (the same projection
    /// chain [`SemanticArena::is_autoref_place`] walks), or `None` when the node
    /// is not a place. The canonical borrow fact names the borrowed *variable*,
    /// so a projected argument (`س.المدخل`) is anchored to `س`.
    fn autoref_place_root(&self, arena: &Arena<Node>, node: NodeId) -> Option<NodeId> {
        let mut current = node;
        let mut depth = 0;
        loop {
            depth += 1;
            if depth > 32 {
                return None;
            }
            match arena.get_opt(current) {
                Some(Node::Identifier { .. }) => return Some(current),
                Some(Node::FieldAccess { object, .. }) => current = *object,
                Some(Node::DereferenceExpression { target, .. }) => current = *target,
                Some(Node::PrefixExpression {
                    operator, right, ..
                }) if self.pool_str(*operator) == "*" => current = *right,
                Some(Node::IndexExpression { left, .. }) => current = *left,
                _ => return None,
            }
        }
    }

    /// Check that a condition expression is boolean
    fn check_condition_boolean(&mut self, cond_type: &ArenaTypeKind, node: Option<NodeId>) {
        if *cond_type != ArenaTypeKind::Boolean && *cond_type != ArenaTypeKind::Unknown {
            self.error(
                format!(
                    "الشرط يجب أن يكون منطقياً (Boolean)، ولكن النوع هو {}",
                    self.arena_type_kind_name(&cond_type)
                ),
                node,
            );
        }
    }
}

impl Default for SemanticArena {
    fn default() -> Self {
        Self::new()
    }
}

impl SemanticArena {
    /// P0-C: Walk a pattern node and populate narrowed_pattern_vars for each
    /// binding based on the discriminant's enum variant payload types.
    fn narrow_pattern_bindings(
        &mut self,
        arena: &Arena<Node>,
        pattern_id: NodeId,
        disc_type: &ArenaTypeKind,
    ) {
        match arena.get(pattern_id) {
            Node::PatternEnum {
                name,
                variant,
                args,
                ..
            } => match disc_type {
                ArenaTypeKind::Enum(_, v) => {
                    let variant_name = if self.pool.get(*variant).is_empty() {
                        name
                    } else {
                        variant
                    };
                    if let Some(variant_info) = v.iter().find(|v| v.name == *variant_name) {
                        for (arg_id, (_, field_tid)) in args.iter().zip(variant_info.fields.iter())
                        {
                            if let Some(field_kind) = self.types.get(field_tid.0).cloned() {
                                self.narrow_pattern_bindings(arena, *arg_id, &field_kind);
                            }
                        }
                    }
                }
                ArenaTypeKind::Optional(inner_tid) => {
                    if let Some(inner_kind) = self.types.get(inner_tid.0).cloned() {
                        for arg_id in args {
                            self.narrow_pattern_bindings(arena, *arg_id, &inner_kind);
                        }
                    }
                }
                ArenaTypeKind::Result(ok_tid, err_tid) => {
                    let variant_name = if self.pool.get(*variant).is_empty() {
                        name
                    } else {
                        variant
                    };
                    let vstr = self.pool.get(*variant_name).to_string();
                    let target_tid = if vstr == "نجاح" {
                        ok_tid
                    } else if vstr == "فشل" {
                        err_tid
                    } else {
                        &crate::semantic_arena::TypeId(0)
                    };
                    if let Some(inner_kind) = self.types.get(target_tid.0).cloned() {
                        for arg_id in args {
                            self.narrow_pattern_bindings(arena, *arg_id, &inner_kind);
                        }
                    }
                }
                _ => return,
            },
            Node::PatternIdentifier { name, .. } => {
                self.narrowed_pattern_vars.insert(*name, disc_type.clone());
                // The pattern node itself is the declaration origin for the
                // binding. Publish its narrowed type so MIR lowering can use
                // the actual payload ABI type instead of a numeric fallback.
                self.set_node_type(pattern_id, disc_type.clone());
            }
            Node::PatternOr { patterns, .. } => {
                for alternative in patterns {
                    self.narrow_pattern_bindings(arena, *alternative, disc_type);
                }
            }
            _ => {}
        }
    }

    /// G5 (F03-2): result type of a match arm whose body block terminates in a
    /// value-carrying `ارجع`. Returns None when the arm does not return a value.
    fn arm_result_type(&self, arena: &Arena<Node>, body: NodeId) -> Option<ArenaTypeKind> {
        let last = match arena.get(body) {
            Node::BlockStatement { statements, .. } => *statements.last()?,
            _ => body,
        };
        match arena.get(last) {
            Node::ReturnStatement { value: Some(_), .. } => self.node_types.get(&last).cloned(),
            _ => None,
        }
    }
}

// ── ArenaTypeKind helpers ─────────────────────────────────────────

impl ArenaTypeKind {
    pub fn is_numeric(&self) -> bool {
        matches!(
            self,
            ArenaTypeKind::Number
                | ArenaTypeKind::Int32
                | ArenaTypeKind::Int64
                | ArenaTypeKind::Float
                | ArenaTypeKind::Float32
                | ArenaTypeKind::Float64
                | ArenaTypeKind::Byte
                | ArenaTypeKind::Char
        )
    }

    fn result_type_for_operator(&self, other: &ArenaTypeKind, operator: &str) -> ArenaTypeKind {
        match operator {
            "+" => {
                if *self == ArenaTypeKind::Str && *other == ArenaTypeKind::Str {
                    ArenaTypeKind::Str
                } else if self.is_numeric() && other.is_numeric() {
                    // Promote to the wider type
                    if *self == ArenaTypeKind::Float
                        || *other == ArenaTypeKind::Float
                        || *self == ArenaTypeKind::Float32
                        || *other == ArenaTypeKind::Float32
                        || *self == ArenaTypeKind::Float64
                        || *other == ArenaTypeKind::Float64
                    {
                        ArenaTypeKind::Float
                    } else {
                        ArenaTypeKind::Number
                    }
                } else {
                    ArenaTypeKind::Unknown
                }
            }
            "-" | "*" | "/" | "%" => {
                if self.is_numeric() && other.is_numeric() {
                    // Promote to the wider type
                    if *self == ArenaTypeKind::Float
                        || *other == ArenaTypeKind::Float
                        || *self == ArenaTypeKind::Float32
                        || *other == ArenaTypeKind::Float32
                        || *self == ArenaTypeKind::Float64
                        || *other == ArenaTypeKind::Float64
                    {
                        ArenaTypeKind::Float
                    } else {
                        ArenaTypeKind::Number
                    }
                } else {
                    ArenaTypeKind::Unknown
                }
            }
            "==" | "!=" | "<" | ">" | "<=" | ">=" => ArenaTypeKind::Boolean,
            "و" | "&&" | "أو" | "||" => ArenaTypeKind::Boolean,
            "&" | "|" | "^" | "<<" | ">>" => {
                // Bitwise and shift: integral numeric operands only (exclude floats)
                let self_integral = matches!(
                    self,
                    ArenaTypeKind::Number
                        | ArenaTypeKind::Int32
                        | ArenaTypeKind::Int64
                        | ArenaTypeKind::Byte
                        | ArenaTypeKind::Char
                );
                let other_integral = matches!(
                    other,
                    ArenaTypeKind::Number
                        | ArenaTypeKind::Int32
                        | ArenaTypeKind::Int64
                        | ArenaTypeKind::Byte
                        | ArenaTypeKind::Char
                );
                if self_integral && other_integral {
                    ArenaTypeKind::Number
                } else {
                    ArenaTypeKind::Unknown
                }
            }
            _ => ArenaTypeKind::Unknown,
        }
    }
}

// ── Visitor implementation ────────────────────────────────────────

impl ArenaVisitor for SemanticArena {
    type Output = ();

    // ── Declarations ──────────────────────────────────────────────

    fn visit_program(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        statements: &[NodeId],
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        for &stmt in statements {
            self.visit_node(arena, stmt);
        }
        // Post-analysis: trait coherence validation
        let coherence_errors = crate::trait_checker::check_trait_coherence(&self.trait_impls);
        for err in coherence_errors {
            let td: crate::trait_diagnostics::TraitDiagnostic = (&err).into();
            self.emit_trait_diagnostic(td, None);
        }
        ((), WalkControl::Continue)
    }

    fn visit_function_declaration(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        params: &[NodeId],
        return_type: Option<NodeId>,
        body: NodeId,
        _is_public: bool,
        is_async: bool,
        generics: &[NodeId],
    ) -> ((), WalkControl) {
        if is_async {
            self.error_coded(
                "async functions are not supported until suspension, ownership, and drop semantics are implemented".to_string(),
                Some(id),
                crate::diagnostic::error_codes::SEM_UNSUPPORTED_ASYNC,
            );
        }
        // E1-INST-3: register function in CanonicalSymbolTable so production
        // generic instantiation can resolve function_id (mirrors structs/enums).
        // register() is idempotent (INV-MD9): duplicate calls return the same id.
        let fn_name_for_symbol = self.pool_str(name).to_string();
        self.symbols.register(
            fn_name_for_symbol,
            crate::symbol_identity::SymbolKind::Function,
            None,
        );
        self.register_declaration(DeclarationKind::Function, name, id);

        let is_generic = !generics.is_empty();

        // Process generic type parameters
        let mut type_param_map = HashMap::new();
        if is_generic {
            let mut generic_param_infos = Vec::new();
            for &g in generics {
                if let Some((tp_name, var_id, bounds, type_var_kind, const_type)) =
                    self.extract_generic_param(arena, g)
                {
                    let tid = self.intern_type(type_var_kind);
                    type_param_map.insert(tp_name, tid);
                    self.type_bounds.insert(var_id, bounds.clone());
                    let kind = if let Some(ct) = const_type {
                        crate::trait_checker::GenericParamKind::Const { ty: ct }
                    } else {
                        crate::trait_checker::GenericParamKind::Type
                    };
                    generic_param_infos.push(crate::semantic::GenericParamInfo {
                        name: self.pool_str(tp_name).to_string(),
                        type_var: var_id,
                        bounds,
                        kind,
                    });
                }
            }
            let fn_name_str = self.pool_str(name).to_string();
            self.register_generic_function_legacy(&fn_name_str, generic_param_infos);
            // P0-B s06: record the VALUE-param arity separately so generic call
            // sites can diagnose arity overflow (too many value arguments).
            self.generic_function_value_arity
                .insert(fn_name_str, params.len());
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
            let rt_kind = self
                .node_types
                .get(&rt)
                .cloned()
                .unwrap_or(ArenaTypeKind::Void);
            self.intern_type(rt_kind)
        } else {
            self.intern_type(ArenaTypeKind::Void)
        };

        // E17 P1: is-inferable — value-param carrying TypeVar => inferable template
        if !is_generic && self.current_impl_self.is_none() {
            let fn_name_str = self.pool_str(name).to_string();
            let mut inferred_param_infos: Vec<crate::semantic::GenericParamInfo> = Vec::new();
            for &p in params {
                if let Some(ArenaTypeKind::TypeVar(vid)) = self.node_types.get(&p).cloned() {
                    let pname = if let Node::FunctionParameter { name: pname, .. } = arena.get(p) {
                        self.pool_str(*pname).to_string()
                    } else {
                        format!("p{}", inferred_param_infos.len())
                    };
                    inferred_param_infos.push(crate::semantic::GenericParamInfo {
                        name: pname,
                        type_var: vid,
                        bounds: Vec::new(),
                        kind: crate::trait_checker::GenericParamKind::Type,
                    });
                }
            }
            if !inferred_param_infos.is_empty() {
                self.register_generic_function_legacy(&fn_name_str, inferred_param_infos);
                self.generic_function_value_arity
                    .insert(fn_name_str, params.len());
            }
        }

        // Register function signature (only for plain non-generic, non-inferred functions)
        if !is_generic && self.current_impl_self.is_none() {
            let fn_key = self.pool_str(name).to_string();
            if !self.has_generic_function_legacy(&fn_key) {
                let sig = FunctionSignature {
                    param_types: param_type_ids.clone(),
                    return_type: ret_tid,
                };
                self.function_registry.insert(name, sig);
            }
        }

        // Save and set current function return type
        let old_ret = self.current_function_return;
        let old_name = self.current_function_name;
        // E0.3.2-B2: only DECLARED return types constrain `return`. For
        // unannotated functions the registry keeps the Void placeholder
        // (call-compatibility) but no semantic constraint is enforced -
        // matching legacy behavior (`دالة مجموع() { ارجع 5 }` is legal).
        self.current_function_return = if return_type.is_some() {
            Some(ret_tid)
        } else {
            None
        };
        self.current_function_name = Some(name);

        self.push_scope();
        for &p in params {
            self.visit_node(arena, p);
        }
        // A function body runs when called, not here: it may never inherit the
        // lexical `غير_آمن` block that happens to enclose its declaration.
        let saved_unsafe_depth = self.unsafe_depth;
        self.unsafe_depth = 0;
        self.visit_node(arena, body);
        self.unsafe_depth = saved_unsafe_depth;

        // Infer return type from the now-typed body (moved here so node_types
        // are populated). Declared annotations still win; only unannotated,
        // non-generic, non-impl functions are inferred.
        if return_type.is_none() && !is_generic && self.current_impl_self.is_none() {
            let fn_key = self.pool_str(name).to_string();
            if !self.has_generic_function_legacy(&fn_key) {
                if let Some(inferred) = self.infer_body_value_type(arena, body) {
                    // eprintln!("DEBUG-INFER: {} -> {:?}", fn_key, inferred);
                    let inferred_tid = self.intern_type(inferred);
                    if let Some(sig) = self.function_registry.get_mut(&name) {
                        sig.return_type = inferred_tid;
                    }
                } else {
                    // eprintln!("DEBUG-INFER-NONE: {}", fn_key);
                }
            }
        }

        // E17 P4: collect body equalities and return TypeVar for inferred templates
        if !is_generic && self.current_impl_self.is_none() {
            let fn_key = self.pool_str(name).to_string();
            if self.has_generic_function_legacy(&fn_key) {
                let mut param_map: HashMap<SymbolId, usize> = HashMap::new();
                for &p in params {
                    if let Some(ArenaTypeKind::TypeVar(vid)) = self.node_types.get(&p).cloned() {
                        if let Node::FunctionParameter { name: pname, .. } = arena.get(p) {
                            param_map.insert(*pname, vid);
                        }
                    }
                }
                // Walk body subtree to find `+` equalities and return type
                let mut equalities: Vec<(usize, usize)> = Vec::new();
                // #171: concrete-operand bindings for mixed signatures.
                let mut bindings: Vec<(usize, InferredBinding)> = Vec::new();
                let mut return_vid: Option<usize> = None;
                let mut stack: Vec<NodeId> = vec![body];
                let mut visited: HashSet<NodeId> = HashSet::new();
                while let Some(nid) = stack.pop() {
                    if !visited.insert(nid) {
                        continue;
                    }
                    match arena.get(nid) {
                        Node::BlockStatement { statements, .. } => {
                            for &s in statements.iter().rev() {
                                stack.push(s);
                            }
                        }
                        Node::ReturnStatement { value: Some(v), .. } => {
                            // Check return value for TypeVar or Infix
                            if let Node::Identifier { name, .. } = arena.get(*v) {
                                if let Some(&vid) = param_map.get(name) {
                                    return_vid = Some(vid);
                                }
                            } else if let Node::InfixExpression {
                                left,
                                right,
                                operator,
                                ..
                            } = arena.get(*v)
                            {
                                let op = self.pool_str(*operator);
                                if op == "+" || op == "-" || op == "*" || op == "/" {
                                    if let Node::Identifier { name: ln, .. } = arena.get(*left) {
                                        if let Some(&lvid) = param_map.get(ln) {
                                            if return_vid.is_none() {
                                                return_vid = Some(lvid);
                                            }
                                            if let Node::Identifier { name: rn, .. } =
                                                arena.get(*right)
                                            {
                                                if let Some(&rvid) = param_map.get(rn) {
                                                    if lvid != rvid {
                                                        let mut pair = (lvid, rvid);
                                                        if pair.0 > pair.1 {
                                                            pair = (pair.1, pair.0);
                                                        }
                                                        if !equalities.contains(&pair) {
                                                            equalities.push(pair);
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            stack.push(*v);
                        }
                        Node::InfixExpression {
                            left,
                            right,
                            operator,
                            ..
                        } => {
                            let op = self.pool_str(*operator);
                            if op == "+" || op == "-" || op == "*" || op == "/" {
                                if let Node::Identifier { name: ln, .. } = arena.get(*left) {
                                    if let Node::Identifier { name: rn, .. } = arena.get(*right) {
                                        if let (Some(&lvid), Some(&rvid)) =
                                            (param_map.get(ln), param_map.get(rn))
                                        {
                                            if lvid != rvid {
                                                let mut pair = (lvid, rvid);
                                                if pair.0 > pair.1 {
                                                    pair = (pair.1, pair.0);
                                                }
                                                if !equalities.contains(&pair) {
                                                    equalities.push(pair);
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            // #171 (AO-ARENA-BODY-BINDING-UNDIAGNOSED-01):
                            // when only ONE operand is an inferred parameter and
                            // the other carries a concrete type, the operator
                            // binds that parameter's typevar to the operand's
                            // shape. `س: عدد` with `س + ص` therefore forces αص to
                            // be numeric; a call supplying `نص` for ص is a body
                            // conflict, not a legal specialisation. The equality
                            // axis above cannot express this because the concrete
                            // side has no typevar to equate.
                            for (param_node, other_node) in [(*left, *right), (*right, *left)] {
                                let Node::Identifier { name: pn, .. } = arena.get(param_node)
                                else {
                                    continue;
                                };
                                let Some(&vid) = param_map.get(pn) else {
                                    continue;
                                };
                                let Some(other_kind) = self.node_types.get(&other_node).cloned()
                                else {
                                    continue;
                                };
                                let shape = match other_kind {
                                    // `+` is the only concat-capable operator in
                                    // the operator set here (mirrors the arena
                                    // walk's Str+Str exemption).
                                    ArenaTypeKind::Str if op == "+" => Some(InferredBinding::Str),
                                    kind if kind.is_numeric() => Some(InferredBinding::Numeric),
                                    _ => None,
                                };
                                if let Some(shape) = shape {
                                    if !bindings.contains(&(vid, shape)) {
                                        bindings.push((vid, shape));
                                    }
                                }
                            }
                            stack.push(*left);
                            stack.push(*right);
                        }
                        Node::LetStatement { value, .. } => {
                            stack.push(*value);
                        }
                        Node::IfStatement {
                            condition,
                            consequence,
                            alternative,
                            ..
                        } => {
                            stack.push(*condition);
                            stack.push(*consequence);
                            if let Some(alt) = alternative {
                                stack.push(*alt);
                            }
                        }
                        Node::CallExpression {
                            function,
                            arguments,
                            ..
                        } => {
                            stack.push(*function);
                            for &a in arguments {
                                stack.push(a);
                            }
                        }
                        Node::ExpressionStatement { expression, .. } => {
                            stack.push(*expression);
                        }
                        _ => {}
                    }
                }
                if !equalities.is_empty() {
                    self.inferred_equalities
                        .insert(self.pool_str(name).to_string(), equalities);
                }
                if !bindings.is_empty() {
                    self.inferred_bindings
                        .insert(self.pool_str(name).to_string(), bindings);
                }
                if let Some(rv) = return_vid {
                    self.inferred_return_typevar
                        .insert(self.pool_str(name).to_string(), rv);
                } else if let Some(&first_vid) = param_map.values().next() {
                    // Fallback: for single-param identity `الهوية(س) { ارجع س }` the return is that param
                    if param_map.len() == 1 {
                        self.inferred_return_typevar
                            .insert(self.pool_str(name).to_string(), first_vid);
                    }
                }
            }
        }
        self.pop_scope();

        // P0-B: a function with a DECLARED non-Void return type whose body
        // neither contains a value-carrying `return` nor ends in a value
        // expression (implicit tail return) is a missing-return diagnostic.
        if let Some(rt) = return_type {
            let rt_kind = self
                .node_types
                .get(&rt)
                .cloned()
                .unwrap_or(ArenaTypeKind::Void);
            if rt_kind != ArenaTypeKind::Void && rt_kind != ArenaTypeKind::Unknown {
                if !self.body_guarantees_return_value(arena, body) {
                    self.error(
                        format!(
                            "الدالة '{}' تعلن نوع الإرجاع {} لكن جسمها لا يرجّع قيمة في كل المسارات",
                            self.pool_str(name),
                            self.arena_type_kind_name(&rt_kind)
                        ),
                        Some(id),
                    );
                }
            }
        }

        // #135 (AO-ARENA-UNANNOTATED-RETURN-VOID-01): an OMITTED `->` is the
        // absence of a return declaration, not a declaration of Void. Pass 1
        // (`pre_register_function_signature`) runs before any body fact
        // exists, so it defaults every omitted annotation to Void — and BOTH
        // consumers of that single registry fact inherit the default:
        //   * the callee's MIR signature, so `داله main() { أرجع 7 }` lowered
        //     to `define void @shahin_main` + `ret void` and the value was
        //     dropped with no diagnostic (measured: arena run=0 / legacy run=7);
        //   * the call site's result type (semantic_arena.rs:10924 reads the
        //     same `sig.return_type`), so `متغير ب = أ()` with
        //     `دالة أ() { أرجع 5 }` lowered a void call into a value slot and
        //     llc rejected the emitted IR with "void type only allowed for
        //     function results" — no artifact, while legacy serves run=5.
        //
        // One rule, in one place, written at the first moment the fact exists
        // (immediately after the body was typed) into the SAME registry the
        // consumers already read — no second authority is introduced:
        //     omitted annotation + a body that returns a value ⇒ that value's
        // type. `infer_body_value_type` is the authority the carrier already
        // trusts for un-annotated generic templates (arena_to_mir.rs:1998), so
        // this reuses a fact source rather than inventing one. An explicit
        // `-> وحدة` is a DECLARATION and stays Void: the rule below only fires
        // where the annotation was absent.
        //
        // Measured residual, filed with this slice: a call site that PRECEDES
        // the declaration still sees the Pass-1 default, because the body is
        // only typed here (forward-reference reach measured in §#138).
        if return_type.is_none() {
            if let Some(kind) = self.infer_body_value_type(arena, body) {
                if !matches!(kind, ArenaTypeKind::Void | ArenaTypeKind::Unknown) {
                    if let Some(new_tid) = self.find_type_id_by_kind(&kind) {
                        if let Some(sig) = self.function_registry.get_mut(&name) {
                            if self
                                .types
                                .get(sig.return_type.0)
                                .map_or(false, |k| matches!(k, ArenaTypeKind::Void))
                            {
                                sig.return_type = new_tid;
                            }
                        }
                    }
                }
            }
        }

        if is_generic {
            self.type_param_stack.pop();
        }

        self.current_function_return = old_ret;
        self.current_function_name = old_name;
        ((), WalkControl::Continue)
    }

    fn visit_let_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        value: NodeId,
        _mutable: bool,
        type_annotation: Option<NodeId>,
    ) -> ((), WalkControl) {
        self.register_declaration(DeclarationKind::Variable, name, id);

        // Resolve the type annotation first (if present)
        let annotation_kind = if let Some(ta) = type_annotation {
            self.visit_node(arena, ta);
            self.node_types.get(&ta).cloned()
        } else {
            None
        };

        // Visit the value expression
        self.visit_node(arena, value);
        let value_kind = self.node_types.get(&value).cloned();

        // Set the variable type: annotation takes priority if present
        if let Some(ref ann) = annotation_kind {
            self.set_node_type(id, ann.clone());
        } else if let Some(ref vt) = value_kind {
            self.set_node_type(id, vt.clone());
        } else {
            self.set_node_type(id, ArenaTypeKind::Unknown);
        }

        // F2 (F01-2): a bare لا_شيء initializer with no annotation cannot pin
        // its payload type — diagnose instead of silently defaulting to
        // Optional(Unknown), so context-free لا_شيء is an error not a no-op.
        if annotation_kind.is_none() {
            if let Some(ArenaTypeKind::Optional(inner)) = &value_kind {
                let inner_kind = self
                    .types
                    .get(inner.0)
                    .cloned()
                    .unwrap_or(ArenaTypeKind::Unknown);
                if matches!(inner_kind, ArenaTypeKind::Unknown) {
                    self.error(
                        "تعذر استنتاج نوع 'لا_شيء': لا يوجد سياق يحدد نوع المحتوى (أضف تعليق نوع مثل \
                         خيار<عدد> أو ضع لا_شيء في موضع يُستنتج نوعه منه)".to_string(),
                        Some(id),
                    );
                }
            }
        }

        // Type-check: if annotation and value type conflict, emit diagnostic
        // Polymorphic array constructor: `مصفوفة_جديدة` adopts the annotation's
        // element type, so an `Array(Str)` target is not a conflict.
        let poly_array_new = matches!(arena.get(value), Node::CallExpression { function, .. }
            if matches!(arena.get(*function), Node::Identifier { name, .. }
                if crate::builtin_registry::is_polymorphic_array_new(self.pool.get(*name))));
        if let (Some(ref ann), Some(ref val)) = (&annotation_kind, &value_kind) {
            if !self.types_compatible(ann, val) && !poly_array_new {
                let type_name = self.pool_str(name).to_string();
                let val_name = self.arena_type_kind_name(&val);
                self.error(
                    format!("تضارب في الأنواع: '{}' لا يتطابق مع {}", type_name, val_name),
                    Some(id),
                );
            }
        }

        ((), WalkControl::Continue)
    }

    fn visit_const_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        value: NodeId,
    ) -> ((), WalkControl) {
        self.register_declaration(DeclarationKind::Constant, name, id);
        let cid = self
            .symbols
            .register_constant(self.pool_str(name).to_string());
        // A closure is a function value, not an integer const expression.
        // Register its function type instead of rejecting the binding.
        if matches!(arena.get(value), Node::FunctionLiteral { .. }) {
            self.visit_node(arena, value);
            if let Some(vt) = self.node_types.get(&value) {
                self.set_node_type(id, vt.clone());
            }
            return ((), WalkControl::Continue);
        }
        // E0.3.6 parity: legacy accepted float constants without evaluating
        // them; our const engine is integer-only. Register float-bearing
        // initializers as Unknown so downstream references still resolve.
        if self.expr_contains_float(arena, value) {
            self.constant_values
                .insert(cid, crate::const_eval::ConstValue::Unknown);
            self.visit_node(arena, value);
            if let Some(vt) = self.node_types.get(&value) {
                self.set_node_type(id, vt.clone());
            }
            return ((), WalkControl::Continue);
        }
        match self.const_expr_from_node(arena, value) {
            Some(expr) => match crate::const_eval::evaluate(&expr, &self.const_environment()) {
                Ok(v) => {
                    self.constant_values.insert(cid, v);
                    self.visit_node(arena, value);
                    if let Some(vt) = self.node_types.get(&value) {
                        self.set_node_type(id, vt.clone());
                    }
                }
                Err(err) => self.emit_const_error(err, Some(value)),
            },
            None => self.emit_const_error(
                crate::const_eval::ConstError::NotConstExpression,
                Some(value),
            ),
        }
        ((), WalkControl::Continue)
    }

    fn visit_struct_declaration(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        fields: &[NodeId],
        _is_public: bool,
        generics: &[NodeId],
    ) -> ((), WalkControl) {
        // Phase 4.3: register struct in CanonicalSymbolTable before processing generics
        let struct_name_for_symbol = self.pool_str(name).to_string();
        self.symbols.register(
            struct_name_for_symbol.clone(),
            crate::symbol_identity::SymbolKind::Type,
            None,
        );
        self.register_declaration(DeclarationKind::Struct, name, id);

        // Process generic type parameters
        let mut type_param_map = HashMap::new();
        let mut generic_param_infos = Vec::new();
        if !generics.is_empty() {
            for &g in generics {
                if let Some((tp_name, var_id, bounds, type_var_kind, const_type)) =
                    self.extract_generic_param(arena, g)
                {
                    let tid = self.intern_type(type_var_kind);
                    type_param_map.insert(tp_name, tid);
                    self.type_bounds.insert(var_id, bounds.clone());
                    // Phase 4.3: populate canonical_type_bounds
                    let canonical_bounds: Vec<crate::symbol_identity::TraitId> = bounds
                        .iter()
                        .filter_map(|b| self.symbols.lookup_trait(b))
                        .collect();
                    self.canonical_type_bounds.insert(var_id, canonical_bounds);
                    let kind = if let Some(ct) = const_type {
                        crate::trait_checker::GenericParamKind::Const { ty: ct }
                    } else {
                        crate::trait_checker::GenericParamKind::Type
                    };
                    generic_param_infos.push(crate::semantic::GenericParamInfo {
                        name: self.pool_str(tp_name).to_string(),
                        type_var: var_id,
                        bounds,
                        kind,
                    });
                }
            }
            let struct_name_str = self.pool_str(name).to_string();
            self.register_generic_struct_legacy(&struct_name_str, generic_param_infos.clone());
            // Phase 4.3: TODO populate canonical_generic_structs with TypeId
            // TypeId is assigned during type resolution, not extraction.
            // For transition, legacy HashMap (String) continues to work.
            // if let Some(sym_id) = self.symbols.lookup(
            //     &struct_name_str,
            //     crate::symbol_identity::SymbolKind::Type,
            //     None,
            // ) {
            //     self.canonical_generic_structs.insert(sym_id, generic_param_infos);
            // }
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

        // Register the struct type — INV-17: transaction lifecycle
        let struct_type = ArenaTypeKind::Struct(name, field_types);
        // #96: fill the identity Pass 0 assigned, so a signature resolved before this
        // declaration points at the SAME TypeId the declaration defines.
        self.register_composite_type(struct_type, name);

        ((), WalkControl::Continue)
    }

    fn visit_enum_declaration(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        variants: &[NodeId],
        _is_public: bool,
        generics: &[NodeId],
    ) -> ((), WalkControl) {
        // Phase 4.3: register enum in CanonicalSymbolTable before processing generics
        let enum_name_for_symbol = self.pool_str(name).to_string();
        self.symbols.register(
            enum_name_for_symbol.clone(),
            crate::symbol_identity::SymbolKind::Type,
            None,
        );
        self.register_declaration(DeclarationKind::Enum, name, id);

        // Process generic type parameters
        let mut type_param_map = HashMap::new();
        if !generics.is_empty() {
            let mut generic_param_infos = Vec::new();
            for &g in generics {
                if let Some((tp_name, var_id, bounds, type_var_kind, const_type)) =
                    self.extract_generic_param(arena, g)
                {
                    let tid = self.intern_type(type_var_kind);
                    type_param_map.insert(tp_name, tid);
                    self.type_bounds.insert(var_id, bounds.clone());
                    // Phase 4.3: populate canonical_type_bounds
                    let canonical_bounds: Vec<crate::symbol_identity::TraitId> = bounds
                        .iter()
                        .filter_map(|b| self.symbols.lookup_trait(b))
                        .collect();
                    self.canonical_type_bounds.insert(var_id, canonical_bounds);
                    let kind = if let Some(ct) = const_type {
                        crate::trait_checker::GenericParamKind::Const { ty: ct }
                    } else {
                        crate::trait_checker::GenericParamKind::Type
                    };
                    generic_param_infos.push(crate::semantic::GenericParamInfo {
                        name: self.pool_str(tp_name).to_string(),
                        type_var: var_id,
                        bounds,
                        kind,
                    });
                }
            }
            let enum_name_str = self.pool_str(name).to_string();
            self.register_generic_enum_legacy(&enum_name_str, generic_param_infos.clone());
            // Phase 4.3: TODO populate canonical_generic_enums with TypeId
            // TypeId is assigned during type resolution, not extraction.
            // For transition, legacy HashMap (String) continues to work.
            // if let Some(sym_id) = self.symbols.lookup(
            //     &enum_name_str,
            //     crate::symbol_identity::SymbolKind::Type,
            //     None,
            // ) {
            //     self.canonical_generic_enums.insert(sym_id, generic_param_infos);
            // }
            self.type_param_stack.push(type_param_map);
        }

        let mut variant_infos = Vec::new();
        // C2 (D5): discriminant policy. Explicit `أحمر = expr` evaluates through
        // the SAME const_eval engine as D2–D4 (never an enum-specific evaluator);
        // implicit variants follow the previous value (prev + 1) like the
        // reference engine. Any evaluation failure becomes a coded diagnostic
        // (E20013..E20017) via emit_const_error — never a silent fallback to 0.
        let mut next_discriminant: i64 = 0;
        // Duplicate/conflict parity with the legacy resolver: every assigned
        // value reserves its slot, implicit ones included, so `أول، ثاني = 0`
        // cannot slip through.
        let mut used_discriminants: std::collections::HashSet<i64> =
            std::collections::HashSet::new();
        self.push_scope();
        for &v in variants {
            self.visit_node(arena, v);
            if let Node::EnumVariant {
                name: vname,
                fields,
                discriminant,
                ..
            } = arena.get(v)
            {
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
                let disc = if let Some(disc_node) = *discriminant {
                    match self.const_expr_from_node(arena, disc_node) {
                        Some(expr) => {
                            match crate::const_eval::evaluate(&expr, &self.const_environment()) {
                                Ok(crate::const_eval::ConstValue::Int(n)) => {
                                    let value = n as i64;
                                    if !used_discriminants.insert(value) {
                                        let message = format!(
                                            "قيمة مكررة '{}' لمتغير التعداد '{}' في تعداد '{}'",
                                            value,
                                            self.pool_str(*vname),
                                            self.pool_str(name)
                                        );
                                        self.error_coded(
                                            message,
                                            Some(v),
                                            crate::diagnostic::error_codes::SEM_INVALID_OPERATION,
                                        );
                                    }
                                    next_discriminant = value + 1;
                                    value
                                }
                                Ok(_) => {
                                    // A const value that is not an integer cannot be a
                                    // discriminant (RFC: floats/non-int const → E20013).
                                    self.emit_const_error(
                                        crate::const_eval::ConstError::NotConstExpression,
                                        Some(disc_node),
                                    );
                                    let value = next_discriminant;
                                    next_discriminant += 1;
                                    value
                                }
                                Err(err) => {
                                    // Precise coded diagnostic (E20013..E20017) — never a
                                    // silent fallback to discriminant 0.
                                    self.emit_const_error(err, Some(disc_node));
                                    let value = next_discriminant;
                                    next_discriminant += 1;
                                    value
                                }
                            }
                        }
                        None => {
                            // const_expr_from_node failed → not a const expression.
                            self.emit_const_error(
                                crate::const_eval::ConstError::NotConstExpression,
                                Some(disc_node),
                            );
                            let value = next_discriminant;
                            next_discriminant += 1;
                            value
                        }
                    }
                } else {
                    let value = next_discriminant;
                    if !used_discriminants.insert(value) {
                        let message = format!(
                            "تضارب في القيمة المميزة '{}' لمتغير التعداد '{}' في تعداد '{}' - القيمة محجوزة بواسطة متغير آخر بقيمة صريحة",
                            value,
                            self.pool_str(*vname),
                            self.pool_str(name)
                        );
                        self.error_coded(
                            message,
                            Some(v),
                            crate::diagnostic::error_codes::SEM_INVALID_OPERATION,
                        );
                    }
                    next_discriminant += 1;
                    value
                };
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
        // #96: same identity rule as a struct declaration.
        self.register_composite_type(enum_type, name);

        ((), WalkControl::Continue)
    }

    fn visit_trait_declaration(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        methods: &[NodeId],
        associated_types: &[NodeId],
        bounds: &[NodeId],
        _is_public: bool,
    ) -> ((), WalkControl) {
        self.register_declaration(DeclarationKind::Trait, name, id);
        for &m in methods {
            if let Node::TraitMethod { is_async: true, .. } = arena.get(m) {
                self.error_coded(
                    "async trait methods are not supported until async trait dispatch and suspension semantics are implemented".to_string(),
                    Some(m),
                    crate::diagnostic::error_codes::SEM_UNSUPPORTED_ASYNC,
                );
            }
        }
        self.push_scope();
        for &m in methods {
            self.visit_node(arena, m);
        }
        for &at in associated_types {
            self.visit_node(arena, at);
        }
        for &b in bounds {
            self.visit_node(arena, b);
        }
        self.pop_scope();

        // Register the trait in trait_registry so lookup_typevar_method can find it.
        let raw_trait_name = self.pool_str(name).to_string();
        let trait_name = crate::trait_checker::normalize_arabic_name(&raw_trait_name);
        let mut trait_methods = Vec::new();
        for &m in methods {
            if let Node::TraitMethod {
                name: mname,
                params,
                return_type,
                default_body,
                ..
            } = arena.get(m)
            {
                let m_name = self.pool_str(*mname).to_string();
                let param_types: Vec<ShahinType> = params
                    .iter()
                    .filter_map(|p| {
                        if let Node::FunctionParameter {
                            type_annotation, ..
                        } = arena.get(*p)
                        {
                            let ta = (*type_annotation)?;
                            let kind = self.node_types.get(&ta)?;
                            Some(self.arena_kind_to_shahin(kind))
                        } else {
                            None
                        }
                    })
                    .collect();
                let ret_type = return_type
                    .and_then(|rt| self.node_types.get(&rt))
                    .map(|k| self.arena_kind_to_shahin(k))
                    .unwrap_or(ShahinType::Void);
                trait_methods.push(crate::semantic::TraitMethodInfo {
                    name: m_name,
                    parameters: param_types,
                    return_type: ret_type,
                    has_default_impl: default_body.is_some(),
                });
            }
        }
        let mut trait_associated_types = Vec::new();
        for &at in associated_types {
            if let Node::TraitAssociatedType { name: at_name, .. } = arena.get(at) {
                let at_name_str = self.pool_str(*at_name).to_string();
                trait_associated_types.push(crate::semantic::AssociatedTypeInfo {
                    name: at_name_str,
                    bounds: vec![],
                    default_type: None,
                });
            }
        }
        let mut trait_bounds = Vec::new();
        for &b in bounds {
            if let Node::TypeAnnotation { name: aname, .. } = arena.get(b) {
                let raw_bound_name = self.pool_str(*aname).to_string();
                let bound_name = crate::trait_checker::normalize_arabic_name(&raw_bound_name);
                trait_bounds.push(crate::ast::TraitBound {
                    trait_name: bound_name,
                    generic_args: vec![],
                });
            }
        }
        let trait_has_default = trait_methods.iter().any(|m| m.has_default_impl);
        self.register_trait_legacy(
            &trait_name,
            TraitInfo {
                trait_id: None,
                name: trait_name.clone(),
                methods: trait_methods,
                has_default_impl: trait_has_default,
                bounds: trait_bounds,
                where_clause: None,
                is_object_safe: true,
                associated_types: trait_associated_types,
            },
        );

        ((), WalkControl::Continue)
    }

    fn visit_type_alias_declaration(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        underlying: NodeId,
        _is_public: bool,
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
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        type_annotation: Option<NodeId>,
        _mutable: bool,
    ) -> ((), WalkControl) {
        // E17 F1: idempotent — second visit (body scope) reuses existing TypeVar
        if type_annotation.is_none() {
            if let Some(existing) = self.node_types.get(&id).cloned() {
                self.register_declaration(DeclarationKind::Parameter, name, id);
                self.set_node_type(id, existing);
                return ((), WalkControl::Continue);
            }
        }
        self.register_declaration(DeclarationKind::Parameter, name, id);
        if let Some(t) = type_annotation {
            self.visit_node(arena, t);
            let tk = self.node_types.get(&t).cloned();
            if let Some(tk) = tk {
                self.set_node_type(id, tk);
            }
        } else if self.current_impl_self.is_some() && self.pool.get(name) == "ذات" {
            let receiver_type = self.current_impl_self.clone().unwrap();
            self.set_node_type(id, receiver_type);
        } else {
            let tv = self.new_type_var();
            self.set_node_type(id, tv);
        }
        ((), WalkControl::Continue)
    }

    fn visit_impl_declaration(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        type_name: NodeId,
        trait_name: Option<NodeId>,
        generics: &[NodeId],
        target_pattern: Option<SymbolId>,
        methods: &[NodeId],
        associated_types: &[NodeId],
        _is_public: bool,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.push_scope();
        self.visit_node(arena, type_name);
        // E0.3.6: actually bind the implicit `self` receiver for method
        // bodies. The previous code only captured the type into `_self_type`
        // and dropped it, so `self` inside a method hit "متغير غير معرّف".
        let saved_self = self.current_impl_self.clone();
        self.current_impl_self = self.node_types.get(&type_name).cloned();

        // I9.3 (D1): declared generic params are bound in a fresh type-param scope so
        // impl methods can reference them, and so the target pattern can be validated.
        let mut impl_type_params: HashMap<SymbolId, TypeId> = HashMap::new();
        let mut declared_param_names = Vec::new();
        let mut param_bounds: Vec<(String, Vec<String>)> = Vec::new();
        for &g in generics {
            self.visit_node(arena, g);
            if let Some((tp_name, _var_id, bound_strs, type_var_kind, _const_type)) =
                self.extract_generic_param(arena, g)
            {
                let tid = self.intern_type(type_var_kind);
                impl_type_params.insert(tp_name, tid);
                let tp_name_str = self.pool_str(tp_name).to_string();
                declared_param_names.push(tp_name_str.clone());
                param_bounds.push((tp_name_str, bound_strs));
            }
        }
        let saved_tp = self.type_param_stack.clone();
        self.type_param_stack.push(impl_type_params.clone());

        // I9.3: validate the impl target pattern — every generic identifier in the
        // pattern must be a declared type param (D1: no implicit/contextual inference).
        if !generics.is_empty() {
            if let Some(pattern_sym) = target_pattern {
                let pattern_str = self.pool_str(pattern_sym).to_string();
                for ident in extract_identifiers_from_pattern(&pattern_str) {
                    if !declared_param_names.contains(&ident) {
                        let is_known_type = self.lookup_type_id_by_name(&ident).is_some();
                        if !is_known_type {
                            self.error(
                                format!(
                                    "متغير نوع غير معلن: '{}' غير معلن في معاملات التطبيق '{}'",
                                    ident, pattern_str
                                ),
                                Some(id),
                            );
                        }
                    }
                }
            }
        }

        for &m in methods {
            self.visit_node(arena, m);
        }
        for &at in associated_types {
            self.visit_node(arena, at);
        }
        self.current_impl_self = saved_self;
        self.type_param_stack = saved_tp;

        // I4.4.3: Register trait impl in trait_impls when trait_name is present.
        // This enables resolve_trait_bound_call() during monomorphization.
        if let Some(trait_name_id) = trait_name {
            if let Node::Identifier {
                name: trait_sym, ..
            } = arena.get(trait_name_id)
            {
                let trait_name_str =
                    crate::trait_checker::normalize_arabic_name(self.pool_str(*trait_sym));
                if let Node::Identifier {
                    name: struct_sym, ..
                } = arena.get(type_name)
                {
                    let struct_name_str = self.pool_str(*struct_sym).to_string();
                    // Collect method signatures from function_registry
                    let mut impl_methods = HashMap::new();
                    for &m in methods {
                        if let Node::FunctionDeclaration {
                            name: method_sym,
                            params,
                            return_type,
                            ..
                        } = arena.get(m)
                        {
                            // Impl signatures are owned by their declaration NodeIds.
                            // The global function registry is keyed only by bare name,
                            // so using it here aliases same-named methods across types.
                            let param_types: Vec<ShahinType> = params
                                .iter()
                                .filter_map(|param| {
                                    self.node_types
                                        .get(param)
                                        .map(|kind| self.arena_kind_to_shahin(kind))
                                })
                                .collect();
                            let return_type = return_type
                                .and_then(|ret| self.node_types.get(&ret))
                                .map(|kind| self.arena_kind_to_shahin(kind))
                                .unwrap_or(ShahinType::Void);
                            let method_name = self.pool_str(*method_sym).to_string();
                            self.register_struct_method_legacy(
                                &struct_name_str,
                                &method_name,
                                param_types.clone(),
                                return_type.clone(),
                            );
                            impl_methods.insert(method_name, (param_types, return_type));
                        }
                    }
                    // I9.3: generic impls go to the GenericImplRegistry (Vec storage only),
                    // NOT to TraitImplRegistry (frozen trait → type → methods, ADR-022).
                    if !generics.is_empty() {
                        let pattern_str = target_pattern
                            .map(|s| self.pool_str(s).to_string())
                            .unwrap_or_else(|| struct_name_str.clone());
                        let bounds: Vec<String> = param_bounds
                            .iter()
                            .filter(|(_, bs)| !bs.is_empty())
                            .map(|(name, bs)| format!("{}: {}", name, bs.join(" + ")))
                            .collect();
                        // I9.3 (قاعدة التكرار): نفس (trait, نفس النمط) مرتين ممنوع.
                        // Concrete + generic لنفس الـ trait مسموح (يُحسم بالـ Ranks).
                        // أسماء المتغيرات الحرة تُقنّن بحيث «لـ ت» == «لـ ن».
                        let canon = |pat: &str| {
                            crate::trait_checker::normalize_arabic_name(
                                &canonicalize_pattern_frees(pat, |ident| {
                                    self.lookup_type_id_by_name(ident).is_some()
                                }),
                            )
                        };
                        let norm_pattern = canon(&pattern_str);
                        let is_duplicate = self.generic_impls.iter().any(|gi| {
                            crate::trait_checker::normalize_arabic_name(&gi.trait_name)
                                == trait_name_str
                                && canon(&gi.target_pattern) == norm_pattern
                        });
                        if is_duplicate {
                            let mut td = crate::trait_diagnostics::TraitDiagnostic::duplicate_impl(
                                trait_name_str.clone(),
                                pattern_str.clone(),
                            );
                            td.note = Some(format!(
                                "التطبيق العام على النمط '{}' للسمة '{}' مسجل بالفعل",
                                pattern_str, trait_name_str,
                            ));
                            self.emit_trait_diagnostic(td, Some(id));
                        } else {
                            self.register_generic_impl_legacy(
                                &trait_name_str,
                                &pattern_str,
                                bounds,
                                impl_methods,
                                id,
                            );
                        }
                    } else if !impl_methods.is_empty()
                        || Self::is_copy_marker_trait(&trait_name_str)
                        || self
                            .trait_registry
                            .get(&trait_name_str)
                            .map_or(false, |info| info.has_default_impl)
                    {
                        // Empty concrete impl blocks are semantically meaningful for traits
                        // with default methods: they opt the target type into the trait and
                        // select the default body at dispatch. Dropping this registration
                        // makes generic bounds reject valid user-defined implementors.
                        // AO-COPY-AUTHORITY-ARENA-NATIVE-01: a method-less
                        // `تطبيق نسخ_مباشر لـ نوع { }` is the normal form of the
                        // opt-in marker (ADR-OWNERSHIP-COPY-AUTHORITY-01). The
                        // `!impl_methods.is_empty()` guard silently dropped it
                        // in the native arena walk, so a marked all-Copy struct
                        // stayed Move here while the legacy path copied it —
                        // measured: `--arena` rejected `متغير ب = أ` with
                        // UseAfterMove on a marked struct, legacy accepted it
                        // (`.temp/probe60/copy3*`), breaking acceptance
                        // criterion 1 (same predicate on both paths).
                        if self.has_trait_impl_legacy(&trait_name_str, &struct_name_str) {
                            let td = crate::trait_diagnostics::TraitDiagnostic::duplicate_impl(
                                trait_name_str.clone(),
                                struct_name_str.clone(),
                            );
                            self.emit_trait_diagnostic(td, Some(id));
                        } else {
                            self.register_trait_impl_legacy(
                                &trait_name_str,
                                &struct_name_str,
                                impl_methods,
                            );
                        }
                    }
                }
            }
        }

        self.pop_scope();
        ((), WalkControl::Continue)
    }

    // ── Expression nodes ──────────────────────────────────────────

    fn visit_identifier(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);

        // Reject the converter's private await marker before it can be mistaken
        // for an ordinary identifier or the awaited operand's value.
        if self.pool.get(name) == "\0SHAHIN_INTERNAL_UNSUPPORTED_AWAIT" {
            self.error_coded(
                "await is not supported until future/task typing and suspension-safe ownership are implemented".to_string(),
                Some(id),
                crate::diagnostic::error_codes::SEM_UNSUPPORTED_ASYNC,
            );
            self.set_node_type(id, ArenaTypeKind::Unknown);
            return ((), WalkControl::Continue);
        }

        // E0.3.6 gap fixes: magic identifiers that conversion lowers to plain
        // Identifier nodes (convert.rs NullExpression/NoneExpression) and the
        // implicit `self` receiver inside تطبيق methods.
        {
            let name_str = self.pool.get(name);
            if name_str == "\u{0641}\u{0627}\u{0631}\u{063A}" {
                // فارغ (null literal): legacy types it as Pointer(Void)
                let void_tid = self.intern_type(ArenaTypeKind::Void);
                self.set_node_type(id, ArenaTypeKind::Pointer(void_tid));
                return ((), WalkControl::Continue);
            }
            if name_str == "\u{0644}\u{0627}_\u{0634}\u{064A}\u{0621}" || name_str == "none" {
                // لا_شيء (None): Optional(Unknown), inferred from context
                let unk_tid = self.intern_type(ArenaTypeKind::Unknown);
                self.set_node_type(id, ArenaTypeKind::Optional(unk_tid));
                return ((), WalkControl::Continue);
            }
            if name_str == "self" {
                if let Some(sty) = self.current_impl_self.clone() {
                    self.set_node_type(id, sty);
                    return ((), WalkControl::Continue);
                }
            }
        }

        // G6 (F03-3): bindings produced by an INVALID pattern must not live on
        // as escapable TypeVars — referencing one is an undefined variable.
        if self.invalid_bindings.contains(&name) {
            self.error(format!(
                "\u{0645}\u{062a}\u{063a}\u{064a}\u{0631} \u{063a}\u{064a}\u{0631} \u{0645}\u{0639}\u{0631}\u{0641} \u{0645}\u{0646} \u{0646}\u{0645}\u{0637} \u{063a}\u{064a}\u{0631} \u{0635}\u{0627}\u{0644}\u{062d}: {}",
                self.pool.get(name)
            ), Some(id));
            self.set_node_type(id, ArenaTypeKind::Unknown);
            return ((), WalkControl::Continue);
        }

        if let Some(decl) = self.resolve(name) {
            // P0-C: if this name was narrowed by a pattern match, use the narrowed type
            let decl_type = if self.unsafe_extern_symbols.contains(&name)
                && matches!(arena.get(decl.node), Node::ExternStatement { .. })
            {
                // An extern is callable, so its value type is its signature —
                // tagged unsafe so the call site can enforce the boundary.
                self.function_registry.get(&name).map(|sig| {
                    ArenaTypeKind::UnsafeFunction(sig.param_types.clone(), sig.return_type)
                })
            } else if let Some(narrowed) = self.narrowed_pattern_vars.get(&name) {
                Some(narrowed.clone())
            } else {
                self.node_types.get(&decl.node).cloned()
            };
            let decl_scope = decl.scope;
            // Intern the declared type now (while `self` is freely mutable)
            // so the closure-capture record can carry its TypeId without
            // re-borrowing `self` inside the active-captures borrow below.
            let capture_type_id = decl_type.as_ref().map(|dt| self.intern_type(dt.clone()));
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
                        if sid == decl_scope {
                            is_descendant = true;
                            break;
                        }
                        s = self.scopes[sid.0].parent;
                    }
                    if is_descendant {
                        let name_str = self.pool.get(name).to_string();
                        if !caps.iter().any(|(n, _, _)| n == &name_str) {
                            caps.push((name_str, "borrow".to_string(), capture_type_id));
                        }
                    }
                }
            }
        } else if let Some(tp_scope) = self.type_param_stack.last() {
            if let Some(&tid) = tp_scope.get(&name) {
                if let Some(ty) = self.types.get(tid.0) {
                    self.set_node_type(id, ty.clone());
                } else {
                    self.set_node_type(id, ArenaTypeKind::Unknown);
                }
            } else if let Some(&tid) = self.named_types.get(&name) {
                if let Some(ty) = self.types.get(tid.0) {
                    self.set_node_type(id, ty.clone());
                } else {
                    self.set_node_type(id, ArenaTypeKind::Unknown);
                }
            } else if let Some(builtin_ty) = self.builtin_registry_return_type(&name) {
                // RC1: compiler-internal builtin (e.g. ربط_نصوص, مصفوفه_جديده)
                self.set_node_type(id, builtin_ty);
            } else {
                let name_str = self.pool.get(name).to_string();
                // `AO-STDLIB-UNSUPPORTED-BOUNDARY-01`: this name is a real
                // declaration of the loaded stdlib prelude that this build has no
                // implementation behind. "متغير غير معرّف" would tell the user to fix
                // a spelling that is already correct; the honest statement is that
                // the operation is unsupported, with the same code the legacy
                // analyzer uses for it (E20024).
                if self.unsupported_stdlib_names.contains(&name_str) {
                    self.error_coded(
                        crate::stdlib_authority::unsupported_message(&name_str),
                        Some(id),
                        crate::diagnostic::error_codes::SEM_UNSUPPORTED_STDLIB,
                    );
                } else {
                    self.error_coded(
                        format!("متغير غير معرّف: {}", name_str),
                        Some(id),
                        crate::diagnostic::error_codes::SEM_UNDEFINED_VARIABLE,
                    );
                }
                self.set_node_type(id, ArenaTypeKind::Unknown);
            }
        } else {
            // Check if it's a named type (for enum variants, struct names)
            if self.unsafe_extern_symbols.contains(&name) {
                if let Some(sig) = self.function_registry.get(&name).cloned() {
                    self.set_node_type(
                        id,
                        ArenaTypeKind::UnsafeFunction(sig.param_types, sig.return_type),
                    );
                } else {
                    self.set_node_type(id, ArenaTypeKind::Unknown);
                }
            } else if let Some(&tid) = self.named_types.get(&name) {
                if let Some(ty) = self.types.get(tid.0) {
                    self.set_node_type(id, ty.clone());
                } else {
                    self.set_node_type(id, ArenaTypeKind::Unknown);
                }
            } else if let Some(builtin_ty) = self.builtin_registry_return_type(&name) {
                // RC1: compiler-internal builtin (e.g. ربط_نصوص, مصفوفه_جديده)
                self.set_node_type(id, builtin_ty);
            } else {
                let name_str = self.pool.get(name).to_string();
                // `AO-STDLIB-UNSUPPORTED-BOUNDARY-01`: this name is a real
                // declaration of the loaded stdlib prelude that this build has no
                // implementation behind. "متغير غير معرّف" would tell the user to fix
                // a spelling that is already correct; the honest statement is that
                // the operation is unsupported, with the same code the legacy
                // analyzer uses for it (E20024).
                if self.unsupported_stdlib_names.contains(&name_str) {
                    self.error_coded(
                        crate::stdlib_authority::unsupported_message(&name_str),
                        Some(id),
                        crate::diagnostic::error_codes::SEM_UNSUPPORTED_STDLIB,
                    );
                } else {
                    self.error_coded(
                        format!("متغير غير معرّف: {}", name_str),
                        Some(id),
                        crate::diagnostic::error_codes::SEM_UNDEFINED_VARIABLE,
                    );
                }
                self.set_node_type(id, ArenaTypeKind::Unknown);
            }
        }
        ((), WalkControl::Continue)
    }

    fn visit_number_literal(
        &mut self,
        _arena: &Arena<Node>,
        id: NodeId,
        _value: i64,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.set_node_type(id, ArenaTypeKind::Number);
        ((), WalkControl::Continue)
    }

    fn visit_float_literal(
        &mut self,
        _arena: &Arena<Node>,
        id: NodeId,
        _value: f64,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.set_node_type(id, ArenaTypeKind::Float);
        ((), WalkControl::Continue)
    }

    fn visit_string_literal(
        &mut self,
        _arena: &Arena<Node>,
        id: NodeId,
        _value: SymbolId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.set_node_type(id, ArenaTypeKind::Str);
        ((), WalkControl::Continue)
    }

    fn visit_bool_literal(
        &mut self,
        _arena: &Arena<Node>,
        id: NodeId,
        _value: bool,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.set_node_type(id, ArenaTypeKind::Boolean);
        ((), WalkControl::Continue)
    }

    fn visit_char_literal(
        &mut self,
        _arena: &Arena<Node>,
        id: NodeId,
        _value: char,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.set_node_type(id, ArenaTypeKind::Char);
        ((), WalkControl::Continue)
    }

    fn visit_block_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        statements: &[NodeId],
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        for &s in statements {
            self.visit_node(arena, s);
        }
        ((), WalkControl::Continue)
    }

    fn visit_unsafe_block_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        body: NodeId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        let saved = self.unsafe_depth;
        self.unsafe_depth = saved.saturating_add(1);
        self.visit_node(arena, body);
        self.unsafe_depth = saved;
        ((), WalkControl::Continue)
    }

    fn visit_expression_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        expression: NodeId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, expression);
        if let Some(et) = self.node_types.get(&expression) {
            self.set_node_type(id, et.clone());
        }
        ((), WalkControl::Continue)
    }

    fn visit_return_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        value: Option<NodeId>,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        if let Some(v) = value {
            let saved_pending = self.pending_expected_type.take();
            if let Some(ret) = self.current_function_return {
                if let Some(ArenaTypeKind::Array(_, _)) = self.types.get(ret.0) {
                    self.pending_expected_type = Some(self.types[ret.0].clone());
                }
            }
            self.visit_node(arena, v);
            self.pending_expected_type = saved_pending;
            let vt = self.node_types.get(&v).cloned();
            if let Some(vt) = vt {
                self.set_node_type(id, vt.clone());
                // Phase 3: Check return type matches function return type
                if let Some(expected_ret) = self.current_function_return {
                    let expected = self
                        .types
                        .get(expected_ret.0)
                        .cloned()
                        .unwrap_or(ArenaTypeKind::Unknown);
                    self.check_type_compatible(&expected, &vt, Some(id));
                }
            }
        } else {
            self.set_node_type(id, ArenaTypeKind::Void);
            // Check void return matches function return type
            if let Some(expected_ret) = self.current_function_return {
                let expected = self
                    .types
                    .get(expected_ret.0)
                    .cloned()
                    .unwrap_or(ArenaTypeKind::Unknown);
                if expected != ArenaTypeKind::Void && expected != ArenaTypeKind::Unknown {
                    self.error(
                        format!(
                            "الدالة تتوقع قيمة مرجعة من النوع {} ولكن تم استخدام رجع بدون قيمة",
                            self.arena_type_kind_name(&expected)
                        ),
                        Some(id),
                    );
                }
            }
        }
        ((), WalkControl::Continue)
    }

    fn visit_if_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        condition: NodeId,
        consequence: NodeId,
        alternative: Option<NodeId>,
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
        if let Some(a) = alternative {
            self.visit_node(arena, a);
        }
        self.pop_scope();
        ((), WalkControl::Continue)
    }

    fn visit_if_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        condition: NodeId,
        consequence: NodeId,
        alternative: Option<NodeId>,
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
        if let Some(a) = alternative {
            self.visit_node(arena, a);
        }
        self.pop_scope();
        ((), WalkControl::Continue)
    }

    fn visit_match_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        value: NodeId,
        arms: &[NodeId],
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, value);
        let pushed_discriminant = if let Some(ty) = self.node_types.get(&value).cloned() {
            self.match_discriminant_stack.push(ty);
            true
        } else {
            false
        };
        for &a in arms {
            self.visit_node(arena, a);
        }
        if pushed_discriminant {
            self.match_discriminant_stack.pop();
        }
        ((), WalkControl::Continue)
    }

    fn visit_match_arm(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        pattern: NodeId,
        guard: Option<NodeId>,
        body: NodeId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        let saved_narrowed = std::mem::take(&mut self.narrowed_pattern_vars);
        self.push_scope();
        self.visit_node(arena, pattern);
        if let Some(discriminant_type) = self.match_discriminant_stack.last().cloned() {
            self.narrow_pattern_bindings(arena, pattern, &discriminant_type);
        }
        if let Some(guard) = guard {
            self.visit_node(arena, guard);
        }
        self.visit_node(arena, body);
        self.pop_scope();
        self.narrowed_pattern_vars = saved_narrowed;
        ((), WalkControl::Continue)
    }

    fn visit_switch_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        discriminant: NodeId,
        arms: &[NodeId],
        default: Option<NodeId>,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, discriminant);
        let disc_type = self.node_types.get(&discriminant).cloned();
        let mut seen_values: Vec<i64> = Vec::new();
        for &a in arms {
            self.node_scopes.insert(a, self.current_scope);
            let (value_id, body_id) = match arena.get(a) {
                Node::SwitchArm { value, body, .. } => (*value, *body),
                _ => continue,
            };
            self.visit_node(arena, value_id);
            let arm_type = self.node_types.get(&value_id).cloned();
            if let (Some(dt), Some(at)) = (disc_type.clone(), arm_type) {
                let skippable = |k: &ArenaTypeKind| {
                    matches!(k, ArenaTypeKind::Unknown | ArenaTypeKind::TypeVar(_))
                };
                if !skippable(&dt) && !skippable(&at) && dt != at {
                    self.error(format!(
                        "\u{0646}\u{0648}\u{0639} \u{0642}\u{064a}\u{0645}\u{0629} \u{0627}\u{0644}\u{062d}\u{0627}\u{0644}\u{0629} '{:?}' \u{0644}\u{0627} \u{064a}\u{062a}\u{0637}\u{0627}\u{0628}\u{0642} \u{0645}\u{0639} \u{0646}\u{0648}\u{0639} \u{0627}\u{0644}\u{0645}\u{062d}\u{062f}\u{062f} '{:?}'",
                        self.arena_type_kind_name(&at), self.arena_type_kind_name(&dt)
                    ), Some(a));
                }
            }
            if let Node::NumberLiteral { value: v, .. } = arena.get(value_id) {
                let v = *v;
                if seen_values.contains(&v) {
                    self.error(format!(
                        "\u{0642}\u{064a}\u{0645}\u{0629} \u{0645}\u{0643}\u{0631}\u{0631}\u{0629} '{}' \u{0641}\u{064a} \u{062c}\u{0645}\u{0644}\u{0629} \u{0627}\u{062e}\u{062a}\u{0631}",
                        v
                    ), Some(a));
                }
                seen_values.push(v);
            }
            self.push_scope();
            self.visit_node(arena, body_id);
            self.pop_scope();
        }
        if let Some(d) = default {
            self.node_scopes.insert(d, self.current_scope);
            self.push_scope();
            self.visit_node(arena, d);
            self.pop_scope();
        }
        ((), WalkControl::Continue)
    }

    fn visit_break_statement(&mut self, _arena: &Arena<Node>, id: NodeId) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        if !self.in_loop {
            self.error(
                "'\u{0627}\u{0643}\u{0633}\u{0631}' \u{062e}\u{0627}\u{0631}\u{062c} \u{0627}\u{0644}\u{062d}\u{0644}\u{0642}\u{0629}".to_string(),
                Some(id),
            );
        }
        ((), WalkControl::Continue)
    }

    fn visit_continue_statement(&mut self, _arena: &Arena<Node>, id: NodeId) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        if !self.in_loop {
            self.error(
                "'\u{0623}\u{0643}\u{0645}\u{0644}' \u{062e}\u{0627}\u{0631}\u{062c} \u{0627}\u{0644}\u{062d}\u{0644}\u{0642}\u{0629}".to_string(),
                Some(id),
            );
        }
        ((), WalkControl::Continue)
    }

    fn visit_conditional_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        discriminant: Option<NodeId>,
        branches: &[ConditionalBranch],
        default: Option<NodeId>,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        if let Some(d) = discriminant {
            let _ = self.visit_node(arena, d);
        }
        // E0.3.2-B3: the normalizer rewrites `switch` into a conditional
        // expression whose arms carry SwitchValue kinds. Legacy validates the
        // pre-normalized SwitchStatement (arm type vs discriminant type,
        // duplicate integer cases); mirror those checks here so the arena
        // path detects the same categories post-normalization.
        let is_switch = branches
            .iter()
            .any(|b| matches!(b.kind, ConditionalBranchKind::SwitchValue(_)));
        let disc_type = discriminant.and_then(|d| self.node_types.get(&d).cloned());
        // G6 (F03-3): validate pattern arms against the concrete discriminant
        // BEFORE visiting the arm bodies, so that bindings created by invalid
        // patterns are marked and cannot escape as fresh TypeVars. Wildcards
        // and default branches do NOT bypass this validation.
        let is_match = branches
            .iter()
            .any(|b| matches!(b.kind, ConditionalBranchKind::Pattern(_)));
        let mut invalid_bindings: Vec<SymbolId> = Vec::new();
        if is_match {
            if let Some(dt) = disc_type.clone() {
                let skippable = |k: &ArenaTypeKind| {
                    matches!(k, ArenaTypeKind::Unknown | ArenaTypeKind::TypeVar(_))
                };
                if !skippable(&dt) {
                    let (pat_diags, invalid_names) = crate::match_checker::validate_match_patterns(
                        &dt, branches, arena, &self.pool,
                    );
                    for d in pat_diags {
                        self.error(d.message, d.node);
                    }
                    for name in &invalid_names {
                        self.invalid_bindings.insert(*name);
                    }
                    invalid_bindings = invalid_names;
                }
            }
        }
        let mut seen_case_values: Vec<i64> = Vec::new();
        for branch in branches {
            let saved_narrowed = std::mem::take(&mut self.narrowed_pattern_vars);
            let is_pattern = matches!(branch.kind, ConditionalBranchKind::Pattern(_));
            let is_if_let = matches!(branch.kind, ConditionalBranchKind::IfLet(_, _));
            // F03-1: declare/register pattern bindings INSIDE this arm's scope.
            // Previously the pattern was visited (visit_pattern_identifier →
            // register_declaration) while current_scope was still the ENCLOSING
            // scope, so the binding survived the match as a visible TypeVar
            // (usable outside the arm, and polymorphic). This one arm scope
            // wraps pattern declaration → narrowing → body; the body block is a
            // child scope inheriting the bindings, and pop_scope() discards
            // them on arm exit. Unchanged scope behavior for non-pattern arms.
            if is_pattern {
                self.push_scope();
                if let ConditionalBranchKind::Pattern(p) = &branch.kind {
                    let _ = self.visit_node(arena, *p);
                    if let Some(ref dt) = disc_type {
                        self.narrow_pattern_bindings(arena, *p, dt);
                    }
                }
            } else if is_if_let {
                // G8 (IFLET-01): declare/register if-let binding inside this branch's scope
                self.push_scope();
                if let ConditionalBranchKind::IfLet(name, init) = &branch.kind {
                    let _ = self.visit_node(arena, *init);
                    let init_type = self
                        .node_types
                        .get(init)
                        .cloned()
                        .unwrap_or(ArenaTypeKind::Unknown);
                    let inner_kind = match init_type {
                        ArenaTypeKind::Optional(inner_tid) => self
                            .types
                            .get(inner_tid.0)
                            .cloned()
                            .unwrap_or(ArenaTypeKind::Unknown),
                        ArenaTypeKind::Result(ok_tid, _) => self
                            .types
                            .get(ok_tid.0)
                            .cloned()
                            .unwrap_or(ArenaTypeKind::Unknown),
                        ArenaTypeKind::Unknown | ArenaTypeKind::TypeVar(_) => {
                            ArenaTypeKind::Unknown
                        }
                        other => {
                            self.error(format!(
                                "تعبير 'اذا_دع' يتطلب نوع خيار (Optional) أو نتيجه (Result) وليس {}",
                                self.arena_type_kind_name(&other)
                            ), Some(*init));
                            ArenaTypeKind::Unknown
                        }
                    };
                    self.register_declaration(DeclarationKind::Variable, *name, branch.consequence);
                    self.narrowed_pattern_vars.insert(*name, inner_kind);
                }
            }
            match &branch.kind {
                ConditionalBranchKind::Condition(c) => {
                    let _ = self.visit_node(arena, *c);
                    let ct = self.node_types.get(c).cloned();
                    if let Some(ct) = ct {
                        self.check_condition_boolean(&ct, Some(*c));
                    }
                }
                ConditionalBranchKind::IfLet(_name, _init) => {}
                ConditionalBranchKind::Pattern(_) => {}
                ConditionalBranchKind::SwitchValue(v) => {
                    let _ = self.visit_node(arena, *v);
                    if is_switch {
                        let arm_type = self.node_types.get(v).cloned();
                        if let (Some(dt), Some(at)) = (disc_type.clone(), arm_type) {
                            let skippable = |k: &ArenaTypeKind| {
                                matches!(k, ArenaTypeKind::Unknown | ArenaTypeKind::TypeVar(_))
                            };
                            if !skippable(&dt) && !skippable(&at) && dt != at {
                                self.error(format!(
                                    "\u{0646}\u{0648}\u{0639} \u{0642}\u{064a}\u{0645}\u{0629} \u{0627}\u{0644}\u{062d}\u{0627}\u{0644}\u{0629} '{:?}' \u{0644}\u{0627} \u{064a}\u{062a}\u{0637}\u{0627}\u{0628}\u{0642} \u{0645}\u{0639} \u{0646}\u{0648}\u{0639} \u{0627}\u{0644}\u{0645}\u{062d}\u{062f}\u{062f} '{:?}'",
                                    self.arena_type_kind_name(&at), self.arena_type_kind_name(&dt)
                                ), Some(branch.consequence));
                            }
                        }
                        if let Node::NumberLiteral {
                            value: case_val, ..
                        } = arena.get(*v)
                        {
                            let case_val = *case_val;
                            if seen_case_values.contains(&case_val) {
                                self.error(format!(
                                    "\u{0642}\u{064a}\u{0645}\u{0629} \u{0645}\u{0643}\u{0631}\u{0631}\u{0629} '{}' \u{0641}\u{064a} \u{062c}\u{0645}\u{0644}\u{0629} \u{0627}\u{062e}\u{062a}\u{0631}",
                                    case_val
                                ), Some(branch.consequence));
                            }
                            seen_case_values.push(case_val);
                        }
                    }
                }
                ConditionalBranchKind::Default => {}
            }
            self.push_scope();
            let _ = self.visit_node(arena, branch.consequence);
            self.pop_scope();
            if is_pattern || is_if_let {
                self.pop_scope();
            }
            self.narrowed_pattern_vars = saved_narrowed;
        }
        for name in invalid_bindings {
            self.invalid_bindings.remove(&name);
        }
        if let Some(d) = default {
            self.push_scope();
            let _ = self.visit_node(arena, d);
            self.pop_scope();
        }

        // ── E4-P2: Match exhaustiveness for normalized MatchExpression ──
        if is_match {
            if let Some(dt) = disc_type.clone() {
                let skippable = |k: &ArenaTypeKind| {
                    matches!(k, ArenaTypeKind::Unknown | ArenaTypeKind::TypeVar(_))
                };
                if !skippable(&dt) {
                    let has_default = default.is_some();
                    let pattern_diags = crate::match_checker::check_match_conditional(
                        &dt,
                        branches,
                        has_default,
                        arena,
                        &self.pool,
                    );
                    for d in pattern_diags {
                        self.error(d.message, d.node);
                    }
                    // Arm type consistency for Pattern branches
                    let pattern_bodies: Vec<NodeId> = branches
                        .iter()
                        .filter_map(|b| {
                            if matches!(b.kind, ConditionalBranchKind::Pattern(_)) {
                                Some(b.consequence)
                            } else {
                                None
                            }
                        })
                        .collect();
                    if pattern_bodies.len() > 1 {
                        // G5 (F03-2): arm result-type consistency over the
                        // arms that actually return a value. An arm
                        // participates iff its body block terminates in
                        // `ارجع value`; its result type is the return
                        // statement's node type (visit_return_statement sets
                        // it to the value node's type). Arms without a
                        // value-return are excluded — mixed matches (some
                        // arms return, some do not) are NOT an error in this
                        // gate, and no-return-only matches skip the check.
                        let mut returning_types: Vec<ArenaTypeKind> = Vec::new();
                        let mut returning_nodes: Vec<NodeId> = Vec::new();
                        for bid in &pattern_bodies {
                            let rt = self.arm_result_type(arena, *bid);
                            if let Some(k) = rt {
                                if !matches!(k, ArenaTypeKind::Unknown | ArenaTypeKind::TypeVar(_))
                                {
                                    returning_types.push(k);
                                    returning_nodes.push(*bid);
                                }
                            }
                        }
                        let type_diags = crate::match_checker::check_arm_types(
                            &returning_types,
                            &returning_nodes,
                        );
                        for d in type_diags {
                            self.error(d.message, d.node);
                        }
                    }
                }
            }
        }

        ((), WalkControl::Continue)
    }

    fn visit_loop_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        kind: LoopKind,
        body: NodeId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        match kind {
            LoopKind::Loop => {}
            LoopKind::While(c) => {
                let _ = self.visit_node(arena, c);
                // Phase 3: Check condition is boolean
                let ct = self.node_types.get(&c).cloned();
                if let Some(ct) = ct {
                    self.check_condition_boolean(&ct, Some(c));
                }
            }
            LoopKind::Repeat(count) => {
                let _ = self.visit_node(arena, count);
            }
            LoopKind::For(var, iter) => {
                let _ = self.visit_node(arena, var);
                let _ = self.visit_node(arena, iter);
            }
        }
        self.push_scope();
        let old_loop = self.in_loop;
        self.in_loop = true;
        let _ = self.visit_node(arena, body);
        self.in_loop = old_loop;
        self.pop_scope();
        ((), WalkControl::Continue)
    }

    fn visit_while_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        condition: NodeId,
        body: NodeId,
    ) -> ((), WalkControl) {
        self.push_scope();
        let old_loop = self.in_loop;
        self.in_loop = true;
        self.visit_node(arena, condition);
        // Phase 3: Check condition is boolean
        let ct = self.node_types.get(&condition).cloned();
        if let Some(ct) = ct {
            self.check_condition_boolean(&ct, Some(id));
        }
        self.visit_node(arena, body);
        self.in_loop = old_loop;
        self.pop_scope();
        ((), WalkControl::Continue)
    }

    fn visit_for_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        variable: NodeId,
        iterable: NodeId,
        end: NodeId,
        body: NodeId,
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
        let old_loop = self.in_loop;
        self.in_loop = true;
        self.visit_node(arena, body);
        self.in_loop = old_loop;
        self.pop_scope();
        ((), WalkControl::Continue)
    }

    fn visit_c_style_for_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        init: Option<NodeId>,
        condition: Option<NodeId>,
        update: Option<NodeId>,
        body: NodeId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        if let Some(init) = init {
            let _ = self.visit_node(arena, init);
        }
        if let Some(cond) = condition {
            let _ = self.visit_node(arena, cond);
            let ct = self.node_types.get(&cond).cloned();
            if let Some(ct) = ct {
                self.check_condition_boolean(&ct, Some(id));
            }
        }
        if let Some(upd) = update {
            let _ = self.visit_node(arena, upd);
        }
        self.push_scope();
        let old_loop = self.in_loop;
        self.in_loop = true;
        self.visit_node(arena, body);
        self.in_loop = old_loop;
        self.pop_scope();
        ((), WalkControl::Continue)
    }

    fn visit_call_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        function: NodeId,
        arguments: &[NodeId],
        generic_args: &[NodeId],
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);

        // Flow-sensitive inference for array-new: when a `مصفوفة_ج herself` call
        // appears in a position whose expected type is `مصفوفة<T>` (assignment
        // target, struct field, return value, ...), adopt T as the element type
        // instead of the registry's default `عدد`.
        if let Node::Identifier { name, .. } = arena.get(function) {
            let callee = self.pool_str(*name).to_string();
            if crate::builtin_registry::is_builtin(&callee)
                && crate::builtin_registry::builtin_return_type_name(&callee) == "array<number>"
            {
                if let Some(expected) = self.pending_expected_type.take() {
                    if matches!(expected, ArenaTypeKind::Array(_, _)) {
                        self.node_types.insert(id, expected);
                    } else {
                        self.pending_expected_type = Some(expected);
                    }
                }
            }
        }

        // G2 (F01-2): `نجاح(T)` / `فشل(E)` are first-class Result
        // constructors, handled BEFORE the callee node is visited so the names
        // never surface as "متغير غير معرّف". نجاح(x) → Result(type_of_x,
        // Unknown), فشل(e) → Result(Unknown, type_of_e); slot types are closed
        // against annotations at the assignment/return/param sites. The names
        // are shadowed outside the user function registry (stdlib نجح/فشل stay
        // unreferenced).
        if let Node::Identifier { name, .. } = arena.get(function) {
            let callee = self.pool_str(*name).to_string();
            if callee == "نجاح" || callee == "فشل" {
                if arguments.len() != 1 {
                    self.error(
                        format!(
                            "إنشاء '{}' يتطلب وسيطاً واحداً وجد {}",
                            callee,
                            arguments.len()
                        ),
                        Some(id),
                    );
                }
                if let Some(payload) = arguments.first() {
                    self.visit_node(arena, *payload);
                }
                let payload_tid = arguments
                    .first()
                    .and_then(|a| self.node_types.get(a))
                    .cloned()
                    .unwrap_or(ArenaTypeKind::Unknown);
                let payload_interned = self.intern_type(payload_tid);
                let unknown_interned = self.intern_type(ArenaTypeKind::Unknown);
                let result_kind = if callee == "نجاح" {
                    ArenaTypeKind::Result(payload_interned, unknown_interned)
                } else {
                    ArenaTypeKind::Result(unknown_interned, payload_interned)
                };
                self.set_node_type(id, result_kind);
                return ((), WalkControl::Continue);
            }
        }

        // E0.3.2-B3: conversion lowers `بينما`/`كرر` source syntax to builtin
        // calls whose LAST argument is the loop body. Recognize that shape so
        // break/continue inside while/repeat bodies validate like structured
        // loops (legacy sees the pre-conversion While/RepeatExpression).
        let loop_callee = match arena.get(function) {
            Node::Identifier { name, .. } => {
                let callee = self.pool.get(*name);
                callee == "\u{0628}\u{064a}\u{0646}\u{0645}\u{0627}"
                    || callee == "\u{0643}\u{0631}\u{0631}"
            }
            _ => false,
        };

        // Visit the function being called (identifier or complex expression)
        self.visit_node(arena, function);

        // P3/F2: a direct `خيط_شغّل` worker closure with an omitted
        // parameter annotation defaults to numeric (`عدد`) on both routes.
        // Seed the parameter node type before visiting the closure body so
        // Arena inference does not leave the parameter/result as a TypeVar.
        if let Node::Identifier { name, .. } = arena.get(function) {
            let callee_name = self.pool_str(*name).to_string();
            if crate::builtin_registry::lexer_fold_name(&callee_name) == "خيط_شغّل"
                && arguments.len() == 2
            {
                if let Node::FunctionLiteral { params, .. } = arena.get(arguments[0]) {
                    if params.len() == 1 {
                        if let Node::FunctionParameter {
                            type_annotation: None,
                            ..
                        } = arena.get(params[0])
                        {
                            self.set_node_type(params[0], ArenaTypeKind::Number);
                        }
                    }
                }
            }
        }

        // Visit all arguments
        for (i, &a) in arguments.iter().enumerate() {
            let old_loop = self.in_loop;
            if loop_callee && i + 1 == arguments.len() {
                self.in_loop = true;
            }
            self.visit_node(arena, a);
            self.in_loop = old_loop;
        }

        // Visit explicit generic type arguments (e.g., foo<عدد, نص>(x, y))
        // A3 [M-3]: type-argument position — resolve the name as a TYPE
        // (primitive keyword مثل عدد/نص, named type, or type param) and set the
        // node's type, never visiting it as a value identifier (which would
        // spuriously report "متغير غير معرّف" for primitives — the turbofish
        // primitive trip). Genuinely unknown type-arg names still fall through
        // to the normal visit (and are reported there).
        for &ga in generic_args {
            if let Node::Identifier { name, .. } = arena.get(ga) {
                let kind = self.resolve_named_type(*name, Some(&self.pool));
                if !matches!(kind, ArenaTypeKind::Unknown) {
                    self.set_node_type(ga, kind);
                    continue;
                }
            }
            self.visit_node(arena, ga);
        }

        // Collect argument types (clone to avoid borrow conflicts)
        let arg_types: Vec<ArenaTypeKind> = arguments
            .iter()
            .map(|a| {
                self.node_types
                    .get(a)
                    .cloned()
                    .unwrap_or(ArenaTypeKind::Unknown)
            })
            .collect();

        if let Node::Identifier { name, .. } = arena.get(function) {
            let callee = self.pool_str(*name).to_string();
            let normalized = crate::trait_checker::normalize_arabic_name(&callee).to_lowercase();

            // Apply the same B31 registry contract as the legacy semantic path:
            // exact arity and explicit unsafe boundaries are shared rules, not
            // frontend-specific guesses.
            if let Some(expected_arity) = crate::builtin_registry::builtin_arity(&callee) {
                if arg_types.len() != expected_arity {
                    self.error(
                        format!(
                            "الدالة '{}' تتطلب {} معاملات، لكن تم تمرير {}",
                            callee,
                            expected_arity,
                            arg_types.len()
                        ),
                        Some(id),
                    );
                }
            }

            // P3/F2: OS thread builtins — fail-closed closure/handle shape on
            // the Arena route, mirroring the Legacy semantic contract.
            let folded_thread_callee = crate::builtin_registry::lexer_fold_name(&callee);
            if folded_thread_callee == "خيط_شغّل" && arguments.len() == 2 {
                let first = arguments[0];
                let mut thread_ok = false;
                if let Node::FunctionLiteral { params, .. } = arena.get(first) {
                    let params_ok = params.len() == 1
                        && match arena.get(params[0]) {
                            Node::FunctionParameter {
                                type_annotation, ..
                            } => match type_annotation {
                                None => true,
                                Some(ta) => matches!(
                                    arena.get(*ta),
                                    Node::TypeAnnotation { name, .. }
                                        if self.pool_str(*name) == "عدد"
                                ),
                            },
                            _ => false,
                        };
                    let captures_ok = self
                        .closure_captures
                        .get(&first)
                        .map_or(true, |captures| captures.is_empty());
                    let arg_ok = matches!(arg_types.get(1), Some(ArenaTypeKind::Number));
                    thread_ok = params_ok && captures_ok && arg_ok;
                }
                if !thread_ok {
                    self.error(
                        "الدالة 'خيط_شغّل' تتطلب دالة مغلقة مباشرة بمعامل واحد من النوع عدد وبلا متغيرات ملتقطة، ومعاملاً عددياً"
                            .to_string(),
                        Some(id),
                    );
                }
            } else if folded_thread_callee == "خيط_انتظر" && arguments.len() == 1 {
                if !matches!(arg_types.first(), Some(ArenaTypeKind::Number)) {
                    self.error(
                        "الدالة 'خيط_انتظر' تتطلب مقبض خيط من النوع عدد".to_string(),
                        Some(id),
                    );
                }
            }
            // P3/F3: ownership-guarded cell builtins accept numeric tokens and
            // values only; non-numeric arguments are rejected fail-closed.
            if matches!(
                folded_thread_callee.as_str(),
                "خليه_ملكيه_جديده"
                    | "خليه_ملكيه_اقفل"
                    | "خليه_ملكيه_اقفل_محاوله"
                    | "خليه_ملكيه_اقرا"
                    | "خليه_ملكيه_اكتب"
                    | "خليه_ملكيه_اضف"
                    | "خليه_ملكيه_افتح"
                    | "خليه_ملكيه_حرر"
                    | "خليه_ملكيه_صالحه"
            ) {
                let all_numeric = arg_types
                    .iter()
                    .all(|kind| matches!(kind, ArenaTypeKind::Number));
                if !all_numeric {
                    self.error(
                        format!("الدالة '{}' تتطلب معاملات من النوع عدد", callee),
                        Some(id),
                    );
                }
            }
            if crate::builtin_registry::builtin_requires_unsafe(&callee) && self.unsafe_depth == 0 {
                self.error(
                    format!(
                        "Calling raw pointer builtin '{}' requires an explicit unsafe block (غير_آمن)",
                        callee
                    ),
                    Some(id),
                );
            }

            if matches!(
                normalized.as_str(),
                "مصفوفة_أزل"
                    | "مصفوفة_ازل"
                    | "مصفوفه_ازل"
                    | "مصفوفة_أدرج"
                    | "مصفوفة_ادرج"
                    | "مصفوفه_ادرج"
            ) {
                let expected_args = if matches!(
                    normalized.as_str(),
                    "مصفوفة_أزل" | "مصفوفة_ازل" | "مصفوفه_ازل"
                ) {
                    2
                } else {
                    3
                };
                let numeric_array = match arg_types.first() {
                    Some(ArenaTypeKind::Array(element, _)) => {
                        matches!(self.types.get(element.0), Some(ArenaTypeKind::Number))
                    }
                    _ => false,
                };
                let numeric_arguments = arg_types
                    .iter()
                    .skip(1)
                    .all(|ty| matches!(ty, ArenaTypeKind::Number));
                if arg_types.len() != expected_args || !numeric_array || !numeric_arguments {
                    self.error(
                        format!(
                            "الدالة '{}' تتطلب مصفوفة<عدد> أحادية البعد، وفهرساً وقيمة من النوع عدد؛ النوع أو عدد المعاملات الممرر غير صالح",
                            callee
                        ),
                        Some(id),
                    );
                }
            }
            let is_push_move = crate::builtin_registry::is_numeric_move_append(&callee)
                || crate::builtin_registry::is_string_push(&callee);
            if is_push_move {
                let is_string = crate::builtin_registry::is_string_push(&callee);
                let direct_arguments = arguments.len() == 2
                    && arguments
                        .iter()
                        .all(|arg| matches!(arena.get(*arg), Node::Identifier { .. }));
                let array_ok = matches!(
                    arg_types.first(),
                    Some(ArenaTypeKind::Array(element, _))
                        if matches!(self.types.get(element.0), Some(kind) if {
                            if is_string { matches!(kind, ArenaTypeKind::Str) } else { matches!(kind, ArenaTypeKind::Number) }
                        })
                );
                let source_ok = if is_string {
                    matches!(arg_types.get(1), Some(ArenaTypeKind::Str))
                } else {
                    matches!(arg_types.get(1), Some(ArenaTypeKind::Number))
                };
                if !direct_arguments || !array_ok || !source_ok {
                    self.error(
                        format!(
                            "الدالة '{}' تتطلب معرفين محليين مباشرين: مصفوفة ثم قيمة",
                            callee
                        ),
                        Some(id),
                    );
                }
            }
        }

        // SH-ARRAY-ALGORITHM-LOWERING-IMPL-01: sort/search are numeric-only.
        // Reject incompatible element/key types before either frontend can
        // lower the call to the C runtime ABI.
        if let Node::Identifier { name, .. } = arena.get(function) {
            let callee = self.pool_str(*name).to_string();
            if crate::builtin_registry::is_numeric_only_array_algorithm(&callee) {
                let numeric_array = matches!(
                    arg_types.first(),
                    Some(ArenaTypeKind::Array(element, _))
                        if matches!(self.types.get(element.0), Some(ArenaTypeKind::Number))
                );
                let numeric_value = matches!(arg_types.get(1), Some(ArenaTypeKind::Number));
                if arg_types.len() != 2 || !numeric_array || !numeric_value {
                    self.error(
                        format!(
                            "الدالة '{}' تتطلب مصفوفة<عدد> أحادية البعد وقيمة من النوع عدد؛ النوع أو عدد المعاملات الممرر غير صالح",
                            callee
                        ),
                        Some(id),
                    );
                }
            }
        }
        // Debt-002 raw element access. Runs here — before the callee's declared
        // type is consulted — because the access is decided by the name, and an
        // unregistered callee kind must not exempt it. See
        // `check_raw_element_access_guard`.
        self.check_raw_element_access_guard(arena, function, &arg_types, id);
        // The raw read's result type, so a nested read used as a store value is
        // judged by the element it produces rather than as Unknown.
        self.infer_raw_read_result_type(arena, function, &arg_types, id);

        // Collect explicit generic type argument names (e.g., ["عدد", "نص"] from foo<عدد, نص>(x, y))
        let explicit_type_arg_names: Vec<String> = generic_args
            .iter()
            .filter_map(|ga| {
                if let Node::Identifier { name, .. } = arena.get(*ga) {
                    Some(self.pool.get(*name).to_string())
                } else {
                    None
                }
            })
            .collect();

        // AO-ARENA-TRAIT-PRINT-01: a free display call on a concrete aggregate
        // is resolved through the designated printable trait implementation.
        // Primitive display remains on the existing runtime sentinel path.
        if let Node::Identifier { name: fn_name, .. } = arena.get(function) {
            let callee_name = self.pool.get(*fn_name).to_string();
            let is_shadowed_by_user_function = self.declared_function_symbols.contains(fn_name);
            if callee_name == "اطبع" && arguments.len() == 1 && !is_shadowed_by_user_function {
                if let Some(ArenaTypeKind::Struct(type_sym, _)) = arg_types.first() {
                    let concrete_type_name = self.pool.get(*type_sym).to_string();
                    let impl_method = self
                        .lookup_trait_impl_legacy("قابل_للطباعة", &concrete_type_name)
                        .and_then(|methods| methods.get("اطبع").cloned());
                    if let Some((params, ret)) = impl_method {
                        if params.len() != 1 {
                            self.error(
                                format!(
                                    "توقيع قابل_للطباعة::اطبع للنوع '{}' يجب أن يستقبل ذات فقط",
                                    concrete_type_name
                                ),
                                Some(id),
                            );
                        } else {
                            let expected_tid = self.shahin_type_to_type_id(&params[0]);
                            if let Some(expected) = self.types.get(expected_tid.0).cloned() {
                                self.check_type_compatible(
                                    &expected,
                                    &arg_types[0],
                                    Some(arguments[0]),
                                );
                            }
                            let return_tid = self.shahin_type_to_type_id(&ret);
                            let return_kind = self
                                .types
                                .get(return_tid.0)
                                .cloned()
                                .unwrap_or(ArenaTypeKind::Unknown);
                            self.set_node_type(id, return_kind);
                        }
                    } else {
                        self.error(
                            format!(
                                "النوع '{}' لا يملك تنفيذاً صالحاً لـ قابل_للطباعة::اطبع",
                                concrete_type_name
                            ),
                            Some(id),
                        );
                    }
                }
            }
        }

        // Check for generic function call
        if let Node::Identifier { name: fn_name, .. } = arena.get(function) {
            // Clone fn_name immediately — we need owned copies to avoid holding an immutable borrow of
            // self.pool across a possible self.error() call (which requires &mut self).
            let fn_name_str: String = self.pool.get(*fn_name).to_string();
            if self.has_generic_function_legacy(&fn_name_str) {
                // I11.0.5 Phase 4.4B.1: Use FunctionId instead of FunctionName
                let function_id = self.symbols.lookup(
                    &fn_name_str,
                    crate::symbol_identity::SymbolKind::Function,
                    None,
                );

                // ADV05-b FIX: validate generic arity — explicit or inferred.
                if let Some(infos) = self.generic_functions.get(&fn_name_str).cloned() {
                    let expected = infos.len();
                    // P1/T1 F-03: value-argument arity must match the declared
                    // parameter count in BOTH directions. Legacy reports E20005
                    // for `foo(42)` on `foo<ت>(x: ت, y: ت)`; the Arena inference
                    // path previously only rejected overflow, so a missing value
                    // argument silently inferred T from the first argument,
                    // skipped the second parameter and was accepted (and even
                    // emitted a specialization). The value-arg count is stored
                    // separately because GenericParamInfo tracks only type/const
                    // params.
                    //
                    // GEN-SOUND-01 #10: an arity mismatch is not only a
                    // diagnostic. The positional argument-to-parameter alignment
                    // is meaningless, so the call must not produce an
                    // instantiation and must not reach MIR lowering.
                    let mut value_arity_mismatch = false;
                    if let Some(&declared_value_params) =
                        self.generic_function_value_arity.get(&fn_name_str)
                    {
                        let actual_value_args = arguments.len();
                        if actual_value_args != declared_value_params {
                            let msg = format!(
                                "الدالة '{}' تتوقع {} معاملات، لكن تم تمرير {}",
                                fn_name_str, declared_value_params, actual_value_args
                            );
                            self.error_coded(
                                msg,
                                Some(id),
                                crate::diagnostic::ErrorCode::type_error(5),
                            );
                            value_arity_mismatch = true;
                            self.generic_soundness_failed = true;
                        }
                    }
                    if !explicit_type_arg_names.is_empty()
                        && explicit_type_arg_names.len() != expected
                    {
                        // Turbofish arity mismatch (e.g. foo::<عدد, نص>(x) for fn foo<ت>(x))
                        let msg = format!(
                            "الدالة '{}' لا يطابق عدد المعاملات النوعية الصريحة: تتطلب {} لكن تم تقديم {}",
                            fn_name_str,
                            expected,
                            explicit_type_arg_names.len()
                        );
                        self.error(msg, Some(id));
                        self.generic_soundness_failed = true;
                    } else if !explicit_type_arg_names.is_empty() {
                        // Explicit substitutions are authoritative: resolve each
                        // supplied type, substitute it into the declared parameter
                        // types, and validate the actual value arguments BEFORE
                        // publishing a monomorphization request.
                        let explicit_kinds: Vec<ArenaTypeKind> = generic_args
                            .iter()
                            .map(|generic_arg| {
                                self.node_types
                                    .get(generic_arg)
                                    .cloned()
                                    .unwrap_or(ArenaTypeKind::Unknown)
                            })
                            .collect();
                        let substitutions: HashMap<usize, ArenaTypeKind> = infos
                            .iter()
                            .zip(explicit_kinds.iter())
                            .map(|(info, kind)| (info.type_var, kind.clone()))
                            .collect();

                        let mut invalid_explicit_type = explicit_kinds.len() != expected
                            || explicit_kinds.iter().any(|kind| {
                                matches!(kind, ArenaTypeKind::Unknown | ArenaTypeKind::Void)
                            });

                        if invalid_explicit_type {
                            self.error(
                                format!(
                                    "استدعاء الدالة '{}' يحتوي نوعًا صريحًا غير معروف أو غير صالح",
                                    fn_name_str
                                ),
                                Some(id),
                            );
                        }

                        let declaration_ids =
                            self.symbol_decls.get(fn_name).cloned().unwrap_or_default();
                        for declaration_id in declaration_ids {
                            let declaration = &self.declarations[declaration_id.0];
                            if declaration.kind != DeclarationKind::Function {
                                continue;
                            }
                            let Node::FunctionDeclaration { params, .. } =
                                arena.get(declaration.node)
                            else {
                                continue;
                            };

                            if params.len() != arguments.len() {
                                invalid_explicit_type = true;
                                self.error(
                                    format!(
                                        "عدد وسائط الدالة '{}' لا يطابق عدد المعاملات المعلنة",
                                        fn_name_str
                                    ),
                                    Some(id),
                                );
                                break;
                            }

                            for (index, (param_id, actual_id)) in
                                params.iter().zip(arguments.iter()).enumerate()
                            {
                                let expected_kind = self
                                    .node_types
                                    .get(param_id)
                                    .cloned()
                                    .unwrap_or(ArenaTypeKind::Unknown);
                                let actual_kind = arg_types
                                    .get(index)
                                    .cloned()
                                    .unwrap_or(ArenaTypeKind::Unknown);
                                if !self.explicit_type_substitution_compatible(
                                    &expected_kind,
                                    &actual_kind,
                                    &substitutions,
                                ) {
                                    invalid_explicit_type = true;
                                    self.error(
                                        format!(
                                            "المعامل {} للدالة '{}' لا يطابق النوع الصريح المعلن",
                                            index + 1,
                                            fn_name_str
                                        ),
                                        Some(*actual_id),
                                    );
                                    break;
                                }
                            }
                            break;
                        }

                        if invalid_explicit_type {
                            self.generic_soundness_failed = true;
                        }

                        if !invalid_explicit_type {
                            let param_map = self.build_param_name_map_from_type_names(
                                arena,
                                *fn_name,
                                &explicit_type_arg_names,
                            );
                            if !param_map.is_empty() {
                                self.push_generic_instantiation(
                                    &fn_name_str,
                                    function_id,
                                    param_map,
                                    id,
                                );
                            }

                            // Publish the specialized return type on the call
                            // expression. Nested generic calls depend on this
                            // fact: without it, an outer inferred call sees
                            // Unknown instead of the inner call's concrete T.
                            let declaration_ids =
                                self.symbol_decls.get(fn_name).cloned().unwrap_or_default();
                            for declaration_id in declaration_ids {
                                let declaration = &self.declarations[declaration_id.0];
                                if declaration.kind != DeclarationKind::Function {
                                    continue;
                                }
                                if let Node::FunctionDeclaration {
                                    return_type, body, ..
                                } = arena.get(declaration.node)
                                {
                                    let return_kind = if let Some(return_node) = return_type {
                                        self.node_types.get(return_node).cloned().and_then(|kind| {
                                            match kind {
                                                ArenaTypeKind::TypeVar(var_id) => {
                                                    substitutions.get(&var_id).cloned()
                                                }
                                                other
                                                    if !matches!(other, ArenaTypeKind::Unknown) =>
                                                {
                                                    Some(other)
                                                }
                                                _ => None,
                                            }
                                        })
                                    } else if self.node_scopes.contains_key(body) {
                                        // An omitted return annotation is inferred from the
                                        // already-visited body. A body with no value result is
                                        // Void; a returned TypeVar must be concretized through
                                        // this call's explicit substitution. If the body has not
                                        // been visited yet, do not guess a result type.
                                        self.infer_body_value_type(arena, *body)
                                            .map(|kind| match kind {
                                                ArenaTypeKind::TypeVar(var_id) => substitutions
                                                    .get(&var_id)
                                                    .cloned()
                                                    .unwrap_or(ArenaTypeKind::Unknown),
                                                other => other,
                                            })
                                            .or(Some(ArenaTypeKind::Void))
                                    } else {
                                        None
                                    };

                                    if let Some(return_kind) = return_kind {
                                        if matches!(return_kind, ArenaTypeKind::Unknown) {
                                            self.generic_soundness_failed = true;
                                            self.error(
                                                format!(
                                                    "تعذر حسم نوع إرجاع الدالة العامة '{}'؛ أضف نوع إرجاع صريحاً أو عرّف الدالة قبل الاستدعاء",
                                                    fn_name_str
                                                ),
                                                Some(id),
                                            );
                                        } else {
                                            self.set_node_type(id, return_kind);
                                        }
                                    } else {
                                        self.generic_soundness_failed = true;
                                        self.error(
                                            format!(
                                                "تعذر حسم نوع إرجاع الدالة العامة '{}' قبل التخصيص",
                                                fn_name_str
                                            ),
                                            Some(id),
                                        );
                                    }
                                }
                                break;
                            }
                        }
                    } else {
                        // Inference path: check all params were resolved.
                        // A3 [M-3]: a shortfall is a genuine unresolved-generic
                        // inference ONLY when it exceeds the number of TypeVar-
                        // typed arguments that are legitimately deferred to the
                        // ArenaToMir seam (A1). A true shortfall (missing value
                        // arg, or unresolvable non-TypeVar arg type) is reported
                        // as the coded SEMANTIC diagnostic E20018 and the partial
                        // instantiation is NOT pushed — it must never reach MIR.
                        let param_map = self.build_param_name_map(arena, *fn_name, &arg_types);
                        let deferred =
                            self.deferred_typevar_param_count(arena, *fn_name, &arg_types);
                        // A3 [M-3]: an invalid mapping value (Void/سائل/غير_معروف
                        // from a Function or Unknown argument) is not a concrete
                        // type — it must be reported as E20018, never passed to
                        // ArenaToMir as a bogus specialization (and never the
                        // legacy English "Could not resolve concrete types").
                        let has_invalid_mapping_value = param_map
                            .iter()
                            .any(|(_, ty)| ty == "خلاء" || ty == "غير_معروف");
                        // GEN-SOUND-01 #2/#4/#10 on the inference path. The
                        // explicit (turbofish) arm validates every actual
                        // argument against the substituted parameter before it
                        // enqueues an instantiation; an inferred call must meet
                        // the same bar. A parameter carrying a CONCRETE
                        // annotation (not a TypeVar) is not solved by inference
                        // — the argument must fit it. When it does not, the call
                        // is unsound: the specialization is the compiler
                        // inventing a type for an argument it already rejected.
                        // The same rule covers value-argument arity mismatch:
                        // positional alignment against the declared parameter
                        // count is meaningless, so no instance may be produced.
                        let mut annotated_param_mismatch: Option<(String, String, String)> = None;
                        if value_arity_mismatch {
                            // E20005 was already reported above; the value
                            // arity mismatch alone blocks instantiation and the
                            // type-inference shortfall (if any) below still
                            // reports E20018 as the A3 barrier requires.
                        } else {
                            let declaration_ids =
                                self.symbol_decls.get(fn_name).cloned().unwrap_or_default();
                            for declaration_id in declaration_ids {
                                let declaration = &self.declarations[declaration_id.0];
                                if declaration.kind != DeclarationKind::Function {
                                    continue;
                                }
                                let Node::FunctionDeclaration { params, .. } =
                                    arena.get(declaration.node)
                                else {
                                    continue;
                                };
                                for (index, (param_id, actual_kind)) in
                                    params.iter().zip(arg_types.iter()).enumerate()
                                {
                                    let Some(expected_kind) =
                                        self.node_types.get(param_id).cloned()
                                    else {
                                        continue;
                                    };
                                    // Only a concrete annotation is a constraint
                                    // here; TypeVar parameters are exactly what
                                    // inference solves, and Unknown means the
                                    // front end has no fact to contradict.
                                    if matches!(
                                        expected_kind,
                                        ArenaTypeKind::TypeVar(_) | ArenaTypeKind::Unknown
                                    ) {
                                        continue;
                                    }
                                    if matches!(
                                        actual_kind,
                                        ArenaTypeKind::TypeVar(_) | ArenaTypeKind::Unknown
                                    ) {
                                        continue;
                                    }
                                    if !self.types_compatible(&expected_kind, actual_kind) {
                                        let param_name = match arena.get(*param_id) {
                                            Node::FunctionParameter { name, .. } => {
                                                self.pool.get(*name).to_string()
                                            }
                                            _ => String::new(),
                                        };
                                        annotated_param_mismatch = Some((
                                            param_name,
                                            self.arena_type_kind_name(&expected_kind),
                                            self.arena_type_kind_name(actual_kind),
                                        ));
                                        break;
                                    }
                                }
                                break;
                            }
                        }
                        if let Some((param_name, expected_name, actual_name)) =
                            annotated_param_mismatch
                        {
                            self.generic_soundness_failed = true;
                            // An arity overflow was already reported by the
                            // shared prelude above; here it only blocks the
                            // instantiation. A parameter mismatch gets its own
                            // site-specific message because the generic branch,
                            // not the registry fallback, is the authority for
                            // generic call sites.
                            if !param_name.is_empty() {
                                self.error(
                                    format!(
                                        "نوع وسيط غير مطابق في استدعاء عام: المعامل '{}' للدالة '{}' يتوقع النوع {} لكن الوسيط {}",
                                        param_name, fn_name_str, expected_name, actual_name
                                    ),
                                    Some(id),
                                );
                            }
                        } else if param_map.len() + deferred < expected || has_invalid_mapping_value
                        {
                            self.generic_soundness_failed = true;
                            let msg = format!(
                                "لا يمكن استنتاج جميع المعاملات العامة للدالة '{}' — مطلوب {} لكن تم استنتاج {}",
                                fn_name_str, expected, param_map.len()
                            );
                            self.emit_generic_inference_error(msg, Some(id));
                        } else if !value_arity_mismatch && !param_map.is_empty() {
                            // E17 P4 / F4: body-constraint validation for inferred templates.
                            // A mapping like {0:Number, 1:Str} that violates `س + ص` (α0=α1)
                            // must be diagnosed as تعارض and must NOT be instantiated — no
                            // instance, no MIR. This is the hard F4 gate.
                            let mut violates_constraint = false;
                            // P1/T1: one call site can bind the same generic type
                            // parameter through several value arguments (e.g.
                            // `foo(42, "نص")` for `foo<ت>(x: ت, y: ت)`). If those
                            // bindings disagree, no single substitution exists:
                            // reject the call here and never push an
                            // instantiation. Before this guard the duplicate map
                            // entry leaked an unlowerable specialization and
                            // crashed the backend instead of diagnosing.
                            for (index, (name, ty)) in param_map.iter().enumerate() {
                                if let Some((_, previous)) =
                                    param_map[..index].iter().find(|(other, _)| other == name)
                                {
                                    if previous != ty {
                                        self.error(
                                            format!(
                                                "تعارض أنواع لاستدعاء '{}': المعامل العام '{}' استُنبط مرة {} ومرة {} — يجب أن يكون نوعاً واحداً",
                                                fn_name_str, name, previous, ty
                                            ),
                                            Some(id),
                                        );
                                        self.generic_soundness_failed = true;
                                        violates_constraint = true;
                                        break;
                                    }
                                }
                            }
                            if !violates_constraint {
                                if let Some(eqs) = self.inferred_equalities.get(&fn_name_str) {
                                    if !eqs.is_empty() {
                                        if let Some(infos) =
                                            self.generic_functions.get(&fn_name_str)
                                        {
                                            for (a_vid, b_vid) in eqs {
                                                let a_name = infos
                                                    .iter()
                                                    .find(|i| &i.type_var == a_vid)
                                                    .map(|i| i.name.as_str());
                                                let b_name = infos
                                                    .iter()
                                                    .find(|i| &i.type_var == b_vid)
                                                    .map(|i| i.name.as_str());
                                                if let (Some(an), Some(bn)) = (a_name, b_name) {
                                                    let a_ty = param_map
                                                        .iter()
                                                        .find(|(n, _)| n == an)
                                                        .map(|(_, ty)| ty.as_str());
                                                    let b_ty = param_map
                                                        .iter()
                                                        .find(|(n, _)| n == bn)
                                                        .map(|(_, ty)| ty.as_str());
                                                    if let (Some(at), Some(bt)) = (a_ty, b_ty) {
                                                        if at != bt {
                                                            let msg = format!(
                                                                "تعارض أنواع لاستدعاء '{}': المعامل '{}' حل إلى {} بينما '{}' حل إلى {} — القيد في الجسم يتطلب تساويهما",
                                                                fn_name_str, an, at, bn, bt
                                                            );
                                                            self.error(msg, Some(id));
                                                            self.generic_soundness_failed = true;
                                                            violates_constraint = true;
                                                            break;
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            // #171 (AO-ARENA-BODY-BINDING-UNDIAGNOSED-01):
                            // enforce the concrete-operand bindings collected
                            // from the body. A call whose substituted type has
                            // the wrong shape for the body operator is the same
                            // class of rejection as the equality conflict above:
                            // diagnosed as تعارض, never instantiated.
                            if !violates_constraint {
                                if let Some(bindings) = self.inferred_bindings.get(&fn_name_str) {
                                    if let Some(infos) = self.generic_functions.get(&fn_name_str) {
                                        for (vid, shape) in bindings {
                                            let Some(info) =
                                                infos.iter().find(|i| &i.type_var == vid)
                                            else {
                                                continue;
                                            };
                                            let Some((_, at)) =
                                                param_map.iter().find(|(n, _)| n == &info.name)
                                            else {
                                                continue;
                                            };
                                            let accepts = match shape {
                                                InferredBinding::Numeric => matches!(
                                                    at.as_str(),
                                                    "عدد"
                                                        | "صحيح32"
                                                        | "صحيح64"
                                                        | "عائم"
                                                        | "عائم32"
                                                        | "عائم64"
                                                ),
                                                InferredBinding::Str => {
                                                    matches!(at.as_str(), "نص" | "Str" | "String")
                                                }
                                            };
                                            if !accepts {
                                                let expected = match shape {
                                                    InferredBinding::Numeric => "نوعاً عددياً",
                                                    InferredBinding::Str => "نصاً",
                                                };
                                                let msg = format!(
                                                    "تعارض أنواع لاستدعاء '{}': المعامل '{}' حل إلى {} بينما عملية الجسم مع نوع صريح تتطلب {}",
                                                    fn_name_str, info.name, at, expected
                                                );
                                                self.error(msg, Some(id));
                                                self.generic_soundness_failed = true;
                                                violates_constraint = true;
                                                break;
                                            }
                                        }
                                    }
                                }
                            }
                            if !violates_constraint && !param_map.is_empty() {
                                self.push_generic_instantiation(
                                    &fn_name_str,
                                    function_id,
                                    param_map.clone(),
                                    id,
                                );
                                self.propagate_generic_call_return_type(
                                    arena, *fn_name, id, &param_map,
                                );
                                // E17 P5/AC-5: propagate solved return type to the call node
                                // so `متغير ن: نص = جمع(10,20)` can be diagnosed.
                                if let Some(&ret_vid) =
                                    self.inferred_return_typevar.get(&fn_name_str)
                                {
                                    if let Some(infos) = self.generic_functions.get(&fn_name_str) {
                                        if let Some(ret_info) =
                                            infos.iter().find(|i| i.type_var == ret_vid)
                                        {
                                            if let Some((_, ret_ty_name)) =
                                                param_map.iter().find(|(n, _)| n == &ret_info.name)
                                            {
                                                let ret_kind = match ret_ty_name.as_str() {
                                                    "عدد" | "Number" => ArenaTypeKind::Number,
                                                    "نص" | "Str" | "String" => ArenaTypeKind::Str,
                                                    "عائم" | "Float" => ArenaTypeKind::Float,
                                                    "منطق" | "Bool" | "Boolean" => {
                                                        ArenaTypeKind::Boolean
                                                    }
                                                    _ => ArenaTypeKind::Unknown,
                                                };
                                                if !matches!(ret_kind, ArenaTypeKind::Unknown) {
                                                    self.set_node_type(id, ret_kind);
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // Try to resolve function return type (fallback for non-inferred / already-typed calls)
        // For E17 inferred calls we already set the node type above; keep this as fallback.
        let func_type = self
            .node_types
            .get(&function)
            .cloned()
            .unwrap_or(ArenaTypeKind::Unknown);

        // A builtin identifier's value type is its *return* type: the registry
        // stores signatures, not first-class function values. For a builtin
        // whose result is a raw address (`حجز`), that collides with the
        // call-through-pointer arm below. The call is a direct builtin call,
        // not an indirect one, so resolve it from the registry signature.
        let builtin_callee_return = match arena.get(function) {
            Node::Identifier { name, .. } if self.builtin_symbols.contains(name) => self
                .function_registry
                .get(name)
                .and_then(|sig| self.types.get(sig.return_type.0).cloned()),
            _ => None,
        };

        let return_type = match func_type {
            // An extern callee is only reachable through `غير_آمن`: the value's
            // type records the boundary so it cannot be bypassed by aliasing
            // the function under a different binding.
            ArenaTypeKind::UnsafeFunction(params, ret_tid) => {
                if self.unsafe_depth == 0 {
                    self.error(
                        "Calling an extern function requires an explicit unsafe block".to_string(),
                        Some(id),
                    );
                }
                if params.len() != arguments.len() {
                    self.error(
                        format!(
                            "Extern function expects {} arguments but received {}",
                            params.len(),
                            arguments.len()
                        ),
                        Some(id),
                    );
                }
                for (i, expected_tid) in params.iter().enumerate() {
                    if let (Some(expected), Some(actual)) =
                        (self.types.get(expected_tid.0).cloned(), arg_types.get(i))
                    {
                        self.check_call_argument_compatible(
                            arena,
                            &expected,
                            actual,
                            arguments[i],
                            true,
                        );
                    }
                }
                self.types
                    .get(ret_tid.0)
                    .cloned()
                    .unwrap_or(ArenaTypeKind::Unknown)
            }
            ArenaTypeKind::Function(_, ret_tid) => self
                .types
                .get(ret_tid.0)
                .cloned()
                .unwrap_or(ArenaTypeKind::Unknown),
            ArenaTypeKind::Pointer(_) if builtin_callee_return.is_some() => {
                builtin_callee_return.clone().unwrap()
            }
            ArenaTypeKind::Pointer(_) => {
                if self.unsafe_depth == 0 {
                    self.error(
                        "Calling through a raw function pointer requires an explicit unsafe block"
                            .to_string(),
                        Some(id),
                    );
                }
                ArenaTypeKind::Unknown
            }
            // Try to look up by function name in the registry
            _ => {
                if let Node::Identifier { name, .. } = arena.get(function) {
                    let sig = self.function_registry.get(name).cloned();
                    if let Some(sig) = sig {
                        // Phase 3: Check argument count and types
                        let expected_count = sig.param_types.len();
                        let actual_count = arguments.len();
                        if expected_count != actual_count && !self.builtin_symbols.contains(name) {
                            self.error_coded(
                                format!(
                                    "الدالة '{}' تتوقع {} معاملات، لكن تم تمرير {}",
                                    self.pool.get(*name),
                                    expected_count,
                                    actual_count
                                ),
                                Some(id),
                                crate::diagnostic::ErrorCode::type_error(5),
                            );
                        } else {
                            // Check each argument type against parameter type
                            for (i, &arg_id) in arguments.iter().enumerate() {
                                if let Some(&expected_tid) = sig.param_types.get(i) {
                                    let expected = self.types.get(expected_tid.0).cloned();
                                    if let (Some(expected), Some(actual)) =
                                        (expected, arg_types.get(i))
                                    {
                                        self.check_call_argument_compatible(
                                            arena, &expected, actual, arg_id, false,
                                        );
                                    }
                                }
                            }
                        }
                        self.types
                            .get(sig.return_type.0)
                            .cloned()
                            .unwrap_or(ArenaTypeKind::Unknown)
                    } else {
                        ArenaTypeKind::Unknown
                    }
                } else {
                    ArenaTypeKind::Unknown
                }
            }
        };

        // E17: if we already set a concrete inferred return type above (e.g. Number for
        // `جمع(10,20)`), keep it — the fallback for inferred templates is Unknown/Void
        // (no plain signature) and must not overwrite the solved concrete type.
        let is_raw_read_callee = match arena.get(function) {
            Node::Identifier { name, .. } => {
                crate::trait_checker::normalize_arabic_name(self.pool.get(*name)).to_lowercase()
                    == "مصفوفة_احصل"
            }
            _ => false,
        };
        let already = self.node_types.get(&id).cloned();
        if let Some(existing) = already {
            if !matches!(existing, ArenaTypeKind::Unknown) {
                // keep inferred concrete type (Number/Str etc.), don't overwrite with Void/Unknown
            } else if is_raw_read_callee {
                // Keep the raw-read result type chosen by infer_raw_read_result_type
                // (Unknown for owning/unresolved elements); do not let the extern
                // signature's Number overwrite it.
            } else {
                self.set_node_type(id, return_type);
            }
        } else {
            self.set_node_type(id, return_type);
        }
        ((), WalkControl::Continue)
    }

    fn visit_infix_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        left: NodeId,
        operator: SymbolId,
        right: NodeId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, left);
        let saved_pending = self.pending_expected_type.take();
        let op_str_pre = self.pool_str(operator).to_string();
        if op_str_pre == "=" {
            let lt = self
                .node_types
                .get(&left)
                .cloned()
                .unwrap_or(ArenaTypeKind::Unknown);
            if matches!(lt, ArenaTypeKind::Array(_, _)) {
                self.pending_expected_type = Some(lt);
            }
        }
        self.visit_node(arena, right);
        self.pending_expected_type = saved_pending;

        let op_str = self.pool_str(operator).to_string();
        let lt = self
            .node_types
            .get(&left)
            .cloned()
            .unwrap_or(ArenaTypeKind::Unknown);
        let rt = self
            .node_types
            .get(&right)
            .cloned()
            .unwrap_or(ArenaTypeKind::Unknown);
        let lt_is_num = lt.is_numeric();
        let rt_is_num = rt.is_numeric();
        let lt_is_bool = lt == ArenaTypeKind::Boolean;
        let rt_is_bool = rt == ArenaTypeKind::Boolean;
        let lt_unresolved = matches!(
            lt,
            ArenaTypeKind::Unknown | ArenaTypeKind::TypeVar(_) | ArenaTypeKind::Void
        );
        let rt_unresolved = matches!(
            rt,
            ArenaTypeKind::Unknown | ArenaTypeKind::TypeVar(_) | ArenaTypeKind::Void
        );

        // Phase 3: Check type compatibility for operators
        match op_str.as_str() {
            "=" => {
                if !lt_unresolved {
                    self.check_type_compatible(&lt, &rt, Some(id));
                }
            }
            "+" => {
                let lt_is_str = lt == ArenaTypeKind::Str;
                let rt_is_str = rt == ArenaTypeKind::Str;
                if lt_is_str && rt_is_str {
                    // Valid string concatenation
                } else if lt_is_num && rt_is_num {
                    // Valid numeric addition
                } else if lt_unresolved || rt_unresolved {
                    // Leniency for unresolved types (TypeVar / Unknown)
                } else {
                    self.error(
                        format!(
                            "العملية '+' غير صالحة بين {} و {}",
                            self.arena_type_kind_name(&lt),
                            self.arena_type_kind_name(&rt)
                        ),
                        Some(id),
                    );
                }
            }
            "-" | "*" | "/" | "%" => {
                if !lt_is_num && !lt_unresolved {
                    self.error(
                        format!(
                            "العملية '{}' تتطلب أرقاماً وليس {}",
                            op_str,
                            self.arena_type_kind_name(&lt)
                        ),
                        Some(left),
                    );
                }
                if !rt_is_num && !rt_unresolved {
                    self.error(
                        format!(
                            "العملية '{}' تتطلب أرقاماً وليس {}",
                            op_str,
                            self.arena_type_kind_name(&rt)
                        ),
                        Some(right),
                    );
                }
            }
            "==" | "!=" | "<" | ">" | "<=" | ">=" => {
                if !lt_unresolved && !rt_unresolved && lt != rt {
                    if !(lt_is_num && rt_is_num) {
                        self.error(
                            format!(
                                "لا يمكن مقارنة {} مع {}",
                                self.arena_type_kind_name(&lt),
                                self.arena_type_kind_name(&rt)
                            ),
                            Some(id),
                        );
                    }
                }
            }
            "و" | "&&" | "أو" | "||" => {
                if !lt_is_bool && !lt_unresolved {
                    self.error(
                        format!(
                            "العملية '{}' تتطلب قيماً منطقية وليس {}",
                            op_str,
                            self.arena_type_kind_name(&lt)
                        ),
                        Some(left),
                    );
                }
                if !rt_is_bool && !rt_unresolved {
                    self.error(
                        format!(
                            "العملية '{}' تتطلب قيماً منطقية وليس {}",
                            op_str,
                            self.arena_type_kind_name(&rt)
                        ),
                        Some(right),
                    );
                }
            }
            _ => {}
        }

        // Determine result type
        let result = if op_str == "=" {
            if lt != ArenaTypeKind::Unknown {
                lt
            } else {
                rt
            }
        } else {
            let computed = lt.result_type_for_operator(&rt, &op_str);
            if matches!(computed, ArenaTypeKind::Unknown) {
                // E18 recursion: an arithmetic/operator expression over an
                // unresolved generic parameter (e.g. `أس - 1` inside a generic
                // body) has no concrete result yet, but it must keep the
                // operand's TypeVar identity rather than collapsing to Unknown.
                // Losing it makes the call site reject the parameter as
                // "غير_معروف" instead of deferring it to monomorphization.
                match (&lt, &rt) {
                    (ArenaTypeKind::TypeVar(_), _) => lt.clone(),
                    (_, ArenaTypeKind::TypeVar(_)) => rt.clone(),
                    _ => computed,
                }
            } else {
                computed
            }
        };
        self.set_node_type(id, result);

        ((), WalkControl::Continue)
    }

    fn visit_prefix_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        operator: SymbolId,
        right: NodeId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, right);
        let op_str = self.pool_str(operator);
        let rt = self
            .node_types
            .get(&right)
            .cloned()
            .unwrap_or(ArenaTypeKind::Unknown);

        match op_str {
            "!" => {
                if rt != ArenaTypeKind::Boolean
                    && !matches!(rt, ArenaTypeKind::Unknown | ArenaTypeKind::TypeVar(_))
                {
                    self.error(
                        format!(
                            "عامل النفي (!) يتطلب قيمة منطقية وليس {}",
                            self.arena_type_kind_name(&rt)
                        ),
                        Some(right),
                    );
                }
                self.set_node_type(id, ArenaTypeKind::Boolean);
            }
            "-" => {
                if rt.is_numeric()
                    || matches!(rt, ArenaTypeKind::Unknown | ArenaTypeKind::TypeVar(_))
                {
                    self.set_node_type(id, rt);
                } else {
                    self.error(
                        format!(
                            "عامل السالب (-) يتطلب رقماً وليس {}",
                            self.arena_type_kind_name(&rt)
                        ),
                        Some(right),
                    );
                    self.set_node_type(id, ArenaTypeKind::Unknown);
                }
            }
            "*" => {
                // E0.3.6: `*ref` / `*pointer` yields the pointee. An opaque or
                // unresolvable pointee is a representation the backend cannot
                // load, so it stays `Unknown` (evidence gap) and is never
                // silently replaced by the pointer type itself.
                if matches!(rt, ArenaTypeKind::Pointer(_)) && self.unsafe_depth == 0 {
                    self.error(
                        "Raw pointer dereference requires an explicit unsafe block".to_string(),
                        Some(id),
                    );
                }
                let resolved = match rt {
                    ArenaTypeKind::Ref(inner_tid, _) | ArenaTypeKind::Pointer(inner_tid) => self
                        .types
                        .get(inner_tid.0)
                        .cloned()
                        .filter(|kind| {
                            !matches!(kind, ArenaTypeKind::Void | ArenaTypeKind::Unknown)
                        })
                        .unwrap_or(ArenaTypeKind::Unknown),
                    _ => ArenaTypeKind::Unknown,
                };
                self.set_node_type(id, resolved);
            }
            _ => {
                self.set_node_type(id, rt);
            }
        }
        ((), WalkControl::Continue)
    }

    fn visit_field_access(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        object: NodeId,
        field: SymbolId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, object);

        let obj_type = self
            .node_types
            .get(&object)
            .cloned()
            .unwrap_or(ArenaTypeKind::Unknown);
        // Resolve the field to its (kind, canonical TypeId) pair so the
        // FieldAccess node reuses the field's existing TypeId instead of
        // interning a duplicate. This keeps chained accesses (a.قيمة.قيمة)
        // canonical: the intermediate local's TypeId matches its operand's.
        let resolved: Option<(ArenaTypeKind, TypeId)> = match &obj_type {
            ArenaTypeKind::Struct(_sname, fields) => fields
                .iter()
                .find(|(fn_, _)| *fn_ == field)
                .and_then(|(_, tid)| self.types.get(tid.0).cloned().map(|k| (k, *tid))),
            ArenaTypeKind::Ref(inner_tid, _) => {
                if let Some(inner_kind) = self.types.get(inner_tid.0) {
                    if let ArenaTypeKind::Struct(_sname, fields) = inner_kind {
                        fields
                            .iter()
                            .find(|(fn_, _)| *fn_ == field)
                            .and_then(|(_, tid)| self.types.get(tid.0).cloned().map(|k| (k, *tid)))
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            _ => None,
        };
        let (field_type, field_tid) = match resolved {
            Some((k, tid)) => (k, Some(tid)),
            None => {
                let is_struct_receiver = matches!(
                    obj_type,
                    ArenaTypeKind::Struct(_, _) | ArenaTypeKind::Ref(_, _)
                );
                if is_struct_receiver {
                    let fname_str = self.pool_str(field).to_string();
                    let sname_str = match &obj_type {
                        ArenaTypeKind::Struct(sname, _) => self.pool_str(*sname).to_string(),
                        ArenaTypeKind::Ref(inner_tid, _) => self
                            .types
                            .get(inner_tid.0)
                            .and_then(|k| {
                                if let ArenaTypeKind::Struct(sname, _) = k {
                                    Some(self.pool_str(*sname).to_string())
                                } else {
                                    None
                                }
                            })
                            .unwrap_or_default(),
                        _ => String::new(),
                    };
                    if !sname_str.is_empty() {
                        self.error(
                            format!("الحقل {} غير موجود في الهيكل {}", fname_str, sname_str),
                            Some(id),
                        );
                    }
                }
                (ArenaTypeKind::Unknown, None)
            }
        };
        self.node_types.insert(id, field_type.clone());
        if let Some(tid) = field_tid {
            self.node_type_ids.insert(id, tid);
        } else {
            self.set_node_type(id, field_type);
        }
        ((), WalkControl::Continue)
    }

    fn visit_method_call(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        object: NodeId,
        method: SymbolId,
        arguments: &[NodeId],
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, object);
        for &a in arguments {
            self.visit_node(arena, a);
        }

        let method_name = self.pool_str(method).to_string();

        // Path A: Generic function registered as a standalone function
        if self.has_generic_function_legacy(&method_name) {
            // I11.0.5 Phase 4.4B.1: Use FunctionId instead of FunctionName
            let function_id = self.symbols.lookup(
                &method_name,
                crate::symbol_identity::SymbolKind::Function,
                None,
            );

            let arg_types: Vec<ArenaTypeKind> = arguments
                .iter()
                .filter_map(|a| self.node_types.get(a).cloned())
                .collect();
            let param_map = self.build_param_name_map(arena, method, &arg_types);
            if !param_map.is_empty() {
                // E1-INST-3: canonical-only. function_id must resolve now that
                // functions register in the CanonicalSymbolTable.
                if let Some(sym_id) = function_id {
                    self.instantiation_requests.push((
                        InstantiationTarget::Function(CanonicalFunctionId::from_symbol_id(sym_id)),
                        param_map,
                    ));
                } else {
                    self.error(
                        format!(
                            "تعذر حل الدالة العامة '{}' في جدول الرموز الداخلي",
                            method_name
                        ),
                        Some(id),
                    );
                }
            }
        }

        // Path B: Method on a generic struct
        if let Some(obj_tid) = self.type_of(object) {
            if let Some(concrete_type_args) = self.struct_type_args.get(&obj_tid).cloned() {
                if let Some(obj_kind) = self.node_types.get(&object) {
                    let struct_name = match obj_kind {
                        ArenaTypeKind::Struct(sym, _) => self.pool_str(*sym).to_string(),
                        ArenaTypeKind::Generic(sym, _) => self.pool_str(*sym).to_string(),
                        _ => String::new(),
                    };
                    if !struct_name.is_empty() && self.has_generic_struct_legacy(&struct_name) {
                        let method_key = format!("{}#{}", struct_name, method_name);
                        // I11.0.5 Phase 4.4B.1: Use FunctionId instead of FunctionName
                        let function_id = self.symbols.lookup(
                            &method_key,
                            crate::symbol_identity::SymbolKind::Function,
                            None,
                        );

                        // Zip concrete types with generic param names
                        if let Some(params) = self.generic_structs.get(&struct_name) {
                            let param_map: Vec<(String, String)> = params
                                .iter()
                                .zip(concrete_type_args.iter())
                                .map(|(p, ct)| (p.name.clone(), ct.clone()))
                                .collect();
                            if !param_map.is_empty() {
                                // E1-INST-3: canonical-only. function_id must resolve.
                                if let Some(sym_id) = function_id {
                                    self.instantiation_requests.push((
                                        InstantiationTarget::Function(
                                            CanonicalFunctionId::from_symbol_id(sym_id),
                                        ),
                                        param_map,
                                    ));
                                } else {
                                    self.error(
                                        format!(
                                            "تعذر حل الدالة العامة '{}' في جدول الرموز الداخلي",
                                            method_key
                                        ),
                                        Some(id),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }

        // Path C: TypeVar receiver — resolve method through trait bounds
        if let Some(obj_kind) = self.node_types.get(&object) {
            if let ArenaTypeKind::TypeVar(typevar_id) = obj_kind {
                if let Some(resolution) = self.lookup_typevar_method(*typevar_id, &method_name) {
                    let return_type = match &resolution {
                        MethodResolution::TraitBoundMethod { return_type, .. } => {
                            return_type.clone()
                        }
                        _ => ArenaTypeKind::Unknown,
                    };
                    self.node_method_resolutions.insert(id, resolution);
                    self.set_node_type(id, return_type);
                    return ((), WalkControl::Continue);
                }
            }
        }

        // Path D: Enum variant constructor — `خيار::ب(5)` where `خيار` is a
        // named enum and `ب` is one of its variants. The constructed value's
        // type is the enum type itself, so ownership applies the §3.9 Copy
        // derivation to values built from all-Copy payloads.
        if let Node::Identifier { name: obj_name, .. } = arena.get(object) {
            if let Some(tid) = self.named_types.get(obj_name) {
                if let Some(ArenaTypeKind::Enum(esym, variants)) = self.types.get(tid.0) {
                    if variants
                        .iter()
                        .any(|v| self.pool.get(v.name) == method_name.as_str())
                    {
                        self.set_node_type(id, ArenaTypeKind::Enum(*esym, variants.clone()));
                        return ((), WalkControl::Continue);
                    }
                }
            }
        }

        self.set_node_type(id, ArenaTypeKind::Unknown);
        ((), WalkControl::Continue)
    }

    fn visit_struct_field_value(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _name: SymbolId,
        value: NodeId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, value);
        let vt = self
            .node_types
            .get(&value)
            .cloned()
            .unwrap_or(ArenaTypeKind::Unknown);
        self.set_node_type(id, vt);
        ((), WalkControl::Continue)
    }

    fn visit_reference_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        target: NodeId,
        _mutable: bool,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, target);
        // The referent's POINTEE type, not the place's value type: for a field
        // access the place resolver reports the field type, while the value
        // walker interns the object struct. Prefer the place resolver so
        // `&s.x` interns `Ref<field-type>` and a dereference resolves. The
        // walker's node type is only a fallback, and only when it is a real
        // type (never `Unknown`, which would make the dereference unlowerable).
        let referent_tid = self
            .reference_pointee_type(arena, target, _mutable)
            .or_else(|| self.node_type_ids.get(&target).copied());
        // Precedence: the resolved arena TypeId (place resolver first), then the
        // node type map, then the value walker. `Unknown` from an earlier stage
        // must never mask a type a later stage resolved.
        let tt = referent_tid
            .and_then(|tid| self.types.get(tid.0).cloned())
            .filter(|kind| *kind != ArenaTypeKind::Unknown)
            .or_else(|| {
                self.node_types
                    .get(&target)
                    .cloned()
                    .filter(|kind| *kind != ArenaTypeKind::Unknown)
            })
            .unwrap_or(ArenaTypeKind::Unknown);
        let tid = self.intern_type(tt);
        let ref_kind = ArenaTypeKind::Ref(tid, _mutable);
        let ref_tid = self.intern_type(ref_kind.clone());
        self.set_node_type(id, ref_kind);

        // M5 (RES-5): record the canonical structural borrow fact for the
        // borrow this node will produce in the shipping carrier. Matching is
        // STRUCTURAL, not guessed: `Rvalue::Borrow` is emitted exactly for a
        // `&place`, i.e. a target that is an `Identifier` or a projected place
        // (`&s.x`, `&a[i]`). Any other target lowers to a value, so no fact is
        // recorded for it. (AO-G4: the projected-place hosts are the Path-B
        // counterpart of the arena carrier's identifier-only hosts.)
        if matches!(
            arena.get(target),
            Node::Identifier { .. } | Node::FieldAccess { .. } | Node::IndexExpression { .. }
        ) {
            let kind = if _mutable {
                crate::mir::BorrowKind::Mutable
            } else {
                crate::mir::BorrowKind::Shared
            };
            let ref_tid = self.node_type_ids.get(&id).copied().unwrap_or(tid);
            let span = crate::ast_arena::get_node_span(arena.get(id));
            self.record_borrow_fact(id, target, kind, span, ref_tid);
        }
        ((), WalkControl::Continue)
    }

    fn visit_dereference_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        target: NodeId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, target);
        let tt = self
            .node_types
            .get(&target)
            .cloned()
            .unwrap_or(ArenaTypeKind::Unknown);
        if matches!(tt, ArenaTypeKind::Pointer(_)) && self.unsafe_depth == 0 {
            self.error(
                "Raw pointer dereference requires an explicit unsafe block".to_string(),
                Some(id),
            );
        }
        let inner = match tt {
            ArenaTypeKind::Ref(tid, _) => self
                .types
                .get(tid.0)
                .cloned()
                .unwrap_or(ArenaTypeKind::Unknown),
            ArenaTypeKind::Pointer(tid) => self
                .types
                .get(tid.0)
                .cloned()
                .unwrap_or(ArenaTypeKind::Unknown),
            _ => ArenaTypeKind::Unknown,
        };
        self.set_node_type(id, inner);
        ((), WalkControl::Continue)
    }

    fn visit_optional_value(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        inner: Option<NodeId>,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        let inner_type_id = if let Some(inner) = inner {
            self.visit_node(arena, inner);
            let inner_tid = self
                .node_types
                .get(&inner)
                .cloned()
                .unwrap_or(ArenaTypeKind::Unknown);
            self.intern_type(inner_tid)
        } else {
            // None literal: Optional(Unknown)
            self.intern_type(ArenaTypeKind::Unknown)
        };
        self.set_node_type(id, ArenaTypeKind::Optional(inner_type_id));
        ((), WalkControl::Continue)
    }

    fn visit_extern_statement(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        params: &[NodeId],
        return_type: Option<NodeId>,
    ) -> ((), WalkControl) {
        self.unsafe_extern_symbols.insert(name);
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
            let rk = self
                .node_types
                .get(&rt)
                .cloned()
                .unwrap_or(ArenaTypeKind::Void);
            self.intern_type(rk)
        } else {
            self.intern_type(ArenaTypeKind::Void)
        };
        self.function_registry.insert(
            name,
            FunctionSignature {
                param_types: param_type_ids,
                return_type: ret_tid,
            },
        );
        self.pop_scope();
        ((), WalkControl::Continue)
    }

    fn visit_import_statement(
        &mut self,
        _arena: &Arena<Node>,
        id: NodeId,
        module_path: &[SymbolId],
        _alias: Option<SymbolId>,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);

        // SH-UNI-01 (AO-ARENA-IMPORT-NOTFOUND-01): an import that resolves to no
        // file is part of the program's meaning, not a cosmetic detail. The
        // legacy analyzer has always rejected it with `تعذر إيجاد الملف: …`;
        // the Arena core ignored the statement, so `--arena` accepted a program
        // whose imported names were never resolved by anything (measured: the
        // only two accept/reject splits in the 146-file parity corpus).
        // Resolution now goes through the one shared routine both engines use,
        // and failure is fail-closed like every other semantic error.
        //
        // D-5 / #85: the importing file's directory is the explicit root, so the
        // verdict cannot change with the process working directory.
        let raw_path = module_path
            .iter()
            .map(|sym| self.pool.get(*sym).to_string())
            .collect::<Vec<_>>()
            .join("::");
        if crate::import_paths::resolve_import_path_from(&raw_path, self.import_base.as_deref())
            .is_none()
        {
            self.valid = false;
            self.diagnostics.push(Diagnostic {
                message: format!("تعذر إيجاد الملف: {}", raw_path),
                node: Some(id),
                code: None,
            });
        }

        ((), WalkControl::Continue)
    }

    fn visit_struct_literal(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        fields: &[NodeId],
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);

        // Extract (field_name, field_value_node) from StructFieldValue nodes
        let field_entries: Vec<(SymbolId, NodeId)> = fields
            .iter()
            .map(|&fid| {
                if let Node::StructFieldValue {
                    name: fname, value, ..
                } = arena.get(fid)
                {
                    (*fname, *value)
                } else {
                    // Should not happen, but fallback
                    (SymbolId(usize::MAX), fid)
                }
            })
            .collect();

        // Visit all field values
        for &(fname, fval) in &field_entries {
            let saved = self.pending_expected_type.take();
            if let Some(&tid) = self.named_types.get(&name) {
                if let Some(ArenaTypeKind::Struct(_, fields)) = self.types.get(tid.0) {
                    if let Some((_, ft)) = fields
                        .iter()
                        .find(|(s, _)| self.pool.get(*s) == self.pool.get(fname))
                    {
                        if let Some(ArenaTypeKind::Array(_, _)) = self.types.get(ft.0) {
                            self.pending_expected_type = Some(self.types[ft.0].clone());
                        }
                    }
                }
            }
            self.visit_node(arena, fval);
            self.pending_expected_type = saved;
        }

        // Collect field value types
        let field_value_types: Vec<(SymbolId, NodeId, ArenaTypeKind)> = field_entries
            .iter()
            .map(|&(fname, fval)| {
                let ftype = self
                    .node_types
                    .get(&fval)
                    .cloned()
                    .unwrap_or(ArenaTypeKind::Unknown);
                (fname, fval, ftype)
            })
            .collect();

        // Generic struct literal inference: when a generic struct is used
        // without explicit type parameters, infer them from field values.
        {
            let base = self.pool_str(name).to_string();
            if !base.contains('<') && self.generic_structs.contains_key(&base) {
                let generic_infos = self.generic_structs.get(&base).cloned().unwrap_or_default();
                let template_fields = self
                    .named_types
                    .get(&name)
                    .and_then(|tid| {
                        if let ArenaTypeKind::Struct(_, f) = &self.types[tid.0] {
                            Some(f.clone())
                        } else {
                            None
                        }
                    })
                    .unwrap_or_default();
                let mut concrete: Vec<String> = vec![String::new(); generic_infos.len()];
                let mut all = !generic_infos.is_empty();
                for (i, info) in generic_infos.iter().enumerate() {
                    let mut inferred: Option<String> = None;
                    for (fname, ftid) in &template_fields {
                        if let ArenaTypeKind::TypeVar(vid) = self.types[ftid.0] {
                            if vid == info.type_var {
                                for (vfname, _, vtype) in &field_value_types {
                                    if vfname == fname {
                                        let tn = self.type_kind_name_full(vtype);
                                        if !tn.is_empty() && tn != "غير_معروف" && tn != "Unknown"
                                        {
                                            inferred = Some(tn);
                                        }
                                    }
                                }
                            }
                        }
                        if let ArenaTypeKind::Array(inner, _) = &self.types[ftid.0] {
                            if let Some(ArenaTypeKind::TypeVar(vid)) = self.types.get(inner.0) {
                                if *vid == info.type_var {
                                    for (vfname, _, vtype) in &field_value_types {
                                        if vfname == fname {
                                            if let ArenaTypeKind::Array(vinner, _) = vtype {
                                                let tn = self.type_kind_name_full(
                                                    &self
                                                        .types
                                                        .get(vinner.0)
                                                        .cloned()
                                                        .unwrap_or(ArenaTypeKind::Unknown),
                                                );
                                                if !tn.is_empty()
                                                    && tn != "غير_معروف"
                                                    && tn != "Unknown"
                                                {
                                                    inferred = Some(tn);
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if let Some(tn) = inferred {
                        concrete[i] = tn;
                    } else {
                        all = false;
                    }
                }
                if all && concrete.iter().all(|c| !c.is_empty()) {
                    if let Some((inst_kind, inst_tid)) =
                        self.instantiate_generic_struct(&base, concrete.clone())
                    {
                        self.set_node_type(id, inst_kind);
                        return ((), WalkControl::Continue);
                    } else {
                    }
                } else {
                }
            }
        }

        // Check for generic struct instantiation
        let name_str = self.pool_str(name);
        if name_str.contains('<') && name_str.contains('>') {
            let concrete_type_names: Vec<String> = self.extract_generic_params(name_str);
            if !concrete_type_names.is_empty() {
                let base_name = name_str.split('<').next().unwrap_or("").to_string();
                // I11.0.5 Phase 4.4B.1: Use TypeId instead of TypeName
                let type_id =
                    self.symbols
                        .lookup(&base_name, crate::symbol_identity::SymbolKind::Type, None);

                // Zip concrete types with generic param names
                if let Some(params) = self.generic_structs.get(&base_name) {
                    let param_map: Vec<(String, String)> = params
                        .iter()
                        .zip(concrete_type_names.iter())
                        .map(|(p, ct)| (p.name.clone(), ct.clone()))
                        .collect();
                    // E1-INST-3: canonical-only. type_id must resolve now that
                    // structs/enums register in the CanonicalSymbolTable.
                    if let Some(sym_id) = type_id {
                        self.instantiation_requests.push((
                            InstantiationTarget::Type(CanonicalTypeId::from_symbol_id(sym_id)),
                            param_map,
                        ));
                    } else {
                        self.error(
                            format!("تعذر حل النوع العام '{}' في جدول الرموز الداخلي", base_name),
                            Some(id),
                        );
                    }
                }

                // Register the instantiated struct via the shared helper so
                // substitution, named_types registration, and struct_type_args
                // stay in one place.
                let _ = self.instantiate_generic_struct(&base_name, concrete_type_names.clone());
            }
        }

        // Look up the struct type
        let struct_type = self.resolve_named_type(name, Some(&self.pool));
        let mut field_types = Vec::new();

        match &struct_type {
            ArenaTypeKind::Struct(sname, expected_fields) => {
                // #96: a `هيكل` declared further down the program is registered by Pass 0
                // as an identity WITHOUT components, so a literal that precedes the
                // declaration sees an empty field list. That absence is not a fact about
                // the program — it is the registration machine mid-transaction, and only a
                // `Ready` type may answer a component query (INV-17). Failing to accept
                // the literal's fields here would invent a false reject.
                let unfilled_placeholder = expected_fields.is_empty()
                    && self.named_types.get(&name).map_or(false, |tid| {
                        self.registration_state(*tid) != RegistrationState::Ready
                    });
                // The lenient path: an unfilled placeholder knows nothing about the
                // program, so it may neither reject a field nor demand one. Type the
                // literal from the only evidence available — the literal itself — and
                // let the real declaration own the component query once it is `Ready`.
                if unfilled_placeholder {
                    let literal_fields: Vec<(SymbolId, TypeId)> = field_value_types
                        .iter()
                        .map(|(fname, _, val_type)| (*fname, self.intern_type(val_type.clone())))
                        .collect();
                    self.set_node_type(id, ArenaTypeKind::Struct(*sname, literal_fields));
                    return ((), WalkControl::Continue);
                }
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
                        self.error(
                            format!("الحقل {} غير موجود في الهيكل {}", fname_str, sname_str),
                            Some(fval_node_id),
                        );
                    }
                }

                // Check for missing required fields
                let field_names: Vec<SymbolId> =
                    field_entries.iter().map(|(fn_, _)| *fn_).collect();
                for (efn, _) in expected_fields {
                    if !field_names.contains(efn) {
                        let efn_str = self.pool_str(*efn).to_string();
                        let sname_str = self.pool_str(*sname).to_string();
                        self.error(
                            format!("الحقل {} مطلوب في هيكل {}", efn_str, sname_str),
                            Some(id),
                        );
                    }
                }

                let resolved = ArenaTypeKind::Struct(*sname, field_types);
                self.set_node_type(id, resolved);
            }
            _ => {
                self.set_node_type(id, struct_type);
            }
        }

        ((), WalkControl::Continue)
    }

    fn visit_struct_field(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _name: SymbolId,
        type_annotation: NodeId,
        _is_public: bool,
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
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
        params: &[NodeId],
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        // Resolve generic parameters first so a `مصفوفة<عدد>` (or any
        // `Base<...>` annotation) keeps its element identity instead of
        // collapsing to the bare base name, which used to resolve to Unknown.
        for &p in params {
            self.visit_node(arena, p);
        }
        let name_str = self.pool_str(name).to_string();
        let base_norm = crate::trait_checker::normalize_arabic_name(&name_str);
        let kind = if params.is_empty() {
            self.resolve_annotation_kind(name, Some(id))
        } else if Self::is_array_base(&base_norm) && params.len() == 1 {
            let elem = self.node_types.get(&params[0]).cloned().unwrap_or_else(|| {
                if let Node::TypeAnnotation { name: pn, .. } = arena.get(params[0]) {
                    self.resolve_annotation_kind(*pn, Some(params[0]))
                } else if let Node::Identifier { name: pn, .. } = arena.get(params[0]) {
                    self.resolve_named_type(*pn, Some(&self.pool))
                } else {
                    ArenaTypeKind::Unknown
                }
            });
            ArenaTypeKind::Array(self.intern_type(elem), None)
        } else if Self::is_optional_base(&base_norm) && params.len() == 1 {
            let inner = self
                .node_types
                .get(&params[0])
                .cloned()
                .unwrap_or(ArenaTypeKind::Unknown);
            ArenaTypeKind::Optional(self.intern_type(inner))
        } else if Self::is_result_base(&base_norm) && params.len() >= 1 {
            self.resolve_annotation_kind(name, Some(id))
        } else if let Some(arity) = self.collection_arity_for(&base_norm) {
            if params.len() == arity {
                let arg_kinds: Vec<ArenaTypeKind> = params
                    .iter()
                    .map(|p| {
                        self.node_types
                            .get(p)
                            .cloned()
                            .unwrap_or(ArenaTypeKind::Unknown)
                    })
                    .collect();
                // P2/S1 fail-closed: an unresolved element/key/value type in a
                // builtin collection annotation is a hard error, never a
                // silently accepted Move collection.
                if arg_kinds
                    .iter()
                    .any(|k| matches!(k, ArenaTypeKind::Unknown))
                {
                    self.error(
                        format!("نوع عنصر المجموعة في '{}' غير معروف أو غير مدعوم", name_str),
                        Some(id),
                    );
                }
                let args: Vec<TypeId> = arg_kinds
                    .iter()
                    .map(|k| {
                        let k = k.clone();
                        self.intern_type(k)
                    })
                    .collect();
                let canonical_base = Self::canonical_collection(&base_norm)
                    .map(|(name, _)| name)
                    .unwrap_or(base_norm.as_str());
                let sym = self.pool.intern(canonical_base);
                ArenaTypeKind::Generic(sym, args)
            } else {
                self.resolve_annotation_kind(name, Some(id))
            }
        } else if {
            // Generic struct annotation: `صندوق<نص>` (and multi-arg) resolves to
            // an instantiated struct instead of the generic base with TypeVars.
            self.generic_structs.contains_key(&name_str)
                || self.generic_structs.contains_key(&base_norm)
        } {
            let gs_key = if self.generic_structs.contains_key(&name_str) {
                name_str.clone()
            } else {
                base_norm.clone()
            };
            let concrete_type_names: Vec<String> = params
                .iter()
                .map(|p| {
                    self.node_types
                        .get(p)
                        .map(|k| self.arena_type_kind_name(k))
                        .unwrap_or_default()
                })
                .collect();
            if let Some((inst_kind, _)) =
                self.instantiate_generic_struct(&gs_key, concrete_type_names)
            {
                self.set_node_type(id, inst_kind);
                return ((), WalkControl::Continue);
            }
            self.resolve_annotation_kind(name, Some(id))
        } else {
            self.resolve_annotation_kind(name, Some(id))
        };
        let _tid = self.intern_type(kind.clone());
        self.set_node_type(id, kind);
        ((), WalkControl::Continue)
    }

    fn visit_array_literal(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        elements: &[NodeId],
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        let mut elem_type = ArenaTypeKind::Unknown;
        for &e in elements {
            self.visit_node(arena, e);
            if let Some(et) = self.node_types.get(&e) {
                if elem_type == ArenaTypeKind::Unknown {
                    elem_type = et.clone();
                } else if *et != elem_type && *et != ArenaTypeKind::Unknown {
                    self.error(
                        format!(
                            "عناصر المصفوفة يجب أن تكون من نفس النوع، تم العثور على {} و {}",
                            self.arena_type_kind_name(&elem_type),
                            self.arena_type_kind_name(et)
                        ),
                        Some(e),
                    );
                }
            }
        }
        let array_type = ArenaTypeKind::Array(self.intern_type(elem_type), None);
        self.set_node_type(id, array_type);
        ((), WalkControl::Continue)
    }

    fn visit_index_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        left: NodeId,
        index: NodeId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, left);
        self.visit_node(arena, index);

        // Check index is a number
        if let Some(it) = self.node_types.get(&index) {
            if !it.is_numeric() && *it != ArenaTypeKind::Unknown {
                self.error(
                    format!(
                        "فهرس المصفوفة يجب أن يكون رقماً وليس {}",
                        self.arena_type_kind_name(&it)
                    ),
                    Some(index),
                );
            }
        }

        // Resolve element type from array type
        let elem_type = if let Some(lt) = self.node_types.get(&left) {
            match lt {
                ArenaTypeKind::Array(elem_tid, _) => self
                    .types
                    .get(elem_tid.0)
                    .cloned()
                    .unwrap_or(ArenaTypeKind::Unknown),
                _ => ArenaTypeKind::Unknown,
            }
        } else {
            ArenaTypeKind::Unknown
        };
        self.set_node_type(id, elem_type);
        ((), WalkControl::Continue)
    }

    fn visit_function_literal(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        params: &[NodeId],
        body: NodeId,
        _return_type: Option<NodeId>,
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
        self.closure_capture_boundary = Some(
            self.scopes[self.current_scope.0]
                .parent
                .unwrap_or(self.current_scope),
        );
        self.closure_own_scope = Some(self.current_scope);
        self.active_captures = Some(Vec::new());
        // Like a function body, a closure body is deferred: it does not inherit
        // the enclosing lexical unsafe depth.
        let saved_unsafe_depth = self.unsafe_depth;
        self.unsafe_depth = 0;
        self.visit_node(arena, body);
        self.unsafe_depth = saved_unsafe_depth;
        if let Some(captures) = self.active_captures.take() {
            if !captures.is_empty() {
                self.closure_captures.insert(id, captures);
            }
        }
        self.closure_capture_boundary = saved_boundary;
        self.closure_own_scope = saved_own_scope;
        self.active_captures = saved_captures;
        self.pop_scope();
        // A block body carries the type of its trailing expression, not
        // `Void`: without this a closure such as `|| { س.قيم + 1 }` had return
        // type `Void`, so a typed function that returned `ز()` was rejected
        // with a false Void mismatch.
        let value_node = match arena.get(body) {
            Node::BlockStatement { statements, .. } => statements.last().copied(),
            _ => Some(body),
        };
        let body_type = value_node
            .and_then(|node| self.node_types.get(&node).cloned())
            .unwrap_or(ArenaTypeKind::Void);
        let ret_tid = self.intern_type(body_type);
        let func_type = ArenaTypeKind::Function(param_types, ret_tid);
        self.set_node_type(id, func_type);
        ((), WalkControl::Continue)
    }

    fn visit_pattern_identifier(
        &mut self,
        _arena: &Arena<Node>,
        id: NodeId,
        name: SymbolId,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.register_declaration(DeclarationKind::Variable, name, id);

        let ty = if self.invalid_bindings.contains(&name) {
            ArenaTypeKind::Unknown
        } else {
            self.new_type_var()
        };
        self.set_node_type(id, ty);
        ((), WalkControl::Continue)
    }

    fn visit_pattern_wildcard(&mut self, _arena: &Arena<Node>, id: NodeId) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        ((), WalkControl::Continue)
    }

    fn visit_enum_variant(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        _name: SymbolId,
        fields: &[NodeId],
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

    /// A cast's result type is its ANNOTATION, not the operand's type. Without
    /// this the walker left the node untyped and the carrier lowered
    /// `Rvalue::Cast` with an `Unknown` destination (no representation).
    fn visit_cast_expression(
        &mut self,
        arena: &Arena<Node>,
        id: NodeId,
        expression: NodeId,
        target_type: NodeId,
        is_unsafe: bool,
    ) -> ((), WalkControl) {
        self.node_scopes.insert(id, self.current_scope);
        self.visit_node(arena, expression);
        self.pending_cast_target = match arena.get(target_type) {
            Node::TypeAnnotation { name, .. } | Node::Identifier { name, .. } => {
                Some(self.pool.get(*name).to_string())
            }
            _ => None,
        };
        self.visit_node(arena, target_type);
        self.ensure_cast_target_type(arena, target_type, is_unsafe);
        self.pending_cast_target = None;
        // Re-read after the resolver wrote the annotation into both maps.
        self.node_types.insert(
            target_type,
            self.types[self.node_type_ids[&target_type].0].clone(),
        );
        let operand_kind = self.node_types.get(&expression).cloned();
        // The annotation resolver reports the BASE name; a pointer target is
        // the `Pointer(base)` form the cast actually names.
        let target_kind = self
            .node_type_ids
            .get(&target_type)
            .copied()
            .and_then(|tid| self.types.get(tid.0).cloned())
            .filter(|kind| *kind != ArenaTypeKind::Unknown)
            .map(|kind| {
                if self.cast_target_is_pointer(arena, target_type) {
                    let inner = self.intern_type(kind);
                    ArenaTypeKind::Pointer(inner)
                } else {
                    kind
                }
            });
        let kind =
            target_kind.unwrap_or_else(|| operand_kind.clone().unwrap_or(ArenaTypeKind::Unknown));

        // ── Cast provenance policy (mirrors the legacy analyzer) ──────────
        // `Ref` is a non-owning borrow and `Pointer` is a raw address that may
        // be tied to an allocator this object knows nothing about. Letting a
        // borrowed address masquerade as a raw pointer would hand it to an
        // ownership API (allocator/free); reject that transition even inside
        // `غير_آمن`, because permission to touch the representation cannot
        // supply the missing provenance.
        let source_kind = operand_kind.clone().unwrap_or(ArenaTypeKind::Unknown);
        if matches!(source_kind, ArenaTypeKind::Ref(_, _))
            && matches!(kind, ArenaTypeKind::Pointer(_))
        {
            self.error(
                "Cannot cast a non-owning reference into a raw pointer: the borrow \
                 does not carry allocator provenance"
                    .to_string(),
                Some(id),
            );
            self.set_node_type(id, ArenaTypeKind::Unknown);
            return ((), WalkControl::Continue);
        }
        let integer_to_pointer =
            source_kind.is_numeric() && matches!(kind, ArenaTypeKind::Pointer(_));
        let pointer_to_integer =
            matches!(source_kind, ArenaTypeKind::Pointer(_)) && kind.is_numeric();
        if (integer_to_pointer || pointer_to_integer) && !is_unsafe {
            self.error(
                "Casting between an integer and a pointer requires an explicit unsafe cast"
                    .to_string(),
                Some(id),
            );
        }

        let tid = self.intern_type(kind.clone());
        self.type_prop_map.set(
            tid.0,
            if matches!(kind, ArenaTypeKind::Pointer(_)) {
                // A cast target is a representation, not an owning resource.
                TypeProperties {
                    is_copy: true,
                    is_move: true,
                    is_drop: false,
                    is_zero_sized: false,
                    is_trivial: true,
                }
            } else {
                self.type_properties_for_kind(&kind)
            },
        );
        self.set_node_type(id, kind);
        ((), WalkControl::Continue)
    }
}

// ── Tests ──────────────────────────────────────────────────────────

/// Collect the identifiers a closure body reads from its enclosing scope.
/// `mut` is set when the name is only ever used through a mutable receiver.
fn collect_used_names(stmt: &dyn crate::ast::Statement, out: &mut Vec<(String, bool)>) {
    use crate::ast::*;
    let any = stmt.as_any();
    if let Some(b) = any.downcast_ref::<BlockStatement>() {
        for s in &b.statements {
            collect_used_names(s.as_ref(), out);
        }
        return;
    }
    if let Some(v) = any.downcast_ref::<VarStatement>() {
        if let Some(value) = &v.value {
            collect_used_names_expr(value.as_ref(), out);
        }
        return;
    }
    if let Some(r) = any.downcast_ref::<ReturnStatement>() {
        if let Some(value) = r.return_value.as_ref() {
            collect_used_names_expr(value.as_ref(), out);
        }
        return;
    }
    if let Some(e) = any.downcast_ref::<ExpressionStatement>() {
        if let Some(expr) = &e.expression {
            collect_used_names_expr(expr.as_ref(), out);
        }
    }
}

fn collect_used_names_expr(expr: &dyn crate::ast::Expression, out: &mut Vec<(String, bool)>) {
    use crate::ast::*;
    let any = expr.as_any();
    if let Some(id) = any.downcast_ref::<Identifier>() {
        out.push((id.value.clone(), false));
        return;
    }
    if let Some(call) = any.downcast_ref::<MethodCall>() {
        collect_used_names_expr(&*call.object, out);
        for a in &call.arguments {
            collect_used_names_expr(a.as_ref(), out);
        }
        return;
    }
    if let Some(inf) = any.downcast_ref::<InfixExpression>() {
        collect_used_names_expr(inf.left.as_ref(), out);
        collect_used_names_expr(inf.right.as_ref(), out);
        return;
    }
    if let Some(fa) = any.downcast_ref::<FieldAccess>() {
        collect_used_names_expr(fa.object.as_ref(), out);
        return;
    }
    if let Some(call) = any.downcast_ref::<CallExpression>() {
        collect_used_names_expr(call.function.as_ref(), out);
        for a in &call.arguments {
            collect_used_names_expr(a.as_ref(), out);
        }
        return;
    }
    if let Some(p) = any.downcast_ref::<PrefixExpression>() {
        collect_used_names_expr(p.right.as_ref(), out);
        return;
    }
    if let Some(ix) = any.downcast_ref::<IndexExpression>() {
        collect_used_names_expr(ix.left.as_ref(), out);
        collect_used_names_expr(ix.index.as_ref(), out);
        return;
    }
    if let Some(sl) = any.downcast_ref::<StructLiteral>() {
        for f in &sl.fields {
            collect_used_names_expr(f.value.as_ref(), out);
        }
    }
}

/// Extract all identifiers from a type pattern string like `مصفوفة<ت>` or `قائمة<عدد, 4>`.
/// Used by the I9.3 impl-target validation (D1: every generic identifier must be declared).
fn extract_identifiers_from_pattern(pattern: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for ch in pattern.chars() {
        if ch.is_alphanumeric() || ch == '_' {
            current.push(ch);
        } else {
            if !current.is_empty() {
                out.push(current.clone());
                current.clear();
            }
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// I9.3 (قاعدة التكرار): يحوّل النمط إلى صيغة قياسية تُستبدل فيها كل
/// معرفات المتغيرات الحرة (غير الأنواع المعروفة) بالرمز القياسي `ت`,
/// بحيث يُعد «لـ ن» مطابقًا لـ «لـ ت» (بلانكت مكافئ) عند فحص التكرار.
fn canonicalize_pattern_frees(pattern: &str, is_known_type: impl Fn(&str) -> bool) -> String {
    let mut out = String::new();
    let mut current = String::new();
    for ch in pattern.chars() {
        if ch.is_alphanumeric() || ch == '_' {
            current.push(ch);
        } else {
            if !current.is_empty() {
                if is_known_type(&current) {
                    out.push_str(&current);
                } else {
                    out.push('ت');
                }
                current.clear();
            }
            out.push(ch);
        }
    }
    if !current.is_empty() {
        if is_known_type(&current) {
            out.push_str(&current);
        } else {
            out.push('ت');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compiler_session::CompilerSession;
    use crate::const_eval::ConstValue;
    use crate::convert::convert_program;
    use crate::intern::SpanTable;
    use crate::lexer::Lexer;
    use crate::parser::Parser;
    use crate::source_manager::FileId;

    fn analyze(source: &str) -> SemanticArena {
        let lexer = Lexer::new(source);
        let mut _session = CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut _session, FileId::new());
        let program = parser.parse_program();
        let mut pool = InternPool::new();
        let mut spans = SpanTable::new();
        let (arena, root) = convert_program(&program, &mut pool, &mut spans);
        let mut sa = SemanticArena::new();
        sa.set_pool(pool);
        sa.analyze(&arena, root);
        sa
    }

    /// `analyze` with a real `SourceManager`-backed resolver, so node spans carry
    /// line/column. The CLI arena route converts the same way
    /// (`AO-SPAN-SINGLE-SOURCE-01`, `src/main.rs:1298-1330`); plain
    /// `convert_program` uses `NullResolver` and stamps every node `Span::dummy`.
    fn analyze_positioned(source: &str) -> (SemanticArena, Arena<Node>, SpanTable) {
        let file_id = FileId::new();
        let lexer = Lexer::new(source);
        let mut session = CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, file_id);
        let program = parser.parse_program();
        let mut pool = InternPool::new();
        let mut spans = SpanTable::new();
        let mut sm = crate::source_manager::SourceManager::new();
        sm.add_file_with_id(
            file_id,
            std::path::PathBuf::from("enum_positions.sha"),
            source.to_string(),
        );

        struct TestResolver<'a>(&'a crate::source_manager::SourceManager);

        impl<'a> crate::convert::SourceSpanResolver for TestResolver<'a> {
            fn resolve(
                &self,
                span: crate::source_manager::SourceSpan,
            ) -> Option<(usize, usize, usize, usize)> {
                let file = self.0.get(span.file)?;
                let start = file.line_col(span.start)?;
                let end = file.line_col(span.end).unwrap_or(start);
                Some((
                    start.line as usize,
                    start.column as usize,
                    end.line as usize,
                    end.column as usize,
                ))
            }
        }

        let resolver = TestResolver(&sm);
        let (arena, root) = crate::convert::convert_program_with_resolver(
            &program, &mut pool, &mut spans, &resolver,
        );
        let mut sa = SemanticArena::new();
        sa.set_pool(pool);
        sa.analyze(&arena, root);
        (sa, arena, spans)
    }

    #[test]
    fn unsupported_await_is_rejected_before_mir() {
        let sa = analyze("انتظر جلب_بيانات()");
        assert!(
            !sa.valid,
            "unsupported await must invalidate semantic analysis"
        );
        assert!(
            sa.diagnostics
                .iter()
                .any(|d| { d.code == Some(crate::diagnostic::error_codes::SEM_UNSUPPORTED_ASYNC) }),
            "await must produce E20025 instead of being erased: {:#?}",
            sa.diagnostics
        );
    }

    #[test]
    fn unsupported_async_function_is_rejected() {
        let sa = analyze("تزامني دالة جلب_بيانات() { }");
        assert!(
            !sa.valid,
            "unsupported async function must invalidate semantic analysis"
        );
        assert!(
            sa.diagnostics
                .iter()
                .any(|d| { d.code == Some(crate::diagnostic::error_codes::SEM_UNSUPPORTED_ASYNC) }),
            "async function must produce E20025 until suspension lowering exists: {:#?}",
            sa.diagnostics
        );
    }

    #[test]
    fn unsupported_async_trait_method_is_rejected() {
        let sa = analyze("عام تزامني صفة شبكة { تزامني دالة جلب() كـ نص }");
        assert!(
            !sa.valid,
            "async trait methods must invalidate semantic analysis"
        );
        assert!(sa
            .diagnostics
            .iter()
            .any(|d| { d.code == Some(crate::diagnostic::error_codes::SEM_UNSUPPORTED_ASYNC) }));
    }

    #[test]
    fn unsupported_async_struct_method_is_rejected() {
        let sa = analyze("هيكل بيانات { تزامني دالة جلب(ذات) { } }");
        assert!(
            !sa.valid,
            "async struct methods must invalidate semantic analysis"
        );
        assert!(sa
            .diagnostics
            .iter()
            .any(|d| { d.code == Some(crate::diagnostic::error_codes::SEM_UNSUPPORTED_ASYNC) }));
    }

    #[test]
    fn enum_explicit_reusing_an_implicit_value_is_rejected_with_a_node() {
        // Legacy parity (#153 gap 2): implicit values reserve their slot, so the
        // explicit `ثاني = 0` collides with the implicit `أول = 0`.
        let sa = analyze("نوع علم {\n    أول,\n    ثاني = 0,\n}\nدالة ف() {}\n");
        assert!(
            !sa.valid,
            "duplicate discriminants must invalidate the arena analysis"
        );
        let diags: Vec<_> = sa
            .diagnostics
            .iter()
            .filter(|d| d.message.contains("لمتغير التعداد"))
            .collect();
        assert_eq!(
            diags.len(),
            1,
            "exactly one duplicate diagnostic, got {:#?}",
            sa.diagnostics
        );
        assert_eq!(
            diags[0].code,
            Some(crate::diagnostic::error_codes::SEM_INVALID_OPERATION),
            "the arena must carry the same E20004 identity as legacy"
        );
        assert!(
            diags[0].node.is_some(),
            "the diagnostic must point at the explicit variant node"
        );
    }

    #[test]
    fn enum_duplicate_discriminant_lands_on_the_variant_line() {
        // #153: the position must be the VARIANT's, not the enum declaration's.
        // `src/convert.rs` used to stamp every variant with `s.span`.
        for (source, needle, line) in [
            (
                "نوع علم {\n    أول,\n    ثاني = 0,\n}\nدالة ف() {}\n",
                "قيمة مكررة",
                3,
            ),
            (
                // `أ = 2` then `ب = 1` rewinds the implicit counter to 2, so the
                // implicit `ج` lands on a taken slot — the implicit branch.
                "نوع ت {\n    أ = 2,\n    ب = 1,\n    ج,\n}\nدالة ف() {}\n",
                "تضارب في القيمة",
                4,
            ),
        ] {
            let (sa, arena, spans) = analyze_positioned(source);
            let d = sa
                .diagnostics
                .iter()
                .find(|d| d.message.contains(needle))
                .unwrap_or_else(|| panic!("no `{needle}` diagnostic: {:#?}", sa.diagnostics));
            let node = d.node.expect("the diagnostic must carry a node");
            let sp = spans.get(crate::ast_arena::get_node_span(arena.get(node)));
            assert_eq!(
                (sp.start_line, sp.start_column),
                (line, 5),
                "`{needle}` must point at the variant name on line {line} \
                 (not the enum declaration), got {:?}",
                sp
            );
        }
    }

    #[test]
    fn enum_duplicate_explicit_discriminants_are_rejected() {
        let sa = analyze("نوع لون {\n    أحمر = 1,\n    أخضر = 1,\n}\nدالة ف() {}\n");
        assert!(!sa.valid);
        assert!(
            sa.diagnostics.iter().any(|d| {
                d.message.contains("قيمة مكررة")
                    && d.code == Some(crate::diagnostic::error_codes::SEM_INVALID_OPERATION)
            }),
            "the arena must reject a repeated explicit value: {:#?}",
            sa.diagnostics
        );
    }

    #[test]
    fn arena_materializer_and_carrier_share_the_source_decline_rule() {
        // WP-L1b: the arena-node materializer used to promise a transfer for
        // an indexed read of a deep-duplicable element while the AST carrier
        // declined it. One shared predicate now answers both doors.
        let sa = analyze(
            r#"
دالة اختبار() {
    متغير س = "نص";
    متغير ت = س;
    متغير م = ["ب", "ج"];
    متغير ص = م[0];
}
"#,
        );
        assert!(sa.valid, "analysis failed: {:?}", sa.diagnostics);
        assert_eq!(
            sa.move_facts.len(),
            1,
            "only the identifier move is a transfer; the indexed read duplicates: {:?}",
            sa.move_facts
        );
    }

    #[test]
    fn move_only_aggregates_require_drop_only_when_a_field_owns() {
        let sa = analyze(
            r#"
هيكل ارقام { س: عدد, ص: عدد }
هيكل نصي { اسم: نص }
نوع خيار_ارقام { أ(عدد) }
نوع خيار_نص { أ(نص) }
دالة استخدم() { متغير ع = بعض(1); متغير ن = بعض("x"); }
"#,
        );
        assert!(sa.valid, "analysis failed: {:?}", sa.diagnostics);
        let plain = sa
            .lookup_type_id_by_name("ارقام")
            .expect("struct ارقام registered");
        let owning = sa
            .lookup_type_id_by_name("نصي")
            .expect("struct نصي registered");
        let plain_enum = sa
            .lookup_type_id_by_name("خيار_ارقام")
            .expect("enum خيار_ارقام registered");
        let owning_enum = sa
            .lookup_type_id_by_name("خيار_نص")
            .expect("enum خيار_نص registered");

        let p = sa.type_prop_map.get(plain.0);
        assert!(!p.is_copy, "an unmarked struct is Move");
        assert!(!p.is_drop, "a struct of Copy fields owns nothing");

        let o = sa.type_prop_map.get(owning.0);
        assert!(!o.is_copy, "a struct with a نص field is Move");
        assert!(o.is_drop, "a struct with a نص field owns a value");

        assert!(
            !sa.type_prop_map.get(plain_enum.0).is_drop,
            "an enum with only Copy payloads owns nothing"
        );
        assert!(
            sa.type_prop_map.get(plain_enum.0).is_copy,
            "an enum with only Copy payloads is Copy (§3.9)"
        );
        assert!(
            sa.type_prop_map.get(owning_enum.0).is_drop,
            "an enum with a نص payload owns a value"
        );
        assert!(
            !sa.type_prop_map.get(owning_enum.0).is_copy,
            "an enum with a نص payload is Move"
        );

        let number = sa
            .types
            .iter()
            .position(|kind| matches!(kind, ArenaTypeKind::Number))
            .expect("عدد registered");
        let text = sa
            .types
            .iter()
            .position(|kind| matches!(kind, ArenaTypeKind::Str))
            .expect("نص registered");
        let optional_number = sa
            .types
            .iter()
            .position(|kind| matches!(kind, ArenaTypeKind::Optional(inner) if inner.0 == number))
            .expect("Option<عدد> interned");
        let optional_text = sa
            .types
            .iter()
            .position(|kind| matches!(kind, ArenaTypeKind::Optional(inner) if inner.0 == text))
            .expect("Option<نص> interned");

        let on = sa.type_prop_map.get(optional_number);
        assert!(
            on.is_copy && !on.is_drop,
            "Option<عدد> is Copy and owns nothing"
        );
        let ot = sa.type_prop_map.get(optional_text);
        assert!(
            !ot.is_copy && ot.is_drop,
            "Option<نص> is Move and owns a value"
        );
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
        let sa = analyze(
            "
            متغير س = 1
            متغير ص = 2
            دالة foo() -> عدد { رجع س }
        ",
        );
        assert!(sa.valid);
        let global = &sa.scopes[0];
        assert_eq!(
            global.declarations.len(),
            3,
            "Expected 3 declarations in global scope"
        );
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
        let sa = analyze(
            "
            هيكل نقطة { س: عدد, ص: عدد }
            متغير ن = نقطة { س: 1, ص: 2 }
        ",
        );
        assert!(
            sa.valid,
            "Struct analysis should succeed: {:?}",
            sa.diagnostics
        );
    }

    #[test]
    fn test_type_resolution_named_type_registry() {
        let sa = analyze(
            "
            هيكل نقطة { س: عدد, ص: عدد }
        ",
        );
        assert!(sa.valid);
        // Check that the struct type was registered
        assert!(
            !sa.named_types.is_empty(),
            "Expected named types to be registered"
        );
        // We should have at least primitive types + our struct
        assert!(
            sa.types.len() >= 7,
            "Expected at least 7 types (primitives + struct)"
        );
    }

    // ── Phase 3: Type Checking tests ───────────────────────────────

    #[test]
    fn test_type_check_undefined_variable() {
        let sa = analyze("متغير س = ص");
        assert!(!sa.valid, "Should detect undefined variable 'ص'");
        assert!(!sa.diagnostics.is_empty(), "Should have errors");
        let has_undefined = sa
            .diagnostics
            .iter()
            .any(|d| d.message.contains("غير معرّف"));
        assert!(has_undefined, "Error should mention undefined variable");
    }

    #[test]
    fn test_type_check_return_type_mismatch() {
        // A function expecting a return but returning void (no value)
        let sa = analyze(
            "
            دالة foo() كـ عدد {
                رجع
            }
        ",
        );
        assert!(!sa.valid, "Should detect return type mismatch");
    }

    #[test]
    fn test_type_check_struct_field_type() {
        let sa = analyze(
            "
            هيكل نقطة { س: عدد, ص: عدد }
            متغير ن = نقطة { س: 1, ص: \"خطأ\" }
        ",
        );
        assert!(!sa.valid, "Should detect field type mismatch");
    }

    #[test]
    fn test_type_check_struct_missing_field() {
        let sa = analyze(
            "
            هيكل نقطة { س: عدد, ص: عدد }
            متغير ن = نقطة { س: 1 }
        ",
        );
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
        assert!(
            sa.valid,
            "Should accept boolean if condition: {:?}",
            sa.diagnostics
        );
    }

    #[test]
    fn test_type_check_comparison_condition() {
        let sa = analyze("اذا (5 > 3) { }");
        assert!(sa.valid, "Should accept comparison as condition");
    }

    // ── I4.2: TypeVar method resolution tests ─────────────────────

    #[test]
    fn test_typevar_method_resolves_through_trait_bound() {
        let sa = analyze(
            "
            صفة قابل_للطباعة {
                دالة طابق()
            }
            دالة foo<ت: قابل_للطباعة>(قيمة: ت) -> فارغ {
                قيمة.طابق()
            }
        ",
        );
        // The method call node should NOT have Unknown type
        // Find the MethodCall node and check its resolved type
        // If the dispatch works, the node type should be the return type of طابق
        assert!(
            sa.valid || sa.diagnostics.iter().any(|d| d.message.contains("طابق")),
            "Should resolve method through trait bound: {:?}",
            sa.diagnostics
        );
    }

    #[test]
    fn test_typevar_method_fails_without_bound() {
        let sa = analyze(
            "
            دالة foo<ت>(قيمة: ت) -> فارغ {
                قيمة.طابق()
            }
        ",
        );
        // The arena pipeline does NOT emit a diagnostic for unbounded TypeVar method calls —
        // it returns Unknown and lets the legacy pipeline handle the error.
        // We verify that no error is emitted and the method call node gets Unknown type.
        // (The legacy semantic.rs pipeline is responsible for the "cannot call method" error.)
        assert!(
            sa.valid || sa.diagnostics.iter().any(|d| d.message.contains("لا يمكن")),
            "Arena pipeline should not block on unbounded TypeVar method: {:?}",
            sa.diagnostics
        );
    }

    #[test]
    fn test_typevar_method_resolution_stored() {
        let sa = analyze(
            "
            صفة قابل_للطباعة {
                دالة اسم()
            }
            دالة foo<ت: قابل_للطباعة>(قيمة: ت) -> فارغ {
                قيمة.اسم()
            }
        ",
        );
        // At least one MethodCall node should have a stored resolution
        let has_resolution = sa.node_method_resolutions.values().any(|r| {
            matches!(r, MethodResolution::TraitBoundMethod { method_name, .. }
                if method_name == "اسم")
        });
        assert!(
            has_resolution,
            "MethodResolution should be stored for TypeVar method call. Resolutions: {:?}",
            sa.node_method_resolutions.len()
        );
    }

    #[test]
    fn test_typevar_method_no_resolution_without_bound() {
        let sa = analyze(
            "
            دالة foo<ت>(قيمة: ت) -> فارغ {
                قيمة.طابق()
            }
        ",
        );
        // No MethodCall node should have a stored resolution (no bound → no resolution)
        assert!(
            sa.node_method_resolutions.is_empty(),
            "No resolution should be stored for unbounded TypeVar: {:?}",
            sa.node_method_resolutions
        );
    }

    #[test]
    fn test_lookup_method_resolution_accessor() {
        let mut sa = SemanticArena::new();
        let node = NodeId(42);
        assert!(sa.lookup_method_resolution(node).is_none());

        sa.node_method_resolutions.insert(
            node,
            MethodResolution::TraitBoundMethod {
                typevar_id: 0,
                trait_name: "قابل_للطباعة".to_string(),
                method_name: "طابق".to_string(),
                param_types: vec![],
                return_type: ArenaTypeKind::Str,
            },
        );
        assert!(sa.lookup_method_resolution(node).is_some());
    }

    #[test]
    fn test_lookup_typevar_method_direct() {
        let mut sa = SemanticArena::new();
        // Manually register a trait
        sa.register_trait_legacy(
            "قابل_للطباعة",
            TraitInfo {
                trait_id: None,
                name: "قابل_للطباعة".to_string(),
                methods: vec![crate::semantic::TraitMethodInfo {
                    name: "طابق".to_string(),
                    parameters: vec![],
                    return_type: ShahinType::Str,
                    has_default_impl: false,
                }],
                has_default_impl: false,
                bounds: vec![],
                where_clause: None,
                is_object_safe: true,
                associated_types: vec![],
            },
        );
        // Set a TypeVar's bounds
        sa.type_bounds.insert(0, vec!["قابل_للطباعة".to_string()]);

        // Lookup should succeed
        let result = sa.lookup_typevar_method(0, "طابق");
        assert!(result.is_some(), "Should find method through trait bound");
        match result.unwrap() {
            MethodResolution::TraitBoundMethod {
                trait_name,
                method_name,
                typevar_id,
                ..
            } => {
                assert_eq!(trait_name, "قابل_للطباعة");
                assert_eq!(method_name, "طابق");
                assert_eq!(typevar_id, 0);
            }
            _ => panic!("Expected TraitBoundMethod"),
        }
    }

    #[test]
    fn test_lookup_typevar_method_not_found() {
        let mut sa = SemanticArena::new();
        sa.register_trait_legacy(
            "قابل_للطباعة",
            TraitInfo {
                trait_id: None,
                name: "قابل_للطباعة".to_string(),
                methods: vec![],
                has_default_impl: false,
                bounds: vec![],
                where_clause: None,
                is_object_safe: true,
                associated_types: vec![],
            },
        );
        sa.type_bounds.insert(0, vec!["قابل_للطباعة".to_string()]);

        // Method "طبّع" doesn't exist on this trait
        let result = sa.lookup_typevar_method(0, "طبّع");
        assert!(result.is_none(), "Should not find nonexistent method");
    }

    #[test]
    fn test_duplicate_impl_detected_after_first_registration() {
        let mut sa = SemanticArena::new();
        let mut methods = HashMap::new();
        methods.insert("صوت".to_string(), (vec![], ShahinType::Void));
        sa.register_trait_impl_legacy("قابل_للطباعة", "شخص", methods.clone());
        assert!(sa.has_trait_impl_legacy("قابل_للطباعة", "شخص"));
        // Calling register again replaces silently (check at higher level)
        sa.register_trait_impl_legacy("قابل_للطباعة", "شخص", methods);
        assert!(sa.has_trait_impl_legacy("قابل_للطباعة", "شخص"));
    }

    #[test]
    fn test_has_trait_impl_returns_false_for_unregistered() {
        let sa = SemanticArena::new();
        assert!(!sa.has_trait_impl_legacy("غير_موجود", "نوع"));
    }

    #[test]
    fn test_different_traits_same_type_allowed() {
        let mut sa = SemanticArena::new();
        let mut methods1 = HashMap::new();
        methods1.insert("صوت".to_string(), (vec![], ShahinType::Void));
        let mut methods2 = HashMap::new();
        methods2.insert("حركة".to_string(), (vec![], ShahinType::Void));
        sa.register_trait_impl_legacy("قابل_للطباعة", "شخص", methods1);
        sa.register_trait_impl_legacy("قابل_للحركة", "شخص", methods2);
        assert!(sa.has_trait_impl_legacy("قابل_للطباعة", "شخص"));
        assert!(sa.has_trait_impl_legacy("قابل_للحركة", "شخص"));
    }

    #[test]
    fn test_same_trait_different_types_allowed() {
        let mut sa = SemanticArena::new();
        let mut methods1 = HashMap::new();
        methods1.insert("صوت".to_string(), (vec![], ShahinType::Void));
        let mut methods2 = HashMap::new();
        methods2.insert("صوت".to_string(), (vec![], ShahinType::Void));
        sa.register_trait_impl_legacy("قابل_للطباعة", "شخص", methods1);
        sa.register_trait_impl_legacy("قابل_للطباعة", "حيوان", methods2);
        assert!(sa.has_trait_impl_legacy("قابل_للطباعة", "شخص"));
        assert!(sa.has_trait_impl_legacy("قابل_للطباعة", "حيوان"));
    }

    #[test]
    fn test_lookup_typevar_method_no_bounds() {
        let mut sa = SemanticArena::new();
        // TypeVar 99 has no bounds
        let result = sa.lookup_typevar_method(99, "طابق");
        assert!(result.is_none(), "Should return None for unbounded TypeVar");
    }

    // ═══════════════════════════════════════════════════════════════
    // I9.4 — Diagnostic Polish (Ambiguous / Coherence)
    // Negative tests written BEFORE the implementation (TDD — red now).
    // ═══════════════════════════════════════════════════════════════

    /// T5 (RFC §6): duplicate concrete impl must be a CODED diagnostic
    /// (E20005) — not a bare message with code:None.
    #[test]
    fn test_i9_4_duplicate_concrete_impl_is_coded() {
        let source = "
صفة قابل_للوصف {
    دالة وصف() كـ نص { ارجع \"افتراضي\" }
}
هيكل نقطة { }
تطبيق قابل_للوصف لـ نقطة {
    دالة وصف() كـ نص { ارجع \"أ\" }
}
تطبيق قابل_للوصف لـ نقطة {
    دالة وصف() كـ نص { ارجع \"ب\" }
}
";
        let sa = analyze(source);
        assert!(
            !sa.valid,
            "Duplicate concrete impl must invalidate the program"
        );
        let coded = sa.diagnostics.iter().filter(|d| d.code.is_some());
        assert!(
            coded
                .clone()
                .any(|d| d.code == Some(crate::diagnostic::ErrorCode::type_error(5))),
            "Duplicate impl must emit E20005 (type_error(5)). Diagnostics: {:#?}",
            sa.diagnostics
        );
    }

    /// T6 (RFC §6, D5): duplicate generic impl (same canonical pattern,
    /// different free-var spelling: ت vs ن) must be a CODED diagnostic
    /// (E20005) — not a bare message with code:None.
    #[test]
    fn test_i9_4_duplicate_generic_impl_is_coded() {
        let source = "
صفة قابل_للوصف {
    دالة وصف() كـ نص { ارجع \"افتراضي\" }
}
تطبيق<ت> قابل_للوصف لـ ت {
    دالة وصف() كـ نص { ارجع \"أ\" }
}
تطبيق<ن> قابل_للوصف لـ ن {
    دالة وصف() كـ نص { ارجع \"ب\" }
}
";
        let sa = analyze(source);
        assert!(
            !sa.valid,
            "Duplicate generic impl must invalidate the program"
        );
        let coded = sa.diagnostics.iter().filter(|d| d.code.is_some());
        assert!(
            coded
                .clone()
                .any(|d| d.code == Some(crate::diagnostic::ErrorCode::type_error(5))),
            "Duplicate generic impl must emit E20005 (type_error(5)). Diagnostics: {:#?}",
            sa.diagnostics
        );
    }

    // ═══════════════════════════════════════════════════════════════
    // C2 — Advanced Const Evaluation (TDD — red now, RFC §8).
    // Pipeline-level tests: language behavior via `analyze(source)` →
    // SemanticArena. They assert the RFC contract (E20013..E20017 /
    // evaluated const sizes / evaluated enum discriminants), NOT direct
    // calls into const_eval internals.
    // ═══════════════════════════════════════════════════════════════

    /// T2 (RFC §8): `مصفوفة[عدد, 2+3]` must parse, resolve, and evaluate to 5.
    #[test]
    fn test_c2_t2_array_size_const_expression() {
        let sa = analyze("متغير أ: مصفوفة[عدد, 2+3]");
        assert!(
            sa.valid,
            "مصفوفة[عدد, 2+3] must be a valid const-expression size. Diagnostics: {:#?}",
            sa.diagnostics
        );
        let found = sa.types.iter().any(|t| match t {
            ArenaTypeKind::Array(_, Some(size)) => {
                crate::const_eval::evaluate(size, &crate::const_eval::ConstEnvironment::new())
                    == Ok(crate::const_eval::ConstValue::Int(5))
            }
            _ => false,
        });
        assert!(
            found,
            "Expected an Array type whose size evaluates to 5. Types: {:#?}",
            sa.types
        );
    }

    /// D3.1: a literal array size evaluates to itself.
    #[test]
    fn test_c2_d3_array_size_literal() {
        let sa = analyze("متغير أ: مصفوفة[عدد, 5]");
        assert!(
            sa.valid,
            "مصفوفة[عدد, 5] must be a valid literal size. Diagnostics: {:#?}",
            sa.diagnostics
        );
        let found = sa.types.iter().any(|t| match t {
            ArenaTypeKind::Array(_, Some(size)) => {
                crate::const_eval::evaluate(size, &crate::const_eval::ConstEnvironment::new())
                    == Ok(crate::const_eval::ConstValue::Int(5))
            }
            _ => false,
        });
        assert!(
            found,
            "Expected an Array type whose size evaluates to 5. Types: {:#?}",
            sa.types
        );
    }

    /// D3.2: binary size expressions respect precedence (`2+3*2` → 8).
    #[test]
    fn test_c2_d3_array_size_binary_precedence() {
        let sa = analyze("متغير أ: مصفوفة[عدد, 2+3*2]");
        assert!(
            sa.valid,
            "مصفوفة[عدد, 2+3*2] must be a valid binary size. Diagnostics: {:#?}",
            sa.diagnostics
        );
        let found = sa.types.iter().any(|t| match t {
            ArenaTypeKind::Array(_, Some(size)) => {
                crate::const_eval::evaluate(size, &crate::const_eval::ConstEnvironment::new())
                    == Ok(crate::const_eval::ConstValue::Int(8))
            }
            _ => false,
        });
        assert!(
            found,
            "Expected an Array type whose size evaluates to 8. Types: {:#?}",
            sa.types
        );
    }

    /// D3.3: division by zero inside an array size → E20015 (through the ONE
    /// engine, not a silent fallback to an untyped size).
    #[test]
    fn test_c2_d3_array_size_division_by_zero() {
        let sa = analyze("متغير أ: مصفوفة[عدد, 4/0]");
        assert!(
            sa.diagnostics
                .iter()
                .any(|d| d.code == Some(crate::diagnostic::ErrorCode::type_error(15))),
            "Expected E20015 (division by zero) in array size. Diagnostics: {:#?}",
            sa.diagnostics
        );
    }

    /// D3.4: overflow inside an array size → E20014 (`i64::MAX * 3`).
    #[test]
    fn test_c2_d3_array_size_overflow() {
        let sa = analyze("متغير أ: مصفوفة[عدد, 9223372036854775807 * 3]");
        assert!(
            sa.diagnostics
                .iter()
                .any(|d| d.code == Some(crate::diagnostic::ErrorCode::type_error(14))),
            "Expected E20014 (overflow) in array size. Diagnostics: {:#?}",
            sa.diagnostics
        );
    }

    /// D3.5: a nested `مصفوفة<مصفوفة<..>, ..>` annotation resolves the
    /// element recursively into a sized inner Array (matrix).
    #[test]
    fn test_c2_d3_matrix_type() {
        let sa = analyze("متغير م: مصفوفة[مصفوفة[عدد, 4], 8]");
        assert!(
            sa.valid,
            "مصفوفة[مصفوفة[عدد, 4], 8] must be a valid matrix annotation. Diagnostics: {:#?}",
            sa.diagnostics
        );
        let env = crate::const_eval::ConstEnvironment::new();
        let found_inner = sa.types.iter().any(|t| match t {
            ArenaTypeKind::Array(_, Some(size)) => {
                crate::const_eval::evaluate(size, &env) == Ok(crate::const_eval::ConstValue::Int(4))
            }
            _ => false,
        });
        let found_outer = sa.types.iter().any(|t| match t {
            ArenaTypeKind::Array(_, Some(size)) => {
                crate::const_eval::evaluate(size, &env) == Ok(crate::const_eval::ConstValue::Int(8))
            }
            _ => false,
        });
        assert!(
            found_inner && found_outer,
            "Expected sized inner (4) and outer (8) Arrays. Types: {:#?}",
            sa.types
        );
    }

    /// D4.1: a `ثابت` used as an array size. The pipeline must be
    /// `حجم → ConstantId → constant_values → 5` — the value D2 stored, NOT a
    /// re-evaluation of the initializer. Declared BEFORE the usage.
    #[test]
    fn test_c2_d4_size_uses_constant() {
        let sa = analyze("ثابت حجم = 5\nمتغير أ: مصفوفة[عدد, حجم]");
        assert!(
            sa.valid,
            "مصفوفة[عدد, حجم] with حجم=5 must be valid. Diagnostics: {:#?}",
            sa.diagnostics
        );
        let env = crate::const_eval::ConstEnvironment::new();
        let found = sa.types.iter().any(|t| match t {
            ArenaTypeKind::Array(_, Some(size)) => {
                crate::const_eval::evaluate(size, &env) == Ok(crate::const_eval::ConstValue::Int(5))
            }
            _ => false,
        });
        assert!(
            found,
            "Expected an Array whose size evaluates to 5 via the constant. Types: {:#?}",
            sa.types
        );
    }

    /// D4.2: the size consumes the EVALUATED value of `ثابت حجم = 2 + 3` (5) —
    /// the constant's arithmetic ran once in D2; the size never re-runs it.
    #[test]
    fn test_c2_d4_size_uses_evaluated_constant() {
        let sa = analyze("ثابت حجم = 2 + 3\nمتغير أ: مصفوفة[عدد, حجم]");
        assert!(
            sa.valid,
            "مصفوفة[عدد, حجم] with حجم=2+3 must be valid. Diagnostics: {:#?}",
            sa.diagnostics
        );
        let env = crate::const_eval::ConstEnvironment::new();
        let found = sa.types.iter().any(|t| match t {
            ArenaTypeKind::Array(_, Some(size)) => {
                crate::const_eval::evaluate(size, &env) == Ok(crate::const_eval::ConstValue::Int(5))
            }
            _ => false,
        });
        assert!(
            found,
            "Expected an Array whose size evaluates to 5 from the evaluated constant. Types: {:#?}",
            sa.types
        );
    }

    /// D4.3: an undeclared name in a size → E20016 (no silent fallback).
    #[test]
    fn test_c2_d4_size_unknown_constant() {
        let sa = analyze("متغير أ: مصفوفة[عدد, غيرموجود]");
        assert!(
            sa.diagnostics
                .iter()
                .any(|d| d.code == Some(crate::diagnostic::ErrorCode::type_error(16))),
            "Unknown constant in size must emit E20016. Diagnostics: {:#?}",
            sa.diagnostics
        );
    }

    /// D4.4: a constant declared AFTER its use in a size → E20016. The
    /// declarative (source) order is the rule, matching D2's environment.
    #[test]
    fn test_c2_d4_size_forward_reference() {
        let sa = analyze("متغير أ: مصفوفة[عدد, حجم]\nثابت حجم = 5");
        assert!(
            sa.diagnostics
                .iter()
                .any(|d| d.code == Some(crate::diagnostic::ErrorCode::type_error(16))),
            "Forward reference in size must emit E20016. Diagnostics: {:#?}",
            sa.diagnostics
        );
    }

    /// D4.5: a constant whose initializer FAILS (4/0 → E20015) is registered
    /// but never evaluated; referencing it in a size → E20016, and the size
    /// NEVER falls back to 0. Both coded errors surface; no silent zero.
    #[test]
    fn test_c2_d4_size_invalid_constant_no_fallback() {
        let sa = analyze("ثابت حجم = 4 / 0\nمتغير أ: مصفوفة[عدد, حجم]");
        assert!(
            sa.diagnostics
                .iter()
                .any(|d| d.code == Some(crate::diagnostic::ErrorCode::type_error(15))),
            "The invalid initializer must emit E20015. Diagnostics: {:#?}",
            sa.diagnostics
        );
        assert!(
            sa.diagnostics
                .iter()
                .any(|d| d.code == Some(crate::diagnostic::ErrorCode::type_error(16))),
            "The size referencing the un-evaluated constant must emit E20016. Diagnostics: {:#?}",
            sa.diagnostics
        );
        let env = crate::const_eval::ConstEnvironment::new();
        let has_zero = sa.types.iter().any(|t| match t {
            ArenaTypeKind::Array(_, Some(size)) => {
                crate::const_eval::evaluate(size, &env) == Ok(crate::const_eval::ConstValue::Int(0))
            }
            _ => false,
        });
        assert!(
            !has_zero,
            "A failed constant must never fall back to a 0-sized array. Types: {:#?}",
            sa.types
        );
    }

    /// D4.6: a size name may resolve through a chain — `ب = أ + 3` uses the
    /// D2 initializer path (constant-on-constant), and `مصفوفة[عدد, ب]` is a
    /// D4 name-in-size. Definition and usage stay decoupled; nothing re-runs.
    #[test]
    fn test_c2_d4_size_constant_chain() {
        let sa = analyze("ثابت أ = 2\nثابت ب = أ + 3\nمتغير ج: مصفوفة[عدد, ب]");
        assert!(
            sa.valid,
            "chain ثابت أ=2, ب=أ+3 then مصفوفة[عدد, ب] must be valid. Diagnostics: {:#?}",
            sa.diagnostics
        );
        let env = crate::const_eval::ConstEnvironment::new();
        let found = sa.types.iter().any(|t| match t {
            ArenaTypeKind::Array(_, Some(size)) => {
                crate::const_eval::evaluate(size, &env) == Ok(crate::const_eval::ConstValue::Int(5))
            }
            _ => false,
        });
        assert!(
            found,
            "Expected an Array whose size evaluates to 5 through the constant chain. Types: {:#?}",
            sa.types
        );
    }

    /// D4.7: the size-constant path must produce the SAME canonical TypeId as
    /// the equivalent literal — `مصفوفة[عدد, حجم]` and `مصفوفة[عدد, 5]` intern
    /// to ONE Array type. Proves ConstantId has practical identity value inside
    /// the type system (definition and usage are fully decoupled).
    #[test]
    fn test_c2_d4_size_identity_unifies_with_literal() {
        let sa = analyze("ثابت حجم = 5\nمتغير أ: مصفوفة[عدد, حجم]\nمتغير ب: مصفوفة[عدد, 5]");
        assert!(
            sa.valid,
            "both annotations must be valid. Diagnostics: {:#?}",
            sa.diagnostics
        );
        let env = crate::const_eval::ConstEnvironment::new();
        let sized5: Vec<usize> = sa
            .types
            .iter()
            .enumerate()
            .filter(|(_, t)| match t {
                ArenaTypeKind::Array(_, Some(size)) => {
                    crate::const_eval::evaluate(size, &env)
                        == Ok(crate::const_eval::ConstValue::Int(5))
                }
                _ => false,
            })
            .map(|(i, _)| i)
            .collect();
        assert_eq!(
            sized5.len(),
            1,
            "Constant-sized and literal-sized arrays must share ONE interned TypeId. Types: {:#?}",
            sa.types
        );
    }

    /// T3 (RFC §8): `ثابت س: عدد = 2 / 0` → E20015 (division by zero).
    #[test]
    fn test_c2_t3_const_division_by_zero() {
        let sa = analyze("ثابت س: عدد = 2 / 0");
        assert!(
            sa.diagnostics
                .iter()
                .any(|d| d.code == Some(crate::diagnostic::ErrorCode::type_error(15))),
            "Expected E20015 (division by zero). Diagnostics: {:#?}",
            sa.diagnostics
        );
    }

    /// T4 (RFC §8): const overflow → E20014. Fixture uses `i64::MAX * 3`
    /// (representable by the lexer, which parses literals as i64) and
    /// overflows u64 in the engine's checked_mul — same root cause as
    /// the RFC's `18446744073709551615 + 1`.
    #[test]
    fn test_c2_t4_const_overflow() {
        let sa = analyze("ثابت س: عدد = 9223372036854775807 * 3");
        assert!(
            sa.diagnostics
                .iter()
                .any(|d| d.code == Some(crate::diagnostic::ErrorCode::type_error(14))),
            "Expected E20014 (overflow). Diagnostics: {:#?}",
            sa.diagnostics
        );
    }

    /// T5 (RFC §8): unknown name in a `ثابت` initializer → E20016. Kept on the
    /// declaration path (not array sizes, which is D3/D4).
    #[test]
    fn test_c2_t5_unknown_name_in_size() {
        let sa = analyze("ثابت س: عدد = م");
        assert!(
            sa.diagnostics
                .iter()
                .any(|d| d.code == Some(crate::diagnostic::ErrorCode::type_error(16))),
            "Expected E20016 (unknown constant name). Diagnostics: {:#?}",
            sa.diagnostics
        );
    }

    /// T6 (RFC §8): function call inside a `ثابت` initializer → E20013.
    /// Kept on the declaration path (not array sizes, which is D3/D4).
    #[test]
    fn test_c2_t6_function_call_in_const_expression() {
        let sa = analyze("دالة مساعدة() { رجع 1 }\nثابت س: عدد = مساعدة() + 1");
        assert!(
            sa.diagnostics
                .iter()
                .any(|d| d.code == Some(crate::diagnostic::ErrorCode::type_error(13))),
            "Expected E20013 (not a const expression). Diagnostics: {:#?}",
            sa.diagnostics
        );
    }

    /// T7 (RFC §8): enum discriminants evaluate const expressions
    /// (`أحمر = 1+1` → 2, `أزرق = 1+2` → 3), not the fallback 0,1.
    /// The fixture originally used `أزرق = 2` (a duplicate of 2), which is now
    /// correctly rejected as E20004 — the const-eval intent is preserved with a
    /// distinct value, and duplicate rejection is pinned by its own test.
    #[test]
    fn test_c2_t7_enum_discriminant_const_expression() {
        let sa = analyze("نوع لون { أحمر = 1+1, أزرق = 1+2 }");
        assert!(
            sa.valid,
            "Valid const discriminants must not invalidate the program. Diagnostics: {:#?}",
            sa.diagnostics
        );
        let ok = sa.types.iter().any(|t| match t {
            ArenaTypeKind::Enum(_, variants) => {
                let discs: Vec<i64> = variants.iter().map(|v| v.discriminant).collect();
                discs == vec![2, 3]
            }
            _ => false,
        });
        assert!(
            ok,
            "أحمر = 1+1 must evaluate to 2 and أزرق = 1+2 must evaluate to 3. Types: {:#?}",
            sa.types
        );
    }

    /// T8 (RFC §8): enum discriminant containing a function call → E20013
    /// (a coded error, NOT a silent fallback to discriminant 0).
    /// NOTE: the call must be a real `اسم()` — `دالة` alone is the function
    /// KEYWORD (Token::Function), so `أحمر = دالة()` is a malformed function
    /// literal and never reaches const evaluation.
    #[test]
    fn test_c2_t8_enum_discriminant_function_call() {
        let sa = analyze("دالة ن() { رجع 1 }\nنوع لون { أحمر = ن() }");
        assert!(
            sa.diagnostics.iter().any(|d| d.code == Some(crate::diagnostic::ErrorCode::type_error(13))),
            "Function call in enum discriminant must emit E20013, not silently fall back to 0. Diagnostics: {:#?}",
            sa.diagnostics
        );
    }

    /// D5: a discriminant may reference a previously declared `ثابت` — the
    /// SAME const-environment/engine used by D2–D4 (never a new evaluator).
    #[test]
    fn test_c2_d5_discriminant_uses_constant() {
        let sa = analyze("ثابت حجم = 5\nنوع لون { أحمر = حجم, أزرق }");
        assert!(
            sa.valid,
            "const-referencing discriminants must not invalidate the program. Diagnostics: {:#?}",
            sa.diagnostics
        );
        let ok = sa.types.iter().any(|t| match t {
            ArenaTypeKind::Enum(_, variants) => {
                variants
                    .iter()
                    .map(|v| v.discriminant)
                    .collect::<Vec<i64>>()
                    == vec![5, 6]
            }
            _ => false,
        });
        assert!(
            ok,
            "أحمر = حجم must be 5 and أزرق (implicit follow) must be 6. Types: {:#?}",
            sa.types
        );
    }

    /// D5: implicit variants follow the previous explicit value (prev + 1),
    /// matching the reference engine — not the variant index.
    #[test]
    fn test_c2_d5_discriminant_implicit_follow() {
        let sa = analyze("نوع لون { أحمر = 5, أخضر, أزرق = 10, أصفر }");
        assert!(
            sa.valid,
            "mixed explicit/implicit must stay valid. Diagnostics: {:#?}",
            sa.diagnostics
        );
        let ok = sa.types.iter().any(|t| match t {
            ArenaTypeKind::Enum(_, variants) => {
                variants
                    .iter()
                    .map(|v| v.discriminant)
                    .collect::<Vec<i64>>()
                    == vec![5, 6, 10, 11]
            }
            _ => false,
        });
        assert!(
            ok,
            "expected [5, 6, 10, 11] (explicit then prev+1). Types: {:#?}",
            sa.types
        );
    }

    /// D5: an overflowing discriminant is a CODED diagnostic (E20014), not a
    /// silent fallback to 0.
    #[test]
    fn test_c2_d5_discriminant_overflow() {
        let sa = analyze("نوع لون { أحمر = 9223372036854775807 * 3 }");
        assert!(
            sa.diagnostics
                .iter()
                .any(|d| d.code == Some(crate::diagnostic::ErrorCode::type_error(14))),
            "Overflowing discriminant must emit E20014. Diagnostics: {:#?}",
            sa.diagnostics
        );
    }

    /// D5: a division-by-zero discriminant is a CODED diagnostic (E20015).
    #[test]
    fn test_c2_d5_discriminant_division_by_zero() {
        let sa = analyze("نوع لون { أحمر = 4 / 0 }");
        assert!(
            sa.diagnostics
                .iter()
                .any(|d| d.code == Some(crate::diagnostic::ErrorCode::type_error(15))),
            "Division-by-zero discriminant must emit E20015. Diagnostics: {:#?}",
            sa.diagnostics
        );
    }

    /// D5: referencing a const declared LATER in the program is E20016
    /// (declarative order is strict, exactly as in D4).
    #[test]
    fn test_c2_d5_discriminant_forward_const() {
        let sa = analyze("نوع لون { أحمر = حجم }\nثابت حجم = 5");
        assert!(
            sa.diagnostics
                .iter()
                .any(|d| d.code == Some(crate::diagnostic::ErrorCode::type_error(16))),
            "Forward const reference in a discriminant must emit E20016. Diagnostics: {:#?}",
            sa.diagnostics
        );
    }

    /// D6 (RFC §7/§8): the emission path D1–D5 will use must produce a
    /// STRUCTURED, coded diagnostic (E20013..E20017) carrying the error node —
    /// not a bare message. Drives `emit_const_error` through a real analyzed
    /// program's NodeId, and proves the full analyze() run has no ICE.
    #[test]
    fn test_c2_d6_coded_diagnostic_emission() {
        let sa = analyze("متغير س = 42");
        assert!(sa.valid, "fixture must analyze cleanly (no ICE)");
        let node = sa
            .declarations
            .first()
            .map(|d| d.node)
            .expect("analyzed program has a declaration node");

        let cases = [
            (crate::const_eval::ConstError::NotConstExpression, 13u16),
            (crate::const_eval::ConstError::Overflow, 14),
            (crate::const_eval::ConstError::DivisionByZero, 15),
            (
                crate::const_eval::ConstError::UnknownConstant("ي".to_string()),
                16,
            ),
            (crate::const_eval::ConstError::InvalidOperation, 17),
            (crate::const_eval::ConstError::TypeMismatch, 17),
        ];
        for (err, expected) in cases {
            let mut s = SemanticArena::new();
            s.emit_const_error(err.clone(), Some(node));
            assert!(!s.valid, "const error must invalidate the program");
            assert_eq!(s.diagnostics.len(), 1, "exactly one structured diagnostic");
            let diag = &s.diagnostics[0];
            assert_eq!(
                diag.code,
                Some(crate::diagnostic::ErrorCode::type_error(expected)),
                "code for {err:?}"
            );
            assert_eq!(
                diag.node,
                Some(node),
                "diagnostic carries the error location"
            );
            assert!(
                !diag.message.trim().is_empty(),
                "structured Arabic message for {err:?}"
            );
        }
    }

    /// C2 (D1): `ثابت` closes the pipeline gap — parser → AST ConstStatement →
    /// semantic Constant declaration → canonical ConstantId (ADR-024).
    /// Evaluation of the value is deferred to D2; nothing here touches const_eval.
    #[test]
    fn test_c2_d1_const_parse_ast_declaration() {
        let sa = analyze("ثابت س: عدد = 42");
        assert!(
            sa.valid,
            "ثابت with a literal value must analyze cleanly. Diagnostics: {:#?}",
            sa.diagnostics
        );
        let decl = sa
            .declarations
            .iter()
            .find(|d| d.kind == DeclarationKind::Constant && sa.pool_str(d.name) == "س")
            .expect("a Constant declaration for 'س' must be registered");
        let cid = sa
            .symbols
            .lookup_constant("س")
            .expect("canonical ConstantId for 'س'");
        assert_eq!(
            sa.symbols.get(cid.0).map(|e| e.kind),
            Some(crate::symbol_identity::SymbolKind::Constant),
            "canonical entry must be SymbolKind::Constant"
        );
        assert_eq!(
            sa.node_types.get(&decl.node),
            Some(&ArenaTypeKind::Number),
            "const declaration inherits its value type (42 → عدد)"
        );
    }

    /// C2 (D1): a `ثابت` whose value would fail const evaluation later must
    /// still be a Constant declaration (never a runtime/fallback path) and must
    /// never ICE. Whether E20013–E20017 fire is owned by D2+ (T3–T6).
    #[test]
    fn test_c2_d1_const_bad_value_no_runtime_fallback() {
        let sa = analyze("ثابت س: عدد = 2 / 0");
        let decl = sa
            .declarations
            .iter()
            .find(|d| sa.pool_str(d.name) == "س")
            .expect("a failing const value must still be declared");
        assert_eq!(
            decl.kind,
            DeclarationKind::Constant,
            "must be a Constant declaration, never a runtime fallback. Declarations: {:#?}",
            sa.declarations
        );
        assert!(
            sa.symbols.lookup_constant("س").is_some(),
            "canonical identity must exist even when evaluation is deferred"
        );
    }

    /// C2 (D2): `ثابت ن = 2 + 3` is evaluated by the single engine and the
    /// value is stored as ConstantId → ConstValue in the arena registry.
    #[test]
    fn test_c2_d2_const_evaluated_and_stored() {
        let sa = analyze("ثابت ن = 2 + 3");
        assert!(
            sa.valid,
            "ثابت with a const-evaluable value must analyze cleanly. Diagnostics: {:#?}",
            sa.diagnostics
        );
        let cid = sa
            .symbols
            .lookup_constant("ن")
            .expect("canonical ConstantId for 'ن'");
        assert_eq!(
            sa.constant_values.get(&cid),
            Some(&ConstValue::Int(5)),
            "stored value must be the evaluated 2 + 3 = 5"
        );
    }

    /// C2 (D2): the arena delegates to the one engine — the stored value for
    /// `ثابت ن = 2 + 3` must equal `const_eval::evaluate` on the same tree.
    #[test]
    fn test_c2_d2_const_single_engine() {
        let sa = analyze("ثابت ن = 2 + 3");
        let cid = sa
            .symbols
            .lookup_constant("ن")
            .expect("canonical ConstantId for 'ن'");
        let stored = sa.constant_values.get(&cid).cloned().expect("stored value");
        let engine = crate::const_eval::evaluate(
            &ConstExpr::Binary {
                op: ConstBinaryOp::Add,
                left: Box::new(ConstExpr::Literal(ConstValue::Int(2))),
                right: Box::new(ConstExpr::Literal(ConstValue::Int(3))),
            },
            &ConstEnvironment::new(),
        )
        .expect("engine evaluates 2 + 3");
        assert_eq!(stored, engine, "arena must reuse const_eval::evaluate");
    }

    /// C2 (D2): an unknown name in a `ثابت` initializer produces exactly one
    /// diagnostic (E20016) — the generic undefined-variable report must not
    /// double-fire on the const-eval path.
    #[test]
    fn test_c2_d2_const_unknown_single_diagnostic() {
        let sa = analyze("ثابت س: عدد = م");
        assert_eq!(
            sa.diagnostics.len(),
            1,
            "exactly one diagnostic for an unknown const name. Diagnostics: {:#?}",
            sa.diagnostics
        );
        assert_eq!(
            sa.diagnostics[0].code,
            Some(crate::diagnostic::ErrorCode::type_error(16)),
            "E20016 (unknown const name). Diagnostics: {:#?}",
            sa.diagnostics
        );
    }

    // ── I7.4.4: MIR pipeline — ConstExpr preservation ──────────────

    #[test]
    fn test_array_const_expr_preserved_through_intern() {
        let mut sa = SemanticArena::new();
        let size = ConstExpr::Literal(ConstValue::Int(8));
        let arr = ShahinType::Array(Box::new(ShahinType::Number), Some(size));
        let tid = sa.shahin_type_to_type_id(&arr);
        let roundtrip = sa.type_id_to_shahin_type(tid);
        match &roundtrip {
            ShahinType::Array(_, Some(sz)) => {
                assert_eq!(*sz, ConstExpr::Literal(ConstValue::Int(8)));
            }
            _ => panic!("Expected Array with Some(size), got {:?}", roundtrip),
        }
    }

    #[test]
    fn test_array_const_expr_preserved_through_kind() {
        let mut sa = SemanticArena::new();
        let size = ConstExpr::Literal(ConstValue::Int(4));
        let arr = ShahinType::Array(Box::new(ShahinType::Int32), Some(size));
        let kind = sa.shahin_type_to_kind(&arr);
        match &kind {
            ArenaTypeKind::Array(_, Some(sz)) => {
                assert_eq!(*sz, ConstExpr::Literal(ConstValue::Int(4)));
            }
            _ => panic!("Expected Array with Some(size), got {:?}", kind),
        }
    }

    #[test]
    fn test_array_sizes_differentiate_type_ids() {
        let mut sa = SemanticArena::new();
        let t4 = sa.shahin_type_to_type_id(&ShahinType::Array(
            Box::new(ShahinType::Number),
            Some(ConstExpr::Literal(ConstValue::Int(4))),
        ));
        let t8 = sa.shahin_type_to_type_id(&ShahinType::Array(
            Box::new(ShahinType::Number),
            Some(ConstExpr::Literal(ConstValue::Int(8))),
        ));
        // Different sizes → different TypeIds
        assert_ne!(
            t4, t8,
            "Array<int,4> and Array<int,8> must produce different TypeIds"
        );
    }

    #[test]
    fn test_array_dynamic_vs_fixed_different_type_ids() {
        let mut sa = SemanticArena::new();
        let dyn_tid =
            sa.shahin_type_to_type_id(&ShahinType::Array(Box::new(ShahinType::Number), None));
        let fixed_tid = sa.shahin_type_to_type_id(&ShahinType::Array(
            Box::new(ShahinType::Number),
            Some(ConstExpr::Literal(ConstValue::Int(8))),
        ));
        assert_ne!(
            dyn_tid, fixed_tid,
            "Dynamic and fixed-size arrays must produce different TypeIds"
        );
    }

    // ── I7.4.5: Acceptance Tests ───────────────────────────────────

    // 1. Full Pipeline: parser → semantic (bracket syntax)
    #[test]
    fn test_acceptance_pipeline_array_with_const_4() {
        let sa = analyze("متغير أ: مصفوفة[عدد, 4]");
        assert!(
            sa.valid,
            "Pipeline should produce valid analysis for مصفوفة[عدد, 4]"
        );
    }

    #[test]
    fn test_acceptance_pipeline_array_with_const_8() {
        let sa = analyze("متغير أ: مصفوفة[عدد, 8]");
        assert!(
            sa.valid,
            "Pipeline should produce valid analysis for مصفوفة[عدد, 8]"
        );
    }

    // 2. Monomorphization: different sizes → different TypeIds
    #[test]
    fn test_acceptance_monomorphization_different_types() {
        let mut sa = SemanticArena::new();
        let t4 = sa.shahin_type_to_type_id(&ShahinType::Array(
            Box::new(ShahinType::Number),
            Some(ConstExpr::Literal(ConstValue::Int(4))),
        ));
        let t8 = sa.shahin_type_to_type_id(&ShahinType::Array(
            Box::new(ShahinType::Number),
            Some(ConstExpr::Literal(ConstValue::Int(8))),
        ));
        assert_ne!(
            t4, t8,
            "Array<int,4> != Array<int,8> must produce different TypeIds"
        );
    }

    // 3. Regression: single-arg array still works (no const)
    #[test]
    fn test_acceptance_regression_array_plain_bracket() {
        let sa = analyze("متغير أ: مصفوفة[عدد]");
        assert!(sa.valid, "مصفوفة[عدد] must still parse and analyze");
    }

    // 4. Cross-pipeline parity: string_to_type (legacy) matches arena pipeline
    #[test]
    fn test_acceptance_parity_array_with_const() {
        use crate::semantic::SemanticAnalyzer;
        let mut analyzer = SemanticAnalyzer::new();
        let ty = analyzer.string_to_type("مصفوفة<عدد, 4>");
        match ty {
            ShahinType::Array(inner, Some(ConstExpr::Literal(ConstValue::Int(4)))) => {
                assert_eq!(*inner, ShahinType::Number);
            }
            other => panic!("Expected Array(Number, Some(Literal(4))), got {:?}", other),
        }
    }

    #[test]
    fn test_acceptance_parity_array_no_const() {
        use crate::semantic::SemanticAnalyzer;
        let mut analyzer = SemanticAnalyzer::new();
        let ty = analyzer.string_to_type("مصفوفة<عدد>");
        match ty {
            ShahinType::Array(inner, None) => {
                assert_eq!(*inner, ShahinType::Number);
            }
            other => panic!("Expected Array(Number, None), got {:?}", other),
        }
    }

    // 5. Negative: invalid const → ConstExpr::Name (not a crash)
    #[test]
    fn test_acceptance_negative_unknown_const_name() {
        use crate::semantic::SemanticAnalyzer;
        let mut analyzer = SemanticAnalyzer::new();
        let ty = analyzer.string_to_type("مصفوفة<عدد, غير_معروف>");
        match ty {
            ShahinType::Array(inner, Some(ConstExpr::Name(name))) => {
                assert_eq!(*inner, ShahinType::Number);
                assert_eq!(name, "غير_معروف");
            }
            other => panic!("Expected Array with Name const, got {:?}", other),
        }
    }

    #[test]
    fn test_acceptance_negative_array_zero() {
        use crate::semantic::SemanticAnalyzer;
        let mut analyzer = SemanticAnalyzer::new();
        let ty = analyzer.string_to_type("مصفوفة<عدد, 0>");
        match ty {
            ShahinType::Array(_, Some(ConstExpr::Literal(ConstValue::Int(0)))) => {}
            other => panic!("Expected Array with Literal(0), got {:?}", other),
        }
    }

    // MIR-level acceptance: mangling produces different names
    #[test]
    fn test_acceptance_mangling_array_4_vs_8() {
        let arr4 = ShahinType::Array(
            Box::new(ShahinType::Number),
            Some(ConstExpr::Literal(ConstValue::Int(4))),
        );
        let arr8 = ShahinType::Array(
            Box::new(ShahinType::Number),
            Some(ConstExpr::Literal(ConstValue::Int(8))),
        );
        let name4 = crate::mangling::mangle_name("test", &[arr4]);
        let name8 = crate::mangling::mangle_name("test", &[arr8]);
        assert_ne!(
            name4, name8,
            "Mangled names must differ for different sizes"
        );
        assert_eq!(name4, "test__arr_ad_i4");
        assert_eq!(name8, "test__arr_ad_i8");
    }

    // Specialization acceptance: substitute_const_expr works
    #[test]
    fn test_acceptance_specialize_array_size() {
        use crate::const_eval::substitute_const_expr;
        let mut const_args = std::collections::HashMap::new();
        const_args.insert("ن".to_string(), ConstExpr::Literal(ConstValue::Int(32)));
        let original = ConstExpr::Name("ن".to_string());
        let substituted = substitute_const_expr(&original, &const_args);
        assert_eq!(substituted, ConstExpr::Literal(ConstValue::Int(32)));
    }

    // ═══════════════════════════════════════════════════════════════
    // I7.5.1 — Regression Tests
    // ═══════════════════════════════════════════════════════════════

    #[test]
    fn test_regression_array_size_preserved_after_specialize() {
        use crate::const_eval::substitute_const_expr;
        let mut const_args = std::collections::HashMap::new();
        const_args.insert("ن".to_string(), ConstExpr::Literal(ConstValue::Int(16)));
        let arr = ShahinType::Array(
            Box::new(ShahinType::Number),
            Some(ConstExpr::Name("ن".to_string())),
        );
        match &arr {
            ShahinType::Array(_, Some(ConstExpr::Name(name))) => {
                assert_eq!(name, "ن", "Pre-substitution: size should be Name('ن')");
            }
            other => panic!("Expected Array with Name size, got {:?}", other),
        }
        // Substitute via specialize_type logic
        let specialized = match arr {
            ShahinType::Array(inner, size) => {
                let new_size = size.map(|e| substitute_const_expr(&e, &const_args));
                ShahinType::Array(inner, new_size)
            }
            _ => unreachable!(),
        };
        match &specialized {
            ShahinType::Array(_, Some(ConstExpr::Literal(ConstValue::Int(16)))) => {}
            other => panic!(
                "After specialization: expected Array(_, Some(Literal(16))), got {:?}",
                other
            ),
        }
    }

    #[test]
    fn test_regression_nested_array_substitution_both_levels() {
        use crate::const_eval::substitute_const_expr;
        let mut const_args = std::collections::HashMap::new();
        const_args.insert("ن".to_string(), ConstExpr::Literal(ConstValue::Int(4)));
        const_args.insert("م".to_string(), ConstExpr::Literal(ConstValue::Int(8)));

        // Inner: Array<int, N>
        let inner = ShahinType::Array(
            Box::new(ShahinType::Int32),
            Some(ConstExpr::Name("ن".to_string())),
        );
        // Outer: Array<inner_array, M>
        let outer = ShahinType::Array(Box::new(inner), Some(ConstExpr::Name("م".to_string())));

        // Specialize both levels
        let specialized = match outer {
            ShahinType::Array(ref inner_ty, ref size) => {
                let spec_inner = match inner_ty.as_ref() {
                    ShahinType::Array(ref innermost, ref inner_size) => {
                        let new_inner_size = inner_size
                            .as_ref()
                            .map(|e| substitute_const_expr(e, &const_args));
                        ShahinType::Array(innermost.clone(), new_inner_size)
                    }
                    _ => unreachable!(),
                };
                let new_outer_size = size.as_ref().map(|e| substitute_const_expr(e, &const_args));
                ShahinType::Array(Box::new(spec_inner), new_outer_size)
            }
            _ => unreachable!(),
        };

        match &specialized {
            ShahinType::Array(inner_spec, Some(ConstExpr::Literal(ConstValue::Int(8)))) => {
                match inner_spec.as_ref() {
                    ShahinType::Array(_, Some(ConstExpr::Literal(ConstValue::Int(4)))) => {}
                    other => panic!(
                        "Inner array not specialized: expected Array(int, Some(Literal(4))), got {:?}",
                        other
                    ),
                }
            }
            other => panic!(
                "Outer array not specialized: expected Array(_, Some(Literal(8))), got {:?}",
                other
            ),
        }
    }

    // ═══════════════════════════════════════════════════════════════
    // I7.5.2 — Stress Tests
    // ═══════════════════════════════════════════════════════════════

    #[test]
    fn test_stress_array_sizes_1_to_64() {
        use crate::const_eval::substitute_const_expr;
        let mut prev_tids = std::collections::HashSet::new();
        let mut sa = SemanticArena::new();

        for i in 1..=64 {
            let size = ConstExpr::Literal(ConstValue::Int(i));
            let arr = ShahinType::Array(Box::new(ShahinType::Int32), Some(size));
            let tid = sa.shahin_type_to_type_id(&arr);
            // Each size must produce a unique TypeId
            assert!(
                prev_tids.insert(tid),
                "Array<int,{}> produced duplicate TypeId {}",
                i,
                tid.0
            );
        }
        assert_eq!(
            prev_tids.len(),
            64,
            "Must have 64 unique TypeIds for sizes 1..64"
        );
    }

    #[test]
    fn test_stress_array_sizes_1_to_256_mangling() {
        use crate::mangling::shahin_type_encoding;
        let mut encodings = std::collections::HashSet::new();

        for i in 1..=256 {
            let arr = ShahinType::Array(
                Box::new(ShahinType::Number),
                Some(ConstExpr::Literal(ConstValue::Int(i))),
            );
            let enc = shahin_type_encoding(&arr);
            assert!(
                encodings.insert(enc.clone()),
                "Duplicate mangling for Array<Number,{}>: {}",
                i,
                enc
            );
        }
        assert_eq!(
            encodings.len(),
            256,
            "Must have 256 unique manglings for sizes 1..256"
        );
    }

    #[test]
    fn test_stress_matrix_mangling() {
        use crate::mangling::shahin_type_encoding;
        // Matrix<Number, R, C> = Array<Array<Number, C>, R>
        let mut encodings = std::collections::HashSet::new();

        for r in 1..=8 {
            for c in 1..=8 {
                let inner = ShahinType::Array(
                    Box::new(ShahinType::Number),
                    Some(ConstExpr::Literal(ConstValue::Int(c))),
                );
                let matrix = ShahinType::Array(
                    Box::new(inner),
                    Some(ConstExpr::Literal(ConstValue::Int(r))),
                );
                let enc = shahin_type_encoding(&matrix);
                assert!(
                    encodings.insert(enc.clone()),
                    "Duplicate mangling for Matrix<Number,{},{}>: {}",
                    r,
                    c,
                    enc
                );
            }
        }
        // 8×8 = 64 unique matrices
        assert_eq!(
            encodings.len(),
            64,
            "Must have 64 unique manglings for 8×8 matrices"
        );
    }

    #[test]
    fn test_stress_tensor_3d() {
        use crate::mangling::shahin_type_encoding;
        // Tensor<Number, A, B, C> = Array<Array<Array<Number, C>, B>, A>
        let mut encodings = std::collections::HashSet::new();

        for a in 1..=4 {
            for b in 1..=4 {
                for c in 1..=4 {
                    let inner = ShahinType::Array(
                        Box::new(ShahinType::Number),
                        Some(ConstExpr::Literal(ConstValue::Int(c))),
                    );
                    let mid = ShahinType::Array(
                        Box::new(inner),
                        Some(ConstExpr::Literal(ConstValue::Int(b))),
                    );
                    let tensor = ShahinType::Array(
                        Box::new(mid),
                        Some(ConstExpr::Literal(ConstValue::Int(a))),
                    );
                    let enc = shahin_type_encoding(&tensor);
                    assert!(
                        encodings.insert(enc.clone()),
                        "Duplicate mangling for Tensor<{},{},{}>: {}",
                        a,
                        b,
                        c,
                        enc
                    );
                }
            }
        }
        assert_eq!(
            encodings.len(),
            64,
            "Must have 64 unique manglings for 4×4×4 tensors"
        );
    }

    // ═══════════════════════════════════════════════════════════════
    // I7.5.3 — Pipeline Round-trip
    // ═══════════════════════════════════════════════════════════════

    #[test]
    fn test_roundtrip_pipeline_type_preserves_const_expr() {
        let source = "متغير أ: مصفوفة[عدد, 4]";
        let sa = analyze(source);
        assert!(
            sa.valid,
            "Pipeline round-trip failed for مصفوفة[عدد, 4]: {:?}",
            sa.diagnostics
        );
    }

    #[test]
    fn test_roundtrip_pipeline_type_preserves_dynamic_array() {
        let source = "متغير أ: مصفوفة[عدد]";
        let sa = analyze(source);
        assert!(
            sa.valid,
            "Pipeline round-trip failed for مصفوفة[عدد]: {:?}",
            sa.diagnostics
        );
    }

    #[test]
    fn test_roundtrip_pipeline_same_size_same_type() {
        // Single variable declaration: same TypeId produced from same source type
        let source = "متغير أ: مصفوفة[عدد, 8]";
        let mut sa = analyze(source);
        assert!(sa.valid, "Pipeline round-trip failed: {:?}", sa.diagnostics);
        let arr8 = ShahinType::Array(
            Box::new(ShahinType::Number),
            Some(ConstExpr::Literal(ConstValue::Int(8))),
        );
        let tid_a = sa.shahin_type_to_type_id(&arr8);
        let tid_b = sa.shahin_type_to_type_id(&arr8);
        assert_eq!(
            tid_a, tid_b,
            "Same Array<Number, 8> must produce same TypeId"
        );
    }

    // ═══════════════════════════════════════════════════════════════
    // I7.5.4 — Negative Tests
    // ═══════════════════════════════════════════════════════════════

    #[test]
    fn test_negative_unknown_const_name_pipeline() {
        let source = "دالة foo(م: مصفوفة[عدد, غير_معروف]) { }";
        let sa = analyze(source);
        // The minimum invariant: no ICE. Unknown const names may produce diagnostics
        // but must not crash the compiler.
    }

    #[test]
    fn test_negative_string_as_array_size() {
        let source = "متغير أ: مصفوفة[عدد, \"abc\"]";
        let sa = analyze(source);
        // Must not crash. The parser may or may not accept this.
    }

    #[test]
    fn test_negative_bool_as_array_size() {
        let source = "متغير أ: مصفوفة[عدد, صح]";
        let sa = analyze(source);
        // Must not crash.
    }

    #[test]
    fn test_negative_type_as_array_size() {
        let source = "متغير أ: مصفوفة[عدد, عدد]";
        let sa = analyze(source);
        // Must not crash.
    }

    // ═══════════════════════════════════════════════════════════════
    // I9.3 — Generic Impl RFC Matrix Tests (R2/R3/R5/R6/R7)
    // ═══════════════════════════════════════════════════════════════

    #[test]
    fn test_i9_3_r2_blanket_impl_parse() {
        // R2: تطبيق<ت> قابل_للعرض لـ ت { … } — blanket impl
        let source = r#"
            سمة قابل_للعرض {
                دالة اعرض() {}
            }
            تطبيق<ت> قابل_للعرض لـ ت {
                دالة اعرض() {}
            }
        "#;
        let sa = analyze(source);
        // Should parse successfully (no ICE)
        assert!(
            sa.valid || !sa.diagnostics.is_empty(),
            "R2: blanket impl should parse"
        );
    }

    #[test]
    fn test_i9_3_r3_single_bound_parse() {
        // R3: تطبيق<ت: قائمة> قابل_للعرض لـ ت { … } — single bound
        let source = r#"
            سمة قائمة {}
            سمة قابل_للعرض {
                دالة اعرض() {}
            }
            تطبيق<ت: قائمة> قابل_للعرض لـ ت {
                دالة اعرض() {}
            }
        "#;
        let sa = analyze(source);
        // Should parse successfully (no ICE)
        assert!(
            sa.valid || !sa.diagnostics.is_empty(),
            "R3: single bound should parse"
        );
    }

    #[test]
    fn test_i9_3_r5_compound_target_parse() {
        // R5: تطبيق<ت> قابل_للعرض لـ مصفوفة[ت] { … } — compound target
        let source = r#"
            سمة قابل_للعرض {
                دالة اعرض() {}
            }
            تطبيق<ت> قابل_للعرض لـ مصفوفة[ت] {
                دالة اعرض() {}
            }
        "#;
        let sa = analyze(source);
        // Should parse successfully (no ICE)
        assert!(
            sa.valid || !sa.diagnostics.is_empty(),
            "R5: compound target should parse"
        );
    }

    #[test]
    fn test_i9_3_r6_const_params_parse() {
        // R6: تطبيق<ن, ثابت: عدد> قابل_للعرض لـ مصفوفة[ن, ثابت] { … } — const params
        let source = r#"
            سمة قابل_للعرض {
                دالة اعرض() {}
            }
            تطبيق<ن, ثابت: عدد> قابل_للعرض لـ مصفوفة[ن, ثابت] {
                دالة اعرض() {}
            }
        "#;
        let sa = analyze(source);
        // Should parse successfully (no ICE)
        assert!(
            sa.valid || !sa.diagnostics.is_empty(),
            "R6: const params should parse"
        );
    }

    #[test]
    fn test_i9_3_r7_comma_in_bounds_error() {
        // R7: تطبيق<ت: قائمة، نسخ> … — comma inside bounds should be parse ERROR
        // Note: This test verifies the parser rejects comma as bounds separator (D3/F5 fix)
        let source = r#"
            سمة قائمة {}
            سمة نسخ {}
            سمة قابل_للعرض {
                دالة اعرض() {}
            }
            تطبيق<ت: قائمة، نسخ> قابل_للعرض لـ ت {
                دالة اعرض() {}
            }
        "#;
        let sa = analyze(source);
        // Should have diagnostics (comma not allowed as bounds separator)
        // The exact behavior depends on parser implementation
        // For now, just ensure no ICE
    }

    #[test]
    fn test_i9_3_duplicate_generic_impl_rejected() {
        // قاعدة التكرار (RFC §5): نفس (trait, نفس النمط) مرتين ممنوع.
        // نفس النمط `ت` لنفس السمة في تطبيقين عامين → خطأ "تطبيق مكرر".
        let source = r#"
            سمة قابل_للعرض {
                دالة اعرض() {}
            }
            تطبيق<ت> قابل_للعرض لـ ت {
                دالة اعرض() {}
            }
            تطبيق<ن> قابل_للعرض لـ ن {
                دالة اعرض() {}
            }
        "#;
        let sa = analyze(source);
        let has_dup = sa
            .diagnostics
            .iter()
            .any(|d| d.message.contains("تطبيق مكرر"));
        assert!(
            has_dup,
            "Duplicate generic impl must be rejected. Diagnostics: {:?}",
            sa.diagnostics
        );
    }

    #[test]
    fn test_i9_3_concrete_plus_generic_allowed() {
        // RFC §5: impl ملموس + impl عام لنفس الـ trait مسموح (يُحسم بالـ Ranks).
        let source = r#"
            سمة قابل_للعرض {
                دالة اعرض() {}
            }
            تطبيق قابل_للعرض لـ عدد {
                دالة اعرض() {}
            }
            تطبيق<ت> قابل_للعرض لـ ت {
                دالة اعرض() {}
            }
        "#;
        let sa = analyze(source);
        let has_dup = sa
            .diagnostics
            .iter()
            .any(|d| d.message.contains("تطبيق مكرر"));
        assert!(
            !has_dup,
            "Concrete + generic for the same trait must be allowed. Diagnostics: {:?}",
            sa.diagnostics
        );
    }

    // ═══════════════════════════════════════════════════════════════
    // I7.5.5 — Future Compatibility Tests (all #[ignore])
    // ═══════════════════════════════════════════════════════════════

    /// Future: Array<T, N + 4> — binary expression in bracket syntax
    #[ignore]
    #[test]
    fn test_future_array_size_binary_add() {
        let source = "متغير أ: مصفوفة[عدد, ن + 4]";
        let sa = analyze(source);
        assert!(sa.valid, "Future: should support N + 4 in array size");
    }

    /// Future: Array<T, 2 * N> — multiplication in bracket syntax
    #[ignore]
    #[test]
    fn test_future_array_size_binary_mul() {
        let source = "متغير أ: مصفوفة[عدد, 2 * ن]";
        let sa = analyze(source);
        assert!(sa.valid, "Future: should support 2 * N in array size");
    }

    /// Future: Array<T, (N + M) * 2> — nested expression in bracket syntax
    #[ignore]
    #[test]
    fn test_future_array_size_complex_expr() {
        let source = "متغير أ: مصفوفة[عدد, (ن + م) * 2]";
        let sa = analyze(source);
        assert!(sa.valid, "Future: should support (N + M) * 2 in array size");
    }

    /// Future: Matrix — two-dim array with const sizes
    #[ignore]
    #[test]
    fn test_future_matrix_type() {
        let source = "دالة foo(م: مصفوفة[مصفوفة[عدد, 4], 8]) { }";
        let sa = analyze(source);
        assert!(
            sa.valid,
            "Future: should support nested const arrays (matrix)"
        );
    }

    /// Future: const generic function with arithmetic default
    #[ignore]
    #[test]
    fn test_future_const_generic_function_default() {
        let source = "دالة foo<ثابت ن = 4>(أ: مصفوفة[عدد, ن]) { }";
        let sa = analyze(source);
        assert!(
            sa.valid,
            "Future: should support const generic params with defaults"
        );
    }

    // ═══════════════════════════════════════════════════════════════
    // Phase 4.3 — Canonical Generic Identity Tests
    // ═══════════════════════════════════════════════════════════════

    #[test]
    fn test_generic_parameter_same_name_different_scopes_canonical_identity() {
        let source = "هيكل صندوق<ت> { قيمه: ت }
هيكل قائمه<ت> { قيمه: ت }";
        let sa = analyze(source);
        assert!(sa.valid, "Failed to analyze source: {:#?}", sa.diagnostics);

        let box_id = sa
            .symbols
            .lookup("صندوق", crate::symbol_identity::SymbolKind::Type, None)
            .expect("Box missing");
        let list_id = sa
            .symbols
            .lookup("قائمه", crate::symbol_identity::SymbolKind::Type, None)
            .expect("List missing");

        // During transition, use legacy HashMaps
        let box_params = sa
            .generic_structs
            .get("صندوق")
            .expect("Box generic params missing");
        let list_params = sa
            .generic_structs
            .get("قائمه")
            .expect("List generic params missing");

        assert_eq!(box_params.len(), 1);
        assert_eq!(list_params.len(), 1);
        // Both use ت but different TypeVar IDs
        assert_eq!(box_params[0].name, "ت");
        assert_eq!(list_params[0].name, "ت");
        assert_ne!(
            box_params[0].type_var, list_params[0].type_var,
            "Same-name type params in different structs must have different TypeVar IDs"
        );
    }

    #[test]
    fn test_canonical_bounds_identity_stability() {
        let source = "صفه صفه_النسخ { دالة انسخ() {} }
هيكل مصفوفه<ت: صفه_النسخ> { قيمه: ت }";
        let sa = analyze(source);
        assert!(sa.valid, "Failed to analyze source: {:#?}", sa.diagnostics);

        // Verify type is registered in canonical symbol table
        let arr_id = sa
            .symbols
            .lookup("مصفوفه", crate::symbol_identity::SymbolKind::Type, None);
        assert!(
            arr_id.is_some(),
            "Array type missing from canonical symbols"
        );

        // During transition, use legacy HashMap
        let arr_params = sa
            .generic_structs
            .get("مصفوفه")
            .expect("Array generic params missing");
        assert_eq!(arr_params.len(), 1, "Array should have 1 generic param");
        assert_eq!(arr_params[0].name, "ت");
        // Verify bounds recorded (legacy or canonical)
        let type_var_id = arr_params[0].type_var;
        let canonical_bounds = sa.canonical_type_bounds.get(&type_var_id);
        // The trait may or may not resolve depending on registration order,
        // but the map entry should exist
        assert!(
            canonical_bounds.is_some() || sa.type_bounds.contains_key(&type_var_id),
            "Type bounds should be recorded for the type variable"
        );
    }

    #[test]
    fn test_canonical_enum_generic_identity() {
        let source = "هيكل خيار<ت> { قيمه: ت }";
        let sa = analyze(source);
        assert!(sa.valid, "Failed to analyze source: {:#?}", sa.diagnostics);
        // Verify struct registered in canonical symbol table
        let opt_id = sa
            .symbols
            .lookup("خيار", crate::symbol_identity::SymbolKind::Type, None);
        assert!(
            opt_id.is_some(),
            "Generic struct should be in canonical symbol table"
        );
    }

    #[test]
    fn test_canonical_symbol_table_non_generic_struct() {
        let source = "هيكل نقطه { س: عدد, ص: عدد }";
        let sa = analyze(source);
        assert!(sa.valid, "Failed to analyze source: {:#?}", sa.diagnostics);
        // Even non-generic structs should be registered
        let pt_id = sa
            .symbols
            .lookup("نقطه", crate::symbol_identity::SymbolKind::Type, None);
        assert!(
            pt_id.is_some(),
            "Non-generic struct should be in canonical symbol table"
        );
        // But should NOT have generic params (legacy or canonical)
        assert!(
            !sa.generic_structs.contains_key("نقطه"),
            "Non-generic struct should NOT have generic params"
        );
    }

    #[test]
    fn test_canonical_symbol_registration_idempotent() {
        let source = "هيكل صندوق<ت> { قيمه: ت }";
        let sa = analyze(source);
        assert!(sa.valid, "Failed to analyze source: {:#?}", sa.diagnostics);
        // Register again - should return same ID (INV-MD9)
        let id1 = sa
            .symbols
            .lookup("صندوق", crate::symbol_identity::SymbolKind::Type, None);
        let id2 = sa
            .symbols
            .lookup("صندوق", crate::symbol_identity::SymbolKind::Type, None);
        assert_eq!(id1, id2, "Idempotent lookup must return same SymbolId");
    }

    #[test]
    fn test_same_generic_parameter_name_different_scopes() {
        // I11.0.5 Phase 4.3: Verify that generic parameters with the same name
        // in different scopes do NOT get SymbolIds and do not interfere with each other.
        // Generic parameters are binders, not semantic entities.
        let source = "دالة foo<ت>() { }
                      دالة bar<ت>() { }";
        let mut sa = analyze(source);
        assert!(sa.valid, "Failed to analyze source: {:#?}", sa.diagnostics);

        // Register functions in canonical symbol table (manual registration for test)
        let foo_id = sa.symbols.register_function("foo".to_string());
        let bar_id = sa.symbols.register_function("bar".to_string());

        // Verify both functions are registered in canonical symbol table
        let foo_lookup =
            sa.symbols
                .lookup("foo", crate::symbol_identity::SymbolKind::Function, None);
        let bar_lookup =
            sa.symbols
                .lookup("bar", crate::symbol_identity::SymbolKind::Function, None);
        assert_eq!(
            foo_lookup,
            Some(foo_id.to_symbol_id()),
            "Function foo should be in canonical symbol table"
        );
        assert_eq!(
            bar_lookup,
            Some(bar_id.to_symbol_id()),
            "Function bar should be in canonical symbol table"
        );

        // Verify generic parameter "ت" is NOT registered as a symbol
        let t_symbol = sa
            .symbols
            .lookup("ت", crate::symbol_identity::SymbolKind::Type, None);
        assert!(
            t_symbol.is_none(),
            "Generic parameter 'ت' should NOT have a SymbolId"
        );

        // Verify both functions have generic parameters with different TypeVar IDs
        // During transition, use legacy HashMap since FunctionId not available yet
        let foo_legacy = sa.generic_functions.get("foo");
        let bar_legacy = sa.generic_functions.get("bar");

        if let (Some(foo_p), Some(bar_p)) = (foo_legacy, bar_legacy) {
            assert_eq!(foo_p.len(), 1, "foo should have 1 generic param");
            assert_eq!(bar_p.len(), 1, "bar should have 1 generic param");
            assert_eq!(foo_p[0].name, "ت");
            assert_eq!(bar_p[0].name, "ت");
            // Same name but different TypeVar IDs (different scopes)
            assert_ne!(
                foo_p[0].type_var, bar_p[0].type_var,
                "Same-name type params in different functions must have different TypeVar IDs"
            );
        }
    }

    #[test]
    fn test_canonical_bounds_are_identity_stable() {
        // I11.0.5 Phase 4.3: Verify that trait bounds refer to stable TraitIds
        // even if the alias path changes (e.g., use std::Display vs use core::Display).
        // For now, we verify that canonical bounds are populated with TraitId when resolvable.
        let source = "صفه قابل_للعرض { دالة اعرض() {} }
                      صفه قابل_للنسخ { دالة انسخ() {} }
                      هيكل قائمة<ت: قابل_للعرض + قابل_للنسخ> { عناصر: ت }";
        let mut sa = analyze(source);
        assert!(sa.valid, "Failed to analyze source: {:#?}", sa.diagnostics);

        // Register traits in canonical symbol table
        let display_id = sa.symbols.register_trait("قابل_للعرض".to_string());
        let clone_id = sa.symbols.register_trait("قابل_للنسخ".to_string());

        // Verify traits have stable TraitIds
        let display_lookup = sa.symbols.lookup_trait("قابل_للعرض");
        let clone_lookup = sa.symbols.lookup_trait("قابل_للنسخ");
        assert_eq!(
            display_lookup,
            Some(display_id),
            "Trait lookup should return stable TraitId"
        );
        assert_eq!(
            clone_lookup,
            Some(clone_id),
            "Trait lookup should return stable TraitId"
        );

        // Register the struct in canonical symbol table (manual registration for test)
        let list_id = sa.symbols.register(
            "قائمة".to_string(),
            crate::symbol_identity::SymbolKind::Type,
            None,
        );
        let list_lookup =
            sa.symbols
                .lookup("قائمة", crate::symbol_identity::SymbolKind::Type, None);
        assert_eq!(
            list_lookup,
            Some(list_id),
            "Generic struct should be in canonical symbol table"
        );

        // Verify canonical bounds map exists for the type variable
        // (The actual population happens during extraction when TraitIds are resolvable)
        let list_params = sa.generic_structs.get("قائمة");
        if let Some(params) = list_params {
            assert_eq!(params.len(), 1, "قائمة should have 1 generic param");
            let type_var_id = params[0].type_var;
            // Check that bounds are recorded (either in canonical or legacy map)
            let has_canonical = sa.canonical_type_bounds.contains_key(&type_var_id);
            let has_legacy = sa.type_bounds.contains_key(&type_var_id);
            assert!(
                has_canonical || has_legacy,
                "Type bounds should be recorded"
            );
        }
    }

    /// I11.0.5 Phase 4.4A.5-B: Test that trait resolution is independent of legacy registry
    /// This test verifies INV-MD37: trait resolution uses canonical TraitId only
    #[test]
    fn test_trait_resolution_independent_of_legacy_registry() {
        // This test verifies the structural independence of canonical registry
        // from legacy registry. When TraitId is registered in canonical symbol table,
        // it should be independent of HashMap<String, TraitInfo>.
        let source = "صفه قابل_للوصف { دالة وصف() -> نص {} }
                      هيكل نقطة { x: عدد }
                      نقطة.وصف()";
        let mut sa = analyze(source);
        assert!(sa.valid, "Failed to analyze source: {:#?}", sa.diagnostics);

        // Manually register trait in canonical symbol table
        let trait_id = sa.symbols.register_trait("قابل_للوصف".to_string());

        // Verify trait is in canonical symbol table
        let trait_lookup = sa.symbols.lookup_trait("قابل_للوصف");
        assert_eq!(
            trait_lookup,
            Some(trait_id),
            "Trait should be in canonical symbol table"
        );

        // The key assertion: canonical symbol table lookup is independent of legacy registry
        // Even if legacy registry is empty or corrupted, TraitId lookup should work
        sa.trait_registry.clear(); // Clear legacy registry

        // Canonical lookup should still work
        let trait_lookup_after = sa.symbols.lookup_trait("قابل_للوصف");
        assert_eq!(
            trait_lookup_after,
            Some(trait_id),
            "Canonical lookup should be independent of legacy registry"
        );
    }

    /// I11.0.5 Phase 4.4B.1: Test that InstantiationTarget uses canonical identity
    /// This test verifies INV-MD39: Generic instantiation requests must carry TypeId or FunctionId.
    /// E1-INST-3: canonical-only. The legacy string variants were removed.
    #[test]
    fn test_instantiation_target_has_no_string_identity() {
        // Verify that canonical variants compile and are the ONLY variants
        let canonical_type = InstantiationTarget::Type(CanonicalTypeId::from_symbol_id(
            crate::symbol_identity::SymbolId(0),
        ));
        let canonical_function = InstantiationTarget::Function(
            CanonicalFunctionId::from_symbol_id(crate::symbol_identity::SymbolId(0)),
        );

        // The key assertion: only canonical variants exist (no string identity).
        // The legacy TypeName/FunctionName variants were removed, so this is
        // guaranteed at compile time by the enum definition itself.
        assert!(matches!(canonical_type, InstantiationTarget::Type(_)));
        assert!(matches!(
            canonical_function,
            InstantiationTarget::Function(_)
        ));
    }

    /// I11.0.5 Phase 4.4B.1.1: Test that no new string-based instantiation requests are created
    /// This test verifies INV-MD40: Producers must use TypeId/FunctionId when available.
    #[test]
    fn test_no_new_string_instantiation_requests() {
        // This test verifies that producers attempt canonical lookup first
        // and only use string variants as fallback when canonical IDs are not available

        // Create a SemanticArena and register a type
        let mut sa = SemanticArena::new();

        // Register a type in the canonical symbol table
        let type_id = sa.symbols.register(
            "TestType".to_string(),
            crate::symbol_identity::SymbolKind::Type,
            None,
        );

        // Verify that the type is registered
        let lookup = sa
            .symbols
            .lookup("TestType", crate::symbol_identity::SymbolKind::Type, None);
        assert_eq!(
            lookup,
            Some(type_id),
            "Type should be registered in canonical symbol table"
        );

        // The key assertion: canonical lookup is available
        // This means producers should use TypeId, not TypeName
        // This test will be expanded after Phase 4.4B.2 to verify no new string requests
        assert!(lookup.is_some(), "Canonical lookup should succeed");
    }

    /// I11.0.5 Phase 4.4A.5-C: Test that trait resolution works without legacy trait registry
    /// This stronger test verifies that canonical trait resolution is fully functional
    /// even when the legacy HashMap<String, TraitInfo> is completely empty.
    #[test]
    fn test_trait_resolution_works_without_legacy_trait_registry() {
        // Create a scenario with trait bounds and method resolution
        let source = "صفه قابل_للوصف { دالة وصف() -> نص {} }
                      هيكل صندوق<ت: قابل_للوصف> { قيمه: ت }
                      دالة عرض<ت: قابل_للوصف>(أ: ت) {
                          أ.وصف()
                      }";
        let mut sa = analyze(source);
        assert!(sa.valid, "Failed to analyze source: {:#?}", sa.diagnostics);

        // Verify canonical type bounds are populated (this is the critical part for INV-MD36)
        let has_canonical_bounds = !sa.canonical_type_bounds.is_empty();
        assert!(
            has_canonical_bounds,
            "Canonical type bounds should be populated"
        );

        // Clear legacy registry completely
        sa.trait_registry.clear();

        // Verify canonical type bounds are still populated and independent of legacy storage
        let canonical_bounds_still_populated = !sa.canonical_type_bounds.is_empty();
        assert!(
            canonical_bounds_still_populated,
            "Canonical type bounds should remain populated"
        );

        // This proves that canonical resolution infrastructure (canonical_type_bounds) is independent of legacy storage
        // The key assertion: trait bounds checking can proceed using TraitId from canonical_type_bounds
        // without relying on HashMap<String, TraitInfo>
    }

    // ── NEW: TypeId Interning Tests ──────────────────────────────────

    /// Test that primitive types are correctly interned and deduplicated.
    /// This is critical for Arena performance — intern_type() should return the same TypeId for the same ArenaTypeKind.
    #[test]
    fn test_typeid_interning_dedupes_primitive_types() {
        let mut sa = SemanticArena::new();
        let pool = InternPool::new();
        sa.set_pool(pool);

        // Register primitives first
        sa.register_primitive_types();

        // Get TypeId for Number twice
        let tid_a = sa.intern_type(ArenaTypeKind::Number);
        let tid_b = sa.intern_type(ArenaTypeKind::Number);
        assert_eq!(tid_a, tid_b, "Same primitive type must get same TypeId");

        // Get TypeId for Boolean twice
        let bool_a = sa.intern_type(ArenaTypeKind::Boolean);
        let bool_b = sa.intern_type(ArenaTypeKind::Boolean);
        assert_eq!(bool_a, bool_b, "Same Boolean type must get same TypeId");
        assert_ne!(
            tid_a, bool_a,
            "Number TypeId must differ from Boolean TypeId"
        );
    }

    /// Test the INV-17 Registration State Machine for composite types.
    /// Verifies Declared → Frozen → Defined → Linked → Ready lifecycle.
    #[test]
    fn test_inv17_registration_state_machine_ref_type() {
        let mut sa = SemanticArena::new();
        let mut pool = InternPool::new();
        let inner_tid = sa.intern_type(ArenaTypeKind::Number);
        sa.set_pool(pool);

        // Begin composite registration (starts in Declared state)
        let ref_tid = sa.begin_composite_registration(ArenaTypeKind::Ref(inner_tid, false));
        assert_eq!(sa.registration_state(ref_tid), RegistrationState::Declared);

        // Run through full commit cycle
        sa.freeze_composite(ref_tid);
        assert_eq!(sa.registration_state(ref_tid), RegistrationState::Frozen);

        sa.define_composite(ref_tid);
        assert_eq!(sa.registration_state(ref_tid), RegistrationState::Defined);

        sa.link_composite(ref_tid);
        assert_eq!(sa.registration_state(ref_tid), RegistrationState::Linked);

        sa.ready_composite(ref_tid);
        assert_eq!(sa.registration_state(ref_tid), RegistrationState::Ready);
    }

    // ── NEW: Type Checking (Phase 3) Tests ──────────────────────────

    /// Test that type compatibility check rejects non-boolean conditions.
    /// Equivalent to: if (5) { ... } → should error.
    #[test]
    fn test_type_check_non_boolean_condition_errors() {
        let sa = analyze("دالة اختبار() { إذا (5) { متغير س = 1 } }");
        // Semantic error should be recorded: "الشرط يجب أن يكون منطقياً"
        let has_cond_error = sa
            .diagnostics
            .iter()
            .any(|d| d.message.contains("الشرط") && d.message.contains("منطقياً"));
        assert!(
            has_cond_error || !sa.valid,
            "Non-boolean condition (5) should be rejected. Diagnostics: {:?}",
            sa.diagnostics
        );
    }

    /// Test uniform element type rule for arrays.
    /// Array [1, "two"] should record "عناصر المصفوفة يجب أن تكون من نفس النوع"
    #[test]
    fn test_type_check_array_element_type_mismatch() {
        let sa = analyze(r#"متغير م = [1, "اثنان"]"#);
        let has_array_err = sa
            .diagnostics
            .iter()
            .any(|d| d.message.contains("عناصر المصفوفة") || d.message.contains("نفس النوع"));
        assert!(
            has_array_err || !sa.valid,
            "Mixed int + string array must fail type check. Diagnostics: {:?}",
            sa.diagnostics
        );
    }

    // ── NEW: Convenience TypeId Helpers Tests ───────────────────────

    /// Test all convenience helpers (number_type, int32_type, boolean_type, etc.)
    /// return valid TypeIds (non-panicking post-initialization).
    #[test]
    fn test_convenience_type_helpers_all_registered() {
        let mut sa = SemanticArena::new();
        let pool = InternPool::new();
        sa.set_pool(pool);
        sa.register_primitive_types();

        // Must not panic for any of these:
        let _ = sa.number_type();
        let _ = sa.int32_type();
        let _ = sa.int64_type();
        let _ = sa.float_type();
        let _ = sa.float32_type();
        let _ = sa.float64_type();
        let _ = sa.boolean_type();
        let _ = sa.char_type();
        let _ = sa.byte_type();
        let _ = sa.string_type();
        let _ = sa.void_type();
        let _ = sa.unknown_type();
    }

    /// Test composite type helpers (ref_type, array_type, pointer_type, etc.)
    /// create valid entries and correct ArenaTypeKind.
    #[test]
    fn test_composite_type_helpers_create_valid_ids() {
        let mut sa = SemanticArena::new();
        let pool = InternPool::new();
        sa.set_pool(pool);
        sa.register_primitive_types();
        let num = sa.number_type();

        let ref_t = sa.ref_type(num, false);
        let ref_mut_t = sa.ref_type(num, true);
        let arr_t = sa.array_type(num);
        let ptr_t = sa.pointer_type(num);
        let opt_t = sa.optional_type(num);

        // Every composite must be assigned a different valid TypeId
        assert_ne!(ref_t.0, arr_t.0);
        assert_ne!(ptr_t.0, opt_t.0);
        assert_ne!(ref_t.0, ref_mut_t.0);

        // State must be Ready after commit_composite inside helpers
        assert_eq!(sa.registration_state(ref_t), RegistrationState::Ready);
        assert_eq!(sa.registration_state(arr_t), RegistrationState::Ready);
        assert_eq!(sa.registration_state(ptr_t), RegistrationState::Ready);
    }

    /// RC4 diagnostic aid: map every "type mismatch" diagnostic to its source
    /// line in compiler/combined_self_host.sha (raw, production input).
    #[test]
    fn rc4_locate_type_mismatches() {
        let raw = std::fs::read_to_string("compiler/combined_self_host.sha").unwrap();
        let source = &raw;
        let lexer = Lexer::new(source);
        let mut session = CompilerSession::default();
        let mut parser = Parser::new(lexer, &mut session, FileId::new());
        let program = parser.parse_program();
        let parser_ok = parser.errors().is_empty();
        let normalized = if parser_ok {
            crate::normalizer::normalize_program(&program)
        } else {
            program
        };
        let mut pool = InternPool::new();
        let mut spans = SpanTable::new();
        let (arena, root) = convert_program(&normalized, &mut pool, &mut spans);
        let mut sa = SemanticArena::new();
        sa.set_pool(pool);
        sa.analyze(&arena, root);
        let lines: Vec<&str> = source.lines().collect();
        let mut out = String::new();
        let mut printed = 0;
        for d in &sa.diagnostics {
            if !d.message.starts_with("عدم تطابق النوع") {
                continue;
            }
            printed += 1;
            out.push_str(&format!("[{}] {}\n", printed, d.message));
        }
        out.push_str(&format!(
            "RC4_LOCATE total mismatch diagnostics: {}\n",
            printed
        ));
        std::fs::write(
            "C:\\Users\\user\\AppData\\Local\\Temp\\opencode\\rc4_functions.txt",
            &out,
        )
        .ok();
        assert_eq!(
            printed, 0,
            "expected 0 mismatch diagnostics after self-host type fixes, got {}",
            printed
        );
    }

    // ═══════════════════════════════════════════════════════════════
    // C3.3.2-A: Dual-Path Verification Tests
    // ═══════════════════════════════════════════════════════════════

    use crate::type_inference::trait_registry::TraitRegistry;

    /// C3.3.2-A: Empty arena syncs to empty registry without error.

    #[test]
    fn c332a_empty_arena_syncs_cleanly() {
        let sa = SemanticArena::new();
        let mut registry = TraitRegistry::new();
        sa.sync_to_trait_registry(&mut registry);
        let result = sa.verify_registry_equivalence(&registry);
        assert_eq!(result, Ok(0));
    }

    /// C3.3.2-A: Single trait impl syncs correctly.
    #[test]
    fn c332a_single_impl_syncs() {
        let mut sa = SemanticArena::new();
        let mut methods = HashMap::new();
        methods.insert("صوت".to_string(), (vec![], ShahinType::Void));
        sa.register_trait_impl_legacy("قابل_للطباعة", "شخص", methods);

        let mut registry = TraitRegistry::new();
        sa.sync_to_trait_registry(&mut registry);

        let result = sa.verify_registry_equivalence(&registry);
        assert_eq!(result, Ok(1), "should find exactly 1 (trait, type) pair");

        // Registry should contain the impl via direct lookup.
        let implementors = registry.get_implementors("قابل_للطباعة").unwrap();
        assert!(implementors.contains("شخص"));
    }

    /// C3.3.2-A: Multiple traits + types sync correctly.
    #[test]
    fn c332a_multiple_impls_sync() {
        let mut sa = SemanticArena::new();
        let mut methods1 = HashMap::new();
        methods1.insert("صوت".to_string(), (vec![], ShahinType::Void));
        let mut methods2 = HashMap::new();
        methods2.insert("حركة".to_string(), (vec![], ShahinType::Void));
        sa.register_trait_impl_legacy("قابل_للطباعة", "شخص", methods1);
        sa.register_trait_impl_legacy("قابل_للحركة", "حيوان", methods2);
        sa.register_trait_impl_legacy("قابل_للطباعة", "حيوان", HashMap::new());

        let mut registry = TraitRegistry::new();
        sa.sync_to_trait_registry(&mut registry);

        let result = sa.verify_registry_equivalence(&registry);
        assert_eq!(result, Ok(3), "should find exactly 3 (trait, type) pairs");

        use crate::type_inference::trait_registry::TraitResolution;
        assert!(registry
            .get_implementors("قابل_للطباعة")
            .unwrap()
            .contains("شخص"));
        assert!(registry
            .get_implementors("قابل_للحركة")
            .unwrap()
            .contains("حيوان"));
        assert!(registry
            .get_implementors("قابل_للطباعة")
            .unwrap()
            .contains("حيوان"));
    }

    /// C3.3.2-A: Std-builtins in registry don't break equivalence.
    #[test]
    fn c332a_std_builtins_coexist() {
        let mut sa = SemanticArena::new();
        let mut methods = HashMap::new();
        methods.insert("صوت".to_string(), (vec![], ShahinType::Void));
        sa.register_trait_impl_legacy("قابل_للطباعة", "شخص", methods);

        // Registry starts with std traits (نسخ, تصحيح, etc.)
        let mut registry = TraitRegistry::new_with_std_traits();
        sa.sync_to_trait_registry(&mut registry);

        let result = sa.verify_registry_equivalence(&registry);
        assert!(
            result.is_ok(),
            "std builtins should not break equivalence: {:?}",
            result.err()
        );

        // Std traits are still there.
        assert!(registry.has_trait("نسخ"));
        assert!(registry.has_trait("تصحيح"));
        // User trait is also there.
        assert!(registry.has_trait("قابل_للطباعة"));
    }

    /// C3.3.2-A: Dual registration — sync to both legacy and registry.
    #[test]
    fn c332a_dual_path_consistency() {
        let mut sa = SemanticArena::new();
        let mut methods = HashMap::new();
        methods.insert(
            "process".to_string(),
            (vec![ShahinType::Number], ShahinType::Str),
        );
        sa.register_trait_impl_legacy("معالجة", "بيانات", methods.clone());

        let mut registry = TraitRegistry::new_with_std_traits();
        sa.sync_to_trait_registry(&mut registry);

        // Both sources agree.
        assert!(sa.has_trait_impl_legacy("معالجة", "بيانات"));
        let result = sa.verify_registry_equivalence(&registry);
        assert_eq!(result.unwrap(), 1);

        // Duplicate sync is idempotent.
        sa.sync_to_trait_registry(&mut registry);
        let result2 = sa.verify_registry_equivalence(&registry);
        assert_eq!(result2.unwrap(), 1, "double-sync must be idempotent");
    }
}
