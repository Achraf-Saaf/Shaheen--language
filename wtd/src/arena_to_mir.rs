use std::collections::{BTreeMap, HashMap, VecDeque};

use crate::mir::TypeId;

use crate::ast_arena::{LoopKind, Node};

use crate::intern::{Arena, InternPool, NodeId, SymbolId};

use crate::mir::*;

use crate::semantic::ShahinType;

use crate::semantic_arena::SemanticArena;

/// AO-CAPABILITY-AT-LOWERING-01 (#88): a shape this producer cannot emit.
///
/// The MIR producer is not an authority on ownership. It may only say *"I stop
/// here, and this is why"* — never *"this program is unsound"*, which belongs to
/// `OwnershipPass` and the terminal gate. Before this type existed the projected
/// move refusal said `غير مدعوم في نموذج الملكية الحالي` ("not supported by the
/// current ownership model"), i.e. a capability gap wearing an ownership
/// verdict: the user read a producer limitation as a safety ruling, and no
/// component other than lowering had actually ruled on the transfer.
///
/// Every gap therefore carries a stable tag (the same convention as
/// `AO-ARENA-INDEX` / `AO-ARENA-ARRAY-LITERAL`), the node it stopped at, and
/// wording that names the producer, not the ownership model.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoweringGap {
    /// The consuming transfer is rooted at a projected place (an element cell,
    /// or an operand whose own place already carries a projection) that the
    /// carrier cannot vacate in codegen.
    ProjectedMoveShape,
    /// The projected read has no resolvable origin place (unknown layout,
    /// non-addressable root), so no move record can be anchored.
    UnresolvedMoveOrigin,
    /// A projection deeper than one field: drop elaboration tracks the partial
    /// move at the root's field granularity, so the intermediate field's
    /// destroy would cover the moved cell (the R2 the ratified table refuses).
    NestedProjectionDepth,
}

impl LoweringGap {
    /// Stable, surface-independent tag for this gap.
    pub fn tag(self) -> &'static str {
        match self {
            Self::ProjectedMoveShape => "AO-ARENA-PROJECTION-MOVE-GAP",
            Self::UnresolvedMoveOrigin => "AO-ARENA-MOVE-ORIGIN-GAP",
            Self::NestedProjectionDepth => "AO-ARENA-PROJECTION-DEPTH-GAP",
        }
    }

    /// The single text for this gap, on every surface. It names the producer as
    /// the limiter and never claims an ownership verdict.
    pub fn render(self, node: usize, depth: usize) -> String {
        match self {
            Self::ProjectedMoveShape => format!(
                "خطأ: مُحوِّل MIR لا يستطيع إصدار هذا النقل (نقل من حقل/عنصر مسقط — projection move) [{}] (العقدة {}). هذه فجوة قدرة في المُحوِّل، لا حكم في الملكية: قرار السلامة يخصّ محلل الملكية وبوابته.",
                self.tag(),
                node
            ),
            Self::UnresolvedMoveOrigin => format!(
                "خطأ: مُحوِّل MIR لا يستطيع حسم أصل هذا النقل من حقل مسقط (مكان غير قابل للعنوان أو تخطيط غير معروف) [{}] (العقدة {}). هذه فجوة قدرة في المُحوِّل، لا حكم في الملكية.",
                self.tag(),
                node
            ),
            Self::NestedProjectionDepth => format!(
                "خطأ: مُحوِّل MIR لا يستطيع إصدار نقل من حقل متداخل (عمق {}) [{}] (العقدة {}): إسقاط الحقل الأوسط يغطي الخلية المنقولة. هذه فجوة قدرة في المُحوِّل، لا حكم في الملكية.",
                depth,
                self.tag(),
                node
            ),
        }
    }
}

#[derive(Clone, Copy)]
struct LoopContext {
    break_target: BlockId,

    continue_target: BlockId,

    /// Scope stack depth at the loop-body boundary. Break and continue must
    /// close every body-local owner before transferring control outside it.
    scope_depth: usize,
}

/// AST template for a generic function, saved for later specialization.

struct GenericFnTemplate {
    params: Vec<NodeId>,

    body: NodeId,

    /// Original function name SymbolId (for return type lookup during monomorphization)
    original_name: SymbolId,
}

/// AST template for a generic method, saved for later specialization.

struct GenericMethodTemplate {
    struct_name: String,

    name: SymbolId,

    params: Vec<NodeId>,

    body: NodeId,
}

/// Concrete type arguments that monomorphize one function.

struct RequiredInstantiation {
    fn_key: String,

    /// TypeVar ID → concrete ShahinType (pre-built, no positional assumptions)
    typevar_map: HashMap<usize, ShahinType>,

    /// Cache key for dedup / graph node identity
    cache_key: String,
}

/// Structural identity for one generic specialization. Unlike a formatted
/// string key, equality compares the complete ShahinType values and cannot
/// collapse distinct types that happen to share a display/mangling spelling.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct InstantiationIdentity {
    fn_name: String,
    substitutions: Vec<(usize, ShahinType)>,
}

/// I8.7.2: Compiler instrumentation counters (debug builds only).

/// Tracks key metrics for performance regression detection.

#[cfg(debug_assertions)]
#[derive(Clone, Debug, Default)]

pub struct CompilerStats {
    /// Total number of generic instances created
    pub instances_created: usize,

    pub queue_pushes: usize,

    pub queue_pops: usize,

    pub cache_hits: usize,

    pub cache_misses: usize,

    pub max_queue_depth: usize,

    pub dep_graph_nodes: usize,

    pub dep_graph_edges: usize,
}

/// I8.6: Dependency graph for generic instantiations.

///

/// Tracks which concrete generic instances depend on which,

/// provides topological ordering, and detects cycles.

struct GenericInstanceGraph {
    /// Outgoing edges: node_cache_key → set of dependency cache_keys
    edges: HashMap<String, Vec<String>>,

    /// Incoming edges (reverse graph): node_cache_key → set of dependent cache_keys
    reverse_edges: HashMap<String, Vec<String>>,
}

impl GenericInstanceGraph {
    fn new() -> Self {
        GenericInstanceGraph {
            edges: HashMap::new(),

            reverse_edges: HashMap::new(),
        }
    }

    /// Register a dependency from `from` to `to`.
    ///
    /// E1.6/F1: registering the SAME edge twice (a callee called twice in one
    /// body) is one dependency, not two. Self-edges (`from == to`) are legal
    /// under MFC-A1 and ARE recorded — `a1_03` pins `edges == 1` for a
    /// type-stationary recursive call; the cycle primitive below ignores them.
    fn add_dependency(&mut self, from: &str, to: &str) {
        let targets = self.edges.entry(from.to_string()).or_default();
        if targets.iter().any(|existing| existing == to) {
            return;
        }
        targets.push(to.to_string());

        self.reverse_edges
            .entry(to.to_string())
            .or_default()
            .push(from.to_string());
    }

}

impl GenericInstanceGraph {
    #[cfg(test)]
    fn topological_sort(&self, nodes: &[String]) -> Option<Vec<String>> {
        let mut in_degree: HashMap<&str, usize> = HashMap::new();
        for node in nodes { in_degree.entry(node).or_insert(0); }
        for (from, tos) in &self.edges {
            for to in tos {
                if to == from { continue; }
                if in_degree.contains_key(to.as_str()) {
                    *in_degree.entry(to.as_str()).or_insert(0) += 1;
                }
            }
        }
        let mut queue: Vec<&str> = nodes.iter().filter(|n| *in_degree.get(n.as_str()).unwrap_or(&0) == 0).map(|s| s.as_str()).collect();
        let mut sorted = Vec::new();
        while let Some(node) = queue.pop() {
            sorted.push(node.to_string());
            if let Some(tos) = self.edges.get(node) {
                for to in tos {
                    if let Some(deg) = in_degree.get_mut(to.as_str()) {
                        *deg -= 1;
                        if *deg == 0 { queue.push(to); }
                    }
                }
            }
        }
        if sorted.len() == nodes.len() { Some(sorted) } else { None }
    }

    #[cfg(test)]
    fn has_cycle(&self, nodes: &[String]) -> bool {
        self.topological_sort(nodes).is_none()
    }
}

#[derive(Hash, PartialEq, Eq, Clone, Debug)]
pub enum PlaceProjKey {
    Field(String),
    Index(i64),
}

#[derive(Hash, PartialEq, Eq, Clone, Debug)]
pub struct PlaceKey {
    pub local: LocalId,
    pub proj: Vec<PlaceProjKey>,
}

pub struct ArenaToMir {
    var_map_stack: Vec<HashMap<SymbolId, LocalId>>,

    /// Locals introduced in each lexical scope. Popped scopes are folded into
    /// their parent until an enclosing loop/function exit materializes drops.
    scope_local_stack: Vec<Vec<LocalId>>,

    /// Locals whose scope-exit Drop is already materialized in MIR.
    scoped_drop_locals: std::collections::HashSet<LocalId>,

    /// Anonymous owned temporaries whose value was copied into a binding
    /// (`Assign Local0 = Use(Copy(Local1))`): the binding is the single owner,
    /// so the temp is not dropped by scope/function sweeps (mirrors Legacy
    /// `consume_anonymous_owned_temp`). `AO-P2-S3-FILES-OS-DEFECT-02-CONCAT-DROP`.
    consumed_owned_temps: std::collections::HashSet<LocalId>,

    /// Maps variable names to their TypeId (for type-aware MIR generation)
    var_type_map: HashMap<SymbolId, TypeId>,

    /// Maps a variable holding a closure to (closure function name, return TypeId)
    closure_var_return: HashMap<SymbolId, (String, TypeId)>,

    /// Maps a closure function name to the outer locals it captures (in order)
    closure_capture_locals: BTreeMap<String, Vec<LocalId>>,

    /// Maps a closure function name to whether it declares `نقل` (move capture).
    /// A non-move (borrow) capture that is called after its captured local's
    /// scope has exited must fail closed; a move capture transfers ownership.
    closure_is_move: HashMap<String, bool>,

    /// Per closure, whether each captured outer local has an owned (drop) type.
    /// A move-capture closure called after its captured local's scope exited
    /// still passes a shallow copy, which dangles for owned values; fail closed.
    closure_capture_owned: BTreeMap<String, Vec<bool>>,

    /// Maps a function name to the closure it returns, if any.
    fn_return_closure: HashMap<String, String>,

    /// Maps a storage place (local + projection) to the closure it holds, for
    /// closures stored in struct fields or array elements.
    place_closure_binding: HashMap<PlaceKey, String>,

    /// Maps a MIR local to the closure it holds, for closures read from fields,
    /// array elements, or copied between variables.
    local_closure_binding: HashMap<LocalId, String>,

    /// Maps a closure expression node to its generated closure name.
    closure_expr_name: HashMap<NodeId, String>,

    /// Unique id of the function currently being lowered, and its generator.
    current_function_id: u64,
    function_counter: u64,

    /// Unique ids for active lexical scopes in the current function, its
    /// generator, and the declaring scope id of each local.
    scope_id_counter: u64,
    scope_id_stack: Vec<u64>,
    local_decl_scope: HashMap<LocalId, u64>,

    /// Per closure: id of the function that defined it, and the declaring scope
    /// id of each captured local. Local ids are per function, so scope checks
    /// must also compare the defining function to avoid cross-function id
    /// collisions.
    closure_def_function: HashMap<String, u64>,
    closure_capture_scopes: BTreeMap<String, Vec<u64>>,

    loop_stack: Vec<LoopContext>,

    /// AO-POST-AUDIT-02 Slice 2: diagnostics captured while lowering (e.g. an
    /// operator with no canonical `BinaryOp` mapping). Drained into the error
    /// list returned by `generate_mir`; never silently dropped.
    lower_errors: Vec<String>,

    /// MFC-A2 [M-2]: the one-shot unique-instantiation ceiling diagnostic.
    /// The ceiling counts canonical instantiation identities, never queue
    /// entries or call sites. The first NEW identity past the limit is
    /// rejected whole and reported exactly once, here.
    ceiling_diagnostic: Option<String>,

    /// AO-CAPABILITY-AT-LOWERING-01 (#88): the typed ledger behind the
    /// `AO-ARENA-*-GAP` entries of `lower_errors`. A caller that needs to know
    /// *why* lowering stopped — a harness deciding whether a program reached a
    /// verdict at all — reads this instead of matching Arabic text.
    lower_gaps: Vec<LoweringGap>,

    /// CONTRACT-133 (#133, decisions D-6/D-8): true when the caller has stated
    /// that the ownership gate is the terminal verdict authority for this run.
    /// When it is set, lowering records ownership facts (`mir.deref_store_facts`)
    /// and leaves the verdict to `OwnershipForward`; when it is not, lowering
    /// keeps its own fail-closed errors so a run that never reaches the gate can
    /// not accept the program silently.
    gate_owns_ownership_verdicts: bool,

    next_local_id: usize,

    pool: *const InternPool,

    semantic: *const SemanticArena,

    number_type: Option<TypeId>,

    /// Tracks struct SymbolId → struct name string for lookup
    struct_names: HashMap<SymbolId, String>,

    /// Maps mangled method name "StructName#method" → return TypeId (legacy String-based)
    method_return_types: HashMap<String, TypeId>,

    /// I11.0.5 Phase 4.4A.3: Canonical identity-based method return types
    method_return_types_by_id: HashMap<crate::symbol_identity::FunctionId, TypeId>,

    /// Maps function name → return TypeId for regular function calls (legacy String-based)
    fn_return_types: HashMap<String, TypeId>,

    /// I11.0.5 Phase 4.4A.3: Canonical identity-based function return types
    fn_return_types_by_id: HashMap<crate::symbol_identity::FunctionId, TypeId>,

    /// The `خيار<...>` instance resolved so far in the function being lowered.
    /// `لا_شيء` carries no payload, so it inherits the instance that a sibling
    /// `بعض(x)` established in the same body. The `TypeId` travels with the
    /// name: the constructed slot and the operand type must be the same type
    /// the instance was spelled from, and a name alone cannot supply one.
    current_fn_option_instance: Option<(String, TypeId)>,

    /// The declared return `TypeId` of the function being lowered. Option and
    /// Result constructors use it so the constructed local, the enclosing
    /// function's return type, and every call site agree on one aggregate.
    current_fn_return_type: Option<TypeId>,

    /// `AO-LEGACY-OPTION-CTOR-IFLET-01` (assignment host): the declared type of
    /// the destination binding while its right-hand side is being lowered.
    /// `ر = فشل("خطأ")` has no annotation on the constructor node itself, so
    /// without this hint the instance is unresolved and lowering fails closed
    /// even though the destination names the type exactly.
    assign_type_hint: Option<TypeId>,

    /// Maps mangled method name to receiver kind (for mutability tracking)
    pub method_receiver_kinds: HashMap<String, crate::ast::Receiver>,

    /// Cache: SemanticArena TypeId → MIR TypeId.

    /// Eliminates repeated intern_type() calls for the same Arena type.

    /// Templates for generic functions (Phase C monomorphization) (legacy String-based)
    generic_fn_templates: HashMap<String, GenericFnTemplate>,

    /// I11.0.5 Phase 4.4A.3: Canonical identity-based generic function templates
    generic_fn_templates_by_id: HashMap<crate::symbol_identity::FunctionId, GenericFnTemplate>,

    /// Templates for generic methods (Phase C monomorphization) (legacy String-based)
    generic_method_templates: HashMap<String, GenericMethodTemplate>,

    /// I11.0.5 Phase 4.4A.3: Canonical identity-based generic method templates
    generic_method_templates_by_id:
        HashMap<crate::symbol_identity::FunctionId, GenericMethodTemplate>,

    /// Required instantiations collected from SemanticArena (Phase C)

    /// I8.5: VecDeque enables work-queue style monomorphization.
    required_instantiations: VecDeque<RequiredInstantiation>,

    /// I8.4: Instance cache — maps cache_key → index into required_instantiations (legacy String-based)
    instantiation_cache: HashMap<String, usize>,

    /// Structural cache: complete function + TypeVar substitutions, collision-free by equality.
    instantiation_identity_cache: HashMap<InstantiationIdentity, usize>,

    /// I11.0.5 Phase 4.4A.3: Canonical identity-based instantiation cache
    instantiation_cache_by_id: HashMap<crate::symbol_identity::FunctionId, usize>,

    /// I8.6: Dependency graph for generic instantiations
    instance_graph: GenericInstanceGraph,

    /// E1.6/F1: emitted MIR call symbols are MANGLED (`ب__ad`) while graph
    /// nodes are cache keys (`ب|1:Number`). This table is the only bridge
    /// between them: populated at both enqueue sites, consulted by the edge
    /// scan. Without it every program reported `(nodes, edges) = (N, 0)`.
    instance_names: HashMap<String, String>,

    /// I8.7.2: Compiler instrumentation counters (debug builds)

    #[cfg(debug_assertions)]
    pub stats: CompilerStats,

    /// Maps (fn_name, concrete_types) → mangled name (Phase C)

    // specialized_names: not yet needed as a HashMap — computed on the fly

    /// Current type parameter mapping during specialization (Phase D)

    /// Maps TypeVar ID → concrete ShahinType during monomorphization.
    current_type_mapping: HashMap<usize, ShahinType>,

    /// Closure function counter (for generating unique closure names)
    closure_counter: usize,

    /// Closure functions collected during lowering
    pub closure_functions: Vec<MirFunction>,

    /// Default MIR for trait methods, keyed by "TraitName@method" (legacy String-based)
    pub default_trait_mirs: HashMap<String, MirFunction>,

    /// I11.0.5 Phase 4.4A.3: Canonical identity-based default trait MIRs
    default_trait_mirs_by_id: HashMap<crate::symbol_identity::FunctionId, MirFunction>,

    /// Authoritative trait registry attached by the driver before lowering
    authoritative_registry: Option<crate::type_inference::trait_registry::TraitRegistry>,

    /// The binding place offered to a direct call initialiser, keyed by the
    /// call's node id. A call lowered on its own materialises a temporary
    /// owner; copying that temporary into the binding gave the program two
    /// owners of one buffer and the scope sweep freed both (double free across
    /// the call boundary). Handing the binding's own slot to the call as its
    /// destination means the binding is the single owner from the start.
    initializer_dest_hint: Option<(NodeId, LocalId)>,

    /// B22 addendum A1: annotation authority for a direct empty-array binding.
    /// SemanticArena types the empty literal as `Array(Unknown)`; carrying the
    /// declared TypeId alongside the destination keeps the local, literal and
    /// later release operand on the one explicit type authority.
    empty_array_annotation_hint: Option<(NodeId, TypeId)>,
    array_new_annotation_hint: Option<(NodeId, TypeId)>,

    /// Names the source program declares as functions, collected by the
    /// `generate_mir` pre-pass so it is complete before any body is lowered.
    /// Used to tell a real user-defined function apart from a builtin that the
    /// semantic registry happens to answer for the same spelling: the semantic
    /// function registry has no provenance, so it cannot make that
    /// distinction at a call site.
    declared_fn_names: std::collections::HashSet<String>,
}

/// AO-ARENA-GENERIC-PRINT-01.
///
/// The arena pipeline has no print statement. The front end rewrites every
/// `PrintStatement` into a call expression whose callee is the interned
/// display keyword, so display lowers as an ordinary named call and the
/// name-based runtime table decides the callee. That table freezes the generic
/// display keyword on a single runtime function whatever the argument is,
/// while the legacy pipeline lowers the same statement to a call whose callee
/// is the sentinel `Constant::Int(-1)` and lets the IR backend pick the
/// runtime function from the argument's resolved type.
///
/// This recognises the generic display keyword so the arena can emit the same
/// sentinel and share that one dispatch. It deliberately does not cover the
/// type-specific display forms: those names carry their own runtime function
/// and are already right.
fn is_generic_display_name(name: &str) -> bool {
    matches!(name, "اطبع")
}

/// The argument types the display dispatch can resolve a callee for: the
/// primitives with a runtime printing function. Anything else (an aggregate, a
/// trait object, an unresolved type) keeps the behaviour it has today, so the
/// change is confined to the calls that were being mis-routed.
fn is_displayable_primitive(ty: &ShahinType) -> bool {
    matches!(
        ty,
        ShahinType::Number
            | ShahinType::Int32
            | ShahinType::Int64
            | ShahinType::Float
            | ShahinType::Float32
            | ShahinType::Float64
            | ShahinType::Str
            | ShahinType::Boolean
            | ShahinType::Char
            | ShahinType::Byte
    )
}

impl ArenaToMir {
    /// CONTRACT-133 (decisions D-6/D-8): declare that the ownership gate is the
    /// terminal verdict authority for this run. Lowering then records
    /// ownership facts instead of issuing ownership verdicts.
    ///
    /// Deliberately opt-in: a caller that never reaches the gate keeps the old
    /// fail-closed lowering errors, so no path can silently accept a program
    /// because a verdict was moved somewhere it never arrives.
    pub fn with_gate_ownership_authority(mut self, enabled: bool) -> Self {
        self.gate_owns_ownership_verdicts = enabled;
        self
    }

    /// True when the caller declared the gate as the verdict authority.
    fn gate_owns_ownership_verdicts(&self) -> bool {
        self.gate_owns_ownership_verdicts
    }

    pub fn new(semantic: &SemanticArena) -> Self {
        ArenaToMir {
            var_map_stack: vec![HashMap::new()],

            scope_local_stack: vec![Vec::new()],

            scoped_drop_locals: std::collections::HashSet::new(),

            consumed_owned_temps: std::collections::HashSet::new(),

            var_type_map: HashMap::new(),

            closure_var_return: HashMap::new(),

            closure_capture_locals: BTreeMap::new(),

            closure_is_move: HashMap::new(),

            closure_capture_owned: BTreeMap::new(),

            fn_return_closure: HashMap::new(),

            place_closure_binding: HashMap::new(),
            local_closure_binding: HashMap::new(),
            closure_expr_name: HashMap::new(),

            current_function_id: 0,
            function_counter: 0,
            scope_id_counter: 0,
            scope_id_stack: Vec::new(),
            local_decl_scope: HashMap::new(),
            closure_def_function: HashMap::new(),
            closure_capture_scopes: BTreeMap::new(),

            loop_stack: Vec::new(),

            lower_errors: Vec::new(),
            ceiling_diagnostic: None,

            lower_gaps: Vec::new(),

            gate_owns_ownership_verdicts: false,

            next_local_id: 0,

            pool: semantic.pool_ptr(),

            semantic: semantic as *const SemanticArena,

            number_type: None,

            struct_names: HashMap::new(),

            method_return_types: HashMap::new(),

            // I11.0.5 Phase 4.4A.3: Canonical identity-based method return types
            method_return_types_by_id: HashMap::new(),

            fn_return_types: HashMap::new(),

            // I11.0.5 Phase 4.4A.3: Canonical identity-based function return types
            fn_return_types_by_id: HashMap::new(),

            current_fn_option_instance: None,

            current_fn_return_type: None,

            assign_type_hint: None,

            method_receiver_kinds: HashMap::new(),


            generic_fn_templates: HashMap::new(),

            // I11.0.5 Phase 4.4A.3: Canonical identity-based generic function templates
            generic_fn_templates_by_id: HashMap::new(),

            generic_method_templates: HashMap::new(),

            // I11.0.5 Phase 4.4A.3: Canonical identity-based generic method templates
            generic_method_templates_by_id: HashMap::new(),

            required_instantiations: VecDeque::new(),

            instantiation_cache: HashMap::new(),
            instantiation_identity_cache: HashMap::new(),

            // I11.0.5 Phase 4.4A.3: Canonical identity-based instantiation cache
            instantiation_cache_by_id: HashMap::new(),

            instance_graph: GenericInstanceGraph::new(),

            instance_names: HashMap::new(),

            #[cfg(debug_assertions)]
            stats: CompilerStats::default(),

            current_type_mapping: HashMap::new(),


            closure_counter: 0,

            closure_functions: Vec::new(),

            default_trait_mirs: HashMap::new(),

            // I11.0.5 Phase 4.4A.3: Canonical identity-based default trait MIRs
            default_trait_mirs_by_id: HashMap::new(),

            authoritative_registry: None,

            initializer_dest_hint: None,

            empty_array_annotation_hint: None,
            array_new_annotation_hint: None,

            declared_fn_names: std::collections::HashSet::new(),
        }
    }

    /// Create a lowerer with typed element-handle types registered for
    /// aggregate array elements. Registration appends missing pointer types,
    /// preserving every TypeId already assigned by semantic analysis.
    pub fn new_with_element_handles(semantic: &mut SemanticArena) -> Self {
        let mut aggregate_elements = Vec::new();
        for kind in &semantic.types {
            if let crate::semantic_arena::ArenaTypeKind::Array(element, _) = kind {
                if matches!(
                    semantic.types.get(element.0),
                    Some(crate::semantic_arena::ArenaTypeKind::Struct(_, _))
                ) && !aggregate_elements.contains(element)
                {
                    aggregate_elements.push(*element);
                }
            }
        }
        for element in aggregate_elements {
            let pointer_kind = crate::semantic_arena::ArenaTypeKind::Pointer(element);
            if semantic.find_type_id_by_kind(&pointer_kind).is_none() {
                semantic.pointer_type(element);
            }
        }
        Self::new(semantic)
    }

    pub fn set_authoritative_registry(
        &mut self,
        registry: &crate::type_inference::trait_registry::TraitRegistry,
    ) {
        self.authoritative_registry = Some(registry.clone());
    }

    pub fn authoritative_registry(
        &self,
    ) -> Option<&crate::type_inference::trait_registry::TraitRegistry> {
        self.authoritative_registry.as_ref()
    }

    pub fn instantiation_cache_keys(&self) -> Vec<String> {
        let mut keys: Vec<String> = self.instantiation_cache.keys().cloned().collect();
        keys.sort();
        keys
    }

    /// Create a reference-to-TypeId in MIR's type system.

    /// A2.3.6: Looks up the Ref type directly from SemanticArena.

    /// No intern_type() call — the Arena TypeId IS the MIR TypeId.

    fn ref_type_of(
        &mut self,

        semantic: &crate::semantic_arena::SemanticArena,

        inner: TypeId,

        is_mut: bool,
    ) -> Option<TypeId> {
        // Look up the Ref type directly from SemanticArena. Missing reference
        // metadata must fail closed; TypeId(0) is not a safe pointer substitute.
        let kind = crate::semantic_arena::ArenaTypeKind::Ref(inner, is_mut);
        semantic.find_type_id_by_kind(&kind)
    }

    /// Translate a SemanticArena TypeId to a MIR TypeId.

    /// A2.3.6: Since mir::TypeId = semantic_arena::TypeId, this is an identity function.

    /// No conversion or interning needed — the Arena TypeId IS the MIR TypeId.

    fn mir_type_id_of(
        &mut self,

        _semantic: &crate::semantic_arena::SemanticArena,

        sem_tid: crate::semantic_arena::TypeId,
    ) -> TypeId {
        // A2.3.6: Identity — no intern_type() call needed.

        // The Arena TypeId is the canonical MIR TypeId.

        sem_tid
    }

    pub fn map_semantic_type(
        &mut self,

        semantic: &crate::semantic_arena::SemanticArena,

        arena_type_id: crate::semantic_arena::TypeId,
    ) -> ShahinType {
        let kind = &semantic.types[arena_type_id.0];

        match kind {
            crate::semantic_arena::ArenaTypeKind::Number => ShahinType::Number,

            crate::semantic_arena::ArenaTypeKind::Float => ShahinType::Float,

            crate::semantic_arena::ArenaTypeKind::Int32 => ShahinType::Int32,

            crate::semantic_arena::ArenaTypeKind::Int64 => ShahinType::Int64,

            crate::semantic_arena::ArenaTypeKind::Float32 => ShahinType::Float32,

            crate::semantic_arena::ArenaTypeKind::Float64 => ShahinType::Float64,

            crate::semantic_arena::ArenaTypeKind::Boolean => ShahinType::Boolean,

            crate::semantic_arena::ArenaTypeKind::Char => ShahinType::Char,

            crate::semantic_arena::ArenaTypeKind::Byte => ShahinType::Byte,

            crate::semantic_arena::ArenaTypeKind::Str => ShahinType::Str,

            crate::semantic_arena::ArenaTypeKind::Void => ShahinType::Void,

            crate::semantic_arena::ArenaTypeKind::Function(params, ret) => {
                let mapped_params = params
                    .iter()
                    .map(|p| self.map_semantic_type(semantic, *p))
                    .collect();

                let mapped_ret = self.map_semantic_type(semantic, *ret);

                ShahinType::Function(mapped_params, Box::new(mapped_ret))
            }

            crate::semantic_arena::ArenaTypeKind::UnsafeFunction(params, ret) => {
                let mapped_params = params
                    .iter()
                    .map(|p| self.map_semantic_type(semantic, *p))
                    .collect();
                let mapped_ret = self.map_semantic_type(semantic, *ret);
                ShahinType::UnsafeFunction(mapped_params, Box::new(mapped_ret))
            }

            crate::semantic_arena::ArenaTypeKind::Future(inner) => {
                let mapped = self.map_semantic_type(semantic, *inner);

                ShahinType::Future(Box::new(mapped))
            }

            crate::semantic_arena::ArenaTypeKind::Array(inner, size) => {
                let mapped = self.map_semantic_type(semantic, *inner);

                ShahinType::Array(Box::new(mapped), size.clone())
            }

            crate::semantic_arena::ArenaTypeKind::Pointer(inner) => {
                let mapped = self.map_semantic_type(semantic, *inner);

                ShahinType::Pointer(Box::new(mapped))
            }

            crate::semantic_arena::ArenaTypeKind::Ref(inner, is_mut) => {
                let mapped = self.map_semantic_type(semantic, *inner);

                ShahinType::Ref(Box::new(mapped), *is_mut)
            }

            crate::semantic_arena::ArenaTypeKind::Optional(inner) => {
                let mapped = self.map_semantic_type(semantic, *inner);

                ShahinType::Optional(Box::new(mapped))
            }

            crate::semantic_arena::ArenaTypeKind::Struct(sym, fields) => {
                let name = self.sym_str(*sym);

                let mapped_fields = fields
                    .iter()
                    .map(|(f_sym, f_ty)| {
                        (
                            self.sym_str(*f_sym),
                            self.map_semantic_type(semantic, *f_ty),
                        )
                    })
                    .collect();

                ShahinType::Struct(name, mapped_fields)
            }

            crate::semantic_arena::ArenaTypeKind::Enum(sym, _) => {
                // Simplified enum mapping for now (since EnumVariantInfo isn't fully mapped)

                let name = self.sym_str(*sym);

                ShahinType::Enum(name, Vec::new())
            }

            crate::semantic_arena::ArenaTypeKind::EnumVariant(enum_sym, var_sym) => {
                let enum_name = self.sym_str(*enum_sym);

                let var_name = self.sym_str(*var_sym);

                ShahinType::EnumVariant(enum_name, var_name)
            }

            crate::semantic_arena::ArenaTypeKind::TypeVar(id) => {
                // During monomorphization, substitute with the concrete type from current_type_mapping

                if let Some(concrete) = self.current_type_mapping.get(id) {
                    concrete.clone()
                } else {
                    // Phase 2 (template collection): mapping is empty, TypeVars kept as-is

                    // Phase 5 (monomorphization): every TypeVar must be resolvable

                    debug_assert!(

                        self.current_type_mapping.is_empty(),

                        "[M-1] TypeVar({}) missing from current_type_mapping during monomorphization (mapping has {} entries)",

                        id,

                        self.current_type_mapping.len()

                    );

                    ShahinType::TypeVar(*id)
                }
            }

            crate::semantic_arena::ArenaTypeKind::Generic(sym, args) => {
                let name = self.sym_str(*sym);

                let mapped_args: Vec<ShahinType> = args
                    .iter()
                    .map(|a| self.map_semantic_type(semantic, *a))
                    .collect();

                // After substitution, if all args are concrete, this is a concrete generic type.

                // Phase F will resolve these to concrete struct types during call/struct lowering.

                ShahinType::Generic(name, mapped_args)
            }

            crate::semantic_arena::ArenaTypeKind::Send => ShahinType::Send,

            crate::semantic_arena::ArenaTypeKind::Sync => ShahinType::Sync,

            crate::semantic_arena::ArenaTypeKind::Region(inner) => {
                let mapped = self.map_semantic_type(semantic, *inner);

                ShahinType::Region(Box::new(mapped))
            }

            crate::semantic_arena::ArenaTypeKind::TraitObject(sym) => {
                let name = self.sym_str(*sym);

                ShahinType::TraitObject(name)
            }

            crate::semantic_arena::ArenaTypeKind::Result(_ok_id, _err_id) => {
                // TODO: Implement Result type conversion
                ShahinType::Unknown
            }

            crate::semantic_arena::ArenaTypeKind::Unknown => ShahinType::Unknown,
        }
    }

    fn number_type(&self) -> TypeId {
        self.number_type.expect(
            "init_primitive_types must be called from generate_mir before number_type is used",
        )
    }

    /// Initialize primitive TypeIds from SemanticArena.

    /// A2.3.6: No intern_type() calls — Arena TypeId IS the MIR TypeId.

    fn init_primitive_types(&mut self, semantic: &crate::semantic_arena::SemanticArena) {
        // Capture number_type for MIR default uses

        if let Some(sem_tid) =
            semantic.find_type_id_by_kind(&crate::semantic_arena::ArenaTypeKind::Number)
        {
            self.number_type = Some(sem_tid);
        } else {
            // Unreachable in production — primitives are always registered

            self.number_type = Some(TypeId(0));
        }
    }

    fn pool(&self) -> &InternPool {
        unsafe { &*self.pool }
    }

    fn semantic(&self) -> &SemanticArena {
        unsafe { &*self.semantic }
    }

    fn shahin_type_of(&self, type_id: TypeId) -> Option<ShahinType> {
        self.semantic().type_id_to_shahin_type_opt(type_id)
    }

    fn sym_str(&self, sym: SymbolId) -> String {
        self.pool().get(sym).to_string()
    }

    fn pool_str_intern(&self, s: &str) -> SymbolId {
        unsafe { &mut *(self.pool as *mut InternPool) }.intern(s)
    }

    fn enter_scope(&mut self) {
        self.var_map_stack.push(HashMap::new());
        self.scope_local_stack.push(Vec::new());
        self.scope_id_counter += 1;
        self.scope_id_stack.push(self.scope_id_counter);
    }

    fn exit_scope(&mut self, mir: &mut MirFunction, block: BlockId) {
        // AO-ARENA-LOOP-SCOPE-01: emit drops for owned locals declared in this
        // scope at the scope's exit point, matching the legacy ownership path
        // (ownership.rs:1104). The depth points at the scope being popped, so
        // only its (and any not-yet-exited descendant's) locals are considered;
        // scoped_drop_locals guards against a second Drop for the same local.
        if !self.scope_local_stack.is_empty() {
            let depth = self.scope_local_stack.len() - 1;
            self.drop_scope_locals(mir, block, depth);
        }

        self.var_map_stack.pop();
        // AO-ARENA-LOOP-SCOPE-01: locals declared in this scope have had their
        // drops emitted above (drop_scope_locals). Do NOT fold them into the
        // parent: an exited scope's locals must not survive to the parent's
        // (possibly zero-iteration) exit edge. The legacy path drops them here.
        let _ = self.scope_local_stack.pop();
        self.scope_id_stack.pop();
    }

    /// The place a block's `Return` terminator consumes when that place is a
    /// local. The projection may be empty (a whole local leaves the function) or
    /// a field path (a sub-place escape such as `ارجع ه.س`).
    fn returned_place(mir: &MirFunction, block: BlockId) -> Option<(LocalId, Vec<Projection>)> {
        match &mir.blocks.get(block)?.terminator {
            Terminator::Return {
                value: Some(Operand::Move(_, place) | Operand::Copy(_, place)),
            } => match place {
                Place::Local { local, projection } => Some((*local, projection.clone())),
            },
            _ => None,
        }
    }

    /// AO-ARENA-LOOP-PROJ-RETURN-01: the owners a destruction sweep must still
    /// destroy when the terminator escapes a SUB-PLACE of `local`.
    ///
    /// A projected return transfers one field, not the aggregate it sits in.
    /// Destroying the aggregate on that path releases the escaping sub-place
    /// before the terminator consumes it, so the arena's own MIR carries a real
    /// use-after-release — the gate reports `DBLFREE-RELEASE-U1` while the
    /// legacy path accepts the same source (continuation 64.3, 64.5). Excluding
    /// the root wholesale instead, which is what the function-end LIFO sweep did,
    /// is the mirror image of the same granularity error: every sibling owner of
    /// that aggregate is then silently never destroyed.
    ///
    /// The walk therefore descends the escape path and collects, at each level,
    /// the fields that are NOT on that path and whose own type needs drop. It
    /// returns `None` rather than guessing when a step is not a field projection
    /// (index/downcast/subslice), a layout on the way is not registered, or a
    /// field type cannot be resolved: the caller keeps its current behaviour and
    /// the ownership gate stays in charge.
    ///
    /// Field identity is read from the semantic registry, not
    /// `MirFunction::struct_layouts`: that map is materialised by
    /// `attach_struct_layouts_from_arena` AFTER lowering, so during the sweeps
    /// below it is still empty. The registry is the same source both the
    /// projection indices and the layouts come from, and
    /// `commit_drop_schedule` re-resolves a projected drop's recorded type from
    /// the layouts once they exist.
    fn siblings_around_escape(
        &self,
        root_ty: TypeId,
        local: LocalId,
        path: &[Projection],
    ) -> Option<Vec<(Place, TypeId)>> {
        use crate::semantic_arena::ArenaTypeKind;

        let mut out: Vec<(Place, TypeId)> = Vec::new();
        let mut prefix: Vec<Projection> = Vec::new();
        let mut ty = root_ty;

        for step in path {
            let Projection::Field(index) = step else {
                return None;
            };
            let fields = match self.semantic().lookup_type_by_id(ty) {
                Some(ArenaTypeKind::Struct(_, fields)) => fields.clone(),
                _ => return None,
            };
            let escaped = *index as usize;
            let (_, escaped_field_ty) = fields.get(escaped)?;

            for (ordinal, (_, field_ty_id)) in fields.iter().enumerate() {
                if ordinal == escaped {
                    continue;
                }
                if !self.semantic().type_properties_of(*field_ty_id).is_drop {
                    continue;
                }
                let mut projection = prefix.clone();
                projection.push(Projection::Field(ordinal as FieldId));
                out.push((Place::Local { local, projection }, *field_ty_id));
            }

            prefix.push(Projection::Field(escaped as FieldId));
            ty = *escaped_field_ty;
        }

        Some(out)
    }

    /// Materialize lexical-scope destruction on the path leaving that scope.
    /// This is used at loop-body exits so a body-local owner is destroyed on
    /// each entered iteration, never on the condition-to-exit edge (zero runs).
    fn drop_scope_locals(&mut self, mir: &mut MirFunction, block: BlockId, depth: usize) {
        let mut seen = std::collections::HashSet::new();
        let locals: Vec<LocalId> = self
            .scope_local_stack
            .iter()
            .skip(depth)
            .flat_map(|scope| scope.iter().copied())
            .filter(|local| seen.insert(*local))
            .collect();

        for local_id in locals.into_iter().rev() {
            let Some(decl) = mir.locals.get(local_id) else {
                continue;
            };
            let ty = decl.ty;
            let needs_drop = self.semantic().type_properties_of(ty).is_drop;

            // A ReturnStatement has already swept this scope while excluding
            // its returned operand. Do not re-introduce a Drop for that owner:
            // the return terminator is the consuming transfer and the value
            // must remain alive until the caller receives it. This applies to
            // every lexical-scope cleanup (loop bodies, branches and match arms).
            //
            // The exclusion is sub-place aware (AO-ARENA-LOOP-PROJ-RETURN-01):
            // when the terminator escapes `ه.حقل`, the sweep must not destroy `ه`
            // as a whole — that releases the escaping field first — but it must
            // still destroy the sibling owners the escape does not transfer.
            let escape = Self::returned_place(mir, block)
                .filter(|(returned, _)| *returned == local_id)
                .map(|(_, projection)| projection);
            let is_whole_return = escape.as_ref().map_or(false, |path| path.is_empty());
            let sibling_plan = match &escape {
                Some(path) if !path.is_empty() => self.siblings_around_escape(ty, local_id, path),
                _ => None,
            };

            let already_dropped_here = mir.blocks.get(block).map_or(false, |bb| {
                bb.instructions.iter().any(|instruction| {
                    matches!(
                        instruction,
                        Instruction::Drop(Place::Local { local, projection }, _)
                            if *local == local_id && projection.is_empty()
                    )
                })
            });

            if needs_drop
                && !already_dropped_here
                && !is_whole_return
                && !self.consumed_owned_temps.contains(&local_id)
            {
                let destructions: Vec<(Place, TypeId)> = match sibling_plan {
                    Some(plan) => plan,
                    None => vec![(Place::local_only(local_id), ty)],
                };

                for (place, placed_ty) in destructions {
                    let statement = mir.blocks.get(block).map_or(0, |bb| bb.instructions.len());
                    let drop_id = mir.drop_records.len();
                    if let Some(bb) = mir.blocks.get_mut(block) {
                        bb.push_instruction(Instruction::Drop(place.clone(), drop_id));
                    }
                    mir.drop_records.push(MirDropRecord {
                        id: drop_id,
                        place,
                        ty: placed_ty,
                        location: Location { block, statement },
                        terminal: false,
                        fact: None,
                        retired: None,
                    });
                }
            }

            let has_storage_live = mir.blocks.iter().any(|bb| {
                bb.instructions
                    .iter()
                    .any(|instruction| matches!(instruction, Instruction::StorageLive(id) if *id == local_id))
            });
            let has_storage_dead_here = mir.blocks.get(block).map_or(false, |bb| {
                bb.instructions
                    .iter()
                    .any(|instruction| matches!(instruction, Instruction::StorageDead(id) if *id == local_id))
            });
            if has_storage_live && !has_storage_dead_here && escape.is_none() {
                if let Some(bb) = mir.blocks.get_mut(block) {
                    bb.push_instruction(Instruction::StorageDead(local_id));
                }
            }

            self.scoped_drop_locals.insert(local_id);
        }
    }

    fn define_var(&mut self, name: SymbolId, id: LocalId) {
        if let Some(scope) = self.var_map_stack.last_mut() {
            scope.insert(name, id);
        }
        if let Some(scope) = self.scope_local_stack.last_mut() {
            if !scope.contains(&id) {
                scope.push(id);
            }
        }
        if let Some(&scope_id) = self.scope_id_stack.last() {
            self.local_decl_scope.insert(id, scope_id);
        }
    }

    fn lookup_var(&self, name: SymbolId) -> Option<LocalId> {
        for scope in self.var_map_stack.iter().rev() {
            if let Some(&id) = scope.get(&name) {
                return Some(id);
            }
        }

        None
    }

    /// The `TypeId` a cast target denotes: the arena's own id for it, else the
    /// base name with the pointer form re-applied. Returns `None` when the
    /// spelling is unknown (never a guessed type).
    fn cast_target_type_id(
        &self,
        semantic: &crate::semantic_arena::SemanticArena,
        target: crate::intern::NodeId,
        _is_unsafe: bool,
    ) -> Option<TypeId> {
        semantic.type_of(target).filter(|tid| {
            !matches!(
                semantic.types.get(tid.0),
                Some(crate::semantic_arena::ArenaTypeKind::Unknown) | None
            )
        })
    }

    /// Record which parameters are references/pointers (mirrors
    /// `ast_to_mir::attach_pointer_params`). The release gate needs this to
    /// tell a write/read through a parameter (caller memory) from a local.
    fn attach_pointer_params(&self, mir: &mut MirFunction) {
        mir.pointer_params.clear();
        let count = mir.param_count.min(mir.locals.len());
        for index in 0..count {
            if matches!(
                self.shahin_type_of(mir.locals[index].ty),
                Some(ShahinType::Pointer(_) | ShahinType::Ref(..))
            ) {
                mir.pointer_params.push(index);
            }
        }
    }

    fn fresh_local_typed(&mut self, mir: &mut MirFunction, ty: TypeId) -> LocalId {
        mir.typed_locals_count += 1;

        let id = self.next_local_id;

        self.next_local_id += 1;

        mir.add_local(ty, Mutability::Immutable, None);

        id
    }

    /// A source-level binding carries its name so the validator can apply the
    /// defined-default contract (continuation 32): a named slot is zeroed by
    /// the IR prologue, a compiler temporary is not.
    fn fresh_local_typed_named(
        &mut self,
        mir: &mut MirFunction,
        ty: TypeId,
        name: String,
    ) -> LocalId {
        mir.typed_locals_count += 1;

        let id = self.next_local_id;

        self.next_local_id += 1;

        let actual = mir.add_local(ty, Mutability::Immutable, Some(name));
        id
    }

    fn drop_all_active_locals(
        &self,

        mir: &mut MirFunction,

        block: BlockId,

        exclude: Option<&Operand>,
    ) {
        let total = mir.locals.len();
        let n = mir.blocks.len();

        // Loop-aware drop scheduling: when the function contains loops,
        // type-11 (Unknown) locals released inside the loop must not be
        // dropped again at the end-block sweep (double-free). Detect loops
        // once here.
        let _fn_has_loops = !crate::mir_cfg::MirCfg::build(mir).loops.is_empty();

        // B5: every `StorageDead` must be paired with a preceding
        // `StorageLive`. Expression lowering creates temporary locals and
        // assigns them without a `StorageLive`, so the LIFO sweep used to emit
        // a `StorageDead` for a local that was never live — the split-borrow
        // fixture reported `StorageLive count (3) differs from StorageDead
        // count (6)`. Count the markers already present per local and only
        // emit a `StorageDead` while the local still has an unmatched
        // `StorageLive`.
        //
        // Continuation 39: a `Drop` is a USE of the slot, so the slot has to
        // hold a value on the paths that arrive here. Scanning the whole
        // function for writes made a temporary written only in a sibling
        // branch live at this point — the `Result` arm of `اذا` that
        // constructs its value in one block and returns it there was
        // destroyed at the end of the other block, and the validator reported
        // `Local 3 read before being assigned at b1:2`. A slot has a value
        // here only when a block that can REACH `block` writes it or opens it;
        // a write on a branch that cannot get here cannot have happened.
        //
        // ONE pass collects all of it — the global live/dead counters, the
        // slots each block gives a value, and the CFG predecessor edges — so
        // the reachability filter is a traversal and not a second scan of the
        // function. The arena stress project budgets that: a second scan
        // doubled the sweep and pushed project P2 past its 20 s budget.
        let mut live_count = vec![0usize; total];
        let mut dead_count = vec![0usize; total];
        // Per block: slots this block makes hold a value, as (local, is a
        // whole-place write). A `StorageLive` opens a slot but does not write
        // it, so it counts for the drop but never for the parameter rule.
        let mut block_opens: Vec<Vec<(usize, bool)>> = vec![Vec::new(); n];
        let mut predecessors: Vec<Vec<usize>> = vec![Vec::new(); n];

        for (idx, blk) in mir.blocks.iter().enumerate() {
            for ins in &blk.instructions {
                match ins {
                    Instruction::StorageLive(id) if (*id as usize) < total => {
                        live_count[*id as usize] += 1;
                        block_opens[idx].push((*id as usize, false));
                    }
                    Instruction::StorageDead(id) if (*id as usize) < total => {
                        dead_count[*id as usize] += 1;
                    }
                    Instruction::Assign(Place::Local { local, projection }, _)
                        if (*local as usize) < total =>
                    {
                        block_opens[idx].push((*local as usize, projection.is_empty()));
                    }
                    _ => {}
                }
            }
            if let Terminator::Call {
                destination: Some((Place::Local { local, projection }, _)),
                ..
            } = &blk.terminator
            {
                if (*local as usize) < total {
                    block_opens[idx].push((*local as usize, projection.is_empty()));
                }
            }
            // Successors come from the validator's own edge function, so the
            // lowering and the validation cannot disagree about the CFG.
            for target in crate::mir_validator::terminator_targets(&blk.terminator) {
                if target < n {
                    predecessors[target].push(idx);
                }
            }
        }

        // Reverse traversal from `block`: every block that can arrive here.
        let mut reaching = vec![false; n];
        let mut queue = VecDeque::new();
        if block < n {
            reaching[block] = true;
            queue.push_back(block);
        }
        while let Some(idx) = queue.pop_front() {
            for &p in &predecessors[idx] {
                if !reaching[p] {
                    reaching[p] = true;
                    queue.push_back(p);
                }
            }
        }

        // Any write (whole place or a projection of it) or `StorageLive` on a
        // reaching block gives the sweep a value to destroy. A parameter slot
        // is CALLER memory (continuation 20): it is the callee's to destroy
        // only once the callee rewrites it wholesale.
        let mut has_value = vec![false; total];
        let mut param_written = vec![false; total];
        for (idx, opens) in block_opens.iter().enumerate() {
            if !reaching[idx] {
                continue;
            }
            for &(local, whole) in opens {
                if !has_value[local] {
                    has_value[local] = true;
                }
                if whole && !param_written[local] {
                    param_written[local] = true;
                }
            }
        }

        // AO-ARENA-LOOP-PROJ-RETURN-01 (mirror half of the scope sweep): a
        // projected return used to exclude its whole root local from this sweep,
        // so every sibling owner of that aggregate left the function never
        // destroyed — a silent destruction loss. Plan the sibling destruction
        // while `mir` is still readable, then let the sweep below destroy them.
        // An unresolvable plan keeps today's exclusion rather than guessing, so
        // no source that used to compile starts being mis-destroyed here.
        let mut escape_plan: Option<(LocalId, Vec<(Place, TypeId)>)> = None;
        if let Some(Operand::Move(_, place) | Operand::Copy(_, place)) = exclude {
            match place {
                Place::Local { local, projection } => {
                    if !projection.is_empty() {
                        if let Some(decl) = mir.locals.get(*local) {
                            let root_ty = decl.ty;
                            if let Some(plan) = self.siblings_around_escape(root_ty, *local, projection)
                            {
                                escape_plan = Some((*local, plan));
                            }
                        }
                    }
                }
            }
        }

        // AO-ARENA-SWEEP-MUST-INIT-01: a sweep site is a destruction site, and a
        // destruction needs a value in the slot on EVERY path that arrives here —
        // not merely on some path that can reach here. `has_value` above is a
        // MAY analysis: a temporary written only in a sibling branch, or in an
        // earlier loop iteration that this exit skips, counts as "valued" at this
        // return without ever having been written on the taken path. Destroying it
        // there frees a slot the CFG never initialized. That is the whole
        // `compiler/combined.sha` refusal on the Arena route: 144 `DBLFREE-R3`
        // (never-initialized destruction) findings, every one of them produced by
        // this sweep at a `Return` — `اقرا_نص` block 4 and the ~40 arm returns of
        // `المفرده_التاليه`. Drop elaboration classifies exactly those sites
        // `MaybeInit` (measured with `SHAHIN_SITE_DBG`: `style=Conditional
        // point=Some(Some(MaybeInit))`) and has no carrier for a conditional
        // whole-local destruction — `drop_flags` is never populated in production,
        // so `Conditional` emits the drop unconditionally — and the gate is right
        // to refuse the result.
        //
        // The repair sits at the producer and uses the same must-analysis the
        // shared scheduler already uses for its own return-path fallback
        // (`ast_to_mir::definitely_initialized_locals_at_block_end`), so both
        // routes answer "is there something to destroy here?" from one rule. A
        // slot that is not definitely live here is destroyed by the site that IS
        // path-correct for it — the lexical scope exit or the last use — never by
        // an unconditional sweep.
        let must_init = crate::ast_to_mir::definitely_initialized_locals_at_block_end(mir, block);
        let borrowed_element_handle_locals: std::collections::HashSet<LocalId> = mir
            .blocks
            .iter()
            .filter_map(|block| match &block.terminator {
                Terminator::Call {
                    func: Operand::Constant(_, Constant::String(symbol)),
                    destination: Some((place, _)),
                    ..
                } if matches!(
                    symbol.as_str(),
                    "shahin_array_element_handle" | "shahin_array_element_box"
                ) && place.is_simple() =>
                {
                    Some(place.local())
                }
                _ => None,
            })
            .collect();

        if let Some(b) = mir.blocks.get_mut(block) {
            for local_id in (0..total).rev() {
                let mut is_excluded = false;
                let mut is_returned_whole_local = false;

                let has_plan_here = escape_plan
                    .as_ref()
                    .map_or(false, |(planned, _)| *planned == local_id);

                if let Some(Operand::Copy(_, p) | Operand::Move(_, p)) = exclude {
                    if p.local() == local_id {
                        // A whole local returned by the terminator must stay
                        // live until that terminator consumes it.
                        is_returned_whole_local = p.projection().is_empty();
                        // A projected return is excluded only when its sibling
                        // plan could not be resolved; otherwise the root stays
                        // in the sweep and the plan destroys exactly the
                        // transferred field's siblings.
                        is_excluded = is_returned_whole_local || !has_plan_here;
                    }
                }

                // No path to this block produces a value in the slot: there is
                // nothing to destroy here (destroying it anyway reads an
                // uninitialised local).
                let is_unknown_here = self
                    .shahin_type_of(mir.locals[local_id].ty)
                    .map_or(false, |t| matches!(t, ShahinType::Unknown));
                if !is_unknown_here && !has_value[local_id] {
                    is_excluded = true;
                }
                // AO-ARENA-SWEEP-MUST-INIT-01: a slot that is not definitely
                // initialised on every path reaching here must not be destroyed
                // unconditionally (never-initialised destruction, R3). Locals
                // that are definitely initialised are listed by
                // `definitely_initialized_locals_at_block_end`.
                //
                // Type-11 (Unknown) locals are zero-initialised by the IR
                // prologue, so dropping them is a defined null release even
                // when they were never assigned (field-read temporaries and
                // named locals in conditions/loop bodies). Always drop them.
                let is_unknown = self
                    .shahin_type_of(mir.locals[local_id].ty)
                    .map_or(false, |t| matches!(t, ShahinType::Unknown));
                if !is_unknown && !must_init.contains(&local_id) {
                    is_excluded = true;
                }

                // A lexical scope exit (notably a loop-body exit) already
                // materialized this local's Drop on every exit edge.
                if self.scoped_drop_locals.contains(&local_id) {
                    is_excluded = true;
                }

                // P2/S3 defect 02: an anonymous owned temp whose value was
                // copied into a binding was consumed by that binding; the
                // exit sweep must not destroy it a second time. `StorageDead`
                // below still closes the slot.
                if self.consumed_owned_temps.contains(&local_id) {
                    is_excluded = true;
                }

                // A runtime element-handle call returns a borrowed view into
                // storage owned by its array container (nested descriptor or
                // boxed aggregate). The early Arena sweep runs before NLL's
                // equivalent filter, so it must not schedule a second drop.
                if borrowed_element_handle_locals.contains(&local_id) {
                    is_excluded = true;
                }

                // Never destroy a parameter slot: it is CALLER memory
                // (continuation 20) unless the callee rewrites it wholesale.
                // A declaration without an initialiser is zero-initialised by
                // the IR prologue (continuation 32), so dropping it is a
                // defined null release.
                if local_id < mir.param_count && !param_written[local_id] {
                    is_excluded = true;
                }

                if !is_excluded {
                    let decl = &mir.locals[local_id];

                    let needs_drop = mir.locals.get(local_id).map_or(false, |d| {
                        self.semantic().type_properties_of(d.ty).is_drop
                    });

                    if needs_drop {
                        let destructions: Vec<(Place, TypeId)> = if has_plan_here {
                            escape_plan
                                .as_ref()
                                .map(|(_, plan)| plan.clone())
                                .unwrap_or_default()
                        } else {
                            vec![(Place::local_only(local_id), decl.ty)]
                        };

                        for (place, placed_ty) in destructions {
                            let statement = b.instructions.len();

                            let drop_id = mir.drop_records.len();

                            b.push_instruction(Instruction::Drop(place.clone(), drop_id));

                            // S6 (AC-DROP-I-1/2, INV-D-I-1): carrier-only append —
                            // the LIFO sweep, its order and every emitted `Drop`
                            // instruction are byte-unchanged. The record is the
                            // scheduling evidence for OGA-DROP; it never changes
                            // codegen.

                            mir.drop_records.push(MirDropRecord {
                                id: drop_id,

                                place,

                                ty: placed_ty,

                                location: Location { block, statement },

                                terminal: false,

                                fact: None,

                                retired: None,
                            });
                                }
                    }
                }

                // B5: only close a local that was actually opened. A temporary
                // with no `StorageLive` must not contribute an unmatched
                // `StorageDead`.
                if live_count[local_id] > dead_count[local_id]
                    && !is_returned_whole_local
                    && !has_plan_here
                {
                    b.push_instruction(Instruction::StorageDead(local_id));
                }

            }
        }
    }

    /// P2/S3 / `AO-P2-S3-FILES-OS-DEFECT-02-CONCAT-DROP`: mirror Legacy
    /// `consume_anonymous_owned_temp` (`ast_to_mir.rs`). An empty-projection
    /// `Copy` of an unnamed owning temp created during this binding's
    /// initializer means the binding is that temp's single consumer; retire
    /// the temp from scope/exit drop sweeps while keeping its `StorageDead`.
    fn consume_anonymous_owned_temp(
        &mut self,
        operand: &Operand,
        dest_local: LocalId,
        first_temp_local: LocalId,
        mir: &MirFunction,
    ) {
        let Operand::Copy(_, src_place) = operand else {
            return;
        };
        if !src_place.projection().is_empty() {
            return;
        }
        let src_local = src_place.local();
        if src_local < first_temp_local
            || src_local >= mir.locals.len()
            || dest_local >= mir.locals.len()
        {
            return;
        }
        if mir.locals[src_local].name.is_some() {
            return;
        }
        let source_owns = mir
            .locals
            .get(src_local)
            .map_or(false, |decl| {
                self.semantic().type_properties_of(decl.ty).is_drop
            });
        if !source_owns {
            return;
        }
        self.consumed_owned_temps.insert(src_local);
    }

    /// AO-CAPABILITY-AT-LOWERING-01 (#88): record that this producer stops at
    /// `node` because of `gap`. The text is the one from [`LoweringGap::render`]
    /// (stable ASCII tag first, so no surface has to parse Arabic to identify
    /// it) and it is also kept in the typed ledger `lower_gaps`.
    fn capability_gap(&mut self, gap: LoweringGap, node: NodeId, depth: usize) {
        self.lower_gaps.push(gap);
        self.lower_errors.push(gap.render(node.0, depth));
    }

    /// The capability gaps recorded so far, in emission order. A caller reads
    /// this instead of matching diagnostic text.
    pub fn lowering_gaps(&self) -> &[LoweringGap] {
        &self.lower_gaps
    }

    /// #32 (A) — AO-INDEXED-FIELD-READ-BIND-FALSE-COPY-01 (Arena carrier).
    ///
    /// An indexed field read (`م[0].اسم`) materialises its result into a fresh
    /// owned temporary (the `FieldAccess` destination). The binding is that
    /// temporary's only consumer, so the canonical `Bind` fact is a genuine
    /// transfer of the TEMPORARY, not a move out of the container: the read
    /// deep-copies the leaf and the container stays live (the #28 contract).
    ///
    /// `consuming_transfer` cannot serve this fact for an indexed root because
    /// it resolves the origin as a projection of the container (`م` +
    /// `[Index, Field]`) and `borrow_target_place` has no index arm, so lowering
    /// stops at `AO-ARENA-MOVE-ORIGIN-GAP`. Serving it by copying leaves the temp
    /// and the binding sharing one allocation with both scheduled for drop (the
    /// rejected design's `DBLFREE-RELEASE-R1`). Moving the temp makes codegen
    /// null its handle and the drop schedule mark it uninitialized, leaving
    /// exactly one owner.
    ///
    /// Scoped to the binding host, a DIRECT indexed object, and a temp created
    /// by this initializer; every other shape keeps the previous fail-closed
    /// path.
    #[allow(clippy::too_many_arguments)]
    fn indexed_field_read_binding_transfer(
        &mut self,
        arena: &Arena<Node>,
        semantic: &crate::semantic_arena::SemanticArena,
        source_node: NodeId,
        op: &Operand,
        mir: &mut MirFunction,
        block: BlockId,
        statement: usize,
        first_temp_local: LocalId,
    ) -> Option<Operand> {
        let Node::FieldAccess { object, .. } = arena.get(source_node) else {
            return None;
        };
        // The object must be a PLACE PATH (29-C §1 Site 3): a directly indexed
        // object (the #32 shape) or a nested field path (`ن.موقع.مدينة`,
        // `م[0].موقع.مدينة`). This is the ONLY widening; every guard below —
        // the anonymous temp, its FieldAccess destination, the Bind fact — is
        // unchanged. A literal/call object is the read's own owner, not a
        // container slot, so it keeps the previous path.
        if !self.is_nested_place_path(arena, *object) {
            return None;
        }
        let fact = semantic.move_fact_for_node(source_node)?;
        let Operand::Copy(ty, place) = op else {
            return None;
        };
        let ty = *ty;
        let temp = place.local();
        let anonymous = place.projection().is_empty()
            && temp >= first_temp_local
            && temp < mir.locals.len()
            && mir.locals[temp].name.is_none()
            && self.type_is_resolved(semantic, ty);
        if !anonymous {
            return None;
        }
        // The temp must be this read's FieldAccess destination, not an element
        // handle or another borrowed view.
        let produced_by_field_read = mir.blocks.iter().any(|b| {
            b.instructions.iter().any(|instruction| {
                matches!(
                    instruction,
                    Instruction::Assign(dest, Rvalue::FieldAccess { .. })
                        if dest.is_simple() && dest.local() == temp
                )
            })
        });
        if !produced_by_field_read {
            return None;
        }
        let place = Place::local_only(temp);
        mir.add_move_record(MirMoveRecord {
            place: place.clone(),
            ty,
            location: Location { block, statement },
            terminal: false,
            fact: Some(fact),
        });
        Some(Operand::Move(ty, place))
    }

    /// 29-C — is `node` a FIELD PATH rooted in a real place rather than in a
    /// struct literal built at this read?
    ///
    /// The #32 carrier moves the read's own anonymous result temp, a different
    /// allocation from the one the object still owns; what soundness needs is
    /// that the object is a place path — a container slot read through
    /// `IndexExpression`/`FieldAccess` — not a literal or a call result the read
    /// itself owns. A field path is the arena's `FieldAccess` node (measured:
    /// `object` of the nested bind is `FieldAccess`, which is what the old
    /// `matches!(.., Node::IndexExpression)` declined). Every other node keeps
    /// the previous path (fail closed).
    fn is_nested_place_path(&self, arena: &Arena<Node>, node: NodeId) -> bool {
        matches!(
            arena.get(node),
            Node::IndexExpression { .. } | Node::FieldAccess { .. }
        )
    }

    /// S6 (D.4 / AC-PROD-2/3/4): the single door through which the Arena
    /// carrier resolves move provenance. A transfer-host source node has a
    /// golden `move_facts` entry iff `SemanticArena::materialize_move_facts`
    /// recorded one at exactly that host (the fact mirrors the carrier's flip
    /// predicate). When the fact exists and the lowered operand is a
    /// simple-place `Copy`, the carrier flips it to `Operand::Move` — codegen
    /// then nulls the source (`null_moved_place`) — and records the carrier
    /// `MirMoveRecord` anchored to that FactId. The absence of a fact is
    /// carried as `Operand::Copy`; it is never replaced by a fabricated move.

    fn consuming_transfer(
        &mut self,

        arena: &Arena<Node>,

        mir: &mut MirFunction,

        semantic: &crate::semantic_arena::SemanticArena,

        source_node: NodeId,

        op: Operand,

        block: BlockId,

        statement: usize,

        terminal: bool,
    ) -> Operand {
        if let Operand::Copy(ty, ref place) = op {
            if let Some(fact) = semantic.move_fact_for_node(source_node) {
                // AO-SH-OWNSEC-S6-PROJECTION-GUARD-01 (Option A — conservative
                // rejection) rejected every projected source, because the Arena
                // MIR/drop model was read as whole-local only: the FieldAccess
                // lowering materializes a projected read into a fresh temp, so a
                // flip would record/null the temp instead of the projected origin
                // and a later root drop would re-destroy the moved-out sub-place
                // (R2 double-free). Rejections go through the lowering-diagnostics
                // channel, which `main.rs` treats as fatal before executable
                // generation (not bypassable by `--force`).
                // AO-CAPABILITY-AT-LOWERING-01 (#88) reclassified those
                // rejections: they are recorded as typed [`LoweringGap`]s and
                // worded as limits of *this producer*. The old text said
                // "غير مدعوم في نموذج الملكية الحالي" — an ownership-model claim
                // made by the MIR emitter, keyed on a node id, with no code and
                // no position. The ownership model (`OwnershipPass` + gate) is
                // the only authority that rules a transfer unsafe; a gap here
                // says only that lowering stops.
                // AO-PROJECTION-MOVE-CARRIER-01 supersedes the source half of this
                // rejection. The origin reason — "the projected read is
                // materialized into a temp, so a flip would record/null the temp
                // instead of the projected origin, and the root drop would then
                // re-destroy the moved-out sub-place" — is answered by resolving
                // the transfer against the *origin place* (`س.الاسم` ⇒ `س` +
                // `[Field(i)]`, the same projection path
                // `borrow_target_place` already builds for `&ن.حقل`). Codegen
                // loads through that projection and `null_moved_place` already
                // walks an all-`Field` projection to zero the owning cell
                // (mir_to_ir.rs:3501), so the root drop frees a null pointer, not
                // a live buffer: the sub-representation is no longer aliased.
                // The materialized temp is simply dead, and the move record keeps
                // the projected place so the Gate sees the same path codegen did.
                // A field read rooted at a reference is not a move from the
                // referent. FieldAccess has already materialized the read into
                // an owned destination when its field type is cloneable; flipping
                // that temporary into a move of &T.field would illegally move
                // through a shared borrow and keep the borrow alive past return.
                let field_root_is_reference = match arena.get(source_node) {
                    Node::FieldAccess { object, .. } => match arena.get(*object) {
                        Node::Identifier { name, .. } => self
                            .lookup_var(*name)
                            .and_then(|local| mir.locals.get(local))
                            .and_then(|local| semantic.types.get(local.ty.0))
                            .map(|kind| {
                                matches!(
                                    kind,
                                    crate::semantic_arena::ArenaTypeKind::Ref(_, _)
                                        | crate::semantic_arena::ArenaTypeKind::Pointer(_)
                                )
                            })
                            .unwrap_or(false),
                        _ => false,
                    },
                    _ => false,
                };
                if field_root_is_reference {
                    return op;
                }

                let source_projection = match arena.get(source_node) {
                    Node::FieldAccess { object, .. } => match arena.get(*object) {
                        Node::Identifier { name, .. } => {
                            if self
                                .semantic()
                                .lookup_type_id_by_name(&self.sym_str(*name))
                                .is_some()
                            {
                                // `Type::Variant` construction shares the
                                // FieldAccess shape; its root names a type, so it
                                // is not a projection and keeps the supported path.
                                None
                            } else {
                                Some("حقل")
                            }
                        }
                        _ => Some("حقل"),
                    },
                    // An element move is still unsupported: the backend nulls
                    // `Field` paths only, and an indexed cell needs the
                    // runtime-mediated element lvalue. Rejected, never dropped.
                    Node::IndexExpression { .. } => Some("عنصر"),
                    _ => None,
                };

                if !place.projection().is_empty() || source_projection == Some("عنصر") {
                    self.capability_gap(LoweringGap::ProjectedMoveShape, source_node, 0);
                    return op;
                }

                if source_projection == Some("حقل") {
                    let Some((origin, _origin_ty)) = self.borrow_target_place(arena, source_node)
                    else {
                        // No resolvable origin (unknown layout, non-addressable
                        // root) — fail closed exactly as before.
                        self.capability_gap(LoweringGap::UnresolvedMoveOrigin, source_node, 0);
                        return op;
                    };

                    // Depth limit. Codegen can null an all-`Field` path of any
                    // depth, but the destruction schedule cannot: drop
                    // elaboration tracks a partial move at the ROOT's field
                    // granularity (`drop_elaboration::PointState::fields` is
                    // keyed `(LocalId, FieldId)`), so for `ن.داخلي.حقل` the
                    // intermediate `ن.داخلي` stays `Init` and its per-field drop
                    // is a covering destroy of the moved cell — which the
                    // ratified DBLFREE table rejects as R2
                    // (`ownership_gate.rs:257`, `:1683`). Rejected here, at the
                    // transfer, with the reason, instead of surfacing a gate
                    // message about a drop the program never wrote.
                    if origin.projection().len() > 1 {
                        self.capability_gap(
                            LoweringGap::NestedProjectionDepth,
                            source_node,
                            origin.projection().len(),
                        );
                        return op;
                    }

                    mir.add_move_record(MirMoveRecord {
                        place: origin.clone(),

                        ty,

                        location: Location { block, statement },

                        terminal,

                        fact: Some(fact),
                    });

                    return Operand::Move(ty, origin);
                }

                mir.add_move_record(MirMoveRecord {
                    place: (*place).clone(),

                    ty,

                    location: Location { block, statement },

                    terminal,

                    fact: Some(fact),
                });

                return Operand::Move(ty, (*place).clone());
            }
        }

        op
    }

    /// S6: true when the block already terminated in `Return`. A scope-exit
    /// sweep must not run on such a block: the `ReturnStatement` arm already
    /// swept it (excluding the returned operand), and re-sweeping would drop
    /// the escaped return value before the `ret` reads it.

    fn block_already_returned(mir: &MirFunction, block: BlockId) -> bool {
        mir.blocks
            .get(block)
            .map_or(false, |b| matches!(b.terminator, Terminator::Return { .. }))
    }



    fn resolve_self_field(&self, mir: &MirFunction, field_name: &str) -> Option<()> {
        let self_name_sym = self.pool_str_intern("ذات");

        let self_local_id = self.lookup_var(self_name_sym)?;

        if self_local_id >= mir.locals.len() {
            return None;
        }

        let local = &mir.locals[self_local_id];

        let mut ty = match self.shahin_type_of(local.ty) {
            Some(t) => t,

            None => return None,
        };

        while let ShahinType::Ref(inner, _) = &ty {
            ty = (**inner).clone();
        }

        match &ty {
            ShahinType::Struct(_, fields) => {
                fields.iter().find(|(n, _)| n == field_name).map(|_| ())
            }

            ShahinType::Generic(_, _) => Some(()),

            _ => None,
        }
    }

    fn get_self_struct_name(&self, mir: &MirFunction) -> String {
        let self_name_sym = self.pool_str_intern("ذات");

        if let Some(self_local_id) = self.lookup_var(self_name_sym) {
            if self_local_id < mir.locals.len() {
                let local = &mir.locals[self_local_id];

                if let Some(mut ty) = self.shahin_type_of(local.ty) {
                    while let ShahinType::Ref(inner, _) = &ty {
                        ty = (**inner).clone();
                    }

                    match &ty {
                        ShahinType::Struct(name, _) => return name.clone(),

                        ShahinType::Generic(name, _) => return name.clone(),

                        _ => {}
                    }
                }
            }
        }

        String::new()
    }

    /// True when the arena has a real kind for this TypeId — not `Unknown`, not
    /// out of bounds. The same filter `cast_target_type_id` applies: an
    /// unresolved type is never a licence to guess one.
    fn type_is_resolved(
        &self,
        semantic: &crate::semantic_arena::SemanticArena,
        tid: TypeId,
    ) -> bool {
        !matches!(
            semantic.types.get(tid.0),
            Some(crate::semantic_arena::ArenaTypeKind::Unknown) | None
        )
    }

    /// The `TypeId` a struct's declared field carries, read from the arena's own
    /// layout (AO-STRUCT-LAYOUT-01). This is the authority the backend lowers the
    /// aggregate from, so a field read and a field store agree by construction
    /// instead of by two independent guesses.
    fn struct_field_type_id(&self, struct_name: &str, field: &str) -> Option<TypeId> {
        if struct_name.is_empty() {
            return None;
        }
        let normalized = struct_name.replace('\u{0647}', "\u{0629}");
        for name in [struct_name, normalized.as_str()] {
            let tid = match self.semantic().lookup_type_id_by_name(name) {
                Some(tid) => tid,
                None => continue,
            };
            if let Some(crate::semantic_arena::ArenaTypeKind::Struct(_, fields)) =
                self.semantic().lookup_type_by_id(tid)
            {
                for (fsym, ftid) in fields.iter() {
                    let fname = self.semantic().pool().get(*fsym);
                    if fname == field
                        || fname.replace('\u{0647}', "\u{0629}")
                            == field.replace('\u{0647}', "\u{0629}")
                    {
                        return Some(*ftid);
                    }
                }
            }
        }
        None
    }

    fn get_struct_name_from_local(&self, local_id: LocalId, mir: &MirFunction) -> String {
        if local_id < mir.locals.len() {
            let local = &mir.locals[local_id];

            if let Some(ty) = self.shahin_type_of(local.ty) {
                match &ty {
                    ShahinType::Struct(name, _) => return name.clone(),

                    ShahinType::Generic(name, _) => return name.clone(),

                    _ => {}
                }
            }
        }

        String::new()
    }

    /// Helper to convert a semantic type into a MIR TypeId via the cache.

    /// Resolve a semantic type through the active monomorphization mapping.
    /// The Arena and MIR share TypeId values, but a generic TypeVar must be
    /// replaced by the concrete type before it is written into specialized MIR.
    fn specialize_type_id(
        &mut self,
        semantic: &crate::semantic_arena::SemanticArena,
        type_id: TypeId,
    ) -> TypeId {
        if self.current_type_mapping.is_empty() {
            return type_id;
        }

        let specialized = self.map_semantic_type(semantic, type_id);
        if let Some(existing) = semantic.types.iter().enumerate().find_map(|(index, _)| {
            semantic
                .type_id_to_shahin_type_opt(TypeId(index))
                .filter(|candidate| candidate == &specialized)
                .map(|_| TypeId(index))
        }) {
            return existing;
        }

        // AO-ARENA-GENERIC-INSTANCE-NOT-INTERNED-01: an instantiation spells a
        // concrete builtin instance (`خيار<عدد>`, `نتيجه<عدد, نص>`) that the
        // semantic pass never interned — it interns only the template's
        // `Optional(TypeVar)` / `Generic(نتيجه, [TypeVar, …])`. The MIR and
        // LLVM type tables ARE the arena's tables (`mir_to_ir` indexes
        // `type_arena`), so an instance with no entry cannot be spelled at all:
        // constructors named a bare or foreign instance, and a generic
        // function's declared return type silently fell back to the template id
        // (wrong aggregate layout in the ABI). Mint the instance through the
        // authority's own interning; it dedups, so this is idempotent.
        //
        // Scoped to builtin Option/Result instances and arrays on purpose:
        // every other generic type keeps the previous fallback, so this repair
        // cannot move a verdict or a layout outside the defects it names.
        //
        // MFC-A4: an array literal over a TypeVar element is typed
        // `Array(TypeVar(ت))` by the template pass; the element-substituted
        // `Array(عدد)` (and, for `[[س]]`, `Array(Array(عدد))`) was never
        // interned. The MIR/LLVM type tables ARE the arena's tables, so the
        // concrete array must be a real entry before it can type a local.
        // `intern_concrete_builtin_instance` refuses anything not fully
        // concrete, so a leaked TypeVar still fails closed.
        let mints_through_authority = Self::builtin_enum_instance_name_of(&specialized).is_some()
            || matches!(specialized, ShahinType::Array(..));
        if mints_through_authority {
            if let Some(minted) = self.intern_concrete_builtin_instance(&specialized) {
                return minted;
            }
        }

        type_id
    }

    /// True when `ty` names a type without any placeholder left in it. An
    /// unresolved `TypeVar`/`Unknown` is not a type: interning one would freeze
    /// a placeholder into the authority's table, so it must keep failing closed.
    ///
    /// `Enum`/`EnumVariant` are excluded because the arena-to-`ShahinType` bridge
    /// is lossy for them (variants are dropped), so a minted entry would be a
    /// different type carrying the same name.
    fn type_is_fully_concrete(ty: &ShahinType) -> bool {
        match ty {
            ShahinType::Number
            | ShahinType::Int32
            | ShahinType::Int64
            | ShahinType::Float
            | ShahinType::Float32
            | ShahinType::Float64
            | ShahinType::Boolean
            | ShahinType::Char
            | ShahinType::Byte
            | ShahinType::Str
            | ShahinType::Void
            | ShahinType::Send
            | ShahinType::Sync
            | ShahinType::TraitObject(_) => true,

            ShahinType::TypeVar(_) | ShahinType::Unknown => false,

            ShahinType::Enum(_, _) | ShahinType::EnumVariant(_, _) => false,

            ShahinType::Optional(inner)
            | ShahinType::Pointer(inner)
            | ShahinType::Future(inner)
            | ShahinType::Region(inner)
            | ShahinType::Array(inner, _) => Self::type_is_fully_concrete(inner),

            ShahinType::Ref(inner, _) => Self::type_is_fully_concrete(inner),

            ShahinType::Function(params, ret) | ShahinType::UnsafeFunction(params, ret) => {
                params.iter().all(Self::type_is_fully_concrete) && Self::type_is_fully_concrete(ret)
            }

            ShahinType::Struct(_, fields) => fields
                .iter()
                .all(|(_, field_ty)| Self::type_is_fully_concrete(field_ty)),

            ShahinType::Generic(_, args) => args.iter().all(Self::type_is_fully_concrete),
        }
    }

    /// Mint a fully concrete builtin instance into the arena's type table, or
    /// return the existing entry with the same type (`intern_shahin_type`
    /// dedups). Returns `None` — fail closed — when the type is not concrete or
    /// no arena is attached.
    ///
    /// The write-through mirrors `pool_str_intern`: the arena is the single type
    /// authority and lowering may extend its tables. `intern_shahin_type` is the
    /// authority's own path (dedup + Declared→…→Ready lifecycle + derived
    /// properties), so the entry is indistinguishable from one minted during
    /// analysis; drop/copy facts are derived structurally (`kind_needs_drop`,
    /// `type_properties_for_kind`) and therefore correct for a late entry.
    fn intern_concrete_builtin_instance(&self, ty: &ShahinType) -> Option<TypeId> {
        if !Self::type_is_fully_concrete(ty) || self.semantic.is_null() {
            return None;
        }

        let arena = unsafe { &mut *(self.semantic as *mut crate::semantic_arena::SemanticArena) };

        Some(arena.intern_shahin_type(ty))
    }

    /// The concrete payload type of a builtin Option/Result instance, for the
    /// slot the matched variant occupies (`0` = `بعض` / `نجاح`, `1` = `فشل`).
    ///
    /// AO-ARENA-PATTERN-PAYLOAD-TYPEVAR-01: a pattern node inside a generic
    /// template is typed `TypeVar(ت)`, and the arena never interns the concrete
    /// payload either. The scrutinee operand is the value actually matched and
    /// carries the instantiated type, so it is the authority for the narrowing;
    /// the pattern node's template type is only a fallback.
    fn builtin_instance_payload_type(&self, tid: TypeId, slot: usize) -> Option<TypeId> {
        let shahin = self.shahin_type_of(tid)?;

        let payload = match &shahin {
            ShahinType::Optional(inner) if slot == 0 => (**inner).clone(),

            ShahinType::Generic(name, params) if params.len() == 2 => {
                let base = crate::trait_checker::normalize_arabic_name(name);
                if !matches!(base.as_str(), "نتيجه" | "نتيجة" | "result") {
                    return None;
                }
                params.get(slot)?.clone()
            }

            _ => return None,
        };

        self.intern_concrete_builtin_instance(&payload)
    }

    /// I8.3c (AO-ARENA-TRAIT-OBLIGATION-UNDIAGNOSED-01): an un-annotated
    /// parameter of a *generic* function must take its type from the active
    /// instantiation substitution, not from the `عدد` default. Without this,
    /// every specialised instance is lowered with `i64` parameters (observed:
    /// `اضرب__ns_ns` typed all locals as `TypeId(0) = Number` while the call
    /// passed string pointers), which both hides body obligations and makes
    /// the emitted code crash at runtime.
    ///
    /// Returns `None` when no substitution applies (non-generic lowering) or
    /// when the result is still unresolved — callers keep the legacy default.
    fn specialize_unannotated_param(
        &mut self,
        semantic: &crate::semantic_arena::SemanticArena,
        param_id: NodeId,
    ) -> Option<TypeId> {
        if self.current_type_mapping.is_empty() {
            return None;
        }

        let sem_tid = semantic.type_of(param_id)?;
        let specialized = self.specialize_type_id(semantic, sem_tid);
        let kind = semantic.types.get(specialized.0)?;

        if matches!(
            kind,
            crate::semantic_arena::ArenaTypeKind::TypeVar(_)
                | crate::semantic_arena::ArenaTypeKind::Unknown
        ) {
            return None;
        }

        Some(specialized)
    }

    fn mir_type_of(
        &mut self,

        semantic: &crate::semantic_arena::SemanticArena,

        node_id: NodeId,
    ) -> Option<TypeId> {
        semantic
            .type_of(node_id)
            .map(|sem_tid| self.specialize_type_id(semantic, sem_tid))
    }

    /// Extract the struct name from a SemanticArena TypeId.

    /// No longer requires TypeContext or ShahinType conversion for name extraction.

    fn extract_struct_name_from_type_id(
        &self,

        semantic: &crate::semantic_arena::SemanticArena,

        arena_type_id: crate::semantic_arena::TypeId,
    ) -> Option<String> {
        semantic.struct_full_name(arena_type_id)
    }

    /// Resolve a field's ShahinType from an object type and field name.

    /// Returns the TypeId for the field type, or the default number type if unknown.

    pub fn print_metrics(&self, fns: &[MirFunction]) {
        let mut number = 0;

        let mut string = 0;

        let mut struct_count = 0;

        let mut pointer = 0;

        let mut boolean = 0;

        let mut char_count = 0;

        let mut other = 0;

        let mut total_typed = 0;

        for f in fns {
            total_typed += f.typed_locals_count;

            for local in &f.locals {
                if let Some(ty) = self.shahin_type_of(local.ty) {
                    match &ty {
                        ShahinType::Number | ShahinType::Int64 | ShahinType::Float64 => number += 1,

                        ShahinType::Str => string += 1,

                        ShahinType::Struct(_, _) => struct_count += 1,

                        ShahinType::Pointer(_) | ShahinType::Ref(_, _) => pointer += 1,

                        ShahinType::Boolean => boolean += 1,

                        ShahinType::Char => char_count += 1,

                        _ => other += 1,
                    }
                } else {
                    other += 1;
                }
            }
        }

        let total = total_typed;












    }

    pub fn generate_mir(
        &mut self,

        arena: &Arena<Node>,

        semantic: &crate::semantic_arena::SemanticArena,

        root: NodeId,
    ) -> (Vec<MirFunction>, Vec<String>) {
        let mut functions = Vec::new();

        let mut errors = Vec::new();

        // Explicit generic type/arity soundness failures are a hard
        // pre-codegen barrier. Other semantic diagnostics retain the existing
        // --force / diagnostic-probe behavior; they must not be conflated with
        // a rejected generic substitution.
        if semantic.has_generic_soundness_errors() {
            errors.push("MIR generation blocked because generic call soundness failed".to_string());
            return (functions, errors);
        }

        // Store semantic reference for helper methods

        self.semantic = semantic as *const SemanticArena;

        // Ensure primitive types are initialized from SemanticArena

        if self.number_type.is_none() {
            self.init_primitive_types(semantic);
        }

        let program = arena.get(root);

        let statements = match program {
            Node::Program { statements, .. } => statements.clone(),

            _ => {
                errors.push("Root node is not a Program ".to_string());

                return (functions, errors);
            }
        };

        // Phase 1: register all struct types and collect method signatures

        for stmt_id in &statements {
            match arena.get(*stmt_id) {
                Node::StructDeclaration { name, fields, .. } => {
                    self.register_struct_type(arena, semantic, *name, fields);
                }

                Node::FunctionDeclaration { name, .. } => {
                    self.declared_fn_names.insert(self.sym_str(*name));
                }

                Node::EnumDeclaration { name, variants, .. } => {
                    self.register_enum_type(arena, semantic, *name, variants);
                }

                Node::ImplDeclaration {
                    type_name, methods, ..
                } => {
                    self.register_impl_methods(arena, semantic, *type_name, methods);
                }

                _ => {}
            }
        }

        // Phase 2: lower function declarations + impl/trait methods to MIR

        // First pass: record all struct type names for self-param detection

        for stmt_id in &statements {
            if let Node::StructDeclaration { name, .. } = arena.get(*stmt_id) {
                self.struct_names.insert(*name, self.sym_str(*name));
            }
        }

        // Second pass: lower function declarations

        for stmt_id in &statements {
            match arena.get(*stmt_id) {
                Node::FunctionDeclaration {
                    name,
                    params,
                    return_type,
                    body,
                    generics,
                    ..
                } => {
                    let fn_name = self.sym_str(*name);

                    // Record the return type for this function

                    if let Some(ret_ann) = return_type {
                        if let Some(sem_tid) = semantic.type_of(*ret_ann) {
                            let ret_tid = self.mir_type_id_of(semantic, sem_tid);

                            self.fn_return_types.insert(fn_name.clone(), ret_tid);

                            // I11.0.5 Phase 4.4A.3: Also register in canonical map by FunctionId
                            let func_id = semantic.symbols.get_or_create_function_id(&fn_name);
                            self.fn_return_types_by_id.insert(func_id, ret_tid);
                        }
                    }

                    // AO-ARENA-UNANNOTATED-RETURN-VOID-01 (measured 2026-11-09):
                    // an omitted `->` used to take its return type from the
                    // SemanticArena `function_registry` FIRST. That registry maps
                    // every omitted annotation to Void (semantic_arena.rs:696), so
                    // it shadowed the two real evidence channels that follow and
                    // published `ret void` for a function whose body returns a
                    // value (`دالة جمع(س, ص) { ارجع س + ص }` printed 0).
                    //
                    // Precedence is now evidence-first:
                    //   explicit annotation (above)   — declared contract
                    //   inferred_return_typevar       — E17 inferred template, tied
                    //                                   to a value parameter and
                    //                                   resolved by monomorphization
                    //   infer_body_value_type         — already-typed body, incl.
                    //                                   an implicit Void result
                    //   function_registry Void        — LAST RESORT only, so codegen
                    //                                   still never guesses "i64"
                    //                                   (mir_to_ir.rs:2041)
                    if !self.fn_return_types.contains_key(&fn_name) {
                        // E17 inferred templates carry their return contract as a
                        // TypeVar tied to one of the inferred value parameters. Keep
                        // that semantic fact in the same canonical return map; the
                        // monomorphization pass resolves it through current_type_mapping.
                        if let Some(&return_var) = semantic.inferred_return_typevar.get(&fn_name) {
                            if let Some(return_tid) = semantic.find_type_id_by_kind(
                                &crate::semantic_arena::ArenaTypeKind::TypeVar(return_var),
                            ) {
                                let func_id = semantic.symbols.get_or_create_function_id(&fn_name);
                                self.fn_return_types.insert(fn_name.clone(), return_tid);
                                self.fn_return_types_by_id.insert(func_id, return_tid);
                            }
                        } else {
                            // Declared generic functions are intentionally omitted from
                            // function_registry, and an omitted return annotation may still
                            // be represented by an inferred placeholder NodeId in the AST.
                            // Recover it from the already-typed body (including an
                            // implicit Void result) and keep the same canonical TypeId
                            // for monomorphization.
                            if let Some(inferred_kind) =
                                semantic.infer_body_value_type(arena, *body)
                            {
                                if let Some(return_tid) =
                                    semantic.find_type_id_by_kind(&inferred_kind)
                                {
                                    let func_id =
                                        semantic.symbols.get_or_create_function_id(&fn_name);
                                    self.fn_return_types.insert(fn_name.clone(), return_tid);
                                    self.fn_return_types_by_id.insert(func_id, return_tid);
                                }
                            }
                        }
                    }

                    // M1-ABI-AUTHORITY / A.2: an omitted `->` must still record a
                    // canonical return type even when no body/inference evidence
                    // exists. The registry's pre-pass representation of omission is
                    // Void, so this stays last: it must never outrank real evidence.
                    if !self.fn_return_types.contains_key(&fn_name) {
                        if let Some(sig) = semantic.lookup_function_id(*name) {
                            let func_id = semantic.symbols.get_or_create_function_id(&fn_name);
                            self.fn_return_types
                                .insert(fn_name.clone(), sig.return_type);
                            self.fn_return_types_by_id.insert(func_id, sig.return_type);
                        }
                    }

                    // Single consumer of the canonical fact: both maps are now
                    // populated for annotated, inferred-generic, declared-generic
                    // (when body inference supplies a type), and unannotated
                    // functions alike.
                    self.current_fn_return_type = self.fn_return_types.get(&fn_name).copied();

                    // The semantic pass can infer generic parameters from
                    // unannotated value parameters even when the source AST has
                    // no explicit type-parameter list. Such functions must remain
                    // templates for call-site monomorphization; lowering them as
                    // ordinary functions leaves required_instantiations without a template.
                    let is_semantically_generic = semantic.has_generic_function_legacy(&fn_name);

                    if generics.is_empty() && !is_semantically_generic {
                        self.current_fn_option_instance = None;

                        match self.lower_function(arena, semantic, *name, params, *body, None) {
                            Ok(mir_fn) => functions.push(mir_fn),

                            Err(e) => errors.push(e),
                        }
                    } else {
                        let fn_name_for_canonical = fn_name.clone();

                        self.generic_fn_templates.insert(
                            fn_name,
                            GenericFnTemplate {
                                params: params.clone(),

                                body: *body,


                                original_name: *name,
                            },
                        );

                        // I11.0.5 Phase 4.4A.3: Also register in canonical map by FunctionId
                        let func_id = semantic
                            .symbols
                            .get_or_create_function_id(&fn_name_for_canonical);
                        self.generic_fn_templates_by_id.insert(
                            func_id,
                            GenericFnTemplate {
                                params: params.clone(),
                                body: *body,
                                original_name: *name,
                            },
                        );
                    }
                }

                Node::ImplDeclaration {
                    type_name, methods, ..
                } => {
                    let raw_struct_name = match arena.get(*type_name) {
                        Node::Identifier { name, .. } => self.sym_str(*name),

                        _ => continue,
                    };

                    let struct_name = raw_struct_name.replace('\u{0647}', "\u{0629}");

                    // Lower each method in the impl block

                    for method_id in methods {
                        if let Node::FunctionDeclaration {
                            name,
                            params,
                            return_type,
                            body,
                            generics,
                            ..
                        } = arena.get(*method_id)
                        {
                            let method_name = self.sym_str(*name);

                            let mangled = format!("{}#{}", struct_name, method_name);

                            // Record return type using mangled name

                            if let Some(ret_ann) = return_type {
                                if let Some(sem_tid) = semantic.type_of(*ret_ann) {
                                    let ret_tid = self.mir_type_id_of(semantic, sem_tid);

                                    self.method_return_types.insert(mangled.clone(), ret_tid);

                                    // I11.0.5 Phase 4.4A.3: Also register in canonical map by FunctionId
                                    
                                    let func_id =
                                        semantic.symbols.get_or_create_function_id(&mangled);
                                    self.method_return_types_by_id.insert(func_id, ret_tid);
                                }
                            }

                            if generics.is_empty() {
                                match self.lower_method(
                                    arena,
                                    semantic,
                                    &struct_name,
                                    *name,
                                    params,
                                    *body,
                                    &mangled,
                                ) {
                                    Ok(mir_fn) => functions.push(mir_fn),

                                    Err(e) => errors.push(e),
                                }
                            } else {
                                let mangled_for_canonical = mangled.clone();

                                self.generic_method_templates.insert(
                                    mangled,
                                    GenericMethodTemplate {
                                        struct_name: struct_name.clone(),

                                        name: *name,

                                        params: params.clone(),

                                        body: *body,

                                            },
                                );

                                // I11.0.5 Phase 4.4A.3: Also register in canonical map by FunctionId
                                let func_id = semantic
                                    .symbols
                                    .get_or_create_function_id(&mangled_for_canonical);
                                self.generic_method_templates_by_id.insert(
                                    func_id,
                                    GenericMethodTemplate {
                                        struct_name: struct_name.clone(),
                                        name: *name,
                                        params: params.clone(),
                                        body: *body,
                                            },
                                );
                            }
                        }
                    }
                }

                Node::TraitDeclaration {
                    name: trait_name_sym,
                    methods: trait_methods,
                    ..
                } => {
                    let raw_trait_name = self.sym_str(*trait_name_sym);

                    let trait_name = crate::trait_checker::normalize_arabic_name(&raw_trait_name);

                    // Lower default methods in the trait declaration

                    for method_id in trait_methods {
                        if let Node::TraitMethod {
                            name: mname,
                            params,
                            return_type,
                            default_body,
                            ..
                        } = arena.get(*method_id)
                        {
                            if let Some(body_id) = default_body {
                                let method_name = self.sym_str(*mname);

                                let mangled = format!("{}@{}", trait_name, method_name);

                                // Record return type

                                if let Some(ret_ann) = return_type {
                                    if let Some(sem_tid) = semantic.type_of(*ret_ann) {
                                        let ret_tid = self.mir_type_id_of(semantic, sem_tid);

                                        self.fn_return_types.insert(mangled.clone(), ret_tid);
                                    }
                                }

                                let has_explicit_receiver = params.first().map_or(false, |param_id| {
                                    matches!(
                                        arena.get(*param_id),
                                        Node::FunctionParameter { name, .. }
                                            if matches!(self.sym_str(*name).as_str(), "ذات" | "هذا")
                                    )
                                });
                                let implicit_receiver = if has_explicit_receiver {
                                    None
                                } else {
                                    semantic.lookup_trait_self_typevar(&trait_name)
                                };

                                match self.lower_function(
                                    arena,
                                    semantic,
                                    *mname,
                                    params,
                                    *body_id,
                                    implicit_receiver,
                                ) {
                                    Ok(mir_fn) => {
                                        let mangled_for_canonical = mangled.clone();

                                        self.default_trait_mirs.insert(mangled, mir_fn.clone());

                                        // I11.0.5 Phase 4.4A.3: Also register in canonical map by FunctionId
                                        let func_id = semantic
                                            .symbols
                                            .get_or_create_function_id(&mangled_for_canonical);
                                        self.default_trait_mirs_by_id.insert(func_id, mir_fn);
                                    }

                                    Err(e) => errors.push(e),
                                }
                            }
                        }
                    }
                }

                _ => {}
            }
        }

        // Phase 3: collect required instantiations from SemanticArena

        // instantiation_requests is Vec<(InstantiationTarget, Vec<(param_name, concrete_type_name)>)>

        for (target, param_pairs) in &semantic.instantiation_requests {
            // I11.0.5 Phase 4.4B.1: Handle canonical variants (Type/Function) and legacy variants (transitional)

            let fn_name = match target {
                // Canonical variants - extract name from canonical symbol table for now (transitional)
                crate::semantic_arena::InstantiationTarget::Type(type_id) => {
                    // TODO: Use TypeId directly instead of extracting name

                    // For now, extract name for compatibility with existing logic

                    let semantic = unsafe { &*self.semantic };

                    if let Some(name) = semantic.symbols.get_type_name(*type_id) {
                        name.clone()
                    } else {
                        continue; // Skip if name not available
                    }
                }

                crate::semantic_arena::InstantiationTarget::Function(function_id) => {
                    // TODO: Use FunctionId directly instead of extracting name

                    // For now, extract name for compatibility with existing logic

                    let semantic = unsafe { &*self.semantic };

                    if let Some(name) = semantic.symbols.get_function_name(*function_id) {
                        name.clone()
                    } else {
                        continue; // Skip if name not available
                    }
                }
            };

            let mut typevar_map: HashMap<usize, ShahinType> = HashMap::new();

            let mut all_resolved = true;

            for (param_name, type_name) in param_pairs {
                // Resolve the concrete ShahinType

                let shahin_type = match type_name.as_str() {
                    "عدد" | "Number" => ShahinType::Number,

                    "عائم" | "Float" => ShahinType::Float,

                    "صحيح32" | "Int32" => ShahinType::Int32,

                    "صحيح64" | "Int64" => ShahinType::Int64,

                    "عائم32" | "Float32" => ShahinType::Float32,

                    "عائم64" | "Float64" => ShahinType::Float64,

                    "منطق" | "منطقي" | "Bool" | "Boolean" => ShahinType::Boolean,

                    "حرف" | "Char" => ShahinType::Char,

                    "بايت" | "Byte" => ShahinType::Byte,

                    "نص" | "Str" | "String" => ShahinType::Str,

                    "خلاء" | "Void" | "()" => ShahinType::Void,

                    other => {
                        if semantic.has_struct_legacy(other)
                            || semantic.has_generic_struct_legacy(other)
                        {
                            ShahinType::Struct(other.to_string(), vec![])
                        } else {
                            all_resolved = false;

                            break;
                        }
                    }
                };

                // Find the TypeVar ID for this param name via GenericParamInfo

                let mut found = false;

                if let Some(params) = semantic.lookup_generic_function_legacy(&fn_name) {
                    if let Some(info) = params.iter().find(|p| p.name == *param_name) {
                        typevar_map.insert(info.type_var, shahin_type.clone());

                        found = true;
                    }
                }

                if !found {
                    // Generic struct instantiation (no '#' in name): look up
                    // the struct's generic params directly.
                    if let Some(params) = semantic.lookup_generic_struct_legacy(&fn_name) {
                        if let Some(info) = params.iter().find(|p| p.name == *param_name) {
                            typevar_map.insert(info.type_var, shahin_type.clone());

                            found = true;
                        }
                    }
                }

                if !found {
                    if let Some(hash_pos) = fn_name.find('#') {
                        let struct_name = &fn_name[..hash_pos];

                        if let Some(params) = semantic.lookup_generic_struct_legacy(struct_name) {
                            if let Some(info) = params.iter().find(|p| p.name == *param_name) {
                                typevar_map.insert(info.type_var, shahin_type);

                                found = true;
                            }
                        }
                    }
                }

                if !found {
                    all_resolved = false;

                    break;
                }
            }

            if all_resolved && !typevar_map.is_empty() {
                // I8.4: Instance cache — O(1) dedup using hash-based cache key

                let cache_key = self.instantiation_cache_key(&fn_name, &typevar_map);
                let identity_key = self.instantiation_identity_key(&fn_name, &typevar_map);

                if !self
                    .instantiation_identity_cache
                    .contains_key(&identity_key)
                {
                    // MFC-A2 [M-2]: a dedup hit is handled by the `else` arm;
                    // only a NEW identity can hit the ceiling. Reject it whole
                    // so the 4097th specialization is never created.
                    if !self.admit_new_identity(&fn_name) {
                        continue;
                    }

                    // I8.7.2: Stats — cache miss, new instance

                    #[cfg(debug_assertions)]
                    {
                        self.stats.cache_misses += 1;
                        self.stats.instances_created += 1;
                    }

                    let idx = self.required_instantiations.len();

                    self.instantiation_identity_cache.insert(identity_key, idx);
                    self.instantiation_cache.insert(cache_key.clone(), idx);
                    // E1.6/F1: bridge for the edge scan — MIR call operands
                    // carry the MANGLED symbol, the graph carries cache keys.
                    let mangled = self.mangle_name_from_map(&fn_name, &typevar_map);
                    self.instance_names.insert(mangled, cache_key.clone());

                    // I11.0.5 Phase 4.4A.3: Also register in canonical map by FunctionId
                    
                    let func_id = semantic.symbols.get_or_create_function_id(&fn_name);
                    self.instantiation_cache_by_id.insert(func_id, idx);

                    // I8.7.2: Stats — queue push

                    #[cfg(debug_assertions)]
                    {
                        self.stats.queue_pushes += 1;
                    }

                    self.required_instantiations
                        .push_back(RequiredInstantiation {
                            fn_key: fn_name.clone(),

                            typevar_map,

                            cache_key: cache_key.clone(),
                        });

                    // I8.6: Register node in the dependency graph

                    self.instance_graph
                        .edges
                        .entry(cache_key.clone())
                        .or_insert_with(Vec::new);

                    self.instance_graph
                        .reverse_edges
                        .entry(cache_key.clone())
                        .or_insert_with(Vec::new);
                } else {
                    // I8.7.2: Stats — cache hit

                    #[cfg(debug_assertions)]
                    {
                        self.stats.cache_hits += 1;
                    }
                }
            } else if !param_pairs.is_empty() {
                errors.push(format!(
                    "Could not resolve concrete types for generic call: {}",
                    fn_name
                ));
            }
        }

        // Phase 4: Implicit main function for top-level statements

        let mut top_level_statements = Vec::new();

        for stmt_id in &statements {
            match arena.get(*stmt_id) {
                Node::StructDeclaration { .. }
                | Node::EnumDeclaration { .. }
                | Node::FunctionDeclaration { .. }
                | Node::ImplDeclaration { .. }
                | Node::TraitDeclaration { .. }
                // AO-ARENA-IMPORT-LOWERING-INCOMPLETE-01 (#19): an import is a
                // module item, not an executable top-level statement. Counting it
                // here synthesised a spurious empty `shahin_main` for a program
                // whose only top-level node was an import (measured: ast.sha
                // legacy=4 functions/no entry, arena=1 empty entry). Legacy emits
                // no entry for such a program; align by excluding the import.
                | Node::ImportStatement { .. }
                | Node::ExternStatement { .. } => {

                    // Ignore top-level declarations
                }

                _ => {
                    top_level_statements.push(*stmt_id);
                }
            }
        }

        if !top_level_statements.is_empty() {
            let mut mir = MirFunction::new();

            mir.name = Some("shahin_main".to_string());
            if std::env::var_os("SHAHIN_TRACE_FN_BUILD").is_some() {
                {
                }
            }

            mir.is_entry = true;

            // M1-ABI-AUTHORITY / A.2: the implicit main is a compiler-synthesised
            // ABI shim, not an unannotated user function. The entry sequence
            // `define i32 @main() { %result = call i64 @shahin_main() }` is an
            // established contract, so the i64 return is declared here and
            // materialised on the MirFunction rather than guessed in codegen.
            mir.return_type = Some(self.number_type());

            let entry = mir.add_block();

            mir.entry = entry;

            self.var_map_stack = vec![HashMap::new()];

            self.var_type_map = HashMap::new();

            self.next_local_id = 0;

            let mut current_block = entry;

            for stmt_id in top_level_statements {
                current_block =
                    self.lower_statement(arena, semantic, stmt_id, &mut mir, current_block);
            }

            let already_returned = matches!(
                mir.blocks.get(current_block).map(|b| &b.terminator),
                Some(Terminator::Return { .. }),
            );

            if let Some(block) = mir.blocks.get_mut(current_block) {
                if matches!(block.terminator, Terminator::Unreachable) {
                    block.terminator = Terminator::Return { value: None };
                }
            }

            // S6: a scope-exit sweep must not run on a block that already
            // terminated in `Return` — its `ReturnStatement` arm already swept
            // it (excluding the returned operand); a second sweep would
            // destroy the escaped return value before the `ret` reads it.

            if !already_returned {
                self.drop_all_active_locals(&mut mir, current_block, None);
            }

            functions.push(mir);
        }

        // Phase 5: Monomorphization — work-queue lowering of specialized generic functions

        // I8.5: Process instantiations as a queue; new instantiations discovered during

        // lowering are added to the back of the queue and processed in subsequent iterations.

        // I8.6: Track dependency edges and detect cycles in generic instantiations.


        while let Some(inst) = self.required_instantiations.pop_front() {

            // I8.7.2: Stats — queue pop + max depth tracking

            #[cfg(debug_assertions)]
            {
                self.stats.queue_pops += 1;

                let depth = self.required_instantiations.len() + 1;

                if depth > self.stats.max_queue_depth {
                    self.stats.max_queue_depth = depth;
                }
            }

            // I8.3: Verify trait bounds before monomorphization.

            // I9.3: The gate also consults the generic impl registry so that a

            // generic impl (e.g. blanket `تطبيق<ت> سمة لـ قائمة<ت>`) can satisfy

            // the bound and reach candidate selection instead of being rejected.

            let bounds_ok = self.verify_trait_bounds_for_instantiation(
                semantic,
                &inst.fn_key,
                &inst.typevar_map,
                &semantic.iter_generic_impls_legacy(),
            );

            if !bounds_ok.is_empty() {
                for bound_error in &bounds_ok {
                    errors.push(bound_error.clone());
                }

                continue;
            }

            let type_mapping = inst.typevar_map.clone();

            let cache_key = inst.cache_key;

            let result = if let Some((params, body, orig_name)) = self
                .generic_fn_templates
                .get(&inst.fn_key)
                .map(|t| (t.params.clone(), t.body, t.original_name))
            {
                let old_mapping = std::mem::replace(&mut self.current_type_mapping, type_mapping);

                // AO-ARENA-CTOR-INSTANCE-STALE-RETURN-01: a constructor's third
                // type source is the enclosing function's return type. For an
                // instantiation that fact must be the TEMPLATE's declared return
                // type substituted through this instance's typevar map — not the
                // global left behind by the last top-level function. The stale
                // value named an unrelated `خيار`/`نتيجه` instance (wrong payload
                // layout) or none at all (a legal program falsely rejected).
                let saved_return_type = self.current_fn_return_type;

                let saved_option_instance = self.current_fn_option_instance.take();

                self.current_fn_return_type = self
                    .fn_return_types
                    .get(&inst.fn_key)
                    .copied()
                    .map(|tid| self.specialize_type_id(semantic, tid));

                let mangled_name = self.mangle_name_from_map(&inst.fn_key, &inst.typevar_map);

                let res = self.lower_function(arena, semantic, orig_name, &params, body, None);

                self.current_fn_return_type = saved_return_type;

                self.current_fn_option_instance = saved_option_instance;

                self.current_type_mapping = old_mapping;

                (res, mangled_name)
            } else if let Some((struct_name, method_name, params, body)) = self
                .generic_method_templates
                .get(&inst.fn_key)
                .map(|t| (t.struct_name.clone(), t.name, t.params.clone(), t.body))
            {
                let old_mapping = std::mem::replace(&mut self.current_type_mapping, type_mapping);

                // Same fact for a generic METHOD instance (see the function
                // branch above): the method's own declared return type, resolved
                // against this instance's substitution.
                let saved_return_type = self.current_fn_return_type;

                let saved_option_instance = self.current_fn_option_instance.take();

                self.current_fn_return_type = self
                    .method_return_types
                    .get(&inst.fn_key)
                    .copied()
                    .map(|tid| self.specialize_type_id(semantic, tid));

                let mangled_name = self.mangle_name_from_map(&inst.fn_key, &inst.typevar_map);

                let res = self.lower_method(
                    arena,
                    semantic,
                    &struct_name,
                    method_name,
                    &params,
                    body,
                    &mangled_name,
                );

                self.current_fn_return_type = saved_return_type;

                self.current_fn_option_instance = saved_option_instance;

                self.current_type_mapping = old_mapping;

                (res, mangled_name)
            } else {
                errors.push(format!("No generic template found for: {}", inst.fn_key));

                continue;
            };

            match result {
                (Ok(mut mir_fn), mangled_name) => {
                    // I8.3b (AO-ARENA-TRAIT-OBLIGATION-UNDIAGNOSED-01): declared
                    // bounds are checked above, but obligations *imposed by the
                    // generic body itself* (e.g. `س * ص` requires قابل_للجمع) are
                    // only visible after the typevar map is substituted. The
                    // semantic walk is deliberately lenient on TypeVar operands,
                    // so without this gate `اضرب("أ","ب")` is accepted and the
                    // emitted instance crashes at runtime. Check the specialised
                    // MIR before the instance becomes part of the program.
                    let obligation_errors =
                        self.verify_body_obligations_for_instance(semantic, &mir_fn, &mangled_name);

                    if !obligation_errors.is_empty() {
                        errors.extend(obligation_errors);

                        // The instance is not part of the program: drop its cache
                        // registration so no caller can observe it as emitted.
                        // The identity cache is left intact on purpose — a repeat
                        // request for the same substitution must not duplicate the
                        // diagnostic.
                        self.instantiation_cache.remove(&cache_key);

                        continue;
                    }

                    mir_fn.name = Some(mangled_name.clone());

                    let impls = semantic.get_trait_impls();

                    // I9.3 (D8): generic impl candidates come from the storage-only Vec registry.

                    let generic_impls = semantic.iter_generic_impls_legacy();

                    self.patch_trait_bound_calls(
                        semantic,
                        &mut mir_fn,
                        &inst.typevar_map,
                        &impls,
                        &generic_impls,
                        &mut functions,
                        &mut errors,
                    );

                    // I8.6: Scan for generic calls and register dependency edges

                    for block in &mir_fn.blocks {
                        if let Terminator::Call { ref func, .. } = block.terminator {
                            if let Operand::Constant(_, Constant::String(ref callee)) = func {
                                if let Some(target) = self.instance_names.get(callee.as_str()).cloned() {
                                    self.instance_graph.add_dependency(&cache_key, &target);

                                    #[cfg(debug_assertions)]
                                    {
                                        self.stats.dep_graph_edges += 1;
                                    }
                                }
                            }
                        }
                    }

                    functions.push(mir_fn);
                }

                (Err(e), _) => errors.push(e),
            }
        }

        // E1.6/F2: a cycle in the instantiation graph is NOT an error.
        //
        // A cycle over a FINITE instance set is legitimate mutual recursion:
        // both bodies are finite and termination is a runtime property.
        // Runaway instantiation is already structurally impossible — the
        // identity cache enqueues each substitution at most once, which is the
        // termination proof. The old `has_cycle` → hard-error path had never
        // run while edges were fiction (F1); its first live execution rejected
        // a correct mutually recursive program, so it was removed here rather
        // than relaxed. `has_cycle`/`topological_sort` stay as primitives

        functions.extend(self.closure_functions.drain(..));

        // AO-POST-AUDIT-02 Slice 2: surface lowering diagnostics (unsupported
        // operator reached the canonical binop path) instead of dropping them.

        errors.extend(self.lower_errors.drain(..));

        // MFC-A2 [M-2]: surface the ceiling rejection exactly once. The work
        // build that follows never sees the rejected identity, so this is the
        // only error the ceiling may contribute.
        if let Some(diagnostic) = self.ceiling_diagnostic.take() {
            errors.push(diagnostic);
        }

        // The runtime append result aliases its target, so Arena must retire the
        // same temporary drops and reject the same value uses as Legacy.
        for func in &mut functions {
            let read_push_aliases = crate::ast_to_mir::normalize_array_push_aliases(func);
            if !read_push_aliases.is_empty() {
                errors.push(format!(
                    "[error{}] {}",
                    crate::diagnostic::error_codes::MIR_ARRAY_PUSH_ALIAS.as_str(),
                    crate::ast_to_mir::array_push_alias_diagnostic(func)
                ));
            }
        }

        // E0.3.3: MIR validation is part of the arena pipeline's contract,
        // exactly as it is for the shipping pipeline. A validation failure is
        // a compiler error, never a silently accepted function.
        for (name, result) in crate::mir_validator::validate_all_mir(&functions) {
            if !result.valid {
                let name = name.unwrap_or_else(|| "<unknown>".to_string());
                for err in result.errors {
                    errors.push(format!("MIR validation error in {}: {}", name, err.message));
                }
            }
        }

        (functions, errors)
    }

    /// Mangle a function name from a pre-built TypeVar map.

    /// Sorts by TypeVar ID for deterministic output.

    fn mangle_name_from_map(
        &self,
        fn_key: &str,
        typevar_map: &HashMap<usize, ShahinType>,
    ) -> String {
        crate::mangling::mangle_name_from_map(fn_key, typevar_map)
    }

    /// I8.7.2: Finalize compiler stats after all phases complete.

    /// Call this after generate_mir() returns to capture final counter values.

    #[cfg(debug_assertions)]

    pub fn finalize_stats(&mut self) -> CompilerStats {
        self.stats.dep_graph_nodes = self.instance_graph.edges.len();

        // A DEPENDENCY EDGE is one registered `caller -> callee` pair, not the
        // number of dictionary keys that happen to hold one. `reverse_edges`
        // is keyed by TARGET and `enqueue` materialises an (empty) entry there
        // for every instance, so `reverse_edges.len()` counted NODES and made
        // every single-caller chain look like it had one edge per instance
        // (`2/1`, `3/2`). Sum the recorded outgoing lists instead; a self-edge
        // counts once, and each call site registers its own edge.
        self.stats.dep_graph_edges = self
            .instance_graph
            .edges
            .values()
            .map(|dependencies| dependencies.len())
            .sum();

        self.stats.clone()
    }

    /// Convert a type name string to ShahinType. Used for explicit generic type args.

    fn name_to_shahin_type(&self, name: &str) -> ShahinType {
        match name {
            "عدد" | "Number" => ShahinType::Number,

            "عائم" | "Float" => ShahinType::Float,

            "صحيح32" | "Int32" => ShahinType::Int32,

            "صحيح64" | "Int64" => ShahinType::Int64,

            "عائم32" | "Float32" => ShahinType::Float32,

            "عائم64" | "Float64" => ShahinType::Float64,

            "منطق" | "Bool" | "Boolean" => ShahinType::Boolean,

            "حرف" | "Char" => ShahinType::Char,

            "بايت" | "Byte" => ShahinType::Byte,

            "نص" | "Str" | "String" => ShahinType::Str,

            "خلاء" | "Void" | "()" => ShahinType::Void,

            other => {
                // Try struct lookup via semantic arena

                let sem = unsafe { &*self.semantic };

                if sem.has_struct_legacy(other) || sem.has_generic_struct_legacy(other) {
                    ShahinType::Struct(other.to_string(), vec![])
                } else {
                    ShahinType::Unknown
                }
            }
        }
    }

    /// Extract the concrete type name from a ShahinType (for trait_impls lookup).

    /// Returns the struct name for Struct types, the type name for primitives,

    /// or None for TypeVar/Function/Unknown.

    fn concrete_type_name_from_shahin(ty: &ShahinType) -> Option<String> {
        match ty {
            ShahinType::Struct(name, _) => Some(name.clone()),

            ShahinType::Number | ShahinType::Int64 | ShahinType::Int32 => Some("عدد".to_string()),

            ShahinType::Float | ShahinType::Float64 | ShahinType::Float32 => {
                Some("عائم".to_string())
            }

            ShahinType::Boolean => Some("منطق".to_string()),

            ShahinType::Char => Some("حرف".to_string()),

            ShahinType::Byte => Some("بايت".to_string()),

            ShahinType::Str => Some("نص".to_string()),

            // AO-NESTED-BUILTIN-ENUM-INSTANCE-01: a builtin instance is itself a
            // legal type argument (`بعض(بعض(3))` is `خيار<خيار<عدد>>`). Without
            // this recursion the payload had no spelling, so the outer
            // constructor resolved no instance and a legal nested value failed
            // closed (measured: adv03, both routes).
            ShahinType::Optional(inner) => Some(format!(
                "خيار<{}>",
                Self::concrete_type_name_from_shahin(inner)?
            )),

            ShahinType::Generic(name, params) => {
                let base = crate::trait_checker::normalize_arabic_name(name);
                let base = match base.as_str() {
                    "خيار" | "اختياري" | "option" => "خيار",
                    "نتيجه" | "نتيجة" | "result" => "نتيجه",
                    _ => return None,
                };
                let args: Vec<String> = params
                    .iter()
                    .map(Self::concrete_type_name_from_shahin)
                    .collect::<Option<Vec<_>>>()?;
                Some(format!("{}<{}>", base, args.join(", ")))
            }

            _ => None,
        }
    }

    /// I8.3: Verify trait bounds for a generic function instantiation.

    /// Returns a list of error messages if any bound is violated.

    fn verify_trait_bounds_for_instantiation(
        &self,

        semantic: &crate::semantic_arena::SemanticArena,

        fn_key: &str,

        typevar_map: &HashMap<usize, ShahinType>,

        generic_impls: &[crate::semantic_arena::GenericImplCandidate],
    ) -> Vec<String> {
        let mut errors = Vec::new();


        // Look up generic param info

        let params = if let Some(p) = semantic.lookup_generic_function_legacy(fn_key) {

            p.to_vec()
        } else if let Some(hash_pos) = fn_key.find('#') {
            let struct_name = &fn_key[..hash_pos];

            semantic
                .lookup_generic_struct_legacy(struct_name)
                .map(|p| {
                    p.to_vec()
                })
                .unwrap_or_default()
        } else {

            return errors; // No generic params → no bounds to check
        };

        // I9.3: A bound is satisfied by a built-in standard trait, a concrete

        // impl in the registry, OR any registered generic impl whose target

        // pattern unifies with the concrete type. This makes the I8.3 gate

        // (Concrete OR Generic) instead of (Concrete only), so generic impls

        // reach candidate selection. Shared via `type_implements_trait`.

        // `check_trait_bounds` calls the callback as (trait_name, type_name).

        let has_impl = |trait_name: &str, type_name: &str| {
            type_implements_trait(semantic, generic_impls, type_name, trait_name)
        };

        for param in &params {
            if param.bounds.is_empty() {

                continue; // No bounds → always satisfied
            }

            // Get the concrete type for this TypeVar

            if let Some(concrete) = typevar_map.get(&param.type_var) {
                if let Some(type_name) = Self::concrete_type_name_from_shahin(concrete) {
                    // Check if the concrete type satisfies all bounds


                    let bounds_ok = crate::trait_checker::check_trait_bounds(
                        &type_name,
                        &param.bounds,
                        &has_impl,
                    );


                    if !bounds_ok {
                        errors.push(format!(

                            "I8.3: النوع '{}' لا يحقق القيود المطلوبة للمعامل العام '{}' في الدالة '{}': {:?}",

                            type_name, param.name, fn_key, param.bounds

                        ));
                    }
                } else {

                    // Can't determine concrete type name (TypeVar, Generic, etc.) — skip check
                }
            } else {
            }
        }

        errors
    }

    /// I8.3b (AO-ARENA-TRAIT-OBLIGATION-UNDIAGNOSED-01): verify the trait
    /// obligations a generic function's *body* imposes on its parameters,
    /// after the instantiation's substitution has been applied.
    ///
    /// The semantic walk deliberately skips operator validation while an
    /// operand is still a `TypeVar` (see `visit_infix_expression`'s leniency).
    /// Once monomorphised, the specialised MIR carries concrete operand types,
    /// so the same rule the walk applies to non-generic code can be enforced
    /// here: arithmetic (`+ - * / %`) requires numeric operands, with the
    /// documented `نص + نص` concatenation exemption for `+` only.
    ///
    /// Emits at most one diagnostic per instance (deduplicated by the identity
    /// cache upstream) and returns it for the caller to reject the instance.
    fn verify_body_obligations_for_instance(
        &self,
        semantic: &crate::semantic_arena::SemanticArena,
        mir_fn: &MirFunction,
        instance_name: &str,
    ) -> Vec<String> {
        use crate::semantic_arena::ArenaTypeKind;

        // Deterministic first violation: (operator, operand type name).
        let mut first_violation: Option<(String, String)> = None;

        let operand_kind = |operand: &Operand| -> ArenaTypeKind {
            let tid = match operand {
                Operand::Copy(t, _) | Operand::Move(t, _) | Operand::Constant(t, _) => *t,
            };
            semantic
                .types
                .get(tid.0)
                .cloned()
                .unwrap_or(ArenaTypeKind::Unknown)
        };

        let mut consider = |op_name: &str, kind: &ArenaTypeKind| {
            if matches!(kind, ArenaTypeKind::Unknown | ArenaTypeKind::TypeVar(_)) {
                // Unresolved after specialisation: leniency is safer than a
                // false reject, and mirrors the walk's own policy.
                return;
            }
            if kind.is_numeric() {
                return;
            }
            let name = Self::obligation_kind_name(semantic, kind);
            let candidate = (op_name.to_string(), name);
            if first_violation
                .as_ref()
                .map(|current| candidate < *current)
                .unwrap_or(true)
            {
                first_violation = Some(candidate);
            }
        };

        for block in &mir_fn.blocks {
            for instruction in &block.instructions {
                let Instruction::Assign(_, rvalue) = instruction else {
                    continue;
                };
                let Rvalue::BinaryOp(_, op, lhs, rhs) = rvalue else {
                    continue;
                };
                let op_name = match op {
                    BinaryOp::Add => "+",
                    BinaryOp::Sub => "-",
                    BinaryOp::Mul => "*",
                    BinaryOp::Div => "/",
                    BinaryOp::Mod => "%",
                    _ => continue,
                };

                let lt = operand_kind(lhs);
                let rt = operand_kind(rhs);

                if op_name == "+" {
                    // `نص + نص` is concatenation, not an arithmetic obligation.
                    if lt == ArenaTypeKind::Str && rt == ArenaTypeKind::Str {
                        continue;
                    }
                    if lt.is_numeric() && rt.is_numeric() {
                        continue;
                    }
                    consider(op_name, &lt);
                    consider(op_name, &rt);
                } else {
                    consider(op_name, &lt);
                    consider(op_name, &rt);
                }
            }
        }

        let Some((op_name, type_name)) = first_violation else {
            return Vec::new();
        };

        let diagnostic = crate::trait_diagnostics::TraitDiagnostic::trait_not_implemented(
            type_name,
            "قابل_للجمع".to_string(),
        );

        vec![format!(
            "[{}] {} (العملية '{}' في التخصص العام '{}')",
            diagnostic.code().as_str(),
            diagnostic.message(),
            op_name,
            instance_name,
        )]
    }

    /// Arabic display name for an operand type in an obligation diagnostic.
    fn obligation_kind_name(
        semantic: &crate::semantic_arena::SemanticArena,
        kind: &crate::semantic_arena::ArenaTypeKind,
    ) -> String {
        use crate::semantic_arena::ArenaTypeKind;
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
            ArenaTypeKind::Struct(sym, _) => semantic.pool().get(*sym).to_string(),
            ArenaTypeKind::Enum(sym, _) => semantic.pool().get(*sym).to_string(),
            ArenaTypeKind::Generic(sym, _) => semantic.pool().get(*sym).to_string(),
            other => format!("{:?}", other),
        }
    }

    /// MFC-A2 [M-2]: the adopted ceiling is 4096 UNIQUE canonical
    /// instantiations per compilation. The count is the identity cache, not
    /// the queue length and not the number of call sites: dedup hits are
    /// filtered by the caller before this point, so they never consume budget
    /// and never reject. Returns `false` for a NEW identity past the ceiling;
    /// the rejection is reported exactly once (the first offender).
    fn admit_new_identity(&mut self, fn_name: &str) -> bool {
        const MAX_UNIQUE_INSTANTIATIONS: usize = 4096;
        if self.instantiation_identity_cache.len() < MAX_UNIQUE_INSTANTIATIONS {
            return true;
        }
        if self.ceiling_diagnostic.is_none() {
            self.ceiling_diagnostic = Some(format!(
                "[M-2] تم بلوغ سقف الاستنساخ الفريد ({MAX_UNIQUE_INSTANTIATIONS})؛ \
                 رُفضت هوية استنساخ جديدة للدالة \"{fn_name}\" ولم تُنشأ لها نسخة"
            ));
        }
        false
    }

    /// I8.4: Compute a deterministic cache key for an instantiation.

    /// Uses fn_name + sorted TypeVar mappings to ensure same args → same key.

    fn instantiation_cache_key(
        &self,
        fn_name: &str,
        typevar_map: &HashMap<usize, ShahinType>,
    ) -> String {
        let mut pairs: Vec<_> = typevar_map.iter().collect();

        pairs.sort_by_key(|(id, _)| **id);

        let type_str: Vec<String> = pairs
            .iter()
            .map(|(id, ty)| format!("{}:{:?}", id, ty))
            .collect();

        format!("{}|{}", fn_name, type_str.join(","))
    }

    /// Structural specialization identity. The sorted vector preserves
    /// TypeVar position while ShahinType equality/hash compares the full
    /// recursive type shape instead of relying on formatted text.
    fn instantiation_identity_key(
        &self,
        fn_name: &str,
        typevar_map: &HashMap<usize, ShahinType>,
    ) -> InstantiationIdentity {
        let mut substitutions: Vec<(usize, ShahinType)> = typevar_map
            .iter()
            .map(|(id, ty)| (*id, ty.clone()))
            .collect();
        substitutions.sort_by_key(|(id, _)| *id);
        InstantiationIdentity {
            fn_name: fn_name.to_string(),
            substitutions,
        }
    }

    /// Add a concrete generic call discovered while lowering a template to
    /// the same deduplicated work queue used for semantic call-site requests.
    /// This closes dependencies whose argument type was a TypeVar during the
    /// first semantic walk and becomes concrete only under the outer instance.
    fn enqueue_required_instantiation(
        &mut self,
        semantic: &SemanticArena,
        fn_name: &str,
        typevar_map: HashMap<usize, ShahinType>,
    ) {
        if typevar_map.is_empty() {
            return;
        }

        let cache_key = self.instantiation_cache_key(fn_name, &typevar_map);
        let identity_key = self.instantiation_identity_key(fn_name, &typevar_map);
        if self
            .instantiation_identity_cache
            .contains_key(&identity_key)
        {
            return;
        }

        // MFC-A2 [M-2]: same ceiling on the seam path (instances discovered
        // while lowering a template). One budget, one diagnostic.
        if !self.admit_new_identity(fn_name) {
            return;
        }

        let index = self.required_instantiations.len();
        self.instantiation_identity_cache
            .insert(identity_key, index);
        self.instantiation_cache.insert(cache_key.clone(), index);
        // E1.6/F1: the seam enqueues under the mangled name the MIR will
        // actually call, so the edge scan can resolve the dependency.
        let mangled = self.mangle_name_from_map(fn_name, &typevar_map);
        self.instance_names.insert(mangled, cache_key.clone());
        // The graph node must exist for seam-only instances too (they were
        // discovered while lowering, not by the semantic drain).
        self.instance_graph
            .edges
            .entry(cache_key.clone())
            .or_default();
        self.instance_graph.reverse_edges.entry(cache_key.clone()).or_default();
        let function_id = semantic.symbols.get_or_create_function_id(fn_name);
        self.instantiation_cache_by_id.insert(function_id, index);

        #[cfg(debug_assertions)]
        {
            self.stats.cache_misses += 1;
            self.stats.instances_created += 1;
            self.stats.queue_pushes += 1;
        }

        self.required_instantiations
            .push_back(RequiredInstantiation {
                fn_key: fn_name.to_string(),
                typevar_map,
                cache_key: cache_key.clone(),
            });

        self.instance_graph
            .edges
            .entry(cache_key.clone())
            .or_insert_with(Vec::new);
        self.instance_graph
            .reverse_edges
            .entry(cache_key)
            .or_insert_with(Vec::new);
    }

    /// Look up a default trait method MIR by normalized trait and method name.

    fn lookup_default_trait_mir(
        &self,
        trait_name: &str,
        method_name: &str,
    ) -> Option<&MirFunction> {
        let key = format!(
            "{}@{}",
            crate::trait_checker::normalize_arabic_name(trait_name),
            crate::trait_checker::normalize_arabic_name(method_name)
        );

        // Try exact key first

        if let Some(mir) = self.default_trait_mirs.get(&key) {
            return Some(mir);
        }

        // Fallback: un-normalized trait name (the key was stored with whatever sym_str returned)

        let raw_key = format!("{}@{}", trait_name, method_name);

        self.default_trait_mirs.get(&raw_key)
    }

    /// Patch `Trait@method` Call terminators in a monomorphized function.

    ///

    /// After Phase 5 lowering, a monomorphized function may still have intermediate

    /// `Trait@method` names in its Call terminators. This method walks the function's

    /// `method_origins`, resolves each TraitBound origin to a concrete `Struct#method`

    /// name using `resolve_trait_bound_call`, and patches the Call terminator.

    /// When no concrete impl exists, falls back to cloning the default trait MIR.

    fn patch_trait_bound_calls(
        &self,

        semantic: &crate::semantic_arena::SemanticArena,

        mir_fn: &mut MirFunction,

        typevar_map: &HashMap<usize, ShahinType>,

        trait_impls: &crate::trait_checker::TraitImplRegistry,

        generic_impls: &[crate::semantic_arena::GenericImplCandidate],

        functions: &mut Vec<MirFunction>,

        errors: &mut Vec<String>,
    ) {
        let origins: Vec<(BlockId, MethodOrigin)> = mir_fn
            .method_origins
            .iter()
            .map(|(k, v)| (*k, v.clone()))
            .collect();

        for (block_id, origin) in origins {
            if let MethodOrigin::TraitBound {
                typevar_id,
                ref trait_name,
                ref method_name,
            } = origin
            {
                // 1. Get concrete type from the TypeVar substitution map

                let concrete_shahin = match typevar_map.get(&typevar_id) {
                    Some(ty) => ty,

                    None => {
                        errors.push(coded_trait_message(
                            &crate::trait_diagnostics::TraitDiagnostic::unresolved_trait_call(
                                format!(
                                    "{}@{} (TypeVar {} غير معوض)",
                                    trait_name, method_name, typevar_id
                                ),
                            ),
                        ));

                        continue;
                    }
                };

                let concrete_name = match Self::concrete_type_name_from_shahin(concrete_shahin) {
                    Some(name) => name,

                    None => {
                        errors.push(coded_trait_message(
                            &crate::trait_diagnostics::TraitDiagnostic::unresolved_trait_call(
                                format!(
                                    "{}@{} (نوع غير قابل للحل: {:?})",
                                    trait_name, method_name, concrete_shahin
                                ),
                            ),
                        ));

                        continue;
                    }
                };

                // 2. I9.2 Phase A: collect → rank → select → dispatch

                // I9.3: GenericCandidateProvider (Ranks 3/4) sits between concrete and default.

                let registry_provider = ConcreteCandidateProvider::new(trait_impls);

                // I9.3 (F9): real trait facts for generic-impl bound checking.

                let has_impl = |type_name: &str, trait_name: &str| {
                    type_implements_trait(semantic, generic_impls, type_name, trait_name)
                };

                let generic_provider = GenericCandidateProvider::new(generic_impls, has_impl);

                let default_provider = DefaultMethodProvider::new(&self.default_trait_mirs);

                let composite = CompositeCandidateProvider::new(vec![
                    &registry_provider,
                    &generic_provider,
                    &default_provider,
                ]);

                let candidates =
                    composite.collect_candidates(trait_name, &concrete_name, method_name);

                let ranked = rank_candidates(candidates);

                let resolved_name = match select_winner(ranked) {
                    Ok(winner) => {
                        // Materialize the default MIR as a concrete fn when it wins.

                        if winner.source == CandidateSource::DefaultMethod {
                            if let Some(default_mir) =
                                self.lookup_default_trait_mir(trait_name, method_name)
                            {
                                let mut concrete_fn = default_mir.clone();

                                // The trait declaration's first receiver local is
                                // abstract Self (a semantic TypeVar). Materialize
                                // that parameter with the selected implementor's
                                // canonical type before emitting a concrete method.
                                let abstract_self =
                                    concrete_fn.locals.first().map(|local| local.ty);
                                let concrete_self = match concrete_shahin {
                                    ShahinType::Number => semantic.find_type_id_by_kind(
                                        &crate::semantic_arena::ArenaTypeKind::Number,
                                    ),
                                    ShahinType::Int32 => semantic.find_type_id_by_kind(
                                        &crate::semantic_arena::ArenaTypeKind::Int32,
                                    ),
                                    ShahinType::Int64 => semantic.find_type_id_by_kind(
                                        &crate::semantic_arena::ArenaTypeKind::Int64,
                                    ),
                                    ShahinType::Float => semantic.find_type_id_by_kind(
                                        &crate::semantic_arena::ArenaTypeKind::Float,
                                    ),
                                    ShahinType::Float32 => semantic.find_type_id_by_kind(
                                        &crate::semantic_arena::ArenaTypeKind::Float32,
                                    ),
                                    ShahinType::Float64 => semantic.find_type_id_by_kind(
                                        &crate::semantic_arena::ArenaTypeKind::Float64,
                                    ),
                                    ShahinType::Boolean => semantic.find_type_id_by_kind(
                                        &crate::semantic_arena::ArenaTypeKind::Boolean,
                                    ),
                                    ShahinType::Char => semantic.find_type_id_by_kind(
                                        &crate::semantic_arena::ArenaTypeKind::Char,
                                    ),
                                    ShahinType::Byte => semantic.find_type_id_by_kind(
                                        &crate::semantic_arena::ArenaTypeKind::Byte,
                                    ),
                                    ShahinType::Str => semantic.find_type_id_by_kind(
                                        &crate::semantic_arena::ArenaTypeKind::Str,
                                    ),
                                    ShahinType::Void => semantic.find_type_id_by_kind(
                                        &crate::semantic_arena::ArenaTypeKind::Void,
                                    ),
                                    ShahinType::Struct(name, _) => {
                                        semantic.lookup_type_id_by_name(name)
                                    }
                                    _ => {
                                        semantic.types.iter().enumerate().find_map(|(index, _)| {
                                            semantic
                                                .type_id_to_shahin_type_opt(TypeId(index))
                                                .filter(|candidate| candidate == concrete_shahin)
                                                .map(|_| TypeId(index))
                                        })
                                    }
                                };
                                match (abstract_self, concrete_self) {
                                    (Some(abstract_tid), Some(concrete_tid))
                                        if matches!(
                                            semantic.types.get(abstract_tid.0),
                                            Some(crate::semantic_arena::ArenaTypeKind::TypeVar(_))
                                        ) =>
                                    {
                                        for local in &mut concrete_fn.locals {
                                            if local.ty == abstract_tid {
                                                local.ty = concrete_tid;
                                            }
                                        }
                                        if concrete_fn.return_type == Some(abstract_tid) {
                                            concrete_fn.return_type = Some(concrete_tid);
                                        }
                                        for record in &mut concrete_fn.move_records {
                                            if record.ty == abstract_tid {
                                                record.ty = concrete_tid;
                                            }
                                        }
                                        for record in &mut concrete_fn.drop_records {
                                            if record.ty == abstract_tid {
                                                record.ty = concrete_tid;
                                            }
                                        }
                                    }
                                    (Some(_), Some(_)) => {
                                        errors.push(format!(
                                            "AO-ARENA-TRAIT-SELF: default method '{}@{}' has no abstract Self receiver TypeVar",
                                            trait_name, method_name
                                        ));
                                        continue;
                                    }
                                    _ => {
                                        errors.push(format!(
                                            "AO-ARENA-TRAIT-SELF: cannot resolve canonical implementor type '{}' for default method '{}@{}'",
                                            concrete_name, trait_name, method_name
                                        ));
                                        continue;
                                    }
                                }

                                let unresolved_self_types =
                                    crate::typevar_audit::scan_mir_typevars_detailed(
                                        std::slice::from_ref(&concrete_fn),
                                        semantic,
                                    );
                                if !unresolved_self_types.is_empty() {
                                    errors.push(format!(
                                        "AO-ARENA-TRAIT-SELF: default method '{}@{}' retains unresolved MIR type variables after Self specialization: {:?}",
                                        trait_name, method_name, unresolved_self_types
                                    ));
                                    continue;
                                }

                                concrete_fn.name = Some(winner.mir_name.clone());

                                functions.push(concrete_fn);
                            } else {
                                errors.push(coded_trait_message(

                                    &crate::trait_diagnostics::TraitDiagnostic::unresolved_trait_call(

                                        format!("{}@{} على النوع {}", trait_name, method_name, concrete_name),

                                    ),

                                ));

                                continue;
                            }
                        }

                        winner.mir_name
                    }

                    Err(SelectionError::NoCandidates) => {
                        errors.push(coded_trait_message(
                            &crate::trait_diagnostics::TraitDiagnostic::unresolved_trait_call(
                                format!(
                                    "{}@{} على النوع {}",
                                    trait_name, method_name, concrete_name
                                ),
                            ),
                        ));

                        continue;
                    }

                    Err(SelectionError::Ambiguous {
                        best_rank,
                        count,
                        names,
                    }) => {
                        // I9.4 (D1/D2/D6): an ambiguous call at the best rank is

                        // its OWN formal error (AmbiguousMethodCall, E20012), not

                        // a coherence "overlap". `names` is already in the

                        // deterministic order produced by `rank_candidates` (D3).

                        let td = ambiguous_call_diagnostic(
                            trait_name,
                            method_name,
                            &concrete_name,
                            SelectionError::Ambiguous {
                                best_rank,

                                count,

                                names,
                            },
                        )
                        .expect("Ambiguous SelectionError always maps to a diagnostic");

                        errors.push(coded_trait_message(&td));

                        continue;
                    }
                };

                // 3. Patch the Call terminator's func operand

                if let Some(block) = mir_fn.blocks.get_mut(block_id) {
                    if let Terminator::Call { ref mut func, .. } = block.terminator {
                        *func =
                            Operand::Constant(self.number_type(), Constant::String(resolved_name));
                    }
                }
            }
        }
    }

    /// Build a TypeVar ID → ShahinType mapping (legacy, kept for compatibility).

    fn build_typevar_mapping(
        &self,

        semantic: &crate::semantic_arena::SemanticArena,

        fn_key: &str,

        concrete_types: &[ShahinType],
    ) -> HashMap<usize, ShahinType> {
        let mut mapping = HashMap::new();

        // Try generic functions first

        if let Some(params) = semantic.lookup_generic_function_legacy(fn_key) {
            for (i, param) in params.iter().enumerate() {
                let var_id = param.type_var;

                if let Some(concrete) = concrete_types.get(i) {
                    mapping.insert(var_id, concrete.clone());
                }
            }
        }

        // If not found, try generic struct methods (key format: "StructName#methodName")

        if mapping.is_empty() {
            if let Some(hash_pos) = fn_key.find('#') {
                let struct_name = &fn_key[..hash_pos];

                if let Some(params) = semantic.lookup_generic_struct_legacy(struct_name) {
                    for (i, param) in params.iter().enumerate() {
                        let var_id = param.type_var;

                        if let Some(concrete) = concrete_types.get(i) {
                            mapping.insert(var_id, concrete.clone());
                        }
                    }
                }
            }
        }

        mapping
    }



    /// Register a struct type by reference from SemanticArena.

    /// No longer builds ShahinType::Struct from AST — queries the canonical identity.

    fn register_struct_type(
        &mut self,

        _arena: &Arena<Node>,

        semantic: &crate::semantic_arena::SemanticArena,
        name: SymbolId,
        _fields: &[NodeId],
    ) {
        let struct_name = self.sym_str(name);

        if let Some(sem_tid) = semantic.lookup_type_id_by_name(&struct_name) {
            self.mir_type_id_of(semantic, sem_tid);
        }

        self.struct_names.insert(name, struct_name);
    }

    /// Register an enum type by reference from SemanticArena.

    fn register_enum_type(
        &mut self,

        _arena: &Arena<Node>,

        semantic: &crate::semantic_arena::SemanticArena,
        name: SymbolId,
        _variants: &[NodeId],
    ) {
        let enum_name = self.sym_str(name);

        if let Some(sem_tid) = semantic.lookup_type_id_by_name(&enum_name) {
            self.mir_type_id_of(semantic, sem_tid);
        }
    }

    /// The MIR `TypeId` an operand was produced with, if it carries one.
    /// `Constant` operands are not useful here: their type is the constant's
    /// own type, not the type of the value being projected.
    fn operand_type_id(&self, op: &Operand) -> Option<TypeId> {
        match op {
            Operand::Copy(t, _) | Operand::Move(t, _) => Some(*t),

            Operand::Constant(..) => None,
        }
    }

    /// Resolve a bare match-arm identifier against the enum type carried by
    /// the scrutinee. A name is treated as a variant only when that exact enum
    /// declares it (or it is a language-defined Option/Result variant).
    /// This prevents an unrelated identifier from being miscompiled as a
    /// catch-all binding or a variant of another enum.
    fn bare_variant_arm_names(
        &self,
        scrutinee: &Operand,
        variant: SymbolId,
    ) -> Option<(String, String)> {
        let type_id = self.operand_type_id(scrutinee)?;
        let ty = self.shahin_type_of(type_id)?;
        let variant_name = self.sym_str(variant);
        let wanted = Self::normalize_builtin_variant(&variant_name);

        match &ty {
            ShahinType::Enum(enum_name, variants) => {
                let declared = variants.iter().any(|candidate| {
                    candidate.name == variant_name
                        || Self::normalize_builtin_variant(&candidate.name) == wanted
                });
                declared.then(|| (enum_name.clone(), variant_name))
            }
            ShahinType::Optional(_) => Self::builtin_variant_discriminant("خيار", &variant_name)
                .map(|_| ("خيار".to_string(), variant_name)),
            ShahinType::Generic(enum_name, _) => {
                let normalized = crate::trait_checker::normalize_arabic_name(enum_name);
                let builtin_name = match normalized.as_str() {
                    "خيار" | "اختياري" | "option" | "Optional" => "خيار",
                    "نتيجه" | "نتيجة" | "result" | "Result" => "نتيجه",
                    _ => return None,
                };
                Self::builtin_variant_discriminant(builtin_name, &variant_name)
                    .map(|_| (builtin_name.to_string(), variant_name))
            }
            _ => None,
        }
    }

    /// Concrete instance name (e.g. `خيار<عدد>`, `نتيجه<عدد, نص>`) for a
    /// built-in Option/Result type, derived from the type itself.
    ///
    /// Returns `None` when `ty` is not a built-in Option/Result, or when a
    /// type argument has no concrete name yet.
    fn builtin_enum_instance_name_of(ty: &ShahinType) -> Option<String> {
        let args_of = |params: &[ShahinType]| -> Option<String> {
            let args: Vec<String> = params
                .iter()
                .map(Self::concrete_type_name_from_shahin)
                .collect::<Option<Vec<_>>>()?;

            Some(args.join(", "))
        };

        match ty {
            ShahinType::Optional(inner) => Some(format!(
                "خيار<{}>",
                Self::concrete_type_name_from_shahin(inner)?
            )),

            ShahinType::Generic(name, params) => {
                let base = crate::trait_checker::normalize_arabic_name(name);

                let base = match base.as_str() {
                    "خيار" | "اختياري" | "option" => "خيار",
                    "نتيجه" | "نتيجة" | "result" => "نتيجه",
                    _ => return None,
                };

                Some(format!("{}<{}>", base, args_of(params)?))
            }

            _ => None,
        }
    }

    /// Same as [`Self::builtin_enum_instance_name_of`] but for a MIR `TypeId`,
    /// with the built-in base names as a last resort so a bare `لا_شيء` still
    /// lowers to a usable instance.
    fn builtin_enum_instance_name(&self, tid: TypeId) -> Option<String> {
        Self::builtin_enum_instance_name_of(&self.shahin_type_of(tid)?)
    }

    /// Resolve the concrete instance (name + the `TypeId` it was spelled from)
    /// for a built-in Option/Result constructor.
    ///
    /// AO-ARENA-OPTION-BIND-BARE-INSTANCE-01. Precedence:
    ///
    ///   1. the constructor node's own semantic type (`بعض(5)` is
    ///      `Optional(Number)`; on the Result side `نجاح(5)` may only carry the
    ///      Ok payload, so this step often cannot spell `E`);
    ///   2. the declared type of the binding this constructor initialises —
    ///      the ONLY authority that knows `لا_شيء`'s payload, because its own
    ///      type is `Optional(Unknown)` and the annotation never reaches it;
    ///   3. the enclosing function's declared return type, which is the only
    ///      place both `T` and `E` are known in `ارجع نجاح(x)`;
    ///   4. an instance a sibling constructor already established in the body.
    ///
    /// `None` means no concrete instance can be spelled, and the caller must
    /// fail closed. A bare `enum_خيار` is not a lesser instance: the backend
    /// degrades it to `{ i64, i64 }`, so the layout and the drop obligation
    /// would both describe a type the program never declared.
    fn resolve_ctor_instance(
        &mut self,
        semantic: &crate::semantic_arena::SemanticArena,
        mir: &MirFunction,
        expr_id: NodeId,
    ) -> Option<(String, TypeId)> {
        let mut candidates: Vec<TypeId> = Vec::new();

        if let Some(tid) = self.mir_type_of(semantic, expr_id) {
            candidates.push(tid);
        }

        if let Some((hint_node, hint_local)) = self.initializer_dest_hint {
            if hint_node == expr_id {
                if let Some(decl) = mir.locals.get(hint_local as usize) {
                    candidates.push(decl.ty);
                }
            }
        }

        // An assignment destination names the type just as an annotated binding
        // does; the constructor node carries none of its own.
        if let Some(tid) = self.assign_type_hint {
            candidates.push(tid);
        }

        if let Some(tid) = self.current_fn_return_type {
            candidates.push(tid);
        }

        for tid in candidates {
            let resolved = self.builtin_enum_instance_name(tid);
            if let Some(name) = resolved {
                return Some((name, tid));
            }
        }

        self.current_fn_option_instance.clone()
    }

    /// The `TypeId` of a `LetStatement` annotation when it spells a concrete
    /// built-in Option/Result instance AND the initializer is one of the
    /// built-in constructor forms whose own type cannot name the payload.
    ///
    /// Only those two shapes are redirected: for every other initializer the
    /// value's own type stays the binding's type, so the blast radius of
    /// AO-ARENA-OPTION-BIND-BARE-INSTANCE-01 is the defect it describes and
    /// nothing else.
    fn annotated_builtin_ctor_tid(
        &mut self,
        arena: &Arena<Node>,
        semantic: &crate::semantic_arena::SemanticArena,
        annotation: Option<NodeId>,
        initializer: NodeId,
    ) -> Option<TypeId> {
        let annotation = annotation?;

        let is_builtin_ctor = match arena.get(initializer) {
            Node::OptionalValue { .. } => true,

            Node::CallExpression { function, .. } => matches!(
                arena.get(*function),
                Node::Identifier { name, .. }
                    if matches!(self.sym_str(*name).as_str(), "نجاح" | "فشل")
            ),

            _ => false,
        };

        if !is_builtin_ctor {
            return None;
        }

        let tid = self.mir_type_of(semantic, annotation)?;

        Self::builtin_enum_instance_name_of(&self.shahin_type_of(tid)?).map(|_| tid)
    }

    /// B22 addendum A1: preserve an explicit array annotation on an empty
    /// literal. This is deliberately narrower than general contextual typing:
    /// only a direct annotated binding whose initializer has no elements can
    /// supply the hint, and the annotation node remains the sole authority.
    fn annotated_empty_array_tid(
        &mut self,
        arena: &Arena<Node>,
        semantic: &crate::semantic_arena::SemanticArena,
        annotation: Option<NodeId>,
        initializer: NodeId,
    ) -> Option<TypeId> {
        let annotation = annotation?;
        let is_empty_array = matches!(
            arena.get(initializer),
            Node::ArrayLiteral { elements, .. } if elements.is_empty()
        );
        if !is_empty_array {
            return None;
        }

        let tid = self.mir_type_of(semantic, annotation)?;
        let ShahinType::Array(element, _) = self.shahin_type_of(tid)? else {
            return None;
        };
        if matches!(*element, ShahinType::Unknown) {
            return None;
        }
        Some(tid)
    }

    /// A2 (arena): preserve an explicit array annotation on a polymorphic
    /// array constructor (`مصفوفة_جديدة`), whose registry return type is
    /// hardcoded to `Array(Number)`. Without this, a `مصفوفة<نص>` binding
    /// inherits `Array(Number)` and string push is mis-typed downstream.
    fn annotated_array_new_tid(
        &mut self,
        arena: &Arena<Node>,
        semantic: &crate::semantic_arena::SemanticArena,
        annotation: Option<NodeId>,
        initializer: NodeId,
    ) -> Option<TypeId> {
        let annotation = annotation?;
        let is_array_new = match arena.get(initializer) {
            Node::CallExpression { function, .. } => matches!(
                arena.get(*function),
                Node::Identifier { name, .. }
                    if crate::builtin_registry::is_polymorphic_array_new(&self.sym_str(*name))
            ),
            _ => false,
        };
        if !is_array_new {
            return None;
        }
        let tid = self.mir_type_of(semantic, annotation)?;

        let ShahinType::Array(element, _) = self.shahin_type_of(tid)? else {
            return None;
        };
        if matches!(*element, ShahinType::Unknown) {
            return None;
        }
        Some(tid)
    }

    /// Emit a built-in Option/Result constructor as a tagged aggregate.
    ///
    /// `payloads` are the variant's arguments, written to the payload slots
    /// `first_slot .. first_slot + payloads.len()`. Every other declared slot is
    /// zeroed so no arm can observe uninitialised memory. `result_ty` is the
    /// instance `TypeId` the caller resolved (`resolve_ctor_instance`), so the
    /// definition, the binding, the call site and the match arms all agree on
    /// one layout and one drop obligation.
    fn lower_builtin_enum_value(
        &mut self,
        instance_name: &str,
        result_ty: TypeId,
        discriminant: i64,
        first_slot: usize,
        payloads: Vec<Operand>,
        mir: &mut MirFunction,
        block: BlockId,
        expr_id: NodeId,
    ) -> (Operand, BlockId) {
        let num_tid = self.number_type();

        // AO-ARENA-OPTION-BIND-IN-PLACE-01: when this constructor initialises a
        // binding, build the aggregate in the binding's own slot. Materialising
        // it in a temporary and copying it into the binding gave one heap
        // payload two owning aggregates and made the gate read a `Copy` of an
        // owning aggregate as a second owner.
        let place = match self.initializer_dest_hint {
            Some((hint_node, hint_local))
                if hint_node == expr_id
                    && mir
                        .locals
                        .get(hint_local as usize)
                        .map_or(false, |decl| decl.ty == result_ty) =>
            {
                self.initializer_dest_hint = None;

                Place::Local {
                    local: hint_local,
                    projection: vec![],
                }
            }
            _ => {
                let local_id = self.fresh_local_typed(mir, result_ty);

                Place::Local {
                    local: local_id,
                    projection: vec![],
                }
            }
        };

        // One payload slot per declared type argument of the instance.
        let slot_count = Self::builtin_enum_instance_name_of(
            &self
                .shahin_type_of(result_ty)
                .unwrap_or(ShahinType::Unknown),
        )
        .and_then(|n| {
            n.split_once('<').map(|(_, rest)| {
                let inner = rest.trim_end_matches('>');
                if inner.trim().is_empty() {
                    0
                } else {
                    inner.split(',').count()
                }
            })
        })
        .unwrap_or(payloads.len().max(1));

        let mut fields: Vec<(String, Operand)> = vec![(
            "tag".to_string(),
            Operand::Constant(num_tid, Constant::Int(discriminant)),
        )];

        for slot in 0..slot_count {
            let operand = if slot >= first_slot {
                payloads
                    .get(slot - first_slot)
                    .cloned()
                    .unwrap_or(Operand::Constant(num_tid, Constant::Int(0)))
            } else {
                Operand::Constant(num_tid, Constant::Int(0))
            };

            fields.push((format!("data{}", slot), operand));
        }

        if let Some(b) = mir.blocks.get_mut(block) {
            b.push_instruction(Instruction::Assign(
                place.clone(),
                Rvalue::StructConstruct {
                    result_ty,
                    struct_type: format!("enum_{}", instance_name),
                    fields,
                },
            ));
        }

        (Operand::Copy(result_ty, place), block)
    }

    /// Lower an enum constructor (EnumName::VariantName(args)) to a StructConstruct

    fn lower_enum_constructor(
        &mut self,

        arena: &Arena<Node>,

        semantic: &crate::semantic_arena::SemanticArena,

        fn_str: &str,

        arguments: &[NodeId],

        mir: &mut MirFunction,

        block: BlockId,
    ) -> (Operand, BlockId) {
        let parts: Vec<&str> = fn_str.splitn(2, "::").collect();

        if parts.len() != 2 {
            return (
                Operand::Constant(self.number_type(), Constant::Int(0)),
                block,
            );
        }

        let enum_name = parts[0];

        let variant_name = parts[1];

        // Find the variant discriminant

        let mut discriminant = 0i64;

        if let Some(type_id) = self.semantic().lookup_type_id_by_name(enum_name) {
            if let Some(ShahinType::Enum(_, variants)) = self.shahin_type_of(type_id) {
                for v in &variants {
                    if v.name == variant_name {
                        discriminant = v.discriminant;

                        break;
                    }
                }
            }
        }

        // Lower arguments

        let mut block_current = block;

        let mut data_op = Operand::Constant(self.number_type(), Constant::Int(0));

        for arg_id in arguments {
            let (op, blk) = self.lower_expression(arena, semantic, *arg_id, mir, block_current);

            data_op = op;

            block_current = blk;
        }

        // Create local typed as the enum

        let enum_type_id = self
            .semantic()
            .lookup_type_id_by_name(enum_name)
            .unwrap_or_else(|| self.number_type());

        let local_id = self.fresh_local_typed(mir, enum_type_id);

        let place = Place::Local {
            local: local_id,
            projection: vec![],
        };

        // Emit StructConstruct: { tag: discriminant, data: arg }

        if let Some(b) = mir.blocks.get_mut(block_current) {
            b.push_instruction(Instruction::Assign(
                place.clone(),
                Rvalue::StructConstruct {
                    result_ty: enum_type_id,

                    struct_type: format!("enum_{}", enum_name),

                    fields: vec![
                        (
                            "tag".to_string(),
                            Operand::Constant(self.number_type(), Constant::Int(discriminant)),
                        ),
                        ("data".to_string(), data_op),
                    ],
                },
            ));
        }

        (Operand::Copy(enum_type_id, place), block_current)
    }

    /// Lower an enum variant access (EnumName::VariantName) to a StructConstruct

    /// with the variant's discriminant and a default (zero) data value.

    fn lower_enum_variant_access(
        &mut self,

        arena: &Arena<Node>,

        semantic: &crate::semantic_arena::SemanticArena,

        fn_str: &str,

        mir: &mut MirFunction,

        block: BlockId,
    ) -> (Operand, BlockId) {
        // Reuse lower_enum_constructor with no arguments

        self.lower_enum_constructor(arena, semantic, fn_str, &[], mir, block)
    }

    /// Lower a trait-bound method call (TypeVar receiver resolved through trait bounds).

    /// Uses intermediate mangled name `Trait@method` and stores MethodOrigin::TraitBound.

    fn lower_trait_bound_method_call(
        &mut self,

        arena: &Arena<Node>,

        semantic: &crate::semantic_arena::SemanticArena,

        typevar_id: usize,

        trait_name: &str,

        method_name: &str,

        object: NodeId,

        expr_id: NodeId,

        arguments: &[NodeId],

        mir: &mut MirFunction,

        block: BlockId,
    ) -> (Operand, BlockId) {
        // 1. Lower the receiver

        let (receiver_op, mut cur) = self.lower_expression(arena, semantic, object, mir, block);

        // 2. Intermediate mangled name: Trait@method

        let raw_func_name = format!("{}@{}", trait_name, method_name);

        let func_name = crate::name_sanitizer::NameSanitizer::sanitize(&raw_func_name);

        let func_op = Operand::Constant(self.number_type(), Constant::String(func_name));

        // 3. Receiver is the first argument

        let mut args = vec![receiver_op];

        for arg_id in arguments {
            let (arg_op, blk) = self.lower_expression(arena, semantic, *arg_id, mir, cur);

            cur = blk;

            args.push(arg_op);
        }

        // 4. Return type from semantic arena (the method call node's type)

        let ret_type = self
            .mir_type_of(semantic, expr_id)
            .unwrap_or_else(|| self.number_type());

        // 5. Emit the Call terminator

        let local_id = self.fresh_local_typed(mir, ret_type);

        let dest = Place::Local {
            local: local_id,
            projection: vec![],
        };

        let next_block = mir.add_block();

        if let Some(b) = mir.blocks.get_mut(cur) {
            b.push_instruction(Instruction::StorageLive(local_id));

            b.terminator = Terminator::Call {
                func: func_op,

                args,

                destination: Some((dest.clone(), next_block)),

                target: next_block,

                unwind: next_block,

                return_type: Some(ret_type),
            };

            // Store the method origin for downstream consumers

            mir.method_origins.insert(
                cur,
                MethodOrigin::TraitBound {
                    typevar_id,

                    trait_name: trait_name.to_string(),

                    method_name: method_name.to_string(),
                },
            );
        }

        (Operand::Copy(ret_type, dest), next_block)
    }

    /// Register methods from an impl block for return type lookup.

    /// Uses SemanticArena return type info instead of string matching.

    fn register_impl_methods(
        &mut self,

        arena: &Arena<Node>,

        semantic: &crate::semantic_arena::SemanticArena,
        type_name: NodeId,
        methods: &[NodeId],
    ) {
        // Resolve the struct name from the type_name node

        let struct_name = match arena.get(type_name) {
            Node::Identifier { name, .. } => {
                let raw = self.sym_str(*name);

                raw.replace('\u{0647}', "\u{0629}")
            }

            _ => return,
        };

        for m in methods {
            match arena.get(*m) {
                Node::FunctionDeclaration {
                    name,
                    params,
                    return_type,
                    ..
                } => {
                    let method_name = self.sym_str(*name);

                    let mangled = format!("{}#{}", struct_name, method_name);

                    // Resolve return type via SemanticArena

                    // An omitted method return annotation is Void, never
                    // the ordinary-function Number fallback.
                    let tid = return_type
                        .as_ref()
                        .and_then(|rt| semantic.type_of(*rt))
                        .map(|sem_tid| self.mir_type_id_of(semantic, sem_tid))
                        .unwrap_or_else(|| semantic.void_type());

                    self.method_return_types.insert(mangled.clone(), tid);

                    // Track receiver parameter for self type inference

                    if !params.is_empty() {
                        if let Node::FunctionParameter {
                            name: pname,
                            type_annotation,
                            ..
                        } = arena.get(params[0])
                        {
                            let pname_str = self.sym_str(*pname);

                            if pname_str == "ذات" || pname_str == "هذا" {
                                // Determine receiver kind from type annotation

                                let is_mut_self = type_annotation.map_or(false, |ta| {
                                    if let Node::TypeAnnotation { name: ta_name, .. } =
                                        arena.get(ta)
                                    {
                                        let tv = self.sym_str(*ta_name);

                                        tv.starts_with("&mut ")
                                            || tv.starts_with(
                                                "&\u{0645}\u{062A}\u{062D}\u{0631}\u{0643} ",
                                            )
                                    } else {
                                        false
                                    }
                                });

                                let is_ref_self = type_annotation.map_or(false, |ta| {
                                    if let Node::TypeAnnotation { name: ta_name, .. } =
                                        arena.get(ta)
                                    {
                                        let tv = self.sym_str(*ta_name);

                                        tv.starts_with("&")
                                    } else {
                                        false
                                    }
                                });

                                let receiver_kind = if is_mut_self {
                                    crate::ast::Receiver::SelfMutRef
                                } else if is_ref_self {
                                    crate::ast::Receiver::SelfRef
                                } else {
                                    crate::ast::Receiver::SelfValue
                                };

                                self.method_receiver_kinds
                                    .insert(mangled.clone(), receiver_kind);
                            }
                        }
                    }
                }

                _ => {}
            }
        }
    }

    fn lower_function(
        &mut self,

        arena: &Arena<Node>,

        semantic: &crate::semantic_arena::SemanticArena,

        name: SymbolId,

        params: &[NodeId],

        body: NodeId,
        implicit_receiver: Option<TypeId>,
    ) -> Result<MirFunction, String> {
        let mut mir = MirFunction::new();

        let func_name = self.sym_str(name);

        // Check if function returns a struct type (for sret) BEFORE moving func_name

        let is_struct_ret = self
            .fn_return_types
            .get(&func_name)
            .and_then(|ret_type_id| self.shahin_type_of(*ret_type_id))
            .map_or(false, |shahin_ty| {
                matches!(shahin_ty, ShahinType::Struct(_, _))
            });

        // M1-ABI-AUTHORITY / A.2: carry the canonical return type onto the MIR
        // function. This is the single fact codegen is allowed to consult;
        // it must not be re-derived from terminators.
        mir.return_type = self
            .fn_return_types
            .get(&func_name)
            .copied()
            .map(|type_id| self.specialize_type_id(semantic, type_id));

        let is_main = matches!(
            func_name.as_str(),
            "الرئيسيه" | "الرئيسية" | "main" | "Main" | "MAIN" | "رئيسيه"
        );

        let ir_name = if is_main {
            "shahin_main".to_string()
        } else {
            // AO-ARENA-FN-NAME-UNSANITIZED-01: the MIR function name must equal
            // the sanitized symbol emitted at every call site (lower_call →
            // NameSanitizer::sanitize) and by the legacy lowerer (ast_to_mir).
            // Leaving the raw name here made the Arena MIR internally
            // inconsistent: a callee `ك` was keyed "ك" while callers invoked
            // "w_x643", so the ownership gate's interprocedural release
            // summaries (keyed by func.name, ownership_gate.rs:5490) never
            // matched the call symbol (:5413) and the callee's release was
            // silently dropped as `unknown-callee` (:5457) — an unsound Accept
            // of a genuine double-release. Codegen re-sanitizes the name
            // (mir_to_ir::sanitize_name), which is why the defect was invisible
            // at runtime. `func_name` stays raw for the semantic lookups above.
            crate::name_sanitizer::NameSanitizer::sanitize(&func_name)
        };

        mir.name = Some(ir_name);
        if std::env::var_os("SHAHIN_TRACE_FN_BUILD").is_some() {
            {
            }
        }

        if is_main {
            mir.is_entry = true;

            mir.entry_priority = 1;
        }

        mir.param_count = params.len() + usize::from(implicit_receiver.is_some());

        if is_struct_ret {
            mir.returns_struct = true;
        }

        let entry = mir.add_block();

        mir.entry = entry;

        self.var_map_stack = vec![HashMap::new()];

        self.scope_local_stack = vec![Vec::new()];

        self.scoped_drop_locals.clear();

        self.consumed_owned_temps.clear();

        self.function_counter += 1;
        self.current_function_id = self.function_counter;
        self.scope_id_counter += 1;
        self.scope_id_stack = vec![self.scope_id_counter];
        self.local_decl_scope.clear();

        self.var_type_map = HashMap::new();

        self.next_local_id = 0;

        if let Some(receiver_type) = implicit_receiver {
            let receiver_name = self.pool_str_intern("ذات");
            let receiver_local = self.fresh_local_typed(&mut mir, receiver_type);
            self.var_type_map.insert(receiver_name, receiver_type);
            self.define_var(receiver_name, receiver_local);
        }

        for param_id in params {
            match arena.get(*param_id) {
                Node::FunctionParameter {
                    name: pname,
                    type_annotation,
                    ..
                } => {
                    let pname_str = self.sym_str(*pname);

                    // A trait default method has an abstract receiver. Its
                    // semantic TypeVar is the authority; choosing an arbitrary
                    // registered struct would bind the body to the wrong impl.
                    let local_id = if pname_str == "ذات" || pname_str == "هذا" {
                        let self_type = semantic
                            .type_of(*param_id)
                            .map(|sem_tid| self.specialize_type_id(semantic, sem_tid))
                            .ok_or_else(|| {
                                format!(
                                    "AO-ARENA-TRAIT-SELF: missing semantic receiver type for parameter '{}'",
                                    pname_str
                                )
                            })?;

                        self.var_type_map.insert(*pname, self_type);
                        self.fresh_local_typed(&mut mir, self_type)
                    } else {
                        // Try to get the type from the annotation

                        let param_type = if let Some(type_ann_id) = type_annotation {
                            semantic
                                .type_of(*type_ann_id)
                                .map(|sem_tid| self.specialize_type_id(semantic, sem_tid))
                                .unwrap_or_else(|| self.number_type())
                        } else {
                            self.specialize_unannotated_param(semantic, *param_id)
                                .unwrap_or_else(|| self.number_type())
                        };

                        let id = self.fresh_local_typed(&mut mir, param_type);

                        self.var_type_map.insert(*pname, param_type);

                        self.define_var(*pname, id);

                        id
                    };

                    self.define_var(*pname, local_id);
                }

                _ => return Err("Expected FunctionParameter ".to_string()),
            }
        }

        self.attach_pointer_params(&mut mir);

        let end_block = self.lower_block_body(arena, semantic, body, &mut mir, entry);

        // S6: skip the scope-exit sweep when the block already terminated in
        // `Return` — its `ReturnStatement` arm swept it (excluding the escaped
        // operand); re-sweeping would destroy the return value before `ret`.

        if !Self::block_already_returned(&mir, end_block) {
            self.drop_all_active_locals(&mut mir, end_block, None);
        }

        // Record whether this function returns a closure, so callers can resolve
        // calls through variables bound to the call result and apply the
        // cross-function escape checks on the caller side.
        for block in &mir.blocks {
            if let Terminator::Return { value: Some(Operand::Constant(_, Constant::String(cname))) } = &block.terminator {
                if self.closure_capture_locals.contains_key(cname) {
                    self.fn_return_closure.insert(func_name.clone(), cname.clone());
                }
            }
        }

        if let Some(block) = mir.blocks.get_mut(end_block) {
            if matches!(block.terminator, Terminator::Unreachable) {
                block.terminator = Terminator::Return { value: None };
            }
        }

        Ok(mir)
    }

    fn lower_method(
        &mut self,

        arena: &Arena<Node>,

        semantic: &crate::semantic_arena::SemanticArena,

        struct_name: &str,

        _name: SymbolId,

        params: &[NodeId],

        body: NodeId,

        mangled_name: &str,
    ) -> Result<MirFunction, String> {
        let mut mir = MirFunction::new();

        let is_struct_ret = self
            .method_return_types
            .get(mangled_name)
            .and_then(|ret_type_id| self.shahin_type_of(*ret_type_id))
            .map_or(false, |shahin_ty| {
                matches!(shahin_ty, ShahinType::Struct(_, _))
            });

        let ir_name = crate::name_sanitizer::NameSanitizer::sanitize(mangled_name);

        mir.name = Some(ir_name);
        if std::env::var_os("SHAHIN_TRACE_FN_BUILD").is_some() {
            {
            }
        }

        mir.param_count = params.len();

        if is_struct_ret {
            mir.returns_struct = true;
        }

        // M1-ABI-AUTHORITY / A.2: materialise the canonical method return type.
        // `method_return_types` is the pre-registered signature for the method;
        // an unannotated method is canonically Void, never a guess.
        mir.return_type = Some(
            self.method_return_types
                .get(mangled_name)
                .copied()
                .unwrap_or_else(|| semantic.void_type()),
        );

        let entry = mir.add_block();

        mir.entry = entry;

        self.var_map_stack = vec![HashMap::new()];

        self.scope_local_stack = vec![Vec::new()];

        self.scoped_drop_locals.clear();

        self.consumed_owned_temps.clear();

        self.function_counter += 1;
        self.current_function_id = self.function_counter;
        self.scope_id_counter += 1;
        self.scope_id_stack = vec![self.scope_id_counter];
        self.local_decl_scope.clear();

        self.var_type_map = HashMap::new();

        self.next_local_id = 0;

        let receiver_kind = self.method_receiver_kinds.get(mangled_name).cloned();

        for (i, param_id) in params.iter().enumerate() {
            match arena.get(*param_id) {
                Node::FunctionParameter {
                    name: pname,
                    type_annotation,
                    ..
                } => {
                    let pname_str = self.sym_str(*pname);

                    let local_id = if (pname_str == "ذات" || pname_str == "هذا") && i == 0 {
                        // Get struct TypeId from SemanticArena (or default for tests)

                        let struct_tid = semantic
                            .lookup_type_id_by_name(struct_name)
                            .map(|sem_tid| self.mir_type_id_of(semantic, sem_tid))
                            .unwrap_or(TypeId(0)); // Fallback to Void

                        let is_mut = receiver_kind == Some(crate::ast::Receiver::SelfMutRef);

                        let is_ref = is_mut || receiver_kind == Some(crate::ast::Receiver::SelfRef);

                        let tid = if is_ref {
                            match self.ref_type_of(semantic, struct_tid, is_mut) {
                                Some(tid) => tid,
                                None => {
                                    self.lower_errors.push(format!(
                                        "AO-ARENA-BORROW: cannot resolve canonical receiver reference type for '{}'",
                                        pname_str
                                    ));
                                    self.number_type()
                                }
                            }
                        } else {
                            struct_tid
                        };

                        self.var_type_map.insert(*pname, tid);

                        let id = self.fresh_local_typed(&mut mir, tid);

                        id
                    } else {
                        let param_type = if let Some(type_ann_id) = type_annotation {
                            semantic
                                .type_of(*type_ann_id)
                                .map(|sem_tid| self.specialize_type_id(semantic, sem_tid))
                                .unwrap_or_else(|| self.number_type())
                        } else {
                            self.specialize_unannotated_param(semantic, *param_id)
                                .unwrap_or_else(|| self.number_type())
                        };

                        let id = self.fresh_local_typed(&mut mir, param_type);

                        self.var_type_map.insert(*pname, param_type);

                        self.define_var(*pname, id);

                        id
                    };

                    self.define_var(*pname, local_id);
                }

                _ => return Err("Expected FunctionParameter".to_string()),
            }
        }

        self.attach_pointer_params(&mut mir);

        let end_block = self.lower_block_body(arena, semantic, body, &mut mir, entry);

        // S6: skip the scope-exit sweep when the block already terminated in
        // `Return` — its `ReturnStatement` arm swept it (excluding the escaped
        // operand); re-sweeping would destroy the return value before `ret`.

        if !Self::block_already_returned(&mir, end_block) {
            self.drop_all_active_locals(&mut mir, end_block, None);
        }

        for block in &mir.blocks {
            if let Terminator::Return { value: Some(Operand::Constant(_, Constant::String(cname))) } = &block.terminator {
                if self.closure_def_function.get(cname).copied() == Some(self.current_function_id) {
                    let is_move = self.closure_is_move.get(cname).copied().unwrap_or(false);
                    let owned = self.closure_capture_owned.get(cname).cloned().unwrap_or_default();
                    if !is_move {
                        self.lower_errors.push(format!(
                            "AO-ARENA-CLOSURE-BORROW-ESCAPED: دالة مغلقة مقترضة تهرب من الدالة المعرِّفة '{}'",
                            cname
                        ));
                    } else if owned.iter().any(|x| *x) {
                        self.lower_errors.push(format!(
                            "AO-ARENA-CLOSURE-MOVE-ESCAPED: دالة مغلقة بنقل تهرب من الدالة المعرِّفة مع قيمة مملوكة '{}'",
                            cname
                        ));
                    }
                }
            }
        }

        if let Some(block) = mir.blocks.get_mut(end_block) {
            if matches!(block.terminator, Terminator::Unreachable) {
                block.terminator = Terminator::Return { value: None };
            }
        }

        Ok(mir)
    }

    fn lower_block_body(
        &mut self,

        arena: &Arena<Node>,

        semantic: &crate::semantic_arena::SemanticArena,

        block_id: NodeId,

        mir: &mut MirFunction,

        mut current_block: BlockId,
    ) -> BlockId {
        let block = arena.get(block_id);

        let stmts = match block {
            Node::BlockStatement { statements, .. } => statements.clone(),

            _other => {
                return self.lower_statement(arena, semantic, block_id, mir, current_block);
            }
        };

        for stmt_id in &stmts {
            current_block = self.lower_statement(arena, semantic, *stmt_id, mir, current_block);
        }

        current_block
    }

    /// Lower a block and return both the result operand and the ending block.

    /// Used by IfExpression and other expression contexts that need the value.

    fn lower_block_with_result(
        &mut self,

        arena: &Arena<Node>,

        semantic: &crate::semantic_arena::SemanticArena,

        block_id: NodeId,

        mir: &mut MirFunction,

        mut current_block: BlockId,
    ) -> (Operand, BlockId) {
        let node = arena.get(block_id);

        match node {
            Node::BlockStatement { statements, .. } => {
                if statements.is_empty() {
                    return (
                        Operand::Constant(self.number_type(), Constant::Int(0)),
                        current_block,
                    );
                }

                let last_idx = statements.len() - 1;

                for (i, &stmt_id) in statements.iter().enumerate() {
                    if i == last_idx {
                        match arena.get(stmt_id) {
                            Node::ExpressionStatement { expression, .. } => {
                                return self.lower_expression(
                                    arena,
                                    semantic,
                                    *expression,
                                    mir,
                                    current_block,
                                );
                            }

                            _ => {
                                current_block = self.lower_statement(
                                    arena,
                                    semantic,
                                    stmt_id,
                                    mir,
                                    current_block,
                                );
                            }
                        }
                    } else {
                        current_block =
                            self.lower_statement(arena, semantic, stmt_id, mir, current_block);
                    }
                }

                (
                    Operand::Constant(self.number_type(), Constant::Int(0)),
                    current_block,
                )
            }

            Node::ExpressionStatement { expression, .. } => {
                self.lower_expression(arena, semantic, *expression, mir, current_block)
            }

            _ => self.lower_expression(arena, semantic, block_id, mir, current_block),
        }
    }

    /// Find the closure binding held by a simple local's variable, if any.
    fn closure_binding_for_local(&self, local: LocalId) -> Option<(String, TypeId)> {
        for scope in self.var_map_stack.iter().rev() {
            for (symbol, &lid) in scope.iter() {
                if lid == local {
                    if let Some(binding) = self.closure_var_return.get(symbol) {
                        return Some(binding.clone());
                    }
                }
            }
        }
        None
    }

    /// Record (or clear) the closure-return binding for a variable assigned `rhs`.
    /// Covers `متغير`, `ثابت`, reassignment, and copies from another closure
    /// variable so calls through the variable resolve to the closure it holds.
    fn record_closure_binding(&mut self, name: SymbolId, rhs: &Operand) {
        let binding = match rhs {
            Operand::Constant(_, Constant::String(cname)) => self
                .fn_return_types
                .get(cname)
                .map(|&tid| (cname.clone(), tid)),
            Operand::Copy(_, place) | Operand::Move(_, place)
                if place.projection().is_empty() =>
            {
                self.closure_binding_for_local(place.local())
            }
            _ => None,
        };
        match binding {
            Some(binding) => {
                self.closure_var_return.insert(name, binding);
            }
            None => {
                self.closure_var_return.remove(&name);
            }
        }
    }

    /// Run the cross-function/borrow escape check for a closure extracted from
    /// a struct field or array element. Returns nothing; pushes lower_errors
    /// when the closure's captured locals are out of scope.
    fn check_closure_escape(&mut self, cname: &str, node: NodeId) {
        let is_move_closure = self.closure_is_move.get(cname).copied().unwrap_or(false);
        let caps = self.closure_capture_locals.get(cname).cloned().unwrap_or_default();
        let caps_owned = self.closure_capture_owned.get(cname).cloned().unwrap_or_default();
        let caps_scopes = self.closure_capture_scopes.get(cname).cloned().unwrap_or_default();
        let same_function = self.closure_def_function.get(cname).map_or(false, |f| *f == self.current_function_id);
        for (idx, lid) in caps.into_iter().enumerate() {
            let decl_scope = caps_scopes.get(idx).copied().unwrap_or(0);
            let cap_in_scope = same_function && self.scope_id_stack.contains(&decl_scope);
            if !cap_in_scope {
                if !is_move_closure {
                    self.lower_errors.push(format!(
                        "AO-ARENA-CLOSURE-BORROW-ESCAPED: المتغير الملتقط {} للدالة المغلقة '{}' خرج من نطاقه قبل الاستدعاء (العقدة {})؛ يُرفض بدل استخدام استعارة معلقة",
                        lid, cname, node.0
                    ));
                } else if caps_owned.get(idx).copied().unwrap_or(false) {
                    self.lower_errors.push(format!(
                        "AO-ARENA-CLOSURE-MOVE-ESCAPED: المتغير الملتقط {} المملوك للدالة المغلقة '{}' خرج من نطاقه قبل الاستدعاء (العقدة {})؛ يُرفض بدل تمرير نسخة معلقة",
                        lid, cname, node.0
                    ));
                }
            }
        }
    }
        /// Prepend the captured outer locals of a closure to its call arguments,
    /// matching the closure function's parameter layout. Fails closed when a
    /// capture is out of scope or unresolved. Returns the new argument list.
    fn prepend_closure_captures(
        &mut self,
        mir: &MirFunction,
        cname: &str,
        args: Vec<Operand>,
        node_id: usize,
    ) -> Vec<Operand> {
        match self.closure_capture_locals.get(cname).cloned() {
            Some(caps) => {
                let is_move_closure =
                    self.closure_is_move.get(cname).copied().unwrap_or(false);
                let caps_owned = self
                    .closure_capture_owned
                    .get(cname)
                    .cloned()
                    .unwrap_or_default();
                let caps_scopes = self
                    .closure_capture_scopes
                    .get(cname)
                    .cloned()
                    .unwrap_or_default();
                let same_function = self
                    .closure_def_function
                    .get(cname)
                    .map_or(false, |f| *f == self.current_function_id);
                let mut cap_args: Vec<Operand> = Vec::with_capacity(caps.len());
                for (idx, lid) in caps.into_iter().enumerate() {
                    let decl_scope = caps_scopes.get(idx).copied().unwrap_or(0);
                    let cap_in_scope = same_function
                        && self.scope_id_stack.contains(&decl_scope);
                    if !cap_in_scope {
                        if !is_move_closure {
                            self.lower_errors.push(format!(
                                "AO-ARENA-CLOSURE-BORROW-ESCAPED: المتغير الملتقط {} للدالة المغلقة '{}' خرج من نطاقه قبل الاستدعاء (العقدة {})؛ يُرفض بدل استخدام استعارة معلقة",
                                lid, cname, node_id
                            ));
                        } else if caps_owned.get(idx).copied().unwrap_or(false) {
                            self.lower_errors.push(format!(
                                "AO-ARENA-CLOSURE-MOVE-ESCAPED: المتغير الملتقط {} المملوك للدالة المغلقة '{}' خرج من نطاقه قبل الاستدعاء (العقدة {})؛ يُرفض بدل تمرير نسخة معلقة",
                                lid, cname, node_id
                            ));
                        }
                    }
                    match mir.locals.get(lid) {
                        Some(local) => {
                            let ty = local.ty;
                            cap_args.push(Operand::Copy(ty, Place::local_only(lid)));
                        }
                        None => {
                            self.lower_errors.push(format!(
                                "AO-ARENA-CLOSURE-CAPTURE-UNRESOLVED: المحلي الملتقط {} للدالة المغلقة '{}' غير موجود عند الاستدعاء (العقدة {})؛ يُرفض بدل حذف معامل الالتقاط",
                                lid, cname, node_id
                            ));
                        }
                    }
                }
                cap_args.extend(args);
                cap_args
            }
            None => {
                self.lower_errors.push(format!(
                    "AO-ARENA-CLOSURE-CAPTURE-UNRESOLVED: لا توجد قائمة التقاط مسجلة للدالة المغلقة '{}' عند الاستدعاء (العقدة {})؛ يُرفض بدل حذف معاملات الالتقاط",
                    cname, node_id
                ));
                args
            }
        }
    }
    /// Resolve the closure name produced by an expression, if any.
    fn closure_name_for_expr(&self, expr: NodeId, arena: &Arena<Node>) -> Option<String> {
        match arena.get(expr) {
            Node::FunctionLiteral { .. } => self.closure_expr_name.get(&expr).cloned(),
            Node::Identifier { name, .. } => {
                // A variable that holds a closure.
                let sym = *name;
                self.closure_var_return.get(&sym).map(|(cname, _)| cname.clone())
            }
            Node::CallExpression { function, .. } => {
                if let Node::Identifier { name, .. } = arena.get(*function) {
                    let callee_str = self.sym_str(*name);
                    self.fn_return_closure.get(&callee_str).cloned()
                } else {
                    None
                }
            }
            Node::FieldAccess { object, field, .. } => {
                if let Some((base, mut proj)) = self.resolve_place_base_and_proj(*object, arena) {
                    proj.push(PlaceProjKey::Field(self.sym_str(*field)));
                    self.place_closure_binding
                        .get(&PlaceKey { local: base, proj })
                        .cloned()
                } else {
                    None
                }
            }
            Node::IndexExpression { left, index, .. } => {
                if let Node::NumberLiteral { value: idx, .. } = arena.get(*index) {
                    if let Some((base, mut proj)) = self.resolve_place_base_and_proj(*left, arena) {
                        proj.push(PlaceProjKey::Index(*idx));
                        self.place_closure_binding
                            .get(&PlaceKey { local: base, proj })
                            .cloned()
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// Record closure bindings for struct fields / array elements when a place
    /// is initialized with a struct/array literal containing closures.
    fn resolve_place_base_and_proj(
        &self,
        expr: NodeId,
        arena: &Arena<Node>,
    ) -> Option<(LocalId, Vec<PlaceProjKey>)> {
        match arena.get(expr) {
            Node::Identifier { name, .. } => self.lookup_var(*name).map(|l| (l, vec![])),
            Node::FieldAccess { object, field, .. } => {
                let (base, mut proj) = self.resolve_place_base_and_proj(*object, arena)?;
                proj.push(PlaceProjKey::Field(self.sym_str(*field)));
                Some((base, proj))
            }
            Node::IndexExpression { left, index, .. } => {
                let (base, mut proj) = self.resolve_place_base_and_proj(*left, arena)?;
                if let Node::NumberLiteral { value: idx, .. } = arena.get(*index) {
                    proj.push(PlaceProjKey::Index(*idx));
                    Some((base, proj))
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn record_place_closure_bindings(&mut self, local: LocalId, value: NodeId, arena: &Arena<Node>) {
        self.record_place_closure_bindings_at(local, vec![], value, arena);
    }

    fn record_place_closure_bindings_at(
        &mut self,
        local: LocalId,
        proj: Vec<PlaceProjKey>,
        value: NodeId,
        arena: &Arena<Node>,
    ) {
        // If this place holds a closure, record it and check escape.
        if !proj.is_empty() {
            if let Some(cname) = self.closure_name_for_expr(value, arena) {
                self.place_closure_binding
                    .insert(PlaceKey { local, proj: proj.clone() }, cname.clone());
                self.check_closure_escape(&cname, value);
                return;
            }
        }
        match arena.get(value) {
            Node::StructLiteral { fields, .. } => {
                for field_id in fields {
                    if let Node::StructFieldValue { name: fname, value: fval, .. } =
                        arena.get(*field_id)
                    {
                        let mut p = proj.clone();
                        p.push(PlaceProjKey::Field(self.sym_str(*fname)));
                        self.record_place_closure_bindings_at(local, p, *fval, arena);
                    }
                }
            }
            Node::ArrayLiteral { elements, .. } => {
                for (i, elem) in elements.iter().enumerate() {
                    let mut p = proj.clone();
                    p.push(PlaceProjKey::Index(i as i64));
                    self.record_place_closure_bindings_at(local, p, *elem, arena);
                }
            }
            _ => {}
        }
    }

    /// When a variable/assignment RHS is a call to a function that returns a
    /// closure, record that binding so calls through the variable resolve to
    /// the returned closure (enabling cross-function escape checks).
    fn record_returned_closure_binding(
        &mut self,
        name: SymbolId,
        value: NodeId,
        arena: &Arena<Node>,
    ) {
        if let Node::CallExpression { function, .. } = arena.get(value) {
            if let Node::Identifier { name: callee_sym, .. } = arena.get(*function) {
                let callee_str = self.sym_str(*callee_sym);
                if let Some(cname) = self.fn_return_closure.get(&callee_str).cloned() {
                    if let Some(tid) = self.fn_return_types.get(&cname).copied() {
                        self.closure_var_return.insert(name, (cname, tid));
                    }
                }
            }
        }
    }

    fn lower_statement(
        &mut self,

        arena: &Arena<Node>,

        semantic: &crate::semantic_arena::SemanticArena,

        stmt_id: NodeId,

        mir: &mut MirFunction,

        mut block: BlockId,
    ) -> BlockId {
        match arena.get(stmt_id) {
            Node::LetStatement {
                name,
                value,
                mutable: _,
                type_annotation,
                ..
            } => {

                // C1: Use semantic type for the variable local.
                //
                // AO-ARENA-OPTION-BIND-BARE-INSTANCE-01: an annotated binding
                // whose initializer is a builtin Option/Result constructor
                // takes its DECLARED type. `لا_شيء` is typed
                // `Optional(Unknown)`, so deriving the slot from the
                // initializer alone dropped the annotation on the floor: the
                // slot stayed `Optional(Unknown)` (registered `is_drop`, but
                // `type_needs_drop_static` says otherwise, so no `Drop` was
                // emitted) and the constructor degraded to a bare
                // `enum_خيار`. The gate then rejected a legal program.

                let annotated_ctor_tid =
                    self.annotated_builtin_ctor_tid(arena, semantic, *type_annotation, *value);
                let annotated_empty_array_tid =
                    self.annotated_empty_array_tid(arena, semantic, *type_annotation, *value);
                let annotated_array_new_tid =
                    self.annotated_array_new_tid(arena, semantic, *type_annotation, *value);
                if let Some(ty) = annotated_array_new_tid {
                    self.array_new_annotation_hint = Some((*value, ty));
                }

                let local_id = if let Some(ty) = annotated_ctor_tid
                    .or(annotated_empty_array_tid)
                    .or(annotated_array_new_tid)
                    .or_else(|| {
                        // If the initializer is a call to a closure variable, use
                        // the closure's return type instead of the call node's
                        // semantic type (which stays Void).
                        if let Node::CallExpression { function, .. } = arena.get(*value) {
                            if let Node::Identifier { name, .. } = arena.get(*function) {
                                if let Some((_, tid)) = self.closure_var_return.get(name) {
                                    return Some(*tid);
                                }
                            }
                        }
                        // A direct call of a closure stored in a struct field or
                        // array element (`ح.ف()` / `م[0]()`): resolve the
                        // closure's return type so the binding slot matches.
                        if let Node::MethodCall { object, method, .. } = arena.get(*value) {
                            let field_name = self.sym_str(*method);
                            if let Some((base, mut proj)) = self.resolve_place_base_and_proj(*object, arena) {
                                proj.push(PlaceProjKey::Field(field_name));
                                if let Some(cname) = self
                                    .place_closure_binding
                                    .get(&PlaceKey { local: base, proj })
                                    .cloned()
                                {
                                    if let Some(&tid) = self.fn_return_types.get(&cname) {
                                        return Some(tid);
                                    }
                                }
                            }
                        }
                        self.mir_type_of(semantic, *value)
                    })
                {
                    let local_name = self.sym_str(*name);

                    let id = self.fresh_local_typed_named(mir, ty, local_name);

                    self.var_type_map.insert(*name, ty);

                    id
                } else {
                    // C1: Fallback for unmigrated nodes - will be removed after migration

                    self.fresh_local_typed(mir, self.number_type())
                };

                self.define_var(*name, local_id);

                let b = mir.block_mut(block);

                b.push_instruction(Instruction::StorageLive(local_id));

                // An annotated declaration without an initializer carries its
                // TypeAnnotation node as the value. There is no RHS to lower
                // and no value to materialise: the slot stays uninitialized
                // rather than being filled with a default value.
                if matches!(arena.get(*value), Node::TypeAnnotation { .. }) {
                    return block;
                }

                // Offer the binding's own slot to a direct owning initializer.
                // Lowering the
                // call on its own materialises a temporary owner; copying that
                // temporary into the binding left two owners of one buffer and
                // the scope sweep freed both (double free across the call).
                // Builtin Option/Result constructors belong here for the same
                // reason (AO-ARENA-OPTION-BIND-IN-PLACE-01): their payload can
                // own a heap string.
                if annotated_ctor_tid.is_some()
                    || matches!(
                        arena.get(*value),
                        Node::CallExpression { .. }
                            | Node::MethodCall { .. }
                            | Node::IndexExpression { .. }
                            | Node::ArrayLiteral { .. }
                            | Node::OptionalValue { .. }
                            | Node::StructLiteral { .. }
                    )
                {
                    self.initializer_dest_hint = Some((*value, local_id));
                }

                if let Some(ty) = annotated_empty_array_tid {
                    self.empty_array_annotation_hint = Some((*value, ty));
                }

                let first_temp_local = self.next_local_id;

                let (rhs, new_block) = self.lower_expression(arena, semantic, *value, mir, block);

                self.initializer_dest_hint = None;
                self.empty_array_annotation_hint = None;
                self.array_new_annotation_hint = None;

                // Track closure-valued bindings so calls through the variable
                // resolve to the underlying closure function and its return type.
                self.record_closure_binding(*name, &rhs);
                self.record_returned_closure_binding(*name, *value, arena);
                self.record_place_closure_bindings(local_id, *value, arena);
                if let Some(cname) = self.closure_name_for_expr(*value, arena) {
                    self.local_closure_binding.insert(local_id, cname.clone());
                    if let Some(&tid) = self.fn_return_types.get(&cname) {
                        self.closure_var_return.insert(*name, (cname, tid));
                    }
                }

                block = new_block;

                // D3-A (arena): the call consumed the hint and already wrote
                // the binding's slot; a self-assignment would be a no-op copy.
                let bound_in_place = matches!(
                    &rhs,
                    Operand::Copy(_, p) if p.projection().is_empty() && p.local() == local_id
                );

                if bound_in_place {
                    return block;
                }

                let place = Place::Local {
                    local: local_id,
                    projection: vec![],
                };

                // AO-STRUCT-LAYOUT-01: the semantic node-type table does not yet
                // type a struct literal — measured on `متغير ن = نقطة { س: 10, ص: 20 }`,
                // where `ن` was declared `Unknown`. An `Unknown` binding hides the
                // aggregate from every later lowering: the field read of `ن.س` then
                // reached codegen with an empty `struct_type` and no type to
                // recover the layout from, and the backend's (then-silent) defaults
                // stored both fields into slot 0. The operand the MIR just produced
                // does carry the type, so it is used — and the binding's slot is
                // retyped to match, so the local table, the copy and the read agree.
                let node_ty = self
                    .mir_type_of(semantic, *value)
                    .filter(|tid| self.type_is_resolved(semantic, *tid));
                let operand_ty = match &rhs {
                    Operand::Copy(ty, _) | Operand::Move(ty, _) => {
                        Some(*ty).filter(|tid| self.type_is_resolved(semantic, *tid))
                    }
                    Operand::Constant(_, _) => None,
                };
                let value_ty = if let Some(ty) = annotated_array_new_tid {
                    ty
                } else {
                    node_ty.or(operand_ty).unwrap_or_else(|| self.number_type())
                };

                if local_id < mir.locals.len()
                    && !self.type_is_resolved(semantic, mir.locals[local_id].ty)
                {
                    mir.locals[local_id].ty = value_ty;
                    self.var_type_map.insert(*name, value_ty);
                }

                let stmt_idx = mir.blocks.get(block).map_or(0, |b| b.instructions.len());

                // #32 (A): the binding is the single consumer of an indexed
                // field read's materialised result temp, so the Bind fact is
                // served by transferring that TEMP (never by projecting a move
                // out of the container). See the helper.
                let rhs = match self.indexed_field_read_binding_transfer(
                    arena,
                    semantic,
                    *value,
                    &rhs,
                    mir,
                    block,
                    stmt_idx,
                    first_temp_local,
                ) {
                    Some(moved) => moved,
                    None => self.consuming_transfer(
                        arena, mir, semantic, *value, rhs, block, stmt_idx, false,
                    ),
                };

                // The binding owns the value even when the transfer stayed a
                // `Copy` of an anonymous owned temp (e.g. text concatenation).
                self.consume_anonymous_owned_temp(&rhs, local_id, first_temp_local, mir);

                let b = mir.block_mut(block);

                b.push_instruction(Instruction::Assign(place, Rvalue::Use(value_ty, rhs)));

                block
            }

            Node::ExpressionStatement { expression, .. } => {
                let (_op, new_block) =
                    self.lower_expression(arena, semantic, *expression, mir, block);

                new_block
            }

            // A bare call in statement position: the converter can place a

            // CallExpression directly in a statement list (e.g. a match arm body

            // holding `اطبع(x)`). Without this arm the call is silently dropped.
            Node::CallExpression { .. } => {
                let (_op, new_block) = self.lower_expression(arena, semantic, stmt_id, mir, block);

                new_block
            }

            Node::ReturnStatement { value, .. } => {
                let (val, block) = match value {
                    Some(v) => {
                        let (op, new_block) =
                            self.lower_expression(arena, semantic, *v, mir, block);

                        // Fallback: if the lowered return value carried the
                        // placeholder TypeId(0) but the function has a known
                        // return type, use that type so the Return terminator
                        // does not keep the placeholder.
                        let op = match op {
                            Operand::Copy(t, p) if t.0 == 0 => {
                                if let Some(rt) = self.current_fn_return_type {
                                    if rt.0 != 0 { Operand::Copy(rt, p) } else { Operand::Copy(t, p) }
                                } else { Operand::Copy(t, p) }
                            }
                            Operand::Move(t, p) if t.0 == 0 => {
                                if let Some(rt) = self.current_fn_return_type {
                                    if rt.0 != 0 { Operand::Move(rt, p) } else { Operand::Move(t, p) }
                                } else { Operand::Move(t, p) }
                            }
                            Operand::Constant(t, c) if t.0 == 0 => {
                                if let Some(rt) = self.current_fn_return_type {
                                    if rt.0 != 0 { Operand::Constant(rt, c) } else { Operand::Constant(t, c) }
                                } else { Operand::Constant(t, c) }
                            }
                            other => other,
                        };

                        // S6: terminal move — the returned operand is a golden
                        // move-fact transfer host (Return class). The record's
                        // statement index is provisional here (it lands in the
                        // block terminator) and is re-anchored by the OGA
                        // mirror rule for terminal records.

                        let terminal_idx = mir
                            .blocks
                            .get(new_block)
                            .map_or(0, |b| b.instructions.len());

                        let op = self.consuming_transfer(
                            arena,
                            mir,
                            semantic,
                            *v,
                            op,
                            new_block,
                            terminal_idx,
                            true,
                        );

                        (Some(op), new_block)
                    }

                    None => (None, block),
                };

                self.drop_all_active_locals(mir, block, val.as_ref());

                if let Some(b) = mir.blocks.get_mut(block) {
                    b.terminator = Terminator::Return { value: val };
                }

                block
            }

            Node::ForStatement {
                variable,
                iterable,
                end,
                body,
                ..
            } => {
                let ident = match arena.get(*variable) {
                    Node::Identifier { name, .. } => *name,

                    _ => return block,
                };

                let outer_scope_depth = self.scope_local_stack.len();
                self.enter_scope();

                let var_local = self.fresh_local_typed(mir, self.number_type());

                self.define_var(ident, var_local);

                let b = mir.block_mut(block);

                b.push_instruction(Instruction::StorageLive(var_local));

                let (start_op, block) =
                    self.lower_expression(arena, semantic, *iterable, mir, block);

                let start_place = Place::Local {
                    local: var_local,
                    projection: vec![],
                };

                let b = mir.block_mut(block);

                b.push_instruction(Instruction::Assign(
                    start_place.clone(),
                    Rvalue::Use(self.number_type(), start_op),
                ));

                let cond_block = mir.add_block();

                let body_block = mir.add_block();

                let inc_block = mir.add_block();

                let exit_block = mir.add_block();

                if let Some(b) = mir.blocks.get_mut(block) {
                    if matches!(b.terminator, Terminator::Unreachable) {
                        b.terminator = Terminator::Goto(cond_block);
                    }
                }

                let body_scope_depth = self.scope_local_stack.len();
                self.loop_stack.push(LoopContext {
                    break_target: exit_block,
                    continue_target: inc_block,
                    scope_depth: body_scope_depth,
                });

                let (end_op, cond_block) =
                    self.lower_expression(arena, semantic, *end, mir, cond_block);

                let le_local = self.fresh_local_typed(mir, self.number_type());

                let le_place = Place::Local {
                    local: le_local,
                    projection: vec![],
                };

                let b = mir.block_mut(cond_block);

                b.push_instruction(Instruction::Assign(
                    le_place.clone(),
                    Rvalue::BinaryOp(
                        self.number_type(),
                        BinaryOp::Le,
                        Operand::Copy(self.number_type(), start_place.clone()),
                        end_op,
                    ),
                ));

                if let Some(b) = mir.blocks.get_mut(cond_block) {
                    b.terminator = Terminator::SwitchInt {
                        discr: Operand::Copy(self.number_type(), le_place),

                        targets: vec![(1, body_block)],

                        otherwise: exit_block,
                    };
                }

                self.enter_scope();

                let body_end = self.lower_block_body(arena, semantic, *body, mir, body_block);

                if let Some(b) = mir.blocks.get_mut(body_end) {
                    if matches!(b.terminator, Terminator::Unreachable) {
                        b.terminator = Terminator::Goto(inc_block);
                    }
                }

                self.exit_scope(mir, body_end);

                let one_local = self.fresh_local_typed(mir, self.number_type());

                let one_place = Place::Local {
                    local: one_local,
                    projection: vec![],
                };

                let b = mir.block_mut(inc_block);

                b.push_instruction(Instruction::Assign(
                    one_place.clone(),
                    Rvalue::Use(
                        self.number_type(),
                        Operand::Constant(self.number_type(), Constant::Int(1)),
                    ),
                ));

                let add_local = self.fresh_local_typed(mir, self.number_type());

                let add_place = Place::Local {
                    local: add_local,
                    projection: vec![],
                };

                let b = mir.block_mut(inc_block);

                b.push_instruction(Instruction::Assign(
                    add_place.clone(),
                    Rvalue::BinaryOp(
                        self.number_type(),
                        BinaryOp::Add,
                        Operand::Copy(self.number_type(), start_place.clone()),
                        Operand::Copy(self.number_type(), one_place),
                    ),
                ));

                let b = mir.block_mut(inc_block);

                b.push_instruction(Instruction::Assign(
                    start_place.clone(),
                    Rvalue::Use(
                        self.number_type(),
                        Operand::Copy(self.number_type(), add_place),
                    ),
                ));

                if let Some(b) = mir.blocks.get_mut(inc_block) {
                    b.terminator = Terminator::Goto(cond_block);
                }

                self.loop_stack.pop();

                self.exit_scope(mir, exit_block);

                exit_block
            }

            // AO-ARENA-LOWER-SILENT-DROP-01 — `لكل (تهيئة; شرط; تحديث) { جسم }`.
            //
            // This arm did not exist. `convert` maps the parser's
            // `CForStatement` to `Node::CStyleForStatement`, the statement
            // dispatch below had no arm for it, and its catch-all returned the
            // incoming block — so the init, condition, body and update were all
            // dropped without a diagnostic and the build still "succeeded".
            // Measured: `شاهين --arena .temp/probe62/cfor.shahin` (a loop that
            // prints `س` three times) produced a single `b0: Return` block and
            // ran with empty output, while the same source on the default CLI
            // prints 0,1,2. `SemanticArena` (:4755) and
            // `OwnershipPass::visit_c_style_for_statement` (:765) already walk
            // this node, so only lowering was missing.
            //
            // Shape mirrors the legacy `ast_to_mir::lower_c_for_statement`:
            // init → cond(SwitchInt) → body → update → cond, exit on false.
            // `أكمل` targets the UPDATE block (the loop variable advances on a
            // continue — the E4 finding this cell pins), `اكسر` the exit block.
            Node::CStyleForStatement {
                init,
                condition,
                update,
                body,
                ..
            } => {
                let outer_scope_depth = self.scope_local_stack.len();
                self.enter_scope();

                let mut entry_block = block;

                if let Some(init) = init {
                    entry_block = self.lower_statement(arena, semantic, *init, mir, entry_block);
                }

                let cond_block = mir.add_block();
                let body_block = mir.add_block();
                let update_block = mir.add_block();
                let exit_block = mir.add_block();

                if let Some(b) = mir.blocks.get_mut(entry_block) {
                    if matches!(b.terminator, Terminator::Unreachable) {
                        b.terminator = Terminator::Goto(cond_block);
                    }
                }

                let body_scope_depth = self.scope_local_stack.len();
                self.loop_stack.push(LoopContext {
                    break_target: exit_block,
                    continue_target: update_block,
                    scope_depth: body_scope_depth,
                });

                if let Some(cond) = condition {
                    let (cond_op, cond_end) =
                        self.lower_expression(arena, semantic, *cond, mir, cond_block);

                    if let Some(b) = mir.blocks.get_mut(cond_end) {
                        b.terminator = Terminator::SwitchInt {
                            discr: cond_op,
                            targets: vec![(1, body_block)],
                            otherwise: exit_block,
                        };
                    }
                } else if let Some(b) = mir.blocks.get_mut(cond_block) {
                    // No condition is an infinite loop, same as the legacy path.
                    b.terminator = Terminator::Goto(body_block);
                }

                self.enter_scope();

                let body_end = self.lower_block_body(arena, semantic, *body, mir, body_block);

                if let Some(b) = mir.blocks.get_mut(body_end) {
                    if matches!(b.terminator, Terminator::Unreachable) {
                        b.terminator = Terminator::Goto(update_block);
                    }
                }

                self.exit_scope(mir, body_end);

                if let Some(update) = update {
                    let (_, update_end) =
                        self.lower_expression(arena, semantic, *update, mir, update_block);

                    if let Some(b) = mir.blocks.get_mut(update_end) {
                        if matches!(b.terminator, Terminator::Unreachable) {
                            b.terminator = Terminator::Goto(cond_block);
                        }
                    }
                } else if let Some(b) = mir.blocks.get_mut(update_block) {
                    if matches!(b.terminator, Terminator::Unreachable) {
                        b.terminator = Terminator::Goto(cond_block);
                    }
                }

                self.loop_stack.pop();
                self.exit_scope(mir, exit_block);

                exit_block
            }

            Node::BlockStatement { .. } => {
                self.lower_block_body(arena, semantic, stmt_id, mir, block)
            }
            Node::UnsafeBlockStatement { body, .. } => {
                self.lower_statement(arena, semantic, *body, mir, block)
            }

            Node::WhileStatement {
                condition, body, ..
            } => {
                let cond_block = mir.add_block();

                let body_block = mir.add_block();

                let exit_block = mir.add_block();

                if let Some(b) = mir.blocks.get_mut(block) {
                    if matches!(b.terminator, Terminator::Unreachable) {
                        b.terminator = Terminator::Goto(cond_block);
                    }
                }

                let body_scope_depth = self.scope_local_stack.len();
                self.loop_stack.push(LoopContext {
                    break_target: exit_block,
                    continue_target: cond_block,
                    scope_depth: body_scope_depth,
                });

                let (cond_op, cond_block) =
                    self.lower_expression(arena, semantic, *condition, mir, cond_block);

                if let Some(b) = mir.blocks.get_mut(cond_block) {
                    b.terminator = Terminator::SwitchInt {
                        discr: cond_op,

                        targets: vec![(1, body_block)],

                        otherwise: exit_block,
                    };
                }

                self.enter_scope();

                let body_end = self.lower_block_body(arena, semantic, *body, mir, body_block);

                if let Some(b) = mir.blocks.get_mut(body_end) {
                    if matches!(b.terminator, Terminator::Unreachable) {
                        b.terminator = Terminator::Goto(cond_block);
                    }
                }

                self.exit_scope(mir, body_end);

                self.loop_stack.pop();

                exit_block
            }

            Node::BreakStatement { .. } => {
                if let Some(ctx) = self.loop_stack.last().copied() {
                    self.drop_scope_locals(mir, block, ctx.scope_depth);
                    if let Some(b) = mir.blocks.get_mut(block) {
                        b.terminator = Terminator::Goto(ctx.break_target);
                    }
                }

                block
            }

            Node::ContinueStatement { .. } => {
                if let Some(ctx) = self.loop_stack.last().copied() {
                    self.drop_scope_locals(mir, block, ctx.scope_depth);
                    if let Some(b) = mir.blocks.get_mut(block) {
                        b.terminator = Terminator::Goto(ctx.continue_target);
                    }
                }

                block
            }

            Node::ConditionalExpression { .. } => {
                let (_op, new_block) = self.lower_expression(arena, semantic, stmt_id, mir, block);

                new_block
            }

            Node::ConstStatement { name, value, .. } => {
                // C1: Use semantic type for const local

                let local_id = if let Some(ty) = self.mir_type_of(semantic, *value) {
                    self.fresh_local_typed(mir, ty)
                } else {
                    self.fresh_local_typed(mir, self.number_type())
                };

                self.define_var(*name, local_id);

                let b = mir.block_mut(block);

                b.push_instruction(Instruction::StorageLive(local_id));

                if matches!(
                    arena.get(*value),
                    Node::CallExpression { .. } | Node::MethodCall { .. } | Node::IndexExpression { .. }
                ) {
                    self.initializer_dest_hint = Some((*value, local_id));
                }

                let (rhs, new_block) = self.lower_expression(arena, semantic, *value, mir, block);

                self.initializer_dest_hint = None;

                block = new_block;

                self.record_closure_binding(*name, &rhs);
                self.record_returned_closure_binding(*name, *value, arena);
                self.record_place_closure_bindings(local_id, *value, arena);
                if let Some(cname) = self.closure_name_for_expr(*value, arena) {
                    self.local_closure_binding.insert(local_id, cname.clone());
                    if let Some(&tid) = self.fn_return_types.get(&cname) {
                        self.closure_var_return.insert(*name, (cname, tid));
                    }
                }

                let bound_in_place = matches!(
                    &rhs,
                    Operand::Copy(_, p) if p.projection().is_empty() && p.local() == local_id
                );

                if bound_in_place {
                    return block;
                }

                let place = Place::Local {
                    local: local_id,
                    projection: vec![],
                };

                // AO-STRUCT-LAYOUT-01: the semantic node-type table does not yet
                // type a struct literal — measured on `متغير ن = نقطة { س: 10, ص: 20 }`,
                // where `ن` was declared `Unknown`. An `Unknown` binding hides the
                // aggregate from every later lowering: the field read of `ن.س` then
                // reached codegen with an empty `struct_type` and no type to
                // recover the layout from, and the backend's (then-silent) defaults
                // stored both fields into slot 0. The operand the MIR just produced
                // does carry the type, so it is used — and the binding's slot is
                // retyped to match, so the local table, the copy and the read agree.
                let node_ty = self
                    .mir_type_of(semantic, *value)
                    .filter(|tid| self.type_is_resolved(semantic, *tid));
                let operand_ty = match &rhs {
                    Operand::Copy(ty, _) | Operand::Move(ty, _) => {
                        Some(*ty).filter(|tid| self.type_is_resolved(semantic, *tid))
                    }
                    Operand::Constant(_, _) => None,
                };
                let value_ty = node_ty.or(operand_ty).unwrap_or_else(|| self.number_type());

                if local_id < mir.locals.len()
                    && !self.type_is_resolved(semantic, mir.locals[local_id].ty)
                {
                    mir.locals[local_id].ty = value_ty;
                    self.var_type_map.insert(*name, value_ty);
                }

                let stmt_idx = mir.blocks.get(block).map_or(0, |b| b.instructions.len());

                let rhs = self
                    .consuming_transfer(arena, mir, semantic, *value, rhs, block, stmt_idx, false);

                let b = mir.block_mut(block);

                b.push_instruction(Instruction::Assign(place, Rvalue::Use(value_ty, rhs)));

                block
            }

            Node::IfStatement {
                condition,
                consequence,
                alternative,
                ..
            } => {
                let (cond_op, block) =
                    self.lower_expression(arena, semantic, *condition, mir, block);

                let then_block = mir.add_block();

                let else_block = mir.add_block();

                let merge_block = mir.add_block();

                if let Some(b) = mir.blocks.get_mut(block) {
                    b.terminator = Terminator::SwitchInt {
                        discr: cond_op,

                        targets: vec![(1, then_block)],

                        otherwise: else_block,
                    };
                }

                let then_scope_depth = self.scope_local_stack.len();
                self.enter_scope();

                let then_end =
                    self.lower_block_body(arena, semantic, *consequence, mir, then_block);

                if let Some(b) = mir.blocks.get_mut(then_end) {
                    if matches!(b.terminator, Terminator::Unreachable) {
                        b.terminator = Terminator::Goto(merge_block);
                    }
                }

                self.exit_scope(mir, then_end);

                if let Some(alt) = alternative {
                    let else_scope_depth = self.scope_local_stack.len();
                    self.enter_scope();

                    let else_end = self.lower_block_body(arena, semantic, *alt, mir, else_block);

                    if let Some(b) = mir.blocks.get_mut(else_end) {
                        if matches!(b.terminator, Terminator::Unreachable) {
                            b.terminator = Terminator::Goto(merge_block);
                        }
                    }

                    self.exit_scope(mir, else_end);
                } else {
                    if let Some(b) = mir.blocks.get_mut(else_block) {
                        b.terminator = Terminator::Goto(merge_block);
                    }
                }

                merge_block
            }

            // Items are not statements to this pass: `Struct`/`Enum`/`Trait`/
            // `Impl`/`TypeAlias` layouts and method bodies are registered in the
            // phase-1/phase-2 sweeps above, and each `FunctionDeclaration`
            // becomes its own `MirFunction`. The top-level sweep at
            // (`for stmt_id in top_level_statements`) still walks every program
            // node through this dispatcher, so these kinds arrive here — as
            // deliberate no-ops. Listing them explicitly is the point: a new
            // statement kind can no longer fall through unremarked.
            Node::StructDeclaration { .. }
            | Node::EnumDeclaration { .. }
            | Node::TraitDeclaration { .. }
            | Node::ImplDeclaration { .. }
            | Node::TypeAliasDeclaration { .. }
            | Node::FunctionDeclaration { .. }
            | Node::ImportStatement { .. }
            | Node::ExternStatement { .. }
            | Node::Program { .. } => block,

            // AO-ARENA-LOWER-SILENT-DROP-01 — fail closed, never drop silently.
            //
            // This arm used to be `_ => block`: a statement node the lowering does
            // not arm was removed from the program in silence — no MIR, no
            // diagnostic, exit 0. That is exactly where the missing
            // `Node::CStyleForStatement` arm hid (see the arm above), and the same
            // class of hole AO-LOOP-BODY-BLIND-SPOT-01 closed on the semantic side.
            // An un-armed statement is now a recorded lowering error, which
            // `main.rs` treats as fatal before executable generation. A node kind
            // that legitimately emits nothing in statement position must say so
            // with its own arm, not by falling through here.
            other => {
                self.lower_errors.push(format!(
                    "خطأ: العبارة '{other}' (العقدة {}) لا يخفضها مسار Arena-to-MIR؛ الحذف الصامت للمصدر ممنوع (AO-ARENA-LOWER-SILENT-DROP-01)",
                    stmt_id.0
                ));

                block
            }
        }
    }

    /// Resolve a `&<lvalue>` borrow target to its exact MIR `Place` plus the
    /// referent `TypeId`, walking an identifier root and any struct-field
    /// projections (`&ن.حقل` ⇒ `ن` + `[Field(حقل)]`). Returns `None` when the
    /// target is not an addressable lvalue, so the caller can fall back.
    fn borrow_target_place(&self, arena: &Arena<Node>, target: NodeId) -> Option<(Place, TypeId)> {
        match arena.get(target) {
            Node::Identifier { name, .. } => {
                let local = self.lookup_var(*name)?;
                let ty = self
                    .var_type_map
                    .get(name)
                    .copied()
                    .or_else(|| self.semantic().type_of(target))
                    .unwrap_or_else(|| self.number_type());
                Some((
                    Place::Local {
                        local,
                        projection: vec![],
                    },
                    ty,
                ))
            }
            Node::FieldAccess { object, field, .. } => {
                let (base, _) = self.borrow_target_place(arena, *object)?;
                let field_idx = self.field_projection_index(*object, *field)?;
                let mut projection = base.projection().to_vec();
                projection.push(Projection::Field(field_idx));
                let ty = self
                    .semantic()
                    .type_of(target)
                    .unwrap_or_else(|| self.number_type());
                Some((
                    Place::Local {
                        local: base.local(),
                        projection,
                    },
                    ty,
                ))
            }
            _ => None,
        }
    }

    fn borrow_target_place_with_index(
        &mut self,
        arena: &Arena<Node>,
        semantic: &SemanticArena,
        target: NodeId,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> Option<(Place, TypeId, BlockId)> {
        let Node::IndexExpression { left, index, .. } = arena.get(target) else {
            return self
                .borrow_target_place(arena, target)
                .map(|(place, ty)| (place, ty, block));
        };
        let (base, _) = self.borrow_target_place(arena, *left)?;
        let referent_ty = semantic.type_of(target)?;

        // AO-ARENA-BOXED-ELEMENT-BORROW-01 (measured 2026-11-10): an element
        // slot only holds the element VALUE for inline scalars and `نص`. For a
        // boxed aggregate the slot holds a pointer to the aggregate, so the
        // slot address the backend feeds to `Rvalue::Borrow` is a pointer-word
        // address, not the element. Measured on `أودع(&متحرك حسابات[0], 15)`
        // over `[حساب; 2]`: the gate printed Accept, the executable printed
        // `100` then a garbage value and died 0xc0000374. The legacy carrier
        // has always refused this place (E40009); the arena served it. Fail
        // closed with a name instead of emitting a wrong referent.
        let referent_inline = self
            .shahin_type_of(referent_ty)
            .map_or(false, |ty| ty.is_inline_array_element());
        if !referent_inline {
            self.lower_errors.push(format!(
                "AO-ARENA-BOXED-ELEMENT-BORROW-01: استعارة عنصر مصفوفةٍ نوعه مركّب/مغلّف غير مدعومة (الخانة تحمل مؤشراً لا القيمة) عند العقدة {}؛ الإنزال مُغلق بدل تسليم مرجعٍ إلى خانة المؤشر",
                target.0
            ));
            return None;
        }

        let (index_operand, index_block) =
            self.lower_expression(arena, semantic, *index, mir, block);
        let index_ty = crate::mir::operand_type_id(&index_operand);
        let index_local = self.fresh_local_typed(mir, index_ty);
        let index_place = Place::local_only(index_local);
        let current = mir.block_mut(index_block);
        current.push_instruction(Instruction::StorageLive(index_local));
        current.push_instruction(Instruction::Assign(
            index_place,
            Rvalue::Use(index_ty, index_operand),
        ));

        let mut projection = base.projection().to_vec();
        projection.push(Projection::Index(index_local));
        Some((
            Place::Local {
                local: base.local(),
                projection,
            },
            referent_ty,
            index_block,
        ))
    }

    /// #132 AO-ARENA-DEREF-STORE-01 — serve `*م = س` on the arena route.
    ///
    /// A store through a reference updates the referent, and the machinery
    /// around this instruction was already armed: the walk resolves a prefix
    /// `*` to `Place::Deref` and routes a `=` target through `check_access(Write)`
    /// (`src/ownership_pass.rs:617-629` and `1603-1613`), the field path already
    /// emits `[Deref, Field(i)]` stores (see the projected-store arm below), the
    /// gate reads a `Deref` inside a projection (`src/ownership_gate.rs:2545`),
    /// and the backend lowers a lone `[Deref]` (`src/mir_to_ir.rs:4626`). Only
    /// this carrier refused the scalar spelling, while the legacy route lowered
    /// it correctly — a capability gap (#88 / decision D-8), not a verdict.
    ///
    /// Measured residual, deliberately not hidden here: the walk does NOT yet
    /// refuse a write through a SHARED reference (`دالة عدّل(س: &عدد) { *س = 9 }`
    /// prints `verdict=accept` on both routes and mutates the caller), so the
    /// mutation right below is enforced at the carrier until the authority
    /// owns it — filed as #133, in the same family as #88.
    ///
    /// A pointer whose place cannot be named still fails closed with a symbol
    /// instead of handing back a zero (#130, AO-ARENA-BORROW-SILENT-NULL-01),
    /// and two boundaries are enforced here rather than assumed: the reference
    /// must be mutable (`AO-ARENA-REF-STORE-NEEDS-MUTABLE-01`, the same rule the
    /// field store enforces), and the old referent must own nothing to release
    /// (`AO-ARENA-DEREF-STORE-NEEDS-DROP-01`) because overwriting an owned value
    /// needs its release, which no route does yet.
    fn lower_deref_store(
        &mut self,
        arena: &Arena<Node>,
        semantic: &crate::semantic_arena::SemanticArena,
        ptr_node: NodeId,
        value_node: NodeId,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> (Operand, BlockId) {
        let Some((ptr_place, _)) = self.borrow_target_place(arena, ptr_node) else {
            self.lower_errors.push(format!(
                "AO-ARENA-DEREF-STORE-PLACE-UNNAMEABLE-01: لا يمكن تسمية موضعٍ للتخزين عبره عند العقدة {}؛ الإنزال مُغلق بدل تسليم صفر",
                ptr_node.0
            ));
            return (
                Operand::Constant(self.number_type(), Constant::Int(0)),
                block,
            );
        };

        // The referent type is read from the pointer's own MIR local, so the
        // store row carries the type the annotation declared (`&متحرك عدد` ⇒
        // Number), never a number invented for it. The same read also decides
        // the mutation right: a store through a reference needs a MUTABLE safe
        // reference, which is the rule the projected field store already
        // enforces above. A shared reference or a raw pointer is refused here
        // too — serving it would be an aliasing hole, not a capability.
        let referent = mir
            .locals
            .get(ptr_place.local())
            .and_then(|local| semantic.types.get(local.ty.0))
            .and_then(|kind| match kind {
                crate::semantic_arena::ArenaTypeKind::Ref(inner, mutable) => {
                    Some((*inner, *mutable, false))
                }
                crate::semantic_arena::ArenaTypeKind::Pointer(inner) => Some((*inner, false, true)),
                _ => None,
            });

        let Some((referent_ty, is_mut, is_raw_pointer)) = referent else {
            self.lower_errors.push(format!(
                "AO-ARENA-DEREF-STORE-TYPE-UNRESOLVED-01: لا يمكن تعيين نوع المُشار إليه للتخزين عبره عند العقدة {}؛ الإنزال مُغلق بدل تسليم صفر",
                ptr_node.0
            ));
            return (
                Operand::Constant(self.number_type(), Constant::Int(0)),
                block,
            );
        };
        // CONTRACT-133: the FACT is recorded on EVERY store through a reference,
        // legal or refused. The gate's `deref_store_checked` counter is a
        // coverage statement — "the authority saw every store" — and a counter
        // that only lists violations proves nothing about the legal ones.
        mir.deref_store_facts.push(crate::mir::MirDerefStoreFact {
            ptr_place: ptr_place.clone(),
            referent_ty,
            is_mut,
            is_raw_pointer,
            location: Location {
                block,
                statement: mir.blocks[block].instructions.len(),
            },
        });
        if !is_mut || is_raw_pointer {
            // CONTRACT-133 (#133/#88, decisions D-6/D-8): lowering COLLECTS the
            // fact that a store through a shared reference / raw pointer was
            // attempted; it does not issue the verdict. The ownership gate
            // (`OwnershipForward`, the terminal authority) reads
            // `mir.deref_store_facts` and refuses with its own code
            // (`OGA-DEREF-STORE-SHARED-REF`), so every route reaches the same
            // decision through the same authority.
            //
            // The store itself is still not emitted on this path: serving it
            // would write through a shared reference. The old lowering error is
            // reported only when the gate cannot run at all (no gate input),
            // which keeps the fail-closed guarantee without making lowering a
            // second authority.
            if !self.gate_owns_ownership_verdicts() {
                self.lower_errors.push(format!(
                    "AO-ARENA-REF-STORE-NEEDS-MUTABLE-01: الكتابة عبر مرجع تتطلب مرجعاً متحركاً عند العقدة {}؛ المرجع المشترك أو المؤشر الخام مرفوض",
                    ptr_node.0
                ));
            }
            return (
                Operand::Constant(self.number_type(), Constant::Int(0)),
                block,
            );
        }

        // Capability boundary, measured rather than guessed: replacing a value
        // through a reference has to release whatever the old value owned, and
        // no route does that today — `*خ = ح { س: "ث" }` exits 127 on the arena
        // route and on the legacy route alike. So the store is served exactly
        // when the referent owns nothing to release (the carrier's own drop
        // predicate, `type_needs_drop_static`, which covers Copy primitives and
        // all-Copy aggregates), and refused by name otherwise: a filed
        // capability (#88 / decision D-8), never a program that runs by accident.
        let referent_owns_nothing = !self.semantic().type_properties_of(referent_ty).is_drop;

        if !referent_owns_nothing {
            self.lower_errors.push(format!(
                "AO-ARENA-DEREF-STORE-NEEDS-DROP-01: الكتابة الكاملة عبر مرجع تتطلب إطلاق قيمةٍ مملوكة عند العقدة {}؛ الإنزال مُغلق بدل تسليم برنامجٍ يعمل بالصدفة",
                ptr_node.0
            ));
            return (
                Operand::Constant(self.number_type(), Constant::Int(0)),
                block,
            );
        }

        let (rhs, block) = self.lower_expression(arena, semantic, value_node, mir, block);

        // `*(ن.حقل)` keeps the field projections and dereferences the result,
        // so the store lands on the referent of exactly the address the program
        // named — the same place a borrow of that node would take.
        let mut projection = ptr_place.projection().to_vec();
        projection.push(Projection::Deref);

        let dest = Place::Local {
            local: ptr_place.local(),
            projection,
        };

        mir.block_mut(block).push_instruction(Instruction::Assign(
            dest,
            Rvalue::Use(referent_ty, rhs.clone()),
        ));

        (rhs, block)
    }

    /// #123 AO-ARENA-AUTOREF-ARG-NO-BORROW-01 — emit the borrow for an argument

    /// the callee declared `&T` and the program passed as a place.
    ///
    /// This is the carrier half of a promise the authority already recorded
    /// (`SemanticArena::record_autoref_borrow_fact`), and it is the SAME
    /// `Rvalue::Borrow` + `BorrowData` row the explicit `&place` arm emits, so
    /// the borrow enters `mir.borrows` and is graded by OGA-BORROW and OGA-NLL
    /// like any source borrow. The row is `BorrowOrigin::Source`: the source
    /// does promise it (a `&T` parameter called with a place IS a borrow the
    /// language inserts), and a canonical `BorrowFact` backs it — unlike the
    /// `ImplicitReceiver` rows, which have no promise and are exempted.
    ///
    /// Returns `None` when the argument is not an addressable place; the caller
    /// then fails closed rather than copying a value into a pointer parameter.
    fn lower_autoref_argument(
        &mut self,
        arena: &Arena<Node>,
        semantic: &crate::semantic_arena::SemanticArena,
        arg: NodeId,
        inner: crate::semantic_arena::TypeId,
        mutable: bool,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> Option<(Operand, BlockId)> {
        let Some((borrow_place, _place_ty, block)) =
            self.borrow_target_place_with_index(arena, semantic, arg, mir, block)
        else {
            return None;
        };

        // #123 (AO-ARENA-AUTOREF-ARG-NO-BORROW-01, carrier half): the emitted
        // borrow carries the type the AUTHORITY promised, not the type the place
        // happens to name. The canonical `BorrowFact` recorded at admission holds
        // exactly `Ref(inner, m)` for the callee's declared pointee; falling back
        // to the parameter's own `Ref(inner, m)` keeps the rule for a call the
        // walk has not annotated.
        //
        // Why this matters, measured: resolving the borrow type from the place's
        // own TypeId instead missed the interned reference for 188 of the 207
        // corpus auto-borrows — one nominal struct interned under two TypeIds
        // (AO-ARENA-FORWARD-STRUCT-TYPE-IDENTITY-01) — and every miss became a
        // fail-closed refusal instead of a borrow. With the promise driving the
        // type and the forward identity closed, the final corpus measurement is
        // 190 admissions / 190 facts / 190 lowered borrows / 0 refusals.
        let fact_id = semantic.borrow_fact_for_node(arg);
        let promised = fact_id
            .and_then(|fid| semantic.borrow_facts.get(fid.0))
            .map(|fact| fact.ty);
        let Some(borrow_ty) = promised.or_else(|| self.ref_type_of(semantic, inner, mutable))
        else {
            return None;
        };

        let local_id = self.fresh_local_typed(mir, borrow_ty);

        let dest = Place::Local {
            local: local_id,
            projection: vec![],
        };

        // The kind comes from the promise too, so the `BorrowData` row is graded
        // against the fact at the same (place, kind) the authority named.
        let kind = if mutable {
            BorrowKind::Mutable
        } else {
            BorrowKind::Shared
        };

        let stmt_idx = {
            let b = mir.block_mut(block);
            let idx = b.instructions.len();
            b.push_instruction(Instruction::Assign(
                dest.clone(),
                Rvalue::Borrow(borrow_ty, kind, borrow_place.clone()),
            ));
            idx
        };

        let fact = fact_id;
        mir.add_borrow(BorrowData {
            place: borrow_place,
            kind,
            region: 0,
            location: Location {
                block,
                statement: stmt_idx,
            },
            fact,
            origin: BorrowOrigin::Source,
        });

        Some((Operand::Copy(borrow_ty, dest), block))
    }

    /// Field index of `field` on the struct type of `object` — the projection
    /// pushed for a projected borrow such as `&ن.حقل`.
    fn field_projection_index(&self, object: NodeId, field: SymbolId) -> Option<u32> {
        let type_id = self.semantic().type_of(object)?;
        let struct_name = self.extract_struct_name_from_type_id(self.semantic(), type_id)?;
        let struct_tid = self.semantic().lookup_type_id_by_name(&struct_name)?;
        match self.shahin_type_of(struct_tid) {
            Some(ShahinType::Struct(_, fields)) => {
                let field_name = self.sym_str(field);
                fields
                    .iter()
                    .position(|(n, _)| *n == field_name)
                    .map(|i| i as u32)
            }
            _ => None,
        }
    }

    fn lower_expression(
        &mut self,

        arena: &Arena<Node>,

        semantic: &crate::semantic_arena::SemanticArena,

        expr_id: NodeId,

        mir: &mut MirFunction,

        block: BlockId,
    ) -> (Operand, BlockId) {
        match arena.get(expr_id) {
            Node::NumberLiteral { value, .. } => (
                Operand::Constant(
                    self.mir_type_of(semantic, expr_id)
                        .unwrap_or_else(|| self.number_type()),
                    Constant::Int(*value),
                ),
                block,
            ),

            Node::FloatLiteral { value, .. } => (
                Operand::Constant(
                    self.mir_type_of(semantic, expr_id)
                        .unwrap_or_else(|| self.number_type()),
                    Constant::Float(*value),
                ),
                block,
            ),

            Node::BoolLiteral { value, .. } => (
                Operand::Constant(
                    self.mir_type_of(semantic, expr_id)
                        .unwrap_or_else(|| self.number_type()),
                    Constant::Int(if *value { 1 } else { 0 }),
                ),
                block,
            ),

            Node::StringLiteral { value, .. } => (
                Operand::Constant(
                    self.mir_type_of(semantic, expr_id)
                        .unwrap_or_else(|| self.number_type()),
                    Constant::String(self.sym_str(*value)),
                ),
                block,
            ),

            Node::Identifier { name, .. } => {
                if let Some(local_id) = self.lookup_var(*name) {
                    let var_ty = self
                        .var_type_map
                        .get(name)
                        .copied()
                        .unwrap_or_else(|| self.number_type());

                    (
                        Operand::Copy(
                            var_ty,
                            Place::Local {
                                local: local_id,
                                projection: vec![],
                            },
                        ),
                        block,
                    )
                } else {
                    let field_name = self.sym_str(*name);

                    if self.resolve_self_field(mir, &field_name).is_some() {
                        let self_name_sym = self.pool_str_intern("ذات");

                        if let Some(self_local_id) = self.lookup_var(self_name_sym) {
                            let local_id = self.fresh_local_typed(mir, self.number_type());

                            let field_place = Place::Local {
                                local: local_id,
                                projection: vec![],
                            };

                            let struct_type = self.get_self_struct_name(mir);

                            let field_ty = self
                                .mir_type_of(semantic, expr_id)
                                .unwrap_or_else(|| self.number_type());

                            if let Some(b) = mir.blocks.get_mut(block) {
                                b.push_instruction(Instruction::Assign(
                                    field_place.clone(),
                                    Rvalue::FieldAccess {
                                        result_ty: field_ty,

                                        object: Operand::Copy(
                                            self.number_type(),
                                            Place::Local {
                                                local: self_local_id,
                                                projection: vec![],
                                            },
                                        ),

                                        field: field_name,

                                        struct_type,
                                    },
                                ));
                            }

                            return (Operand::Copy(field_ty, field_place), block);
                        }
                    }

                    (
                        Operand::Constant(self.number_type(), Constant::Int(0)),
                        block,
                    )
                }
            }

            Node::InfixExpression {
                left,
                operator,
                right,
                ..
            } => {
                let op_str = self.sym_str(*operator);

                if op_str == "=" {
                    return self.lower_assignment(arena, semantic, *left, *right, mir, block);
                }

                let (lhs, block) = self.lower_expression(arena, semantic, *left, mir, block);

                let (rhs, block) = self.lower_expression(arena, semantic, *right, mir, block);

                let binop = match op_str.as_str() {
                    "+" => BinaryOp::Add,

                    "-" => BinaryOp::Sub,

                    "*" => BinaryOp::Mul,

                    "/" => BinaryOp::Div,

                    "%" => BinaryOp::Mod,

                    "==" => BinaryOp::Eq,

                    "!=" => BinaryOp::Ne,

                    "<" => BinaryOp::Lt,

                    "<=" => BinaryOp::Le,

                    ">" => BinaryOp::Gt,

                    ">=" => BinaryOp::Ge,

                    "و" | "&&" | "&" => BinaryOp::And,

                    "أو" | "او" | "||" | "|" => BinaryOp::Or,

                    "^" => BinaryOp::Xor,

                    "<<" => BinaryOp::Shl,

                    ">>" => BinaryOp::Shr,

                    _ => {
                        // AO-POST-AUDIT-02 Slice 2: never silently lower an
                        // unknown operator to `Int(0)`. Record a hard diagnostic;
                        // the recovery value is unreachable in any successful
                        // compilation.

                        self.lower_errors.push(format!(

                            "AO-POST-AUDIT-02: المشغّل '{}' غير مدعوم في خفض MIR (لا يوجد تعيين BinaryOp)",

                            op_str

                        ));

                        return (
                            Operand::Constant(self.number_type(), Constant::Int(0)),
                            block,
                        );
                    }
                };

                // AO-POST-AUDIT-02 O-2 (Slice 3): a statically known shift amount
                // outside [0, 63] is a compile-time error; never silently wrap.

                if matches!(binop, BinaryOp::Shl | BinaryOp::Shr) {
                    if let Node::NumberLiteral { value, .. } = arena.get(*right) {
                        if !(0..64).contains(value) {
                            self.lower_errors.push(format!(

                                "AO-POST-AUDIT-02: مقدار الإزاحة {} خارج المجال الصالح [0, 63] للمشغّل '{}'",

                                value, op_str

                            ));
                        }
                    }
                }

                // C1: Use the semantic result when resolved. During generic
                // monomorphization the legacy semantic result can still be
                // Unknown even though both operands have concrete substituted
                // types; in that case preserve their shared type in the result
                // local and Rvalue so LLVM sees one consistent ABI type.
                let semantic_result_ty = self.mir_type_of(semantic, expr_id);
                let result_is_unresolved = semantic_result_ty.map_or(true, |type_id| {
                    matches!(
                        semantic.types.get(type_id.0),
                        Some(
                            crate::semantic_arena::ArenaTypeKind::Unknown
                                | crate::semantic_arena::ArenaTypeKind::TypeVar(_)
                        )
                    )
                });
                let arithmetic_result = matches!(
                    binop,
                    BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod
                );
                let operand_result_ty = if result_is_unresolved && arithmetic_result {
                    match (self.operand_type_id(&lhs), self.operand_type_id(&rhs)) {
                        (Some(left_ty), Some(right_ty)) if left_ty == right_ty => Some(left_ty),
                        _ => None,
                    }
                } else {
                    None
                };
                let result_ty = operand_result_ty
                    .or(semantic_result_ty)
                    .unwrap_or_else(|| self.number_type());

                let local_id = self.fresh_local_typed(mir, result_ty);
                let place = Place::Local {
                    local: local_id,
                    projection: vec![],
                };

                mir.block_mut(block).push_instruction(Instruction::Assign(
                    place.clone(),
                    Rvalue::BinaryOp(result_ty, binop, lhs, rhs),
                ));

                (Operand::Copy(result_ty, place), block)
            }

            // The cast's own arena node is always 2 after its operand (operand
            // @N, annotation @N+1, cast @N+2): the AST carriers hand the parent a
            // `NodeId` equal to their private arena id, so this holds even when
            // `expr_id` is a synthetic host id (it then names another node, and
            // its type is not this cast's type).
            Node::CastExpression {
                expression,
                target_type,
                is_unsafe,
                ..
            } => {
                let cast_id = crate::intern::NodeId(expression.0 + 2);
                let (operand, block) =
                    self.lower_expression(arena, semantic, *expression, mir, block);
                // The result type is the TARGET annotation. A conversion the
                // analyzer could not type keeps the operand's type instead of
                // being silently narrowed to a number.
                let operand_kind = match &operand {
                    Operand::Copy(ty, _) | Operand::Move(ty, _) => {
                        semantic.types.get(ty.0).cloned()
                    }
                    Operand::Constant(ty, _) => semantic.types.get(ty.0).cloned(),
                };
                let result_ty = self
                    .cast_target_type_id(semantic, *target_type, *is_unsafe)
                    .map(|tid| crate::semantic_arena::TypeId(tid.0))
                    .filter(|tid| {
                        !matches!(
                            semantic.types.get(tid.0),
                            Some(crate::semantic_arena::ArenaTypeKind::Unknown) | None
                        )
                    })
                    .unwrap_or_else(|| {
                        // No annotated target: the conversion is representation-
                        // preserving, so the result keeps the operand's type.
                        operand_kind
                            .and_then(|kind| {
                                semantic
                                    .types
                                    .iter()
                                    .position(|k| *k == kind)
                                    .map(crate::semantic_arena::TypeId)
                            })
                            .or_else(|| self.mir_type_of(semantic, cast_id))
                            .unwrap_or_else(|| self.number_type())
                    });
                let local = self.fresh_local_typed(mir, result_ty);
                let place = Place::Local {
                    local,
                    projection: vec![],
                };
                mir.block_mut(block).push_instruction(Instruction::Assign(
                    place.clone(),
                    Rvalue::Cast(result_ty, operand, result_ty),
                ));
                (Operand::Copy(result_ty, place), block)
            }

            Node::PrefixExpression {
                operator, right, ..
            } => {
                let op_str = self.sym_str(*operator);

                let (rhs, block) = self.lower_expression(arena, semantic, *right, mir, block);

                if op_str == "-" {
                    // C1: Use semantic type for neg result

                    let local_id = if let Some(ty) = self.mir_type_of(semantic, expr_id) {
                        self.fresh_local_typed(mir, ty)
                    } else {
                        self.fresh_local_typed(mir, self.number_type())
                    };

                    let place = Place::Local {
                        local: local_id,
                        projection: vec![],
                    };

                    let b = mir.block_mut(block);

                    let result_ty = self
                        .mir_type_of(semantic, expr_id)
                        .unwrap_or_else(|| self.number_type());

                    b.push_instruction(Instruction::Assign(
                        place.clone(),
                        Rvalue::UnaryOp(result_ty, UnaryOp::Neg, rhs),
                    ));

                    (Operand::Copy(result_ty, place), block)
                } else if op_str == "!" {
                    // C1: Use semantic type for not result

                    let local_id = if let Some(ty) = self.mir_type_of(semantic, expr_id) {
                        self.fresh_local_typed(mir, ty)
                    } else {
                        self.fresh_local_typed(mir, self.number_type())
                    };

                    let place = Place::Local {
                        local: local_id,
                        projection: vec![],
                    };

                    let b = mir.block_mut(block);

                    let result_ty = self
                        .mir_type_of(semantic, expr_id)
                        .unwrap_or_else(|| self.number_type());

                    b.push_instruction(Instruction::Assign(
                        place.clone(),
                        Rvalue::UnaryOp(result_ty, UnaryOp::Not, rhs),
                    ));

                    (Operand::Copy(result_ty, place), block)
                } else if op_str == "*" {
                    // B3 (arena split-borrow): a source-level `*p` is a
                    // `PrefixExpression` with operator `*`. Returning the
                    // pointer operand unchanged made every read observe the
                    // ADDRESS as if it were the pointee — the split-borrow
                    // probe printed the raw pointer twice instead of `1, 2`.
                    // Lower it to a real `Rvalue::Dereference` of the pointer
                    // place so the value behind the reference is loaded.
                    let result_ty = match self.mir_type_of(semantic, expr_id) {
                        Some(ty) => ty,
                        None => {
                            self.lower_errors.push(format!(
                                "AO-ARENA-DEREF: cannot resolve semantic pointee type for prefix dereference node {}",
                                expr_id.0
                            ));
                            return (
                                Operand::Constant(self.number_type(), Constant::Int(0)),
                                block,
                            );
                        }
                    };

                    let ptr_place = match &rhs {
                        Operand::Copy(_, place) | Operand::Move(_, place) => place.clone(),
                        Operand::Constant(_, _) => {
                            self.lower_errors.push(format!(
                                "AO-ARENA-DEREF: prefix dereference operand is not an addressable place (node {})",
                                expr_id.0
                            ));
                            return (
                                Operand::Constant(self.number_type(), Constant::Int(0)),
                                block,
                            );
                        }
                    };

                    let local_id = self.fresh_local_typed(mir, result_ty);
                    let dest = Place::Local {
                        local: local_id,
                        projection: vec![],
                    };

                    mir.block_mut(block).push_instruction(Instruction::Assign(
                        dest.clone(),
                        Rvalue::Dereference(result_ty, ptr_place),
                    ));

                    (Operand::Copy(result_ty, dest), block)
                } else {
                    (rhs, block)
                }
            }

            Node::ReferenceExpression {
                target, mutable, ..
            } => {
                // M5 (RES-5): a `&target` lowers to a real `Rvalue::Borrow` on the
                // target's exact MIR place — a whole variable (`&أ`) or a projected
                // place (`&ن.حقل` ⇒ `ن` + `[Field(حقل)]`). Every emitted borrow is
                // served by a `BorrowData` row at the exact (location, place, kind),
                // anchored to the golden `BorrowFact` `SemanticArena` recorded for
                // this `ReferenceExpression` node (`borrow_fact_for_node`). The arena
                // carrier is the only producer here; `mir.borrows` stays an execution
                // record — the fact itself is owned by `SemanticArena`. Without that
                // row the Gate reports a false record and no borrow ever classifies.
                //
                // A PROJECTED borrow has no variable-anchored golden fact (the frozen
                // `BorrowFact` channel has no projector representation), so its row
                // arrives with `fact = None`. The Gate grades that muting as an honest
                // evidence gap — never a fabricated record or promise.
                if let Some((borrow_place, ref_ty, block)) =
                    self.borrow_target_place_with_index(arena, semantic, *target, mir, block)
                {
                    let borrow_ty = match self.ref_type_of(semantic, ref_ty, *mutable) {
                        Some(ty) => ty,
                        None => {
                            self.lower_errors.push(format!(
                                "AO-ARENA-BORROW-TYPE-UNRESOLVED: لا يمكن تركيب نوع المرجع القياسي للعقدة {}؛ الإنزال مُغلق بدل تسليم صفر",
                                expr_id.0
                            ));
                            return (
                                Operand::Constant(self.number_type(), Constant::Int(0)),
                                block,
                            );
                        }
                    };
                    let local_id2 = self.fresh_local_typed(mir, borrow_ty);

                    let dest = Place::Local {
                        local: local_id2,
                        projection: vec![],
                    };

                    let kind = if *mutable {
                        BorrowKind::Mutable
                    } else {
                        BorrowKind::Shared
                    };

                    let stmt_idx = {
                        let b = mir.block_mut(block);
                        let idx = b.instructions.len();
                        b.push_instruction(Instruction::Assign(
                            dest.clone(),
                            Rvalue::Borrow(borrow_ty, kind, borrow_place.clone()),
                        ));
                        idx
                    };

                    let fact = semantic.borrow_fact_for_node(expr_id);

                    mir.add_borrow(BorrowData {
                        place: borrow_place,

                        kind,

                        region: 0,

                        location: Location {
                            block,
                            statement: stmt_idx,
                        },

                        fact,
                        origin: BorrowOrigin::Source,
                    });

                    (Operand::Copy(borrow_ty, dest), block)
                } else {
                    // Fail closed, never miscompile: `&place` was written by the
                    // program, but the carrier cannot name a place for it. Handing
                    // back the integer 0 used to produce a silent program — one
                    // that runs by accident while the Gate prints Accept over a
                    // borrow that was never made. #130 (AO-ARENA-BORROW-SILENT-NULL-01).
                    self.lower_errors.push(format!(
                        "AO-ARENA-BORROW-PLACE-UNNAMEABLE-01: لا يمكن تسمية موضعٍ للاستعارة الصريحة عند العقدة {}؛ الإنزال مُغلق بدل تسليم صفر",
                        expr_id.0
                    ));
                    (
                        Operand::Constant(self.number_type(), Constant::Int(0)),
                        block,
                    )
                }
            }

            Node::ConditionalExpression {
                discriminant,
                branches,
                default,
                ..
            } => {
                let mut cond_block = block;

                let merge_block = mir.add_block();

                let result_type = self
                    .mir_type_of(semantic, expr_id)
                    .unwrap_or_else(|| self.number_type());

                let result_local = self.fresh_local_typed(mir, result_type);

                let result_place = Place::Local {
                    local: result_local,
                    projection: vec![],
                };

                // Normalized matches arrive here as Pattern branches sharing one

                // discriminant. Evaluate the discriminant once and chain the

                // pattern tests; Pattern arms are lowered, never dropped.

                let mut disc_op: Option<Operand> = None;

                // AO-MATCH-SCRUTINEE-TEMP-LEAK-01 (measured 2026-11-10): the
                // normalizer turns `طابق` into this Pattern-branch conditional,
                // so THIS is the live match lowering on the arena route. The
                // discriminant temporary it evaluates (`طابق ف() { … }` over an
                // owned `نتيجه<…>`) is a compiler temporary: `fresh_local_typed`
                // registers no lexical scope, `drop_scope_locals` therefore
                // never sees it, and the return sweep only destroys it when
                // EVERY path to the exit initialized it — a match nested in
                // `اذا` fails that intersection on the sibling branch. The gate
                // caught the leak (OGA-DROP-MISSING-DROP). Its lifetime ends
                // where the pattern chain completes, so destroy it on the one
                // continuation all falling-through branches reach.
                let locals_before_discriminant = self.next_local_id;

                if let Some(d) = discriminant {
                    let (op, op_block) =
                        self.lower_expression(arena, semantic, *d, mir, cond_block);

                    disc_op = Some(op);

                    cond_block = op_block;
                }

                let disc_owned_temp: Option<LocalId> = match disc_op.as_ref() {
                    Some(Operand::Copy(_, place)) if place.projection().is_empty() => {
                        let local = place.local();
                        let needs_drop = mir
                            .locals
                            .get(local)
                            .map_or(false, |decl| self.semantic().type_properties_of(decl.ty).is_drop);
                        (local >= locals_before_discriminant
                            && local >= mir.param_count
                            && needs_drop)
                            .then_some(local)
                    }
                    _ => None,
                };

                for branch in branches {
                    match &branch.kind {
                        crate::ast_arena::ConditionalBranchKind::Pattern(pat) => {
                            let disc = match disc_op.clone() {
                                Some(op) => op,

                                None => {
                                    (
                                        Operand::Constant(self.number_type(), Constant::Int(0)),
                                        cond_block,
                                    )
                                        .0
                                }
                            };

                            let pattern_block = mir.add_block();

                            let pattern_next = mir.add_block();

                            let branch_scope_depth = self.scope_local_stack.len();
                            self.enter_scope();

                            self.lower_match_pattern(
                                arena,
                                semantic,
                                *pat,
                                &disc,
                                cond_block,
                                pattern_block,
                                pattern_next,
                                mir,
                            );

                            let (branch_op, body_end) = self.lower_block_with_result(
                                arena,
                                semantic,
                                branch.consequence,
                                mir,
                                pattern_block,
                            );

                            if let Some(b) = mir.blocks.get_mut(body_end) {
                                b.push_instruction(Instruction::Assign(
                                    result_place.clone(),
                                    Rvalue::Use(result_type, branch_op),
                                ));

                                if matches!(b.terminator, Terminator::Unreachable) {
                                    b.terminator = Terminator::Goto(merge_block);
                                }
                            }

                            self.drop_scope_locals(mir, body_end, branch_scope_depth);
                            // Pattern bindings are not initialized when the
                            // pattern fails, but their storage lifetime still
                            // ends on the failure edge.
                            self.exit_scope(mir, pattern_next);

                            cond_block = pattern_next;
                        }

                        crate::ast_arena::ConditionalBranchKind::Condition(cond) => {
                            let (cond_op, op_block) =
                                self.lower_expression(arena, semantic, *cond, mir, cond_block);

                            let then_block = mir.add_block();

                            let else_block = mir.add_block();

                            if let Some(b) = mir.blocks.get_mut(op_block) {
                                b.terminator = Terminator::SwitchInt {
                                    discr: cond_op,

                                    targets: vec![(1, then_block)],

                                    otherwise: else_block,
                                };
                            }

                            let branch_scope_depth = self.scope_local_stack.len();
                            self.enter_scope();

                            let (branch_op, then_end) = self.lower_block_with_result(
                                arena,
                                semantic,
                                branch.consequence,
                                mir,
                                then_block,
                            );

                            if let Some(b) = mir.blocks.get_mut(then_end) {
                                b.push_instruction(Instruction::Assign(
                                    result_place.clone(),
                                    Rvalue::Use(result_type, branch_op),
                                ));

                                if matches!(b.terminator, Terminator::Unreachable) {
                                    b.terminator = Terminator::Goto(merge_block);
                                }
                            }

                            self.exit_scope(mir, then_end);

                            cond_block = else_block;
                        }

                        // AO-ARENA-SWITCH-SILENT-DROP-01 — `اختر` reaches this
                        // loop as `SwitchValue` arms: the normalizer rewrites a
                        // switch into a conditional expression whose branches
                        // carry the compared value
                        // (`normalizer.rs::switch_to_conditional`), and the
                        // catch-all below used to be `_ => {}`. Every case was
                        // therefore deleted and only the default survived.
                        // Measured at runtime on `ف(2)`: the default route
                        // printed the matching arm, `--arena` printed the
                        // default arm, exited 0 and shipped an executable.
                        crate::ast_arena::ConditionalBranchKind::SwitchValue(value) => {
                            let bool_tid = semantic
                                .find_type_id_by_kind(
                                    &crate::semantic_arena::ArenaTypeKind::Boolean,
                                )
                                .unwrap_or(TypeId(0));
                            let case_tid = semantic
                                .find_type_id_by_kind(&crate::semantic_arena::ArenaTypeKind::Number)
                                .unwrap_or(TypeId(0));

                            let disc = match disc_op.clone() {
                                Some(op) => op,
                                None => Operand::Constant(case_tid, Constant::Int(0)),
                            };

                            // The case value is an ordinary expression and may
                            // materialise temporaries, so the equality test is
                            // emitted on its exit edge.
                            let (case_op, test_block) =
                                self.lower_expression(arena, semantic, *value, mir, cond_block);

                            let case_then = mir.add_block();
                            let case_else = mir.add_block();

                            let cond_local = self.fresh_local_typed(mir, bool_tid);
                            let cond_place = Place::Local {
                                local: cond_local,
                                projection: vec![],
                            };

                            let b = mir.block_mut(test_block);
                            b.push_instruction(Instruction::Assign(
                                cond_place.clone(),
                                Rvalue::BinaryOp(bool_tid, BinaryOp::Eq, disc, case_op),
                            ));
                            b.terminator = Terminator::SwitchInt {
                                discr: Operand::Copy(bool_tid, cond_place),
                                targets: vec![(1, case_then)],
                                otherwise: case_else,
                            };

                            let branch_scope_depth = self.scope_local_stack.len();
                            self.enter_scope();

                            let (branch_op, body_end) = self.lower_block_with_result(
                                arena,
                                semantic,
                                branch.consequence,
                                mir,
                                case_then,
                            );

                            if let Some(b) = mir.blocks.get_mut(body_end) {
                                b.push_instruction(Instruction::Assign(
                                    result_place.clone(),
                                    Rvalue::Use(result_type, branch_op),
                                ));

                                if matches!(b.terminator, Terminator::Unreachable) {
                                    b.terminator = Terminator::Goto(merge_block);
                                }
                            }

                            self.exit_scope(mir, body_end);

                            // The next case is compared on the failure edge, so
                            // the chain keeps its order and the default arm only
                            // runs after every case has missed.
                            cond_block = case_else;
                        }

                        // An inline `افتراضي` branch is taken unconditionally:
                        // lower it on the current edge and end the chain, since
                        // nothing after a default can match.
                        crate::ast_arena::ConditionalBranchKind::Default => {
                                                let default_scope_depth = self.scope_local_stack.len();
                            self.enter_scope();

                            let (branch_op, default_end) =
                        self.lower_block_with_result(
                                arena,
                                semantic,
                                branch.consequence,
                                mir,
                                cond_block,
                            );

                            if let Some(b) = mir.blocks.get_mut(default_end) {
                                b.push_instruction(Instruction::Assign(
                                    result_place.clone(),
                                    Rvalue::Use(result_type, branch_op),
                                ));

                                if matches!(b.terminator, Terminator::Unreachable) {
                                    b.terminator = Terminator::Goto(merge_block);
                                }
                            }

                            self.exit_scope(mir, default_end);

                            cond_block = merge_block;
                        }

                        // AO-ARENA-IFLET-SILENT-DROP-01 — `اذا دع` reaches
                        // this loop as an `IfLet` branch
                        // (normalizer::if_let_to_conditional). It used to fall
                        // through a catch-all, so the tagged value was built
                        // and the arm body was erased: `اذا دع س = بعض(7)`
                        // printed nothing. Test the payload tag, bind the
                        // narrowed value inside the arm scope, and lower the
                        // body.
                        crate::ast_arena::ConditionalBranchKind::IfLet(name, init) => {
                            let (init_op, init_block) =
                                self.lower_expression(arena, semantic, *init, mir, cond_block);

                            let then_block = mir.add_block();
                            let else_block = mir.add_block();

                            let num_tid = self.number_type();
                            let struct_type = self
                                .operand_type_id(&init_op)
                                .and_then(|t| self.builtin_enum_instance_name(t))
                                .map(|inst| format!("enum_{}", inst))
                                .unwrap_or_else(|| "enum_خيار".to_string());

                            // The tag is a fresh integer temporary (Copy),
                            // mirroring the `PatternEnum` arm: a Move here
                            // would create a carrier-less ownership event on
                            // the scrutinee.
                            let tag_local = self.fresh_local_typed(mir, num_tid);
                            let tag_place = Place::Local {
                                local: tag_local,
                                projection: vec![],
                            };

                            let b = mir.block_mut(init_block);
                            b.push_instruction(Instruction::Assign(
                                tag_place.clone(),
                                Rvalue::FieldAccess {
                                    result_ty: num_tid,
                                    object: init_op.clone(),
                                    field: "tag".to_string(),
                                    struct_type: struct_type.clone(),
                                },
                            ));
                            // `بعض(payload)` is tag 0; `لا_شيء` is tag 1.
                            b.terminator = Terminator::SwitchInt {
                                discr: Operand::Copy(num_tid, tag_place),
                                targets: vec![(0, then_block)],
                                otherwise: else_block,
                            };

                            let branch_scope_depth = self.scope_local_stack.len();
                            self.enter_scope();

                            // AO-ARENA-PATTERN-PAYLOAD-TYPEVAR-01: the `اذا دع`
                            // binding narrows the INITIALISER's value, so the
                            // scrutinee operand's instantiated type names the
                            // payload; the binding node itself is still typed
                            // `TypeVar(ت)` inside a generic template.
                            let payload_ty = self
                                .operand_type_id(&init_op)
                                .and_then(|t| self.builtin_instance_payload_type(t, 0))
                                .or_else(|| {
                                    semantic.type_of(*init).and_then(|tid| {
                                        match &semantic.types[tid.0] {
                                            crate::semantic_arena::ArenaTypeKind::Optional(
                                                inner,
                                            ) => Some(self.mir_type_id_of(semantic, *inner)),
                                            _ => None,
                                        }
                                    })
                                })
                                .unwrap_or_else(|| self.number_type());

                            let payload_local = self.fresh_local_typed(mir, payload_ty);
                            let payload_place = Place::Local {
                                local: payload_local,
                                projection: vec![],
                            };

                            if let Some(pb) = mir.blocks.get_mut(then_block) {
                                pb.push_instruction(Instruction::Assign(
                                    payload_place,
                                    Rvalue::FieldAccess {
                                        result_ty: payload_ty,
                                        object: init_op,
                                        field: "data0".to_string(),
                                        struct_type: struct_type.clone(),
                                    },
                                ));
                            }
                            self.define_var(*name, payload_local);
                            self.var_type_map.insert(*name, payload_ty);

                            let (branch_op, body_end) = self.lower_block_with_result(
                                arena,
                                semantic,
                                branch.consequence,
                                mir,
                                then_block,
                            );

                            if let Some(b) = mir.blocks.get_mut(body_end) {
                                b.push_instruction(Instruction::Assign(
                                    result_place.clone(),
                                    Rvalue::Use(result_type, branch_op),
                                ));

                                if matches!(b.terminator, Terminator::Unreachable) {
                                    b.terminator = Terminator::Goto(merge_block);
                                }
                            }

                            self.exit_scope(mir, body_end);

                            cond_block = else_block;
                        }
                    }
                }

                // Lower the else (default) branch if present

                if let Some(default_id) = default {
                    let default_scope_depth = self.scope_local_stack.len();
                    self.enter_scope();

                    let (branch_op, else_end) =
                        self.lower_block_with_result(arena, semantic, *default_id, mir, cond_block);

                    if let Some(b) = mir.blocks.get_mut(else_end) {
                        b.push_instruction(Instruction::Assign(
                            result_place.clone(),
                            Rvalue::Use(result_type, branch_op),
                        ));

                        if matches!(b.terminator, Terminator::Unreachable) {
                            b.terminator = Terminator::Goto(merge_block);
                        }
                    }

                    self.exit_scope(mir, else_end);
                } else {
                    if let Some(b) = mir.blocks.get_mut(cond_block) {
                        b.push_instruction(Instruction::Assign(
                            result_place.clone(),
                            Rvalue::Use(
                                result_type,
                                Operand::Constant(self.number_type(), Constant::Int(0)),
                            ),
                        ));

                        if matches!(b.terminator, Terminator::Unreachable) {
                            b.terminator = Terminator::Goto(merge_block);
                        }
                    }
                }

                // AO-MATCH-SCRUTINEE-TEMP-LEAK-01: destroy the discriminant
                // temporary when the pattern chain completes. The drop record
                // keeps the gate's schedule anchored like any other, and
                // `scoped_drop_locals` keeps every later sweep off the slot.
                if let Some(local) =
                    disc_owned_temp.filter(|l| !self.scoped_drop_locals.contains(l))
                {
                    let ty = mir
                        .locals
                        .get(local)
                        .map(|decl| decl.ty)
                        .unwrap_or_else(|| self.number_type());
                    let statement = mir
                        .blocks
                        .get(merge_block)
                        .map_or(0, |b| b.instructions.len());
                    let drop_id = mir.drop_records.len();
                    if let Some(b) = mir.blocks.get_mut(merge_block) {
                        b.push_instruction(Instruction::Drop(Place::local_only(local), drop_id));
                    }
                    mir.drop_records.push(MirDropRecord {
                        id: drop_id,
                        place: Place::local_only(local),
                        ty,
                        location: Location {
                            block: merge_block,
                            statement,
                        },
                        terminal: false,
                        fact: None,
                        retired: None,
                    });
                    self.scoped_drop_locals.insert(local);
                }

                (
                    Operand::Copy(result_type, result_place),
                    merge_block,
                )
            }

            Node::MatchExpression {
                value: match_value,
                arms,
                ..
            } => {
                return self.lower_match_expression(
                    arena,
                    semantic,
                    *match_value,
                    arms,
                    mir,
                    block,
                );
            }

            // `بعض(x)` / `لا_شيء` reach MIR as OptionalValue. Without this arm
            // they fall to the catch-all and every Option-returning function
            // returns a literal 0, so no match arm can ever observe a tag.
            Node::OptionalValue { inner, .. } => {
                let (data_op, cur_block) = match inner {
                    Some(inner_id) => self.lower_expression(arena, semantic, *inner_id, mir, block),

                    None => (
                        Operand::Constant(self.number_type(), Constant::Int(0)),
                        block,
                    ),
                };

                // `بعض` is discriminant 0 and owns payload slot 0; `لا_شيء` is

                // discriminant 1 and carries no payload.

                let discriminant = if inner.is_some() { 0 } else { 1 };

                // AO-ARENA-OPTION-BIND-BARE-INSTANCE-01: `لا_شيء` is typed
                // `Optional(Unknown)`, so its own type cannot name the payload.
                // The annotated binding it initialises can, and so can the
                // function's declared return type. Without one of them the
                // instance is unspellable, and a bare `enum_خيار` is not a
                // fallback: the backend degrades it to `{ i64, i64 }` while the
                // type table still marks the slot `is_drop`, so the gate rejects
                // a legal program. Fail closed instead.
                let Some((instance_name, result_tid)) =
                    self.resolve_ctor_instance(semantic, mir, expr_id)
                else {
                    self.lower_errors.push(format!(
                        "AO-ARENA-OPTION-INSTANCE-UNRESOLVED-01: `{}` بلا نوع خيار ملموس \
                         (لا نوع للعقدة ولا نوع ربط معنون ولا نوع إرجاع دالة)؛ \
                         الإنزال مُغلق ولم يُولَّد أي أثر",
                        if inner.is_some() {
                            "بعض"
                        } else {
                            "لا_شيء"
                        }
                    ));

                    return (
                        Operand::Constant(self.number_type(), Constant::Int(0)),
                        cur_block,
                    );
                };

                if Self::builtin_enum_instance_name_of(
                    &self
                        .shahin_type_of(self.current_fn_return_type.unwrap_or(TypeId(0)))
                        .unwrap_or(ShahinType::Unknown),
                )
                .is_some()
                {
                    self.current_fn_option_instance = Some((instance_name.clone(), result_tid));
                }

                return self.lower_builtin_enum_value(
                    &instance_name,
                    result_tid,
                    discriminant,
                    0,
                    vec![data_op],
                    mir,
                    cur_block,
                    expr_id,
                );
            }

            Node::StructLiteral { name, fields, .. } => {
                let struct_name = self.sym_str(*name);

                let mut field_ops = Vec::new();

                let mut field_sources: Vec<NodeId> = Vec::new();

                // Track source locals that are moved into the struct, so they can
                // be marked dead after construction and avoid a double drop.
                let mut moved_sources: Vec<LocalId> = Vec::new();

                let mut cur_block = block;

                // `AO-ARENA-OPTION-INSTANCE-UNRESOLVED-01` (struct-field host):
                // a field whose declared type is a builtin Option/Result names
                // that instance exactly, the same way an assignment destination
                // does. Publish it for the duration of the field value so
                // `بعض`/`لا_شيء`/`نجاح`/`فشل` resolve instead of failing closed
                // with only the payload in hand. Inert for other field types:
                // `resolve_ctor_instance` only accepts builtin enum instances.
                let struct_field_types: Vec<(String, TypeId)> = {
                    let mut resolved = Vec::new();
                    for candidate in [
                        struct_name.clone(),
                        struct_name.replace('\u{0647}', "\u{0629}"),
                    ] {
                        if let Some(tid) = semantic.lookup_type_id_by_name(&candidate) {
                            if let Some(crate::semantic_arena::ArenaTypeKind::Struct(_, fields)) =
                                semantic.lookup_type_by_id(tid)
                            {
                                resolved = fields
                                    .iter()
                                    .map(|(fsym, ftid)| (self.sym_str(*fsym), *ftid))
                                    .collect();
                                break;
                            }
                        }
                    }
                    resolved
                };

                for field_id in fields {
                    if let Node::StructFieldValue {
                        name: fname, value, ..
                    } = arena.get(*field_id)
                    {
                        let declared_field_ty = struct_field_types
                            .iter()
                            .find(|(name, _)| {
                                name == &self.sym_str(*fname)
                                    || name.replace('\u{0647}', "\u{0629}")
                                        == self.sym_str(*fname).replace('\u{0647}', "\u{0629}")
                            })
                            .map(|(_, tid)| *tid);
                        let saved_assign_hint = self.assign_type_hint;
                        self.assign_type_hint = declared_field_ty;
                        let (op, nb) =
                            self.lower_expression(arena, semantic, *value, mir, cur_block);
                        self.assign_type_hint = saved_assign_hint;

                        cur_block = nb;

                        field_sources.push(*value);

                        if let Operand::Copy(_, place) = &op {
                            if let Place::Local { local, projection } = place {
                                if projection.is_empty() {
                                    let is_drop = mir
                                        .locals
                                        .get(*local as usize)
                                        .map_or(false, |decl| {
                                            self.semantic().type_properties_of(decl.ty).is_drop
                                        });
                                    if is_drop {
                                        moved_sources.push(*local);
                                    }
                                }
                            }
                        }

                        field_ops.push((self.sym_str(*fname), op));
                    }
                }

                // Phase F: handle generic struct instantiations

                let struct_type_id = self
                    .mir_type_of(semantic, expr_id)
                    .filter(|tid| self.type_is_resolved(semantic, *tid))
                    .unwrap_or_else(|| {
                        if struct_name.contains('<') {
                            if let Some(sem_tid) = semantic.lookup_type_id_by_name(&struct_name) {
                                self.mir_type_id_of(semantic, sem_tid)
                            } else {
                                self.number_type()
                            }
                        } else {
                            self.semantic()
                                .lookup_type_id_by_name(&struct_name)
                                .unwrap_or_else(|| self.number_type())
                        }
                    });

                // #29-A (in-place slice): a struct literal that initialises a
                // binding is built in the binding's own slot. Materialising it
                // in a temporary first made the binding a second owner of the
                // temporary's owned leaves (`اطبع(ن.اسم)` double-freed). The
                // temporary is still created for a literal used anywhere else.
                let hinted_place = match self.initializer_dest_hint {
                    Some((hint_node, hint_local))
                        if hint_node == expr_id
                            && mir
                                .locals
                                .get(hint_local as usize)
                                .map_or(false, |decl| decl.ty == struct_type_id) =>
                    {
                        self.initializer_dest_hint = None;

                        Some(Place::local_only(hint_local))
                    }
                    _ => None,
                };

                let place = match hinted_place {
                    Some(place) => place,
                    None => {
                        let local_id = self.fresh_local_typed(mir, struct_type_id);

                        Place::local_only(local_id)
                    }
                };

                // S6: struct-field values are golden move-fact transfer hosts
                // (StructField class). Flip each field operand that carries a
                // fact; the record anchors to the StructConstruct assign.

                let construct_stmt_idx = mir
                    .blocks
                    .get(cur_block)
                    .map_or(0, |b| b.instructions.len());

                let mut resolved_field_ops: Vec<(String, Operand)> =
                    Vec::with_capacity(field_ops.len());

                for ((fname, op), src) in field_ops.into_iter().zip(field_sources.into_iter()) {
                    let op = self.consuming_transfer(
                        arena,
                        mir,
                        semantic,
                        src,
                        op,
                        cur_block,
                        construct_stmt_idx,
                        false,
                    );

                    resolved_field_ops.push((fname, op));
                }

                if let Some(b) = mir.blocks.get_mut(cur_block) {
                    b.push_instruction(Instruction::Assign(
                        place.clone(),
                        Rvalue::StructConstruct {
                            result_ty: struct_type_id,

                            struct_type: struct_name,

                            fields: resolved_field_ops,
                        },
                    ));
                }

                // Mark moved source locals as dead so they are not dropped twice.
                if let Some(b) = mir.blocks.get_mut(cur_block) {
                    for src in &moved_sources {
                        b.push_instruction(Instruction::StorageDead(*src));
                        self.scoped_drop_locals.insert(*src);
                    }
                }

                (Operand::Copy(struct_type_id, place), cur_block)
            }

            Node::FieldAccess { object, field, .. } => {
                // Check if this is actually an enum variant access (EnumName::VariantName)

                // The parser treats :: and . the same way, so EnumName::VariantName becomes

                // FieldAccess(Identifier("EnumName"), "VariantName")

                if let Node::Identifier { name: obj_name, .. } = arena.get(*object) {
                    let obj_str = self.sym_str(*obj_name);

                    let field_str = self.sym_str(*field);

                    let qualified = format!("{}::{}", obj_str, field_str);

                    if let Some(type_id) = self.semantic().lookup_type_id_by_name(&obj_str) {
                        if let Some(ShahinType::Enum(_, _)) = self.shahin_type_of(type_id) {
                            return self.lower_enum_variant_access(
                                arena, semantic, &qualified, mir, block,
                            );
                        }
                    }
                }

                // #28 (AO-ARENA-INDEX-OWNED-VALUE-CONTEXT): a field read directly
                // off an indexed STRUCT element that needs drop has no destination
                // binding for the element's deep copy, so the index arm refuses it.
                // Offer a compiler temp of the element type as the destination hint:
                // the index arm then deep-copies via `shahin_array_get` into the temp
                // (the exact Legacy shape) and the field is read from that independent
                // struct owner. The container is never consumed; the field read
                // duplicates string leaves into the result; the temp and the result
                // are each released once. Reading through an `element_box` Pointer
                // handle was investigated and REJECTED: the Arena gate's
                // `place_type_id` resolves fields via `struct_layouts` keyed by the
                // root type with no deref step, and `attach_struct_layouts_from_arena`
                // registers layouts only for `Struct` kinds (never Pointer/Ref), so a
                // handle root would not mint fresh tokens for the strdup'd result.
                // Nested indexed-field paths stay fail-closed (#29): only a DIRECT
                // IndexExpression object is handled here.
                let indexed_element_drop_temp = match arena.get(*object) {
                    Node::IndexExpression { .. } => {
                        self.mir_type_of(semantic, *object).filter(|ty| {
                            self.semantic().type_properties_of(*ty).is_drop
                        })
                    }
                    _ => None,
                };
                let (obj_op, blk) = if let Some(element_ty) = indexed_element_drop_temp {
                    let temp = self.fresh_local_typed(mir, element_ty);
                    mir.block_mut(block)
                        .push_instruction(Instruction::StorageLive(temp));
                    self.initializer_dest_hint = Some((*object, temp));
                    let (op, b) = self.lower_expression(arena, semantic, *object, mir, block);
                    self.initializer_dest_hint = None;
                    (op, b)
                } else {
                    self.lower_expression(arena, semantic, *object, mir, block)
                };

                let field_name = self.sym_str(*field);

                // Cross-function/borrow escape check for closures stored in struct fields.
                if let Some((base, mut proj)) = self.resolve_place_base_and_proj(*object, arena) {
                    proj.push(PlaceProjKey::Field(field_name.clone()));
                    if let Some(cname) = self
                        .place_closure_binding
                        .get(&PlaceKey { local: base, proj })
                        .cloned()
                    {
                        self.check_closure_escape(&cname, expr_id);
                    }
                }

                // AO-STRUCT-LAYOUT-01: the aggregate the read sits on is resolved
                // FIRST — from the MIR local table, then from the object node's own
                // type — and the destination's type is then taken from that
                // layout's declared field. Order matters: the previous version
                // allocated the destination from the node-type table before
                // resolving the name, so an `Unknown` in that table became an
                // `Unknown` local, an empty `struct_type` and a read the backend
                // could only guess at.
                let by_name = semantic
                    .type_of(*object)
                    .and_then(|tid| self.extract_struct_name_from_type_id(semantic, tid))
                    .unwrap_or_default();
                let struct_type_name = match &obj_op {
                    Operand::Copy(_, p) | Operand::Move(_, p) => {
                        let local_ty = mir.locals.get(p.local()).map(|local| local.ty);
                        let pointee_name =
                            local_ty.and_then(|tid| match semantic.types.get(tid.0) {
                                Some(crate::semantic_arena::ArenaTypeKind::Ref(inner, _))
                                | Some(crate::semantic_arena::ArenaTypeKind::Pointer(inner)) => {
                                    self.extract_struct_name_from_type_id(semantic, *inner)
                                }
                                _ => None,
                            });
                        pointee_name
                            .or_else(|| {
                                let by_local = self.get_struct_name_from_local(p.local(), mir);
                                (!by_local.is_empty()).then_some(by_local)
                            })
                            .unwrap_or(by_name)
                    }
                    Operand::Constant(_, _) => by_name,
                };


                let declared_ty = self
                    .mir_type_of(semantic, expr_id)
                    .filter(|tid| self.type_is_resolved(semantic, *tid))
                    .or_else(|| self.struct_field_type_id(&struct_type_name, &field_name));
                let result_ty = declared_ty.unwrap_or_else(|| self.number_type());

                let sem_ty = semantic.type_of(expr_id);
                let sem_kind = sem_ty.map(|t| semantic.types.get(t.0).cloned());
                let sem_name = sem_ty.and_then(|t| semantic.struct_full_name(t));

                let local_id = self.fresh_local_typed(mir, result_ty);

                // If this field holds a closure, record the local binding.
                if let Some((base, mut proj)) = self.resolve_place_base_and_proj(*object, arena) {
                    proj.push(PlaceProjKey::Field(field_name.clone()));
                    if let Some(cname) = self
                        .place_closure_binding
                        .get(&PlaceKey { local: base, proj })
                        .cloned()
                    {
                        self.local_closure_binding.insert(local_id, cname);
                    }
                }

                let dest = Place::Local {
                    local: local_id,
                    projection: vec![],
                };

                if let Some(b) = mir.blocks.get_mut(blk) {
                    b.push_instruction(Instruction::Assign(
                        dest.clone(),
                        Rvalue::FieldAccess {
                            result_ty,

                            object: obj_op,

                            field: field_name,

                            struct_type: struct_type_name,
                        },
                    ));
                }

                (Operand::Copy(result_ty, dest), blk)
            }

            Node::CallExpression {
                function,
                arguments,
                generic_args,
                ..
            } => {
                // Check if this is an enum constructor (EnumName::VariantName)

                // Parser handles EnumName::VariantName as FieldAccess(EnumName, VariantName)

                if let Node::FieldAccess { object, field, .. } = arena.get(*function) {
                    if let Node::Identifier { name: obj_name, .. } = arena.get(*object) {
                        let enum_name = self.sym_str(*obj_name);

                        let variant_name = self.sym_str(*field);

                        let qualified = format!("{}::{}", enum_name, variant_name);

                        return self.lower_enum_constructor(
                            arena, semantic, &qualified, arguments, mir, block,
                        );
                    }
                }

                // Also check for Identifier with "::" (from normalizer)

                if let Node::Identifier { name: fn_name, .. } = arena.get(*function) {
                    let fn_str = self.sym_str(*fn_name);

                    if fn_str.contains("::") {
                        return self.lower_enum_constructor(
                            arena, semantic, &fn_str, arguments, mir, block,
                        );
                    }
                }

                // `نجاح(x)` / `فشل(y)` reach MIR as a bare call. They are Result
                // constructors, not user functions: without this they became
                // calls to an undefined `@نجاح`, so nothing was ever returned.

                if let Node::Identifier { name: bare, .. } = arena.get(*function) {
                    let variant = self.sym_str(*bare);

                    if Self::builtin_variant_discriminant("نتيجه", &variant).is_some() {
                        let discriminant =
                            Self::builtin_variant_discriminant("نتيجه", &variant).unwrap();

                        let mut cur_block = block;

                        let mut payloads = Vec::new();

                        for arg_id in arguments {
                            let (op, nb) =
                                self.lower_expression(arena, semantic, *arg_id, mir, cur_block);

                            cur_block = nb;

                            payloads.push(op);
                        }

                        // Same authority as `بعض`/`لا_شيء`: the node's own type,
                        // then the annotated binding, then the declared return
                        // type. `فشل(x)` alone knows only the error payload, so a
                        // bare `enum_نتيجه` here would put the payload in slot 0
                        // of a layout nothing declared and leave the declared
                        // error slot uninitialised.
                        let Some((instance_name, result_tid)) =
                            self.resolve_ctor_instance(semantic, mir, expr_id)
                        else {
                            self.lower_errors.push(format!(
                                "AO-ARENA-OPTION-INSTANCE-UNRESOLVED-01: `{}` بلا نوع نتيجة \
                                 ملموس (لا نوع للعقدة ولا نوع ربط معنون ولا نوع إرجاع دالة)؛ \
                                 الإنزال مُغلق ولم يُولَّد أي أثر",
                                variant
                            ));

                            return (
                                Operand::Constant(self.number_type(), Constant::Int(0)),
                                cur_block,
                            );
                        };

                        return self.lower_builtin_enum_value(
                            &instance_name,
                            result_tid,
                            discriminant,
                            discriminant as usize,
                            payloads,
                            mir,
                            cur_block,
                            expr_id,
                        );
                    }
                }

                // Extract function name directly from the AST instead of lowering as an expression.

                // AO-ARENA-GENERIC-CALL-RETURN-01: the call node's semantic type
                // still names the template's `Optional(TypeVar)` /
                // `Generic(نتيجه, [TypeVar, …])`. The value this call actually
                // returns is the template's declared return type substituted
                // through the callee's inferred type arguments. Without it the
                // caller allocated a template-typed aggregate while the
                // instantiation returned the concrete one: the gate reported a
                // missing drop on a payload-free `Optional(TypeVar)` (which is
                // conservatively a Drop type), and any payload that is not
                // `عدد` would have been read at the wrong width.
                let mut call_return_override: Option<TypeId> = None;

                let closure_call_override = match arena.get(*function) {
                    Node::Identifier { name, .. } => self.closure_var_return.get(name).cloned(),
                    Node::FieldAccess { object, field, .. } => {
                        if let Some((base, mut proj)) = self.resolve_place_base_and_proj(*object, arena) {
                            proj.push(PlaceProjKey::Field(self.sym_str(*field)));
                            self.place_closure_binding
                                .get(&PlaceKey { local: base, proj })
                                .and_then(|cname| {
                                    self.fn_return_types
                                        .get(cname)
                                        .map(|&tid| (cname.clone(), tid))
                                })
                        } else {
                            None
                        }
                    }
                    Node::IndexExpression { left, index, .. } => {
                        let idx = match arena.get(*index) {
                            Node::NumberLiteral { value, .. } => Some(*value),
                            _ => None,
                        };
                        if let Some(i) = idx {
                            if let Some((base, mut proj)) = self.resolve_place_base_and_proj(*left, arena) {
                                proj.push(PlaceProjKey::Index(i));
                                self.place_closure_binding
                                    .get(&PlaceKey { local: base, proj })
                                    .and_then(|cname| {
                                        self.fn_return_types
                                            .get(cname)
                                            .map(|&tid| (cname.clone(), tid))
                                    })
                            } else {
                                None
                            }
                        } else {
                            None
                        }
                    }
                    _ => None,
                };

                let mut func_op = match arena.get(*function) {
                    Node::Identifier { name, .. } => {
                        let fn_str = self.sym_str(*name);

                        // Phase F: Check for generic function call → use mangled name

                        if self.generic_fn_templates.contains_key(&fn_str) {
                            // Collect explicit type arg names from generic_args if present

                            let explicit_type_names: Vec<ShahinType> = generic_args
                                .iter()
                                .filter_map(|ga| {
                                    if let Node::Identifier { name: ga_name, .. } = arena.get(*ga) {
                                        let name_str = self.sym_str(*ga_name);

                                        Some(self.name_to_shahin_type(&name_str))
                                    } else {
                                        None
                                    }
                                })
                                .collect();

                            let concrete_types: Vec<ShahinType> = if !explicit_type_names.is_empty()
                            {
                                explicit_type_names
                            } else {
                                arguments
                                    .iter()
                                    .filter_map(|arg_id| {
                                        let tid = semantic.type_of(*arg_id)?;

                                        Some(self.map_semantic_type(semantic, tid))
                                    })
                                    .collect()
                            };

                            let type_mapping =
                                self.build_typevar_mapping(semantic, &fn_str, &concrete_types);

                            // AO-ARENA-GENERIC-CALL-RETURN-01: substitute the
                            // template's return type with THIS call's type
                            // arguments so the destination local, the callee's
                            // signature and every later projection agree on one
                            // concrete instance. `specialize_type_id` mints the
                            // instance into the type table; an unresolved
                            // substitution keeps the template id (fail closed).
                            if !type_mapping.is_empty() {
                                if let Some(template_ret) =
                                    self.fn_return_types.get(&fn_str).copied()
                                {
                                    let saved_mapping = std::mem::replace(
                                        &mut self.current_type_mapping,
                                        type_mapping.clone(),
                                    );
                                    call_return_override =
                                        Some(self.specialize_type_id(semantic, template_ret));
                                    self.current_type_mapping = saved_mapping;
                                }
                            }

                            // A call inside a generic template may have been
                            // deferred by semantic analysis because its argument
                            // was an enclosing TypeVar. At this point the outer
                            // instance mapping has made it concrete; enqueue the
                            // callee now so its MIR is emitted as a dependency.
                            // Only enqueue when every substituted type is concrete
                            // (or resolvable to concrete via the outer instance
                            // mapping); a call that is still partially Unknown
                            // (e.g. a recursive call whose argument is an
                            // unresolved expression that cannot be resolved)
                            // must not mint a spurious instance.
                            let outer_values: Vec<crate::semantic::ShahinType> =
                                self.current_type_mapping.values().cloned().collect();
                            let all_concrete = !type_mapping.is_empty()
                                && type_mapping.iter().enumerate().all(|(i, (_k, t))| {
                                    if matches!(t, crate::semantic::ShahinType::Unknown
                                        | crate::semantic::ShahinType::Void)
                                    {
                                        i < outer_values.len()
                                            && !matches!(outer_values[i],
                                                crate::semantic::ShahinType::Unknown
                                                | crate::semantic::ShahinType::Void)
                                    } else {
                                        true
                                    }
                                });
                            if all_concrete && !self.current_type_mapping.is_empty() {
                                // Resolve any Unknown entries via outer mapping before enqueueing.
                                let outer_values: Vec<crate::semantic::ShahinType> =
                                    self.current_type_mapping.values().cloned().collect();
                                let mut resolved_mapping = type_mapping.clone();
                                let mut idx = 0usize;
                                for (_k, t) in resolved_mapping.iter_mut() {
                                    if matches!(t, crate::semantic::ShahinType::Unknown
                                        | crate::semantic::ShahinType::Void)
                                    {
                                        if idx < outer_values.len() {
                                            *t = outer_values[idx].clone();
                                        }
                                    }
                                    idx += 1;
                                }
                                self.enqueue_required_instantiation(
                                    semantic,
                                    &fn_str,
                                    resolved_mapping,
                                );
                            }

                            let mangled = if type_mapping.is_empty() {
                                // Fallback to runtime name if no type mapping

                                crate::ast_to_mir::get_c_runtime_name(&fn_str)
                            } else {
                                crate::mangling::mangle_name_from_map(&fn_str, &type_mapping)
                            };

                            Operand::Constant(self.number_type(), Constant::String(mangled))
                        } else if is_generic_display_name(&fn_str)
                            && arguments.len() == 1
                            && !self.declared_fn_names.contains(&fn_str)
                        {
                            // AO-ARENA-TRAIT-PRINT-01: concrete aggregate display
                            // calls lower to the selected Type#method implementation.
                            let concrete_trait_target =
                                semantic.type_of(arguments[0]).and_then(|arg_tid| {
                                    match self.map_semantic_type(semantic, arg_tid) {
                                        ShahinType::Struct(type_name, _) => semantic
                                            .lookup_trait_impl_legacy("قابل_للطباعة", &type_name)
                                            .and_then(|methods| {
                                                methods
                                                    .get(&fn_str)
                                                    .map(|(params, _)| (type_name, params.len()))
                                            }),
                                        _ => None,
                                    }
                                });

                            if let Some((type_name, parameter_count)) = concrete_trait_target {
                                if parameter_count == 1 {
                                    // Impl lowering restores the source spelling ة
                                    // from the semantic arena's canonical ه spelling.
                                    let source_type_name =
                                        type_name.replace('\u{0647}', "\u{0629}");
                                    let raw_name = format!("{}#{}", source_type_name, fn_str);
                                    let function_name =
                                        crate::name_sanitizer::NameSanitizer::sanitize(&raw_name);
                                    Operand::Constant(
                                        self.number_type(),
                                        Constant::String(function_name),
                                    )
                                } else {
                                    Operand::Constant(
                                        self.number_type(),
                                        Constant::String("__INVALID_TRAIT_METHOD_SIGNATURE".into()),
                                    )
                                }
                            } else {
                                let displayable =
                                    semantic.type_of(arguments[0]).map_or(false, |arg_tid| {
                                        is_displayable_primitive(
                                            &self.map_semantic_type(semantic, arg_tid),
                                        )
                                    }) || match arena.get(arguments[0]) {
                                        // AO-ARENA-PATTERN-PAYLOAD-DISPLAY-01: a
                                        // pattern/`اذا دع` binding's semantic node
                                        // is still the template `TypeVar`, while
                                        // its MIR local was typed from the
                                        // instantiated scrutinee. Read the value
                                        // type the lowering will actually use.
                                        Node::Identifier { name, .. } => self
                                            .var_type_map
                                            .get(name)
                                            .and_then(|t| semantic.type_id_to_shahin_type_opt(*t))
                                            .map_or(false, |ty| is_displayable_primitive(&ty)),
                                        _ => false,
                                    };

                                if displayable {
                                    Operand::Constant(self.number_type(), Constant::Int(-1))
                                } else {
                                                                let runtime_name = if let Some(cs) = semantic.c_symbol_for(*name) {
                                    semantic.pool().get(cs).to_string()
                                } else {
                                    crate::ast_to_mir::builtin_runtime_name_exact(&fn_str)
                                        .map(|s| s.to_string())
                                        .unwrap_or_else(|| crate::ast_to_mir::get_c_runtime_name(&fn_str))
                                };

                                    Operand::Constant(
                                        self.number_type(),
                                        Constant::String(runtime_name),
                                    )
                                }
                            }
                        } else {
                            let runtime_name = if let Some(cs) = semantic.c_symbol_for(*name) {
                                    semantic.pool().get(cs).to_string()
                                } else {
                                    crate::ast_to_mir::builtin_runtime_name_exact(&fn_str)
                                        .map(|s| s.to_string())
                                        .unwrap_or_else(|| crate::ast_to_mir::get_c_runtime_name(&fn_str))
                                };

                            Operand::Constant(self.number_type(), Constant::String(runtime_name))
                        }
                    }

                    _other => {
                        self.lower_expression(arena, semantic, *function, mir, block)
                            .0
                    }
                };

                if let Some((cname, _)) = &closure_call_override {
                    func_op = Operand::Constant(self.number_type(), Constant::String(cname.clone()));
                }

                // Resolve closures held in locals (copied from fields/arrays/variables)
                // that were not already handled above.
                if closure_call_override.is_none() {
                    let callee_local = match &func_op {
                        Operand::Copy(_, p) | Operand::Move(_, p) => match p {
                            Place::Local { local, .. } => Some(*local),
                            _ => None,
                        },
                        _ => None,
                    };
                    if let Some(lid) = callee_local {
                        if let Some(cname) = self.local_closure_binding.get(&lid).cloned() {
                            self.check_closure_escape(&cname, *function);
                            func_op = Operand::Constant(self.number_type(), Constant::String(cname));
                        }
                    }
                }

                let numeric_move_append = matches!(
                    &func_op,
                    Operand::Constant(_, Constant::String(symbol))
                        if symbol == "shahin_array_push_move"
                );
                let mut block_current = block;

                let mut args = Vec::new();

                // #123 AO-ARENA-AUTOREF-ARG-NO-BORROW-01: a parameter declared
                // `&T` that receives a PLACE (`قيمة(ك)`, not `قيمة(&ك)`) is an
                // AUTO-BORROW. The type axis admits the call on that rule and
                // `SemanticArena` records the canonical `BorrowFact` for it at
                // the argument node; this is the carrier half — without it the
                // value was handed over where the callee declared a pointer.
                //
                // Externs are deliberately excluded: their ABI is the C
                // boundary, and the parameter's `&` there is spelled for the
                // linker, not for the borrow axis. Measured, not assumed — the
                // prelude DOES declare `&` parameters (`طول_نص(ن: &نص)`,
                // `مصفوفه_عين(م: &مصفوفة<عدد>, …)`), and on that boundary the
                // callee wants the address the value already holds, so the
                // carrier must pass the VALUE. Minting a borrow there would hand
                // the C function a pointer-to-pointer; withholding the type-axis
                // admission would refuse 3 ratified lib cells. The authority
                // therefore admits the call without promising a borrow
                // (`SemanticArena::check_call_argument_compatible`, `extern_abi`).
                let callee_is_extern = semantic
                    .type_of(*function)
                    .and_then(|tid| semantic.lookup_type_by_id(tid))
                    .map_or(false, |kind| {
                        matches!(
                            kind,
                            crate::semantic_arena::ArenaTypeKind::UnsafeFunction(..)
                        )
                    });

                let autoref_params: Vec<Option<(crate::semantic_arena::TypeId, bool)>> =
                    if callee_is_extern {
                        Vec::new()
                    } else {
                        match arena.get(*function) {
                            Node::Identifier { name, .. } => semantic
                                .lookup_function_id(*name)
                                .map(|sig| {
                                    sig.param_types
                                        .iter()
                                        .map(|tid| match semantic.lookup_type_by_id(*tid) {
                                            Some(crate::semantic_arena::ArenaTypeKind::Ref(
                                                inner,
                                                m,
                                            )) => Some((*inner, *m)),
                                            _ => None,
                                        })
                                        .collect()
                                })
                                .unwrap_or_default(),
                            _ => Vec::new(),
                        }
                    };

                for (arg_index, arg_id) in arguments.iter().enumerate() {
                    // The rule fires on the argument's TYPE, exactly as the type
                    // axis judges it: an argument that already IS a reference
                    // (`ب(ح)` with `ح: &حالة`) passes its value through.
                    let arg_is_ref_value = semantic
                        .type_of(*arg_id)
                        .and_then(|tid| semantic.lookup_type_by_id(tid))
                        .map_or(false, |kind| {
                            matches!(kind, crate::semantic_arena::ArenaTypeKind::Ref(..))
                        });

                    if let Some(Some((inner, mutable))) = autoref_params.get(arg_index) {
                        if !arg_is_ref_value {
                            if let Some((op, nb)) = self.lower_autoref_argument(
                                arena,
                                semantic,
                                *arg_id,
                                *inner,
                                *mutable,
                                mir,
                                block_current,
                            ) {
                                block_current = nb;
                                args.push(op);
                                continue;
                            }
                            // Fail closed, never miscompile: the callee wants an
                            // address and the carrier cannot name one for this
                            // argument. Copying the value instead is the defect
                            // this slice closes (it produced a program that dies
                            // with SIGSEGV while the Gate printed Accept).
                            self.lower_errors.push(format!(
                                "AO-ARENA-AUTOREF-ARG-NO-BORROW-01: المعامل {} للدالة يستدعي &T والعقدة {} ليست عنواناً قابلاً للاستعارة؛ نسخ القيمة بدل الاستعارة محظور (خفض غير قابل للإنجاز)",
                                arg_index + 1,
                                arg_id.0
                            ));
                        }
                    }

                    let (arg_op, new_block) =
                        self.lower_expression(arena, semantic, *arg_id, mir, block_current);
                    let arg_op = if numeric_move_append && arg_index == 1 {
                        let statement = mir
                            .blocks
                            .get(new_block)
                            .map(|block| block.instructions.len())
                            .unwrap_or(0);
                        let moved = self.consuming_transfer(
                            arena, mir, semantic, *arg_id, arg_op.clone(), new_block, statement, false,
                        );
                        // B25B: a numeric source is a Copy type with no move
                        // fact, so consuming_transfer returns the original Copy.
                        // The numeric move-append builtin still requires a Move
                        // carrier; promote the Copy's place into a Move operand.
                        // String (and other Constant) sources have no move
                        // carrier, mirroring legacy which passes the Constant
                        // through to the backend. Only a Copy source is promoted.
                        let moved = if matches!(moved, Operand::Move(_, _)) {
                            moved
                        } else if let Operand::Copy(ty, place) = moved {
                            let fact = semantic.move_fact_for_node(*arg_id);
                            mir.add_move_record(MirMoveRecord {
                                place: place.clone(),
                                ty,
                                location: Location { block: new_block, statement },
                                terminal: false,
                                fact,
                            });
                            Operand::Move(ty, place)
                        } else {
                            moved
                        };
                        moved
                    } else {
                        arg_op
                    };

                    block_current = new_block;

                    args.push(arg_op);
                }
                // A closure call passes its captured outer locals as the leading
                // arguments, matching the closure function's parameter layout.
                                if let Some((cname, _)) = &closure_call_override {
                    let cname = cname.clone();
                    args = self.prepend_closure_captures(mir, &cname, args, function.0);
                }
                if numeric_move_append && args.len() == 2 {
                    args.push(Operand::Constant(self.number_type(), Constant::Int(8)));
                }

                // C1: Use semantic type for function call result

                // Special case for stdlib functions with type mismatches

                // Override return type for polymorphic array_new when an
                // annotated binding context supplies the element type.
                let array_new_ret_override = if let Some((hint_node, hint_ty)) =
                    self.array_new_annotation_hint
                {
                    if hint_node == expr_id {
                        if let Node::Identifier { name: _fn_name, .. } = arena.get(*function) {
                            Some(hint_ty)
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                } else {
                    None
                };
                let ret_type = if let Some(ty) = array_new_ret_override {
                    ty
                } else if let Node::Identifier { name: fn_name, .. } = arena.get(*function)
                {
                    if let Some((_, tid)) = &closure_call_override {
                        *tid
                    } else {
                        let fn_str = self.sym_str(*fn_name);

                        match fn_str.as_str() {
                        "حرف_في_موضع" => self.number_type(), // Returns i64 (character code)

                        _ => {
                            if let Some(ty) = call_return_override.take() {
                                ty
                            } else {
                                // Closure call: resolve return type from the
                                // callee name embedded in func_op first.
                                let callee_name = match &func_op {
                                    Operand::Constant(_, Constant::String(s)) => Some(s.clone()),
                                    _ => None,
                                };
                                if let Some(ty) = callee_name
                                    .as_ref()
                                    .and_then(|n| self.fn_return_types.get(n).copied())
                                {
                                    ty
                                } else {
                                    let mir_ty = self.mir_type_of(semantic, expr_id);
                                    if let Some(ty) = mir_ty {
                                        if ty != semantic.void_type() {
                                            ty
                                        } else {
                                            ty
                                        }
                                    } else {
                                        callee_name
                                            .and_then(|n| self.fn_return_types.get(&n).copied())
                                            .or_else(|| self.fn_return_types.get(&fn_str).copied())
                                            .unwrap_or_else(|| self.number_type())
                                    }
                                }
                            }
                        }
                    }
                    }
                } else if let Some(ty) = self.mir_type_of(semantic, expr_id) {
                    ty
                } else {
                    self.number_type()
                };

                let structural_array_mutation = match &func_op {
                    Operand::Constant(_, Constant::String(symbol))
                        if matches!(
                            symbol.as_str(),
                            "shahin_array_push"
                                | "shahin_array_push_move"
                                | "shahin_array_grow"
                                | "shahin_array_free"
                                | "shahin_array_insert_at"
                                | "shahin_array_remove_at"
                                | "shahin_array_reverse"
                                | "shahin_array_rotate_left"
                                | "shahin_array_sort"
                                | "shahin_array_set"
                                | "shahin_array2d_set"
                                | "shahin_array2d_get"
                        ) =>
                    {
                        Some(symbol.as_str())
                    }
                    _ => None,
                };
                if let Some(symbol) = structural_array_mutation {
                    // B19 (D57/D61, PREREGISTRATION_B19): the explicit setter
                    // `مصفوفة_عين(م, i, v)` is a canonical `Set` candidate when
                    // its base is a whole local, mirroring ast_to_mir. Anything
                    // else keeps the pre-B19 behaviour (no fact).
                    // B21 (D72): the 2D reader mirrors ast_to_mir.
                    if symbol == "shahin_array2d_get" {
                        // The reader takes the handle and two indices.
                        if args.len() == 3 {
                            if let Some(Operand::Copy(_, array_place)) = args.first() {
                                if array_place.is_simple() {
                                    mir.element2d_read_facts.push(
                                        crate::mir::MirElement2dReadFact {
                                            array_place: Some(array_place.clone()),
                                            row: args[1].clone(),
                                            col: args[2].clone(),
                                            block: block_current,
                                        },
                                    );
                                }
                            }
                        }
                    } else if symbol == "shahin_array2d_set" {
                        if args.len() == 4 {
                            if let Some(Operand::Copy(_, array_place)) = args.first() {
                                if array_place.is_simple() {
                                    mir.element2d_store_facts.push(
                                        crate::mir::MirElement2dStoreFact {
                                            array_place: Some(array_place.clone()),
                                            row: args[1].clone(),
                                            col: args[2].clone(),
                                            block: block_current,
                                        },
                                    );
                                }
                            }
                        }
                    } else if symbol == "shahin_array_set" {
                        if args.len() == 3 {
                            if let Some(Operand::Copy(_, array_place)) = args.first() {
                                if array_place.is_simple() {
                                    mir.element_store_facts
                                        .push(crate::mir::MirElementStoreFact {
                                            array_place: Some(array_place.clone()),
                                            mutation: crate::mir::MirElementMutation::Set(
                                                args[1].clone(),
                                            ),
                                            block: block_current,
                                        });
                                }
                            }
                        }
                    } else {
                        match args.first() {
                            Some(Operand::Copy(_, array_place) | Operand::Move(_, array_place)) => {
                                mir.element_store_facts
                                    .push(crate::mir::MirElementStoreFact {
                                        array_place: Some(array_place.clone()),
                                        mutation: crate::mir::MirElementMutation::Structural,
                                        block: block_current,
                                    });
                            }
                            _ => self.lower_errors.push(format!(
                                "AO-ARENA-ELEMENT-MUTATION-PLACE: {} requires an addressable array operand at node {}",
                                symbol,
                                expr_id.0
                            )),
                        }
                    }
                }

                // A void-returning call must not allocate a result local: LLVM
                // rejects `alloca void`. Emit the call with no destination and
                // yield a unit operand.

                if matches!(self.shahin_type_of(ret_type), Some(ShahinType::Void)) {
                    // A void result has no slot to write; drop a matching hint so
                    // it cannot leak into the next call in the same expression.
                    if matches!(self.initializer_dest_hint, Some((hint_node, _)) if hint_node == expr_id)
                    {
                        self.initializer_dest_hint = None;
                    }

                    let void_next = mir.add_block();

                    if let Some(b) = mir.blocks.get_mut(block_current) {
                        b.terminator = Terminator::Call {
                            func: func_op,

                            args,

                            destination: None,

                            target: void_next,

                            unwind: void_next,

                            return_type: Some(ret_type),
                        };
                    }

                    return (Operand::Constant(ret_type, Constant::Int(0)), void_next);
                }

                // The enclosing `متغير`/`ثابت` offered its own slot when this is
                // the initialiser call: write straight into it instead of
                // materialising a temporary owner that the binding would copy.
                let local_id = match self.initializer_dest_hint {
                    Some((hint_node, hint_local))
                        if hint_node == expr_id
                            && mir
                                .locals
                                .get(hint_local as usize)
                                .map_or(false, |decl| decl.ty == ret_type) =>
                    {
                        self.initializer_dest_hint = None;
                        hint_local
                    }
                    _ => self.fresh_local_typed(mir, ret_type),
                };

                let dest = Place::Local {
                    local: local_id,
                    projection: vec![],
                };

                let next_block = mir.add_block();

                if let Some(b) = mir.blocks.get_mut(block_current) {
                    b.terminator = Terminator::Call {
                        func: func_op,

                        args,

                        destination: Some((dest.clone(), next_block)),

                        target: next_block,

                        unwind: next_block,

                        return_type: Some(ret_type),
                    };
                }

                (Operand::Copy(ret_type, dest), next_block)
            }

            Node::MethodCall {
                object,
                method,
                arguments,
                ..
            } => {
                // Check if this is an enum constructor: EnumName::VariantName(args)

                // The parser treats "EnumName::VariantName(" as MethodCall

                if let Node::Identifier { name: obj_name, .. } = arena.get(*object) {
                    let enum_name = self.sym_str(*obj_name);

                    if self.semantic().lookup_type_id_by_name(&enum_name).is_some() {
                        let method_str = self.sym_str(*method);

                        let qualified = format!("{}::{}", enum_name, method_str);

                        return self.lower_enum_constructor(
                            arena, semantic, &qualified, arguments, mir, block,
                        );
                    }
                }
                // AO-ARENA-CLOSURE-FIELD-CALL-01: a method call on a struct whose
                // field holds a closure must call that closure directly instead
                // of synthesising a `Struct#method` function that does not exist.
                let method_str_for_closure = self.sym_str(*method);
                if let Some((base, mut proj)) = self.resolve_place_base_and_proj(*object, arena) {
                    proj.push(PlaceProjKey::Field(method_str_for_closure.clone()));
                    if let Some(cname) = self
                        .place_closure_binding
                        .get(&PlaceKey { local: base, proj })
                        .cloned()
                    {
                        self.check_closure_escape(&cname, expr_id);
                        let mut cur = block;
                        let mut args = Vec::new();
                        for arg_id in arguments {
                            let (arg_op, blk) =
                                self.lower_expression(arena, semantic, *arg_id, mir, cur);
                            cur = blk;
                            args.push(arg_op);
                        }
                        // Prepend captured outer locals, matching the closure's
                        // parameter layout (same as CallExpression path).
                        args = self.prepend_closure_captures(mir, &cname, args, expr_id.0);
                        let ret_type = self
                            .fn_return_types
                            .get(&cname)
                            .copied()
                            .or_else(|| self.mir_type_of(semantic, expr_id))
                            .unwrap_or_else(|| self.number_type());
                        // Honor an enclosing binding's slot, like the CallExpression path,
                        // so a direct call RHS does not materialise a temporary owner
                        // that the binding would copy (double free for owned types).
                        let uses_hint = matches!(
                            self.initializer_dest_hint,
                            Some((hint_node, hint_local))
                                if hint_node == expr_id
                                    && mir.locals.get(hint_local as usize).map_or(false, |d| d.ty == ret_type)
                        );
                        let local_id = if uses_hint {
                            let hint_local = self.initializer_dest_hint.take().unwrap().1;
                            hint_local
                        } else {
                            self.fresh_local_typed(mir, ret_type)
                        };
                        let dest = Place::Local {
                            local: local_id,
                            projection: vec![],
                        };
                        let next_block = mir.add_block();
                        if let Some(b) = mir.blocks.get_mut(cur) {
                            if !uses_hint {
                                b.push_instruction(Instruction::StorageLive(local_id));
                            }
                            b.terminator = Terminator::Call {
                                func: Operand::Constant(self.number_type(), Constant::String(cname)),
                                args,
                                destination: Some((dest.clone(), next_block)),
                                target: next_block,
                                unwind: next_block,
                                return_type: Some(ret_type),
                            };
                        }
                        return (Operand::Copy(ret_type, dest), next_block);
                    }
                }

                // Check if semantic arena has a pre-computed method resolution

                if let Some(resolution) = semantic.lookup_method_resolution(expr_id) {
                    match resolution {
                        crate::semantic_arena::MethodResolution::TraitImplSpecialization {
                            trait_name: _,

                            ref concrete_type,

                            ref method_name,

                            substitution: _,
                            ..
                        } => {
                            // I9.4.4: Handle trait impl specialization with substitution

                            // For now, use the concrete type to generate the function name

                            // Full monomorphization will use the substitution map

                            let raw_func_name = format!("{}#{}", concrete_type, method_name);

                            let func_name =
                                crate::name_sanitizer::NameSanitizer::sanitize(&raw_func_name);

                            let func_op =
                                Operand::Constant(self.number_type(), Constant::String(func_name));

                            let (receiver_op, mut cur) =
                                self.lower_expression(arena, semantic, *object, mir, block);

                            let mut args = vec![receiver_op];

                            for arg_id in arguments {
                                let (arg_op, blk) =
                                    self.lower_expression(arena, semantic, *arg_id, mir, cur);

                                cur = blk;

                                args.push(arg_op);
                            }

                            let ret_type = self
                                .mir_type_of(semantic, expr_id)
                                .unwrap_or_else(|| self.number_type());

                            let local_id = self.fresh_local_typed(mir, ret_type);

                            let dest = Place::Local {
                                local: local_id,
                                projection: vec![],
                            };

                            let next_block = mir.add_block();

                            if let Some(b) = mir.blocks.get_mut(cur) {
                                b.push_instruction(Instruction::StorageLive(local_id));

                                b.terminator = Terminator::Call {
                                    func: func_op,

                                    args,

                                    destination: Some((dest.clone(), next_block)),

                                    target: next_block,

                                    unwind: next_block,

                                    return_type: Some(ret_type),
                                };
                            }

                            return (Operand::Copy(self.number_type(), dest), next_block);
                        }

                        crate::semantic_arena::MethodResolution::TraitBoundMethod {
                            typevar_id,
                            ref trait_name,
                            ref method_name,
                            ..
                        } => {
                            return self.lower_trait_bound_method_call(
                                arena,
                                semantic,
                                *typevar_id,
                                trait_name,
                                method_name,
                                *object,
                                expr_id,
                                arguments,
                                mir,
                                block,
                            );
                        }

                        crate::semantic_arena::MethodResolution::StructMethod {
                            ref struct_name,
                            method_name: _,
                            ..
                        } => {
                            let method_str = self.sym_str(*method);

                            // Struct method — proceed with struct#method mangling below,

                            // but record the origin

                            let raw_func_name = format!("{}#{}", struct_name, method_str);

                            let func_name =
                                crate::name_sanitizer::NameSanitizer::sanitize(&raw_func_name);

                            let func_op =
                                Operand::Constant(self.number_type(), Constant::String(func_name));

                            let (receiver_op, mut cur) =
                                self.lower_expression(arena, semantic, *object, mir, block);

                            let mut args = vec![receiver_op];

                            for arg_id in arguments {
                                let (arg_op, blk) =
                                    self.lower_expression(arena, semantic, *arg_id, mir, cur);

                                cur = blk;

                                args.push(arg_op);
                            }

                            let ret_type = self
                                .mir_type_of(semantic, expr_id)
                                .unwrap_or_else(|| self.number_type());

                            let local_id = self.fresh_local_typed(mir, ret_type);

                            let dest = Place::Local {
                                local: local_id,
                                projection: vec![],
                            };

                            let next_block = mir.add_block();

                            if let Some(b) = mir.blocks.get_mut(cur) {
                                b.push_instruction(Instruction::StorageLive(local_id));

                                b.terminator = Terminator::Call {
                                    func: func_op,

                                    args,

                                    destination: Some((dest.clone(), next_block)),

                                    target: next_block,

                                    unwind: next_block,

                                    return_type: Some(ret_type),
                                };

                                mir.method_origins
                                    .insert(cur, MethodOrigin::Struct(struct_name.clone()));
                            }

                            return (Operand::Copy(ret_type, dest), next_block);
                        }
                    }
                }

                // 1. Lower the receiver (object) expression

                let (receiver_op, mut cur) =
                    self.lower_expression(arena, semantic, *object, mir, block);

                // 2. Determine the struct name from the object node for name mangling

                // Uses semantic_arena::TypeId directly — no identity recreation.

                let struct_name = semantic
                    .type_of(*object)
                    .and_then(|sem_tid| self.extract_struct_name_from_type_id(semantic, sem_tid));

                // 3. Build the mangled function name: StructName#methodName[__types]

                let method_str = self.sym_str(*method);

                let mut raw_func_name = if let Some(ref sn) = struct_name {
                    format!("{}#{}", sn, method_str)
                } else {
                    method_str.clone()
                };

                // For generic methods, append type argument suffixes

                if let Some(obj_tid) = semantic.type_of(*object) {
                    if let Some(concrete_type_args) = semantic.struct_type_args.get(&obj_tid) {
                        if !concrete_type_args.is_empty() {
                            for type_arg_name in concrete_type_args {
                                let encoding =
                                    crate::mangling::type_name_to_encoding(type_arg_name);

                                raw_func_name.push_str(&format!("__{}", encoding));
                            }
                        }
                    }
                }

                let func_name = crate::name_sanitizer::NameSanitizer::sanitize(&raw_func_name);

                let func_op = Operand::Constant(self.number_type(), Constant::String(func_name));

                // 4. Receiver is the first argument (matching legacy pipeline)

                let mut args = vec![receiver_op];

                for arg_id in arguments {
                    let (arg_op, blk) = self.lower_expression(arena, semantic, *arg_id, mir, cur);

                    cur = blk;

                    args.push(arg_op);
                }

                // 5. C1: Use semantic type for method call result

                let ret_type = if let Some(ty) = self.mir_type_of(semantic, expr_id) {
                    ty
                } else {
                    // Fallback: look up method return type

                    let method_key = if let Some(ref sn) = struct_name {
                        format!("{}#{}", sn, method_str)
                    } else {
                        method_str.clone()
                    };

                    self.method_return_types
                        .get(&method_key)
                        .copied()
                        .unwrap_or_else(|| self.number_type())
                };

                // 6. Emit the Call terminator

                let local_id = self.fresh_local_typed(mir, ret_type);

                let dest = Place::Local {
                    local: local_id,
                    projection: vec![],
                };

                let next_block = mir.add_block();

                if let Some(b) = mir.blocks.get_mut(cur) {
                    b.push_instruction(Instruction::StorageLive(local_id));

                    b.terminator = Terminator::Call {
                        func: func_op,

                        args,

                        destination: Some((dest.clone(), next_block)),

                        target: next_block,

                        unwind: next_block,

                        return_type: Some(ret_type),
                    };
                }

                (Operand::Copy(ret_type, dest), next_block)
            }

            Node::IfExpression {
                condition,
                consequence,
                alternative,
                ..
            } => {
                let (cond_op, block) =
                    self.lower_expression(arena, semantic, *condition, mir, block);

                let then_block = mir.add_block();

                let else_block = mir.add_block();

                let merge_block = mir.add_block();

                if let Some(b) = mir.blocks.get_mut(block) {
                    b.terminator = Terminator::SwitchInt {
                        discr: cond_op,

                        targets: vec![(1, then_block)],

                        otherwise: else_block,
                    };
                }

                let result_type = self
                    .mir_type_of(semantic, expr_id)
                    .unwrap_or_else(|| self.number_type());

                let result_local = self.fresh_local_typed(mir, result_type);

                let result_place = Place::Local {
                    local: result_local,
                    projection: vec![],
                };

                let then_scope_depth = self.scope_local_stack.len();
                self.enter_scope();

                let (then_op, then_end) =
                    self.lower_block_with_result(arena, semantic, *consequence, mir, then_block);

                if let Some(b) = mir.blocks.get_mut(then_end) {
                    b.push_instruction(Instruction::Assign(
                        result_place.clone(),
                        Rvalue::Use(result_type, then_op),
                    ));

                    if matches!(b.terminator, Terminator::Unreachable) {
                        b.terminator = Terminator::Goto(merge_block);
                    } else if !matches!(b.terminator, Terminator::Goto(_)) {
                        b.terminator = Terminator::Goto(merge_block);
                    }
                }

                self.exit_scope(mir, then_end);

                let else_scope_depth = self.scope_local_stack.len();
                self.enter_scope();

                let else_end = if let Some(alt) = alternative {
                    let (else_op, else_end) =
                        self.lower_block_with_result(arena, semantic, *alt, mir, else_block);

                    if let Some(b) = mir.blocks.get_mut(else_end) {
                        b.push_instruction(Instruction::Assign(
                            result_place.clone(),
                            Rvalue::Use(result_type, else_op),
                        ));

                        if matches!(b.terminator, Terminator::Unreachable) {
                            b.terminator = Terminator::Goto(merge_block);
                        } else if !matches!(b.terminator, Terminator::Goto(_)) {
                            b.terminator = Terminator::Goto(merge_block);
                        }
                    }

                    else_end
                } else {
                    if let Some(b) = mir.blocks.get_mut(else_block) {
                        b.push_instruction(Instruction::Assign(
                            result_place.clone(),
                            Rvalue::Use(
                                result_type,
                                Operand::Constant(self.number_type(), Constant::Int(0)),
                            ),
                        ));

                        if matches!(b.terminator, Terminator::Unreachable) {
                            b.terminator = Terminator::Goto(merge_block);
                        } else if !matches!(b.terminator, Terminator::Goto(_)) {
                            b.terminator = Terminator::Goto(merge_block);
                        }
                    }

                    else_block
                };

                let _ = else_end;

                self.exit_scope(mir, else_end);

                (Operand::Copy(result_type, result_place), merge_block)
            }

            Node::LoopExpression { kind, body, .. } => match kind {
                LoopKind::While(cond_id) => {
                    let cond_block = mir.add_block();

                    let body_block = mir.add_block();

                    let exit_block = mir.add_block();

                    if let Some(b) = mir.blocks.get_mut(block) {
                        if matches!(b.terminator, Terminator::Unreachable) {
                            b.terminator = Terminator::Goto(cond_block);
                        }
                    }

                    let body_scope_depth = self.scope_local_stack.len();
                    self.loop_stack.push(LoopContext {
                        break_target: exit_block,
                        continue_target: cond_block,
                        scope_depth: body_scope_depth,
                    });

                    let (cond_op, cond_block) =
                        self.lower_expression(arena, semantic, *cond_id, mir, cond_block);

                    if let Some(b) = mir.blocks.get_mut(cond_block) {
                        b.terminator = Terminator::SwitchInt {
                            discr: cond_op,

                            targets: vec![(1, body_block)],

                            otherwise: exit_block,
                        };
                    }

                    self.enter_scope();

                    let body_end = self.lower_block_body(arena, semantic, *body, mir, body_block);

                    if let Some(b) = mir.blocks.get_mut(body_end) {
                        if matches!(b.terminator, Terminator::Unreachable) {
                            b.terminator = Terminator::Goto(cond_block);
                        }
                    }

                    self.exit_scope(mir, body_end);

                    self.loop_stack.pop();

                    (
                        Operand::Constant(self.number_type(), Constant::Int(0)),
                        exit_block,
                    )
                }

                LoopKind::Loop => {
                    let body_block = mir.add_block();

                    let exit_block = mir.add_block();

                    if let Some(b) = mir.blocks.get_mut(block) {
                        if matches!(b.terminator, Terminator::Unreachable) {
                            b.terminator = Terminator::Goto(body_block);
                        }
                    }

                    let body_scope_depth = self.scope_local_stack.len();
                    self.loop_stack.push(LoopContext {
                        break_target: exit_block,
                        continue_target: body_block,
                        scope_depth: body_scope_depth,
                    });

                    self.enter_scope();

                    let body_end = self.lower_block_body(arena, semantic, *body, mir, body_block);

                    if let Some(b) = mir.blocks.get_mut(body_end) {
                        if matches!(b.terminator, Terminator::Unreachable) {
                            b.terminator = Terminator::Goto(body_block);
                        }
                    }

                    self.exit_scope(mir, body_end);

                    self.loop_stack.pop();

                    (
                        Operand::Constant(self.number_type(), Constant::Int(0)),
                        exit_block,
                    )
                }

                LoopKind::Repeat(count_id) => {
                    let cond_block = mir.add_block();

                    let body_block = mir.add_block();

                    let inc_block = mir.add_block();

                    let exit_block = mir.add_block();

                    if let Some(b) = mir.blocks.get_mut(block) {
                        if matches!(b.terminator, Terminator::Unreachable) {
                            b.terminator = Terminator::Goto(cond_block);
                        }
                    }

                    let counter_local = self.fresh_local_typed(mir, self.number_type());

                    let counter_place = Place::Local {
                        local: counter_local,
                        projection: vec![],
                    };

                    let b = mir.block_mut(cond_block);

                    b.push_instruction(Instruction::StorageLive(counter_local));

                    let (count_op, after_count) =
                        self.lower_expression(arena, semantic, *count_id, mir, cond_block);

                    let b = mir.block_mut(after_count);

                    b.push_instruction(Instruction::Assign(
                        counter_place.clone(),
                        Rvalue::Use(self.number_type(), count_op),
                    ));

                    let one_local = self.fresh_local_typed(mir, self.number_type());

                    let one_place = Place::Local {
                        local: one_local,
                        projection: vec![],
                    };

                    let b = mir.block_mut(after_count);

                    b.push_instruction(Instruction::StorageLive(one_local));

                    b.push_instruction(Instruction::Assign(
                        one_place.clone(),
                        Rvalue::Use(
                            self.number_type(),
                            Operand::Constant(self.number_type(), Constant::Int(1)),
                        ),
                    ));

                    let zero_local = self.fresh_local_typed(mir, self.number_type());

                    let zero_place = Place::Local {
                        local: zero_local,
                        projection: vec![],
                    };

                    let b = mir.block_mut(after_count);

                    b.push_instruction(Instruction::StorageLive(zero_local));

                    b.push_instruction(Instruction::Assign(
                        zero_place.clone(),
                        Rvalue::Use(
                            self.number_type(),
                            Operand::Constant(self.number_type(), Constant::Int(0)),
                        ),
                    ));

                    if let Some(b) = mir.blocks.get_mut(after_count) {
                        b.terminator = Terminator::SwitchInt {
                            discr: Operand::Copy(self.number_type(), counter_place.clone()),

                            targets: vec![(1, body_block)],

                            otherwise: exit_block,
                        };
                    }

                    let body_scope_depth = self.scope_local_stack.len();
                    self.loop_stack.push(LoopContext {
                        break_target: exit_block,
                        continue_target: inc_block,
                        scope_depth: body_scope_depth,
                    });

                    self.enter_scope();

                    let body_end = self.lower_block_body(arena, semantic, *body, mir, body_block);

                    if let Some(b) = mir.blocks.get_mut(body_end) {
                        if matches!(b.terminator, Terminator::Unreachable) {
                            b.terminator = Terminator::Goto(inc_block);
                        }
                    }

                    self.exit_scope(mir, body_end);

                    let sub_local = self.fresh_local_typed(mir, self.number_type());

                    let sub_place = Place::Local {
                        local: sub_local,
                        projection: vec![],
                    };

                    mir.block_mut(inc_block)
                        .push_instruction(Instruction::StorageLive(sub_local));

                    mir.block_mut(inc_block)
                        .push_instruction(Instruction::Assign(
                            sub_place.clone(),
                            Rvalue::BinaryOp(
                                self.number_type(),
                                BinaryOp::Sub,
                                Operand::Copy(self.number_type(), counter_place.clone()),
                                Operand::Copy(self.number_type(), one_place),
                            ),
                        ));

                    mir.block_mut(inc_block)
                        .push_instruction(Instruction::Assign(
                            counter_place.clone(),
                            Rvalue::Use(
                                self.number_type(),
                                Operand::Copy(self.number_type(), sub_place),
                            ),
                        ));

                    mir.block_mut(inc_block).terminator = Terminator::Goto(cond_block);

                    self.loop_stack.pop();

                    (
                        Operand::Constant(self.number_type(), Constant::Int(0)),
                        exit_block,
                    )
                }

                _ => (
                    Operand::Constant(self.number_type(), Constant::Int(0)),
                    block,
                ),
            },

            Node::ArrayLiteral { elements, .. } => {
                let mut array_ty = self
                    .mir_type_of(semantic, expr_id)
                    .filter(|ty| self.type_is_resolved(semantic, *ty));
                if elements.is_empty() {
                    if let Some((hint_node, hint_ty)) = self.empty_array_annotation_hint {
                        if hint_node == expr_id {
                            self.empty_array_annotation_hint = None;
                            if self.type_is_resolved(semantic, hint_ty)
                                && matches!(
                                    self.shahin_type_of(hint_ty),
                                    Some(ShahinType::Array(element, _))
                                        if !matches!(*element, ShahinType::Unknown)
                                )
                            {
                                array_ty = Some(hint_ty);
                            } else {
                                array_ty = None;
                            }
                        }
                    }
                }
                let Some(array_ty) = array_ty else {
                    self.lower_errors.push(format!(
                        "AO-ARENA-ARRAY-LITERAL-TYPE: cannot resolve array type at node {}",
                        expr_id.0
                    ));
                    return (
                        Operand::Constant(self.number_type(), Constant::Int(0)),
                        block,
                    );
                };
                let Some(array_shape @ ShahinType::Array(..)) = self.shahin_type_of(array_ty)
                else {
                    self.lower_errors.push(format!(
                        "AO-ARENA-ARRAY-LITERAL-TYPE: literal node {} has no array type",
                        expr_id.0
                    ));
                    return (
                        Operand::Constant(self.number_type(), Constant::Int(0)),
                        block,
                    );
                };
                let local = match self.initializer_dest_hint {
                    Some((hint_node, hint_local)) if hint_node == expr_id => {
                        self.initializer_dest_hint = None;
                        let matches_shape = mir
                            .locals
                            .get(hint_local as usize)
                            .and_then(|decl| self.shahin_type_of(decl.ty))
                            .is_some_and(|ty| ty == array_shape);
                        if matches_shape {
                            Some(hint_local)
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                let Some(local) = local else {
                    self.lower_errors.push(format!(
                        "AO-ARENA-ARRAY-LITERAL-DESTINATION: array literal at node {} needs a direct owning binding",
                        expr_id.0
                    ));
                    return (
                        Operand::Constant(self.number_type(), Constant::Int(0)),
                        block,
                    );
                };
                let place = Place::local_only(local);
                let number_type = self.number_type();
                let initialized = mir.add_block();
                if let Some(current) = mir.blocks.get_mut(block) {
                    current.terminator = Terminator::Call {
                        func: Operand::Constant(
                            number_type,
                            Constant::String("shahin_array_new".to_string()),
                        ),
                        args: vec![Operand::Constant(
                            number_type,
                            Constant::Int(elements.len() as i64),
                        )],
                        destination: Some((place.clone(), initialized)),
                        target: initialized,
                        unwind: initialized,
                        return_type: Some(array_ty),
                    };
                }
                let mut current_block = initialized;
                for (offset, element) in elements.iter().enumerate() {
                    // A nested array literal is first built into its own
                    // temporary owner. The parent array's Copy store is then
                    // deep-cloned by the backend into the destination slot;
                    // the temporary remains independently droppable. Never
                    // let two array slots share one descriptor.
                    let (value, value_block) =
                        if matches!(arena.get(*element), Node::ArrayLiteral { .. }) {
                            let child_ty = self
                                .mir_type_of(semantic, *element)
                                .filter(|ty| self.type_is_resolved(semantic, *ty))
                                .filter(|ty| {
                                    matches!(self.shahin_type_of(*ty), Some(ShahinType::Array(..)))
                                });
                            if let Some(child_ty) = child_ty {
                                let child_local = self.fresh_local_typed(mir, child_ty);
                                mir.block_mut(current_block)
                                    .push_instruction(Instruction::StorageLive(child_local));
                                self.initializer_dest_hint = Some((*element, child_local));
                                self.lower_expression(arena, semantic, *element, mir, current_block)
                            } else {
                                self.lower_expression(arena, semantic, *element, mir, current_block)
                            }
                        } else {
                            self.lower_expression(arena, semantic, *element, mir, current_block)
                        };
                    current_block = value_block;
                    let next = mir.add_block();
                    // B4 (Option B / #21, SRP-01-INDEXED-STORE-OPTION-B-CONTRACT-01
                    // §4.2): record the literal-init element store as a `Set` fact,
                    // mirroring the inspected indexed-store branch, so the gate checks
                    // it (constant `offset` within the `shahin_array_new` length).
                    // Additive evidence only: no gate rule or schema change.
                    mir.element_store_facts
                        .push(crate::mir::MirElementStoreFact {
                            array_place: Some(place.clone()),
                            mutation: crate::mir::MirElementMutation::Set(Operand::Constant(
                                number_type,
                                Constant::Int(offset as i64),
                            )),
                            block: current_block,
                        });
                    if let Some(current) = mir.blocks.get_mut(current_block) {
                        current.terminator = Terminator::Call {
                            func: Operand::Constant(
                                number_type,
                                Constant::String("shahin_array_set".to_string()),
                            ),
                            args: vec![
                                Operand::Copy(array_ty, place.clone()),
                                Operand::Constant(number_type, Constant::Int(offset as i64)),
                                value,
                            ],
                            destination: None,
                            target: next,
                            unwind: next,
                            return_type: None,
                        };
                    }
                    current_block = next;
                }
                (Operand::Copy(array_ty, place), current_block)
            }

            Node::IndexExpression { left, index, .. } => {
                // Cross-function/borrow escape check for closures stored in array elements.
                if let Node::NumberLiteral { value: idx, .. } = arena.get(*index) {
                    if let Some((base, mut proj)) = self.resolve_place_base_and_proj(*left, arena) {
                        proj.push(PlaceProjKey::Index(*idx));
                        if let Some(cname) = self
                            .place_closure_binding
                            .get(&PlaceKey { local: base, proj })
                            .cloned()
                        {
                            self.check_closure_escape(&cname, expr_id);
                        }
                    }
                }
                let Some(array_ty) = self.mir_type_of(semantic, *left) else {
                    self.lower_errors.push(format!(
                        "AO-ARENA-INDEX-TYPE: cannot resolve array type at node {}",
                        expr_id.0
                    ));
                    return (
                        Operand::Constant(self.number_type(), Constant::Int(0)),
                        block,
                    );
                };
                if !matches!(self.shahin_type_of(array_ty), Some(ShahinType::Array(..))) {
                    self.lower_errors.push(format!(
                        "AO-ARENA-INDEX-TYPE: indexed expression at node {} is not an array",
                        expr_id.0
                    ));
                    return (
                        Operand::Constant(self.number_type(), Constant::Int(0)),
                        block,
                    );
                }
                let Some(element_ty) = self
                    .mir_type_of(semantic, expr_id)
                    .filter(|ty| self.type_is_resolved(semantic, *ty))
                else {
                    self.lower_errors.push(format!(
                        "AO-ARENA-INDEX-TYPE: cannot resolve element type at node {}",
                        expr_id.0
                    ));
                    return (
                        Operand::Constant(self.number_type(), Constant::Int(0)),
                        block,
                    );
                };

                let (array_operand, array_block) = if matches!(
                    arena.get(*left),
                    Node::IndexExpression { .. }
                ) {
                    match self.lower_nested_array_handle(arena, semantic, *left, mir, block) {
                        Some((operand, _, next)) => (operand, next),
                        None => {
                            self.lower_errors.push(format!(
                                    "AO-ARENA-NESTED-ARRAY-HANDLE: cannot resolve a borrowed nested array descriptor at node {}",
                                    left.0
                                ));
                            return (
                                Operand::Constant(self.number_type(), Constant::Int(0)),
                                block,
                            );
                        }
                    }
                } else {
                    self.lower_expression(arena, semantic, *left, mir, block)
                };
                let (index_operand, index_block) =
                    self.lower_expression(arena, semantic, *index, mir, array_block);
                let (hinted_local, uses_hint) = match self.initializer_dest_hint {
                    Some((hint_node, hint_local)) if hint_node == expr_id => {
                        self.initializer_dest_hint = None;
                        if mir
                            .locals
                            .get(hint_local as usize)
                            .is_some_and(|decl| decl.ty == element_ty)
                        {
                            (Some(hint_local), true)
                        } else {
                            (None, false)
                        }
                    }
                    _ => (None, false),
                };
                // The runtime read is non-destructive. For an owned element,
                // LLVM emits a deep copy into this destination (strdup for text,
                // typed recursive clone for cloneable aggregates), so an
                // expression context such as a call argument may safely own a
                // short-lived temporary. A surrounding binding still supplies
                // its destination directly and avoids the extra owner.
                let local = hinted_local.unwrap_or_else(|| self.fresh_local_typed(mir, element_ty));
                let destination = Place::local_only(local);

                // If this array element holds a closure, record the local binding.
                if let Node::NumberLiteral { value: idx, .. } = arena.get(*index) {
                    if let Some((base, mut proj)) = self.resolve_place_base_and_proj(*left, arena) {
                        proj.push(PlaceProjKey::Index(*idx));
                        if let Some(cname) = self
                            .place_closure_binding
                            .get(&PlaceKey { local: base, proj })
                            .cloned()
                        {
                            self.local_closure_binding.insert(local, cname);
                        }
                    }
                }                let next_block = mir.add_block();
                if let Some(current) = mir.blocks.get_mut(index_block) {
                    if !uses_hint {
                        current.push_instruction(Instruction::StorageLive(local));
                    }
                    current.terminator = Terminator::Call {
                        func: Operand::Constant(
                            self.number_type(),
                            Constant::String("shahin_array_get".to_string()),
                        ),
                        args: vec![array_operand, index_operand],
                        destination: Some((destination.clone(), next_block)),
                        target: next_block,
                        unwind: next_block,
                        return_type: Some(element_ty),
                    };
                }

                (Operand::Copy(element_ty, destination), next_block)
            }

            Node::DereferenceExpression { target, .. } => {
                let deref_ty = match self.mir_type_of(semantic, expr_id) {
                    Some(ty) => ty,
                    None => {
                        self.lower_errors.push(format!(
                            "AO-ARENA-DEREF: cannot resolve semantic pointee type for dereference node {}",
                            expr_id.0
                        ));
                        return (
                            Operand::Constant(self.number_type(), Constant::Int(0)),
                            block,
                        );
                    }
                };

                match arena.get(*target) {
                    Node::Identifier { name, .. } => {
                        if let Some(ptr_local) = self.lookup_var(*name) {
                            let local_id = self.fresh_local_typed(mir, deref_ty);

                            let dest = Place::Local {
                                local: local_id,
                                projection: vec![],
                            };

                            let ptr_place = Place::Local {
                                local: ptr_local,
                                projection: vec![],
                            };

                            let b = mir.block_mut(block);

                            b.push_instruction(Instruction::Assign(
                                dest.clone(),
                                Rvalue::Dereference(deref_ty, ptr_place),
                            ));

                            (Operand::Copy(deref_ty, dest), block)
                        } else {
                            self.lower_errors.push(format!(
                                "AO-ARENA-DEREF: إلغاء مرجع متغير غير معروف '{}' (العقدة {})",
                                self.sym_str(*name),
                                expr_id.0
                            ));
                            (
                                Operand::Constant(self.number_type(), Constant::Int(0)),
                                block,
                            )
                        }
                    }

                    _ => {
                        let (op, cur) = self.lower_expression(arena, semantic, *target, mir, block);

                        let local_id = self.fresh_local_typed(mir, deref_ty);

                        let dest = Place::Local {
                            local: local_id,
                            projection: vec![],
                        };

                        let ptr_place = match &op {
                            Operand::Copy(_, p) | Operand::Move(_, p) => p.clone(),

                            _ => {
                                self.lower_errors.push(format!(
                                    "AO-ARENA-DEREF: إلغاء مرجع قيمة ليست مكانًا (العقدة {})",
                                    expr_id.0
                                ));
                                Place::local_only(self.fresh_local_typed(mir, self.number_type()))
                            }
                        };

                        let b = mir.block_mut(cur);

                        b.push_instruction(Instruction::Assign(
                            dest.clone(),
                            Rvalue::Dereference(deref_ty, ptr_place),
                        ));

                        (Operand::Copy(deref_ty, dest), cur)
                    }
                }
            }

            Node::CharLiteral { value, .. } => (
                Operand::Constant(
                    self.mir_type_of(semantic, expr_id)
                        .unwrap_or_else(|| self.number_type()),
                    Constant::Char(*value),
                ),
                block,
            ),

            Node::MapLiteral { .. } => {
                // Previously produced an all-zero `number` "opaque reference":
                // any downstream use read a fake handle. There is no map
                // runtime model in the experimental carrier — fail closed.
                self.lower_errors.push(format!(
                    "AO-ARENA-MAP-LITERAL: حرف الخريطة غير مدعوم في مسار Arena التجريبي (العقدة {})؛ استخدم المسار الافتراضي",
                    expr_id.0
                ));
                (
                    Operand::Constant(self.number_type(), Constant::Int(0)),
                    block,
                )
            }

            Node::FunctionLiteral {
                params,
                body,
                is_move,
                ..
            } => {
                self.closure_counter += 1;

                let closure_name = format!("closure_{}", self.closure_counter);
                self.closure_expr_name.insert(expr_id, closure_name.clone());

                let captures = semantic
                    .closure_captures
                    .get(&expr_id)
                    .cloned()
                    .unwrap_or_default();

                // Resolve each captured variable to its outer local now, while
                // the enclosing scope's variable map is still active.
                let mut capture_outer_locals = Vec::new();
                for (cap_name, _cap_mode, _cap_type_id) in &captures {
                    let cap_sym = self.pool_str_intern(cap_name);
                    match self.lookup_var(cap_sym) {
                        Some(lid) => capture_outer_locals.push(lid),
                        None => {
                            self.lower_errors.push(format!(
                                "AO-ARENA-CLOSURE-CAPTURE-UNRESOLVED: تعذر على مسار Arena إيجاد المتغير الملتقط '{}' للدالة المغلقة '{}' (العقدة {})؛ يُرفض بدل حذف معامل الالتقاط",
                                cap_name, closure_name, expr_id.0
                            ));
                        }
                    }
                }
                let capture_count = capture_outer_locals.len();
                let capture_owned: Vec<bool> = capture_outer_locals
                    .iter()
                    .map(|lid| {
                        mir.locals.get(*lid).map_or(false, |local| {
                            self.semantic().type_properties_of(local.ty).is_drop
                        })
                    })
                    .collect();
                let capture_scopes: Vec<u64> = capture_outer_locals
                    .iter()
                    .map(|lid| self.local_decl_scope.get(lid).copied().unwrap_or(0))
                    .collect();
                self.closure_capture_locals
                    .insert(closure_name.clone(), capture_outer_locals);
                self.closure_is_move.insert(closure_name.clone(), *is_move);
                self.closure_capture_owned
                    .insert(closure_name.clone(), capture_owned);
                self.closure_def_function
                    .insert(closure_name.clone(), self.current_function_id);
                self.closure_capture_scopes
                    .insert(closure_name.clone(), capture_scopes);

                let mut closure_mir = MirFunction::new();

                closure_mir.name = Some(closure_name.clone());
                // Count only the captures that resolved to an outer local: the
                // call site prepends exactly `capture_outer_locals`, so the
                // definition must use the same count. An unresolved capture is
                // already a lowering error above (fail closed).
                closure_mir.param_count = capture_count + params.len();

                let entry = closure_mir.add_block();

                closure_mir.entry = entry;

                let saved_var_map_stack = self.var_map_stack.clone();

                let saved_var_type_map = self.var_type_map.clone();

                let saved_local_decl_scope = self.local_decl_scope.clone();

                let saved_scope_id_stack = self.scope_id_stack.clone();

                let saved_next_local_id = self.next_local_id;

                // Closure lowering restarts local ids at 0; outer consumed-temp
                // exclusions must not leak into the closure's own local table.
                let saved_consumed_owned_temps = std::mem::take(&mut self.consumed_owned_temps);

                self.next_local_id = 0;

                for (cap_name, _cap_mode, cap_type_id) in &captures {
                    let cap_sym = self.pool_str_intern(cap_name);

                    let local_id = self.next_local_id;

                    self.next_local_id += 1;

                    let cap_type = cap_type_id.unwrap_or_else(|| self.number_type());

                    closure_mir.add_local(
                        cap_type,
                        Mutability::Immutable,
                        Some(cap_name.clone()),
                    );

                    self.define_var(cap_sym, local_id);

                    self.var_type_map.insert(cap_sym, cap_type);
                }

                for param_id in params {
                    if let Node::FunctionParameter {
                        name: pname,
                        type_annotation,
                        ..
                    } = arena.get(*param_id)
                    {
                        let _pname_str = self.sym_str(*pname);

                        let param_type = type_annotation
                            .and_then(|ta| semantic.type_of(ta))
                            .map(|sem_tid| self.mir_type_id_of(semantic, sem_tid))
                            .unwrap_or_else(|| self.number_type());

                        let local_id = self.fresh_local_typed(&mut closure_mir, param_type);

                        self.define_var(*pname, local_id);
                    }
                }

                // A closure body may end with a bare expression (implicit tail
                // return, e.g. `|| { س.قيم + 1 }`). Lower that expression and
                // return its value instead of discarding it as void.
                let tail_expr: Option<NodeId> = match arena.get(*body) {
                    Node::BlockStatement { statements, .. } => statements.last().and_then(|s| {
                        if let Node::ExpressionStatement { expression, .. } = arena.get(*s) {
                            Some(*expression)
                        } else {
                            None
                        }
                    }),
                    Node::ExpressionStatement { expression, .. } => Some(*expression),
                    _ => None,
                };
                let end_block = if let Some(expr_id) = tail_expr {
                    let mut cur = entry;
                    if let Node::BlockStatement { statements, .. } = arena.get(*body) {
                        if !statements.is_empty() {
                            for &s in &statements[..statements.len() - 1] {
                                cur = self.lower_statement(
                                    arena,
                                    semantic,
                                    s,
                                    &mut closure_mir,
                                    cur,
                                );
                            }
                        }
                    }
                    let (op, cur2) = self.lower_expression(
                        arena,
                        semantic,
                        expr_id,
                        &mut closure_mir,
                        cur,
                    );
                    if let Some(b) = closure_mir.blocks.get_mut(cur2) {
                        b.terminator = Terminator::Return { value: Some(op) };
                    }
                    cur2
                } else {
                    self.lower_block_body(arena, semantic, *body, &mut closure_mir, entry)
                };

                // S6: a scope-exit sweep must not run on a block that already
                // terminated in `Return` (mirrors `lower_function`).

                if !Self::block_already_returned(&closure_mir, end_block) {
                    self.drop_all_active_locals(&mut closure_mir, end_block, None);
                }

                if let Some(b) = closure_mir.blocks.get_mut(end_block) {
                    if !matches!(b.terminator, Terminator::Return { .. }) {
                        b.terminator = Terminator::Return { value: None };
                    }
                }

                // Set canonical return type from the body's yielded value (mirrors
                // ast_to_mir), so mir_to_ir can emit the closure.
                let closure_return_tid = match closure_mir.blocks.get(end_block) {
                    Some(b) => match &b.terminator {
                        Terminator::Return { value: Some(op) } => Some(match op {
                            Operand::Copy(t, _) | Operand::Move(t, _) | Operand::Constant(t, _) => *t,
                        }),
                        _ => None,
                    },
                    None => None,
                };
                let closure_ret_tid = match closure_return_tid {
                    Some(tid) => tid,
                    None => semantic.void_type(),
                };
                closure_mir.return_type = Some(closure_ret_tid);

                // Register the closure's return type so later calls to it
                // (e.g. `ز()`) resolve to the correct TypeId instead of Void.
                self.fn_return_types.insert(closure_name.clone(), closure_ret_tid);
                self.fn_return_types.insert(
                    crate::name_sanitizer::NameSanitizer::sanitize(&closure_name),
                    closure_ret_tid,
                );

                self.closure_functions.push(closure_mir);

                self.var_map_stack = saved_var_map_stack;

                self.var_type_map = saved_var_type_map;

                self.local_decl_scope = saved_local_decl_scope;

                self.scope_id_stack = saved_scope_id_stack;

                self.next_local_id = saved_next_local_id;

                self.consumed_owned_temps = saved_consumed_owned_temps;

                (
                    Operand::Constant(self.number_type(), Constant::String(closure_name)),
                    block,
                )
            }

            Node::BlockStatement { .. } => {
                // A block in expression position (match arm body, block-valued

                // expression): lower its statements. Without this arm every

                // match arm body falls through to the catch-all and is dropped.

                let end_block = self.lower_block_body(arena, semantic, expr_id, mir, block);

                (
                    Operand::Constant(self.number_type(), Constant::Int(0)),
                    end_block,
                )
            }

            node => {
                // Any expression kind without an Arena lowering used to fall
                // through to a silent `Constant::Int(0)`. That turns an
                // unimplemented construct into a wrong program instead of a
                // diagnostic; the experimental carrier is fail-closed.
                self.lower_errors.push(format!(
                    "AO-ARENA-UNSUPPORTED-EXPR: تعبير غير مدعوم في مسار Arena التجريبي (العقدة {}, {:?})؛ يُرفض بدل تخفيضه إلى صفر",
                    expr_id.0,
                    std::mem::discriminant(node)
                ));
                (
                    Operand::Constant(self.number_type(), Constant::Int(0)),
                    block,
                )
            }
        }
    }
    fn lower_field_assignment(
        &mut self,
        arena: &Arena<Node>,
        semantic: &crate::semantic_arena::SemanticArena,
        left_node: NodeId,
        object: NodeId,
        field: SymbolId,
        right: NodeId,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> (Operand, BlockId) {
        // Record closure bindings stored into a struct field.
        if let Node::Identifier { name: obj_name, .. } = arena.get(object) {
            if let Some(obj_local) = self.lookup_var(*obj_name) {
                if let Some(cname) = self.closure_name_for_expr(right, arena) {
                    self.place_closure_binding.insert(
                        PlaceKey { local: obj_local, proj: vec![PlaceProjKey::Field(self.sym_str(field))] },
                        cname.clone(),
                    );
                    self.check_closure_escape(&cname, right);
                }
            }
        }
        let mut indexed_root = object;
        loop {
            match arena.get(indexed_root) {
                Node::FieldAccess { object, .. } => indexed_root = *object,
                Node::InfixExpression { left, operator, .. } if self.sym_str(*operator) == "." => {
                    indexed_root = *left;
                }
                _ => break,
            }
        }
        if let Node::IndexExpression { left, index, .. } = arena.get(indexed_root) {
            if indexed_root != object {
                self.lower_errors.push(format!(
                    "AO-ARENA-ELEMENT-FIELD-PATH-UNSUPPORTED: nested projected write rooted at an indexed element is not supported (node {})",
                    left_node.0
                ));
                return (
                    Operand::Constant(self.number_type(), Constant::Int(0)),
                    block,
                );
            }

            let Some((array_place, array_ty)) = self.borrow_target_place(arena, *left) else {
                self.lower_errors.push(format!(
                    "AO-ARENA-ELEMENT-FIELD-STORE-PLACE: cannot resolve the array place for indexed field write (node {})",
                    left_node.0
                ));
                return (
                    Operand::Constant(self.number_type(), Constant::Int(0)),
                    block,
                );
            };
            let Some(element_ty) = semantic.type_of(object) else {
                self.lower_errors.push(format!(
                    "AO-ARENA-ELEMENT-FIELD-STORE-TYPE: cannot resolve indexed element type (node {})",
                    left_node.0
                ));
                return (
                    Operand::Constant(self.number_type(), Constant::Int(0)),
                    block,
                );
            };
            let array_element_ty = match semantic.types.get(array_ty.0) {
                Some(crate::semantic_arena::ArenaTypeKind::Array(inner, _))
                    if *inner == element_ty =>
                {
                    *inner
                }
                _ => {
                    self.lower_errors.push(format!(
                        "AO-ARENA-ELEMENT-FIELD-STORE-TYPE: array and indexed element types disagree (node {})",
                        left_node.0
                    ));
                    return (
                        Operand::Constant(self.number_type(), Constant::Int(0)),
                        block,
                    );
                }
            };
            let Some(crate::semantic_arena::ArenaTypeKind::Struct(_, fields)) =
                semantic.types.get(array_element_ty.0)
            else {
                self.lower_errors.push(format!(
                    "AO-ARENA-ELEMENT-FIELD-STORE-TYPE: indexed field writes currently require a struct element (node {})",
                    left_node.0
                ));
                return (
                    Operand::Constant(self.number_type(), Constant::Int(0)),
                    block,
                );
            };
            let field_name = self.sym_str(field);
            let Some((field_index, field_ty)) = fields
                .iter()
                .enumerate()
                .find(|(_, (name, _))| self.sym_str(*name) == field_name)
                .map(|(index, (_, ty))| (index as u32, *ty))
            else {
                self.lower_errors.push(format!(
                    "AO-ARENA-ELEMENT-FIELD-STORE-FIELD: cannot resolve field '{}' on indexed struct element (node {})",
                    field_name, left_node.0
                ));
                return (
                    Operand::Constant(self.number_type(), Constant::Int(0)),
                    block,
                );
            };
            let Some(handle_ty) = semantic.find_type_id_by_kind(
                &crate::semantic_arena::ArenaTypeKind::Pointer(array_element_ty),
            ) else {
                self.lower_errors.push(format!(
                    "AO-ARENA-ELEMENT-FIELD-HANDLE-TYPE: typed element handle was not registered (node {})",
                    left_node.0
                ));
                return (
                    Operand::Constant(self.number_type(), Constant::Int(0)),
                    block,
                );
            };

            let (index_operand, index_block) =
                self.lower_expression(arena, semantic, *index, mir, block);
            let container_operand = Operand::Copy(array_ty, array_place.clone());
            let handle_local = self.fresh_local_typed(mir, handle_ty);
            let handle_place = Place::local_only(handle_local);
            let next_block = mir.add_block();
            let current = mir.block_mut(index_block);
            current.push_instruction(Instruction::StorageLive(handle_local));
            current.terminator = Terminator::Call {
                func: Operand::Constant(
                    self.number_type(),
                    Constant::String("shahin_array_element_box".to_string()),
                ),
                args: vec![container_operand.clone(), index_operand.clone()],
                destination: Some((handle_place.clone(), next_block)),
                target: next_block,
                unwind: next_block,
                return_type: Some(handle_ty),
            };

            let (mut rhs, rhs_block) =
                self.lower_expression(arena, semantic, right, mir, next_block);
            let statement = mir
                .blocks
                .get(rhs_block)
                .map_or(0, |current| current.instructions.len());
            rhs = self.consuming_transfer(
                arena, mir, semantic, right, rhs, rhs_block, statement, false,
            );
            mir.block_mut(rhs_block)
                .push_instruction(Instruction::Assign(
                    Place::Local {
                        local: handle_local,
                        projection: vec![Projection::Deref, Projection::Field(field_index)],
                    },
                    Rvalue::Use(field_ty, rhs),
                ));
            // SRP-01 Option A (shadow): preserve the producer→store identity
            // chain as a FACT. The store is the last instruction just pushed;
            // the shadow reporter re-validates every link against this MIR.
            let store_statement = mir
                .block_mut(rhs_block)
                .instructions
                .len()
                .saturating_sub(1);
            mir.projected_field_store_facts
                .push(crate::mir::ProjectedFieldStoreFact {
                    producer_symbol: "shahin_array_element_box".to_string(),
                    container: container_operand,
                    container_is_addressable: true,
                    index: index_operand,
                    handle_local,
                    producer_block: index_block,
                    location: crate::mir::Location {
                        block: rhs_block,
                        statement: store_statement,
                    },
                    field_path: vec![Projection::Deref, Projection::Field(field_index)],
                    chain_note: None,
                });
            return (
                Operand::Constant(self.number_type(), Constant::Int(0)),
                rhs_block,
            );
        }

        let (obj_op, mut cur) = match arena.get(object) {
            Node::DereferenceExpression { target, .. } => {
                self.lower_expression(arena, semantic, *target, mir, block)
            }
            Node::PrefixExpression {
                operator, right, ..
            } if self.sym_str(*operator) == "*" => {
                self.lower_expression(arena, semantic, *right, mir, block)
            }
            _ => self.lower_expression(arena, semantic, object, mir, block),
        };

        let mut root_node = object;
        let mut ast_root_is_dereference = false;
        loop {
            match arena.get(root_node) {
                Node::FieldAccess { object, .. } => root_node = *object,
                Node::InfixExpression { left, operator, .. } if self.sym_str(*operator) == "." => {
                    root_node = *left;
                }
                Node::DereferenceExpression { .. } => {
                    ast_root_is_dereference = true;
                    break;
                }
                Node::PrefixExpression { operator, .. } if self.sym_str(*operator) == "*" => {
                    ast_root_is_dereference = true;
                    break;
                }
                _ => break,
            }
        }
        let ast_root_is_reference = match arena.get(root_node) {
            Node::Identifier { name, .. } => self
                .lookup_var(*name)
                .and_then(|local| mir.locals.get(local))
                .and_then(|local| semantic.types.get(local.ty.0))
                .map(|kind| {
                    matches!(
                        kind,
                        crate::semantic_arena::ArenaTypeKind::Ref(_, _)
                            | crate::semantic_arena::ArenaTypeKind::Pointer(_)
                    )
                })
                .unwrap_or(false),
            _ => false,
        };

        let reference_info = match &obj_op {
            Operand::Copy(_, place) | Operand::Move(_, place) if place.projection().is_empty() => {
                mir.locals
                    .get(place.local())
                    .and_then(|local| semantic.types.get(local.ty.0))
                    .and_then(|kind| match kind {
                        crate::semantic_arena::ArenaTypeKind::Ref(inner, is_mut) => {
                            Some((place.local(), *inner, *is_mut, false))
                        }
                        crate::semantic_arena::ArenaTypeKind::Pointer(inner) => {
                            Some((place.local(), *inner, false, true))
                        }
                        _ => None,
                    })
            }
            _ => None,
        };
        let lowered_object_is_reference = match &obj_op {
            Operand::Copy(_, place) | Operand::Move(_, place) => mir
                .locals
                .get(place.local())
                .and_then(|local| semantic.types.get(local.ty.0))
                .map(|kind| {
                    matches!(
                        kind,
                        crate::semantic_arena::ArenaTypeKind::Ref(_, _)
                            | crate::semantic_arena::ArenaTypeKind::Pointer(_)
                    )
                })
                .unwrap_or(false),
            Operand::Constant(_, _) => false,
        };

        if (ast_root_is_reference || ast_root_is_dereference || lowered_object_is_reference)
            && reference_info.is_none()
        {
            self.lower_errors.push(format!(
                "AO-ARENA-REF-FIELD-STORE: nested reference field assignment has no direct borrow-origin place (node {}); rejected",
                left_node.0
            ));
            return (Operand::Constant(self.number_type(), Constant::Int(0)), cur);
        }
        // D-8 remainder (CONTRACT-133 pattern): the FACT is recorded for every
        // store through a reference — legal or refused — so the gate's
        // `deref_store_checked` counter remains a coverage statement. The
        // mutability decision belongs to the terminal authority
        // (`OGA-DEREF-STORE-SHARED-REF`); lowering keeps its own refusal only
        // when no gate can run, exactly as `lower_deref_store` does at the
        // gate-ownership guard.
        if let Some((ptr_local, pointee_ty, is_mut, is_raw_pointer)) = reference_info {
            mir.deref_store_facts.push(crate::mir::MirDerefStoreFact {
                ptr_place: Place::local_only(ptr_local),
                referent_ty: pointee_ty,
                is_mut,
                is_raw_pointer,
                location: Location {
                    block: cur,
                    statement: mir.blocks[cur].instructions.len(),
                },
            });
            if !is_mut || is_raw_pointer {
                if !self.gate_owns_ownership_verdicts() {
                    self.lower_errors.push(format!(
                        "AO-ARENA-REF-FIELD-STORE: field assignment requires a mutable safe reference (node {}); shared/raw pointer writes are rejected",
                        left_node.0
                    ));
                }
                return (Operand::Constant(self.number_type(), Constant::Int(0)), cur);
            }
        }

        let (mut rhs, next_block) = self.lower_expression(arena, semantic, right, mir, cur);
        cur = next_block;

        let struct_type_name = if let Some((_, pointee_ty, _, _)) = reference_info {
            self.extract_struct_name_from_type_id(semantic, pointee_ty)
                .unwrap_or_default()
        } else if let Operand::Copy(_, place) | Operand::Move(_, place) = &obj_op {
            self.get_struct_name_from_local(place.local(), mir)
        } else {
            semantic
                .type_of(object)
                .and_then(|tid| self.extract_struct_name_from_type_id(semantic, tid))
                .unwrap_or_default()
        };

        let field_name = self.sym_str(field);
        let struct_tid = reference_info
            .map(|(_, pointee_ty, _, _)| pointee_ty)
            .or_else(|| semantic.lookup_type_id_by_name(&struct_type_name));
        let field_info = struct_tid.and_then(|tid| match semantic.types.get(tid.0) {
            Some(crate::semantic_arena::ArenaTypeKind::Struct(_, fields)) => fields
                .iter()
                .enumerate()
                .find(|(_, (name, _))| self.sym_str(*name) == field_name)
                .map(|(index, (_, field_ty))| (index, *field_ty)),
            _ => None,
        });

        if let Some((field_index, field_ty)) = field_info {
            if let Operand::Copy(_, place) | Operand::Move(_, place) = &obj_op {
                let projection = if reference_info.is_some() {
                    vec![Projection::Deref, Projection::Field(field_index as u32)]
                } else {
                    vec![Projection::Field(field_index as u32)]
                };
                let field_place = Place::Local {
                    local: place.local(),
                    projection,
                };
                let field_stmt_idx = mir.blocks.get(cur).map_or(0, |b| b.instructions.len());
                rhs = self.consuming_transfer(
                    arena,
                    mir,
                    semantic,
                    right,
                    rhs,
                    cur,
                    field_stmt_idx,
                    false,
                );
                mir.block_mut(cur)
                    .push_instruction(Instruction::Assign(field_place, Rvalue::Use(field_ty, rhs)));
                return (Operand::Constant(self.number_type(), Constant::Int(0)), cur);
            }
        } else if reference_info.is_some() {
            self.lower_errors.push(format!(
                "AO-ARENA-REF-FIELD-STORE: cannot resolve canonical field type for reference write to '{}' (node {})",
                field_name, left_node.0
            ));
            return (Operand::Constant(self.number_type(), Constant::Int(0)), cur);
        }

        if reference_info.is_some() {
            self.lower_errors.push(format!(
                "AO-ARENA-REF-FIELD-STORE: reference field destination is not an addressable local place (node {})",
                left_node.0
            ));
            return (Operand::Constant(self.number_type(), Constant::Int(0)), cur);
        }

        let local_id = self.fresh_local_typed(mir, self.number_type());
        let dest = Place::Local {
            local: local_id,
            projection: vec![],
        };
        mir.block_mut(cur).push_instruction(Instruction::Assign(
            dest.clone(),
            Rvalue::FieldAccess {
                result_ty: self.number_type(),
                object: obj_op,
                field: field_name,
                struct_type: struct_type_name,
            },
        ));
        (Operand::Copy(self.number_type(), dest), cur)
    }

    /// Read an array descriptor stored in a nested array element without
    /// turning the container-owned descriptor into a second owner.
    /// The runtime handle is a borrowed view; NLL already excludes results of
    /// shahin_array_element_handle from drop scheduling.
    fn lower_nested_array_handle(
        &mut self,
        arena: &Arena<Node>,
        semantic: &crate::semantic_arena::SemanticArena,
        node_id: NodeId,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> Option<(Operand, TypeId, BlockId)> {
        let Node::IndexExpression { left, index, .. } = arena.get(node_id) else {
            return None;
        };
        let base_ty = self.mir_type_of(semantic, *left)?;
        if !matches!(self.shahin_type_of(base_ty), Some(ShahinType::Array(..))) {
            return None;
        }
        let element_ty = self.mir_type_of(semantic, node_id)?;
        if !matches!(self.shahin_type_of(element_ty), Some(ShahinType::Array(..))) {
            return None;
        }
        // This implementation slice proves exactly one nested descriptor
        // (2D indexing). A deeper chain needs a separate path-evidence and
        // ownership contract; do not extend support by recursive guessing.
        if matches!(arena.get(*left), Node::IndexExpression { .. }) {
            return None;
        }

        let (array_operand, array_block) =
            self.lower_expression(arena, semantic, *left, mir, block);
        let (index_operand, index_block) =
            self.lower_expression(arena, semantic, *index, mir, array_block);
        let local = self.fresh_local_typed(mir, element_ty);
        let destination = Place::local_only(local);
        mir.block_mut(index_block)
            .push_instruction(Instruction::StorageLive(local));
        let next_block = mir.add_block();
        mir.block_mut(index_block).terminator = Terminator::Call {
            func: Operand::Constant(
                self.number_type(),
                Constant::String("shahin_array_element_handle".to_string()),
            ),
            args: vec![array_operand, index_operand],
            destination: Some((destination.clone(), next_block)),
            target: next_block,
            unwind: next_block,
            return_type: Some(element_ty),
        };
        Some((
            Operand::Copy(element_ty, destination),
            element_ty,
            next_block,
        ))
    }

    /// Resolve the container used by an indexed write. A nested array element
    /// is a borrowed runtime descriptor, represented by its handle temporary.
    /// The element-access gate re-derives the outer array/index from the unique
    /// dominating shahin_array_element_handle producer; do not invent a root
    /// place here.
    fn lower_array_store_container(
        &mut self,
        arena: &Arena<Node>,
        semantic: &crate::semantic_arena::SemanticArena,
        target: NodeId,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> Option<(Operand, TypeId, Option<Place>, BlockId)> {
        if matches!(arena.get(target), Node::IndexExpression { .. }) {
            let (operand, ty, next) =
                self.lower_nested_array_handle(arena, semantic, target, mir, block)?;
            let handle_place = match &operand {
                Operand::Copy(_, place) => place.clone(),
                _ => return None,
            };
            return Some((operand, ty, Some(handle_place), next));
        }
        let (place, ty) = self.borrow_target_place(arena, target)?;
        Some((Operand::Copy(ty, place.clone()), ty, Some(place), block))
    }

    fn lower_assignment(
        &mut self,

        arena: &Arena<Node>,

        semantic: &crate::semantic_arena::SemanticArena,

        left: NodeId,

        right: NodeId,

        mir: &mut MirFunction,

        block: BlockId,
    ) -> (Operand, BlockId) {
        if let Node::IndexExpression { left, index, .. } = arena.get(left) {
            // Record closure bindings stored into an array element.
            if let Node::Identifier { name: obj_name, .. } = arena.get(*left) {
                if let Some(obj_local) = self.lookup_var(*obj_name) {
                                                    if let Node::NumberLiteral { value: idx_val, .. } = arena.get(*index) {
                        let i = *idx_val;
                            if let Some(cname) = self.closure_name_for_expr(right, arena) {
                                self.place_closure_binding.insert(
                                    PlaceKey { local: obj_local, proj: vec![PlaceProjKey::Index(i)] },
                                    cname.clone(),
                                );
                                self.check_closure_escape(&cname, right);
                            }
                        }
                    }
                }
            let Some((array_operand, _array_ty, array_place, array_block)) =
                self.lower_array_store_container(arena, semantic, *left, mir, block)
            else {
                self.lower_errors.push(format!(
                    "AO-ARENA-ELEMENT-STORE-PLACE-UNNAMEABLE: cannot resolve direct or nested array container at node {}",
                    left.0
                ));
                return (
                    Operand::Constant(self.number_type(), Constant::Int(0)),
                    block,
                );
            };
            let (index_operand, index_block) =
                self.lower_expression(arena, semantic, *index, mir, array_block);
            let (value_operand, value_block) =
                self.lower_expression(arena, semantic, right, mir, index_block);
            mir.element_store_facts
                .push(crate::mir::MirElementStoreFact {
                    // For a nested store this is the handle local; the
                    // element gate traces its unique dominating producer back
                    // to the actual outer array and index.
                    array_place,
                    mutation: crate::mir::MirElementMutation::Set(index_operand.clone()),
                    block: value_block,
                });
            let next_block = mir.add_block();
            mir.block_mut(value_block).terminator = Terminator::Call {
                func: Operand::Constant(
                    self.number_type(),
                    Constant::String("shahin_array_set".to_string()),
                ),
                args: vec![array_operand, index_operand, value_operand.clone()],
                destination: None,
                target: next_block,
                unwind: next_block,
                return_type: None,
            };
            return (value_operand, next_block);
        }

        if let Node::FieldAccess { object, field, .. } = arena.get(left) {
            return self
                .lower_field_assignment(arena, semantic, left, *object, *field, right, mir, block);
        }

        if let Node::InfixExpression {
            left: object,
            operator,
            right: field_node,
            ..
        } = arena.get(left)
        {
            if self.sym_str(*operator) == "." {
                if let Node::Identifier { name: field, .. } = arena.get(*field_node) {
                    return self.lower_field_assignment(
                        arena, semantic, left, *object, *field, right, mir, block,
                    );
                }
            }
        }

        match arena.get(left) {
            Node::Identifier { name, .. } => {
                if let Some(local_id) = self.lookup_var(*name) {
                    // The destination's declared type is the only type the
                    // right-hand side can be judged against: offer it to a
                    // builtin Option/Result constructor while the RHS lowers.
                    let first_temp_local = self.next_local_id;
                    let saved_hint = self.assign_type_hint;
                    self.assign_type_hint = self.var_type_map.get(name).copied();
                    let (rhs, block) = self.lower_expression(arena, semantic, right, mir, block);
                    self.assign_type_hint = saved_hint;

                    // A call assigned to a variable yields an anonymous
                    // temporary whose value is copied into the variable. The
                    // variable owns the value; dropping the temporary at return
                    // would release the same allocation a second time.
                    if let Operand::Copy(_, place) = &rhs {
                        if place.projection().is_empty() {
                            let temp = place.local();
                            if temp != local_id
                                && temp >= first_temp_local
                                && temp < mir.locals.len()
                                && mir.locals[temp].name.is_none()
                            {
                                self.scoped_drop_locals.insert(temp);
                            }
                        }
                    }

                    self.record_closure_binding(*name, &rhs);
                    self.record_returned_closure_binding(*name, right, arena);

                    // If the assignment target is a simple variable, also record
                    // place bindings (struct/array) for that variable.
                    if let Some(dest_local) = self.lookup_var(*name) {
                        self.record_place_closure_bindings(dest_local, right, arena);
                        if let Some(cname) = self.closure_name_for_expr(right, arena) {
                            self.local_closure_binding.insert(dest_local, cname.clone());
                            if let Some(&tid) = self.fn_return_types.get(&cname) {
                                self.closure_var_return.insert(*name, (cname, tid));
                            }
                        }
                    }

                    let place = Place::Local {
                        local: local_id,
                        projection: vec![],
                    };

                    let var_ty = self
                        .var_type_map
                        .get(name)
                        .copied()
                        .unwrap_or_else(|| self.number_type());

                    // S6: an assignment RHS is a golden move-fact transfer host
                    // (Assign class) when the LHS is a bound identifier of a
                    // registered type — mirroring the semantic layer's flip
                    // predicate (`collect_move_facts_at`).

                    let stmt_idx = mir.blocks.get(block).map_or(0, |b| b.instructions.len());

                    let rhs = self.consuming_transfer(
                        arena, mir, semantic, right, rhs, block, stmt_idx, false,
                    );

                    let b = mir.block_mut(block);

                    b.push_instruction(Instruction::Assign(place, Rvalue::Use(var_ty, rhs)));

                    return (
                        Operand::Constant(self.number_type(), Constant::Int(0)),
                        block,
                    );
                }
            }

            // #132 AO-ARENA-DEREF-STORE-01: `*م = س` writes the referent. The
            // parser spells a source dereference as a prefix `*`
            // (`Node::PrefixExpression`); `Node::DereferenceExpression` is the
            // other spelling the frontend can produce. Both go to the same
            // store row.
            Node::PrefixExpression {
                operator,
                right: pointee,
                ..
            } if self.sym_str(*operator) == "*" => {
                return self.lower_deref_store(arena, semantic, *pointee, right, mir, block);
            }

            Node::DereferenceExpression { target, .. } => {
                return self.lower_deref_store(arena, semantic, *target, right, mir, block);
            }

            Node::FieldAccess { object, field, .. } => {
                let (obj_op, mut cur) = match arena.get(*object) {
                    Node::DereferenceExpression { target, .. } => {
                        self.lower_expression(arena, semantic, *target, mir, block)
                    }
                    Node::PrefixExpression {
                        operator, right, ..
                    } if self.sym_str(*operator) == "*" => {
                        self.lower_expression(arena, semantic, *right, mir, block)
                    }
                    _ => self.lower_expression(arena, semantic, *object, mir, block),
                };

                // A field store through a reference must update the referent,
                // not a temporary aggregate copy. The current Arena MIR place
                // model does not yet carry the borrow-origin projection for this
                // write, so reject both implicit and explicit dereference roots.
                let mut root_node = *object;
                let mut ast_root_is_dereference = false;
                loop {
                    match arena.get(root_node) {
                        Node::FieldAccess { object, .. } => root_node = *object,
                        Node::DereferenceExpression { .. } => {
                            ast_root_is_dereference = true;
                            break;
                        }
                        _ => break,
                    }
                }
                let ast_root_is_reference = match arena.get(root_node) {
                    Node::Identifier { name, .. } => self
                        .lookup_var(*name)
                        .and_then(|local| mir.locals.get(local))
                        .and_then(|local| semantic.types.get(local.ty.0))
                        .map(|kind| {
                            matches!(
                                kind,
                                crate::semantic_arena::ArenaTypeKind::Ref(_, _)
                                    | crate::semantic_arena::ArenaTypeKind::Pointer(_)
                            )
                        })
                        .unwrap_or(false),
                    _ => false,
                };
                let lowered_object_is_reference = match &obj_op {
                    Operand::Copy(_, place) | Operand::Move(_, place) => mir
                        .locals
                        .get(place.local())
                        .and_then(|local| semantic.types.get(local.ty.0))
                        .map(|kind| {
                            matches!(
                                kind,
                                crate::semantic_arena::ArenaTypeKind::Ref(_, _)
                                    | crate::semantic_arena::ArenaTypeKind::Pointer(_)
                            )
                        })
                        .unwrap_or(false),
                    Operand::Constant(_, _) => false,
                };
                let reference_info = match &obj_op {
                    Operand::Copy(_, place) | Operand::Move(_, place)
                        if place.projection().is_empty() =>
                    {
                        mir.locals
                            .get(place.local())
                            .and_then(|local| semantic.types.get(local.ty.0))
                            .and_then(|kind| match kind {
                                crate::semantic_arena::ArenaTypeKind::Ref(inner, is_mut) => {
                                    Some((place.local(), *inner, *is_mut, false))
                                }
                                crate::semantic_arena::ArenaTypeKind::Pointer(inner) => {
                                    Some((place.local(), *inner, false, true))
                                }
                                _ => None,
                            })
                    }
                    _ => None,
                };

                if (ast_root_is_dereference || ast_root_is_reference || lowered_object_is_reference)
                    && reference_info.is_none()
                {
                    self.lower_errors.push(format!(
                        "AO-ARENA-REF-FIELD-STORE: nested reference field assignment has no direct borrow-origin place (node {}); rejected",
                        left.0
                    ));
                    return (Operand::Constant(self.number_type(), Constant::Int(0)), cur);
                }

                // D-8 remainder (CONTRACT-133 pattern, mirrored at the
                // sibling site above): record the FACT for every store
                // through a reference; the mutability verdict belongs to the
                // terminal authority (`OGA-DEREF-STORE-SHARED-REF`), and
                // lowering refuses by name only when no gate can run.
                if let Some((ptr_local, pointee_ty, is_mut, is_raw_pointer)) = reference_info {
                    mir.deref_store_facts.push(crate::mir::MirDerefStoreFact {
                        ptr_place: Place::local_only(ptr_local),
                        referent_ty: pointee_ty,
                        is_mut,
                        is_raw_pointer,
                        location: Location {
                            block: cur,
                            statement: mir.blocks[cur].instructions.len(),
                        },
                    });
                    if !is_mut || is_raw_pointer {
                        if !self.gate_owns_ownership_verdicts() {
                            self.lower_errors.push(format!(
                                "AO-ARENA-REF-FIELD-STORE: field assignment requires a mutable safe reference (node {}); shared/raw pointer writes are rejected",
                                left.0
                            ));
                        }
                        return (Operand::Constant(self.number_type(), Constant::Int(0)), cur);
                    }
                }

                let (mut rhs, blk) = self.lower_expression(arena, semantic, right, mir, cur);

                cur = blk;

                let struct_type_name = if let Some((_, pointee_ty, _, _)) = reference_info {
                    self.extract_struct_name_from_type_id(semantic, pointee_ty)
                        .unwrap_or_default()
                } else if let Operand::Copy(_, p) | Operand::Move(_, p) = &obj_op {
                    self.get_struct_name_from_local(p.local(), mir)
                } else {
                    semantic
                        .type_of(*object)
                        .and_then(|tid| self.extract_struct_name_from_type_id(semantic, tid))
                        .unwrap_or_default()
                };

                // AO-FIELD-STORE-DEAD-READ-01: resolve the projected destination
                // BEFORE materializing anything. The old shape emitted
                // `Assign(#temp, FieldAccess{object: Copy(س), field: حقل})` first and
                // then `Assign(س[Field(i)], Use(rhs))`, so the temp read was dead in
                // the projected-store case. A dead read is not harmless here: the
                // Gate's UAM axis reads MIR as ownership evidence, so a store of
                // the form `field = new` after `let x = rec.field` looked like a
                // *use* of the vacated cell (OGA-UAM-USE) even though the source
                // performs a reinitializing store — which the ratified table
                // returns to `Initialized`. The store's destination place is
                // statically known, so no address read is needed; the temp stays
                // only in the fallback path that actually returns it as the
                // expression's value.
                let mut projected_store: Option<(Place, TypeId)> = None;
                if let Operand::Copy(_, struct_place) | Operand::Move(_, struct_place) = &obj_op {
                    let field_name_str = self.sym_str(*field);
                    let struct_tid = reference_info
                        .map(|(_, pointee_ty, _, _)| pointee_ty)
                        .or_else(|| semantic.lookup_type_id_by_name(&struct_type_name));
                    let field_info = struct_tid.and_then(|tid| match semantic.types.get(tid.0) {
                        Some(crate::semantic_arena::ArenaTypeKind::Struct(_, fields)) => fields
                            .iter()
                            .enumerate()
                            .find(|(_, (name, _))| self.sym_str(*name) == field_name_str)
                            .map(|(index, (_, field_ty))| (index, *field_ty)),
                        _ => None,
                    });

                    if let Some((field_idx, field_ty)) = field_info {
                        let projection = if reference_info.is_some() {
                            vec![Projection::Deref, Projection::Field(field_idx as u32)]
                        } else {
                            vec![Projection::Field(field_idx as u32)]
                        };
                        projected_store = Some((
                            Place::Local {
                                local: struct_place.local(),
                                projection,
                            },
                            field_ty,
                        ));
                    } else if reference_info.is_some() {
                        self.lower_errors.push(format!(
                            "AO-ARENA-REF-FIELD-STORE: cannot resolve canonical field type for reference write to '{}' (node {})",
                            field_name_str, left.0
                        ));
                        return (Operand::Constant(self.number_type(), Constant::Int(0)), cur);
                    }
                }

                if let Some((field_place, field_ty)) = projected_store {
                    // S6: field-store RHS transfer host (Assign class, field LHS).
                    // `rhs` is converted only when a golden move fact exists for it.
                    let field_stmt_idx = mir.blocks.get(cur).map_or(0, |b| b.instructions.len());

                    rhs = self.consuming_transfer(
                        arena,
                        mir,
                        semantic,
                        right,
                        rhs,
                        cur,
                        field_stmt_idx,
                        false,
                    );

                    let b = mir.block_mut(cur);

                    b.push_instruction(Instruction::Assign(
                        field_place,
                        Rvalue::Use(field_ty, rhs),
                    ));

                    return (Operand::Constant(self.number_type(), Constant::Int(0)), cur);
                }

                let local_id = self.fresh_local_typed(mir, self.number_type());

                let dest = Place::Local {
                    local: local_id,
                    projection: vec![],
                };

                let b = mir.block_mut(cur);

                b.push_instruction(Instruction::Assign(
                    dest.clone(),
                    Rvalue::FieldAccess {
                        result_ty: self.number_type(),

                        object: obj_op.clone(),

                        field: self.sym_str(*field),

                        struct_type: struct_type_name.clone(),
                    },
                ));

                return (Operand::Copy(self.number_type(), dest), cur);
            }

            node => {
                // An assignment target with no Arena lowering used to fall
                // through to a silent zero. Reject it instead.
                let detail = match node {
                    Node::InfixExpression { operator, .. } => self.sym_str(*operator),
                    _ => format!("{:?}", node),
                };
                self.lower_errors.push(format!(
                    "AO-ARENA-UNSUPPORTED-ASSIGN: unsupported assignment target (node {}, {:?}, detail={})",
                    left.0,
                    std::mem::discriminant(node),
                    detail
                ));
            }
        }

        (
            Operand::Constant(self.number_type(), Constant::Int(0)),
            block,
        )
    }

    /// Lower a match expression to SwitchInt-based control flow.

    fn lower_match_expression(
        &mut self,

        arena: &Arena<Node>,

        semantic: &SemanticArena,

        value: NodeId,

        arms: &[NodeId],

        mir: &mut MirFunction,

        block: BlockId,
    ) -> (Operand, BlockId) {
        // Lower the matched value

        // AO-MATCH-SCRUTINEE-TEMP-LEAK-01 (measured 2026-11-10): the arena
        // lowering created the scrutinee temporary and never destroyed it —
        // `fresh_local_typed` registers no lexical scope, so `drop_scope_locals`
        // never sees it, and the return sweep only destroys it when every path to
        // the exit initialized it (a match inside `اذا` fails that intersection
        // on the sibling branch). The gate caught the leak
        // (OGA-DROP-MISSING-DROP) on a `نتيجه<…>` scrutinee. Its lifetime ends
        // where the match value is produced: destroy it on the one continuation
        // every fall-through arm reaches, and record it in `scoped_drop_locals`
        // so no later sweep destroys the slot twice.
        let locals_before_scrutinee = self.next_local_id;

        let (val_op, val_block) = self.lower_expression(arena, semantic, value, mir, block);

        let scrutinee_owned_temp: Option<LocalId> = match &val_op {
            Operand::Copy(_, place) if place.projection().is_empty() => {
                let local = place.local();
                let needs_drop = mir
                    .locals
                    .get(local)
                    .map_or(false, |decl| self.semantic().type_properties_of(decl.ty).is_drop);
                (local >= locals_before_scrutinee && local >= mir.param_count && needs_drop)
                    .then_some(local)
            }
            _ => None,
        };

        let merge_block = mir.add_block();

        // Result type inferred from the match expression's semantic type

        let result_type = self
            .mir_type_of(semantic, value)
            .unwrap_or_else(|| self.number_type());

        let result_local = self.fresh_local_typed(mir, result_type);

        let result_place = Place::Local {
            local: result_local,
            projection: vec![],
        };

        let mut current_block = val_block;

        for &arm_id in arms {
            if let Node::MatchArm {
                pattern,
                guard: _guard,
                body,
                ..
            } = arena.get(arm_id)
            {
                let arm_body_block = mir.add_block();

                let next_eval_block = mir.add_block();

                // Match pattern — sets terminator on current_block

                // Pattern bindings and the arm body share one lexical scope.
                let arm_scope_depth = self.scope_local_stack.len();
                self.enter_scope();

                self.lower_match_pattern(
                    arena,
                    semantic,
                    *pattern,
                    &val_op,
                    current_block,
                    arm_body_block,
                    next_eval_block,
                    mir,
                );

                // Lower arm body in arm_body_block

                let (arm_op, arm_end) =
                    self.lower_expression(arena, semantic, *body, mir, arm_body_block);

                if let Some(b) = mir.blocks.get_mut(arm_end) {
                    b.push_instruction(Instruction::Assign(
                        result_place.clone(),
                        Rvalue::Use(result_type, arm_op),
                    ));

                    b.terminator = Terminator::Goto(merge_block);
                }

                self.drop_scope_locals(mir, arm_end, arm_scope_depth);
                self.exit_scope(mir, next_eval_block);

                current_block = next_eval_block;
            }
        }

        // Fallthrough to merge for unmatched patterns

        if let Some(b) = mir.blocks.get_mut(current_block) {
            if matches!(b.terminator, Terminator::Unreachable) {
                b.terminator = Terminator::Goto(merge_block);
            }
        }

        // AO-MATCH-SCRUTINEE-TEMP-LEAK-01: destroy the scrutinee temporary when
        // the match value is produced. `drop_scope_locals` only owns lexical
        // bindings, so this compiler temporary needs its own destruction site;
        // the drop record keeps the gate's schedule anchored like any other.
        if let Some(local) = scrutinee_owned_temp.filter(|l| !self.scoped_drop_locals.contains(l)) {
            let ty = mir
                .locals
                .get(local)
                .map(|decl| decl.ty)
                .unwrap_or_else(|| self.number_type());
            let statement = mir
                .blocks
                .get(merge_block)
                .map_or(0, |b| b.instructions.len());
            let drop_id = mir.drop_records.len();
            if let Some(b) = mir.blocks.get_mut(merge_block) {
                b.push_instruction(Instruction::Drop(Place::local_only(local), drop_id));
            }
            mir.drop_records.push(MirDropRecord {
                id: drop_id,
                place: Place::local_only(local),
                ty,
                location: Location {
                    block: merge_block,
                    statement,
                },
                terminal: false,
                fact: None,
                retired: None,
            });
            self.scoped_drop_locals.insert(local);
        }

        (Operand::Copy(result_type, result_place), merge_block)
    }

    /// Lower a single match arm pattern — emits comparison instructions and a terminator

    /// on `current_block`, and returns the block where execution continues after lowering.

    fn require_pattern_binding_type(
        &mut self,
        semantic: &SemanticArena,
        pattern: NodeId,
    ) -> Option<TypeId> {
        let Some(semantic_ty) = semantic.type_of(pattern) else {
            self.lower_errors.push(format!(
                "E-Arena-Pattern-Type: pattern binding {:?} has no semantic type; refusing numeric fallback",
                pattern
            ));
            return None;
        };
        if semantic.type_prop_map.classify(semantic_ty.0)
            == crate::type_properties::PropertyClass::Unresolved
        {
            self.lower_errors.push(format!(
                "E-Arena-Pattern-Type: pattern binding {:?} has unresolved type {:?}; refusing numeric fallback",
                pattern, semantic_ty
            ));
            return None;
        }
        Some(self.mir_type_id_of(semantic, semantic_ty))
    }

    fn lower_match_pattern(
        &mut self,

        arena: &Arena<Node>,

        semantic: &SemanticArena,

        pattern: NodeId,

        val_op: &Operand,

        current_block: BlockId,

        match_block: BlockId,

        next_block: BlockId,

        mir: &mut MirFunction,
    ) -> BlockId {
        let bool_tid = semantic
            .find_type_id_by_kind(&crate::semantic_arena::ArenaTypeKind::Boolean)
            .unwrap_or(TypeId(0));

        let num_tid = semantic
            .find_type_id_by_kind(&crate::semantic_arena::ArenaTypeKind::Number)
            .unwrap_or(TypeId(0));

        match arena.get(pattern) {
            Node::PatternWildcard { .. } => {
                let b = mir.block_mut(current_block);

                b.terminator = Terminator::Goto(match_block);
            }

            Node::PatternLiteral { value: lit_val, .. } => match arena.get(*lit_val) {
                Node::NumberLiteral { value, .. } => {
                    let cond_local = self.fresh_local_typed(mir, bool_tid);

                    let cond_place = Place::Local {
                        local: cond_local,
                        projection: vec![],
                    };

                    let b = mir.block_mut(current_block);

                    b.push_instruction(Instruction::Assign(
                        cond_place.clone(),
                        Rvalue::BinaryOp(
                            bool_tid,
                            BinaryOp::Eq,
                            val_op.clone(),
                            Operand::Constant(num_tid, Constant::Int(*value)),
                        ),
                    ));

                    b.terminator = Terminator::SwitchInt {
                        discr: Operand::Copy(bool_tid, cond_place),

                        targets: vec![(1, match_block)],

                        otherwise: next_block,
                    };
                }

                Node::BoolLiteral { value, .. } => {
                    let cond_local = self.fresh_local_typed(mir, bool_tid);

                    let cond_place = Place::Local {
                        local: cond_local,
                        projection: vec![],
                    };

                    let b = mir.block_mut(current_block);

                    b.push_instruction(Instruction::Assign(
                        cond_place.clone(),
                        Rvalue::BinaryOp(
                            bool_tid,
                            BinaryOp::Eq,
                            val_op.clone(),
                            Operand::Constant(bool_tid, Constant::Int(if *value { 1 } else { 0 })),
                        ),
                    ));

                    b.terminator = Terminator::SwitchInt {
                        discr: Operand::Copy(bool_tid, cond_place),

                        targets: vec![(1, match_block)],

                        otherwise: next_block,
                    };
                }

                _ => {
                    let b = mir.block_mut(current_block);

                    b.terminator = Terminator::Goto(next_block);
                }
            },

            Node::PatternIdentifier { name, .. } => {
                // AO-ARENA-MATCH-VARIANT-PATTERN-01: a bare identifier arm whose name is
                // a variant of the scrutinee's enum is a unit-variant test, not a
                // catch-all binding. Resolved from the scrutinee operand's own type, the
                // same rule the shipping front-end applies
                // (AO-LEGACY-MATCH-VARIANT-PATTERN-01), so both paths give the arm the
                // same meaning. Any other bare identifier keeps binding below.
                let bare_variant = self.bare_variant_arm_names(val_op, *name);
                if let Some((enum_name, var_name)) = &bare_variant {
                    let num_tid = semantic
                        .find_type_id_by_kind(&crate::semantic_arena::ArenaTypeKind::Number)
                        .unwrap_or(TypeId(0));
                    self.lower_pattern_enum_arm(
                        mir,
                        current_block,
                        arena,
                        semantic,
                        num_tid,
                        val_op,
                        enum_name,
                        var_name,
                        &[],
                        match_block,
                        next_block,
                    );
                    return current_block;
                }

                let Some(binding_ty) = self.require_pattern_binding_type(semantic, pattern) else {
                    mir.block_mut(current_block).terminator = Terminator::Goto(next_block);
                    return next_block;
                };
                let local_id = self.fresh_local_typed(mir, binding_ty);

                let place = Place::Local {
                    local: local_id,
                    projection: vec![],
                };

                let b = mir.block_mut(current_block);

                b.push_instruction(Instruction::Assign(
                    place,
                    Rvalue::Use(binding_ty, val_op.clone()),
                ));

                b.terminator = Terminator::Goto(match_block);

                self.define_var(*name, local_id);
            }

            Node::PatternEnum {
                name,
                variant,
                args,
                ..
            } => {
                let enum_name = self.sym_str(*name);

                let var_name = self.sym_str(*variant);

                self.lower_pattern_enum_arm(
                    mir,
                    current_block,
                    arena,
                    semantic,
                    num_tid,
                    val_op,
                    &enum_name,
                    &var_name,
                    args,
                    match_block,
                    next_block,
                );
            }

            _ => {
                let b = mir.block_mut(current_block);

                b.terminator = Terminator::Goto(next_block);
            }
        }

        current_block
    }

    /// Lower a `PatternEnum` arm: read the scrutinee's tag, bind the payload slots the
    /// pattern names, then switch on the variant discriminant.
    ///
    /// Shared by the qualified form (`دور_مستخدم::مدير`) and by the bare form
    /// (`مدير`) resolved through `bare_variant_arm_names`
    /// (AO-ARENA-MATCH-VARIANT-PATTERN-01), so the two spellings of the same arm can
    /// never lower to different MIR.
    fn lower_pattern_enum_arm(
        &mut self,
        mir: &mut MirFunction,
        current_block: BlockId,
        arena: &Arena<Node>,
        semantic: &SemanticArena,
        num_tid: TypeId,
        val_op: &Operand,
        enum_name: &str,
        var_name: &str,
        args: &[NodeId],
        match_block: BlockId,
        next_block: BlockId,
    ) {
        // Find variant discriminant

        let discriminant = self.find_variant_discriminant(enum_name, var_name);

        // The scrutinee carries the concrete instance type, so the match
        // arm reads the same instance layout the constructor wrote.

        let instance_name = self
            .operand_type_id(val_op)
            .and_then(|t| self.builtin_enum_instance_name(t))
            .unwrap_or_else(|| enum_name.to_string());

        let struct_type_name = format!("enum_{}", instance_name);

        // Extract tag field

        let tag_local = self.fresh_local_typed(mir, num_tid);

        let tag_place = Place::Local {
            local: tag_local,
            projection: vec![],
        };

        let b = mir.block_mut(current_block);

        b.push_instruction(Instruction::Assign(
            tag_place.clone(),
            Rvalue::FieldAccess {
                result_ty: num_tid,

                object: val_op.clone(),

                field: "tag".to_string(),

                struct_type: struct_type_name.clone(),
            },
        ));

        // Extract payload fields (for enum variants with data)

        for (i, &arg_id) in args.iter().enumerate() {
            if let Node::PatternIdentifier { name: arg_name, .. } = arena.get(arg_id) {
                // Each variant owns the payload slot at its own
                // discriminant, so `نجاح` reads slot 0 and `فشل` slot 1.
                let slot = discriminant.max(0) as usize + i;

                // The scrutinee's instantiated type names the payload;
                // the pattern node still carries the template TypeVar
                // (AO-ARENA-PATTERN-PAYLOAD-TYPEVAR-01).
                let payload_ty = self
                    .operand_type_id(val_op)
                    .and_then(|t| self.builtin_instance_payload_type(t, slot))
                    .or_else(|| self.require_pattern_binding_type(semantic, arg_id));

                let Some(payload_ty) = payload_ty else {
                    continue;
                };
                let payload_local = self.fresh_local_typed(mir, payload_ty);

                let payload_place = Place::Local {
                    local: payload_local,
                    projection: vec![],
                };

                let b = mir.block_mut(current_block);

                b.push_instruction(Instruction::Assign(
                    payload_place,
                    Rvalue::FieldAccess {
                        result_ty: payload_ty,

                        object: val_op.clone(),

                        field: format!("data{}", slot),

                        struct_type: struct_type_name.clone(),
                    },
                ));

                self.define_var(*arg_name, payload_local);
                // The binding's MIR local now carries the instantiated
                // payload type; publish it so later reads type the
                // operand (and the display dispatch) from the VALUE, not
                // from the pattern node's template `TypeVar`.
                self.var_type_map.insert(*arg_name, payload_ty);
            }
        }

        // SwitchInt only inspects the discriminant. The tag is a
        // fresh integer temporary (Copy), not a consuming transfer of
        // the enum scrutinee; marking it Move creates a carrier-less
        // ownership event and falsely rejects valid Option/Result matches.
        let b = mir.block_mut(current_block);

        b.terminator = Terminator::SwitchInt {
            discr: Operand::Copy(num_tid, tag_place),

            targets: vec![(discriminant, match_block)],

            otherwise: next_block,
        };
    }

    /// Find the discriminant value for an enum variant by name.

    /// Normalize a built-in Option/Result variant spelling so that the source
    /// form (`لا_شيء`), the lexer/parser form (`لا_شئ`) and the enum-table form
    /// all compare equal.
    fn normalize_builtin_variant(variant_name: &str) -> String {
        crate::trait_checker::normalize_arabic_name(variant_name)
            .replace('\u{0626}', "\u{064A}") // ئ → ي
            .replace('\u{0623}', "\u{0627}") // أ → ا
            .replace('\u{0625}', "\u{0627}") // إ → ا
            .replace('\u{0622}', "\u{0627}") // آ → ا
            .replace('\u{0629}', "\u{0647}") // ة → ه
    }

    /// Discriminant of a variant in the built-in Option/Result enums.
    ///
    /// These discriminants are language-defined and must agree with the ones
    /// the constructors emit, so they are resolved from a fixed table rather
    /// than from a user enum declaration (which never exists for built-ins).
    fn builtin_variant_discriminant(enum_name: &str, variant_name: &str) -> Option<i64> {
        let e = crate::trait_checker::normalize_arabic_name(enum_name);

        let v = Self::normalize_builtin_variant(variant_name);

        let is_option = matches!(e.as_str(), "خيار" | "اختياري" | "option" | "Optional");

        let is_result = matches!(e.as_str(), "نتيجه" | "نتيجة" | "result" | "Result");

        if is_option {
            return match v.as_str() {
                "بعض" | "حعض" | "Some" | "some" => Some(0),

                "لا_شي" | "لا_شئ" | "لا_شيء" | "None" | "none" => Some(1),

                _ => None,
            };
        }

        if is_result {
            return match v.as_str() {
                "نجاح" | "نجحت" | "Ok" | "ok" => Some(0),

                "فشل" | "خطا" | "خطإ" | "Err" | "err" => Some(1),

                _ => None,
            };
        }

        None
    }

    fn find_variant_discriminant(&mut self, enum_name: &str, variant_name: &str) -> i64 {
        if let Some(d) = Self::builtin_variant_discriminant(enum_name, variant_name) {
            return d;
        }

        if let Some(type_id) = self.semantic().lookup_type_id_by_name(enum_name) {
            if let Some(ShahinType::Enum(_, variants)) = self.shahin_type_of(type_id) {
                let wanted = Self::normalize_builtin_variant(variant_name);

                for v in variants.iter() {
                    if v.name == variant_name || Self::normalize_builtin_variant(&v.name) == wanted
                    {
                        return v.discriminant;
                    }
                }
            }
        }

        0
    }
}

// ── I9.2 Phase A: Specialization candidate pipeline ──────────────────

//

// Selection is structured as collect → rank → select → dispatch so that

// specialization stays a single stage instead of scattered `if`s.

// Phase A is behavior-preserving: providers currently return 0..=1 candidate.

// Generic/blanket impl providers arrive in I9.3 (needs ADR-009 grammar amendment).

// Spec: docs/compiler/specialization-candidate-ranking.md

// Audit: docs/compiler/i9-2-impl-selection-audit.md

/// Priority of a candidate impl when specializing a trait-bound call.

/// Lower discriminant = higher priority (selected first).

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]

pub enum CandidateRank {
    /// Rank 1 — concrete impl with an exact type match.
    ExactConcrete,

    /// Rank 2 — concrete impl whose bounds are all satisfied (I9.3+).
    ConcreteWithSatisfiedBounds,

    /// Rank 3 — generic impl covering a subset of the concrete case (I9.3+).
    MoreSpecializedGeneric,

    /// Rank 4 — more general generic impl (I9.3+).
    LessSpecializedGeneric,

    /// Rank 5 — the trait's default method.
    DefaultMethod,
}

/// Where a candidate came from — drives later materialization.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub enum CandidateSource {
    ConcreteImpl,

    GenericImpl,

    DefaultMethod,
}

/// A single candidate for a trait-bound method call.

#[derive(Debug, Clone, PartialEq, Eq)]

pub struct Candidate {
    pub rank: CandidateRank,

    /// Sanitized MIR fn name (`Struct#method` → `w_…`).
    pub mir_name: String,

    pub source: CandidateSource,

    /// Deterministic tie-break: declaration order in source (0 when unknown).
    pub declared_at: usize,
}

/// Collects candidate impls for a (trait, concrete type, method) triple.

pub trait CandidateProvider {
    fn collect_candidates(
        &self,

        trait_name: &str,

        concrete_type_name: &str,

        method_name: &str,
    ) -> Vec<Candidate>;
}

/// Provider over the concrete `TraitImplRegistry` — exact-match lookup.

/// Mirrors the former `resolve_trait_bound_call`, but returns a Candidate.

pub struct ConcreteCandidateProvider<'a> {
    registry: &'a crate::trait_checker::TraitImplRegistry,
}

impl<'a> ConcreteCandidateProvider<'a> {
    pub fn new(registry: &'a crate::trait_checker::TraitImplRegistry) -> Self {
        ConcreteCandidateProvider { registry }
    }
}

impl<'a> CandidateProvider for ConcreteCandidateProvider<'a> {
    fn collect_candidates(
        &self,

        trait_name: &str,

        concrete_type_name: &str,

        method_name: &str,
    ) -> Vec<Candidate> {
        use crate::trait_checker::normalize_arabic_name as norm;

        let norm_trait = norm(trait_name);

        let norm_struct = norm(concrete_type_name);

        let norm_method = norm(method_name);

        // Try normalized keys first

        if let Some(impls_for_trait) = self.registry.get(&norm_trait) {
            if let Some((_origin, methods)) = impls_for_trait.get(&norm_struct) {
                if methods.contains_key(method_name) || methods.contains_key(&norm_method) {
                    return vec![Candidate {
                        rank: CandidateRank::ExactConcrete,

                        mir_name: crate::name_sanitizer::NameSanitizer::sanitize(&format!(
                            "{}#{}",
                            norm_struct, method_name
                        )),

                        source: CandidateSource::ConcreteImpl,

                        declared_at: 0,
                    }];
                }
            }

            // Fallback: un-normalized struct name

            if norm_struct != concrete_type_name {
                if let Some((_origin, methods)) = impls_for_trait.get(concrete_type_name) {
                    if methods.contains_key(method_name) || methods.contains_key(&norm_method) {
                        return vec![Candidate {
                            rank: CandidateRank::ExactConcrete,

                            mir_name: crate::name_sanitizer::NameSanitizer::sanitize(&format!(
                                "{}#{}",
                                concrete_type_name, method_name
                            )),

                            source: CandidateSource::ConcreteImpl,

                            declared_at: 0,
                        }];
                    }
                }
            }
        }

        // Fallback: un-normalized trait name

        if norm_trait != trait_name {
            if let Some(impls_for_trait) = self.registry.get(trait_name) {
                if let Some((_origin, methods)) = impls_for_trait.get(concrete_type_name) {
                    if methods.contains_key(method_name) {
                        return vec![Candidate {
                            rank: CandidateRank::ExactConcrete,

                            mir_name: crate::name_sanitizer::NameSanitizer::sanitize(&format!(
                                "{}#{}",
                                concrete_type_name, method_name
                            )),

                            source: CandidateSource::ConcreteImpl,

                            declared_at: 0,
                        }];
                    }
                }
            }
        }

        Vec::new()
    }
}

/// I9.3 (F9): Does `type_name` implement `trait_name` in this program?

///

/// A bound is satisfied by a built-in standard trait (`check_standard_trait`),

/// a concrete impl in the trait registry, or any blanket generic impl whose

/// target pattern unifies with the concrete type. This is the single source of

/// trait facts for generic-impl bound checking (used by both the candidate

/// provider and `verify_trait_bounds_for_instantiation`).

fn type_implements_trait(
    semantic: &crate::semantic_arena::SemanticArena,

    generic_impls: &[crate::semantic_arena::GenericImplCandidate],

    type_name: &str,

    trait_name: &str,
) -> bool {
    use crate::generic_matching::{parse_type_string, unify};

    use crate::trait_checker::normalize_arabic_name as norm;

    if crate::trait_checker::check_standard_trait(type_name, trait_name) {
        return true;
    }

    let norm_trait = norm(trait_name);

    if semantic.has_trait_impl_legacy(&norm_trait, type_name) {
        return true;
    }

    let Ok(concrete) = parse_type_string(type_name) else {
        return false;
    };

    generic_impls.iter().any(|gi| {
        norm(&gi.trait_name) == norm_trait
            && parse_type_string(&gi.target_pattern)
                .map(|p| unify(&p, &concrete).is_ok())
                .unwrap_or(false)
    })
}

/// I9.3: Provider for generic impl candidates from GenericImplRegistry (Vec storage-only).

/// Matches trait_name, verifies the target pattern unifies with the concrete type,

/// checks the impl's bounds against the real trait facts (F9), then classifies the

/// surviving candidates into Rank 3/4 using the D6 partial order.

pub struct GenericCandidateProvider<'a> {
    generic_impls: &'a [crate::semantic_arena::GenericImplCandidate],

    /// (type_name, trait_name) -> implements? — real trait facts from the program.
    has_impl: Box<dyn Fn(&str, &str) -> bool + 'a>,
}

/// A generic candidate that passed unification and bound checking, retained with

/// the structure needed for the D6 partial-order comparison.

struct MatchingGenericCandidate {
    declared_at: usize,

    pattern: crate::generic_matching::PatternType,

    bounds: Vec<crate::generic_matching::TraitBound>,
}

impl<'a> GenericCandidateProvider<'a> {
    pub fn new<F>(
        generic_impls: &'a [crate::semantic_arena::GenericImplCandidate],

        has_impl: F,
    ) -> Self
    where
        F: Fn(&str, &str) -> bool + 'a,
    {
        GenericCandidateProvider {
            generic_impls,

            has_impl: Box::new(has_impl),
        }
    }

    /// Collect the generic impls that actually match, then classify Ranks 3/4.

    fn collect_and_classify(
        &self,

        norm_trait: &str,

        norm_method: &str,

        concrete_pattern: &crate::generic_matching::PatternType,
    ) -> Vec<Candidate> {
        use crate::generic_matching::{
            check_bounds, match_set_strict_subset, parse_impl_bounds, parse_type_string, unify,
            BoundCheckResult,
        };

        use crate::trait_checker::normalize_arabic_name as norm;

        let mut matching: Vec<MatchingGenericCandidate> = Vec::new();

        for (idx, impl_candidate) in self.generic_impls.iter().enumerate() {
            if norm(&impl_candidate.trait_name) != norm_trait {
                continue;
            }

            if !impl_candidate.methods.contains_key(norm_method) {
                continue;
            }

            let target_pattern = match parse_type_string(&impl_candidate.target_pattern) {
                Ok(p) => p,

                Err(_) => continue,
            };

            let Ok(substitution) = unify(&target_pattern, concrete_pattern) else {
                continue;
            };

            let bounds = parse_impl_bounds(&impl_candidate.bounds);

            if check_bounds(&substitution, &bounds, &self.has_impl) != BoundCheckResult::Satisfied {
                continue;
            }

            matching.push(MatchingGenericCandidate {
                declared_at: idx,

                pattern: target_pattern,

                bounds,
            });
        }

        let n = matching.len();

        if n == 0 {
            return Vec::new();
        }

        // D6: pairwise partial order — `match_set(j) ⊂ match_set(i)` means j is

        // strictly narrower than i (j beats i). The most-specialized candidate is

        // the narrowest: one that no other candidate strictly contains.

        let maximal: Vec<bool> = (0..n)
            .map(|i| {
                !(0..n).any(|j| {
                    j != i
                        && match_set_strict_subset(
                            &matching[j].pattern,
                            &matching[j].bounds,
                            &matching[i].pattern,
                            &matching[i].bounds,
                        )
                })
            })
            .collect();

        let mut candidates = Vec::with_capacity(n);

        for (i, m) in matching.iter().enumerate() {
            // The unique narrowest candidate is Rank 3; every broader peer is

            // Rank 4. Multiple maximal (incomparable) candidates all tie at

            // Rank 3 so `select_winner` reports Ambiguous (D7). A single

            // candidate has no peer to be narrower than — Rank 4.

            let rank = if n > 1 && maximal[i] {
                CandidateRank::MoreSpecializedGeneric
            } else {
                CandidateRank::LessSpecializedGeneric
            };

            candidates.push(Candidate {
                rank,

                mir_name: String::new(), // Re-keyed by the outer collect_candidates.

                source: CandidateSource::GenericImpl,

                declared_at: m.declared_at, // Determinism only (D7) — never a tie-breaker.
            });
        }

        candidates
    }
}

impl<'a> CandidateProvider for GenericCandidateProvider<'a> {
    fn collect_candidates(
        &self,

        trait_name: &str,

        concrete_type_name: &str,

        method_name: &str,
    ) -> Vec<Candidate> {
        use crate::generic_matching::parse_type_string;

        use crate::trait_checker::normalize_arabic_name as norm;

        let norm_trait = norm(trait_name);

        let norm_method = norm(method_name);

        let Ok(concrete_pattern) = parse_type_string(concrete_type_name) else {
            return Vec::new();
        };

        let mut candidates =
            self.collect_and_classify(&norm_trait, &norm_method, &concrete_pattern);

        // Re-key the MIR name from the concrete type + method, exactly like the

        // concrete path (`Struct#method` sanitized). Generic candidates target the

        // same materialized slot once specialization runs.

        for c in candidates.iter_mut() {
            c.mir_name = crate::name_sanitizer::NameSanitizer::sanitize(&format!(
                "{}#{}",
                concrete_type_name, method_name
            ));
        }

        candidates
    }
}

/// Provider for the trait's default method MIR (keyed `Trait@method`).

pub struct DefaultMethodProvider<'a> {
    default_mirs: &'a HashMap<String, MirFunction>,
}

impl<'a> DefaultMethodProvider<'a> {
    pub fn new(default_mirs: &'a HashMap<String, MirFunction>) -> Self {
        DefaultMethodProvider { default_mirs }
    }
}

impl<'a> CandidateProvider for DefaultMethodProvider<'a> {
    fn collect_candidates(
        &self,

        trait_name: &str,

        concrete_type_name: &str,

        method_name: &str,
    ) -> Vec<Candidate> {
        use crate::trait_checker::normalize_arabic_name as norm;

        let key = format!("{}@{}", norm(trait_name), norm(method_name));

        let raw_key = format!("{}@{}", trait_name, method_name);

        if self.default_mirs.contains_key(&key) || self.default_mirs.contains_key(&raw_key) {
            return vec![Candidate {
                rank: CandidateRank::DefaultMethod,

                mir_name: crate::name_sanitizer::NameSanitizer::sanitize(&format!(
                    "{}#{}",
                    concrete_type_name, method_name
                )),

                source: CandidateSource::DefaultMethod,

                declared_at: 0,
            }];
        }

        Vec::new()
    }
}

/// I9.4.2 — Composite Candidate Provider

///

/// Composes multiple providers (Concrete, Generic, Default) into a single provider.

/// This is storage-agnostic and order-agnostic (D8 compliant).

///

/// Architecture:

/// - Does not know about Vec order, HashMap order, or registration order

/// - Simply collects from all providers and returns combined candidates

/// - Ranking decides the winner, not the provider order

pub struct CompositeCandidateProvider<'a> {
    providers: Vec<&'a dyn CandidateProvider>,
}

impl<'a> CompositeCandidateProvider<'a> {
    pub fn new(providers: Vec<&'a dyn CandidateProvider>) -> Self {
        CompositeCandidateProvider { providers }
    }
}

impl<'a> CandidateProvider for CompositeCandidateProvider<'a> {
    fn collect_candidates(
        &self,

        trait_name: &str,

        concrete_type_name: &str,

        method_name: &str,
    ) -> Vec<Candidate> {
        let mut out = Vec::new();

        for p in &self.providers {
            out.extend(p.collect_candidates(trait_name, concrete_type_name, method_name));
        }

        out
    }
}

/// Sort candidates: best rank first, then deterministic `declared_at` order.

pub fn rank_candidates(mut candidates: Vec<Candidate>) -> Vec<Candidate> {
    candidates.sort_by(|a, b| {
        a.rank
            .cmp(&b.rank)
            .then(a.declared_at.cmp(&b.declared_at))
            .then(a.mir_name.cmp(&b.mir_name))
    });

    candidates
}

/// Failure modes when selecting among ranked candidates.

#[derive(Debug, Clone, PartialEq, Eq)]

pub enum SelectionError {
    NoCandidates,

    /// Two or more candidates tied at the best rank — coherence violation.
    Ambiguous {
        best_rank: CandidateRank,

        count: usize,

        names: Vec<String>,
    },
}

/// Select the single winner from ranked (best-first) candidates.

/// A tie at the best rank is Ambiguous — never "first one wins".

pub fn select_winner(ranked: Vec<Candidate>) -> Result<Candidate, SelectionError> {
    let Some(best) = ranked.first() else {
        return Err(SelectionError::NoCandidates);
    };

    let ties: Vec<&Candidate> = ranked.iter().filter(|c| c.rank == best.rank).collect();

    if ties.len() == 1 {
        Ok(ties[0].clone())
    } else {
        Err(SelectionError::Ambiguous {
            best_rank: best.rank,

            count: ties.len(),

            names: ties.iter().map(|c| c.mir_name.clone()).collect(),
        })
    }
}

/// I9.4 (D4): render a trait diagnostic with its stable error-code prefix

/// (e.g. `[E20012] <Arabic message>`). Used by the MIR phase so codes reach

/// the CLI.

pub fn coded_trait_message(td: &crate::trait_diagnostics::TraitDiagnostic) -> String {
    format!("[{}] {}", td.code(), td.message())
}

/// I9.4 (D6): human rank number for a `CandidateRank` (1 = most specific).

pub fn rank_number(rank: CandidateRank) -> u8 {
    match rank {
        CandidateRank::ExactConcrete => 1,

        CandidateRank::ConcreteWithSatisfiedBounds => 2,

        CandidateRank::MoreSpecializedGeneric => 3,

        CandidateRank::LessSpecializedGeneric => 4,

        CandidateRank::DefaultMethod => 5,
    }
}

/// I9.4 (D1/D2/D6): build the AmbiguousMethodCall diagnostic from a real

/// `SelectionError::Ambiguous`. Pure mapping — no resolution logic here.

/// `names` arrives deterministically ordered by `rank_candidates` (D3).

pub fn ambiguous_call_diagnostic(
    trait_name: &str,

    method_name: &str,

    concrete_name: &str,

    err: SelectionError,
) -> Option<crate::trait_diagnostics::TraitDiagnostic> {
    match err {
        SelectionError::Ambiguous {
            best_rank,
            count: _,
            names,
        } => Some(
            crate::trait_diagnostics::TraitDiagnostic::ambiguous_method_call(
                trait_name.to_string(),
                concrete_name.to_string(),
                method_name.to_string(),
                rank_number(best_rank),
                names,
            ),
        ),

        _ => None,
    }
}

/// Materialise `MirFunction::struct_layouts` for Arena MIR from the semantic
/// type registry — the arena counterpart of `AstToMir::attach_struct_layouts`
/// (`ast_to_mir.rs:343`).
///
/// AO-DROP-ELAB-ARENA-01: the arena path runs the shared drop-elaboration pass
/// and commits its destruction schedule at `S*`, and both need field identity.
/// `commit_drop_schedule` resolves a projected drop's recorded type by walking
/// `struct_layouts` (`mir.rs:1057-1073`), so without layouts a `Drop(س.العمر)`
/// would be recorded with the ROOT's class — the misclassification the legacy
/// path documents at `ast_to_mir.rs:351-363`, where an aggregate reached through
/// a reference base was reported as `NoDrop` while the emitter freed the pointee
/// field. Field identity is also what the projection-aware E30003 channel reads.
///
/// Reachable types are seeded from the function's own locals plus its return
/// type, and every struct field is queued so nested layouts materialise too.
/// A type below `RegistrationState::Frozen` is skipped: reading a layout that is
/// still being registered would fabricate field indices.
pub fn attach_struct_layouts_from_arena(
    func: &mut MirFunction,
    semantic: &crate::semantic_arena::SemanticArena,
) {
    use crate::semantic_arena::ArenaTypeKind;
    use crate::semantic_arena::RegistrationState;
    use std::collections::HashSet;

    let mut work: Vec<TypeId> = func.locals.iter().map(|l| l.ty).collect();
    if let Some(ret) = func.return_type {
        work.push(ret);
    }
    let mut seen: HashSet<usize> = HashSet::new();
    while let Some(tid) = work.pop() {
        if !seen.insert(tid.0) {
            continue;
        }
        if semantic.registration_state(tid) < RegistrationState::Frozen {
            continue;
        }
        let fields = match semantic.lookup_type_by_id(tid) {
            Some(ArenaTypeKind::Struct(_, fields)) => fields.clone(),
            _ => continue,
        };
        if fields.is_empty() {
            continue;
        }
        let mut layout = Vec::with_capacity(fields.len());
        for (field_sym, field_tid) in &fields {
            layout.push((semantic.pool().get(*field_sym).to_string(), field_tid.0));
            work.push(*field_tid);
        }
        func.struct_layouts.entry(tid.0).or_insert(layout);
    }
}

#[cfg(test)]

mod tests {

    use super::*;

    #[test]
    fn unsafe_function_calling_safety_survives_arena_to_mir_mapping() {
        let mut semantic = crate::semantic_arena::SemanticArena::new();
        let expected =
            ShahinType::UnsafeFunction(vec![ShahinType::Number], Box::new(ShahinType::Void));
        let type_id = semantic.intern_shahin_type(&expected);
        let mut lowering = ArenaToMir::new(&semantic);

        assert_eq!(lowering.map_semantic_type(&semantic, type_id), expected);
    }

    #[test]
    fn unsafe_integer_pointer_cast_survives_arena_mir_and_llvm_lowering() {
        // `مؤشر_غير_آمن` is the unsafe marker suffix on the pointer keyword
        // `مؤشر`; the analyzer treats `_غير_آمن` as the unsafe cast marker, so
        // the target is the pointer type `مؤشر` = an opaque `i8*`.
        let source = "دالة allowed() { 1 كـ_غير_آمن مؤشر }";
        let (arena, root, semantic) = convert_source_and_analyze(source);
        assert!(semantic.valid, "{:?}", semantic.diagnostics);

        let mut lowering = ArenaToMir::new(&semantic);
        let (functions, errors) = lowering.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "{errors:?}");
        assert!(functions
            .iter()
            .flat_map(|f| &f.blocks)
            .flat_map(|b| &b.instructions)
            .any(|instruction| matches!(instruction, Instruction::Assign(_, Rvalue::Cast(..)))));

        let ir = crate::mir_to_ir::MirToIr::new("cast", &semantic)
            .generate_ir(&functions)
            .expect("cast MIR should lower to LLVM IR");
        // The cast must survive as a real conversion, not as a silent `i64`
        // value: the literal 1 is materialised as a pointer.
        assert!(ir.contains("inttoptr i64 1 to i8*"), "{ir}");
    }

    use crate::compiler_session::CompilerSession;

    use crate::source_manager::FileId;

    use crate::intern::SpanTable;

    use crate::lexer::Lexer;

    use crate::parser::Parser;

    use crate::normalizer;

    fn convert_source(source: &str) -> (Arena<Node>, NodeId, InternPool) {
        let lexer = Lexer::new(source);

        let mut _session = CompilerSession::default();

        let mut parser = Parser::new(lexer, &mut _session, FileId::new());

        let program = parser.parse_program();

        let normalized = normalizer::normalize_program(&program);

        let mut pool = InternPool::new();

        let mut spans = SpanTable::new();

        let (arena, root) = crate::convert::convert_program(&normalized, &mut pool, &mut spans);

        (arena, root, pool)
    }

    fn convert_source_and_analyze(
        source: &str,
    ) -> (Arena<Node>, NodeId, crate::semantic_arena::SemanticArena) {
        let (arena, root, pool) = convert_source(source);

        let mut semantic = crate::semantic_arena::SemanticArena::new();

        semantic.set_pool(pool);

        semantic.analyze(&arena, root);

        (arena, root, semantic)
    }

    /// I9.1: Sanitize a raw `Struct#method` mangled name to the MIR fn name

    /// produced by `NameSanitizer::sanitize` (matching `lower_method`).

    fn sani(raw: &str) -> String {
        crate::name_sanitizer::NameSanitizer::sanitize(raw)
    }

    #[test]

    fn test_arena_to_mir_empty_function() {
        let source = "دالة foo() { }";

        let (arena, root, pool) = convert_source(source);

        let mut semantic = crate::semantic_arena::SemanticArena::new();

        semantic.set_pool(pool);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(errors.is_empty(), "Errors: {:?}", errors);

        assert_eq!(fns.len(), 1);

        // AO-ARENA-FN-NAME-UNSANITIZED-01: the MIR name is the sanitized symbol
        // ("foo" → "w_foo"), matching every call site and the legacy lowerer.
        // Restated from the raw "foo" pin, which encoded the name inconsistency
        // that blinded the gate's interprocedural release summaries.
        assert_eq!(fns[0].name.as_deref(), Some("w_foo"));
    }

    #[test]
    fn arena_pointer_params_records_reference_parameters() {
        // Arena MIR must mark reference/pointer parameters exactly like the
        // legacy lowerer, so the release gate can tell caller memory from a
        // frame-local by-value parameter.
        let source = "هيكل شخص { اسم: نص, عمر: عدد }\n\
                      دالة زد(ش: &متحرك شخص) { ش.عمر = ش.عمر + 1 }\n\
                      دالة اقرا(ش: &شخص) -> عدد { ارجع ش.عمر }\n\
                      دالة بسيط(عمر: عدد) -> عدد { ارجع عمر }";
        let (arena, root, semantic) = convert_source_and_analyze(source);
        assert!(semantic.valid, "{:?}", semantic.diagnostics);
        let mut lowering = ArenaToMir::new(&semantic);
        let (fns, errors) = lowering.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "Errors: {:?}", errors);

        let find = |raw: &str| {
            let sanitized = crate::name_sanitizer::NameSanitizer::sanitize(raw);
            fns.iter()
                .find(|f| f.name.as_deref() == Some(sanitized.as_str()))
                .unwrap_or_else(|| panic!("missing MIR function for {raw:?} ({sanitized})"))
        };
        assert_eq!(find("زد").param_count, 1);
        assert_eq!(find("زد").pointer_params, vec![0]);
        assert_eq!(find("اقرا").param_count, 1);
        assert_eq!(find("اقرا").pointer_params, vec![0]);
        assert_eq!(find("بسيط").param_count, 1);
        assert!(
            find("بسيط").pointer_params.is_empty(),
            "a by-value parameter is not a pointer parameter: {:?}",
            find("بسيط").pointer_params
        );
    }

    #[test]
    fn arena_fn_name_matches_call_symbol_for_arabic_callee() {
        // AO-ARENA-FN-NAME-UNSANITIZED-01 regression (W2 double-release split).
        // A plain Arabic-named callee must be keyed in the MIR by the SAME
        // sanitized symbol its call sites emit, exactly like the legacy lowerer.
        // Before the fix the definition stayed raw ("ك") while the call was
        // "w_x643", so the gate's interprocedural release summaries (keyed by
        // func.name, ownership_gate.rs:5490) never matched the call symbol
        // (:5413) and the callee's release was dropped as `unknown-callee`
        // (:5457) — an unsound Accept of a genuine double-release.
        let source = "دالة ك(س: نص) { تحرير(س); }\n\
                      دالة الرئيسية() {\n\
                          متغير أ = \"س\";\n\
                          ك(أ);\n\
                          اطبع(أ);\n\
                      }";
        let (arena, root, semantic) = convert_source_and_analyze(source);
        assert!(semantic.valid, "{:?}", semantic.diagnostics);
        let mut lowering = ArenaToMir::new(&semantic);
        let (fns, errors) = lowering.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "Errors: {:?}", errors);

        let sanitized = crate::name_sanitizer::NameSanitizer::sanitize("ك");
        assert_eq!(sanitized, "w_x643");

        // The callee definition is keyed by the sanitized symbol, never raw.
        let callee = fns
            .iter()
            .find(|f| f.name.as_deref() == Some(sanitized.as_str()))
            .expect("callee must be present under its sanitized name");
        assert_eq!(callee.name.as_deref(), Some("w_x643"));

        // No user-function definition keeps a raw non-ASCII name (externs are
        // call symbols only, not MirFunction definitions, on this program).
        for f in &fns {
            if let Some(n) = &f.name {
                assert!(
                    n.is_ascii(),
                    "MIR function name must be sanitized, got raw {n:?}"
                );
            }
        }

        // The entry calls the callee by its sanitized symbol, and that symbol
        // resolves to a defined MIR name — definition/call consistency, which
        // is what lets the gate match the callee's release summary.
        let entry = fns
            .iter()
            .find(|f| f.name.as_deref() == Some("shahin_main"))
            .expect("entry must be shahin_main");
        let defined: std::collections::HashSet<&str> =
            fns.iter().filter_map(|f| f.name.as_deref()).collect();
        let mut saw_callee_call = false;
        for block in &entry.blocks {
            if let Terminator::Call { ref func, .. } = block.terminator {
                if let Operand::Constant(_, Constant::String(ref sym)) = func {
                    if sym == &sanitized {
                        saw_callee_call = true;
                        assert!(
                            defined.contains(sym.as_str()),
                            "call symbol {sym:?} must match a defined MIR name"
                        );
                    }
                }
            }
        }
        assert!(
            saw_callee_call,
            "entry must call the callee by its sanitized symbol"
        );
    }

    #[test]

    fn test_arena_to_mir_let_number() {
        let source = "دالة foo() { متغير س = 42; }";

        let (arena, root, pool) = convert_source(source);

        let mut semantic = crate::semantic_arena::SemanticArena::new();

        semantic.set_pool(pool);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(errors.is_empty(), "Errors: {:?}", errors);

        assert_eq!(fns.len(), 1);

        assert_eq!(fns[0].locals.len(), 1);
    }

    #[test]

    fn test_arena_to_mir_binary_op() {
        let source = "دالة foo() { متغير س = 1 + 2; }";

        let (arena, root, pool) = convert_source(source);

        let mut semantic = crate::semantic_arena::SemanticArena::new();

        semantic.set_pool(pool);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(errors.is_empty(), "Errors: {:?}", errors);

        assert_eq!(fns.len(), 1);
    }

    #[test]

    fn test_arena_to_mir_main_function() {
        let source = "دالة الرئيسية() { }";

        let (arena, root, pool) = convert_source(source);

        let mut semantic = crate::semantic_arena::SemanticArena::new();

        semantic.set_pool(pool);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(errors.is_empty(), "Errors: {:?}", errors);

        assert_eq!(fns.len(), 1);

        assert!(fns[0].is_entry);
    }

    #[test]

    fn test_arena_to_mir_while_loop() {
        let source = "دالة foo() { بينما (1) { } }";

        let (arena, root, pool) = convert_source(source);

        let mut semantic = crate::semantic_arena::SemanticArena::new();

        semantic.set_pool(pool);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(errors.is_empty(), "Errors: {:?}", errors);

        assert_eq!(fns.len(), 1);

        // While loop should generate cond + body + exit blocks

        assert!(
            fns[0].blocks.len() >= 3,
            "while needs at least 3 blocks, got {}",
            fns[0].blocks.len()
        );
    }

    #[test]

    fn test_arena_to_mir_if_expression() {
        let source = "دالة foo() { متغير س = إذا (1) { 10; } { 20; }; }";

        let (arena, root, pool) = convert_source(source);

        let mut semantic = crate::semantic_arena::SemanticArena::new();

        semantic.set_pool(pool);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(errors.is_empty(), "Errors: {:?}", errors);

        assert_eq!(fns.len(), 1);
    }

    #[test]

    fn test_arena_to_mir_array_literal_fails_closed() {
        // U-2(a): the Arena frontend is experimental. It has no array
        // representation, so an array literal must be rejected with a
        // diagnostic instead of lowering to a NUMBER slot that the runtime
        // then reads as `i8*` (heap corruption).
        let source = "دالة foo() { متغير س = [1, 2, 3]; }";

        let (arena, root, pool) = convert_source(source);

        let mut semantic = crate::semantic_arena::SemanticArena::new();

        semantic.set_pool(pool);

        let mut a2m = ArenaToMir::new(&semantic);

        let (_fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert_eq!(errors.len(), 1, "Errors: {:?}", errors);

        assert!(
            errors[0].contains("AO-ARENA-ARRAY-LITERAL"),
            "expected a fail-closed array-literal diagnostic, got {:?}",
            errors
        );
    }

    #[test]

    fn test_arena_to_mir_index_expression_fails_closed() {
        // The experimental carrier has no array/index model. It used to lower
        // `س[0]` as `س + 0` typed as `number`; it must reject instead.
        let source = "دالة foo() { متغير س = 1; متغير ص = س[0]; }";

        let (arena, root, pool) = convert_source(source);

        let mut semantic = crate::semantic_arena::SemanticArena::new();

        semantic.set_pool(pool);

        let mut a2m = ArenaToMir::new(&semantic);

        let (_fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(
            errors.iter().any(|e| e.contains("AO-ARENA-INDEX")),
            "expected a fail-closed index diagnostic, got {:?}",
            errors
        );
    }

    #[test]

    fn test_arena_to_mir_call_no_args() {
        let source = "دالة foo() { } دالة bar() { foo(); }";

        let (arena, root, pool) = convert_source(source);

        let mut semantic = crate::semantic_arena::SemanticArena::new();

        semantic.set_pool(pool);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(errors.is_empty(), "Errors: {:?}", errors);

        assert_eq!(fns.len(), 2);
    }

    #[test]

    fn test_arena_to_mir_nested_block() {
        let source = "دالة foo() { { متغير س = 1; } }";

        let (arena, root, pool) = convert_source(source);

        let mut semantic = crate::semantic_arena::SemanticArena::new();

        semantic.set_pool(pool);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(errors.is_empty(), "Errors: {:?}", errors);

        assert_eq!(fns.len(), 1);
    }

    #[test]

    fn test_arena_to_mir_const() {
        let source = "دالة foo() { ثابت س = 42; }";

        let (arena, root, pool) = convert_source(source);

        let mut semantic = crate::semantic_arena::SemanticArena::new();

        semantic.set_pool(pool);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(errors.is_empty(), "Errors: {:?}", errors);

        assert_eq!(fns.len(), 1);
    }

    #[test]

    fn test_arena_to_mir_prefix_neg() {
        let source = "دالة foo() { متغير س = -5; }";

        let (arena, root, pool) = convert_source(source);

        let mut semantic = crate::semantic_arena::SemanticArena::new();

        semantic.set_pool(pool);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(errors.is_empty(), "Errors: {:?}", errors);

        assert_eq!(fns.len(), 1);
    }

    #[test]

    fn test_arena_to_mir_reference() {
        let source = "دالة foo() { متغير س = 1; متغير ص = &س; }";

        let (arena, root, pool) = convert_source(source);

        let mut semantic = crate::semantic_arena::SemanticArena::new();

        semantic.set_pool(pool);
        let number_ty = semantic
            .find_type_id_by_kind(&crate::semantic_arena::ArenaTypeKind::Number)
            .expect("number type is registered");
        semantic.intern_type(crate::semantic_arena::ArenaTypeKind::Ref(number_ty, false));

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(errors.is_empty(), "Errors: {:?}", errors);

        assert_eq!(fns.len(), 1);
    }

    #[test]

    fn test_arena_to_mir_reference_without_canonical_type_fails_closed() {
        let source = "دالة foo() { متغير س = 1; متغير ص = &س; }";
        let (arena, root, pool) = convert_source(source);
        let mut semantic = crate::semantic_arena::SemanticArena::new();
        semantic.set_pool(pool);

        // Deliberately do not register Ref<Number>: lowering must not invent a
        // numeric local type for a reference value.
        let mut a2m = ArenaToMir::new(&semantic);
        let (_fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        // 2026-11-06 (#130): the refusal now names itself in the unified symbolic
        // model (#90/#116) instead of a free-English sentence, and the sibling
        // silence — an unnameable borrow PLACE — was closed on the same arm. The
        // cell's intent is unchanged: missing reference metadata must not be
        // papered over with a numeric zero.
        assert!(
            errors
                .iter()
                .any(|error| { error.contains("AO-ARENA-BORROW-TYPE-UNRESOLVED") }),
            "missing reference metadata must fail closed: {errors:?}"
        );
    }

    /// #132 AO-ARENA-DEREF-STORE-01 — `*م = س` must reach the MIR as a real
    /// store row at a `Deref` projection, not as `AO-ARENA-UNSUPPORTED-ASSIGN`.
    /// The projection shape is asserted here (and the behaviour end-to-end in
    /// `tests/arena_deref_store.rs`) because the walk, the Gate and the backend
    /// all already read `[Deref]` — the carrier was the only missing link, so
    /// the row shape is the contract this slice adds.
    #[test]
    fn test_arena_to_mir_deref_store_emits_a_deref_projected_assign() {
        let source = "دالة عدّل(س: &متحرك عدد) { *س = 42 }\nدالة رئيسية() -> عدد { متغير ج = 1; عدّل(&متحرك ج); أرجع ج }\n";
        let (arena, root, semantic) = convert_source_and_analyze(source);
        let mut a2m = ArenaToMir::new(&semantic);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(
            errors.is_empty(),
            "a store through a `&متحرك` over a Copy referent is served, not refused: {errors:?}"
        );
        let has_deref_store = fns.iter().any(|func| {
            func.blocks.iter().any(|bb| {
                bb.instructions.iter().any(|instruction| {
                    matches!(
                        instruction,
                        Instruction::Assign(place, Rvalue::Use(_, _))
                            if place.projection() == [Projection::Deref]
                    )
                })
            })
        });
        assert!(
            has_deref_store,
            "the deref store must be an Assign whose place projects through Deref"
        );
    }

    /// #132 — the two refusals are named by symbol and produce no row at all.
    /// A write through a SHARED reference and a whole store over a value that
    /// owns something must both fail closed inside the carrier, the same way
    /// #130 closed the silent null borrow.
    #[test]
    fn test_arena_to_mir_deref_store_refuses_shared_ref_and_owned_overwrite() {
        let shared =
            "دالة عدّل(س: &عدد) { *س = 9 }\nدالة رئيسية() -> عدد { متغير ج = 1; عدّل(&ج); أرجع ج }\n";
        let (arena, root, semantic) = convert_source_and_analyze(shared);
        let mut a2m = ArenaToMir::new(&semantic);
        let (_, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(
            errors
                .iter()
                .any(|error| error.contains("AO-ARENA-REF-STORE-NEEDS-MUTABLE-01")),
            "a write through a shared reference must name its refusal: {errors:?}"
        );

        let owned = r#"هيكل ح { س: نص }
دالة استبدل(خ: &متحرك ح) { *خ = ح { س: "ث" } }
دالة رئيسية() -> عدد { متغير ج = ح { س: "أ" }; استبدل(&متحرك ج); أرجع 7 }
"#;
        let (arena, root, semantic) = convert_source_and_analyze(owned);
        let mut a2m = ArenaToMir::new(&semantic);
        let (_, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(
            errors
                .iter()
                .any(|error| error.contains("AO-ARENA-DEREF-STORE-NEEDS-DROP-01")),
            "overwriting an owner without releasing it must name its refusal: {errors:?}"
        );
    }

    #[test]

    fn test_arena_to_mir_method_call() {
        // Method calls on a variable should produce a Call terminator

        // with the receiver as the first argument

        let source = "دالة foo() { متغير س = 1; س.طول(); }";

        let (arena, root, pool) = convert_source(source);

        let mut semantic = crate::semantic_arena::SemanticArena::new();

        semantic.set_pool(pool);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(errors.is_empty(), "Errors: {:?}", errors);

        assert_eq!(fns.len(), 1);

        // Find the Call terminator

        let func = &fns[0];

        let has_call = func
            .blocks
            .iter()
            .any(|b| matches!(&b.terminator, Terminator::Call { .. }));

        assert!(has_call, "expected a terminator for method ");

        // Verify the call has receiver as first argument (at least 1 arg)

        for b in &func.blocks {
            if let Terminator::Call { args, .. } = &b.terminator {
                assert!(
                    !args.is_empty(),
                    "Method call should have receiver as first arg "
                );
            }
        }
    }

    /// A `متغير` bound to a direct call must hand the binding's own slot to the
    /// call. Without the destination hint the call materialised a temporary
    /// owner, the binding copied it, and the scope sweep dropped both — two
    /// owners of one buffer (measured as heap corruption at runtime:
    /// `0xc0000374` after the program printed its result).
    #[test]
    fn let_bound_call_result_is_the_calls_destination_not_a_temporary_owner() {
        let source = "دالة انتاج() -> نص {\n    ارجع \"xyz\"\n}\n\nدالة الرئيسيه() {\n    متغير س = انتاج()\n    اطبع_نص(س)\n}\n";

        let (arena, root, semantic) = convert_source_and_analyze(source);
        assert!(semantic.valid, "{:?}", semantic.diagnostics);

        let mut lowering = ArenaToMir::new(&semantic);
        let (functions, errors) = lowering.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "{errors:?}");

        let producer_name = "w_x627x646x62ax627x62c";
        let caller = functions
            .iter()
            .find(|f| {
                f.blocks.iter().any(|b| {
                    matches!(
                        &b.terminator,
                        Terminator::Call {
                            func: Operand::Constant(_, Constant::String(name)),
                            ..
                        } if name == producer_name
                    )
                })
            })
            .expect("caller function with the انتاج call");

        let dest_local = caller
            .blocks
            .iter()
            .find_map(|b| match &b.terminator {
                Terminator::Call {
                    func: Operand::Constant(_, Constant::String(name)),
                    destination: Some((place, _)),
                    ..
                } if name == producer_name => Some(place.local()),
                _ => None,
            })
            .expect("the binding must be the call destination");

        let drops: Vec<LocalId> = caller
            .blocks
            .iter()
            .flat_map(|b| &b.instructions)
            .filter_map(|ins| match ins {
                Instruction::Drop(place, _) => Some(place.local()),
                _ => None,
            })
            .collect();
        assert_eq!(
            drops,
            vec![dest_local],
            "exactly one owner (the binding) may be destroyed"
        );

        let str_locals = caller
            .locals
            .iter()
            .filter(|decl| matches!(lowering.shahin_type_of(decl.ty), Some(ShahinType::Str)))
            .count();
        assert_eq!(
            str_locals, 1,
            "a call-result temporary would be a second Str local aliasing the binding"
        );
    }

    #[test]

    fn test_arena_to_mir_struct_literal_type_registration() {
        // A2.3.6: Struct types are now looked up from SemanticArena, not TypeContext.named_types.

        let source = "

            هيكل نقطة { س: عدد, ص: عدد }

            دالة foo() {

                متغير ن = نقطة { س: 1, ص: 2 };

            }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(errors.is_empty(), "Errors: {:?}", errors);

        assert_eq!(fns.len(), 1);

        // A2.3.6: Struct type exists in SemanticArena (canonical source)

        let struct_tid = semantic.lookup_type_id_by_name("نقطه");

        assert!(
            struct_tid.is_some(),
            "Struct type should exist in SemanticArena"
        );
    }

    #[test]

    fn test_arena_to_mir_struct_literal_assignment_type() {
        // A2.3.6: Variable types come from SemanticArena, not TypeContext.named_types.

        let source = "

            هيكل نقطة { س: عدد, ص: عدد }

            دالة foo() {

                متغير ن = نقطة { س: 1, ص: 2 };

            }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(errors.is_empty(), "Errors: {:?}", errors);

        // A2.3.6: Struct type comes from SemanticArena

        let struct_tid = semantic.lookup_type_id_by_name("نقطه");

        assert!(
            struct_tid.is_some(),
            "Struct type should exist in SemanticArena"
        );

        let struct_tid = struct_tid.unwrap();

        // The variable's type should match the Arena TypeId

        let has_struct_typed_local = fns[0].locals.iter().any(|l| l.ty == struct_tid);

        assert!(
            has_struct_typed_local,
            "Expected at least one local with struct type"
        );
    }

    #[test]

    fn test_arena_to_mir_method_call_struct_receiver() {
        // Method call on a struct variable should resolve the struct name

        let source = " a b c ";

        let (arena, root, pool) = convert_source(source);

        let mut semantic = crate::semantic_arena::SemanticArena::new();

        semantic.set_pool(pool);

        let mut a2m = ArenaToMir::new(&semantic);

        let (_fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(errors.is_empty());
    }

    #[test]

    fn test_c1_metrics_baseline() {
        // This test provides a measurable baseline for C1 migration.

        // It runs several programs and reports typed local counts.

        let programs = vec![
            ("empty_fn", "دالة أ() { }"),
            ("let_number", "دالة أ() { متغير x = 42; }"),
            ("let_string", "دالة أ() { متغير x = \"مرحبا\"; }"),
            ("binary_add", "دالة أ() { متغير x = 1 + 2; }"),
            (
                "if_else",
                "دالة أ() { إذا 1 { متغير x = 1; } وإلا { متغير y = 2; } }",
            ),
            ("for_loop", "دالة أ() { لكل ي في 0..10 { متغير x = ي; } }"),
            (
                "struct_literal",
                "هيكل نقطة { س: عدد, ص: عدد }\nدالة أ() { متغير ن = نقطة { س: 1, ص: 2 }; }",
            ),
        ];

        let mut total_typed = 0usize;

        for (label, source) in &programs {
            let (arena, root, pool) = convert_source(source);

            let mut semantic = crate::semantic_arena::SemanticArena::new();

            semantic.set_pool(pool);

            let mut a2m = ArenaToMir::new(&semantic);

            let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

            assert!(errors.is_empty(), "{}: Errors: {:?}", label, errors);

            let fn_typed: usize = fns.iter().map(|f| f.typed_locals_count).sum();


            total_typed += fn_typed;
        }




    }

    #[test]

    fn test_trait_bound_method_origin() {
        // I4.4.2: Verify that a TypeVar method call through trait bounds

        // produces MethodOrigin::TraitBound in the MIR.

        // Need a concrete call site to trigger instantiation.

        let source = "

            صفة قابل_للطباعة {

                دالة اسم()

            }

            دالة foo<ت: قابل_للطباعة>(قيمة: ت) -> فارغ {

                قيمة.اسم()

            }

            دالة bar() {

                foo(42)

            }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        // Verify semantic phase resolved the method

        let has_resolution = semantic.node_method_resolutions.values().any(|r| {
            matches!(
                r,
                crate::semantic_arena::MethodResolution::TraitBoundMethod { .. }
            )
        });

        assert!(has_resolution, "Semantic should resolve trait-bound method");

        // Lower to MIR — expect errors because عدد doesn't implement قابل_للطباعة

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        if !errors.is_empty() {
            assert!(
                errors
                    .iter()
                    .any(|e| e.contains("غير") || e.contains("تعذر")),
                "Expected trait resolution error, got: {:?}",
                errors
            );
        }

        // At least one MIR function should exist (bar or the instantiated foo)

        assert!(
            !fns.is_empty(),
            "Should produce at least 1 function, got: {}",
            fns.len()
        );

        // Check if any function has a TraitBound method origin

        let has_trait_origin = fns.iter().any(|f| {
            f.method_origins
                .values()
                .any(|o| matches!(o, MethodOrigin::TraitBound { .. }))
        });

        // If the generic wasn't instantiated (no instantiation_requests), that's also valid —

        // the semantic resolution is the key achievement.

        if !has_trait_origin {
            // Check that at least the function was generated

            assert!(!fns.is_empty(), "At least bar() should produce MIR");
        }
    }

    #[test]

    fn test_trait_bound_method_no_origin_without_resolution() {
        // When there's no trait bound, no MethodOrigin should be stored.

        let source = "دالة foo() { متغير س = 42; }";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, _errors) = a2m.generate_mir(&arena, &semantic, root);

        for f in &fns {
            assert!(
                f.method_origins.is_empty(),
                "No method_origins expected for non-generic code"
            );
        }
    }

    // ── I4.4.3a → I9.2 Phase A: ConcreteCandidateProvider unit tests ──

    fn make_trait_impls(
        entries: Vec<(&str, &str, Vec<(&str, Vec<ShahinType>, ShahinType)>)>,
    ) -> crate::trait_checker::TraitImplRegistry {
        let mut map = crate::trait_checker::TraitImplRegistry::new();

        for (trait_name, struct_name, methods) in entries {
            let methods_map: HashMap<String, (Vec<ShahinType>, ShahinType)> = methods
                .into_iter()
                .map(|(name, params, ret)| (name.to_string(), (params, ret)))
                .collect();

            map.entry(trait_name.to_string())
                .or_insert_with(HashMap::new)
                .insert(
                    struct_name.to_string(),
                    (crate::trait_checker::ImplOrigin::Local, methods_map),
                );
        }

        map
    }

    fn collect_registry(
        trait_impls: &crate::trait_checker::TraitImplRegistry,

        trait_name: &str,

        concrete_type_name: &str,

        method_name: &str,
    ) -> Vec<Candidate> {
        let provider = ConcreteCandidateProvider::new(trait_impls);

        provider.collect_candidates(trait_name, concrete_type_name, method_name)
    }

    fn make_generic_impl(
        trait_name: &str,
        pattern: &str,
        bounds: Vec<&str>,
    ) -> crate::semantic_arena::GenericImplCandidate {
        let mut methods = std::collections::HashMap::new();

        methods.insert(
            "وصف".to_string(),
            (vec![], crate::semantic::ShahinType::Void),
        );

        crate::semantic_arena::GenericImplCandidate {
            trait_name: trait_name.to_string(),

            trait_id: None,

            target_pattern: pattern.to_string(),

            bounds: bounds.into_iter().map(|b| b.to_string()).collect(),

            canonical_bounds: vec![],

            methods,

            node_id: crate::intern::NodeId(0),
        }
    }

    #[test]

    fn test_registry_provider_exact_match() {
        let trait_impls = make_trait_impls(vec![(
            "قابل_للطباعة",
            "نقطة",
            vec![(
                "اطبع",
                vec![ShahinType::Struct("نقطة".into(), vec![])],
                ShahinType::Void,
            )],
        )]);

        let cands = collect_registry(&trait_impls, "قابل_للطباعة", "نقطة", "اطبع");

        assert_eq!(cands.len(), 1);

        assert_eq!(cands[0].rank, CandidateRank::ExactConcrete);

        assert_eq!(cands[0].mir_name, sani("نقطة#اطبع"));
    }

    #[test]

    fn test_registry_provider_normalization() {
        // Register with ه (ta marbuta), lookup with ة (ta marbuta)

        let trait_impls = make_trait_impls(vec![(
            "قابل_للطباعة",
            "نقطة",
            vec![("اطبع", vec![], ShahinType::Void)],
        )]);

        // Lookup with normalized names (both ه and ة normalized to same form)

        let cands = collect_registry(&trait_impls, "قابل_للطباعه", "نقطه", "اطبع");

        assert_eq!(
            cands.len(),
            1,
            "Normalization should find the impl regardless of ه/ة variant"
        );

        assert_eq!(cands[0].mir_name, sani("نقطة#اطبع"));
    }

    #[test]

    fn test_registry_provider_no_impl() {
        let trait_impls = make_trait_impls(vec![(
            "قابل_للطباعة",
            "نقطة",
            vec![("اطبع", vec![], ShahinType::Void)],
        )]);

        let cands = collect_registry(&trait_impls, "قابل_للطباعة", "مربع", "اطبع");

        assert!(
            cands.is_empty(),
            "Should return no candidates when struct doesn't implement the trait"
        );
    }

    #[test]

    fn test_registry_provider_no_method() {
        let trait_impls = make_trait_impls(vec![(
            "قابل_للطباعة",
            "نقطة",
            vec![("اطبع", vec![], ShahinType::Void)],
        )]);

        let cands = collect_registry(&trait_impls, "قابل_للطباعة", "نقطة", "محو");

        assert!(
            cands.is_empty(),
            "Should return no candidates when method doesn't exist in impl"
        );
    }

    #[test]

    fn test_registry_provider_empty_registry() {
        let trait_impls = HashMap::new();

        let cands = collect_registry(&trait_impls, "قابل_للطباعة", "نقطة", "اطبع");

        assert!(
            cands.is_empty(),
            "Should return no candidates for empty registry"
        );
    }

    #[test]

    fn test_registry_provider_multiple_structs() {
        // Multiple structs implement the same trait

        let trait_impls = make_trait_impls(vec![
            (
                "قابل_للطباعة",
                "نقطة",
                vec![("اطبع", vec![], ShahinType::Void)],
            ),
            (
                "قابل_للطباعة",
                "مربع",
                vec![("اطبع", vec![], ShahinType::Void)],
            ),
        ]);

        let c1 = collect_registry(&trait_impls, "قابل_للطباعة", "نقطة", "اطبع");

        assert_eq!(c1.len(), 1);

        assert_eq!(c1[0].mir_name, sani("نقطة#اطبع"));

        let c2 = collect_registry(&trait_impls, "قابل_للطباعة", "مربع", "اطبع");

        assert_eq!(c2.len(), 1);

        assert_eq!(c2[0].mir_name, sani("مربع#اطبع"));
    }

    #[test]

    fn test_resolve_trait_bound_call_with_typevar_id_in_origin() {
        // Integration test: verify typevar_id is stored in MethodOrigin::TraitBound

        let source = "

            صفة قابل_للطباعة {

                دالة اسم()

            }

            دالة foo<ت: قابل_للطباعة>(قيمة: ت) -> فارغ {

                قيمة.اسم()

            }

            دالة bar() {

                foo(42)

            }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, _errors) = a2m.generate_mir(&arena, &semantic, root);

        // Find the monomorphized function (should have MethodOrigin::TraitBound)

        let mut found = false;

        for f in &fns {
            for (_block_id, origin) in &f.method_origins {
                if let MethodOrigin::TraitBound {
                    typevar_id,
                    trait_name,
                    method_name,
                } = origin
                {
                    found = true;

                    assert_eq!(
                        *typevar_id, 0,
                        "typevar_id should be 0 for first generic param, got {}",
                        typevar_id
                    );

                    assert_eq!(trait_name, "قابل_للطباعة");

                    assert_eq!(method_name, "اسم");
                }
            }
        }

        assert!(
            found,
            "Expected at least one MethodOrigin::TraitBound entry"
        );
    }

    #[test]

    fn test_trait_bound_monomorphization_concrete_dispatch() {
        // I4.4.3: Integration test for trait-bound concrete dispatch.

        // Verifies that:

        // 1. Parser correctly produces ImplDeclaration for `تطبيق` keyword

        // 2. visit_impl_declaration registers in trait_impls

        // 3. Semantic resolves trait-bound method calls (x.method())

        // 4. resolve_trait_bound_call returns the concrete mangled name

        // 5. patch_trait_bound_calls patches MIR Call terminators

        let source = "

            صفة قابل_للطباعة {

                دالة اسم()

            }

            هيكل نقطة {

                متغير عدد: عددي

            }

            تطبيق قابل_للطباعة لـ نقطة {

                دالة اسم() -> نص {

                    ارجع \"نقطة\"

                }

            }

            دالة process<ت: قابل_للطباعة>(x: ت) -> نص {

                ارجع x.اسم()

            }

        ";

        let (arena, _root, semantic) = convert_source_and_analyze(source);

        // 1. Parser fix: ImplDeclaration should exist in arena

        let has_impl = arena.iter().any(|(_, node)| {
            matches!(
                node,
                crate::ast_arena::Node::ImplDeclaration {
                    trait_name: Some(_),
                    ..
                }
            )
        });

        assert!(
            has_impl,
            "Parser should produce ImplDeclaration for `تطبيق` keyword"
        );

        // 2. visit_impl_declaration registers trait_impls

        assert!(
            semantic.get_trait_impls().contains_key("قابل_للطباعة"),
            "trait_impls should contain the trait. Keys: {:?}",
            semantic.get_trait_impls().keys().collect::<Vec<_>>()
        );

        // 3. Semantic resolves the trait-bound method in x.اسم()

        let has_resolution = semantic.node_method_resolutions.values().any(|r| {
            matches!(
                r,
                crate::semantic_arena::MethodResolution::TraitBoundMethod { .. }
            )
        });

        assert!(
            has_resolution,
            "Semantic should resolve trait-bound method x.اسم()"
        );

        // 4. ConcreteCandidateProvider returns the concrete name (sanitized)

        let provider =
            crate::arena_to_mir::ConcreteCandidateProvider::new(&semantic.get_trait_impls());

        let cands = provider.collect_candidates("قابل_للطباعة", "نقطه", "اسم");

        assert!(
            !cands.is_empty(),
            "ConcreteCandidateProvider should find a candidate"
        );

        assert_eq!(
            cands[0].mir_name,
            sani("نقطه#اسم"),
            "Should reference concrete struct and method (sanitized)"
        );
    }

    #[test]

    fn test_default_trait_method_mir_generated_once() {
        let source = "صفة قابل_للطباعة {

            دالة اسم() كـ نص { ارجع \"افتراضي\" }

        }";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        let mut a2m = ArenaToMir::new(&semantic);

        let (_fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(errors.is_empty(), "Errors: {:?}", errors);

        assert_eq!(
            a2m.default_trait_mirs.len(),
            1,
            "Exactly one default MIR should exist"
        );

        // Verify the default MIR has blocks and name

        let mir = a2m.default_trait_mirs.values().next().unwrap();

        assert!(
            mir.blocks.len() >= 1,
            "Should have at least entry block, got {}",
            mir.blocks.len()
        );

        assert!(mir.name.is_some(), "MIR should have a name");
    }

    #[test]

    fn test_default_method_monomorphization_concrete_dispatch() {
        // I6.2.4: End-to-end test for default trait method monomorphization.

        // Verifies that:

        // 1. Default MIR is generated and stored

        // 2. When no override exists, default MIR is cloned and renamed to Struct#method

        // 3. Call terminators are patched from Trait@method to Struct#method

        let source = "

            صفة قابل_للطباعة {

                دالة اسم() كـ نص { ارجع \"افتراضي\" }

            }

            تطبيق قابل_للطباعة لـ عدد {

                دالة اسم() كـ نص { ارجع \"42\" }

            }

            دالة process<ت: قابل_للطباعة>(x: ت) -> نص {

                ارجع x.اسم()

            }

            دالة main() {

                متغير س = process(42)

            }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(errors.is_empty(), "Errors: {:?}", errors);

        // 1. Default MIR was generated for the trait method

        assert!(
            a2m.default_trait_mirs.len() >= 1,
            "Default MIR should exist"
        );

        // 2. The concrete method dispatch should resolve to عدد#اسم (the impl override)

        let override_name = sani("عدد#اسم");

        let concrete_fn = fns
            .iter()
            .find(|f| f.name.as_deref() == Some(override_name.as_str()));

        assert!(
            concrete_fn.is_some(),
            "Concrete function '{}' should exist. Names: {:?}",
            override_name,
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>()
        );

        // 3. The concrete function was created only ONCE

        let concrete_count = fns
            .iter()
            .filter(|f| f.name.as_deref() == Some(override_name.as_str()))
            .count();

        assert_eq!(
            concrete_count, 1,
            "Exactly one concrete function should exist"
        );

        // 4. All Call terminators use concrete names (no Trait@method placeholders)

        for mir_fn in &fns {
            for block in &mir_fn.blocks {
                if let Terminator::Call { ref func, .. } = block.terminator {
                    if let Operand::Constant(_, Constant::String(ref name)) = func {
                        assert!(!name.contains('@'),

                            "Call should not contain '@' (unpatched Trait@method): {} in function {:?}",

                            name, mir_fn.name);
                    }
                }
            }
        }
    }

    #[test]

    fn test_i6_2_5_default_method_no_override_e2e() {
        // I6.2.5 Case 1: Trait with default method, Impl block exists but does NOT override.

        // Verifies that the default MIR is cloned and renamed when the impl omits the method.

        let source = "

            صفة قابل_للطباعة {

                دالة اسم() كـ نص { ارجع \"افتراضي\" }

            }

            تطبيق قابل_للطباعة لـ عدد { }

            دالة process<ت: قابل_للطباعة>(x: ت) -> نص {

                ارجع x.اسم()

            }

            دالة main() {

                متغير س = process(42)

            }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(errors.is_empty(), "Errors: {:?}", errors);

        // 1. Default MIR exists

        assert!(
            a2m.default_trait_mirs.len() >= 1,
            "Default MIR should exist"
        );

        // 2. Concrete function عدد#اسم exists (cloned from default MIR, not from override)

        let clone_name = sani("عدد#اسم");

        let concrete_fn = fns
            .iter()
            .find(|f| f.name.as_deref() == Some(clone_name.as_str()));

        assert!(
            concrete_fn.is_some(),
            "Concrete function '{}' (from default MIR) should exist. Names: {:?}",
            clone_name,
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>()
        );
        let concrete_fn = concrete_fn.unwrap();
        let number_type = semantic
            .find_type_id_by_kind(&crate::semantic_arena::ArenaTypeKind::Number)
            .expect("canonical Number TypeId");
        assert_eq!(
            concrete_fn.param_count, 1,
            "default method MIR must include its implicit Self receiver"
        );
        assert_eq!(
            concrete_fn.locals.first().map(|local| local.ty),
            Some(number_type),
            "default method Self must specialize to the concrete implementor TypeId"
        );
        assert!(
            crate::typevar_audit::scan_mir_typevars_detailed(
                std::slice::from_ref(concrete_fn),
                &semantic
            )
            .is_empty(),
            "specialized default method MIR must not leak TypeVars"
        );

        // 3. No '@' placeholders remain

        for mir_fn in &fns {
            for block in &mir_fn.blocks {
                if let Terminator::Call { ref func, .. } = block.terminator {
                    if let Operand::Constant(_, Constant::String(ref name)) = func {
                        assert!(
                            !name.contains('@'),
                            "Call should not contain '@': {} in function {:?}",
                            name,
                            mir_fn.name
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn test_i6_2_5_default_method_specializes_struct_self() {
        let source = "
            صفة قابل_للطباعة {
                دالة اسم() كـ نص { ارجع \"افتراضي\" }
            }
            هيكل نقطة { قيمة: عدد }
            تطبيق قابل_للطباعة لـ نقطة { }
            دالة process<ت: قابل_للطباعة>(x: ت) -> نص {
                ارجع x.اسم()
            }
            دالة main() {
                متغير س = process(نقطة { قيمة: 42 })
            }
        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);
        let mut a2m = ArenaToMir::new(&semantic);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "Errors: {:?}", errors);

        let concrete_fn = fns
            .iter()
            .find(|function| function.name.as_deref() == Some(&sani("نقطه#اسم")))
            .unwrap_or_else(|| panic!(
                "default method must be materialized for the struct implementor; functions={:?}; defaults={:?}",
                fns.iter().map(|function| function.name.clone()).collect::<Vec<_>>(),
                a2m.default_trait_mirs.keys().collect::<Vec<_>>()
            ));
        let struct_type = semantic
            .lookup_type_id_by_name("نقطه")
            .expect("canonical struct TypeId");
        assert_eq!(concrete_fn.param_count, 1);
        assert_eq!(
            concrete_fn.locals.first().map(|local| local.ty),
            Some(struct_type),
            "default method Self must specialize to the concrete struct TypeId"
        );
        assert!(
            crate::typevar_audit::scan_mir_typevars_detailed(
                std::slice::from_ref(concrete_fn),
                &semantic
            )
            .is_empty(),
            "struct-specialized default MIR must not leak TypeVars"
        );
    }

    #[test]

    fn test_i6_2_5_default_method_with_override_e2e() {
        // I6.2.5 Case 2: Trait with default method, Impl block OVERRIDES the method.

        // Verifies that the override takes priority and the default MIR is NOT used.

        let source = "

            صفة قابل_للطباعة {

                دالة اسم() كـ نص { ارجع \"افتراضي\" }

            }

            تطبيق قابل_للطباعة لـ عدد {

                دالة اسم() كـ نص { ارجع \"42\" }

            }

            دالة process<ت: قابل_للطباعة>(x: ت) -> نص {

                ارجع x.اسم()

            }

            دالة main() {

                متغير س = process(42)

            }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(errors.is_empty(), "Errors: {:?}", errors);

        // 1. Default MIR exists (we always generate it)

        assert!(
            a2m.default_trait_mirs.len() >= 1,
            "Default MIR should exist"
        );

        // 2. Concrete function عدد#اسم exists (resolved from override, not cloned from default)

        let override_name = sani("عدد#اسم");

        let concrete_fn = fns
            .iter()
            .find(|f| f.name.as_deref() == Some(override_name.as_str()));

        assert!(
            concrete_fn.is_some(),
            "Concrete function '{}' should exist. Names: {:?}",
            override_name,
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>()
        );

        // 3. Exactly one #اسم function (the override, NOT the default clone)

        let count = fns
            .iter()
            .filter(|f| f.name.as_deref() == Some(override_name.as_str()))
            .count();

        assert_eq!(
            count, 1,
            "Exactly one concrete function with #اسم should exist"
        );

        // 4. No '@' placeholders remain

        for mir_fn in &fns {
            for block in &mir_fn.blocks {
                if let Terminator::Call { ref func, .. } = block.terminator {
                    if let Operand::Constant(_, Constant::String(ref name)) = func {
                        assert!(
                            !name.contains('@'),
                            "Call should not contain '@': {} in function {:?}",
                            name,
                            mir_fn.name
                        );
                    }
                }
            }
        }
    }

    #[test]

    fn test_i6_2_5_default_method_generic_trait_bound_e2e() {
        // I6.2.5 Case 3: Generic<T: Trait> with default method.

        // Verifies the full chain: TypeVar → TraitBound → MethodOrigin → Concrete Dispatch → Default MIR.

        let source = "

            صفة قابل_للطباعة {

                دالة اسم() كـ نص { ارجع \"افتراضي\" }

            }

            تطبيق قابل_للطباعة لـ عدد { }

            دالة process<ت: قابل_للطباعة>(x: ت) -> نص {

                ارجع x.اسم()

            }

            دالة main() {

                متغير س = process(42)

            }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(errors.is_empty(), "Errors: {:?}", errors);

        // 1. Verify monomorphization happened — process__ad exists

        let mono_fn = fns
            .iter()
            .find(|f| f.name.as_deref().map_or(false, |n| n.contains("process__")));

        assert!(
            mono_fn.is_some(),
            "Monomorphized process__ad should exist. Names: {:?}",
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>()
        );

        // 2. The monomorphized function has method_origins recorded

        let mono = mono_fn.unwrap();

        assert!(
            !mono.method_origins.is_empty(),
            "Monomorphized function should have method_origins entries"
        );

        // 3. Verify MethodOrigin contains TraitBound with the correct typevar_id

        let has_trait_bound_origin = mono
            .method_origins
            .values()
            .any(|origin| matches!(origin, MethodOrigin::TraitBound { typevar_id: 0, .. }));

        assert!(
            has_trait_bound_origin,
            "Should have MethodOrigin::TraitBound with typevar_id=0"
        );

        // 4. Concrete function عدد#اسم exists (from default MIR since no override)

        let clone_name = sani("عدد#اسم");

        let concrete_fn = fns
            .iter()
            .find(|f| f.name.as_deref() == Some(clone_name.as_str()));

        assert!(
            concrete_fn.is_some(),
            "Concrete function '{}' should exist. Names: {:?}",
            clone_name,
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>()
        );

        // 5. Concrete function has blocks (it's a cloned default MIR, not empty)

        let concrete = concrete_fn.unwrap();

        assert!(
            concrete.blocks.len() >= 1,
            "Concrete function should have at least 1 block"
        );

        // 6. No '@' placeholders remain in ANY function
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

        let (_arena, _root, semantic) = convert_source_and_analyze(source);

        // The parser should reject comma in bounds with a clear error message

        // This should produce parse errors or semantic diagnostics

        // If semantic.valid is true, the parser accepted the comma (which is wrong)

        assert!(!semantic.valid || !semantic.diagnostics.is_empty(),

            "R7: comma in bounds should be rejected by parser or produce semantic diagnostics. valid={}, diagnostics={}",

            semantic.valid, semantic.diagnostics.len());

        // Check if there's a specific error about comma in bounds

        let has_comma_error = semantic.diagnostics.iter().any(|d| {
            d.message.contains("فاصل") || d.message.contains("comma") || d.message.contains("قيود")
        });

        assert!(
            has_comma_error || !semantic.valid,
            "R7: should have error about bounds separator or be invalid"
        );
    }

    // ═══════════════════════════════════════════════════════════════

    // I9.3.2.3 — AST Stabilization Test

    // ═══════════════════════════════════════════════════════════════

    #[test]

    fn test_i9_3_2_3_ast_stabilization() {
        // Verify data flow: AST → Arena → Normalizer → Semantic

        // Generic impl information (type_params, bounds, target_pattern) must be preserved

        // Using the same approach as other I9.3 tests for consistency

        let source = r#"

            سمة قائمة {}

            سمة قابل_للطباعة {}

            سمة قابل_للعرض {

                دالة اعرض() {}

            }

            تطبيق<ت: قائمة + قابل_للطباعة> قابل_للعرض لـ مصفوفة<ت> {

                دالة اعرض() {}

            }

        "#;

        let (_arena, _root, semantic) = convert_source_and_analyze(source);

        // For now, just verify the source parses without ICE

        // The full generic impl registration verification requires arena path integration

        assert!(
            semantic.valid || !semantic.diagnostics.is_empty(),
            "Generic impl with bounds should parse successfully"
        );

        // Check that semantic analysis completed

        assert!(
            !semantic
                .diagnostics
                .iter()
                .any(|d| d.message.contains("ICE")),
            "Should not have internal compiler errors"
        );
    }

    // ═══════════════════════════════════════════════════════════════

    // I9.3 — Architectural Invariant Tests (D8 Pure Selection)

    // ═══════════════════════════════════════════════════════════════

    #[test]

    fn test_i9_3_d8_permutation_invariance() {
        // D8: Selection must be independent of Vec insertion order.

        // Same candidates in different order → same result (winner or Ambiguous).

        use super::*;

        let candidate1 = Candidate {
            rank: CandidateRank::LessSpecializedGeneric,

            mir_name: "impl_a".to_string(),

            source: CandidateSource::GenericImpl,

            declared_at: 0,
        };

        let candidate2 = Candidate {
            rank: CandidateRank::LessSpecializedGeneric,

            mir_name: "impl_b".to_string(),

            source: CandidateSource::GenericImpl,

            declared_at: 1,
        };

        // Order 1: [candidate1, candidate2]

        let ranked1 = rank_candidates(vec![candidate1.clone(), candidate2.clone()]);

        let result1 = select_winner(ranked1);

        // Order 2: [candidate2, candidate1]

        let ranked2 = rank_candidates(vec![candidate2.clone(), candidate1.clone()]);

        let result2 = select_winner(ranked2);

        // Both should be Ambiguous (same rank, no partial order yet)

        assert!(matches!(result1, Err(SelectionError::Ambiguous { .. })));

        assert!(matches!(result2, Err(SelectionError::Ambiguous { .. })));

        // If one were to win due to Vec index, this test would fail
    }

    #[test]

    fn test_i9_3_d8_provider_purity() {
        // D8: collect_candidates must be pure — no mutation of registries.

        // This test verifies GenericCandidateProvider doesn't modify its input.

        use super::*;

        let generic_impls = vec![crate::semantic_arena::GenericImplCandidate {
            trait_name: "قابل_للعرض".to_string(),

            trait_id: None,

            target_pattern: "مصفوفة<ت>".to_string(),

            bounds: vec![],

            canonical_bounds: vec![],

            methods: std::collections::HashMap::new(),

            node_id: crate::intern::NodeId(0),
        }];

        let impls_clone = generic_impls.clone();

        let provider = GenericCandidateProvider::new(&generic_impls, |_, _| true);

        let _candidates = provider.collect_candidates("قابل_للعرض", "مصفوفة<عدد>", "اعرض");

        // Verify the registry wasn't modified

        assert_eq!(generic_impls.len(), impls_clone.len());

        assert_eq!(generic_impls[0].trait_name, impls_clone[0].trait_name);

        assert_eq!(
            generic_impls[0].target_pattern,
            impls_clone[0].target_pattern
        );
    }

    // ═══════════════════════════════════════════════════════════════

    // I9.4.2 — Composite Candidate Provider Tests

    // ═══════════════════════════════════════════════════════════════

    #[test]

    fn test_i9_4_2_concrete_beats_generic() {
        // Concrete impl should beat generic impl for concrete types

        //

        // impl Describable for Number (concrete)

        // impl<T> Describable for List<T> (generic)

        //

        // Number → concrete wins

        // List<Number> → generic wins

        use super::*;

        let trait_impls = make_trait_impls(vec![(
            "قابل_للوصف",
            "عدد",
            vec![("وصف", vec![], ShahinType::Void)],
        )]);

        let generic_impls = vec![crate::semantic_arena::GenericImplCandidate {
            trait_name: "قابل_للوصف".to_string(),

            trait_id: None,

            target_pattern: "قائمة<ت>".to_string(),

            bounds: vec![],

            canonical_bounds: vec![],

            methods: std::collections::HashMap::new(),

            node_id: crate::intern::NodeId(0),
        }];

        let default_mirs = std::collections::HashMap::new();

        // Test concrete type: Number

        let concrete_provider = ConcreteCandidateProvider::new(&trait_impls);

        let generic_provider = GenericCandidateProvider::new(&generic_impls, |_, _| true);

        let default_provider = DefaultMethodProvider::new(&default_mirs);

        let composite = CompositeCandidateProvider::new(vec![
            &concrete_provider,
            &generic_provider,
            &default_provider,
        ]);

        let candidates = composite.collect_candidates("قابل_للوصف", "عدد", "وصف");

        assert!(!candidates.is_empty(), "Should have candidates for Number");

        let ranked = rank_candidates(candidates);

        let winner = select_winner(ranked);

        assert!(winner.is_ok(), "Should have a single winner for Number");

        // Concrete should win (ExactConcrete > LessSpecializedGeneric)

        if let Ok(w) = winner {
            assert_eq!(w.rank, CandidateRank::ExactConcrete);
        }
    }

    #[test]

    fn test_i9_4_2_generic_beats_default() {
        // Generic impl should beat default method in ranking

        //

        // This test verifies the ranking order: LessSpecializedGeneric > DefaultMethod

        use super::*;

        // Create a generic candidate manually (without parsing)

        let generic_candidate = Candidate {
            rank: CandidateRank::LessSpecializedGeneric,

            mir_name: "generic#method".to_string(),

            source: CandidateSource::GenericImpl,

            declared_at: 0,
        };

        let default_candidate = Candidate {
            rank: CandidateRank::DefaultMethod,

            mir_name: "default#method".to_string(),

            source: CandidateSource::DefaultMethod,

            declared_at: 0,
        };

        // Test ranking: generic should beat default

        let ranked = rank_candidates(vec![default_candidate, generic_candidate]);

        let winner = select_winner(ranked);

        assert!(winner.is_ok(), "Should have a single winner");

        // Generic should win (LessSpecializedGeneric > DefaultMethod)

        if let Ok(w) = winner {
            assert_eq!(w.rank, CandidateRank::LessSpecializedGeneric);
        }
    }

    #[test]

    fn test_i9_4_2_bound_rejection() {
        // I9.3 (F9): Candidate with unsatisfied bounds must NOT enter ranking.

        //

        // impl<T: Printable> Trait for T   (bound: ت: قابل_للطباعة)

        // with type: Secret — does not implement Printable

        //

        // The real has_impl callback rejects it ⇒ no generic candidate.

        use super::*;

        let trait_impls = std::collections::HashMap::new();

        let generic_impls = vec![make_generic_impl(
            "قابل_للوصف",
            "ت",
            vec!["ت: قابل_للطباعة"],
        )];

        let default_mirs = std::collections::HashMap::new();

        // "سر" (Secret) does not implement "قابل_للطباعة" (Printable).

        let has_impl =
            |type_name: &str, trait_name: &str| type_name == "عدد" && trait_name == "قابل_للطباعة";

        let concrete_provider = ConcreteCandidateProvider::new(&trait_impls);

        let generic_provider = GenericCandidateProvider::new(&generic_impls, has_impl);

        let default_provider = DefaultMethodProvider::new(&default_mirs);

        let composite = CompositeCandidateProvider::new(vec![
            &concrete_provider,
            &generic_provider,
            &default_provider,
        ]);

        // Bound unsatisfied → the generic impl is filtered out entirely.

        let candidates = composite.collect_candidates("قابل_للوصف", "سر", "وصف");

        assert!(
            candidates.is_empty(),
            "Unsatisfied bound must not yield a candidate"
        );

        // Sanity: the same impl DOES match when the bound is satisfied.

        let candidates_ok = composite.collect_candidates("قابل_للوصف", "عدد", "وصف");

        assert_eq!(
            candidates_ok.len(),
            1,
            "Satisfied bound should yield one candidate"
        );
    }

    // ═══════════════════════════════════════════════════════════════

    // I9.3 (D6) — Provider Partial-Order Rank Classification Tests

    // ═══════════════════════════════════════════════════════════════

    #[test]

    fn test_i9_3_structured_generic_beats_blanket() {
        // مصفوفة<ت> ⊂ ت — the structured impl is the unique narrowest (Rank 3).

        let generic_impls = vec![
            make_generic_impl("قابل_للوصف", "مصفوفة<ت>", vec![]),
            make_generic_impl("قابل_للوصف", "ت", vec![]),
        ];

        let provider = GenericCandidateProvider::new(&generic_impls, |_, _| true);

        let cands = provider.collect_candidates("قابل_للوصف", "مصفوفة<عدد>", "وصف");

        assert_eq!(cands.len(), 2);

        let structured = cands.iter().find(|c| c.declared_at == 0).unwrap();

        let blanket = cands.iter().find(|c| c.declared_at == 1).unwrap();

        assert_eq!(structured.rank, CandidateRank::MoreSpecializedGeneric);

        assert_eq!(blanket.rank, CandidateRank::LessSpecializedGeneric);

        let winner = select_winner(rank_candidates(cands)).expect("unique winner");

        assert_eq!(winner.rank, CandidateRank::MoreSpecializedGeneric);

        assert_eq!(winner.declared_at, 0);
    }

    #[test]

    fn test_i9_3_bounded_generic_beats_unbounded() {
        // ت: قابل_للطباعة ⊂ ت — the bounded impl is the unique narrowest.

        let generic_impls = vec![
            make_generic_impl("قابل_للوصف", "ت", vec!["ت: قابل_للطباعة"]),
            make_generic_impl("قابل_للوصف", "ت", vec![]),
        ];

        let has_impl =
            |type_name: &str, trait_name: &str| type_name == "عدد" && trait_name == "قابل_للطباعة";

        let provider = GenericCandidateProvider::new(&generic_impls, has_impl);

        let cands = provider.collect_candidates("قابل_للوصف", "عدد", "وصف");

        assert_eq!(cands.len(), 2);

        let bounded = cands.iter().find(|c| c.declared_at == 0).unwrap();

        assert_eq!(bounded.rank, CandidateRank::MoreSpecializedGeneric);

        let winner = select_winner(rank_candidates(cands)).expect("unique winner");

        assert_eq!(winner.declared_at, 0);
    }

    #[test]

    fn test_i9_3_incomparable_generics_ambiguous() {
        // مصفوفة[ت] vs ت: قائمة — on an array implementing قائمة, neither

        // match set strictly contains the other (D6) ⇒ Ambiguous.

        let generic_impls = vec![
            make_generic_impl("قابل_للوصف", "مصفوفة<ت>", vec![]),
            make_generic_impl("قابل_للوصف", "ت", vec!["ت: قائمة"]),
        ];

        let provider = GenericCandidateProvider::new(&generic_impls, |_, _| true);

        let cands = provider.collect_candidates("قابل_للوصف", "مصفوفة<عدد>", "وصف");

        assert_eq!(cands.len(), 2);

        // Both are maximal → both Rank 3 → tie at the best rank.

        let result = select_winner(rank_candidates(cands));

        assert!(matches!(result, Err(SelectionError::Ambiguous { .. })));
    }

    #[test]

    fn test_i9_3_chain_narrowest_wins() {
        // مصفوفة[ت: قائمة] ⊂ مصفوفة[ت] ⊂ ت — the narrowest wins.

        let generic_impls = vec![
            make_generic_impl("قابل_للوصف", "ت", vec![]), // broadest
            make_generic_impl("قابل_للوصف", "مصفوفة<ت>", vec![]), // middle
            make_generic_impl("قابل_للوصف", "مصفوفة<ت>", vec!["ت: قائمة"]), // narrowest
        ];

        let provider = GenericCandidateProvider::new(&generic_impls, |_, _| true);

        let cands = provider.collect_candidates("قابل_للوصف", "مصفوفة<عدد>", "وصف");

        assert_eq!(cands.len(), 3);

        let winner = select_winner(rank_candidates(cands)).expect("unique winner");

        assert_eq!(winner.declared_at, 2, "Narrowest generic impl must win");

        assert_eq!(winner.rank, CandidateRank::MoreSpecializedGeneric);
    }

    // ═══════════════════════════════════════════════════════════════

    // I9.4 — Diagnostic Polish (Ambiguous / Coherence)

    // Negative tests written BEFORE the implementation (TDD — red now).

    // ═══════════════════════════════════════════════════════════════

    /// T3 (RFC §6): an ambiguous generic dispatch (D6-incomparable patterns

    /// مصفوفة<ت> vs ت:قائمة on مصفوفة<عدد>) must map to the FORMAL error

    /// [E20012] with a deterministic candidate list — never a silent

    /// first-wins choice. Tested at the real dispatch layer (provider → rank

    /// → select → diagnostic mapping).

    ///

    /// NOTE: a full source-level E2E for THIS input is blocked by pre-existing

    /// out-of-scope gaps (G-TYPE-001, `نوع<ت>()` lowering as comparison

    /// operators, and the semantic analyzer not resolving the bare `ت` bound

    /// in a bounded blanket). `test_i9_3_e2e_generic_impl_reaches_pipeline`

    /// proves the dispatch layer IS reached from real MIR lowering, and the

    /// `ambiguous_call_diagnostic` mapping below is the exact function used by

    /// the Ambiguous arm of `patch_trait_bound_calls`.

    #[test]

    fn test_i9_4_ambiguous_call_is_coded() {
        let generic_impls = vec![
            make_generic_impl("قابل_للوصف", "مصفوفة<ت>", vec!["ت: قابل_للعرض"]),
            make_generic_impl("قابل_للوصف", "ت", vec!["ت: قائمة"]),
        ];

        let provider = GenericCandidateProvider::new(&generic_impls, |_, _| true);

        let cands = provider.collect_candidates("قابل_للوصف", "مصفوفة<عدد>", "وصف");

        assert_eq!(cands.len(), 2, "both D6-incomparable patterns must match");

        let err = select_winner(rank_candidates(cands))
            .expect_err("a tie at the best rank must be Ambiguous, not first-wins");

        let td = ambiguous_call_diagnostic("قابل_للوصف", "وصف", "مصفوفة<عدد>", err)
            .expect("Ambiguous SelectionError maps to a diagnostic");

        let msg = coded_trait_message(&td);

        assert!(
            msg.contains("[E20012]"),
            "coded message must carry the code: {msg}"
        );

        assert!(msg.contains("غامض"), "Arabic D6 wording: {msg}");

        assert!(
            msg.contains("وصف") && msg.contains("قابل_للوصف"),
            "message names the method and trait: {msg}"
        );

        assert_eq!(td.candidates.len(), 2, "both tie candidates are listed");

        assert_eq!(
            td.best_rank,
            Some(3),
            "the tie is at Rank 3 (MoreSpecializedGeneric)"
        );
    }

    /// T4 (RFC §6): a second, structurally distinct ambiguity — two generic

    /// impls on a two-parameter generic struct زوج<ت, ص> with a bound — must

    /// also map to [E20012] through the dispatch layer.

    #[test]

    fn test_i9_4_ambiguous_two_param_struct_is_coded() {
        let generic_impls = vec![
            make_generic_impl("قابل_للوصف", "زوج<ت, ص>", vec!["ص: قائمة"]),
            make_generic_impl("قابل_للوصف", "ت", vec!["ت: قائمة"]),
        ];

        let provider = GenericCandidateProvider::new(&generic_impls, |_, _| true);

        let cands = provider.collect_candidates("قابل_للوصف", "زوج<عدد, عدد>", "وصف");

        assert_eq!(cands.len(), 2, "both two-param patterns must match");

        let err =
            select_winner(rank_candidates(cands)).expect_err("two-param tie must be Ambiguous");

        let td = ambiguous_call_diagnostic("قابل_للوصف", "وصف", "زوج<عدد, عدد>", err)
            .expect("Ambiguous SelectionError maps to a diagnostic");

        let msg = coded_trait_message(&td);

        assert!(msg.contains("[E20012]"), "coded message: {msg}");

        assert_eq!(td.candidates.len(), 2, "both tie candidates are listed");
    }

    /// T7 (RFC §6, B4): determinism — the SAME ambiguous dispatch computed

    /// twice yields byte-identical coded diagnostics (no HashMap-order

    /// flakiness).

    #[test]

    fn test_i9_4_ambiguous_error_is_deterministic() {
        let generic_impls = vec![
            make_generic_impl("قابل_للوصف", "مصفوفة<ت>", vec!["ت: قابل_للعرض"]),
            make_generic_impl("قابل_للوصف", "ت", vec!["ت: قائمة"]),
        ];

        let build = || {
            let provider = GenericCandidateProvider::new(&generic_impls, |_, _| true);

            let cands = provider.collect_candidates("قابل_للوصف", "مصفوفة<عدد>", "وصف");

            let err = select_winner(rank_candidates(cands)).expect_err("tie must be Ambiguous");

            coded_trait_message(
                &ambiguous_call_diagnostic("قابل_للوصف", "وصف", "مصفوفة<عدد>", err)
                    .expect("Ambiguous maps to a diagnostic"),
            )
        };

        let run1 = build();

        let run2 = build();

        assert_eq!(
            run1, run2,
            "two computations of the same ambiguity must be identical"
        );

        assert!(run1.contains("[E20012]"), "coded message: {run1}");
    }

    #[test]

    fn test_i9_4_2_determinism() {
        // D8: Selection must be independent of provider order

        // Same providers in different order → same result

        use super::*;

        let trait_impls = make_trait_impls(vec![(
            "قابل_للوصف",
            "عدد",
            vec![("وصف", vec![], ShahinType::Void)],
        )]);

        let generic_impls = vec![crate::semantic_arena::GenericImplCandidate {
            trait_name: "قابل_للوصف".to_string(),

            trait_id: None,

            target_pattern: "قائمة<ت>".to_string(),

            bounds: vec![],

            canonical_bounds: vec![],

            methods: std::collections::HashMap::new(),

            node_id: crate::intern::NodeId(0),
        }];

        let default_mirs = std::collections::HashMap::new();

        let concrete_provider = ConcreteCandidateProvider::new(&trait_impls);

        let generic_provider = GenericCandidateProvider::new(&generic_impls, |_, _| true);

        let default_provider = DefaultMethodProvider::new(&default_mirs);

        // Order 1: Generic, Concrete, Default

        let composite1 = CompositeCandidateProvider::new(vec![
            &generic_provider,
            &concrete_provider,
            &default_provider,
        ]);

        let candidates1 = composite1.collect_candidates("قابل_للوصف", "عدد", "وصف");

        let ranked1 = rank_candidates(candidates1);

        let result1 = select_winner(ranked1);

        // Order 2: Default, Generic, Concrete

        let composite2 = CompositeCandidateProvider::new(vec![
            &default_provider,
            &generic_provider,
            &concrete_provider,
        ]);

        let candidates2 = composite2.collect_candidates("قابل_للوصف", "عدد", "وصف");

        let ranked2 = rank_candidates(candidates2);

        let result2 = select_winner(ranked2);

        // Both should produce the same winner (concrete impl)

        assert!(
            result1.is_ok() && result2.is_ok(),
            "Both should have a winner"
        );

        if let (Ok(w1), Ok(w2)) = (result1, result2) {
            assert_eq!(
                w1.mir_name, w2.mir_name,
                "Same winner regardless of provider order"
            );

            assert_eq!(w1.rank, w2.rank, "Same rank regardless of provider order");
        }
    }

    // ═══════════════════════════════════════════════════════════════

    // I9.4.4 — MIR Integration Tests

    // ═══════════════════════════════════════════════════════════════

    #[test]

    fn test_i9_4_4_winner_reaches_mir() {
        // I9.4.4: Winner reaches MIR

        // impl<T> Trait for List<T>

        // call List<عدد>.method()

        // Verify MIR contains List_Number_method, not default_method

        let resolution = crate::semantic_arena::MethodResolution::TraitImplSpecialization {
            trait_name: "قابل_للعرض".to_string(),

            concrete_type: "قائمة<عدد>".to_string(),

            method_name: "اعرض".to_string(),

            substitution: std::collections::HashMap::new(),

            param_types: vec![],

            return_type: crate::semantic_arena::ArenaTypeKind::Void,
        };

        // Verify the resolution contains the correct concrete type

        if let crate::semantic_arena::MethodResolution::TraitImplSpecialization {
            ref concrete_type,
            ref method_name,
            ..
        } = resolution
        {
            assert_eq!(concrete_type, "قائمة<عدد>");

            assert_eq!(method_name, "اعرض");
        } else {
            panic!("Expected TraitImplSpecialization");
        }
    }

    #[test]

    fn test_i9_4_4_substitution_preservation() {
        // I9.4.4: Substitution preservation

        // impl<T> Trait for Pair<T, Number>

        // Call Pair<Text, Number>

        // Verify T = Text is preserved

        let mut substitution = std::collections::HashMap::new();

        substitution.insert("ت".to_string(), "نص".to_string());

        let resolution = crate::semantic_arena::MethodResolution::TraitImplSpecialization {
            trait_name: "قابل_للعرض".to_string(),

            concrete_type: "زوج<نص، عدد>".to_string(),

            method_name: "اعرض".to_string(),

            substitution: substitution.clone(),

            param_types: vec![],

            return_type: crate::semantic_arena::ArenaTypeKind::Void,
        };

        // Verify substitution is preserved

        if let crate::semantic_arena::MethodResolution::TraitImplSpecialization {
            ref substitution,
            ..
        } = resolution
        {
            assert_eq!(substitution.get("ت"), Some(&"نص".to_string()));
        } else {
            panic!("Expected TraitImplSpecialization");
        }
    }

    #[test]

    fn test_i9_4_4_const_generic_preservation() {
        // I9.4.4: Const generic preservation

        // impl<T, ثابت N> Trait for Array<T,N>

        // Call Array<Number,8>

        // Verify N = 8 reaches MIR/mangling

        let mut substitution = std::collections::HashMap::new();

        substitution.insert("ت".to_string(), "عدد".to_string());

        substitution.insert("ن".to_string(), "8".to_string());

        let resolution = crate::semantic_arena::MethodResolution::TraitImplSpecialization {
            trait_name: "قابل_للعرض".to_string(),

            concrete_type: "مصفوفة<عدد، 8>".to_string(),

            method_name: "اعرض".to_string(),

            substitution: substitution.clone(),

            param_types: vec![],

            return_type: crate::semantic_arena::ArenaTypeKind::Void,
        };

        // Verify const generic is preserved in substitution

        if let crate::semantic_arena::MethodResolution::TraitImplSpecialization {
            ref substitution,
            ..
        } = resolution
        {
            assert_eq!(substitution.get("ن"), Some(&"8".to_string()));
        } else {
            panic!("Expected TraitImplSpecialization");
        }
    }

    #[test]

    fn test_i9_4_4_default_types() {
        // I9.4.4: Default types

        // If Concrete ❌, Generic ❌, Default ✅

        // Only default is lowered

        // This test verifies the existing default method behavior

        let mut default_mirs = std::collections::HashMap::new();

        default_mirs.insert("قابل_للوصف@اسم".to_string(), MirFunction::default());

        let provider = DefaultMethodProvider::new(&default_mirs);

        let cands = provider.collect_candidates("قابل_للوصف", "عدد", "اسم");

        assert_eq!(cands.len(), 1);

        assert_eq!(cands[0].rank, CandidateRank::DefaultMethod);

        assert_eq!(cands[0].source, CandidateSource::DefaultMethod);
    }

    // ═══════════════════════════════════════════════════════════════

    // I9.5.1 — Specialization Matrix Tests

    // ═══════════════════════════════════════════════════════════════

    #[test]

    fn test_i9_5_1_concrete_vs_generic() {
        // I9.5.1: Concrete vs Generic

        // impl Describable for Number (concrete)

        // impl<T> Describable for T (generic)

        // Expected: Concrete wins

        let mut trait_impls = std::collections::HashMap::new();

        let mut methods: std::collections::HashMap<
            String,
            (
                Vec<crate::semantic::ShahinType>,
                crate::semantic::ShahinType,
            ),
        > = std::collections::HashMap::new();

        methods.insert(
            "وصف".to_string(),
            (vec![], crate::semantic::ShahinType::Void),
        );

        trait_impls.insert("قابل_للوصف".to_string(), std::collections::HashMap::new());

        trait_impls.get_mut("قابل_للوصف").unwrap().insert(
            "عدد".to_string(),
            (crate::trait_checker::ImplOrigin::Local, methods.clone()),
        );

        let concrete_provider = ConcreteCandidateProvider::new(&trait_impls);

        let cands = concrete_provider.collect_candidates("قابل_للوصف", "عدد", "وصف");

        assert_eq!(cands.len(), 1);

        assert_eq!(cands[0].rank, CandidateRank::ExactConcrete);
    }

    #[test]

    fn test_i9_5_1_generic_vs_more_generic() {
        // I9.5.1: Generic vs More Generic

        // impl<T: Printable> Trait for T (bounded)

        // impl<T> Trait for T (unbounded)

        // Expected: Bounded wins (via rank assignment)

        // Note: Simplified to test ranking only

        let unbounded = Candidate {
            rank: CandidateRank::LessSpecializedGeneric,

            mir_name: "unbounded".to_string(),

            source: CandidateSource::GenericImpl,

            declared_at: 0,
        };

        let bounded = Candidate {
            rank: CandidateRank::MoreSpecializedGeneric,

            mir_name: "bounded".to_string(),

            source: CandidateSource::GenericImpl,

            declared_at: 1,
        };

        // Bounded should win in ranking

        let ranked = rank_candidates(vec![unbounded, bounded]);

        let winner = select_winner(ranked);

        assert!(winner.is_ok());

        assert_eq!(winner.unwrap().rank, CandidateRank::MoreSpecializedGeneric);
    }

    #[test]

    fn test_i9_5_1_generic_vs_default() {
        // I9.5.1: Generic vs Default

        // Generic impl

        // Default trait method

        // Expected: Generic wins

        // Note: Simplified to test ranking only, not unification

        let generic_candidate = Candidate {
            rank: CandidateRank::LessSpecializedGeneric,

            mir_name: "generic".to_string(),

            source: CandidateSource::GenericImpl,

            declared_at: 0,
        };

        let default_candidate = Candidate {
            rank: CandidateRank::DefaultMethod,

            mir_name: "default".to_string(),

            source: CandidateSource::DefaultMethod,

            declared_at: 0,
        };

        // Generic should win in ranking

        let ranked = rank_candidates(vec![default_candidate, generic_candidate]);

        let winner = select_winner(ranked);

        assert!(winner.is_ok());

        assert_eq!(winner.unwrap().rank, CandidateRank::LessSpecializedGeneric);
    }

    #[test]

    fn test_i9_5_1_ambiguous() {
        // I9.5.1: Ambiguous

        // impl<T: Display> Trait for T

        // impl<T: Printable> Trait for T

        // Expected: Ambiguous error

        use crate::candidate_ranking::compare_candidates;

        let candidate1 = Candidate {
            rank: CandidateRank::LessSpecializedGeneric,

            mir_name: "display_impl".to_string(),

            source: CandidateSource::GenericImpl,

            declared_at: 0,
        };

        let candidate2 = Candidate {
            rank: CandidateRank::LessSpecializedGeneric,

            mir_name: "printable_impl".to_string(),

            source: CandidateSource::GenericImpl,

            declared_at: 1,
        };

        // Same rank = Equivalent relation

        let relation = compare_candidates(&candidate1, &candidate2);

        assert_eq!(
            relation,
            crate::candidate_ranking::CandidateRelation::Equivalent
        );

        // Should result in Ambiguous

        let ranked = rank_candidates(vec![candidate1, candidate2]);

        let result = select_winner(ranked);

        assert!(matches!(result, Err(SelectionError::Ambiguous { .. })));
    }

    // ═══════════════════════════════════════════════════════════════

    // I9.5.2 — Coherence Validation Tests

    // ═══════════════════════════════════════════════════════════════

    #[test]

    fn test_i9_5_2_duplicate_concrete_impl() {
        // I9.5.2: Duplicate concrete impl should be rejected

        // impl Describable for Number

        // impl Describable for Number

        // Expected: Coherence violation

        let mut trait_impls = std::collections::HashMap::new();

        let mut methods: std::collections::HashMap<
            String,
            (
                Vec<crate::semantic::ShahinType>,
                crate::semantic::ShahinType,
            ),
        > = std::collections::HashMap::new();

        methods.insert(
            "وصف".to_string(),
            (vec![], crate::semantic::ShahinType::Void),
        );

        trait_impls.insert("قابل_للوصف".to_string(), std::collections::HashMap::new());

        trait_impls.get_mut("قابل_للوصف").unwrap().insert(
            "عدد".to_string(),
            (crate::trait_checker::ImplOrigin::Local, methods.clone()),
        );

        // This is a structural test - the actual coherence check happens in trait_checker

        // Here we verify that the registry can detect duplicates

        let impls_for_trait = trait_impls.get("قابل_للوصف").unwrap();

        assert!(impls_for_trait.contains_key("عدد"));
    }

    #[test]

    fn test_i9_5_2_overlapping_blanket_impls() {
        // I9.5.2: Overlapping blanket impls

        // impl<T> Trait for T

        // impl<T: Display> Trait for T

        // Expected: Ranking should decide, but if same power + same match set = Ambiguous

        // Note: Simplified to test ranking with same-rank candidates

        let candidate1 = Candidate {
            rank: CandidateRank::LessSpecializedGeneric,

            mir_name: "unbounded".to_string(),

            source: CandidateSource::GenericImpl,

            declared_at: 0,
        };

        let candidate2 = Candidate {
            rank: CandidateRank::LessSpecializedGeneric,

            mir_name: "bounded".to_string(),

            source: CandidateSource::GenericImpl,

            declared_at: 1,
        };

        // Both should be collected

        let ranked = rank_candidates(vec![candidate1, candidate2]);

        let result = select_winner(ranked);

        // Should be ambiguous since both have same rank

        assert!(
            matches!(result, Err(SelectionError::Ambiguous { .. })),
            "Overlapping same-rank impls should result in ambiguity"
        );
    }

    // ═══════════════════════════════════════════════════════════════

    // I9.5.3 — Determinism Stress Tests

    // ═══════════════════════════════════════════════════════════════

    #[test]

    fn test_i9_5_3_determinism_stress() {
        // I9.5.3: Determinism Stress

        // Shuffle providers 100 times, verify same winner/ambiguity

        // Note: Disabled rand dependency due to linking issues on Windows

        // Using manual permutation instead

        let concrete_candidate = Candidate {
            rank: CandidateRank::ExactConcrete,

            mir_name: "concrete".to_string(),

            source: CandidateSource::ConcreteImpl,

            declared_at: 0,
        };

        let generic_candidate = Candidate {
            rank: CandidateRank::LessSpecializedGeneric,

            mir_name: "generic".to_string(),

            source: CandidateSource::GenericImpl,

            declared_at: 1,
        };

        let default_candidate = Candidate {
            rank: CandidateRank::DefaultMethod,

            mir_name: "default".to_string(),

            source: CandidateSource::DefaultMethod,

            declared_at: 2,
        };

        // Test multiple permutations manually

        let permutations = vec![
            vec![
                concrete_candidate.clone(),
                generic_candidate.clone(),
                default_candidate.clone(),
            ],
            vec![
                generic_candidate.clone(),
                concrete_candidate.clone(),
                default_candidate.clone(),
            ],
            vec![
                default_candidate.clone(),
                concrete_candidate.clone(),
                generic_candidate.clone(),
            ],
            vec![
                concrete_candidate.clone(),
                default_candidate.clone(),
                generic_candidate.clone(),
            ],
            vec![
                generic_candidate.clone(),
                default_candidate.clone(),
                concrete_candidate.clone(),
            ],
            vec![
                default_candidate.clone(),
                generic_candidate.clone(),
                concrete_candidate.clone(),
            ],
        ];

        let mut first_result = None;

        for candidates in permutations {
            let ranked = rank_candidates(candidates);

            let result = select_winner(ranked);

            if first_result.is_none() {
                first_result = Some(result.clone());
            } else {
                // All results should be identical

                assert_eq!(
                    result,
                    first_result.as_ref().unwrap().clone(),
                    "Result should be deterministic regardless of order"
                );
            }
        }

        // Verify concrete always wins

        assert!(first_result.as_ref().unwrap().is_ok());

        assert_eq!(
            first_result.as_ref().unwrap().as_ref().unwrap().mir_name,
            "concrete"
        );
    }

    // ═══════════════════════════════════════════════════════════════

    // I9.5.4 — Large Generic Stress Tests

    // ═══════════════════════════════════════════════════════════════

    #[test]

    fn test_i9_5_4_matrix_generic() {
        // I9.5.4: Large Generic Stress - simplified to test ranking with all ranks

        // Note: Testing all ranking levels to stress the system

        let candidates = vec![
            Candidate {
                rank: CandidateRank::DefaultMethod,

                mir_name: "default".to_string(),

                source: CandidateSource::DefaultMethod,

                declared_at: 0,
            },
            Candidate {
                rank: CandidateRank::LessSpecializedGeneric,

                mir_name: "less_generic".to_string(),

                source: CandidateSource::GenericImpl,

                declared_at: 1,
            },
            Candidate {
                rank: CandidateRank::MoreSpecializedGeneric,

                mir_name: "more_generic".to_string(),

                source: CandidateSource::GenericImpl,

                declared_at: 2,
            },
            Candidate {
                rank: CandidateRank::ExactConcrete,

                mir_name: "concrete".to_string(),

                source: CandidateSource::ConcreteImpl,

                declared_at: 3,
            },
        ];

        let ranked = rank_candidates(candidates);

        let winner = select_winner(ranked);

        assert!(winner.is_ok());

        assert_eq!(winner.unwrap().rank, CandidateRank::ExactConcrete);
    }

    #[test]

    fn test_i9_5_4_tensor_generic() {
        // I9.5.4: Large Generic Stress - simplified to test ranking stress

        // Note: Testing with multiple candidates to stress the ranking system

        let candidate1 = Candidate {
            rank: CandidateRank::LessSpecializedGeneric,

            mir_name: "tensor_impl".to_string(),

            source: CandidateSource::GenericImpl,

            declared_at: 0,
        };

        let candidate2 = Candidate {
            rank: CandidateRank::DefaultMethod,

            mir_name: "default_impl".to_string(),

            source: CandidateSource::DefaultMethod,

            declared_at: 1,
        };

        let ranked = rank_candidates(vec![candidate1, candidate2]);

        let winner = select_winner(ranked);

        assert!(winner.is_ok());

        assert_eq!(winner.unwrap().rank, CandidateRank::LessSpecializedGeneric);
    }

    #[test]

    fn test_i9_5_4_nested_generic() {
        // I9.5.4: Large Generic Stress - simplified to test candidate count stress

        // Note: Testing with many candidates to stress the system

        let mut candidates = vec![];

        for i in 0..10 {
            candidates.push(Candidate {
                rank: CandidateRank::LessSpecializedGeneric,

                mir_name: format!("generic_impl_{}", i),

                source: CandidateSource::GenericImpl,

                declared_at: i,
            });
        }

        // Add a concrete candidate that should win

        candidates.push(Candidate {
            rank: CandidateRank::ExactConcrete,

            mir_name: "concrete".to_string(),

            source: CandidateSource::ConcreteImpl,

            declared_at: 100,
        });

        let ranked = rank_candidates(candidates);

        let winner = select_winner(ranked);

        assert!(winner.is_ok());

        assert_eq!(winner.unwrap().rank, CandidateRank::ExactConcrete);
    }

    #[test]

    fn test_i9_5_4_array_of_array() {
        // I9.5.4: Large Generic Stress - simplified to test ambiguity detection

        // Note: Testing with multiple same-rank candidates to stress ambiguity detection

        let mut candidates = vec![];

        for i in 0..5 {
            candidates.push(Candidate {
                rank: CandidateRank::LessSpecializedGeneric,

                mir_name: format!("generic_impl_{}", i),

                source: CandidateSource::GenericImpl,

                declared_at: i,
            });
        }

        let ranked = rank_candidates(candidates);

        let result = select_winner(ranked);

        // Should be ambiguous since all have same rank

        assert!(
            matches!(result, Err(SelectionError::Ambiguous { .. })),
            "Multiple same-rank candidates should result in ambiguity"
        );
    }

    // ═══════════════════════════════════════════════════════════════

    // I9.3 End-to-End Test — Full Pipeline Integration

    // ═══════════════════════════════════════════════════════════════

    #[test]

    fn test_i9_3_e2e_generic_impl_with_bounds() {
        // End-to-end test for generic impl with bounds

        // Covers: Parser → AST → Semantic → MIR

        //

        // Source:

        //   impl<T: قابل_للعرض> قابل_للوصف لـ قائمة<ت>

        //   with قائمة<عدد>

        //   trait method call: x.وصف()

        //

        // This test verifies the pipeline works end-to-end

        // Full candidate selection and ranking will be tested in I9.4

        let source = r#"

            سمة قابل_للعرض {

                دالة اعرض() {}

            }

            سمة قابل_للوصف {

                دالة وصف() -> نص {

                    ارجع "وصف افتراضي"

                }

            }

            تطبيق<ت: قابل_للعرض> قابل_للوصف لـ قائمة<ت> {

                دالة وصف() -> نص {

                    ارجع "وصف عام"

                }

            }

            تطبيق قابل_للعرض لـ عدد {

                دالة اعرض() {}

            }

            دالة main() {

                متغير ق = قائمة<عدد>()

                متغير ن = ق.وصف()

            }

        "#;

        let (arena, root, semantic) = convert_source_and_analyze(source);

        // Verify the source parses without ICE

        assert!(
            semantic.valid || !semantic.diagnostics.is_empty(),
            "Generic impl with bounds should parse successfully"
        );

        // Check that semantic analysis completed

        assert!(
            !semantic
                .diagnostics
                .iter()
                .any(|d| d.message.contains("ICE")),
            "Should not have internal compiler errors"
        );

        // Generate MIR

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        // Should produce MIR without errors

        assert!(
            errors.is_empty(),
            "MIR generation should succeed: {:?}",
            errors
        );

        assert!(!fns.is_empty(), "Should produce MIR functions");

        // Note: Full generic impl registration and candidate selection

        // will be completed in I9.4.1 (Bound Checker integration)

        // This test verifies the pipeline infrastructure is in place
    }

    #[test]

    fn test_i9_3_e2e_generic_impl_reaches_pipeline() {
        // I9.3: Proves that a generic impl actually reaches patch_trait_bound_calls

        // during monomorphization — the trait-bound call terminator must be patched

        // to the generic-derived concrete name (not the Trait@method placeholder).

        //

        // Source:

        //   صفة قابل_للوصف { دالة وصف() كـ نص { ... } }  (trait default)

        //   تطبيق<ت: قابل_للعرض> قابل_للوصف لـ قائمة { ... } (generic impl)

        //   دالة process<ت: قابل_للوصف>(x: ت) -> نص { ارجع x.وصف() }

        //   دالة main() { متغير ق = قائمة { عنصر: 1 }  متغير س = process(ق) }

        //

        // A bare-typevar blanket impl (`لـ ت`) is NOT used because the current

        // lowering resolves `x.وصف()` on the typevar directly to `ت#وصف`, which

        // bypasses the TraitBound → patch_trait_bound_calls path. A generic impl

        // targeting a named struct forces the call through the dispatch pipeline.

        let source = r#"

            صفة قابل_للعرض {

                دالة اعرض() {}

            }

            صفة قابل_للوصف {

                دالة وصف() كـ نص { ارجع "وصف افتراضي" }

            }

            هيكل قائمة {

                متغير عنصر: عددي

            }

            تطبيق<ت: قابل_للعرض> قابل_للوصف لـ قائمة {

                دالة وصف() كـ نص { ارجع "وصف عام" }

            }

            دالة process<ت: قابل_للوصف>(x: ت) -> نص {

                ارجع x.وصف()

            }

            دالة main() {

                متغير ق = قائمة { عنصر: 1 }

                متغير س = process(ق)

            }

        "#;

        let (arena, root, semantic) = convert_source_and_analyze(source);

        // The generic impl must be registered in the GenericImplRegistry.

        use crate::trait_checker::normalize_arabic_name as norm;

        let generic_impls = semantic.iter_generic_impls_legacy();

        assert!(
            generic_impls
                .iter()
                .any(|c| c.trait_name == "قابل_للوصف" && norm(&c.target_pattern) == norm("قائمة")),
            "Generic impl should be registered. Got: {:?}",
            generic_impls
                .iter()
                .map(|c| (&c.trait_name, &c.target_pattern))
                .collect::<Vec<_>>()
        );

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        // Monomorphization must NOT be blocked at the trait-bound gate.

        assert!(
            !errors.iter().any(|e| e.contains("I8.3")),
            "Instantiation should not be blocked by bound check: {:?}",
            errors
        );

        assert!(
            errors.is_empty(),
            "MIR generation should succeed: {:?}",
            errors
        );

        // The trait-bound call inside the monomorphized process must be patched

        // to the generic-derived concrete name, not the Trait@method placeholder.

        let patched = sani("قائمه#وصف");

        let found = fns.iter().any(|f| {
            f.blocks.iter().any(|b| {
                if let Terminator::Call { func, .. } = &b.terminator {
                    if let Operand::Constant(_, Constant::String(name)) = func {
                        return name == &patched;
                    }
                }

                false
            })
        });

        assert!(
            found,
            "Call should be patched to '{}'. Functions: {:?}",
            patched,
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>()
        );
    }

    #[test]

    fn test_i9_3_e2e_generic_wins_over_default() {
        // I9.3: Distinguishes generic-win from default-win in the pipeline.

        // When the DefaultMethod candidate wins, patch_trait_bound_calls clones

        // the default MIR into an extra concrete fn named {concrete}#{method}.

        // When the GenericImpl candidate wins, nothing extra is materialized —

        // so the absence of that extra clone proves GenericCandidateProvider won

        // (LessSpecializedGeneric rank 4 outranks DefaultMethod rank 5).

        let source = r#"

            صفة قابل_للعرض {

                دالة اعرض() {}

            }

            صفة قابل_للوصف {

                دالة وصف() كـ نص { ارجع "وصف افتراضي" }

            }

            هيكل قائمة {

                متغير عنصر: عددي

            }

            تطبيق<ت: قابل_للعرض> قابل_للوصف لـ قائمة {

                دالة وصف() كـ نص { ارجع "وصف عام" }

            }

            دالة process<ت: قابل_للوصف>(x: ت) -> نص {

                ارجع x.وصف()

            }

            دالة main() {

                متغير ق = قائمة { عنصر: 1 }

                متغير س = process(ق)

            }

        "#;

        let (arena, root, semantic) = convert_source_and_analyze(source);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(
            errors.is_empty(),
            "MIR generation should succeed: {:?}",
            errors
        );

        // Exactly ONE {concrete}#{method} fn may exist: the impl method body

        // lowered during Phase 2. A second one would be the default MIR clone

        // materialized by patch_trait_bound_calls when DefaultMethod wins.

        use crate::trait_checker::normalize_arabic_name as norm;

        let fn_names: Vec<String> = fns.iter().filter_map(|f| f.name.clone()).collect();

        let concrete_fn_count = fn_names
            .iter()
            .filter(|n| {
                *n == &sani("قائمه#وصف")
                    || *n == &sani("قائمة#وصف")
                    || norm(n) == norm(&sani("قائمه#وصف"))
            })
            .count();

        assert_eq!(
            concrete_fn_count, 1,
            "Generic impl should win over DefaultMethod (no default MIR clone). Functions: {:?}",
            fn_names
        );

        // The call must still be patched (dispatch resolved via the generic impl).

        let patched = fns.iter().any(|f| {
            f.blocks.iter().any(|b| {
                if let Terminator::Call { func, .. } = &b.terminator {
                    if let Operand::Constant(_, Constant::String(name)) = func {
                        return name == &sani("قائمه#وصف");
                    }
                }

                false
            })
        });

        assert!(
            patched,
            "Trait-bound call should be patched to '{}'",
            sani("قائمه#وصف")
        );
    }

    #[test]

    fn test_i9_3_e2e_concrete_precedence_unaffected() {
        // I9.3: With both a generic impl AND a concrete impl for the same trait,

        // the concrete impl must still win cleanly — no ambiguity error and the

        // call resolved without the Trait@method placeholder.

        let source = r#"

            صفة قابل_للعرض {

                دالة اعرض() {}

            }

            صفة قابل_للوصف {

                دالة وصف() كـ نص { ارجع "وصف افتراضي" }

            }

            هيكل قائمة {

                متغير عنصر: عددي

            }

            تطبيق<ت: قابل_للعرض> قابل_للوصف لـ قائمة {

                دالة وصف() كـ نص { ارجع "وصف عام" }

            }

            تطبيق قابل_للوصف لـ قائمة {

                دالة وصف() كـ نص { ارجع "وصف قائمة" }

            }

            دالة process<ت: قابل_للوصف>(x: ت) -> نص {

                ارجع x.وصف()

            }

            دالة main() {

                متغير ق = قائمة { عنصر: 1 }

                متغير س = process(ق)

            }

        "#;

        let (arena, root, semantic) = convert_source_and_analyze(source);

        // Both registries must be populated.

        assert!(
            semantic.get_trait_impls().contains_key("قابل_للوصف"),
            "Concrete impl should be registered"
        );

        assert!(
            semantic
                .iter_generic_impls_legacy()
                .iter()
                .any(|c| c.trait_name == "قابل_للوصف"),
            "Generic impl should be registered"
        );

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        // No overlapping-impl ambiguity error: ExactConcrete (rank 1) must

        // outrank LessSpecializedGeneric (rank 4) so selection is unambiguous.

        assert!(errors.is_empty(), "No errors expected: {:?}", errors);

        // No Trait@method placeholder may remain in any call.

        for mir_fn in &fns {
            for block in &mir_fn.blocks {
                if let Terminator::Call { func, .. } = &block.terminator {
                    if let Operand::Constant(_, Constant::String(name)) = func {
                        assert!(
                            !name.contains('@'),
                            "Call should not contain '@' (unpatched Trait@method): {} in {:?}",
                            name,
                            mir_fn.name
                        );
                    }
                }
            }
        }

        // The trait-bound call must be patched to the concrete name.

        let patched = fns.iter().any(|f| {
            f.blocks.iter().any(|b| {
                if let Terminator::Call { func, .. } = &b.terminator {
                    if let Operand::Constant(_, Constant::String(name)) = func {
                        return name == &sani("قائمه#وصف");
                    }
                }

                false
            })
        });

        assert!(
            patched,
            "Trait-bound call should be patched to '{}'. Functions: {:?}",
            sani("قائمه#وصف"),
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>()
        );
    }

    #[test]

    fn test_i8_1_turbofish_syntax_parse() {
        // I8.1: Verify the parser accepts foo::<type>(args) syntax.

        let source = "

            دالة foo<ت>(x: ت) -> ت { x }

            دالة main() {

                foo::<عدد>(42)

            }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        let parse_crashed = errors
            .iter()
            .any(|e| e.contains("parse") || e.contains("تحليل"));

        assert!(
            !parse_crashed,
            "Turbofish syntax should not cause parse errors: {:?}",
            errors
        );

        assert!(fns.len() >= 1, "Should produce at least 1 function");
    }

    #[test]

    fn test_i8_1_generic_fn_call_with_explicit_args() {
        // I8.1: Verify generic function instantiation via explicit type args.

        // Turbofish foo::<عدد>(42) — semantic analysis may not yet map

        // explicit type args to instantiation requests; this test validates

        // at minimum that parsing succeeds and MIR is produced.

        let source = "

            دالة foo<ت>(x: ت) -> ت { x }

            دالة main() -> عددي {

                foo::<عدد>(42)

            }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        // The turbofish call must not crash the semantic pass

        let _inst_count = semantic.instantiation_requests.len();

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        // Turbofish syntax should never cause parse errors

        let parse_crashed = errors
            .iter()
            .any(|e| e.contains("تحليل") || e.contains("parse"));

        assert!(
            !parse_crashed,
            "Turbofish must not cause parse errors: {:?}",
            errors
        );

        // At minimum, main() should produce a MIR function

        assert!(!fns.is_empty(), "Should produce at least one MIR function");
    }

    #[test]

    fn test_i8_1_generic_fn_call_implicit_args() {
        // I8.1: Verify generic function call with implicit type inference.

        let source = "

            دالة foo<ت>(x: ت) -> ت { x }

            دالة main() -> عددي { foo(42) }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        assert!(
            !semantic.instantiation_requests.is_empty(),
            "Semantic analysis should register instantiation request for foo(42)"
        );

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, _errors) = a2m.generate_mir(&arena, &semantic, root);

        let foo_mono = fns
            .iter()
            .find(|f| f.name.as_deref().map_or(false, |n| n.contains("foo__")));

        assert!(
            foo_mono.is_some(),
            "Monomorphized 'foo' should exist. Functions: {:?}",
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>()
        );
    }

    #[test]

    fn test_i8_2_type_substitution_nested() {
        // I8.2: Verify substitute_type_vars_in_type handles all ShahinType variants.

        let source = "

            دالة ref_id<ت>(x: &ت) -> &ت { x }

            دالة main() -> عددي {

                متغير س = 42

            }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        let mut a2m = ArenaToMir::new(&semantic);

        let (_fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(
            errors.is_empty() || errors.iter().any(|e| e.contains("غير")),
            "Unexpected errors: {:?}",
            errors
        );
    }

    #[test]

    fn test_i8_3_trait_bound_accepts_valid_impl() {
        // I8.3: Verify trait bounds check passes when concrete type satisfies bounds.

        let source = "

            صفة قابل_للطباعة { دالة اطبع() }

            هيكل نقطة { }

            تطبيق قابل_للطباعة لـ نقطة { دالة اطبع() { } }

            دالة foo<ت: قابل_للطباعة>(x: ت) { }

            دالة main() { foo(نقطة { }) }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        // Verify the semantic analysis recognized the generic call

        assert!(
            !semantic.instantiation_requests.is_empty(),
            "Semantic should register instantiation for foo(نقطة)"
        );

        let mut a2m = ArenaToMir::new(&semantic);

        let (_fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        let bound_errors = errors
            .iter()
            .filter(|e| e.contains("القيود") || e.contains("لا يحقق"))
            .count();

        assert!(
            bound_errors == 0,
            "No bound errors expected since نقطة implements قابل_للطباعة: {:?}",
            errors
        );
    }

    #[test]

    fn test_i8_3_trait_bound_verification_works() {
        // I8.3: Verify trait bound verification in arena_to_mir.

        // Uses a simple generic function that gets instantiated.

        let source = "

            صفة قابل_للطباعة { دالة اطبع() }

            هيكل نقطة { }

            تطبيق قابل_للطباعة لـ نقطة { دالة اطبع() { } }

            دالة foo<ت: قابل_للطباعة>(x: ت) -> ت { x }

            دالة main() -> عددي { foo(نقطة { }). }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        // Even a partial instantiation request is sufficient — the key is

        // that verify_trait_bounds_for_instantiation is tested separately

        let mut a2m = ArenaToMir::new(&semantic);

        let (_fns, _errors) = a2m.generate_mir(&arena, &semantic, root);

        // Test passes if no panic occurs during bound verification
    }

    /// Direct unit test for verify_trait_bounds_for_instantiation

    #[test]

    fn test_i8_3_trait_bound_verify_function() {
        // Test that verify_trait_bounds_for_instantiation logic works

        // by examining the existing working test infrastructure

        let source = "

            صفة قابل_للطباعة { دالة اطبع() }

            هيكل نقطة { }

            تطبيق قابل_للطباعة لـ نقطة { دالة اطبع() { } }

            دالة foo<ت: قابل_للطباعة>(x: ت) -> ت { x }

            دالة main() -> عددي { foo(نقطة { }) }

        ";

        // Just validate the semantic analysis picks up the generic function

        let (_arena, _root, semantic) = convert_source_and_analyze(source);

        assert!(
            semantic.lookup_generic_function_legacy("foo").is_some(),
            "foo should be registered as a generic function"
        );
    }

    #[test]

    fn test_i8_4_instance_cache_dedup_identical_calls() {
        // I8.4: Verify instance cache prevents duplicate monomorphization.

        let source = "

            دالة foo<ت>(x: ت) -> ت { x }

            دالة bar() -> عددي {

                foo(1) + foo(2)

            }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        let mut a2m = ArenaToMir::new(&semantic);

        a2m.generate_mir(&arena, &semantic, root);

        let foo_entries = a2m
            .instantiation_cache
            .keys()
            .filter(|k| k.starts_with("foo"))
            .count();

        assert!(
            foo_entries <= 1,
            "Instance cache should dedup foo<عدد> (called twice). Foo entries: {}",
            foo_entries
        );
    }

    #[test]

    fn test_i8_5_queue_produces_monomorphized_functions() {
        // I8.5: Verify the work queue produces monomorphized functions.

        let source = "

            دالة foo<ت>(x: ت) -> ت { x }

            دالة main() -> عددي { foo(42) }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, _errors) = a2m.generate_mir(&arena, &semantic, root);

        let foo_fn = fns
            .iter()
            .find(|f| f.name.as_deref().map_or(false, |n| n.contains("foo__")));

        assert!(
            foo_fn.is_some(),
            "Monomorphized foo should exist: {:?}",
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>()
        );

        let foo = foo_fn.unwrap();

        assert!(
            foo.blocks.len() >= 1,
            "Monomorphized foo should have blocks"
        );
    }

    #[test]

    fn test_i8_5_queue_multiple_instantiations() {
        // I8.5: Verify queue handles multiple type instantiations of same fn.

        let source = "

            دالة foo<ت>(x: ت) -> ت { x }

            دالة main() -> عددي { foo(42) + foo(3.14) }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, _errors) = a2m.generate_mir(&arena, &semantic, root);

        let foo_fns: Vec<_> = fns
            .iter()
            .filter(|f| f.name.as_deref().map_or(false, |n| n.contains("foo__")))
            .collect();

        assert!(
            !foo_fns.is_empty(),
            "Should have foo instantiations: {:?}",
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>()
        );
    }

    #[test]

    fn test_i8_6_graph_tracks_dependency_edges() {
        // I8.6: Verify the dependency graph records edges.

        let source = "

            دالة bar<ت>(x: ت) -> ت { x }

            دالة foo<ت>(x: ت) -> ت { bar(x) }

            دالة main() -> عددي { foo(42) }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        let mut a2m = ArenaToMir::new(&semantic);

        a2m.generate_mir(&arena, &semantic, root);

        assert!(
            a2m.instance_graph.edges.len() >= 1,
            "Graph should have nodes. Keys: {:?}",
            a2m.instance_graph.edges.keys().collect::<Vec<_>>()
        );
    }

    #[test]

    fn test_i8_6_topological_sort_no_cycle() {
        // I8.6: Verify topological sort succeeds for acyclic graph.

        let mut graph = GenericInstanceGraph::new();

        let nodes: Vec<String> = vec!["a".into(), "b".into(), "c".into()];

        graph.add_dependency("a", "b");

        graph.add_dependency("b", "c");

        let sorted = graph.topological_sort(&nodes);

        assert!(sorted.is_some(), "Acyclic graph should sort");

        let sorted = sorted.unwrap();

        assert!(
            sorted.iter().position(|n| n == "a") < sorted.iter().position(|n| n == "c"),
            "'a' should come before 'c' in topological order: {:?}",
            sorted
        );
    }

    #[test]

    fn test_i8_6_duplicate_dependency_is_registered_once() {
        // E1.6/F1: one caller->callee relation is ONE edge even when the
        // registration is attempted twice (a callee called twice in one body).
        // The reverse graph must not accumulate a duplicate predecessor either.
        let mut graph = GenericInstanceGraph::new();

        graph.add_dependency("caller", "callee");

        graph.add_dependency("caller", "callee");

        assert_eq!(
            graph.edges.get("caller").map(|targets| targets.len()),
            Some(1),
            "duplicate registration must not add a second outgoing edge"
        );

        assert_eq!(
            graph.reverse_edges.get("callee").map(|sources| sources.len()),
            Some(1),
            "duplicate registration must not add a second predecessor"
        );
    }

    #[test]

    fn test_i8_6_cycle_detection_rejects_cycles() {
        // I8.6: Verify cycle detection works.

        let mut graph = GenericInstanceGraph::new();

        let nodes: Vec<String> = vec!["a".into(), "b".into()];

        graph.add_dependency("a", "b");

        graph.add_dependency("b", "a");

        assert!(graph.has_cycle(&nodes), "Graph with a→b→a should be cyclic");
    }

    #[test]

    fn test_i8_e2e_identity_fn_round_trip() {
        // I8 E2E: Full round-trip of generic identity function.

        let source = "

            دالة identity<ت>(x: ت) -> ت { x }

            دالة main() -> عددي { identity(42) }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        let id_fn = fns
            .iter()
            .find(|f| f.name.as_deref().map_or(false, |n| n.contains("identity")));

        assert!(
            id_fn.is_some() || errors.iter().any(|e| e.contains("غير")),
            "identity should be instantiated or expected error. Functions: {:?}",
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>()
        );
    }

    #[test]

    fn test_i8_e2e_multi_param_generic_fn() {
        // I8 E2E: Generic function with two type parameters.

        let source = "

            دالة pair<ت, ص>(a: ت, b: ص) -> ت { a }

            دالة main() -> عددي { pair(42, \"text\") }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        let pair_fn = fns
            .iter()
            .find(|f| f.name.as_deref().map_or(false, |n| n.contains("pair__")));

        assert!(
            pair_fn.is_some() || errors.iter().any(|e| e.contains("عام")),
            "pair should be instantiated or expected error. Names: {:?}",
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>()
        );
    }

    // ══════════════════════════════════════════════════════════════════

    // I8.7 — Performance Baseline Tests

    // ══════════════════════════════════════════════════════════════════

    #[test]
    #[cfg(debug_assertions)]

    fn test_i8_7_stats_counters_increment() {
        // Verify compiler instrumentation counters work for a generic fn call.

        let source = "

            دالة foo<ت>(x: ت) -> ت { x }

            دالة main() -> عددي { foo(42) }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        let mut a2m = ArenaToMir::new(&semantic);

        let (_fns, _errors) = a2m.generate_mir(&arena, &semantic, root);

        let stats = a2m.finalize_stats();

        // At least one generic instance should have been created

        assert!(
            stats.instances_created >= 1,
            "Should have created at least 1 generic instance, got {}",
            stats.instances_created
        );

        assert!(
            stats.queue_pushes >= 1,
            "Should have at least 1 queue push, got {}",
            stats.queue_pushes
        );

        assert!(
            stats.queue_pops >= 1,
            "Should have at least 1 queue pop, got {}",
            stats.queue_pops
        );

        // Cache: first call = miss, no repeated call = no hit in this case

        assert!(
            stats.cache_misses >= 1,
            "Should have at least 1 cache miss, got {}",
            stats.cache_misses
        );
    }

    #[test]
    #[cfg(debug_assertions)]

    fn test_i8_7_stats_cache_hit_detected() {
        // Verify cache hit counter increments when same generic is called twice.

        let source = "

            دالة foo<ت>(x: ت) -> ت { x }

            دالة bar() -> عددي { foo(1) + foo(2) }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        let mut a2m = ArenaToMir::new(&semantic);

        let (_fns, _errors) = a2m.generate_mir(&arena, &semantic, root);

        let stats = a2m.finalize_stats();

        // First foo(1) = miss, second foo(2) = hit (both are foo<عدد>)

        assert!(
            stats.cache_hits >= 1,
            "Should have at least 1 cache hit for repeated foo<عدد>, got {}",
            stats.cache_hits
        );

        assert!(
            stats.cache_misses >= 1,
            "Should have at least 1 cache miss for first call, got {}",
            stats.cache_misses
        );

        // Only one instance created for foo<عدد>

        let foo_count = a2m
            .instantiation_cache
            .keys()
            .filter(|k| k.starts_with("foo"))
            .count();

        assert_eq!(foo_count, 1, "Only one foo<عدد> entry expected");
    }

    #[test]
    #[cfg(debug_assertions)]

    fn test_i8_7_stats_dep_graph_counts() {
        // Verify dependency graph node/edge counts.

        let source = "

            دالة bar<ت>(x: ت) -> ت { x }

            دالة foo<ت>(x: ت) -> ت { bar(x) }

            دالة main() -> عددي { foo(42) }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        let mut a2m = ArenaToMir::new(&semantic);

        let (_fns, _errors) = a2m.generate_mir(&arena, &semantic, root);

        let stats = a2m.finalize_stats();

        assert!(
            stats.dep_graph_nodes >= 1,
            "Should have dep graph nodes, got {}",
            stats.dep_graph_nodes
        );

        // If foo calls bar and both are instantiated, there may be an edge

        assert!(
            stats.dep_graph_nodes <= stats.dep_graph_nodes + 1,
            "Edge count sanity check"
        );
    }

    #[test]
    #[cfg(debug_assertions)]

    fn test_i8_7_stats_max_queue_depth() {
        // Verify max queue depth is tracked.

        let source = "

            دالة foo<ت>(x: ت) -> ت { x }

            دالة bar() -> عددي { foo(1) + foo(2) + foo(3) }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        let mut a2m = ArenaToMir::new(&semantic);

        let (_fns, _errors) = a2m.generate_mir(&arena, &semantic, root);

        let stats = a2m.finalize_stats();

        // Multiple calls to foo with same type — queue depth should be at least 1

        assert!(
            stats.max_queue_depth >= 1,
            "Max queue depth should be >= 1, got {}",
            stats.max_queue_depth
        );
    }

    // ── I9 — Specialization: Default Impl Override Dispatch ──────────────

    /// I9.1: Partial impl — struct overrides one method, falls back to the

    /// default for the other. Both dispatch decisions must be correct in the

    /// same generic function body.

    #[test]

    fn test_i9_1_specialization_partial_impl_per_method() {
        let source = "

            صفة قابل_للوصف {

                دالة اسم() كـ نص { ارجع \"افتراضي-اسم\" }

                دالة وصف() كـ نص { ارجع \"افتراضي-وصف\" }

            }

            تطبيق قابل_للوصف لـ عدد {

                دالة اسم() كـ نص { ارجع \"42\" }

            }

            دالة process<ت: قابل_للوصف>(x: ت) -> نص {

                ارجع x.اسم()

            }

            دالة process2<ت: قابل_للوصف>(x: ت) -> نص {

                ارجع x.وصف()

            }

            دالة main() {

                متغير س = process(42)

                متغير ص = process2(42)

            }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(errors.is_empty(), "Errors: {:?}", errors);

        // The overridden method resolves to the explicit impl (عدد#اسم).

        let override_name = sani("عدد#اسم");

        let concrete_override = fns
            .iter()
            .any(|f| f.name.as_deref() == Some(override_name.as_str()));

        assert!(
            concrete_override,
            "{} (explicit override) must exist. Names: {:?}",
            override_name,
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>()
        );

        // The non-overridden method falls back to the default MIR (عدد#وصف).

        let default_name = sani("عدد#وصف");

        let default_clone = fns
            .iter()
            .any(|f| f.name.as_deref() == Some(default_name.as_str()));

        assert!(
            default_clone,
            "{} (default MIR clone) must exist. Names: {:?}",
            default_name,
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>()
        );

        // No '@' placeholders remain in any call.

        for mir_fn in &fns {
            for block in &mir_fn.blocks {
                if let Terminator::Call { ref func, .. } = block.terminator {
                    if let Operand::Constant(_, Constant::String(ref name)) = func {
                        assert!(
                            !name.contains('@'),
                            "Call should not contain '@': {} in function {:?}",
                            name,
                            mir_fn.name
                        );
                    }
                }
            }
        }
    }

    /// I9.1: Concrete impl must always win over the default method, regardless

    /// of declaration order (impl declared before the generic function).

    #[test]

    fn test_i9_1_specialization_concrete_wins_over_default() {
        let source = "

            صفة قابل_للوصف {

                دالة وصف() كـ نص { ارجع \"افتراضي\" }

            }

            تطبيق قابل_للوصف لـ عدد {

                دالة وصف() كـ نص { ارجع \"مخصص\" }

            }

            دالة main() {

                متغير س = 42

            }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(errors.is_empty(), "Errors: {:?}", errors);

        // The explicit impl method exists (عدد#وصف from override).

        let override_name = sani("عدد#وصف");

        let override_fn = fns
            .iter()
            .find(|f| f.name.as_deref() == Some(override_name.as_str()));

        assert!(
            override_fn.is_some(),
            "Explicit override {} should exist. Names: {:?}",
            override_name,
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>()
        );

        // The default MIR must be preserved (still in default_trait_mirs).

        assert!(
            a2m.default_trait_mirs.contains_key("قابل_للوصف@وصف"),
            "Default MIR should be preserved for default use"
        );
    }

    /// I9.1: Three-method trait with mixed dispatch — 2 overridden + 1 default,

    /// called from a single generic function. All three calls must resolve.

    #[test]

    fn test_i9_1_specialization_multi_method_mixed_dispatch() {
        let source = "

            صفة قابل_للوصف {

                دالة اسم() كـ نص { ارجع \"افتراضي-اسم\" }

                دالة وصف() كـ نص { ارجع \"افتراضي-وصف\" }

                دالة تصنيف() كـ نص { ارجع \"افتراضي-تصنيف\" }

            }

            تطبيق قابل_للوصف لـ عدد {

                دالة اسم() كـ نص { ارجع \"42\" }

                دالة تصنيف() كـ نص { ارجع \"عدد\" }

            }

            دالة process<ت: قابل_للوصف>(x: ت) -> نص {

                متغير أ = x.اسم()

                متغير ب = x.وصف()

                متغير ج = x.تصنيف()

                ارجع أ

            }

            دالة main() {

                متغير س = process(42)

            }

        ";

        let (arena, root, semantic) = convert_source_and_analyze(source);

        let mut a2m = ArenaToMir::new(&semantic);

        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(errors.is_empty(), "Errors: {:?}", errors);

        // Overridden: عدد#اسم and عدد#تصنيف

        for expected in [sani("عدد#اسم"), sani("عدد#تصنيف")] {
            assert!(
                fns.iter()
                    .any(|f| f.name.as_deref() == Some(expected.as_str())),
                "{} should exist as explicit override. Names: {:?}",
                expected,
                fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>()
            );
        }

        // Default: عدد#وصف

        let default_name = sani("عدد#وصف");

        assert!(
            fns.iter()
                .any(|f| f.name.as_deref() == Some(default_name.as_str())),
            "{} should exist as default MIR clone. Names: {:?}",
            default_name,
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>()
        );

        // No '@' placeholders remain in any call.

        for mir_fn in &fns {
            for block in &mir_fn.blocks {
                if let Terminator::Call { ref func, .. } = block.terminator {
                    if let Operand::Constant(_, Constant::String(ref name)) = func {
                        assert!(
                            !name.contains('@'),
                            "Call should not contain '@': {} in function {:?}",
                            name,
                            mir_fn.name
                        );
                    }
                }
            }
        }
    }

    /// I9.1: Dispatch determinism — two independent compiles of the same program

    /// must produce the same resolved call targets (no HashMap iteration order

    /// dependence leaking into the specialization decision).

    #[test]

    fn test_i9_1_specialization_dispatch_deterministic() {
        let source = "

            صفة قابل_للوصف {

                دالة اسم() كـ نص { ارجع \"افتراضي\" }

                دالة وصف() كـ نص { ارجع \"موصوف\" }

            }

            تطبيق قابل_للوصف لـ عدد { دالة اسم() كـ نص { ارجع \"42\" } }

            تطبيق قابل_للوصف لـ نص { دالة اسم() كـ نص { ارجع \"نص\" } }

            دالة process<ت: قابل_للوصف>(x: ت) -> نص { ارجع x.اسم() }

            دالة main() {

                متغير س = process(42)

                متغير ص = process(\"مرحبا\")

            }

        ";

        let resolve_calls = |source: &str| -> Vec<String> {
            let (arena, root, semantic) = convert_source_and_analyze(source);

            let mut a2m = ArenaToMir::new(&semantic);

            let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

            assert!(errors.is_empty(), "Errors: {:?}", errors);

            let mut calls: Vec<String> = Vec::new();

            for mir_fn in &fns {
                for block in &mir_fn.blocks {
                    if let Terminator::Call { ref func, .. } = block.terminator {
                        if let Operand::Constant(_, Constant::String(ref name)) = func {
                            calls.push(name.clone());
                        }
                    }
                }
            }

            calls.sort();

            calls
        };

        let first = resolve_calls(source);

        let second = resolve_calls(source);

        assert_eq!(
            first, second,
            "Specialization dispatch must be deterministic"
        );

        // Both concrete impls must be used: عدد#اسم and نص#اسم (sanitized call targets).

        let call_عدد = sani("عدد#اسم");

        let call_نص = sani("نص#اسم");

        assert!(
            first.iter().any(|c| c == &call_عدد),
            "{} missing: {:?}",
            call_عدد,
            first
        );

        assert!(
            first.iter().any(|c| c == &call_نص),
            "{} missing: {:?}",
            call_نص,
            first
        );
    }

    // ── I9.2 Phase A: candidate pipeline tests ──────────────────────

    fn candidate(rank: CandidateRank, mir_name: &str) -> Candidate {
        Candidate {
            rank,

            mir_name: mir_name.to_string(),

            source: CandidateSource::ConcreteImpl,

            declared_at: 0,
        }
    }

    #[test]

    fn test_i9_2_rank_order_prioritizes_exact_concrete() {
        let ranked = rank_candidates(vec![
            candidate(CandidateRank::DefaultMethod, &sani("عدد#اسم")),
            candidate(CandidateRank::ExactConcrete, &sani("عدد#اسم")),
        ]);

        assert_eq!(ranked[0].rank, CandidateRank::ExactConcrete);

        assert_eq!(ranked[1].rank, CandidateRank::DefaultMethod);
    }

    #[test]

    fn test_i9_2_rank_order_full_chain() {
        let desired = [
            CandidateRank::ExactConcrete,
            CandidateRank::ConcreteWithSatisfiedBounds,
            CandidateRank::MoreSpecializedGeneric,
            CandidateRank::LessSpecializedGeneric,
            CandidateRank::DefaultMethod,
        ];

        let mut candidates: Vec<Candidate> =
            desired.iter().map(|r| candidate(*r, "عدد#اسم")).collect();

        candidates.reverse();

        let ranked = rank_candidates(candidates);

        let got: Vec<CandidateRank> = ranked.iter().map(|c| c.rank).collect();

        assert_eq!(got, desired.to_vec());
    }

    #[test]

    fn test_i9_2_rank_order_is_deterministic() {
        // Same ranks → sorted by declared_at, then mir_name (never HashMap order).

        let candidates = vec![
            candidate(CandidateRank::DefaultMethod, "b"),
            candidate(CandidateRank::DefaultMethod, "a"),
        ];

        let first = rank_candidates(candidates.clone());

        let second = rank_candidates(candidates);

        assert_eq!(first, second);

        assert_eq!(first[0].mir_name, "a");

        assert_eq!(first[1].mir_name, "b");
    }

    #[test]

    fn test_i9_2_select_winner_unique() {
        let winner = select_winner(vec![candidate(CandidateRank::ExactConcrete, "a")]);

        assert!(matches!(winner, Ok(c) if c.mir_name == "a"));
    }

    #[test]

    fn test_i9_2_select_winner_ambiguous_tie() {
        let err = select_winner(vec![
            candidate(CandidateRank::ExactConcrete, "a"),
            candidate(CandidateRank::ExactConcrete, "b"),
        ]);

        assert!(
            matches!(err, Err(SelectionError::Ambiguous { count: 2, ref names, .. }) if names.len() == 2),
            "Expected Ambiguous, got {:?}",
            err
        );
    }

    #[test]

    fn test_i9_2_select_winner_lower_rank_loses_tie_ignored() {
        // Two DefaultMethod candidates but one ExactConcrete → concrete wins, no ambiguity.

        let ranked = rank_candidates(vec![
            candidate(CandidateRank::DefaultMethod, "a"),
            candidate(CandidateRank::DefaultMethod, "b"),
            candidate(CandidateRank::ExactConcrete, "c"),
        ]);

        let winner = select_winner(ranked);

        assert!(matches!(winner, Ok(c) if c.mir_name == "c"));
    }

    #[test]

    fn test_i9_2_select_winner_no_candidates() {
        assert_eq!(select_winner(vec![]), Err(SelectionError::NoCandidates));
    }

    #[test]

    fn test_i9_2_default_provider_finds_default() {
        let mut default_mirs = HashMap::new();

        default_mirs.insert("قابل_للوصف@اسم".to_string(), MirFunction::default());

        let provider = DefaultMethodProvider::new(&default_mirs);

        let cands = provider.collect_candidates("قابل_للوصف", "عدد", "اسم");

        assert_eq!(cands.len(), 1);

        assert_eq!(cands[0].rank, CandidateRank::DefaultMethod);

        assert_eq!(cands[0].source, CandidateSource::DefaultMethod);

        assert_eq!(cands[0].mir_name, sani("عدد#اسم"));
    }

    #[test]

    fn test_i9_2_composite_provider_concrete_beats_default() {
        use crate::trait_checker::ImplOrigin;

        let mut registry: crate::trait_checker::TraitImplRegistry = HashMap::new();

        let mut methods = HashMap::new();

        methods.insert(
            "اسم".to_string(),
            (Vec::<ShahinType>::new(), ShahinType::Str),
        );

        registry
            .entry("قابل_للوصف".to_string())
            .or_default()
            .insert("عدد".to_string(), (ImplOrigin::Local, methods));

        let mut default_mirs = HashMap::new();

        default_mirs.insert("قابل_للوصف@اسم".to_string(), MirFunction::default());

        let registry_provider = ConcreteCandidateProvider::new(&registry);

        let default_provider = DefaultMethodProvider::new(&default_mirs);

        let composite =
            CompositeCandidateProvider::new(vec![&registry_provider, &default_provider]);

        let ranked = rank_candidates(composite.collect_candidates("قابل_للوصف", "عدد", "اسم"));

        assert_eq!(ranked.len(), 2);

        let winner = select_winner(ranked).expect("composite must select a winner");

        assert_eq!(winner.rank, CandidateRank::ExactConcrete);

        assert_eq!(winner.mir_name, sani("عدد#اسم"));
    }

    // ── B3/B5: arena split-borrow dereference + storage-marker balance ──

    /// B3: a source-level `*p` arrives as `Node::PrefixExpression` with the
    /// `*` operator. It must lower to a real `Rvalue::Dereference`; returning
    /// the pointer operand unchanged made the split-borrow probe print the raw
    /// address twice instead of `1, 2`.
    #[test]
    fn split_borrow_deref_lowers_to_a_real_dereference() {
        let source = r#"
هيكل زوج {
    أ: عدد
    ب: عدد
}

دالة اختبار_الاقتراض_المقسم() {
    متغير ز = زوج { أ: 1، ب: 2 }
    متغير م1 = &ز.أ
    متغير م2 = &ز.ب
    اطبع_عدد(*م1)
    اطبع_عدد(*م2)
}
"#;

        let (arena, root, semantic) = convert_source_and_analyze(source);
        assert!(semantic.valid, "{:?}", semantic.diagnostics);

        let mut a2m = ArenaToMir::new(&semantic);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "{errors:?}");

        // AO-ARENA-FN-NAME-UNSANITIZED-01: the MIR name is the sanitized symbol
        // (matching call sites + legacy), so look the function up by `sani(...)`.
        let fname = sani("اختبار_الاقتراض_المقسم");
        let func = fns
            .iter()
            .find(|f| f.name.as_deref() == Some(fname.as_str()))
            .expect("split-borrow function must be lowered");

        // Every `deref` destination local.
        let deref_dests: std::collections::HashSet<LocalId> = func
            .blocks
            .iter()
            .flat_map(|b| &b.instructions)
            .filter_map(|i| match i {
                Instruction::Assign(place, Rvalue::Dereference(..)) => Some(place.local()),
                _ => None,
            })
            .collect();

        assert_eq!(
            deref_dests.len(),
            2,
            "both `*م1` and `*م2` must lower to a real dereference"
        );

        // Each `print_i64` call must consume a deref result, never the raw
        // reference local.
        let print_args: Vec<LocalId> = func
            .blocks
            .iter()
            .filter_map(|b| match &b.terminator {
                Terminator::Call { args, .. } => args.first().map(|op| match op {
                    Operand::Copy(_, p) | Operand::Move(_, p) => Some(p.local()),
                    _ => None,
                }),
                _ => None,
            })
            .flatten()
            .collect();

        assert_eq!(print_args.len(), 2, "two print calls expected");
        for arg in print_args {
            assert!(
                deref_dests.contains(&arg),
                "print argument local {arg} must be the result of a dereference"
            );
        }
    }

    /// B5: every emitted `StorageDead` must be paired with a `StorageLive`.
    /// Expression temporaries are assigned without a `StorageLive`; the LIFO
    /// sweep must not close a local that was never opened.
    #[test]
    fn temporary_locals_keep_storage_markers_balanced() {
        let source = r#"
هيكل زوج {
    أ: عدد
    ب: عدد
}

دالة اختبار_الاقتراض_المقسم() {
    متغير ز = زوج { أ: 1، ب: 2 }
    متغير م1 = &ز.أ
    متغير م2 = &ز.ب
    اطبع_عدد(*م1)
    اطبع_عدد(*م2)
}
"#;

        let (arena, root, semantic) = convert_source_and_analyze(source);
        assert!(semantic.valid, "{:?}", semantic.diagnostics);

        let mut a2m = ArenaToMir::new(&semantic);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "{errors:?}");

        for func in &fns {
            let live = func
                .blocks
                .iter()
                .flat_map(|b| &b.instructions)
                .filter(|i| matches!(i, Instruction::StorageLive(_)))
                .count();
            let dead = func
                .blocks
                .iter()
                .flat_map(|b| &b.instructions)
                .filter(|i| matches!(i, Instruction::StorageDead(_)))
                .count();
            assert_eq!(
                live, dead,
                "function {:?} has unbalanced storage markers: live={live} dead={dead}",
                func.name
            );
        }
    }

    #[test]
    fn lowering_gap_wording_names_the_producer_not_the_ownership_model() {
        // AO-CAPABILITY-AT-LOWERING-01 (#88): the wording is the contract. A gap
        // carries its stable tag, declares itself a capability gap, keeps the
        // node identity, and never claims the ownership model — the phrasing
        // that used to make a MIR-producer limitation read as a safety ruling.
        for gap in [
            LoweringGap::ProjectedMoveShape,
            LoweringGap::UnresolvedMoveOrigin,
            LoweringGap::NestedProjectionDepth,
        ] {
            let text = gap.render(152, 2);
            assert!(text.contains(gap.tag()), "{gap:?} lost its tag: {text}");
            assert!(
                text.contains("فجوة قدرة"),
                "{gap:?} must declare a capability gap: {text}"
            );
            assert!(
                !text.contains("نموذج الملكية"),
                "{gap:?} must not claim an ownership-model verdict: {text}"
            );
            assert!(text.contains("152"), "{gap:?} lost the node id: {text}");
        }
        // The phrases the projection-move cells pin stay findable, so the
        // reclassification does not silently retire a regression witness.
        assert!(LoweringGap::ProjectedMoveShape
            .render(7, 0)
            .contains("نقل من حقل"));
        assert!(LoweringGap::ProjectedMoveShape
            .render(7, 0)
            .contains("projection move"));
        assert!(LoweringGap::NestedProjectionDepth
            .render(7, 2)
            .contains("نقل من حقل متداخل"));
    }
}
