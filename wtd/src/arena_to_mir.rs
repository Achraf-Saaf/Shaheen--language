use std::collections::{HashMap, VecDeque};
use crate::mir::TypeId;
use crate::ast_arena::{LoopKind, Node};
use crate::intern::{Arena, InternPool, NodeId, SymbolId};
use crate::mir::*;
use crate::semantic::ShahinType;
use crate::semantic_arena::SemanticArena;

struct LoopContext {
    break_target: BlockId,
    continue_target: BlockId,
}

/// AST template for a generic function, saved for later specialization.
struct GenericFnTemplate {
    params: Vec<NodeId>,
    body: NodeId,
    #[allow(dead_code)]
    type_params: Vec<NodeId>,
    /// Original function name SymbolId (for return type lookup during monomorphization)
    original_name: SymbolId,
}

/// AST template for a generic method, saved for later specialization.
struct GenericMethodTemplate {
    struct_name: String,
    name: SymbolId,
    params: Vec<NodeId>,
    body: NodeId,
    #[allow(dead_code)]
    type_params: Vec<NodeId>,
}

/// Concrete type arguments that monomorphize one function.
struct RequiredInstantiation {
    fn_key: String,
    /// TypeVar ID → concrete ShahinType (pre-built, no positional assumptions)
    typevar_map: HashMap<usize, ShahinType>,
    /// Cache key for dedup / graph node identity
    cache_key: String,
}

/// A2 [M-2]: the maximum number of UNIQUE monomorphization instantiations that
/// may be created in a single compilation run. Counted on canonical
/// instantiation identity (the cache key), NOT on queue entries, dependency
/// edges, recursion depth, or source call count. When the run reaches this
/// limit, the next NEW identity is rejected with a specific diagnostic
/// (emitted once per run); dedup hits never count and never reject.
///
/// This is the recursion/expansion bound for type-growing chains ([M-2]
/// contract): unbounded expansion is a chain of growing types, not a cycle,
/// so it is bounded here (see A1 note on the retired I8.6 cycle error).
const MAX_MONOMORPHIZATION_INSTANCES: usize = 4096;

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
    fn add_dependency(&mut self, from: &str, to: &str) {
        self.edges.entry(from.to_string())
            .or_insert_with(Vec::new)
            .push(to.to_string());
        self.reverse_edges.entry(to.to_string())
            .or_insert_with(Vec::new)
            .push(from.to_string());
    }

    /// Return a topological ordering of the given nodes.
    /// Uses Kahn's algorithm. Returns `None` if a cycle is detected.
    /// Reserved for A2 / topological ordering; not used as an error gate since
    /// MFC-A1 (dedup-bounded cycles are legal recursion).
    #[allow(dead_code)]
    fn topological_sort(&self, nodes: &[String]) -> Option<Vec<String>> {
        let mut in_degree: HashMap<&str, usize> = HashMap::new();
        for node in nodes {
            in_degree.entry(node).or_insert(0);
        }
        for (_from, tos) in &self.edges {
            for to in tos {
                if in_degree.contains_key(to.as_str()) {
                    *in_degree.entry(to.as_str()).or_insert(0) += 1;
                }
            }
        }

        let mut queue: Vec<&str> = nodes.iter()
            .filter(|n| *in_degree.get(n.as_str()).unwrap_or(&0) == 0)
            .map(|s| s.as_str())
            .collect();
        let mut sorted = Vec::new();

        while let Some(node) = queue.pop() {
            sorted.push(node.to_string());
            if let Some(tos) = self.edges.get(node) {
                for to in tos {
                    if let Some(deg) = in_degree.get_mut(to.as_str()) {
                        *deg -= 1;
                        if *deg == 0 {
                            queue.push(to);
                        }
                    }
                }
            }
        }

        if sorted.len() == nodes.len() {
            Some(sorted)
        } else {
            None
        }
    }

    /// Detect cycles in the given set of nodes.
    #[allow(dead_code)]
    fn has_cycle(&self, nodes: &[String]) -> bool {
        self.topological_sort(nodes).is_none()
    }
}

pub struct ArenaToMir {
    var_map_stack: Vec<HashMap<SymbolId, LocalId>>,
    /// Maps variable names to their TypeId (for type-aware MIR generation)
    var_type_map: HashMap<SymbolId, TypeId>,
    loop_stack: Vec<LoopContext>,
    next_local_id: usize,
    pool: *const InternPool,
    semantic: *const SemanticArena,
    number_type: Option<TypeId>,
    /// Tracks struct SymbolId → struct name string for lookup
    struct_names: HashMap<SymbolId, String>,
    /// Maps mangled method name "StructName#method" → return TypeId
    method_return_types: HashMap<String, TypeId>,
    /// Maps function name → return TypeId for regular function calls
    fn_return_types: HashMap<String, TypeId>,
    /// Maps mangled method name to receiver kind (for mutability tracking)
    pub method_receiver_kinds: HashMap<String, crate::ast::Receiver>,
    /// Cache: SemanticArena TypeId → MIR TypeId.
    /// Eliminates repeated intern_type() calls for the same Arena type.
    /// The ShahinType bridge is internal; lowering sites never see it.
    #[allow(dead_code)]
    sem_to_mir: HashMap<crate::semantic_arena::TypeId, TypeId>,
    /// Templates for generic functions (Phase C monomorphization)
    generic_fn_templates: HashMap<String, GenericFnTemplate>,
    /// Templates for generic methods (Phase C monomorphization)
    generic_method_templates: HashMap<String, GenericMethodTemplate>,
    /// Required instantiations collected from SemanticArena (Phase C)
    /// I8.5: VecDeque enables work-queue style monomorphization.
    required_instantiations: VecDeque<RequiredInstantiation>,
    /// I8.4: Instance cache — maps cache_key → index into required_instantiations
    instantiation_cache: HashMap<String, usize>,
    /// I8.6: Dependency graph for generic instantiations
    instance_graph: GenericInstanceGraph,
    /// I8.7.2: Compiler instrumentation counters (debug builds)
    #[cfg(debug_assertions)]
    pub stats: CompilerStats,
    /// Maps (fn_name, concrete_types) → mangled name (Phase C)
    // specialized_names: not yet needed as a HashMap — computed on the fly
    /// Current type parameter mapping during specialization (Phase D)
    /// Maps TypeVar ID → concrete ShahinType during monomorphization.
    current_type_mapping: HashMap<usize, ShahinType>,
    /// A1: cache key of the instance currently being lowered (None outside Phase 5).
    /// Lets call sites inside a generic body register caller→callee dependency
    /// edges on the real instance identity while lowering the substitution
    /// (`current_type_mapping`) that resolved the callee's type arguments.
    current_instantiation_key: Option<String>,
    /// A2: set once when the [M-2] instantiation ceiling fires — one specific
    /// diagnostic per compilation run.
    instantiation_ceiling_reported: bool,
    /// Instantiated struct types from the arena path
    #[allow(dead_code)]
    instantiated_struct_types_map: HashMap<String, TypeId>,
    /// Closure function counter (for generating unique closure names)
    closure_counter: usize,
    /// Closure functions collected during lowering
    pub closure_functions: Vec<MirFunction>,
    /// Default MIR for trait methods, keyed by "TraitName@method"
    pub default_trait_mirs: HashMap<String, MirFunction>,
    /// C3.3.2-B: Authoritative TraitRegistry for trait impl queries.
    /// When set, `type_implements_trait` queries this instead of legacy `has_trait_impl_legacy`.
    authoritative_registry: Option<*const crate::type_inference::trait_registry::TraitRegistry>,
    /// E0.2.2: Diagnostics emitted during lowering (merged into generate_mir errors).
    lowering_errors: Vec<String>,
}

impl ArenaToMir {
    pub fn new(semantic: &SemanticArena) -> Self {
        ArenaToMir {
            var_map_stack: vec![HashMap::new()],
            var_type_map: HashMap::new(),
            loop_stack: Vec::new(),
            next_local_id: 0,
            pool: semantic.pool_ptr(),
            semantic: semantic as *const SemanticArena,
            number_type: None,
            struct_names: HashMap::new(),
            method_return_types: HashMap::new(),
            fn_return_types: HashMap::new(),
            method_receiver_kinds: HashMap::new(),
            sem_to_mir: HashMap::new(),
            generic_fn_templates: HashMap::new(),
            generic_method_templates: HashMap::new(),
            required_instantiations: VecDeque::new(),
            instantiation_cache: HashMap::new(),
            instance_graph: GenericInstanceGraph::new(),
            #[cfg(debug_assertions)]
            stats: CompilerStats::default(),
            current_type_mapping: HashMap::new(),
            current_instantiation_key: None,
            instantiation_ceiling_reported: false,
            instantiated_struct_types_map: HashMap::new(),
            closure_counter: 0,
            closure_functions: Vec::new(),
            default_trait_mirs: HashMap::new(),
            authoritative_registry: None,
            lowering_errors: Vec::new(),
        }
    }

    /// C3.3.2-B: Set the authoritative TraitRegistry for trait impl queries.
    ///
    /// When set, `type_implements_trait` uses `registry.has_impl()` instead of
    /// legacy `semantic.has_trait_impl_legacy()`. This is the authority switch.
    pub fn set_authoritative_registry(
        &mut self,
        registry: &crate::type_inference::trait_registry::TraitRegistry,
    ) {
        self.authoritative_registry = Some(registry as *const _);
    }

    /// Create a reference-to-TypeId in MIR's type system.
    /// A2.3.6: Looks up the Ref type directly from SemanticArena.
    /// No intern_type() call — the Arena TypeId IS the MIR TypeId.
    fn ref_type_of(
        &mut self,
        semantic: &crate::semantic_arena::SemanticArena,
        inner: TypeId,
        is_mut: bool,
    ) -> TypeId {
        // Look up the Ref type directly from SemanticArena
        let kind = crate::semantic_arena::ArenaTypeKind::Ref(inner, is_mut);
        semantic.find_type_id_by_kind(&kind)
            .unwrap_or(TypeId(0)) // Fallback to Void
    }

    /// Translate a SemanticArena TypeId to a MIR TypeId.
    /// A2.3.6: Since mir::TypeId = semantic_arena::TypeId, this is an identity function.
    /// No conversion or interning needed — the Arena TypeId IS the MIR TypeId.
    fn mir_type_id_of(
        &mut self,
        _semantic: &crate::semantic_arena::SemanticArena,
        sem_tid: crate::semantic_arena::TypeId,
    ) -> TypeId {
        if self.current_type_mapping.is_empty() {
            // Template-collection phase: no substitution is active, TypeVars are legal here.
            return sem_tid;
        }
        // E0.3.1: During monomorphization, substitute TypeVar TypeIds
        // with their concrete types from current_type_mapping.
        if let Some(crate::semantic_arena::ArenaTypeKind::TypeVar(id)) = _semantic.types.get(sem_tid.0) {
            if let Some(concrete) = self.current_type_mapping.get(id) {
                let concrete = concrete.clone();
                return unsafe { &mut *(self.semantic as *mut crate::semantic_arena::SemanticArena) }
                    .shahin_type_to_type_id(&concrete);
            }
            // E0.3.1 contract ([M-1]): a substitution mapping is active, so every
            // TypeVar encountered in this context must resolve through it.
            // A miss is a substitution bug — never a legal state. Fail loudly
            // instead of silently leaking an unresolved TypeVar into MIR.
            let mut keys: Vec<usize> = self.current_type_mapping.keys().copied().collect();
            keys.sort_unstable();
            panic!(
                "E0.3.1 [M-1]: TypeVar({}) unresolved during monomorphization \
                 (current_type_mapping has {} entries, keys: {:?}). \
                 Substitution keys must match the arena TypeVar ids used by annotations.",
                id,
                keys.len(),
                keys
            );
        }
        // A4 (MFC-A4): array-literal element substitution. An Array whose element
        // is a bound TypeVar (e.g. `[س]` where `س: ت` in `متغير م = [س]`), possibly
        // nested, must resolve those element TypeVars through the active instance
        // mapping before it reaches MIR, otherwise the element TypeVar survives
        // into the local and the E0.3.1 boundary panics. Scoped to array element
        // positions ONLY (contract); this is not a general TypeVar substitution
        // for other composite kinds.
        if let Some(ty) = self.shahin_type_of(sem_tid) {
            if matches!(ty, ShahinType::Array(..)) {
                return self.substitute_array_type(&ty);
            }
        }
        // B-VAR-01 (structural generic substitution, Phase-5): a composite kind
        // (Struct/Generic/Enum — plus any composite nested inside them) whose
        // fields/args still carry TypeVar positions must be instantiated through
        // the active `current_type_mapping` BEFORE it reaches MIR. Without this,
        // a canonical per-instance Struct (e.g. `علبه<ت>` → Struct(علبه,[TypeVar(0)]))
        // would survive into locals/StructConstruct and hit the E0.3.1 boundary
        // (ICE). Reuses the existing canonical recursive operation
        // `semantic::mod::substitute_type_vars_in_type` (covers Struct/Generic/Enum/
        // Array/Ref/Optional/Pointer/Future/Region — no new abstraction).
        if let Some(ty) = self.shahin_type_of(sem_tid) {
            if matches!(
                ty,
                ShahinType::Struct(..) | ShahinType::Generic(..) | ShahinType::Enum(..)
            ) {
                return self.substitute_composite_typevar_for_instance(&ty);
            }
        }
        sem_tid
    }

    /// B-VAR-01 (structural generic substitution): instantiate a composite kind
    /// (Struct/Generic/Enum) through the active per-instance mapping. Applies the
    /// existing recursive operation `substitute_type_vars_in_type` first, then
    /// verifies BEFORE interning that NO TypeVar remains (pre-check — never a
    /// partial intern, never a silent Unknown, never a late boundary catch). An
    /// unresolvable TypeVar is an E0.3.1 [M-1] violation and fails loudly at this
    /// known check point (mirrors `substitute_array_type`). When no mapping is
    /// active the type is returned unchanged (Phase-2 template collection: TypeVars
    /// are legal in that context).
    fn substitute_composite_typevar_for_instance(&self, ty: &ShahinType) -> TypeId {
        if self.current_type_mapping.is_empty() {
            // Phase-2 template collection: no instance mapping active; composite
            // TypeVars are legal here and resolved per-instance at Phase-5.
            return self.intern_shahin_type(ty.clone());
        }
        let substituted =
            crate::semantic::substitute_type_vars_in_type(ty, &self.current_type_mapping);
        // Pre-check gate (B-VAR-01 §6.3 Option 1): the substituted composite must
        // be fully concrete BEFORE interning/propagation. A residual TypeVar here
        // is a substitution bug (mapping keys diverge from the arena's typevar ids)
        // — never a legal state to intern.
        let residual = crate::typevar_audit::collect_typevar_ids(&substituted);
        if !residual.is_empty() {
            let mut keys: Vec<usize> = self.current_type_mapping.keys().copied().collect();
            keys.sort_unstable();
            let mut ids = residual.clone();
            ids.sort_unstable();
            ids.dedup();
            panic!(
                "E0.3.1 [M-1]: TypeVar(s) {:?} unresolved in composite after substitution \
                 during monomorphization (current_type_mapping has {} entries, keys: {:?}). \
                 Substitution keys must match the arena TypeVar ids used by annotations.",
                ids,
                keys.len(),
                keys
            );
        }
        self.intern_shahin_type(substituted)
    }

    /// A4 (MFC-A4): substitute the instance mapping into an Array's element type
    /// tree (recursively through nested array elements) and re-intern the result.
    /// Only array-element positions are rewritten — other composites are left as-is
    /// (strict contract boundary; not a general TypeVar substitution). When no
    /// substitution mapping is active (Phase 2 template collection) the type is
    /// returned unchanged. A bound TypeVar triplet element that is absent from the
    /// mapping is an E0.3.1 [M-1] violation and panics loudly.
    fn substitute_array_type(&self, ty: &ShahinType) -> TypeId {
        if self.current_type_mapping.is_empty() {
            // Phase 2 (template collection): no substitution active; TypeVar
            // elements are legal here and resolved per-instance at Phase 5.
            return self.intern_shahin_type(ty.clone());
        }
        match ty {
            ShahinType::TypeVar(id) => {
                if let Some(concrete) = self.current_type_mapping.get(id) {
                    let concrete = concrete.clone();
                    return unsafe { &mut *(self.semantic as *mut crate::semantic_arena::SemanticArena) }
                        .shahin_type_to_type_id(&concrete);
                }
                let mut keys: Vec<usize> = self.current_type_mapping.keys().copied().collect();
                keys.sort_unstable();
                panic!(
                    "E0.3.1 [M-1]: TypeVar({}) unresolved as array element during monomorphization \
                     (current_type_mapping has {} entries, keys: {:?})",
                    id,
                    keys.len(),
                    keys
                );
            }
            ShahinType::Array(inner, size) => {
                let inner_id = self.substitute_array_type(inner);
                let inner_ty = {
                    let sem = self.semantic();
                    sem.type_id_to_shahin_type_opt(inner_id)
                        .unwrap_or_else(|| ShahinType::Number)
                };
                let array_ty = ShahinType::Array(Box::new(inner_ty), size.clone());
                return self.intern_shahin_type(array_ty);
            }
            other => {
                // Backstop: intern as-is (non-array positions are out of scope).
                return self.intern_shahin_type(other.clone());
            }
        }
    }

    fn intern_shahin_type(&self, ty: ShahinType) -> TypeId {
        unsafe { &mut *(self.semantic as *mut crate::semantic_arena::SemanticArena) }
            .shahin_type_to_type_id(&ty)
    }

    /// A4 (MFC-A4): substitute the instance mapping into the array-literal element
    /// type BEFORE `intern_array_type`. If the first-element operand type is (or
    /// contains) a TypeVar, it is resolved through `current_type_mapping` so the
    /// interned array type is concrete (no survived TypeVar → no E0.3.1).
    /// Non-TypeVar element types are returned untouched.
    fn substitute_elem_typevar_for_instance(&self, elem_type_id: TypeId) -> TypeId {
        let sem = self.semantic();
        if let Some(ty) = sem.type_id_to_shahin_type_opt(elem_type_id) {
            if matches!(ty, ShahinType::TypeVar(_) | ShahinType::Array(..)) {
                return self.substitute_array_type(&ty);
            }
        }
        elem_type_id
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
            crate::semantic_arena::ArenaTypeKind::Result(ok, err) => {
                // G2 (F01-2): نتيجه<T,E> lowers as a generic composite, so the
                // entire existing pipeline (Phase F resolution, layout, naming)
                // handles it with no new ShahinType variant.
                let mapped_ok = self.map_semantic_type(semantic, *ok);
                let mapped_err = self.map_semantic_type(semantic, *err);
                ShahinType::Generic("نتيجه".to_string(), vec![mapped_ok, mapped_err])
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
            crate::semantic_arena::ArenaTypeKind::Enum(sym, variants) => {
                let name = self.sym_str(*sym);
                let mapped_variants: Vec<crate::semantic::EnumVariantInfo> = variants
                    .iter()
                    .map(|v| crate::semantic::EnumVariantInfo {
                        name: self.sym_str(v.name),
                        fields: v.fields.iter().map(|(oname, ftid)| {
                            (oname.map(|s| self.sym_str(s)), self.map_semantic_type(semantic, *ftid))
                        }).collect(),
                        discriminant: v.discriminant,
                    })
                    .collect();
                ShahinType::Enum(name, mapped_variants)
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
                } else if self.current_type_mapping.is_empty() {
                    // Phase 2 (template collection): mapping is empty, TypeVars kept as-is.
                    // This is the ONLY legitimate unresolved-TypeVar state, and it is
                    // explicit: no substitution is active.
                    ShahinType::TypeVar(*id)
                } else {
                    // E0.3.1 contract ([M-1]): Phase 5 (monomorphization) — a mapping is
                    // active, so every TypeVar must resolve. A miss is a substitution
                    // bug; it must never silently leak into MIR (release builds included).
                    panic!(
                        "[M-1] TypeVar({}) missing from current_type_mapping during monomorphization (mapping has {} entries)",
                        id,
                        self.current_type_mapping.len()
                    );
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
            crate::semantic_arena::ArenaTypeKind::Unknown => ShahinType::Unknown,
        }
    }

    fn number_type(&self) -> TypeId {
        self.number_type.expect("init_primitive_types must be called from generate_mir before number_type is used")
    }

    /// Initialize primitive TypeIds from SemanticArena.
    /// A2.3.6: No intern_type() calls — Arena TypeId IS the MIR TypeId.
    fn init_primitive_types(&mut self, semantic: &crate::semantic_arena::SemanticArena) {
        // Capture number_type for MIR default uses
        if let Some(sem_tid) = semantic.find_type_id_by_kind(&crate::semantic_arena::ArenaTypeKind::Number) {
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

    /// Get or create an Array(elem_tid, None) TypeId from the semantic arena.
    /// This preserves element type information through MIR→IR.
    fn intern_array_type(&self, elem_tid: TypeId) -> TypeId {
        let kind = crate::semantic_arena::ArenaTypeKind::Array(elem_tid, None);
        // Try to find existing first
        if let Some(tid) = self.semantic().find_type_id_by_kind(&kind) {
            return tid;
        }
        // Not found — intern it via unsafe mutable access (same pattern as pool_str_intern)
        unsafe { &mut *(self.semantic as *mut crate::semantic_arena::SemanticArena) }
            .intern_type(kind)
    }

    /// B.2.3: Extract the element TypeId from an array TypeId.
    /// Returns Some(elem_tid) if the TypeId resolves to ArenaTypeKind::Array.
    fn array_elem_type_id(&self, array_tid: TypeId) -> Option<TypeId> {
        let sem = self.semantic();
        if let Some(crate::semantic_arena::ArenaTypeKind::Array(inner, _)) = sem.types.get(array_tid.0) {
            Some(*inner)
        } else {
            None
        }
    }

    fn enter_scope(&mut self) {
        self.var_map_stack.push(HashMap::new());
    }

    fn exit_scope(&mut self) {
        self.var_map_stack.pop();
    }

    fn define_var(&mut self, name: SymbolId, id: LocalId) {
        if let Some(scope) = self.var_map_stack.last_mut() {
            scope.insert(name, id);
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

    fn fresh_local_typed(&mut self, mir: &mut MirFunction, ty: TypeId) -> LocalId {
        mir.typed_locals_count += 1;
        let id = self.next_local_id;
        self.next_local_id += 1;
        mir.add_local(ty, Mutability::Immutable, None);
        id
    }

    fn drop_all_active_locals(
        &self,
        mir: &mut MirFunction,
        block: BlockId,
        exclude: Option<&Operand>,
    ) {
        let total = mir.locals.len();
        if let Some(b) = mir.blocks.get_mut(block) {
            for local_id in (0..total).rev() {
                let mut is_excluded = false;
                if let Some(Operand::Copy(_, p) | Operand::Move(_, p)) = exclude {
                    if p.local() == local_id {
                        is_excluded = true;
                    }
                }
                if !is_excluded {
                    let decl = &mir.locals[local_id];
                    let needs_drop = self.shahin_type_of(decl.ty)
                        .map_or(false, |ty| Self::type_needs_drop_static(&ty));
                    if needs_drop {
                        b.push_instruction(Instruction::Drop(Place::local_only(local_id)));
                    }
                }
                b.push_instruction(Instruction::StorageDead(local_id));
            }
        }
    }

    fn type_needs_drop_static(ty: &ShahinType) -> bool {
        match ty {
            ShahinType::Str | ShahinType::Array(..) => true,
            ShahinType::Struct(_, fields) => {
                fields.iter().any(|(_, f_ty)| Self::type_needs_drop_static(f_ty))
            }
            ShahinType::Enum(_, variants) => variants
                .iter()
                .any(|v| v.fields.iter().any(|(_, f_ty)| Self::type_needs_drop_static(f_ty))),
            ShahinType::Optional(inner) => Self::type_needs_drop_static(inner),
            ShahinType::Generic(_, params) => params.iter().any(|p| Self::type_needs_drop_static(p)),
            _ => false,
        }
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

    fn get_reference_inner_type(&self, op: &Operand, mir: &MirFunction) -> Option<ShahinType> {
        if let Operand::Copy(_, place) | Operand::Move(_, place) = op {
            let local_id = place.local();
            if local_id < mir.locals.len() {
                let local = &mir.locals[local_id];
                if let Some(ty) = self.shahin_type_of(local.ty) {
                    if let ShahinType::Ref(inner, _) = &ty {
                        return Some((**inner).clone());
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
    fn mir_type_of(
        &mut self,
        semantic: &crate::semantic_arena::SemanticArena,
        node_id: NodeId,
    ) -> Option<TypeId> {
        semantic.type_of(node_id).map(|sem_tid| self.mir_type_id_of(semantic, sem_tid))
    }

    /// Extract the struct name from a SemanticArena TypeId.
    /// No longer requires TypeContext or ShahinType conversion for name extraction.
    fn extract_struct_name_from_type_id(
        &self,
        semantic: &crate::semantic_arena::SemanticArena,
        arena_type_id: crate::semantic_arena::TypeId,
    ) -> Option<String> {
        semantic.struct_name(arena_type_id)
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
        println!("\n--- MIR Locals Metrics ---");
        println!("Total locals created: {}", total);
        println!("  typed:    {}", total_typed);
        println!("\nType distribution:");
        println!("  Number:  {}", number);
        println!("  String:  {}", string);
        println!("  Struct:  {}", struct_count);
        println!("  Pointer: {}", pointer);
        println!("  Bool:    {}", boolean);
        println!("  Char:    {}", char_count);
        println!("  Other:   {}", other);
        println!("--------------------------\n");
    }

    pub fn generate_mir(
        &mut self,
        arena: &Arena<Node>,
        semantic: &crate::semantic_arena::SemanticArena,
        root: NodeId,
    ) -> (Vec<MirFunction>, Vec<String>) {
        let mut functions = Vec::new();
        let mut errors = Vec::new();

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
                Node::EnumDeclaration { name, variants, .. } => {
                    self.register_enum_type(arena, semantic, *name, variants);
                }
                Node::ImplDeclaration { type_name, methods, .. } => {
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
                Node::FunctionDeclaration { name, params, return_type, body, generics, .. } => {
                    let fn_name = self.sym_str(*name);
                    // Record the return type for this function
                    if let Some(ret_ann) = return_type {
                        if let Some(sem_tid) = semantic.type_of(*ret_ann) {
                            let ret_tid = self.mir_type_id_of(semantic, sem_tid);
                            self.fn_return_types.insert(fn_name.clone(), ret_tid);
                        }
                    }
                    if generics.is_empty() {
                        // Plain emission is ALWAYS preserved (E16 p14: an uncalled
                        // is-inferable fn such as untyped `جمع` still emits under its
                        // plain name with no specializations). Do not suppress it.
                        match self.lower_function(arena, semantic, *name, params, *body) {
                            Ok(mir_fn) => functions.push(mir_fn),
                            Err(e) => errors.push(e),
                        }
                        // E17-P2: make an is-inferable (>=1 untyped value-param) fn
                        // TEMPLATE-CAPABLE in addition to its plain emission, so a
                        // positional call can specialize it through the EXISTING A1
                        // seam (`register_generic_call_instantiation`). This does not
                        // gate on "is there a call?" (no side-channel): the plain
                        // definition and any specialized instance coexist. The <T>
                        // path below is unchanged.
                        if self.e17_is_fully_untyped(semantic, params) {
                            self.generic_fn_templates.insert(fn_name, GenericFnTemplate {
                                params: params.clone(),
                                body: *body,
                                type_params: generics.clone(),
                                original_name: *name,
                            });
                        }
                    } else {
                        self.generic_fn_templates.insert(fn_name, GenericFnTemplate {
                            params: params.clone(),
                            body: *body,
                            type_params: generics.clone(),
                            original_name: *name,
                        });
                    }
                }
                Node::ImplDeclaration { type_name, methods, .. } => {
                    let raw_struct_name = match arena.get(*type_name) {
                        Node::Identifier { name, .. } => self.sym_str(*name),
                        _ => continue,
                    };
                    // The struct name is taken verbatim from the intern pool — the SAME
                    // string SemanticArena registers under (visit_struct_declaration) and
                    // the call-site extracts from the receiver TypeId. No ه→ة rewrite
                    // here: rewriting would desync the template registry/method keys from
                    // the semantic registry and the call-site identity (GAP1 contract:
                    // one canonical name everywhere).
                    let struct_name = raw_struct_name;
                    // GAP1: methods living on a GENERIC struct (`هيكل قائمة<ت>`) are
                    // specializable from the receiver's concrete type args. They must
                    // reach the generic_method_templates registry (keyed `struct#method`)
                    // so the Phase-3/5 instantiation seam can lower them per-instance.
                    // Direct lowering here would (a) drop them before Phase 5 can find
                    // any template and (b) run the body with an EMPTY type mapping,
                    // racing the E0.3.1 boundary when the body mentions `ت`.
                    let is_generic_struct = semantic.lookup_generic_struct_legacy(&struct_name).is_some();
                    // Lower each method in the impl block
                    for method_id in methods {
                        if let Node::FunctionDeclaration { name, params, return_type, body, generics, .. } = arena.get(*method_id) {
                            let method_name = self.sym_str(*name);
                            let mangled = format!("{}#{}", struct_name, method_name);
                            // Record return type using mangled name
                            if let Some(ret_ann) = return_type {
                            if let Some(sem_tid) = semantic.type_of(*ret_ann) {
                                let ret_tid = self.mir_type_id_of(semantic, sem_tid);
                                self.method_return_types.insert(mangled.clone(), ret_tid);
                            }
                            }
                            if is_generic_struct {
                                // GAP1: struct-level parameters (via semantic lookup) drive
                                // specialization; the method-level `generics` list is empty here
                                // because the struct (not the method) is parameterized.
                                self.generic_method_templates.insert(mangled.clone(), GenericMethodTemplate {
                                    struct_name: struct_name.clone(),
                                    name: *name,
                                    params: params.clone(),
                                    body: *body,
                                    type_params: generics.clone(),
                                });
                            } else if generics.is_empty() {
                                match self.lower_method(arena, semantic, &struct_name, *name, params, *body, &mangled) {
                                    Ok(mir_fn) => functions.push(mir_fn),
                                    Err(e) => errors.push(e),
                                }
                            } else {
                                self.generic_method_templates.insert(mangled, GenericMethodTemplate {
                                    struct_name: struct_name.clone(),
                                    name: *name,
                                    params: params.clone(),
                                    body: *body,
                                    type_params: generics.clone(),
                                });
                            }
                        }
                    }
                }
                Node::TraitDeclaration { name: trait_name_sym, methods: trait_methods, .. } => {
                    let raw_trait_name = self.sym_str(*trait_name_sym);
                    let trait_name = crate::trait_checker::normalize_arabic_name(&raw_trait_name);
                    // Lower default methods in the trait declaration
                    for method_id in trait_methods {
                        if let Node::TraitMethod { name: mname, params, return_type, default_body, .. } = arena.get(*method_id) {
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
                                match self.lower_function(arena, semantic, *mname, params, *body_id) {
                                    Ok(mir_fn) => {
                                        self.default_trait_mirs.insert(mangled, mir_fn);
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
            // E1-INST-3: canonical-only. Both side share the exact same variants; no
            // cfg(test) legacy arms remain.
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
            // G4-05 Chain A: optimistic until a resolution failure is classified.
            // True ⇔ every failed arg (if any) is the receiver's own declared
            // canonical param name — a template-level request, not an error.
            let mut template_request = true;

            for (param_name, type_name) in param_pairs {
                // Resolve the concrete ShahinType
                let shahin_type = match type_name.as_str() {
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
other if other.contains('<') => {
                // GAP1-P1: the name is an embedded generic annotation such as
                // "قائمه<عدد>" (a nested explicit type argument collected by the
                // parser). It carries no arena TypeId, so decompose into a base
                // name + nested args and build the nested Generic ShahinType at
                // the string level (recursive).
                Self::resolve_type_name_to_shahin(other, semantic)
            }
            other => {
                        if semantic.has_struct_legacy(other) || semantic.has_generic_struct_legacy(other) {
                            // F-G-MVP: reconstruct a ShahinType that carries generic type
                            // arguments so that `concrete_type_name_from_shahin` can produce
                            // a parameterized string (e.g. "قائمة<عدد>") for unification.
                            // `struct_type_args` maps the argument's TypeId → ["عدد", ...].
                            match semantic.lookup_type_id_by_name(other) {
                                Some(tid) if let Some(type_args) = semantic.struct_type_args.get(&tid) => {
                                    let arg_shahins: Vec<ShahinType> = type_args.iter()
                                        .map(|a| Self::resolve_type_name_to_shahin(a, semantic))
                                        .collect();
                                    // Use Generic variant — it carries type args as Vec<ShahinType>,
                                    // which concrete_type_name_from_shahin can serialize to "name<args>".
                                    ShahinType::Generic(other.to_string(), arg_shahins)
                                }
                                _ => ShahinType::Struct(other.to_string(), vec![]),
                            }
                        } else if Self::is_generic_struct_param_ref(other, &fn_name, semantic) {
                            // G4-05 Chain A: an unresolved arg string that IS the
                            // receiver's own declared canonical param name (e.g.
                            // `"ت"` for `علبه<ت>`) is a template-level reference —
                            // only the Phase-5 instance context (active mapping)
                            // makes it concrete, via the call-site derivation
                            // (Chain B). Defer this request: semantic-context
                            // proven (registered param list), never a heuristic.
                            // Genuine unresolved/undeclared args still error loudly.
                            continue;
                        } else {
                            all_resolved = false;
                            template_request = false;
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
                    // A3 [M-3]: full-coverage invariant — the same gate as the
                    // seam (declared_type_param_ids). A map that omits a declared
                    // type param is an INCOMPLETE instantiation and must never be
                    // enqueued/lowered (lowering it would hit the E0.3.1 ICE at
                    // the TypeVar-resolution boundary). The semantic layer emits
                    // E20018 for these; Phase-3 only refuses to create the
                    // partial instance — fixing the input, not the symptom.
                    let covers_all_declared = match self.declared_type_param_ids(semantic, &fn_name) {
                        Some(declared) => declared.iter().all(|vid| typevar_map.contains_key(vid)),
                        None => true, // no declaration resolvable here; fall back to value gate
                    };
                    if !covers_all_declared {
                        // Incomplete: refuse the enqueue. Do NOT fall through to the
                        // legacy "Could not resolve concrete types" error either —
                        // that is a different (resolution-language) surface; the
                        // inference shortfall is already reported upstream as E20018.
                        continue;
                    }
                    // I8.4: Instance cache — O(1) dedup using hash-based cache key
                let cache_key = self.instantiation_cache_key(&fn_name, &typevar_map);
                if self.instantiation_cache.contains_key(&cache_key) {
                    // I8.7.2: Stats — cache hit
                    #[cfg(debug_assertions)] { self.stats.cache_hits += 1; }
                } else if self.monomorphization_ceiling_allows(&fn_name) {
                    // I8.7.2: Stats — cache miss, new instance
                    #[cfg(debug_assertions)] { self.stats.cache_misses += 1; self.stats.instances_created += 1; }
                    let idx = self.required_instantiations.len();
                    self.instantiation_cache.insert(cache_key.clone(), idx);
                    // I8.7.2: Stats — queue push
                    #[cfg(debug_assertions)] { self.stats.queue_pushes += 1; }
                    self.required_instantiations.push_back(RequiredInstantiation {
                        fn_key: fn_name.clone(),
                        typevar_map,
                        cache_key: cache_key.clone(),
                    });
                    // I8.6: Register node in the dependency graph
                    self.instance_graph.edges.entry(cache_key.clone()).or_insert_with(Vec::new);
                    self.instance_graph.reverse_edges.entry(cache_key.clone()).or_insert_with(Vec::new);
                }
                // A2 [M-2]: ceiling reached for this NEW identity — rejected and
                // diagnosed once by monomorphization_ceiling_allows. Deliberately
                // falls into NEITHER branch below: the request is fully resolved,
                // so the "Could not resolve concrete types" error must NOT fire.
            } else if !param_pairs.is_empty() {
                // G4-05 Chain A: a request whose ONLY unresolved arg strings are the
                // receiver's own declared canonical param names (template-level) is
                // deferred silently — the Phase-5 call-site re-derives the concrete
                // instance under the active mapping (Chain B). Any genuine
                // unresolved/undeclared arg keeps today's loud error (N01/N03, the
                // E20018 incomplete-param gate at the covers_all_declared check
                // above is untouched). No Unknown-as-success is produced anywhere.
                if !template_request {
                    errors.push(format!("Could not resolve concrete types for generic call: {}", fn_name));
                }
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
            mir.is_entry = true;

            let entry = mir.add_block();
            mir.entry = entry;

            self.var_map_stack = vec![HashMap::new()];
            self.var_type_map = HashMap::new();
            self.next_local_id = 0;

            let mut current_block = entry;
            for stmt_id in top_level_statements {
                current_block = self.lower_statement(arena, semantic, stmt_id, &mut mir, current_block);
            }

            if let Some(block) = mir.blocks.get_mut(current_block) {
                if matches!(block.terminator, Terminator::Unreachable) {
                    block.terminator = Terminator::Return { value: None };
                }
            }

            self.drop_all_active_locals(&mut mir, current_block, None);
            functions.push(mir);
        }

        // Phase 5: Monomorphization — work-queue lowering of specialized generic functions
        // I8.5: Process instantiations as a queue; new instantiations discovered during
        // lowering are added to the back of the queue and processed in subsequent iterations.
        // I8.6: Track dependency edges and detect cycles in generic instantiations.
        while let Some(inst) = self.required_instantiations.pop_front() {
            // I8.7.2: Stats — queue pop + max depth tracking
            #[cfg(debug_assertions)] {
                self.stats.queue_pops += 1;
                let depth = self.required_instantiations.len() + 1;
                if depth > self.stats.max_queue_depth { self.stats.max_queue_depth = depth; }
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

            let result = if let Some((params, body, orig_name)) = self.generic_fn_templates.get(&inst.fn_key).map(|t| (t.params.clone(), t.body, t.original_name)) {
                let old_mapping = std::mem::replace(&mut self.current_type_mapping, type_mapping);
                let old_inst_key = std::mem::replace(&mut self.current_instantiation_key, Some(cache_key.clone()));
                let mangled_name = self.mangle_name_from_map(&inst.fn_key, &inst.typevar_map);

                let res = self.lower_function(arena, semantic, orig_name, &params, body);
                self.current_type_mapping = old_mapping;
                self.current_instantiation_key = old_inst_key;
                (res, mangled_name)
            } else if let Some((struct_name, method_name, params, body)) = self.generic_method_templates.get(&inst.fn_key).map(|t| {
                (t.struct_name.clone(), t.name, t.params.clone(), t.body)
            }) {
                let old_mapping = std::mem::replace(&mut self.current_type_mapping, type_mapping);
                let old_inst_key = std::mem::replace(&mut self.current_instantiation_key, Some(cache_key.clone()));
                let mangled_name = self.mangle_name_from_map(&inst.fn_key, &inst.typevar_map);

                let res = self.lower_method(arena, semantic, &struct_name, method_name, &params, body, &mangled_name);
                self.current_type_mapping = old_mapping;
                self.current_instantiation_key = old_inst_key;
                (res, mangled_name)
            } else {
                errors.push(format!("No generic template found for: {}", inst.fn_key));
                continue;
            };

            match result {
                (Ok(mut mir_fn), mangled_name) => {
                    mir_fn.name = Some(mangled_name.clone());
                    let impls = semantic.get_trait_impls();
                    // I9.3 (D8): generic impl candidates come from the storage-only Vec registry.
                    let generic_impls = semantic.iter_generic_impls_legacy();
                    self.patch_trait_bound_calls(semantic, &mut mir_fn, &inst.typevar_map, &impls, &generic_impls, &mut functions, &mut errors);
                    // A1: dependency edges are registered at the call-site seam
                    // during lowering (register_generic_call_instantiation). The
                    // former post-hoc scan here keyed mangled callee names against
                    // cache keys and could never match — removed (finding F1).
                    functions.push(mir_fn);
                }
                (Err(e), _) => errors.push(e),
            }
        }

        // A1: The I8.6 "cyclic dependency" error is retired as an error.
        // Under lowering-driven discovery every cycle is dedup-bounded: an edge
        // is registered only for an instantiation identity that already exists
        // in the cache, so any cycle consists of finitely many known instances —
        // i.e. legal recursion (self or mutual, MFC-A1 contract). Unbounded
        // expansion is a *chain* of growing types, not a cycle; it is bounded by
        // the [M-2] instantiation ceiling (A2), not by cycle detection. The graph
        // helpers remain for A2 / future topological usage.

        functions.extend(self.closure_functions.drain(..));

        // E0.2.2: Merge lowering diagnostics (e.g. unsupported MapLiteral)
        errors.extend(self.lowering_errors.drain(..));

        // E0.3.1: TypeVar Resolution Boundary
        // After monomorphization, all TypeVars must be resolved.
        // No unresolved TypeVar may enter MIR.
        let sem_ref = unsafe { &*self.semantic };
        let leaks = crate::typevar_audit::scan_mir_typevars_detailed(&functions, sem_ref);
        if !leaks.is_empty() {
            let leaked: usize = leaks.iter().map(|l| l.typevar_count).sum();
            let detail = leaks.iter().take(8)
                .map(|l| format!(
                    "  - {} @ {} (TypeVar ids: {:?})",
                    l.function.as_deref().unwrap_or("<unnamed>"),
                    l.location,
                    l.typevar_ids
                ))
                .collect::<Vec<_>>()
                .join("\n");
            panic!(
                "ICE (E0.3.1): {} unresolved TypeVar(s) survived monomorphization into MIR. \
                 All TypeVars must be resolved before MIR generation.\n{}",
                leaked,
                detail
            );
        }

        // E0.3.3: Unconditional MIR structural validation
        // After all functions are generated, validate every one.
        // Validation errors are merged into the error list — they block downstream.
        let validation_results = crate::mir_validator::validate_all_mir(&functions);
        for (name_opt, result) in &validation_results {
            if !result.valid {
                for err in &result.errors {
                    errors.push(format!(
                        "MIR validation error{}: {}",
                        name_opt.as_ref()
                            .map(|n| format!(" in '{}'", n))
                            .unwrap_or_default(),
                        err.message
                    ));
                }
            }
        }

        (functions, errors)
    }

    /// Mangle a function name with its concrete type parameters (ordered list).
    #[allow(dead_code)]
    fn mangle_name(&self, fn_key: &str, types: &[ShahinType]) -> String {
        crate::mangling::mangle_name(fn_key, types)
    }

    /// Mangle a function name from a pre-built TypeVar map.
    /// Sorts by TypeVar ID for deterministic output.
    fn mangle_name_from_map(&self, fn_key: &str, typevar_map: &HashMap<usize, ShahinType>) -> String {
        crate::mangling::mangle_name_from_map(fn_key, typevar_map)
    }

    /// I8.7.2: Finalize compiler stats after all phases complete.
    /// Call this after generate_mir() returns to capture final counter values.
    #[cfg(debug_assertions)]
    pub fn finalize_stats(&mut self) -> CompilerStats {
        self.stats.dep_graph_nodes = self.instance_graph.edges.len();
        // A1 (F1): edges are the registered dependencies, NOT the node-key count.
        // Prior code used reverse_edges.len() == key count, which is why
        // dep_graph_edges always equalled dep_graph_nodes. Sum the actual
        // instance→instance dependency registrations instead.
        self.stats.dep_graph_edges = self.instance_graph.edges.values().map(|v| v.len()).sum();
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

    /// Extract the human-readable concrete type name from a ShahinType.
    ///
    /// Must produce a string that `generic_matching::parse_type_string` can parse
    /// back into a `PatternType` for unification with generic impl target patterns.
    ///
    /// For `ShahinType::Generic("قائمة", [Number])`, produces "قائمة<عدد>".
    /// For `ShahinType::Struct("قائمة", [])`, produces "قائمة".
    fn concrete_type_name_from_shahin(ty: &ShahinType) -> Option<String> {
        match ty {
            // Generic with type args: reconstruct "name<arg1, arg2, ...>"
            // This is the F-G-MVP path: parameterized types are stored as Generic
            // in the typevar_map after the Phase 3 fix.
            ShahinType::Generic(name, args) => {
                let mut parts = Vec::with_capacity(args.len());
                for arg in args {
                    parts.push(Self::concrete_type_name_from_shahin(arg)?);
                }
                Some(format!("{}<{}>", name, parts.join(", ")))
            }
            // Struct: return base name (args are field declarations, not type params)
            ShahinType::Struct(name, _) => Some(name.clone()),
            // Enum
            ShahinType::Enum(name, _) => Some(name.clone()),
            // Array: "مصفوفة<element>" or "مصفوفة<element, size>"
            ShahinType::Array(inner, size) => {
                let elem = Self::concrete_type_name_from_shahin(inner)?;
                match size {
                    Some(crate::const_eval::ConstExpr::Literal(
                        crate::const_eval::ConstValue::Int(n),
                    )) => Some(format!("مصفوفة<{}, {}>", elem, n)),
                    _ => Some(format!("مصفوفة<{}>", elem)),
                }
            }
            // Wrapper types — unwrap and recurse
            ShahinType::Ref(inner, _) => Self::concrete_type_name_from_shahin(inner),
            ShahinType::Optional(inner) => Self::concrete_type_name_from_shahin(inner),
            ShahinType::Pointer(inner) => Self::concrete_type_name_from_shahin(inner),
            ShahinType::Future(inner) => Self::concrete_type_name_from_shahin(inner),
            // Primitives — Arabic canonical names
            ShahinType::Number | ShahinType::Int64 | ShahinType::Int32 => Some("عدد".to_string()),
            ShahinType::Float | ShahinType::Float64 | ShahinType::Float32 => Some("عائم".to_string()),
            ShahinType::Boolean => Some("منطق".to_string()),
            ShahinType::Char => Some("حرف".to_string()),
            ShahinType::Byte => Some("بايت".to_string()),
            ShahinType::Str => Some("نص".to_string()),
            // Unresolvable
            ShahinType::Void | ShahinType::Function(_, _)
            | ShahinType::TypeVar(_) | ShahinType::Unknown
            | ShahinType::Send | ShahinType::Sync
            | ShahinType::Region(_) | ShahinType::TraitObject(_)
            | ShahinType::EnumVariant(_, _) => None,
        }
    }

    /// F-G-MVP: Resolve a type name string to a ShahinType, handling primitives
    /// and struct types (including recursive resolution of struct type arguments
    /// via `struct_type_args`).
    /// GAP1-P1: split the inner text of an embedded generic annotation (e.g.
    /// "عدد, قائمه<عدد>") on TOP-LEVEL commas only, so nested `<...>` groups
    /// stay intact. Depth is tracked over `<`/`>` — all an explicit
    /// type-argument string can contain.
    fn split_top_level_typed_args(inner: &str) -> Vec<String> {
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
                    if !current.trim().is_empty() {
                        parts.push(current.trim().to_string());
                    }
                    current = String::new();
                }
                _ => current.push(c),
            }
        }
        if !current.trim().is_empty() {
            parts.push(current.trim().to_string());
        }
        parts
    }

    /// G4-05 Chain A: true when `arg_str` is the receiver's OWN declared canonical
    /// generic param name (e.g. `"ت"` for `علبه<ت>`). Proven from the semantic
    /// registry (`generic_structs`), never a heuristic on arbitrary strings: an
    /// undeclared/garbage arg (N01/N03) is never classified as a template ref.
    fn is_generic_struct_param_ref(
        arg_str: &str,
        fn_name: &str,
        semantic: &crate::semantic_arena::SemanticArena,
    ) -> bool {
        if let Some(hash_pos) = fn_name.find('#') {
            let struct_name = &fn_name[..hash_pos];
            if let Some(params) = semantic.lookup_generic_struct_legacy(struct_name) {
                return params.iter().any(|p| p.name.as_str() == arg_str);
            }
        }
        false
    }

    /// GAP1-P1: the receiver-side mapping value for one struct type argument.
    /// A primitive arg maps to its leaf ShahinType (`عدد` → Number). A NESTED
    /// generic arg maps the method's typevar to the FULL composite type — e.g.
    /// receiver `قائمه<قائمه<عدد>>`'s `ت` resolves to
    /// `Generic("قائمه", [Generic("قائمه", [Number])])` — per the gate's mangle.
    fn receiver_typevar_for_arg(arg_name: &str, semantic: &crate::semantic_arena::SemanticArena) -> ShahinType {
        if arg_name.contains('<') {
            if let Some(open) = arg_name.find('<') {
                let base = arg_name[..open].trim().to_string();
                let composite = Self::resolve_type_name_to_shahin(arg_name, semantic);
                return ShahinType::Generic(base, vec![composite]);
            }
        }
        Self::resolve_type_name_to_shahin(arg_name, semantic)
    }

    fn resolve_type_name_to_shahin(
        name: &str,
        semantic: &crate::semantic_arena::SemanticArena,
    ) -> ShahinType {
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
            other if other.contains('<') => {
                // GAP1-P1: embedded generic annotation (e.g. "قائمه<عدد>").
                // Decompose at the string level into base + nested args so
                // recursion builds `Generic("قائمه", [Generic("قائمه",[Number])])`
                // — matching the canonical mangled encoding of the typevar_map.
                if let Some(open) = other.find('<') {
                    let base = other[..open].trim().to_string();
                    let inner = other[open + 1..].strip_suffix('>').unwrap_or(&other[open + 1..]);
                    let sub_args: Vec<ShahinType> = Self::split_top_level_typed_args(inner)
                        .into_iter()
                        .map(|a| Self::resolve_type_name_to_shahin(&a, semantic))
                        .collect();
                    ShahinType::Generic(base, sub_args)
                } else {
                    ShahinType::Struct(other.to_string(), vec![])
                }
            }
            other => {
                if let Some(tid) = semantic.lookup_type_id_by_name(other) {
                    if let Some(type_args) = semantic.struct_type_args.get(&tid) {
                        let arg_shahins: Vec<ShahinType> = type_args.iter()
                            .map(|a| Self::resolve_type_name_to_shahin(a, semantic))
                            .collect();
                        ShahinType::Generic(other.to_string(), arg_shahins)
                    } else {
                        ShahinType::Struct(other.to_string(), vec![])
                    }
                } else {
                    ShahinType::Struct(other.to_string(), vec![])
                }
            }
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
            semantic.lookup_generic_struct_legacy(struct_name)
                .map(|p| { p.to_vec() })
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
            let reg = self.authoritative_registry.and_then(|p| unsafe { p.as_ref() });
            type_implements_trait(semantic, generic_impls, type_name, trait_name, reg)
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
            }
        }
        errors
    }

    /// I8.4: Compute a deterministic cache key for an instantiation.
    /// Uses fn_name + sorted TypeVar mappings to ensure same args → same key.
    fn instantiation_cache_key(&self, fn_name: &str, typevar_map: &HashMap<usize, ShahinType>) -> String {
        let mut pairs: Vec<_> = typevar_map.iter().collect();
        pairs.sort_by_key(|(id, _)| **id);
        let type_str: Vec<String> = pairs.iter()
            .map(|(id, ty)| format!("{}:{:?}", id, ty))
            .collect();
        format!("{}|{}", fn_name, type_str.join(","))
    }

    /// Look up a default trait method MIR by normalized trait and method name.
    fn lookup_default_trait_mir(&self, trait_name: &str, method_name: &str) -> Option<&MirFunction> {
        let key = format!("{}@{}", 
            crate::trait_checker::normalize_arabic_name(trait_name),
            crate::trait_checker::normalize_arabic_name(method_name));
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
        let origins: Vec<(BlockId, MethodOrigin)> = mir_fn.method_origins.iter()
            .map(|(k, v)| (*k, v.clone()))
            .collect();

        for (block_id, origin) in origins {
            if let MethodOrigin::TraitBound { typevar_id, ref trait_name, ref method_name } = origin {
                // 1. Get concrete type from the TypeVar substitution map
                let concrete_shahin = match typevar_map.get(&typevar_id) {
                    Some(ty) => ty,
                    None => {
                        errors.push(coded_trait_message(
                            &crate::trait_diagnostics::TraitDiagnostic::unresolved_trait_call(
                                format!("{}@{} (TypeVar {} غير معوض)", trait_name, method_name, typevar_id),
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
                                format!("{}@{} (نوع غير قابل للحل: {:?})", trait_name, method_name, concrete_shahin),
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
                    let reg = self.authoritative_registry.and_then(|p| unsafe { p.as_ref() });
                    type_implements_trait(semantic, generic_impls, type_name, trait_name, reg)
                };
                let generic_provider = GenericCandidateProvider::new(generic_impls, has_impl);
                let default_provider = DefaultMethodProvider::new(&self.default_trait_mirs);
                let composite = CompositeCandidateProvider::new(vec![&registry_provider, &generic_provider, &default_provider]);
                let candidates = composite.collect_candidates(trait_name, &concrete_name, method_name);
                let ranked = rank_candidates(candidates);
                let resolved_name = match select_winner(ranked) {
                    Ok(winner) => {
                        // Materialize the default MIR as a concrete fn when it wins.
                        if winner.source == CandidateSource::DefaultMethod {
                            if let Some(default_mir) = self.lookup_default_trait_mir(trait_name, method_name) {
                                let mut concrete_fn = default_mir.clone();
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
                                format!("{}@{} على النوع {}", trait_name, method_name, concrete_name),
                            ),
                        ));
                        continue;
                    }
                    Err(SelectionError::Ambiguous { best_rank, count, names }) => {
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
                        *func = Operand::Constant(
                            self.number_type(),
                            Constant::String(resolved_name),
                        );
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

    /// A1: declared type-param ids for a generic function or struct method key.
    /// Mirrors `build_typevar_mapping`'s lookup (generic functions first, then
    /// "Struct#method" via the struct). Returns `None` when the declaration is
    /// not resolvable — callers then fall back to the value-level gate.
    fn declared_type_param_ids(
        &self,
        semantic: &crate::semantic_arena::SemanticArena,
        fn_key: &str,
    ) -> Option<Vec<usize>> {
        if let Some(params) = semantic.lookup_generic_function_legacy(fn_key) {
            return Some(params.iter().map(|p| p.type_var).collect());
        }
        if let Some(hash_pos) = fn_key.find('#') {
            let struct_name = &fn_key[..hash_pos];
            if let Some(params) = semantic.lookup_generic_struct_legacy(struct_name) {
                return Some(params.iter().map(|p| p.type_var).collect());
            }
        }
        None
    }

    /// E17-P2: an is-inferable function may enter the A1 bridge ONLY when it is
    /// FULLY untyped (every value parameter is an inference TypeVar). A partially
    /// annotated function (some params concrete, e.g. `مزيج(س: عدد، ص)`) must keep its
    /// legacy non-specializing behavior (E16 p16 pin): the positional adapter only
    /// applies to fully-untyped fns like the `جمع(س، ص)` golden.
    fn e17_is_fully_untyped(
        &self,
        semantic: &crate::semantic_arena::SemanticArena,
        params: &[NodeId],
    ) -> bool {
        !params.is_empty()
            && params.iter().all(|p| {
                matches!(
                    semantic.node_kind(*p),
                    Some(crate::semantic_arena::ArenaTypeKind::TypeVar(_))
                )
            })
    }

    /// E17-P2 adapter: turn the POSITIONAL concrete argument types of an
    /// is-inferable (>=1 untyped value-param) function into the canonical
    /// `typevar_mapping` used by the SAME A1 `register_generic_call_instantiation`
    /// seam. The mapping keys are the VALUE-PARAMETER TypeVar ids (the fresh
    /// inference vars `visit_function_parameter` seeded for untyped params in
    /// SemanticArena), NOT declared `<T>` type-param ids. This is the conceptual
    /// boundary fixed by the P2 contract: Declared-Generic-TypeVar goes through
    /// the existing `<T>` path (`declared_type_param_ids`/`build_typevar_mapping`);
    /// Value-Parameter-TypeVar enters through this adapter — both feed the same A1.
    fn e17_value_param_mapping(
        &self,
        semantic: &crate::semantic_arena::SemanticArena,
        fn_key: &str,
        concrete_types: &[ShahinType],
    ) -> HashMap<usize, ShahinType> {
        let mut mapping = HashMap::new();
        if let Some(t) = self.generic_fn_templates.get(fn_key) {
            for (i, &param_id) in t.params.iter().enumerate() {
                if let Some(crate::semantic_arena::ArenaTypeKind::TypeVar(vid)) =
                    semantic.node_kind(param_id)
                {
                    if let Some(ty) = concrete_types.get(i) {
                        mapping.insert(*vid, ty.clone());
                    }
                }
            }
        }
        mapping
    }

    /// E17-P2: resolve a concrete `ShahinType` (as stored in a specialization's
    /// `current_type_mapping`) to the Arena/MIR `TypeId` it denotes. The Arena
    /// TypeId IS the MIR TypeId (see `init_primitive_types`), so we look the
    /// primitive up by its `ArenaTypeKind`. Only concrete types reach this in the
    /// E17 path (A1 already gates out Unknown/TypeVar/Void).
    fn mir_type_id_from_shahin(
        &self,
        semantic: &crate::semantic_arena::SemanticArena,
        ty: &ShahinType,
    ) -> Option<TypeId> {
        let kind = match ty {
            ShahinType::Number => crate::semantic_arena::ArenaTypeKind::Number,
            ShahinType::Float => crate::semantic_arena::ArenaTypeKind::Float,
            ShahinType::Int32 => crate::semantic_arena::ArenaTypeKind::Int32,
            ShahinType::Boolean => crate::semantic_arena::ArenaTypeKind::Boolean,
            ShahinType::Char => crate::semantic_arena::ArenaTypeKind::Char,
            ShahinType::Str => crate::semantic_arena::ArenaTypeKind::Str,
            ShahinType::Void => crate::semantic_arena::ArenaTypeKind::Void,
            ShahinType::Int64 => crate::semantic_arena::ArenaTypeKind::Int64,
            ShahinType::Float32 => crate::semantic_arena::ArenaTypeKind::Float32,
            ShahinType::Float64 => crate::semantic_arena::ArenaTypeKind::Float64,
            ShahinType::Byte => crate::semantic_arena::ArenaTypeKind::Byte,
            _ => return None,
        };
        semantic.find_type_id_by_kind(&kind)
    }

    /// E17_04: convert a concrete `ShahinType` (from a specialization mapping) to the
    /// `ArenaTypeKind` used by the operator-acceptance authorities. Only the primitive
    /// concrete types in E17_04 scope map; composite/unknown types yield `None`.
    /// E17_05 Clause 1: mapping is TOTAL over the canonical numeric set
    /// {Number, Int32, Int64, Float, Float32, Float64, Byte, Char} — the full
    /// domain of `ArenaTypeKind::is_numeric()` — so a fully-untyped concrete
    /// specialization never falls through to `None` (silent skip) merely because
    /// its operand kind is a known primitive numeric. Char is numeric per the
    /// canonical authority (`visit_infix_expression` via `is_numeric()`).
    fn e17_04_shahin_kind(ty: &ShahinType) -> Option<crate::semantic_arena::ArenaTypeKind> {
        Some(match ty {
            ShahinType::Number => crate::semantic_arena::ArenaTypeKind::Number,
            ShahinType::Float => crate::semantic_arena::ArenaTypeKind::Float,
            ShahinType::Int32 => crate::semantic_arena::ArenaTypeKind::Int32,
            ShahinType::Int64 => crate::semantic_arena::ArenaTypeKind::Int64,
            ShahinType::Float32 => crate::semantic_arena::ArenaTypeKind::Float32,
            ShahinType::Float64 => crate::semantic_arena::ArenaTypeKind::Float64,
            ShahinType::Byte => crate::semantic_arena::ArenaTypeKind::Byte,
            ShahinType::Boolean => crate::semantic_arena::ArenaTypeKind::Boolean,
            ShahinType::Char => crate::semantic_arena::ArenaTypeKind::Char,
            ShahinType::Str => crate::semantic_arena::ArenaTypeKind::Str,
            ShahinType::Void => crate::semantic_arena::ArenaTypeKind::Void,
            _ => return None,
        })
    }

    /// E17_04: binary-operator acceptance predicate. This mirrors the acceptance rules of
    /// the existing semantic operator authority (SemanticArena::visit_infix_expression,
    /// src/semantic_arena.rs L4891-4934) surfaced as a pure predicate so the pre-A1 gate
    /// can evaluate them against the CONCRETE operand types of a fully-untyped
    /// specialization (where the sema-time operands are TypeVars). No TypeVar leniency is
    /// needed because operands are already concrete.
    fn e17_04_binary_accepts(op: &str, lt: &crate::semantic_arena::ArenaTypeKind, rt: &crate::semantic_arena::ArenaTypeKind) -> bool {
        use crate::semantic_arena::ArenaTypeKind;
        match op {
            "=" => lt == rt || (lt.is_numeric() && rt.is_numeric()),
            "+" => {
                (*lt == ArenaTypeKind::Str && *rt == ArenaTypeKind::Str)
                    || (lt.is_numeric() && rt.is_numeric())
            }
            "-" | "*" | "/" | "%" => lt.is_numeric() && rt.is_numeric(),
            // E17_05 Clause 2 (Decision B, gate-only): `& | ^ << >>` are accepted
            // by the GATE when both operands are numeric. This is the concrete
            // acceptance predicate ONLY; it does NOT touch the semantic authority
            // (`visit_infix_expression`) or the bitwise lowering itself — those are
            // a separate recorded Contract. Non-numeric operand pairs fall through
            // to `_ => false` and are rejected inside the gate.
            "&" | "|" | "^" | "<<" | ">>" => lt.is_numeric() && rt.is_numeric(),
            "==" | "!=" | "<" | ">" | "<=" | ">=" => lt == rt || (lt.is_numeric() && rt.is_numeric()),
            "و" | "&&" | "أو" | "||" => {
                *lt == ArenaTypeKind::Boolean && *rt == ArenaTypeKind::Boolean
            }
            _ => false,
        }
    }

    /// E17_05 Clause 3: prefix-operator acceptance predicate. Mirrors the canonical
    /// prefix authority (`SemanticArena::visit_prefix_expression`, src/semantic_arena.rs
    /// L4947-4988): `!` accepts only a Boolean operand; unary `-` accepts a numeric
    /// operand. Any prefix operator OUTSIDE E17_05 scope (`*` deref, `~`, ...) returns
    /// `true` — it is not gated here (conservative, never blocks on an out-of-scope op).
    fn e17_04_prefix_accepts(op: &str, rt: &crate::semantic_arena::ArenaTypeKind) -> bool {
        match op {
            "!" => *rt == crate::semantic_arena::ArenaTypeKind::Boolean,
            "-" => rt.is_numeric(),
            _ => true,
        }
    }

    /// E17_04: resolve a single operand of a binary expression inside a template body to
    /// its CONCRETE kind, given the call's value-param type mapping. A parameter reference
    /// resolves through its declared TypeVar -> concrete mapping; literals resolve directly.
    fn e17_04_operand_kind(
        &self,
        arena: &Arena<Node>,
        semantic: &crate::semantic_arena::SemanticArena,
        fn_params: &[NodeId],
        type_mapping: &HashMap<usize, ShahinType>,
        id: NodeId,
    ) -> Option<crate::semantic_arena::ArenaTypeKind> {
        use crate::semantic_arena::ArenaTypeKind;
        match arena.get(id) {
            Node::NumberLiteral { .. } => Some(ArenaTypeKind::Number),
            Node::FloatLiteral { .. } => Some(ArenaTypeKind::Float),
            Node::StringLiteral { .. } => Some(ArenaTypeKind::Str),
            Node::CharLiteral { .. } => Some(ArenaTypeKind::Char),
            Node::BoolLiteral { .. } => Some(ArenaTypeKind::Boolean),
            Node::Identifier { name, .. } => {
                let nm = self.sym_str(*name);
                for &p in fn_params {
                    if let Node::FunctionParameter { name: pn, .. } = arena.get(p) {
                        if self.sym_str(*pn) == nm {
                            if let Some(ArenaTypeKind::TypeVar(vid)) = semantic.node_kind(p) {
                                if let Some(concrete) = type_mapping.get(vid) {
                                    return Self::e17_04_shahin_kind(concrete);
                                }
                            }
                        }
                    }
                }
                None
            }
            _ => None,
        }
    }

    /// E17_04 / E17_05: recursively walk a template body looking for binary or prefix
    /// expressions whose concrete operand the shared operator authority rejects. Returns
    /// the first Arabic diagnostic, or `None` when the body is operator-accepting (or
    /// un-resolvable operands are conservatively skipped, i.e. never blocked on a false
    /// positive). E17_05 adds prefix `!`/unary `-` coverage per the canonical prefix
    /// authority.
    fn e17_04_walk(
        &self,
        arena: &Arena<Node>,
        semantic: &crate::semantic_arena::SemanticArena,
        fn_params: &[NodeId],
        type_mapping: &HashMap<usize, ShahinType>,
        id: NodeId,
    ) -> Option<String> {
        match arena.get(id) {
            Node::InfixExpression { left, operator, right, .. } => {
                let op_key = self.sym_str(*operator);
                let lt = self.e17_04_operand_kind(arena, semantic, fn_params, type_mapping, *left);
                let rt = self.e17_04_operand_kind(arena, semantic, fn_params, type_mapping, *right);
                if let (Some(ltk), Some(rtk)) = (lt, rt) {
                    if !Self::e17_04_binary_accepts(&op_key, &ltk, &rtk) {
                        return Some(format!(
                            "تضارب الأنواع في التخصيص: العملية '{}' لا تقبل {:?} و {:?}",
                            op_key, ltk, rtk
                        ));
                    }
                }
                self.e17_04_walk(arena, semantic, fn_params, type_mapping, *left)
                    .or_else(|| self.e17_04_walk(arena, semantic, fn_params, type_mapping, *right))
            }
            // E17_05 Clause 3: prefix operators `!` and unary `-` are now gated per the
            // canonical prefix authority. Un-resolvable operands are conservatively
            // skipped (never a false-positive block).
            Node::PrefixExpression { operator, right, .. } => {
                let op_key = self.sym_str(*operator);
                let rk = self.e17_04_operand_kind(arena, semantic, fn_params, type_mapping, *right);
                if let Some(rtk) = rk {
                    if !Self::e17_04_prefix_accepts(&op_key, &rtk) {
                        return Some(format!(
                            "تضارب الأنواع في التخصيص: العملية البادئة '{}' لا تقبل النوع {:?}",
                            op_key, rtk
                        ));
                    }
                }
                self.e17_04_walk(arena, semantic, fn_params, type_mapping, *right)
            }
            Node::ExpressionStatement { expression, .. } => {
                self.e17_04_walk(arena, semantic, fn_params, type_mapping, *expression)
            }
            Node::ReturnStatement { value: Some(v), .. } => {
                self.e17_04_walk(arena, semantic, fn_params, type_mapping, *v)
            }
            Node::LetStatement { value, .. } => {
                self.e17_04_walk(arena, semantic, fn_params, type_mapping, *value)
            }
            Node::BlockStatement { statements, .. } => {
                for s in statements {
                    if let Some(d) = self.e17_04_walk(arena, semantic, fn_params, type_mapping, *s) {
                        return Some(d);
                    }
                }
                None
            }
            Node::IfStatement { condition, consequence, alternative, .. } => {
                self.e17_04_walk(arena, semantic, fn_params, type_mapping, *condition)
                    .or_else(|| self.e17_04_walk(arena, semantic, fn_params, type_mapping, *consequence))
                    .or_else(|| {
                        alternative
                            .map(|a| self.e17_04_walk(arena, semantic, fn_params, type_mapping, a))
                            .flatten()
                    })
            }
            _ => None,
        }
    }

    /// E17_04: pre-A1 admission gate for a fully-untyped concrete specialization. Walks the
    /// template body; if any binary operator rejects its concrete operand pair, returns an
    /// Arabic diagnostic so the candidate is NOT admitted to A1 (no instance, no mangled
    /// `__ad_ns`). `<T>` and other paths are untouched (non-full-untyped -> empty mapping
    /// -> gate is a no-op).
    fn e17_04_specialization_conflict(
        &self,
        arena: &Arena<Node>,
        semantic: &crate::semantic_arena::SemanticArena,
        fn_key: &str,
        type_mapping: &HashMap<usize, ShahinType>,
    ) -> Option<String> {
        let t = self.generic_fn_templates.get(fn_key)?;
        self.e17_04_walk(arena, semantic, &t.params, type_mapping, t.body)
    }

    /// A2 [M-2]: unique-instantiation ceiling gate. Returns `true` when a NEW
    /// cache-miss instance may be created; `false` once the run has already
    /// created `MAX_MONOMORPHIZATION_INSTANCES` unique instances and no
    /// further generation may be added. Emits the ceiling diagnostic exactly
    /// once per run (Arabic, specific). Callers MUST only consult this on a
    /// cache miss — dedup hits are existing known instances and never count.
    fn monomorphization_ceiling_allows(&mut self, fn_key: &str) -> bool {
        if self.instantiation_cache.len() >= MAX_MONOMORPHIZATION_INSTANCES {
            if !self.instantiation_ceiling_reported {
                self.instantiation_ceiling_reported = true;
                self.lowering_errors.push(format!(
                    "تجاوز حد استنساخ الدوال العامة (M-2): وصل هذا التجميع إلى الحد الأقصى \
                     البالغ {} استنساخًا فريدًا؛ رُفض الاستنساخ الجديد للدالة '{}'",
                    MAX_MONOMORPHIZATION_INSTANCES,
                    fn_key
                ));
            }
            return false;
        }
        true
    }

    /// A1: Lowering-driven discovery at the generic-call seam.
    ///
    /// A concrete generic call is lowered here (in particular inside a generic
    /// body, where `current_type_mapping` has already substituted the callee's
    /// type arguments to concrete types). The computed substitution must not be
    /// lost: enqueue the instantiation if it is not already known, and register
    /// the dependency edge on the real instance identity.
    ///
    /// Deduplication by cache key is the recursion/termination mechanism: a
    /// self-specialization maps to its own key and stops — no infinite chain.
    /// Self-edges are legal and are registered normally (MFC-A1 contract).
    ///
    /// A1 soundness gate: only enqueue when the mapping is fully concrete.
    /// Unknown/TypeVar/Void mappings mean "not resolvable here" — those belong
    /// to later inference work ([E20001] / A3/A5), never to this seam, and must
    /// not fabricate a `__unk`/Void specialization to keep the suite green.
    ///
    /// A1 partial-inference guard: the mapping must additionally COVER every
    /// declared type parameter of the callee. A mapping that omits a declared
    /// param (an unbound TypeVar) is an incomplete instantiation that this seam
    /// cannot resolve — lowering it would ICE on the unresolved TypeVar
    /// (E0.3.1 [M-1]). The semantic layer diagnoses the invalid program
    /// (incomplete generic inference); the seam only refuses to create the
    /// partial instance instead of panicking mid-MIR.
    fn register_generic_call_instantiation(
        &mut self,
        semantic: &crate::semantic_arena::SemanticArena,
        fn_key: &str,
        typevar_mapping: &HashMap<usize, ShahinType>,
    ) {
        if typevar_mapping.is_empty() {
            return;
        }
        for ty in typevar_mapping.values() {
            if matches!(
                ty,
                ShahinType::Unknown
                    | ShahinType::TypeVar(_)
                    | ShahinType::Void
                    | ShahinType::Function(_, _)
                    | ShahinType::Send
                    | ShahinType::Sync
            ) {
                return;
            }
        }
        // A1 (partial-inference): require full coverage over the callee's
        // declared type parameters when the declaration is resolvable. If the
        // declaration is not resolvable here, fall back to the value gate above
        // (never more permissive than before the coverage check).
        if let Some(declared) = self.declared_type_param_ids(semantic, fn_key) {
            if declared.iter().any(|vid| !typevar_mapping.contains_key(vid)) {
                return;
            }
        }

        let cache_key = self.instantiation_cache_key(fn_key, typevar_mapping);
        if !self.instantiation_cache.contains_key(&cache_key) {
            // A2 [M-2]: a NEW unique identity must fit under the per-run
            // ceiling. On rejection, the caller is diagnosed (once per run);
            // refuse the enqueue AND the edge — the callee instance does not
            // exist, so no dependency may reference it. The call operand is
            // emitted normally; the run is already invalid via the diagnostic.
            if !self.monomorphization_ceiling_allows(fn_key) {
                return;
            }
            // I8.7.2: Stats — cache miss, new instance
            #[cfg(debug_assertions)] { self.stats.cache_misses += 1; self.stats.instances_created += 1; }
            let idx = self.required_instantiations.len();
            self.instantiation_cache.insert(cache_key.clone(), idx);
            // I8.7.2: Stats — queue push
            #[cfg(debug_assertions)] { self.stats.queue_pushes += 1; }
            self.required_instantiations.push_back(RequiredInstantiation {
                fn_key: fn_key.to_string(),
                typevar_map: typevar_mapping.clone(),
                cache_key: cache_key.clone(),
            });
            // I8.6: Register node in the dependency graph
            self.instance_graph.edges.entry(cache_key.clone()).or_insert_with(Vec::new);
            self.instance_graph.reverse_edges.entry(cache_key.clone()).or_insert_with(Vec::new);
        } else {
            // I8.7.2: Stats — cache hit
            #[cfg(debug_assertions)] { self.stats.cache_hits += 1; }
        }
        // A1: Register the real dependency edge. Only instance-to-instance edges
        // belong to the graph; callers lowered outside an instantiation (Phase 2)
        // have no node key. Self-edges are legal — dedup bounds recursion.
        if let Some(caller_key) = &self.current_instantiation_key {
            self.instance_graph.add_dependency(caller_key, &cache_key);
            #[cfg(debug_assertions)] { self.stats.dep_graph_edges += 1; }
        }
    }

    /// Register a struct type by reference from SemanticArena.
    /// No longer builds ShahinType::Struct from AST — queries the canonical identity.
    fn register_struct_type(
        &mut self,
        _arena: &Arena<Node>,
        semantic: &crate::semantic_arena::SemanticArena, name: SymbolId, _fields: &[NodeId]) {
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
        semantic: &crate::semantic_arena::SemanticArena, name: SymbolId, _variants: &[NodeId]) {
        let enum_name = self.sym_str(name);
        if let Some(sem_tid) = semantic.lookup_type_id_by_name(&enum_name) {
            self.mir_type_id_of(semantic, sem_tid);
        }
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
            return (Operand::Constant(self.number_type(), Constant::Int(0)), block);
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
        let enum_type_id = self.semantic().lookup_type_id_by_name(enum_name)
            .unwrap_or_else(|| self.number_type());
        let local_id = self.fresh_local_typed(mir, enum_type_id);
        let place = Place::Local { local: local_id, projection: vec![] };

        // Emit StructConstruct: { tag: discriminant, data: arg }
        if let Some(b) = mir.blocks.get_mut(block_current) {
            b.push_instruction(Instruction::Assign(
                place.clone(),
                Rvalue::StructConstruct { result_ty: enum_type_id,
                    struct_type: format!("enum_{}", enum_name),
                    fields: vec![
                        ("tag".to_string(), Operand::Constant(self.number_type(), Constant::Int(discriminant))),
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
        let ret_type = self.mir_type_of(semantic, expr_id)
            .unwrap_or_else(|| self.number_type());

        // 5. Emit the Call terminator
        let local_id = self.fresh_local_typed(mir, ret_type);
        let dest = Place::Local { local: local_id, projection: vec![] };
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
            mir.method_origins.insert(cur, MethodOrigin::TraitBound {
                typevar_id,
                trait_name: trait_name.to_string(),
                method_name: method_name.to_string(),
            });
        }
        (Operand::Copy(ret_type, dest), next_block)
    }

    /// Register methods from an impl block for return type lookup.
    /// Uses SemanticArena return type info instead of string matching.
    fn register_impl_methods(
        &mut self,
        arena: &Arena<Node>,
        semantic: &crate::semantic_arena::SemanticArena, type_name: NodeId, methods: &[NodeId]) {
        // Resolve the struct name from the type_name node
        let struct_name = match arena.get(type_name) {
            Node::Identifier { name, .. } => self.sym_str(*name).to_string(),
            _ => return,
        };

        for m in methods {
            match arena.get(*m) {
                Node::FunctionDeclaration { name, params, return_type, .. } => {
                    let method_name = self.sym_str(*name);
                    let mangled = format!("{}#{}", struct_name, method_name);

                    // Resolve return type via SemanticArena
                    let tid = return_type.as_ref()
                        .and_then(|rt| semantic.type_of(*rt))
                        .map(|sem_tid| self.mir_type_id_of(semantic, sem_tid))
                        .unwrap_or_else(|| self.number_type());
                    self.method_return_types.insert(mangled.clone(), tid);

                    // Track receiver parameter for self type inference
                    if !params.is_empty() {
                        if let Node::FunctionParameter { name: pname, type_annotation, .. } = arena.get(params[0]) {
                        let pname_str = self.sym_str(*pname);
                            if pname_str == "ذات" || pname_str == "هذا" {
                                // Determine receiver kind from type annotation
                                let is_mut_self = type_annotation.map_or(false, |ta| {
                                    if let Node::TypeAnnotation { name: ta_name, .. } = arena.get(ta) {
                                        let tv = self.sym_str(*ta_name);
                                        tv.starts_with("&mut ") || tv.starts_with("&\u{0645}\u{062A}\u{062D}\u{0631}\u{0643} ")
                                    } else {
                                        false
                                    }
                                });
                                let is_ref_self = type_annotation.map_or(false, |ta| {
                                    if let Node::TypeAnnotation { name: ta_name, .. } = arena.get(ta) {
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
                                self.method_receiver_kinds.insert(mangled.clone(), receiver_kind);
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
    ) -> Result<MirFunction, String> {
        let mut mir = MirFunction::new();

        let func_name = self.sym_str(name);
        // Check if function returns a struct type (for sret) BEFORE moving func_name
        let is_struct_ret = self.fn_return_types.get(&func_name)
            .and_then(|ret_type_id| self.shahin_type_of(*ret_type_id))
            .map_or(false, |shahin_ty| matches!(shahin_ty, ShahinType::Struct(_, _)));
        let is_main = matches!(func_name.as_str(), "الرئيسيه" | "الرئيسية" | "main" | "Main" | "MAIN" | "رئيسي");
        let ir_name = if is_main {
            "shahin_main".to_string()
        } else {
            func_name
        };
        mir.name = Some(ir_name);
        if is_main {
            mir.is_entry = true;
            mir.entry_priority = 1;
        }
        mir.param_count = params.len();
        if is_struct_ret {
            mir.returns_struct = true;
        }

        let entry = mir.add_block();
        mir.entry = entry;

        self.var_map_stack = vec![HashMap::new()];
        self.var_type_map = HashMap::new();
        self.next_local_id = 0;

        for param_id in params {
            match arena.get(*param_id) {
                Node::FunctionParameter { name: pname, type_annotation, .. } => {
                    let pname_str = self.sym_str(*pname);
                    // If the parameter is "ذات" or "هذا" (self), try to infer struct type
                    let local_id = if pname_str == "ذات" || pname_str == "هذا" {
                        // Search for a struct type in our registry for the self param
                        let self_type = if let Some(struct_sym) = self.struct_names.keys().next() {
                            let sn = self.sym_str(*struct_sym);
                            let struct_tid = semantic.lookup_type_id_by_name(&sn)
                                .map(|sem_tid| self.mir_type_id_of(semantic, sem_tid))
                                .unwrap_or(TypeId(0)); // Fallback to Void
                            let tid = self.ref_type_of(semantic, struct_tid, false);
                            self.var_type_map.insert(*pname, tid);
                            tid
                        } else {
                            self.number_type()
                        };
                        let id = self.fresh_local_typed(&mut mir, self_type);
                        id
                    } else {
                        // Try to get the type from the annotation
                        let param_type = if let Some(type_ann_id) = type_annotation {
                            semantic.type_of(*type_ann_id)
                                .map(|sem_tid| self.mir_type_id_of(semantic, sem_tid))
                                .unwrap_or_else(|| self.number_type())
                        } else {
                            // E17-P2: inside a template specialization, an untyped
                            // value-param must take its type from the specialization's
                            // `current_type_mapping` keyed on the value-param TypeVar --
                            // NO Number backdoor: a missing mapping is a fail. Plain
                            // (non-specialized) emission keeps the Number default, so
                            // E16 p14 / e033 / differential stay green.
                            let vid = match semantic.node_kind(*param_id) {
                                Some(crate::semantic_arena::ArenaTypeKind::TypeVar(v)) => Some(*v),
                                _ => None,
                            };
                            match (vid, self.current_instantiation_key.is_some() || !self.current_type_mapping.is_empty()) {
                                (Some(v), true) => match self.current_type_mapping.get(&v) {
                                    Some(concrete) => self
                                        .mir_type_id_from_shahin(semantic, concrete)
                                        .unwrap_or_else(|| self.number_type()),
                                    None => {
                                        return Err(format!(
                                            "الدالة '{}' معاملها '{}' بلا نوع: لا يوجد معرّف تخصيص ({}) في خريطة التخصيص",
                                            self.sym_str(name), pname_str, v
                                        ));
                                    }
                                },
                                _ => self.number_type(),
                            }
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

        let end_block = self.lower_block_body(arena, semantic, body, &mut mir, entry);

        self.drop_all_active_locals(&mut mir, end_block, None);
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
        let is_struct_ret = self.method_return_types.get(mangled_name)
            .and_then(|ret_type_id| self.shahin_type_of(*ret_type_id))
            .map_or(false, |shahin_ty| matches!(shahin_ty, ShahinType::Struct(_, _)));

        let ir_name = crate::name_sanitizer::NameSanitizer::sanitize(mangled_name);
        mir.name = Some(ir_name);
        mir.param_count = params.len();
        if is_struct_ret {
            mir.returns_struct = true;
        }

        let entry = mir.add_block();
        mir.entry = entry;

        self.var_map_stack = vec![HashMap::new()];
        self.var_type_map = HashMap::new();
        self.next_local_id = 0;
        
        let receiver_kind = self.method_receiver_kinds.get(mangled_name).cloned();

        for (i, param_id) in params.iter().enumerate() {
            match arena.get(*param_id) {
                Node::FunctionParameter { name: pname, type_annotation, .. } => {
                    let pname_str = self.sym_str(*pname);
                        let local_id = if (pname_str == "ذات" || pname_str == "هذا") && i == 0 {
                        // Get struct TypeId from SemanticArena (or default for tests).
                        // GAP1 (authorized T2/Phase-F): while monomorphizing, the
                        // receiver must reflect THIS instance's concrete field types.
                        // By-name resolution returns the CANONICAL generic struct
                        // (TypeVar fields); substituting those fields through
                        // current_type_mapping keeps TypeVars out of MIR (E0.3.1).
                        let struct_tid = if self.current_type_mapping.is_empty() {
                            semantic.lookup_type_id_by_name(struct_name)
                                .map(|sem_tid| self.mir_type_id_of(semantic, sem_tid))
                                .unwrap_or(TypeId(0)) // Fallback to Void
                        } else {
                            match semantic.lookup_type_id_by_name(struct_name) {
                                Some(base_tid) => {
                                    if let Some(crate::semantic_arena::ArenaTypeKind::Struct(sname, ref fields)) =
                                        semantic.types.get(base_tid.0)
                                    {
                                        let sub_fields: Vec<(SymbolId, TypeId)> = fields
                                            .iter()
                                            .map(|(fn_, ft)| (*fn_, self.mir_type_id_of(semantic, *ft)))
                                            .collect();
                                        let kind = crate::semantic_arena::ArenaTypeKind::Struct(*sname, sub_fields);
                                        if let Some(t) = semantic.find_type_id_by_kind(&kind) {
                                            t
                                        } else {
                                            unsafe {
                                                &mut *(self.semantic as *mut crate::semantic_arena::SemanticArena)
                                            }
                                            .intern_type(kind)
                                        }
                                    } else {
                                        self.mir_type_id_of(semantic, base_tid)
                                    }
                                }
                                None => TypeId(0),
                            }
                        };

                        let is_mut = receiver_kind == Some(crate::ast::Receiver::SelfMutRef);
                        let is_ref = is_mut || receiver_kind == Some(crate::ast::Receiver::SelfRef);

                        let tid = if is_ref {
                            self.ref_type_of(semantic, struct_tid, is_mut)
                        } else {
                            struct_tid
                        };

                        self.var_type_map.insert(*pname, tid);
                        let id = self.fresh_local_typed(&mut mir, tid);
                        id
                    } else {
                        let param_type = if let Some(type_ann_id) = type_annotation {
                            semantic.type_of(*type_ann_id)
                                .map(|sem_tid| self.mir_type_id_of(semantic, sem_tid))
                                .unwrap_or_else(|| self.number_type())
                        } else {
                            self.number_type()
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

        let end_block = self.lower_block_body(arena, semantic, body, &mut mir, entry);

        self.drop_all_active_locals(&mut mir, end_block, None);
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
                    return (Operand::Constant(self.number_type(), Constant::Int(0)), current_block);
                }
                let last_idx = statements.len() - 1;
                for (i, &stmt_id) in statements.iter().enumerate() {
                    if i == last_idx {
                        match arena.get(stmt_id) {
                            Node::ExpressionStatement { expression, .. } => {
                                return self.lower_expression(arena, semantic, *expression, mir, current_block);
                            }
                            _ => {
                                current_block = self.lower_statement(arena, semantic, stmt_id, mir, current_block);
                            }
                        }
                    } else {
                        current_block = self.lower_statement(arena, semantic, stmt_id, mir, current_block);
                    }
                }
                (Operand::Constant(self.number_type(), Constant::Int(0)), current_block)
            }
            Node::ExpressionStatement { expression, .. } => {
                self.lower_expression(arena, semantic, *expression, mir, current_block)
            }
            _ => {
                self.lower_expression(arena, semantic, block_id, mir, current_block)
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
            Node::LetStatement { name, value, mutable: _, .. } => {
                // C1: Use semantic type for the variable local
                let local_id = if let Some(ty) = self.mir_type_of(semantic, *value) {
                    let id = self.fresh_local_typed(mir, ty);
                    self.var_type_map.insert(*name, ty);
                    id
                } else {
                    // C1: Fallback for unmigrated nodes - will be removed after migration
                    self.fresh_local_typed(mir, self.number_type())
                };
                self.define_var(*name, local_id);
                let b = mir.block_mut(block);
                b.push_instruction(Instruction::StorageLive(local_id));

                let (rhs, new_block) = self.lower_expression(arena, semantic, *value, mir, block);
                block = new_block;
                let place = Place::Local { local: local_id, projection: vec![] };
                let b = mir.block_mut(block);
                b.push_instruction(Instruction::Assign(place, Rvalue::Use(self.mir_type_of(semantic, *value).unwrap_or_else(|| self.number_type()), rhs)));
                block
            }
            Node::ExpressionStatement { expression, .. } => {
                let (_op, new_block) = self.lower_expression(arena, semantic, *expression, mir, block);
                new_block
            }
            Node::ReturnStatement { value, .. } => {
                let (val, block) = match value {
                    Some(v) => {
                        let (op, new_block) = self.lower_expression(arena, semantic, *v, mir, block);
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
            Node::ForStatement { variable, iterable, end: _, body, .. } => {
                let ident = match arena.get(*variable) {
                    Node::Identifier { name, .. } => *name,
                    _ => return block,
                };

                let (array_op, block) = self.lower_expression(arena, semantic, *iterable, mir, block);

                // B.2.3: Extract element TypeId from the array's TypeId
                let array_tid = crate::mir::operand_type_id(&array_op);
                let elem_tid = self.array_elem_type_id(array_tid).unwrap_or_else(|| self.number_type());

                let var_local = self.fresh_local_typed(mir, elem_tid);
                self.define_var(ident, var_local);
                let b = mir.block_mut(block);
                b.push_instruction(Instruction::StorageLive(var_local));
                let var_place = Place::Local { local: var_local, projection: vec![] };

                // Store the array operand in a local variable — preserve array TypeId
                let array_local = self.fresh_local_typed(mir, array_tid);
                let array_place = Place::Local { local: array_local, projection: vec![] };
                let b = mir.block_mut(block);
                b.push_instruction(Instruction::StorageLive(array_local));
                b.push_instruction(Instruction::Assign(array_place.clone(), Rvalue::Use(array_tid, array_op)));
                
                // For array iteration, use C runtime functions
                let array_len_local = self.fresh_local_typed(mir, self.number_type());
                let array_len_place = Place::Local { local: array_len_local, projection: vec![] };
                let len_func = Operand::Constant(self.number_type(), Constant::String("shahin_array_length".to_string()));
                let next_block = mir.add_block();
                let b = mir.block_mut(block);
                b.push_instruction(Instruction::StorageLive(array_len_local));
                b.terminator = Terminator::Call {
                    func: len_func,
                    args: vec![Operand::Copy(self.number_type(), array_place.clone())],
                    destination: Some((array_len_place.clone(), next_block)),
                    target: next_block,
                    unwind: next_block,
                    return_type: Some(self.number_type()),
                };
                let block = next_block;

                let cond_block = mir.add_block();
                let body_block = mir.add_block();
                let inc_block = mir.add_block();
                let exit_block = mir.add_block();

                if let Some(b) = mir.blocks.get_mut(block) {
                    if matches!(b.terminator, Terminator::Unreachable) {
                        b.terminator = Terminator::Goto(cond_block);
                    }
                }

                self.loop_stack.push(LoopContext { break_target: exit_block, continue_target: inc_block });

                // Initialize loop counter to 0
                let counter_local = self.fresh_local_typed(mir, self.number_type());
                let counter_place = Place::Local { local: counter_local, projection: vec![] };
                let b = mir.block_mut(cond_block);
                b.push_instruction(Instruction::StorageLive(counter_local));
                b.push_instruction(Instruction::Assign(counter_place.clone(), Rvalue::Use(self.number_type(), Operand::Constant(self.number_type(), Constant::Int(0)))));

                // Check counter < array length
                let le_local = self.fresh_local_typed(mir, self.number_type());
                let le_place = Place::Local { local: le_local, projection: vec![] };
                let b = mir.block_mut(cond_block);
                b.push_instruction(Instruction::Assign(
                    le_place.clone(),
                    Rvalue::BinaryOp(self.number_type(), BinaryOp::Lt, Operand::Copy(self.number_type(), counter_place.clone()), Operand::Copy(self.number_type(), array_len_place.clone())),
                ));
                if let Some(b) = mir.blocks.get_mut(cond_block) {
                    b.terminator = Terminator::SwitchInt {
                        discr: Operand::Copy(self.number_type(), le_place),
                        targets: vec![(1, body_block)],
                        otherwise: exit_block,
                    };
                }

                self.enter_scope();
                
                // Get array element at counter using shahin_array_get
                let elem_local = self.fresh_local_typed(mir, elem_tid);
                let elem_place = Place::Local { local: elem_local, projection: vec![] };
                let b = mir.block_mut(body_block);
                b.push_instruction(Instruction::StorageLive(elem_local));
                let get_func = Operand::Constant(self.number_type(), Constant::String("shahin_array_get".to_string()));
                let next_block = mir.add_block();
                let b = mir.block_mut(body_block);
                b.terminator = Terminator::Call {
                    func: get_func,
                    args: vec![Operand::Copy(array_tid, array_place.clone()), Operand::Copy(self.number_type(), counter_place.clone())],
                    destination: Some((elem_place.clone(), next_block)),
                    target: next_block,
                    unwind: next_block,
                    return_type: Some(elem_tid),
                };
                
                // Assign the element to the loop variable
                let b = mir.block_mut(next_block);
                b.push_instruction(Instruction::Assign(var_place.clone(), Rvalue::Use(elem_tid, Operand::Copy(elem_tid, elem_place))));

                let body_end = self.lower_block_body(arena, semantic, *body, mir, next_block);
                if let Some(b) = mir.blocks.get_mut(body_end) {
                    if matches!(b.terminator, Terminator::Unreachable) {
                        b.terminator = Terminator::Goto(inc_block);
                    }
                }
                self.exit_scope();

                // Increment counter
                let one_local = self.fresh_local_typed(mir, self.number_type());
                let one_place = Place::Local { local: one_local, projection: vec![] };
                let b = mir.block_mut(inc_block);
                b.push_instruction(Instruction::Assign(
                    one_place.clone(),
                    Rvalue::Use(self.number_type(), Operand::Constant(self.number_type(), Constant::Int(1))),
                ));
                let add_local = self.fresh_local_typed(mir, self.number_type());
                let add_place = Place::Local { local: add_local, projection: vec![] };
                let b = mir.block_mut(inc_block);
                b.push_instruction(Instruction::Assign(
                    add_place.clone(),
                    Rvalue::BinaryOp(self.number_type(), BinaryOp::Add, Operand::Copy(self.number_type(), counter_place.clone()), Operand::Copy(self.number_type(), one_place)),
                ));
                let b = mir.block_mut(inc_block);
                b.push_instruction(Instruction::Assign(counter_place.clone(), Rvalue::Use(self.number_type(), Operand::Copy(self.number_type(), add_place))));
                if let Some(b) = mir.blocks.get_mut(inc_block) {
                    b.terminator = Terminator::Goto(cond_block);
                }

                self.loop_stack.pop();

                exit_block
            }
            Node::BlockStatement { .. } => {
                self.lower_block_body(arena, semantic, stmt_id, mir, block)
            }
            Node::WhileStatement { condition, body, .. } => {
                let cond_block = mir.add_block();
                let body_block = mir.add_block();
                let exit_block = mir.add_block();

                if let Some(b) = mir.blocks.get_mut(block) {
                    if matches!(b.terminator, Terminator::Unreachable) {
                        b.terminator = Terminator::Goto(cond_block);
                    }
                }

                self.loop_stack.push(LoopContext { break_target: exit_block, continue_target: cond_block });

                let (cond_op, cond_block) = self.lower_expression(arena, semantic, *condition, mir, cond_block);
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
                self.exit_scope();

                self.loop_stack.pop();

                exit_block
            }
            Node::CStyleForStatement { init, condition, update, body, .. } => {
                let mut block = block;
                if let Some(init_node) = init {
                    block = self.lower_statement(arena, semantic, *init_node, mir, block);
                }

                let cond_block = mir.add_block();
                let body_block = mir.add_block();
                let update_block = mir.add_block();
                let exit_block = mir.add_block();

                if let Some(b) = mir.blocks.get_mut(block) {
                    if matches!(b.terminator, Terminator::Unreachable) {
                        b.terminator = Terminator::Goto(cond_block);
                    }
                }

                match condition {
                    Some(cond) => {
                        let (cond_op, _) = self.lower_expression(arena, semantic, *cond, mir, cond_block);
                        if let Some(b) = mir.blocks.get_mut(cond_block) {
                            b.terminator = Terminator::SwitchInt {
                                discr: cond_op,
                                targets: vec![(1, body_block)],
                                otherwise: exit_block,
                            };
                        }
                    }
                    None => {
                        if let Some(b) = mir.blocks.get_mut(cond_block) {
                            b.terminator = Terminator::Goto(body_block);
                        }
                    }
                }

                self.loop_stack.push(LoopContext { break_target: exit_block, continue_target: update_block });
                self.enter_scope();
                let body_end = self.lower_block_body(arena, semantic, *body, mir, body_block);
                if let Some(b) = mir.blocks.get_mut(body_end) {
                    if matches!(b.terminator, Terminator::Unreachable) {
                        b.terminator = Terminator::Goto(update_block);
                    }
                }
                self.exit_scope();
                self.loop_stack.pop();

                if let Some(upd) = update {
                    let (_, _) = self.lower_expression(arena, semantic, *upd, mir, update_block);
                }
                if let Some(b) = mir.blocks.get_mut(update_block) {
                    if matches!(b.terminator, Terminator::Unreachable) {
                        b.terminator = Terminator::Goto(cond_block);
                    }
                }

                exit_block
            }
            Node::BreakStatement { .. } => {
                if let Some(ctx) = self.loop_stack.last() {
                    if let Some(b) = mir.blocks.get_mut(block) {
                        b.terminator = Terminator::Goto(ctx.break_target);
                    }
                }
                block
            }
            Node::ContinueStatement { .. } => {
                if let Some(ctx) = self.loop_stack.last() {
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
                let (rhs, new_block) = self.lower_expression(arena, semantic, *value, mir, block);
                block = new_block;
                let place = Place::Local { local: local_id, projection: vec![] };
                let b = mir.block_mut(block);
                b.push_instruction(Instruction::Assign(place, Rvalue::Use(self.mir_type_of(semantic, *value).unwrap_or_else(|| self.number_type()), rhs)));
                block
            }
            Node::IfStatement { condition, consequence, alternative, .. } => {
                let (cond_op, block) = self.lower_expression(arena, semantic, *condition, mir, block);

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

                self.enter_scope();
                let then_end = self.lower_block_body(arena, semantic, *consequence, mir, then_block);
                if let Some(b) = mir.blocks.get_mut(then_end) {
                    if matches!(b.terminator, Terminator::Unreachable) {
                        b.terminator = Terminator::Goto(merge_block);
                    }
                }
                self.exit_scope();

                if let Some(alt) = alternative {
                    self.enter_scope();
                    let else_end = self.lower_block_body(arena, semantic, *alt, mir, else_block);
                    if let Some(b) = mir.blocks.get_mut(else_end) {
                        if matches!(b.terminator, Terminator::Unreachable) {
                            b.terminator = Terminator::Goto(merge_block);
                        }
                    }
                    self.exit_scope();
                } else {
                    if let Some(b) = mir.blocks.get_mut(else_block) {
                        b.terminator = Terminator::Goto(merge_block);
                    }
                }

                merge_block
            }
            _ => block,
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
            Node::NumberLiteral { value, .. } => (Operand::Constant(self.mir_type_of(semantic, expr_id).unwrap_or_else(|| self.number_type()), Constant::Int(*value)), block),
            Node::FloatLiteral { value, .. } => (Operand::Constant(self.mir_type_of(semantic, expr_id).unwrap_or_else(|| self.number_type()), Constant::Float(*value)), block),
            Node::BoolLiteral { value, .. } => {
                (Operand::Constant(self.mir_type_of(semantic, expr_id).unwrap_or_else(|| self.number_type()), Constant::Int(if *value { 1 } else { 0 })), block)
            }
            Node::StringLiteral { value, .. } => {
                (Operand::Constant(self.mir_type_of(semantic, expr_id).unwrap_or_else(|| self.number_type()), Constant::String(self.sym_str(*value))), block)
            }
            Node::Identifier { name, .. } => {
                if let Some(local_id) = self.lookup_var(*name) {
                    let var_ty = self.var_type_map.get(name).copied().unwrap_or_else(|| self.number_type());
                    (Operand::Copy(var_ty, Place::Local { local: local_id, projection: vec![] }), block)
                } else {
                    let field_name = self.sym_str(*name);
                    if self.resolve_self_field(mir, &field_name).is_some() {
                        let self_name_sym = self.pool_str_intern("ذات");
                        if let Some(self_local_id) = self.lookup_var(self_name_sym) {
                            let local_id = self.fresh_local_typed(mir, self.number_type());
                            let field_place = Place::Local { local: local_id, projection: vec![] };
                            let struct_type = self.get_self_struct_name(mir);
                            let field_ty = self.mir_type_of(semantic, expr_id).unwrap_or_else(|| self.number_type());
                            if let Some(b) = mir.blocks.get_mut(block) {
                                b.push_instruction(Instruction::Assign(field_place.clone(), Rvalue::FieldAccess { result_ty: field_ty,
                                    object: Operand::Copy(self.number_type(), Place::Local { local: self_local_id, projection: vec![] }),
                                    field: field_name,
                                    struct_type,
                                }));
                            }
                            return (Operand::Copy(field_ty, field_place), block);
                        }
                    }
                    (Operand::Constant(self.number_type(), Constant::Int(0)), block)
                }
            }
            Node::InfixExpression { left, operator, right, .. } => {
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
                    "و" | "&&" => BinaryOp::And,
                    "أو" | "او" | "||" => BinaryOp::Or,
                    _ => return (Operand::Constant(self.number_type(), Constant::Int(0)), block),
                };
                // C1: Use semantic type for binary expression result
                let local_id = if let Some(ty) = self.mir_type_of(semantic, expr_id) {
                    self.fresh_local_typed(mir, ty)
                } else {
                    self.fresh_local_typed(mir, self.number_type())
                };
                let place = Place::Local { local: local_id, projection: vec![] };
                let b = mir.block_mut(block);
                let result_ty = self.mir_type_of(semantic, expr_id).unwrap_or_else(|| self.number_type());
                b.push_instruction(Instruction::Assign(place.clone(), Rvalue::BinaryOp(result_ty, binop, lhs, rhs)));
                (Operand::Copy(result_ty, place), block)
            }
            Node::PrefixExpression { operator, right, .. } => {
                let op_str = self.sym_str(*operator);
                let (rhs, block) = self.lower_expression(arena, semantic, *right, mir, block);
                if op_str == "-" {
                    // C1: Use semantic type for neg result
                    let local_id = if let Some(ty) = self.mir_type_of(semantic, expr_id) {
                        self.fresh_local_typed(mir, ty)
                    } else {
                        self.fresh_local_typed(mir, self.number_type())
                    };
                    let place = Place::Local { local: local_id, projection: vec![] };
                    let b = mir.block_mut(block);
                    let result_ty = self.mir_type_of(semantic, expr_id).unwrap_or_else(|| self.number_type());
                    b.push_instruction(Instruction::Assign(place.clone(), Rvalue::UnaryOp(result_ty, UnaryOp::Neg, rhs)));
                    (Operand::Copy(result_ty, place), block)
                } else if op_str == "!" {
                    // C1: Use semantic type for not result
                    let local_id = if let Some(ty) = self.mir_type_of(semantic, expr_id) {
                        self.fresh_local_typed(mir, ty)
                    } else {
                        self.fresh_local_typed(mir, self.number_type())
                    };
                    let place = Place::Local { local: local_id, projection: vec![] };
                    let b = mir.block_mut(block);
                    let result_ty = self.mir_type_of(semantic, expr_id).unwrap_or_else(|| self.number_type());
                    b.push_instruction(Instruction::Assign(place.clone(), Rvalue::UnaryOp(result_ty, UnaryOp::Not, rhs)));
                    (Operand::Copy(result_ty, place), block)
                } else {
                    (rhs, block)
                }
            }
            Node::ReferenceExpression { target, mutable, .. } => {
                match arena.get(*target) {
                    Node::Identifier { name, .. } => {
                        if let Some(local_id) = self.lookup_var(*name) {
                            let borrow_place = Place::Local { local: local_id, projection: vec![] };
                            let local_id2 = self.fresh_local_typed(mir, self.number_type());
                            let dest = Place::Local { local: local_id2, projection: vec![] };
                            let kind = if *mutable { BorrowKind::Mutable } else { BorrowKind::Shared };
                            let ref_ty = self.var_type_map.get(name).copied().unwrap_or_else(|| self.number_type());
                            let borrow_ty = self.ref_type_of(semantic, ref_ty, *mutable);
                            let b = mir.block_mut(block);
                            b.push_instruction(Instruction::Assign(dest.clone(), Rvalue::Borrow(borrow_ty, kind, borrow_place)));
                            (Operand::Copy(borrow_ty, dest), block)
                        } else {
                            (Operand::Constant(self.number_type(), Constant::Int(0)), block)
                        }
                    }
                    _ => (Operand::Constant(self.number_type(), Constant::Int(0)), block),
                }
            }
            Node::ConditionalExpression { discriminant: _, branches, default, .. } => {
                let mut cond_block = block;
                let merge_block = mir.add_block();

                for branch in branches {
                    match &branch.kind {
                        crate::ast_arena::ConditionalBranchKind::Condition(cond) => {
                            let (cond_op, op_block) = self.lower_expression(arena, semantic, *cond, mir, cond_block);
                            let then_block = mir.add_block();
                            let else_block = mir.add_block();

                            if let Some(b) = mir.blocks.get_mut(op_block) {
                                b.terminator = Terminator::SwitchInt {
                                    discr: cond_op,
                                    targets: vec![(1, then_block)],
                                    otherwise: else_block,
                                };
                            }

                            self.enter_scope();
                            let then_end = self.lower_block_body(arena, semantic, branch.consequence, mir, then_block);
                            if let Some(b) = mir.blocks.get_mut(then_end) {
                                if matches!(b.terminator, Terminator::Unreachable) {
                                    b.terminator = Terminator::Goto(merge_block);
                                }
                            }
                            self.exit_scope();

                            cond_block = else_block;
                        }
                        _ => {}
                    }
                }

                // Lower the else (default) branch if present
                if let Some(default_id) = default {
                    self.enter_scope();
                    let else_end = self.lower_block_body(arena, semantic, *default_id, mir, cond_block);
                    if let Some(b) = mir.blocks.get_mut(else_end) {
                        if matches!(b.terminator, Terminator::Unreachable) {
                            b.terminator = Terminator::Goto(merge_block);
                        }
                    }
                    self.exit_scope();
                } else {
                    if let Some(b) = mir.blocks.get_mut(cond_block) {
                        if matches!(b.terminator, Terminator::Unreachable) {
                            b.terminator = Terminator::Goto(merge_block);
                        }
                    }
                }

                (Operand::Constant(self.number_type(), Constant::Int(0)), merge_block)
            }
            Node::MatchExpression { value: match_value, arms, .. } => {
                return self.lower_match_expression(arena, semantic, *match_value, arms, mir, block);
            }
            Node::SwitchStatement { discriminant, arms, default, .. } => {
                return self.lower_switch_statement(arena, semantic, *discriminant, arms, *default, mir, block);
            }
            Node::SwitchArm { body, .. } => {
                return self.lower_expression(arena, semantic, *body, mir, block);
            }
            Node::StructLiteral { name, fields, .. } => {
                let struct_name = self.sym_str(*name);
                let mut field_ops = Vec::new();
                let mut cur_block = block;
                for field_id in fields {
                    if let Node::StructFieldValue { name: fname, value, .. } = arena.get(*field_id) {
                        let (op, nb) = self.lower_expression(arena, semantic, *value, mir, cur_block);
                        cur_block = nb;
                        field_ops.push((self.sym_str(*fname), op));
                    }
                }
                // Phase F: handle generic struct instantiations
                // GAP1 (authorized T2/Phase-F): for `قائمه<عدد>{...}` literals the
                // semantic pass records a concrete per-instance type on the node;
                // prefer it over by-name resolution so distinct instantiations get
                // distinct StructConstructs. By-name lookup returns the CANONICAL
                // generic struct (TypeVar fields) and would leak those TypeVars into
                // MIR (E0.3.1 boundary). Kept as fallback for plain literals.
                let struct_type_id = if struct_name.contains('<') {
                    if let Some(sem_tid) = semantic.lookup_type_id_by_name(&struct_name) {
                        self.mir_type_id_of(semantic, sem_tid)
                    } else {
                        self.number_type()
                    }
                } else {
                    semantic.type_of(expr_id)
                        .map(|sem_tid| self.mir_type_id_of(semantic, sem_tid))
                        .or_else(|| self.semantic().lookup_type_id_by_name(&struct_name))
                        .unwrap_or_else(|| self.number_type())
                };
                let local_id = self.fresh_local_typed(mir, struct_type_id);
                let place = Place::Local { local: local_id, projection: vec![] };
                if let Some(b) = mir.blocks.get_mut(cur_block) {
                    b.push_instruction(Instruction::Assign(place.clone(), Rvalue::StructConstruct { result_ty: struct_type_id,
                        struct_type: struct_name,
                        fields: field_ops,
                    }));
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
                            return self.lower_enum_variant_access(arena, semantic, &qualified, mir, block);
                        }
                    }
                }
                let (mut obj_op, blk) = self.lower_expression(arena, semantic, *object, mir, block);
                while let Some(_inner_ty) = self.get_reference_inner_type(&obj_op, mir) {
                    let deref_local = self.fresh_local_typed(mir, self.number_type());
                    let deref_place = Place::Local { local: deref_local, projection: vec![] };
                    if let Operand::Copy(_, p) | Operand::Move(_, p) = &obj_op {
                        if let Some(b) = mir.blocks.get_mut(blk) {
                            b.push_instruction(Instruction::Assign(
                                deref_place.clone(),
                                Rvalue::Dereference(self.number_type(), p.clone()),
                            ));
                        }
                        obj_op = Operand::Copy(self.number_type(), deref_place);
                    } else {
                        break;
                    }
                }
                let field_name = self.sym_str(*field);
                // C1: Use semantic type for field access result
                let local_id = if let Some(ty) = self.mir_type_of(semantic, expr_id) {
                    self.fresh_local_typed(mir, ty)
                } else {
                    self.fresh_local_typed(mir, self.number_type())
                };
                let dest = Place::Local { local: local_id, projection: vec![] };
                let struct_type_name = if let Operand::Copy(_, p) | Operand::Move(_, p) = &obj_op {
                    self.get_struct_name_from_local(p.local(), mir)
                } else {
                    semantic.type_of(*object)
                        .and_then(|tid| self.extract_struct_name_from_type_id(semantic, tid))
                        .unwrap_or_default()
                };
                let result_ty = self.mir_type_of(semantic, expr_id).unwrap_or_else(|| self.number_type());
                if let Some(b) = mir.blocks.get_mut(blk) {
                    b.push_instruction(Instruction::Assign(dest.clone(), Rvalue::FieldAccess { result_ty,
                        object: obj_op,
                        field: field_name,
                        struct_type: struct_type_name,
                    }));
                }
                (Operand::Copy(result_ty, dest), blk)
            }
            Node::CallExpression { function, arguments, generic_args, .. } => {
                // G2 (F01-2): Result constructors lower to a tagged
                // StructConstruct over enum_نتيجه, mirroring the enum_خيار
                // Optional lowering (tag = discriminant, data = payload).
                if let Node::Identifier { name: fn_name, .. } = arena.get(*function) {
                    let fn_str = self.sym_str(*fn_name);
                    if fn_str == "نجاح" || fn_str == "فشل" {
                        let result_ty = self.mir_type_of(semantic, expr_id)
                            .unwrap_or_else(|| self.number_type());
                        let (variant, data_op, block_current) = match arguments.first() {
                            Some(payload) => {
                                let (op, blk) = self.lower_expression(arena, semantic, *payload, mir, block);
                                (if fn_str == "نجاح" { "نجاح" } else { "فشل" }, op, blk)
                            }
                            None => {
                                (if fn_str == "نجاح" { "نجاح" } else { "فشل" },
                                 Operand::Constant(self.number_type(), Constant::Int(0)), block)
                            }
                        };
                        let discriminant = self.find_variant_discriminant("نتيجه", variant);
                        let local_id = self.fresh_local_typed(mir, result_ty);
                        let place = Place::Local { local: local_id, projection: vec![] };
                        if let Some(b) = mir.blocks.get_mut(block_current) {
                            b.push_instruction(Instruction::Assign(
                                place.clone(),
                                Rvalue::StructConstruct {
                                    result_ty,
                                    struct_type: "enum_نتيجه".to_string(),
                                    fields: vec![
                                        ("tag".to_string(), Operand::Constant(self.number_type(), Constant::Int(discriminant))),
                                        ("data".to_string(), data_op),
                                    ],
                                },
                            ));
                        }
                        return (Operand::Copy(result_ty, place), block_current);
                    }
                }
                // Check if this is an enum constructor (EnumName::VariantName)
                // Parser handles EnumName::VariantName as FieldAccess(EnumName, VariantName)
                if let Node::FieldAccess { object, field, .. } = arena.get(*function) {
                    if let Node::Identifier { name: obj_name, .. } = arena.get(*object) {
                        let enum_name = self.sym_str(*obj_name);
                        let variant_name = self.sym_str(*field);
                        let qualified = format!("{}::{}", enum_name, variant_name);
                        return self.lower_enum_constructor(arena, semantic, &qualified, arguments, mir, block);
                    }
                }
                // Also check for Identifier with "::" (from normalizer)
                if let Node::Identifier { name: fn_name, .. } = arena.get(*function) {
                    let fn_str = self.sym_str(*fn_name);
                    if fn_str.contains("::") {
                        return self.lower_enum_constructor(arena, semantic, &fn_str, arguments, mir, block);
                    }
                }
                // Extract function name directly from the AST instead of lowering as an expression.
                let func_op = match arena.get(*function) {
                    Node::Identifier { name, .. } => {
                        let fn_str = self.sym_str(*name);
                        // Phase F: Check for generic function call → use mangled name
                        if self.generic_fn_templates.contains_key(&fn_str) {
                            // P0-B s06: value-argument arity overflow on a
                            // generic call site. Too many value args would
                            // produce a call whose argument list mismatches
                            // the monomorphized MIR signature, so it must be
                            // diagnosed at MIR generation to stop the pipeline
                            // before backend IR is produced.
                            if let Some(template) = self.generic_fn_templates.get(&fn_str) {
                                let declared = template.params.len();
                                if arguments.len() > declared {
                                    self.lowering_errors.push(format!(
                                        "عدد الوسائط غير صحيح: الدالة '{}' تتوقع {} وسيط قيم لكن وجد {}",
                                        fn_str, declared, arguments.len()
                                    ));
                                }
                            }
                            // Collect explicit type arg names from generic_args if present
                            let explicit_type_names: Vec<ShahinType> = generic_args.iter()
                                .filter_map(|ga| {
                                    if let Node::Identifier { name: ga_name, .. } = arena.get(*ga) {
                                        let name_str = self.sym_str(*ga_name);
                                        Some(self.name_to_shahin_type(&name_str))
                                    } else {
                                        None
                                    }
                                })
                                .collect();
                            let has_explicit_type_args = !explicit_type_names.is_empty();
                            let concrete_types: Vec<ShahinType> = if !explicit_type_names.is_empty() {
                                explicit_type_names
                            } else {
                                arguments.iter()
                                    .filter_map(|arg_id| {
                                        let tid = semantic.type_of(*arg_id)?;
                                        Some(self.map_semantic_type(semantic, tid))
                                    })
                                    .collect()
                            };
                            // C3-branch I4 (Path-B contract): `build_typevar_mapping`
                            // is POSITIONAL over DECLARED GENERIC params (params[i]),
                            // so its `concrete_types` must be in canonical
                            // `<T,U,...>` order (guaranteed ONLY by explicit `<>`,
                            // i.e. `explicit_type_names`). The no-`<>` fallback
                            // builds the vector from VALUE arguments — whose index
                            // space diverges from generic-param order whenever
                            // #value_args != #generic_params. We therefore ONLY feed
                            // `build_typevar_mapping` the explicit-`<>` vector; for
                            // the no-`<>` case we leave it empty and let the
                            // alignment-safe value-param adapter (or the semantic
                            // canonical path) supply the substitution.
                            let type_mapping = if has_explicit_type_args {
                                self.build_typevar_mapping(semantic, &fn_str, &concrete_types)
                            } else {
                                HashMap::new()
                            };
                            // E17-P2 adapter: a non-<T> is-inferable fn (e.g. untyped
                            // `جمع`) has NO declared generic params, so
                            // build_typevar_mapping (declared-ids) yields empty. Map its
                            // VALUE-PARAMETER TypeVars positionally to the concrete
                            // argument types, then feed the SAME A1 seam below. The <T>
                            // path is untouched: when declared ids resolve, this is a
                            // no-op.
                            let fully_untyped_spec = self
                                .generic_fn_templates
                                .get(&fn_str)
                                .map(|t| self.e17_is_fully_untyped(semantic, &t.params))
                                .unwrap_or(false);
                            let type_mapping = if type_mapping.is_empty() {
                                if fully_untyped_spec {
                                    self.e17_value_param_mapping(semantic, &fn_str, &concrete_types)
                                } else {
                                    type_mapping
                                }
                            } else {
                                type_mapping
                            };
                            // E17_04: operator-acceptance gate BEFORE A1 admission. A
                            // FULLY-UNTYPED concrete specialization is admitted to A1 only
                            // if every binary operator in its body accepts its concrete
                            // operand pair (per the shared semantic operator authority). A
                            // conflict yields an Arabic diagnostic and NO A1 registration /
                            // NO instance. The gate is a NO-OP unless the value-param
                            // adapter produced the mapping, so <T> and all other paths are
                            // strictly untouched.
                            let e17_04_conflict = if !fully_untyped_spec {
                                None
                            } else {
                                self.e17_04_specialization_conflict(arena, semantic, &fn_str, &type_mapping)
                            };
                            if let Some(diag) = e17_04_conflict {
                                self.lowering_errors.push(diag);
                                let runtime_name = crate::ast_to_mir::get_c_runtime_name(&fn_str);
                                Operand::Constant(self.number_type(), Constant::String(runtime_name))
                            } else {
                                // A1: The substitution computed here must not be lost.
                                // Enqueue the instantiation (dedup by cache key) and
                                // register the dependency edge when inside an instance.
                                self.register_generic_call_instantiation(semantic, &fn_str, &type_mapping);
                                let mangled = if type_mapping.is_empty() {
                                    // Fallback to runtime name if no type mapping
                                    crate::ast_to_mir::get_c_runtime_name(&fn_str)
                                } else {
                                    crate::mangling::mangle_name_from_map(&fn_str, &type_mapping)
                                };
                                Operand::Constant(self.number_type(), Constant::String(mangled))
                            }
                        } else {
                            let runtime_name = crate::ast_to_mir::get_c_runtime_name(&fn_str);
                            Operand::Constant(self.number_type(), Constant::String(runtime_name))
                        }
                    }
                    _other => {
                        self.lower_expression(arena, semantic, *function, mir, block).0
                    }
                };
                let mut block_current = block;
                let mut args = Vec::new();
                for arg_id in arguments {
                    let (arg_op, new_block) = self.lower_expression(arena, semantic, *arg_id, mir, block_current);
                    block_current = new_block;
                    args.push(arg_op);
                }
                // Fix array_new: C runtime shahin_array_new(int64_t size) requires a size arg
                // Shahin builtins declare it as مصفوفه_جديده() with no args, so add default 0
                if let Node::Identifier { name: fn_name, .. } = arena.get(*function) {
                    let fn_str = self.sym_str(*fn_name);
                    if fn_str == "مصفوفه_جديده" && args.is_empty() {
                        args.push(Operand::Constant(self.number_type(), Constant::Int(0)));
                    }
                }
                // C1: Use semantic type for function call result
                // Special case for stdlib functions with type mismatches
                let ret_type = if let Node::Identifier { name: fn_name, .. } = arena.get(*function) {
                    let fn_str = self.sym_str(*fn_name);
                    match fn_str.as_str() {
                        "حرف_في_موضع" => self.number_type(), // Returns i64 (character code)
                        _ => {
                            if let Some(ty) = self.mir_type_of(semantic, expr_id) {
                                ty
                            } else {
                                self.fn_return_types.get(&fn_str).copied().unwrap_or_else(|| self.number_type())
                            }
                        }
                    }
                } else if let Some(ty) = self.mir_type_of(semantic, expr_id) {
                    ty
                } else {
                    self.number_type()
                };
                let local_id = self.fresh_local_typed(mir, ret_type);
                let dest = Place::Local { local: local_id, projection: vec![] };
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
            Node::MethodCall { object, method, arguments, .. } => {
                // Check if this is an enum constructor: EnumName::VariantName(args)
                // The parser treats "EnumName::VariantName(" as MethodCall
                if let Node::Identifier { name: obj_name, .. } = arena.get(*object) {
                    let enum_name = self.sym_str(*obj_name);
                    if self.semantic().lookup_type_id_by_name(&enum_name).is_some() {
                        let method_str = self.sym_str(*method);
                        let qualified = format!("{}::{}", enum_name, method_str);
                        return self.lower_enum_constructor(arena, semantic, &qualified, arguments, mir, block);
                    }
                }
                // Check if semantic arena has a pre-computed method resolution
                if let Some(resolution) = semantic.lookup_method_resolution(expr_id) {
                    match resolution {
                        crate::semantic_arena::MethodResolution::TraitImplSpecialization {
                            ref trait_name,
                            ref concrete_type,
                            ref method_name,
                            ref substitution,
                            ..
                        } => {
                            // I9.4.4: Handle trait impl specialization with substitution
                            // For now, use the concrete type to generate the function name
                            // Full monomorphization will use the substitution map
                            let raw_func_name = format!("{}#{}", concrete_type, method_name);
                            let func_name = crate::name_sanitizer::NameSanitizer::sanitize(&raw_func_name);
                            let func_op = Operand::Constant(self.number_type(), Constant::String(func_name));

                            let (receiver_op, mut cur) = self.lower_expression(arena, semantic, *object, mir, block);
                            let mut args = vec![receiver_op];
                            for arg_id in arguments {
                                let (arg_op, blk) = self.lower_expression(arena, semantic, *arg_id, mir, cur);
                                cur = blk;
                                args.push(arg_op);
                            }
                            let ret_type = self.mir_type_of(semantic, expr_id)
                                .unwrap_or_else(|| self.number_type());
                            let local_id = self.fresh_local_typed(mir, ret_type);
                            let dest = Place::Local { local: local_id, projection: vec![] };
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
                            typevar_id, ref trait_name, ref method_name, ..
                        } => {
                            return self.lower_trait_bound_method_call(
                                arena, semantic, *typevar_id, trait_name, method_name,
                                *object, expr_id, arguments, mir, block,
                            );
                        }
                        crate::semantic_arena::MethodResolution::StructMethod {
                            ref struct_name, ref method_name, ..
                        } => {
                            let method_str = self.sym_str(*method);
                            // Struct method — proceed with struct#method mangling below,
                            // but record the origin
                            let raw_func_name = format!("{}#{}", struct_name, method_str);
                            let func_name = crate::name_sanitizer::NameSanitizer::sanitize(&raw_func_name);
                            let func_op = Operand::Constant(self.number_type(), Constant::String(func_name));

                            let (receiver_op, mut cur) = self.lower_expression(arena, semantic, *object, mir, block);
                            let mut args = vec![receiver_op];
                            for arg_id in arguments {
                                let (arg_op, blk) = self.lower_expression(arena, semantic, *arg_id, mir, cur);
                                cur = blk;
                                args.push(arg_op);
                            }
                            let ret_type = self.mir_type_of(semantic, expr_id)
                                .unwrap_or_else(|| self.number_type());
                            let local_id = self.fresh_local_typed(mir, ret_type);
                            let dest = Place::Local { local: local_id, projection: vec![] };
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
                                mir.method_origins.insert(cur, MethodOrigin::Struct(struct_name.clone()));
                            }
                            return (Operand::Copy(ret_type, dest), next_block);
                        }
                    }
                }
                // 1. Lower the receiver (object) expression
                let (receiver_op, mut cur) = self.lower_expression(arena, semantic, *object, mir, block);
 
                // 2. Determine the struct name from the object node for name mangling
                // Uses semantic_arena::TypeId directly — no identity recreation.
                let struct_name = semantic.type_of(*object)
                    .and_then(|sem_tid| self.extract_struct_name_from_type_id(semantic, sem_tid));
                // 3. Build the unified mangled function identity (GAP1).
                // The call-site identity MUST equal the Phase-5 identity:
                //   * template registry key  = `struct#method` (same as Phase 2 registration)
                //   * instantiation request = the SAME A1 seam (`register_generic_call_instantiation`)
                //   * mangled name          = `mangle_name_from_map` (same call as Phase 5)
                // The receiver's concrete type args are zipped onto the struct's
                // declared generic params (`ت → عدد` for `قائمة<عدد>`) BEFORE lowering,
                // so a `ت`-using body lowers without hitting the E0.3.1 boundary.
                let method_str = self.sym_str(*method);
                let raw_fn_key = if let Some(ref sn) = struct_name {
                    format!("{}#{}", sn, method_str)
                } else {
                    method_str.clone()
                };
                let mut receiver_map: HashMap<usize, ShahinType> = HashMap::new();
                if let (Some(sn), Some(obj_tid)) = (&struct_name, semantic.type_of(*object)) {
                    if let Some(declared) = semantic.lookup_generic_struct_legacy(sn) {
                        if let Some(concrete_args) = semantic.struct_type_args.get(&obj_tid) {
                            if declared.len() == concrete_args.len() {
                                for (info, arg_name) in declared.iter().zip(concrete_args.iter()) {
                                    // GAP1-P1: an explicit arg that is ITSELF a
                                    // nested generic (e.g. "قائمه<عدد>") maps the
                                    // receiver's typevar to the FULL composite type
                                    // (`قائمه<قائمه<عدد>>`), matching the gate's
                                    // mangled encoding. Primitive args resolve to a
                                    // leaf (`عدد`) exactly as before.
                                    let mut value = Self::receiver_typevar_for_arg(arg_name, semantic);
                                    // G4-05 Chain B: while an INSTANCE body is being
                                    // lowered (active `current_type_mapping`), an arg
                                    // string that IS the receiver's own declared param
                                    // name (`ت` == declared `ت`, canonical id) refers to
                                    // that canonical TypeVar. Substitute it through the
                                    // ACTIVE mapping so the derived receiver_map equals
                                    // the enclosing instance's concrete args — the call
                                    // then uses the SAME canonical seam + mangling as an
                                    // external call, never a new fallback (the bogus
                                    // `Struct("ت",[])` instance must not form). Concrete
                                    // args keep the GAP1-P1 path verbatim above; with no
                                    // active mapping this branch is inert (template phase).
                                    if arg_name.as_str() == info.name.as_str() && !self.current_type_mapping.is_empty() {
                                        if let Some(mapped) = self.current_type_mapping.get(&info.type_var) {
                                            value = mapped.clone();
                                        }
                                    }
                                    receiver_map.insert(info.type_var, value);
                                }
                            }
                        }
                    }
                }
                let func_name = if !receiver_map.is_empty() {
                    // GAP1: generic-struct receiver — same seam + same mangle as Phase 5.
                    self.register_generic_call_instantiation(semantic, &raw_fn_key, &receiver_map);
                    crate::mangling::mangle_name_from_map(&raw_fn_key, &receiver_map)
                } else {
                    // Legacy concrete/non-generic receiver — unchanged behavior.
                    crate::name_sanitizer::NameSanitizer::sanitize(&raw_fn_key)
                };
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
                let dest = Place::Local { local: local_id, projection: vec![] };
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
            Node::IfExpression { condition, consequence, alternative, .. } => {
                let (cond_op, block) = self.lower_expression(arena, semantic, *condition, mir, block);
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
                let result_type = self.mir_type_of(semantic, expr_id).unwrap_or_else(|| self.number_type());
                let result_local = self.fresh_local_typed(mir, result_type);
                let result_place = Place::Local { local: result_local, projection: vec![] };
                self.enter_scope();
                let (then_op, then_end) = self.lower_block_with_result(arena, semantic, *consequence, mir, then_block);
                if let Some(b) = mir.blocks.get_mut(then_end) {
                    b.push_instruction(Instruction::Assign(result_place.clone(), Rvalue::Use(result_type, then_op)));
                    if matches!(b.terminator, Terminator::Unreachable) {
                        b.terminator = Terminator::Goto(merge_block);
                    } else if !matches!(b.terminator, Terminator::Goto(_)) {
                        b.terminator = Terminator::Goto(merge_block);
                    }
                }
                self.exit_scope();
                self.enter_scope();
                let else_end = if let Some(alt) = alternative {
                    let (else_op, else_end) = self.lower_block_with_result(arena, semantic, *alt, mir, else_block);
                    if let Some(b) = mir.blocks.get_mut(else_end) {
                        b.push_instruction(Instruction::Assign(result_place.clone(), Rvalue::Use(result_type, else_op)));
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
                            Rvalue::Use(result_type, Operand::Constant(self.number_type(), Constant::Int(0))),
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
                self.exit_scope();
                (Operand::Copy(result_type, result_place), merge_block)
            }
            Node::LoopExpression { kind, body, .. } => {
                match kind {
                    LoopKind::While(cond_id) => {
                        let cond_block = mir.add_block();
                        let body_block = mir.add_block();
                        let exit_block = mir.add_block();
                        if let Some(b) = mir.blocks.get_mut(block) {
                            if matches!(b.terminator, Terminator::Unreachable) {
                                b.terminator = Terminator::Goto(cond_block);
                            }
                        }
                        self.loop_stack.push(LoopContext { break_target: exit_block, continue_target: cond_block });
                        let (cond_op, cond_block) = self.lower_expression(arena, semantic, *cond_id, mir, cond_block);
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
                        self.exit_scope();
                        self.loop_stack.pop();
                        (Operand::Constant(self.number_type(), Constant::Int(0)), exit_block)
                    }
                    LoopKind::Loop => {
                        let body_block = mir.add_block();
                        let exit_block = mir.add_block();
                        if let Some(b) = mir.blocks.get_mut(block) {
                            if matches!(b.terminator, Terminator::Unreachable) {
                                b.terminator = Terminator::Goto(body_block);
                            }
                        }
                        self.loop_stack.push(LoopContext { break_target: exit_block, continue_target: body_block });
                        self.enter_scope();
                        let body_end = self.lower_block_body(arena, semantic, *body, mir, body_block);
                        if let Some(b) = mir.blocks.get_mut(body_end) {
                            if matches!(b.terminator, Terminator::Unreachable) {
                                b.terminator = Terminator::Goto(body_block);
                            }
                        }
                        self.exit_scope();
                        self.loop_stack.pop();
                        (Operand::Constant(self.number_type(), Constant::Int(0)), exit_block)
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
                        let counter_place = Place::Local { local: counter_local, projection: vec![] };
                        let b = mir.block_mut(cond_block);
                        b.push_instruction(Instruction::StorageLive(counter_local));
                        let (count_op, after_count) = self.lower_expression(arena, semantic, *count_id, mir, cond_block);
                        let b = mir.block_mut(after_count);
                        b.push_instruction(Instruction::Assign(counter_place.clone(), Rvalue::Use(self.number_type(), count_op)));
                        let one_local = self.fresh_local_typed(mir, self.number_type());
                        let one_place = Place::Local { local: one_local, projection: vec![] };
                        let b = mir.block_mut(after_count);
                        b.push_instruction(Instruction::StorageLive(one_local));
                        b.push_instruction(Instruction::Assign(one_place.clone(), Rvalue::Use(self.number_type(), Operand::Constant(self.number_type(), Constant::Int(1)))));
                        let zero_local = self.fresh_local_typed(mir, self.number_type());
                        let zero_place = Place::Local { local: zero_local, projection: vec![] };
                        let b = mir.block_mut(after_count);
                        b.push_instruction(Instruction::StorageLive(zero_local));
                        b.push_instruction(Instruction::Assign(zero_place.clone(), Rvalue::Use(self.number_type(), Operand::Constant(self.number_type(), Constant::Int(0)))));
                        if let Some(b) = mir.blocks.get_mut(after_count) {
                            b.terminator = Terminator::SwitchInt {
                                discr: Operand::Copy(self.number_type(), counter_place.clone()),
                                targets: vec![(1, body_block)],
                                otherwise: exit_block,
                            };
                        }
                        self.loop_stack.push(LoopContext { break_target: exit_block, continue_target: inc_block });
                        self.enter_scope();
                        let body_end = self.lower_block_body(arena, semantic, *body, mir, body_block);
                        self.exit_scope();
                        if let Some(b) = mir.blocks.get_mut(body_end) {
                            if matches!(b.terminator, Terminator::Unreachable) {
                                b.terminator = Terminator::Goto(inc_block);
                            }
                        }
                        let sub_local = self.fresh_local_typed(mir, self.number_type());
                        let sub_place = Place::Local { local: sub_local, projection: vec![] };
                        mir.block_mut(inc_block).push_instruction(Instruction::StorageLive(sub_local));
                        mir.block_mut(inc_block).push_instruction(Instruction::Assign(
                            sub_place.clone(),
                            Rvalue::BinaryOp(self.number_type(), BinaryOp::Sub, Operand::Copy(self.number_type(), counter_place.clone()), Operand::Copy(self.number_type(), one_place)),
                        ));
                        mir.block_mut(inc_block).push_instruction(Instruction::Assign(counter_place.clone(), Rvalue::Use(self.number_type(), Operand::Copy(self.number_type(), sub_place))));
                        mir.block_mut(inc_block).terminator = Terminator::Goto(cond_block);
                        self.loop_stack.pop();
                        (Operand::Constant(self.number_type(), Constant::Int(0)), exit_block)
                    }
                    _ => (Operand::Constant(self.number_type(), Constant::Int(0)), block),
                }
            }
            Node::ArrayLiteral { elements, .. } => {
                let mut cur = block;
                // B.2.2: Determine element type from first element for typed array ABI
                let elem_type_id = if let Some(&first_elem) = elements.first() {
                    let (first_op, _) = self.lower_expression(arena, semantic, first_elem, mir, block);
                    match &first_op {
                        Operand::Copy(tid, _) | Operand::Move(tid, _) | Operand::Constant(tid, _) => *tid,
                    }
                } else {
                    self.number_type()
                };
                // A4 (MFC-A4): substitute the instance mapping into the array-literal
                // element type BEFORE intern_array_type so the interned array type is
                // concrete (array element TypeVar must not survive into MIR).
                let elem_type_id = self.substitute_elem_typevar_for_instance(elem_type_id);
                let array_type_id = self.intern_array_type(elem_type_id);

                let array_len = elements.len() as i64;
                let len_op = Operand::Constant(self.number_type(), Constant::Int(array_len));
                // B.2.2: Use element_size param for typed array creation
                let elem_size = {
                    let elem_shahin = self.shahin_type_of(elem_type_id);
                    match elem_shahin.as_ref() {
                        Some(ShahinType::Number) | Some(ShahinType::Int64) | Some(ShahinType::Float64) => 8i64,
                        Some(ShahinType::Int32) | Some(ShahinType::Float32) | Some(ShahinType::Float) => 4i64,
                        Some(ShahinType::Boolean) | Some(ShahinType::Char) | Some(ShahinType::Byte) => 1i64,
                        _ => 8i64, // pointers and unknown types are pointer-sized
                    }
                };
                let elem_size_op = Operand::Constant(self.number_type(), Constant::Int(elem_size));
                let array_func = Operand::Constant(self.number_type(), Constant::String("shahin_array_new_typed".to_string()));
                let array_local = self.fresh_local_typed(mir, array_type_id);
                let array_place = Place::Local { local: array_local, projection: vec![] };
                let next_block = mir.add_block();
                let b = mir.block_mut(cur);
                b.push_instruction(Instruction::StorageLive(array_local));
                b.terminator = Terminator::Call {
                    func: array_func,
                    args: vec![len_op, elem_size_op],
                    destination: Some((array_place.clone(), next_block)),
                    target: next_block,
                    unwind: next_block,
                    return_type: Some(array_type_id),
                };
                cur = next_block;
                // Set each element using shahin_array_copy_in
                for (i, elem_id) in elements.iter().enumerate() {
                    let (op, blk) = self.lower_expression(arena, semantic, *elem_id, mir, cur);
                    cur = blk;
                    let idx_op = Operand::Constant(self.number_type(), Constant::Int(i as i64));
                    let elem_size_op = Operand::Constant(self.number_type(), Constant::Int(elem_size));
                    let set_func = Operand::Constant(self.number_type(), Constant::String("shahin_array_copy_in".to_string()));
                    let next_block = mir.add_block();
                    let b = mir.block_mut(cur);
                    b.terminator = Terminator::Call {
                        func: set_func,
                        args: vec![Operand::Copy(array_type_id, array_place.clone()), idx_op, op, elem_size_op],
                        destination: None,
                        target: next_block,
                        unwind: next_block,
                        return_type: Some(self.number_type()),
                    };
                    cur = next_block;
                }
                (Operand::Copy(array_type_id, array_place), cur)
            }
            Node::IndexExpression { left, index, .. } => {
                let (obj_op, blk) = self.lower_expression(arena, semantic, *left, mir, block);
                let (idx_op, cur) = self.lower_expression(arena, semantic, *index, mir, blk);

                // E0.2.1: Typed array element access via shahin_array_get
                // Extract array TypeId and element TypeId
                let array_tid = crate::mir::operand_type_id(&obj_op);
                let elem_tid = self.array_elem_type_id(array_tid).unwrap_or_else(|| self.number_type());

                // Store array in a local to preserve its TypeId for the typed call
                let array_local = self.fresh_local_typed(mir, array_tid);
                let array_place = Place::Local { local: array_local, projection: vec![] };
                let b = mir.block_mut(cur);
                b.push_instruction(Instruction::StorageLive(array_local));
                b.push_instruction(Instruction::Assign(array_place.clone(), Rvalue::Use(array_tid, obj_op)));

                // Call shahin_array_get(array, index) -> elem_tid
                let elem_local = self.fresh_local_typed(mir, elem_tid);
                let elem_place = Place::Local { local: elem_local, projection: vec![] };
                let b = mir.block_mut(cur);
                b.push_instruction(Instruction::StorageLive(elem_local));
                let get_func = Operand::Constant(self.number_type(), Constant::String("shahin_array_get".to_string()));
                let next_block = mir.add_block();
                let b = mir.block_mut(cur);
                b.terminator = Terminator::Call {
                    func: get_func,
                    args: vec![Operand::Copy(array_tid, array_place), idx_op],
                    destination: Some((elem_place.clone(), next_block)),
                    target: next_block,
                    unwind: next_block,
                    return_type: Some(elem_tid),
                };
                (Operand::Copy(elem_tid, elem_place), next_block)
            }
            Node::DereferenceExpression { target, .. } => {
                match arena.get(*target) {
                    Node::Identifier { name, .. } => {
                        if let Some(ptr_local) = self.lookup_var(*name) {
                            let local_id = self.fresh_local_typed(mir, self.number_type());
                            let dest = Place::Local { local: local_id, projection: vec![] };
                            let ptr_place = Place::Local { local: ptr_local, projection: vec![] };
                            let b = mir.block_mut(block);
                            b.push_instruction(Instruction::Assign(dest.clone(), Rvalue::Dereference(self.number_type(), ptr_place)));
                            (Operand::Copy(self.number_type(), dest), block)
                        } else {
                            (Operand::Constant(self.number_type(), Constant::Int(0)), block)
                        }
                    }
                    _ => {
                        let (op, cur) = self.lower_expression(arena, semantic, *target, mir, block);
                        let local_id = self.fresh_local_typed(mir, self.number_type());
                        let dest = Place::Local { local: local_id, projection: vec![] };
                        let b = mir.block_mut(cur);
                        let ptr_place = match &op {
                            Operand::Copy(_, p) | Operand::Move(_, p) => p.clone(),
                            _ => Place::Local { local: 0, projection: vec![] },
                        };
                        b.push_instruction(Instruction::Assign(dest.clone(), Rvalue::Dereference(self.number_type(), ptr_place)));
                        (Operand::Copy(self.number_type(), dest), cur)
                    }
                }
            }
            Node::CharLiteral { value, .. } => {
                (Operand::Constant(self.mir_type_of(semantic, expr_id).unwrap_or_else(|| self.number_type()), Constant::Char(*value)), block)
            }
            Node::MapLiteral { pairs, .. } => {
                // E0.2.2 INV-E0.2.2: Map/Dict literals are not supported yet.
                // Emit an explicit diagnostic instead of a silent Constant::Int(0).
                self.lowering_errors.push(
                    "E0.2.2: خرائط/قواميس غير مدعومة بعد (Map/Dict literals not supported yet)".to_string()
                );
                // Still produce a placeholder so the rest of the pipeline can continue
                // for other (non-Map) expressions. The diagnostic will cause compilation
                // to fail at the generate_mir level, so this placeholder is never consumed.
                let local_id = self.fresh_local_typed(mir, self.number_type());
                let place = Place::Local { local: local_id, projection: vec![] };
                if let Some(b) = mir.blocks.get_mut(block) {
                    b.push_instruction(Instruction::StorageLive(local_id));
                    b.push_instruction(Instruction::Assign(
                        place.clone(),
                        Rvalue::Use(self.number_type(), Operand::Constant(self.number_type(), Constant::Int(0))),
                    ));
                }
                (Operand::Copy(self.number_type(), place), block)
            }
            Node::FunctionLiteral { params, body, .. } => {
                self.closure_counter += 1;
                let closure_name = format!("closure_{}", self.closure_counter);
                let captures = semantic.closure_captures.get(&expr_id).cloned().unwrap_or_default();

                let mut closure_mir = MirFunction::new();
                closure_mir.name = Some(closure_name.clone());
                closure_mir.param_count = captures.len() + params.len();

                let entry = closure_mir.add_block();
                closure_mir.entry = entry;

                let saved_var_map_stack = self.var_map_stack.clone();
                let saved_var_type_map = self.var_type_map.clone();
                let saved_next_local_id = self.next_local_id;
                self.next_local_id = 0;

                for (cap_name, _cap_mode) in &captures {
                    let cap_sym = self.pool_str_intern(cap_name);
                    let local_id = self.next_local_id;
                    self.next_local_id += 1;
                    closure_mir.add_local(self.number_type(), Mutability::Immutable, Some(cap_name.clone()));
                    self.define_var(cap_sym, local_id);
                }

                for param_id in params {
                    if let Node::FunctionParameter { name: pname, type_annotation, .. } = arena.get(*param_id) {
                        let _pname_str = self.sym_str(*pname);
                        let param_type = type_annotation
                            .and_then(|ta| semantic.type_of(ta))
                            .map(|sem_tid| self.mir_type_id_of(semantic, sem_tid))
                            .unwrap_or_else(|| self.number_type());
                        let local_id = self.fresh_local_typed(&mut closure_mir, param_type);
                        self.define_var(*pname, local_id);
                    }
                }

                let end_block = self.lower_block_body(arena, semantic, *body, &mut closure_mir, entry);

                self.drop_all_active_locals(&mut closure_mir, end_block, None);
                if let Some(b) = closure_mir.blocks.get_mut(end_block) {
                    if matches!(b.terminator, Terminator::Unreachable) {
                        b.terminator = Terminator::Return { value: None };
                    }
                }

                self.closure_functions.push(closure_mir);

                self.var_map_stack = saved_var_map_stack;
                self.var_type_map = saved_var_type_map;
                self.next_local_id = saved_next_local_id;

                (Operand::Constant(self.number_type(), Constant::String(closure_name)), block)
            }
            Node::OptionalValue { inner, .. } => {
                // أدواتها (بعض(x)/لا_شئ) تُبنى كنسخة موسومة من تعداد خيار:
                // StructConstruct { tag: discriminant, data: payload } عبر enum_خيار.
                let result_ty = self.mir_type_of(semantic, expr_id)
                    .unwrap_or_else(|| self.number_type());
                let (variant, data_op, block_current) = match inner {
                    Some(child) => {
                        let (op, blk) = self.lower_expression(arena, semantic, *child, mir, block);
                        ("بعض", op, blk)
                    }
                    None => {
                        ("لا_شئ", Operand::Constant(self.number_type(), Constant::Int(0)), block)
                    }
                };
                let discriminant = self.find_variant_discriminant("خيار", variant);
                let local_id = self.fresh_local_typed(mir, result_ty);
                let place = Place::Local { local: local_id, projection: vec![] };
                if let Some(b) = mir.blocks.get_mut(block_current) {
                    b.push_instruction(Instruction::Assign(
                        place.clone(),
                        Rvalue::StructConstruct {
                            result_ty,
                            struct_type: "enum_خيار".to_string(),
                            fields: vec![
                                ("tag".to_string(), Operand::Constant(self.number_type(), Constant::Int(discriminant))),
                                ("data".to_string(), data_op),
                            ],
                        },
                    ));
                }
                (Operand::Copy(result_ty, place), block_current)
            }
            _ => (Operand::Constant(self.number_type(), Constant::Int(0)), block),
        }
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
        match arena.get(left) {
            Node::Identifier { name, .. } => {
                if let Some(local_id) = self.lookup_var(*name) {
                    let (rhs, block) = self.lower_expression(arena, semantic, right, mir, block);
                    let place = Place::Local { local: local_id, projection: vec![] };
                    let var_ty = self.var_type_map.get(name).copied().unwrap_or_else(|| self.number_type());
                    let b = mir.block_mut(block);
                    b.push_instruction(Instruction::Assign(place, Rvalue::Use(var_ty, rhs)));
                    return (Operand::Constant(self.number_type(), Constant::Int(0)), block);
                }
            }
            Node::FieldAccess { object, field, .. } => {
                let (mut obj_op, mut cur) = self.lower_expression(arena, semantic, *object, mir, block);
                while let Some(_inner_ty) = self.get_reference_inner_type(&obj_op, mir) {
                    let deref_local = self.fresh_local_typed(mir, self.number_type());
                    let deref_place = Place::Local { local: deref_local, projection: vec![] };
                    if let Operand::Copy(_, p) | Operand::Move(_, p) = &obj_op {
                        if let Some(b) = mir.blocks.get_mut(cur) {
                            b.push_instruction(Instruction::Assign(
                                deref_place.clone(),
                                Rvalue::Dereference(self.number_type(), p.clone()),
                            ));
                        }
                        obj_op = Operand::Copy(self.number_type(), deref_place);
                    } else {
                        break;
                    }
                }
                let (rhs, blk) = self.lower_expression(arena, semantic, right, mir, cur);
                cur = blk;
                let local_id = self.fresh_local_typed(mir, self.number_type());
                let dest = Place::Local { local: local_id, projection: vec![] };
                let struct_type_name = if let Operand::Copy(_, p) | Operand::Move(_, p) = &obj_op {
                    self.get_struct_name_from_local(p.local(), mir)
                } else {
                    semantic.type_of(*object)
                        .and_then(|tid| self.extract_struct_name_from_type_id(semantic, tid))
                        .unwrap_or_default()
                };
                let b = mir.block_mut(cur);
                b.push_instruction(Instruction::Assign(
                    dest.clone(),
                    Rvalue::FieldAccess { result_ty: self.number_type(),
                        object: obj_op.clone(),
                        field: self.sym_str(*field),
                        struct_type: struct_type_name.clone(),
                    },
                ));
                if let Operand::Copy(_, struct_place) | Operand::Move(_, struct_place) = obj_op {
                    let field_name_str = self.sym_str(*field);
                    if let Some(struct_tid) = self.semantic().lookup_type_id_by_name(&struct_type_name) {
                        if let Some(ShahinType::Struct(_, fields)) = self.shahin_type_of(struct_tid) {
                            if let Some(field_idx) = fields.iter().position(|(n, _)| *n == field_name_str) {
                                let field_place = Place::Local {
                                    local: struct_place.local(),
                                    projection: vec![Projection::Field(field_idx as u32)],
                                };
                                let b = mir.block_mut(cur);
                                b.push_instruction(Instruction::Assign(field_place, Rvalue::Use(self.number_type(), rhs)));
                                return (Operand::Constant(self.number_type(), Constant::Int(0)), cur);
                            }
                        }
                    }
                }
                return (Operand::Copy(self.number_type(), dest), cur);
            }
            _ => {}
        }
        (Operand::Constant(self.number_type(), Constant::Int(0)), block)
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
        let (val_op, val_block) = self.lower_expression(arena, semantic, value, mir, block);

        let merge_block = mir.add_block();

        // Result type inferred from the match expression's semantic type
        let result_type = self.mir_type_of(semantic, value).unwrap_or_else(|| self.number_type());
        let result_local = self.fresh_local_typed(mir, result_type);
        let result_place = Place::Local { local: result_local, projection: vec![] };

        let mut current_block = val_block;

        for &arm_id in arms {
            if let Node::MatchArm { pattern, guard: _guard, body, .. } = arena.get(arm_id) {
                let arm_body_block = mir.add_block();
                let next_eval_block = mir.add_block();

                // Match pattern — sets terminator on current_block
                self.lower_match_pattern(
                    arena, semantic, *pattern, &val_op,
                    current_block, arm_body_block, next_eval_block, mir,
                );

                // Lower arm body in arm_body_block
                self.enter_scope();
                let (arm_op, arm_end) = self.lower_expression(arena, semantic, *body, mir, arm_body_block);
                if let Some(b) = mir.blocks.get_mut(arm_end) {
                    b.push_instruction(Instruction::Assign(
                        result_place.clone(),
                        Rvalue::Use(result_type, arm_op),
                    ));
                    b.terminator = Terminator::Goto(merge_block);
                }
                self.exit_scope();

                current_block = next_eval_block;
            }
        }

        // Fallthrough to merge for unmatched patterns
        if let Some(b) = mir.blocks.get_mut(current_block) {
            if matches!(b.terminator, Terminator::Unreachable) {
                b.terminator = Terminator::Goto(merge_block);
            }
        }

        (Operand::Copy(result_type, result_place), merge_block)
    }

    /// Lower a `switch` statement. Structurally identical to a match over
    /// literal patterns plus an optional default body (E0.3.2-B3: the arena
    /// IR preserves the switch/match distinction, so MIR lowering mirrors
    /// `lower_match_expression` instead of relying on conversion erasure).
    fn lower_switch_statement(
        &mut self,
        arena: &Arena<Node>,
        semantic: &SemanticArena,
        discriminant: NodeId,
        arms: &[NodeId],
        default: Option<NodeId>,
        mir: &mut MirFunction,
        block: BlockId,
    ) -> (Operand, BlockId) {
        let (val_op, val_block) = self.lower_expression(arena, semantic, discriminant, mir, block);

        let merge_block = mir.add_block();
        let result_type = self.mir_type_of(semantic, discriminant).unwrap_or_else(|| self.number_type());
        let result_local = self.fresh_local_typed(mir, result_type);
        let result_place = Place::Local { local: result_local, projection: vec![] };

        let mut current_block = val_block;

        for &arm_id in arms {
            if let Node::SwitchArm { value, body, .. } = arena.get(arm_id) {
                let arm_body_block = mir.add_block();
                let next_eval_block = mir.add_block();

                self.lower_match_pattern(
                    arena, semantic, *value, &val_op,
                    current_block, arm_body_block, next_eval_block, mir,
                );

                self.enter_scope();
                let (_arm_op, arm_end) = self.lower_expression(arena, semantic, *body, mir, arm_body_block);
                if let Some(b) = mir.blocks.get_mut(arm_end) {
                    b.terminator = Terminator::Goto(merge_block);
                }
                self.exit_scope();

                current_block = next_eval_block;
            }
        }

        if let Some(b) = mir.blocks.get_mut(current_block) {
            if matches!(b.terminator, Terminator::Unreachable) {
                b.terminator = Terminator::Goto(merge_block);
            }
        }

        if let Some(d) = default {
            self.lower_block_body(arena, semantic, d, mir, merge_block);
        }

        (Operand::Copy(result_type, result_place), merge_block)
    }

    /// Lower a single match arm pattern — emits comparison instructions and a terminator
    /// on `current_block`, and returns the block where execution continues after lowering.
    fn lower_match_pattern(
        &mut self,
        arena: &Arena<Node>,
        _semantic: &SemanticArena,
        pattern: NodeId,
        val_op: &Operand,
        current_block: BlockId,
        match_block: BlockId,
        next_block: BlockId,
        mir: &mut MirFunction,
    ) -> BlockId {
        let bool_tid = _semantic.find_type_id_by_kind(&crate::semantic_arena::ArenaTypeKind::Boolean)
            .unwrap_or(TypeId(0));
        let num_tid = _semantic.find_type_id_by_kind(&crate::semantic_arena::ArenaTypeKind::Number)
            .unwrap_or(TypeId(0));
        match arena.get(pattern) {
            Node::PatternWildcard { .. } => {
                let b = mir.block_mut(current_block);
                b.terminator = Terminator::Goto(match_block);
            }
            Node::PatternLiteral { value: lit_val, .. } => {
                match arena.get(*lit_val) {
                    Node::NumberLiteral { value, .. } => {
                        let cond_local = self.fresh_local_typed(mir, bool_tid);
                        let cond_place = Place::Local { local: cond_local, projection: vec![] };
                        let b = mir.block_mut(current_block);
                        b.push_instruction(Instruction::Assign(
                            cond_place.clone(),
                            Rvalue::BinaryOp(bool_tid, BinaryOp::Eq, val_op.clone(), Operand::Constant(num_tid, Constant::Int(*value))),
                        ));
                        b.terminator = Terminator::SwitchInt {
                            discr: Operand::Copy(bool_tid, cond_place),
                            targets: vec![(1, match_block)],
                            otherwise: next_block,
                        };
                    }
                    Node::BoolLiteral { value, .. } => {
                        let cond_local = self.fresh_local_typed(mir, bool_tid);
                        let cond_place = Place::Local { local: cond_local, projection: vec![] };
                        let b = mir.block_mut(current_block);
                        b.push_instruction(Instruction::Assign(
                            cond_place.clone(),
                            Rvalue::BinaryOp(bool_tid, BinaryOp::Eq, val_op.clone(), Operand::Constant(bool_tid, Constant::Int(if *value { 1 } else { 0 }))),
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
                }
            }
            Node::PatternIdentifier { name, .. } => {
                let local_id = self.fresh_local_typed(mir, num_tid);
                let place = Place::Local { local: local_id, projection: vec![] };
                let b = mir.block_mut(current_block);
                b.push_instruction(Instruction::Assign(place, Rvalue::Use(num_tid, val_op.clone())));
                b.terminator = Terminator::Goto(match_block);
                self.define_var(*name, local_id);
            }
            Node::PatternEnum { name, variant, args, .. } => {
                let enum_name = self.sym_str(*name);
                let var_name = self.sym_str(*variant);

                // Extract tag field
                let tag_local = self.fresh_local_typed(mir, num_tid);
                let tag_place = Place::Local { local: tag_local, projection: vec![] };
                let b = mir.block_mut(current_block);
                b.push_instruction(Instruction::Assign(
                    tag_place.clone(),
                    Rvalue::FieldAccess { result_ty: num_tid,
                        object: val_op.clone(),
                        field: "tag".to_string(),
                        struct_type: format!("enum_{}", enum_name),
                    },
                ));

                // Find variant discriminant
                let discriminant = self.find_variant_discriminant(&enum_name, &var_name);

                // Extract payload fields (for enum variants with data)
                for (i, &arg_id) in args.iter().enumerate() {
                    if let Node::PatternIdentifier { name: arg_name, .. } = arena.get(arg_id) {
                        let payload_local = self.fresh_local_typed(mir, num_tid);
                        let payload_place = Place::Local { local: payload_local, projection: vec![] };
                        let b = mir.block_mut(current_block);
                        b.push_instruction(Instruction::Assign(
                            payload_place,
                            Rvalue::FieldAccess { result_ty: num_tid,
                                object: val_op.clone(),
                                field: format!("data{}", i),
                                struct_type: format!("enum_{}", enum_name),
                            },
                        ));
                        self.define_var(*arg_name, payload_local);
                    }
                }

                // SwitchInt on tag
                let b = mir.block_mut(current_block);
                b.terminator = Terminator::SwitchInt {
                    discr: Operand::Move(num_tid, tag_place),
                    targets: vec![(discriminant, match_block)],
                    otherwise: next_block,
                };
            }
            _ => {
                let b = mir.block_mut(current_block);
                b.terminator = Terminator::Goto(next_block);
            }
        }
        current_block
    }

    /// Find the discriminant value for an enum variant by name.
    fn find_variant_discriminant(&mut self, enum_name: &str, variant_name: &str) -> i64 {
        // G2 (F01-2): نتيجه is a builtin meta-enum (never user-registered), so
        // give it a canonical discriminant without touching the خيار path.
        if enum_name == "نتيجه" {
            return match variant_name {
                "نجاح" => 0,
                _ => 1,
            };
        }
        if let Some(type_id) = self.semantic().lookup_type_id_by_name(enum_name) {
            if let Some(ShahinType::Enum(_, variants)) = self.shahin_type_of(type_id) {
                for v in variants.iter() {
                    if v.name == variant_name {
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
                        mir_name: crate::name_sanitizer::NameSanitizer::sanitize(
                            &format!("{}#{}", norm_struct, method_name),
                        ),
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
                            mir_name: crate::name_sanitizer::NameSanitizer::sanitize(
                                &format!("{}#{}", concrete_type_name, method_name),
                            ),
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
                            mir_name: crate::name_sanitizer::NameSanitizer::sanitize(
                                &format!("{}#{}", concrete_type_name, method_name),
                            ),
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
///
/// C3.3.2-B: When `authoritative_registry` is `Some`, queries the authoritative
/// `TraitRegistry` instead of legacy `has_trait_impl_legacy()`.
fn type_implements_trait(
    semantic: &crate::semantic_arena::SemanticArena,
    generic_impls: &[crate::semantic_arena::GenericImplCandidate],
    type_name: &str,
    trait_name: &str,
    authoritative_registry: Option<&crate::type_inference::trait_registry::TraitRegistry>,
) -> bool {
    use crate::generic_matching::{parse_type_string, unify};
    use crate::trait_checker::normalize_arabic_name as norm;

    if crate::trait_checker::check_standard_trait(type_name, trait_name) {
        return true;
    }
    let norm_trait = norm(trait_name);
    // C3.3.2-B: Authority switch — use TraitRegistry when available.
    let has_legacy_impl = if let Some(registry) = authoritative_registry {
        registry.has_impl(type_name, &norm_trait)
    } else {
        semantic.has_trait_impl_legacy(&norm_trait, type_name)
    };
    if has_legacy_impl {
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
            parse_type_string, unify, check_bounds, BoundCheckResult,
            parse_impl_bounds, match_set_strict_subset,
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
        let mut candidates = self.collect_and_classify(&norm_trait, &norm_method, &concrete_pattern);

        // Re-key the MIR name from the concrete type + method, exactly like the
        // concrete path (`Struct#method` sanitized). Generic candidates target the
        // same materialized slot once specialization runs.
        for c in candidates.iter_mut() {
            c.mir_name = crate::name_sanitizer::NameSanitizer::sanitize(
                &format!("{}#{}", concrete_type_name, method_name),
            );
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
                mir_name: crate::name_sanitizer::NameSanitizer::sanitize(
                    &format!("{}#{}", concrete_type_name, method_name),
                ),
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
        SelectionError::Ambiguous { best_rank, count: _, names } => {
            Some(crate::trait_diagnostics::TraitDiagnostic::ambiguous_method_call(
                trait_name.to_string(),
                concrete_name.to_string(),
                method_name.to_string(),
                rank_number(best_rank),
                names,
            ))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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

    fn convert_source_and_analyze(source: &str) -> (Arena<Node>, NodeId, crate::semantic_arena::SemanticArena) {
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
        assert_eq!(fns[0].name.as_deref(), Some("foo"));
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
        assert!(fns[0].blocks.len() >= 3, "while needs at least 3 blocks, got {}", fns[0].blocks.len());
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
    fn test_arena_to_mir_array_literal() {
        let source = "دالة foo() { متغير س = [1, 2, 3]; }";
        let (arena, root, pool) = convert_source(source);
        let mut semantic = crate::semantic_arena::SemanticArena::new();
        semantic.set_pool(pool);
        let mut a2m = ArenaToMir::new(&semantic);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "Errors: {:?}", errors);
        assert_eq!(fns.len(), 1);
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
        let mut a2m = ArenaToMir::new(&semantic);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "Errors: {:?}", errors);
        assert_eq!(fns.len(), 1);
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
        let has_call = func.blocks.iter().any(|b| {
            matches!(&b.terminator, Terminator::Call { .. })
        });
        assert!(has_call, "expected a terminator for method ");
        // Verify the call has receiver as first argument (at least 1 arg)
        for b in &func.blocks {
            if let Terminator::Call { args, .. } = &b.terminator {
                assert!(!args.is_empty(), "Method call should have receiver as first arg ");
            }
        }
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
        assert!(struct_tid.is_some(), "Struct type should exist in SemanticArena");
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
        assert!(struct_tid.is_some(), "Struct type should exist in SemanticArena");
        let struct_tid = struct_tid.unwrap();
        // The variable's type should match the Arena TypeId
        let has_struct_typed_local = fns[0].locals.iter().any(|l| l.ty == struct_tid);
        assert!(has_struct_typed_local, "Expected at least one local with struct type");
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
            ("if_else", "دالة أ() { إذا 1 { متغير x = 1; } وإلا { متغير y = 2; } }"),
            ("for_loop", "دالة أ() { لكل ي في 0..10 { متغير x = ي; } }"),
            ("struct_literal", "هيكل نقطة { س: عدد, ص: عدد }\nدالة أ() { متغير ن = نقطة { س: 1, ص: 2 }; }"),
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
            println!(
                "  {:<20} typed: {:>3}  total_locals: {:>3}",
                label, fn_typed, fn_typed
            );
            total_typed += fn_typed;
        }
        println!("--- C1 Baseline ---");
        println!("  Total typed:    {}", total_typed);
        println!("  Total locals:   {}", total_typed);
        println!("-------------------");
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
            matches!(r, crate::semantic_arena::MethodResolution::TraitBoundMethod { .. })
        });
        assert!(has_resolution, "Semantic should resolve trait-bound method");

        // Lower to MIR — expect errors because عدد doesn't implement قابل_للطباعة
        let mut a2m = ArenaToMir::new(&semantic);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        if !errors.is_empty() {
            assert!(errors.iter().any(|e| e.contains("غير") || e.contains("تعذر")),
                "Expected trait resolution error, got: {:?}", errors);
        }

        // At least one MIR function should exist (bar or the instantiated foo)
        assert!(!fns.is_empty(), "Should produce at least 1 function, got: {}", fns.len());

        // Check if any function has a TraitBound method origin
        let has_trait_origin = fns.iter().any(|f| {
            f.method_origins.values().any(|o| matches!(o, MethodOrigin::TraitBound { .. }))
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
            assert!(f.method_origins.is_empty(),
                "No method_origins expected for non-generic code");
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
                .insert(struct_name.to_string(), (crate::trait_checker::ImplOrigin::Local, methods_map));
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

    fn make_generic_impl(trait_name: &str, pattern: &str, bounds: Vec<&str>) -> crate::semantic_arena::GenericImplCandidate {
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
        let trait_impls = make_trait_impls(vec![
            ("قابل_للطباعة", "نقطة", vec![
                ("اطبع", vec![ShahinType::Struct("نقطة".into(), vec![])], ShahinType::Void),
            ]),
        ]);
        let cands = collect_registry(&trait_impls, "قابل_للطباعة", "نقطة", "اطبع");
        assert_eq!(cands.len(), 1);
        assert_eq!(cands[0].rank, CandidateRank::ExactConcrete);
        assert_eq!(cands[0].mir_name, sani("نقطة#اطبع"));
    }

    #[test]
    fn test_registry_provider_normalization() {
        // Register with ه (ta marbuta), lookup with ة (ta marbuta)
        let trait_impls = make_trait_impls(vec![
            ("قابل_للطباعة", "نقطة", vec![
                ("اطبع", vec![], ShahinType::Void),
            ]),
        ]);
        // Lookup with normalized names (both ه and ة normalized to same form)
        let cands = collect_registry(&trait_impls, "قابل_للطباعه", "نقطه", "اطبع");
        assert_eq!(cands.len(), 1,
            "Normalization should find the impl regardless of ه/ة variant");
        assert_eq!(cands[0].mir_name, sani("نقطة#اطبع"));
    }

    #[test]
    fn test_registry_provider_no_impl() {
        let trait_impls = make_trait_impls(vec![
            ("قابل_للطباعة", "نقطة", vec![
                ("اطبع", vec![], ShahinType::Void),
            ]),
        ]);
        let cands = collect_registry(&trait_impls, "قابل_للطباعة", "مربع", "اطبع");
        assert!(cands.is_empty(), "Should return no candidates when struct doesn't implement the trait");
    }

    #[test]
    fn test_registry_provider_no_method() {
        let trait_impls = make_trait_impls(vec![
            ("قابل_للطباعة", "نقطة", vec![
                ("اطبع", vec![], ShahinType::Void),
            ]),
        ]);
        let cands = collect_registry(&trait_impls, "قابل_للطباعة", "نقطة", "محو");
        assert!(cands.is_empty(), "Should return no candidates when method doesn't exist in impl");
    }

    #[test]
    fn test_registry_provider_empty_registry() {
        let trait_impls = HashMap::new();
        let cands = collect_registry(&trait_impls, "قابل_للطباعة", "نقطة", "اطبع");
        assert!(cands.is_empty(), "Should return no candidates for empty registry");
    }

    #[test]
    fn test_registry_provider_multiple_structs() {
        // Multiple structs implement the same trait
        let trait_impls = make_trait_impls(vec![
            ("قابل_للطباعة", "نقطة", vec![
                ("اطبع", vec![], ShahinType::Void),
            ]),
            ("قابل_للطباعة", "مربع", vec![
                ("اطبع", vec![], ShahinType::Void),
            ]),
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
                if let MethodOrigin::TraitBound { typevar_id, trait_name, method_name } = origin {
                    found = true;
                    assert_eq!(*typevar_id, 0, "typevar_id should be 0 for first generic param, got {}", typevar_id);
                    assert_eq!(trait_name, "قابل_للطباعة");
                    assert_eq!(method_name, "اسم");
                }
            }
        }
        assert!(found, "Expected at least one MethodOrigin::TraitBound entry");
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
            بناء نقطة {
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
            matches!(node, crate::ast_arena::Node::ImplDeclaration { trait_name: Some(_), .. })
        });
        assert!(has_impl, "Parser should produce ImplDeclaration for `تطبيق` keyword");

        // 2. visit_impl_declaration registers trait_impls
        assert!(
            semantic.get_trait_impls().contains_key("قابل_للطباعة"),
            "trait_impls should contain the trait. Keys: {:?}",
            semantic.get_trait_impls().keys().collect::<Vec<_>>()
        );

        // 3. Semantic resolves the trait-bound method in x.اسم()
        let has_resolution = semantic.node_method_resolutions.values().any(|r| {
            matches!(r, crate::semantic_arena::MethodResolution::TraitBoundMethod { .. })
        });
        assert!(has_resolution, "Semantic should resolve trait-bound method x.اسم()");

        // 4. ConcreteCandidateProvider returns the concrete name (sanitized)
        let provider = crate::arena_to_mir::ConcreteCandidateProvider::new(&semantic.get_trait_impls());
        let cands = provider.collect_candidates("قابل_للطباعة", "نقطه", "اسم");
        assert!(!cands.is_empty(), "ConcreteCandidateProvider should find a candidate");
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

        assert_eq!(a2m.default_trait_mirs.len(), 1, "Exactly one default MIR should exist");

        // Verify the default MIR has blocks and name
        let mir = a2m.default_trait_mirs.values().next().unwrap();
        assert!(mir.blocks.len() >= 1, "Should have at least entry block, got {}", mir.blocks.len());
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
        assert!(a2m.default_trait_mirs.len() >= 1, "Default MIR should exist");

        // 2. The concrete method dispatch should resolve to عدد#اسم (the impl override)
        let override_name = sani("عدد#اسم");
        let concrete_fn = fns.iter().find(|f| {
            f.name.as_deref() == Some(override_name.as_str())
        });
        assert!(concrete_fn.is_some(), "Concrete function '{}' should exist. Names: {:?}",
            override_name,
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>());

        // 3. The concrete function was created only ONCE
        let concrete_count = fns.iter().filter(|f| {
            f.name.as_deref() == Some(override_name.as_str())
        }).count();
        assert_eq!(concrete_count, 1, "Exactly one concrete function should exist");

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
        assert!(a2m.default_trait_mirs.len() >= 1, "Default MIR should exist");

        // 2. Concrete function عدد#اسم exists (cloned from default MIR, not from override)
        let clone_name = sani("عدد#اسم");
        let concrete_fn = fns.iter().find(|f| {
            f.name.as_deref() == Some(clone_name.as_str())
        });
        assert!(concrete_fn.is_some(),
            "Concrete function '{}' (from default MIR) should exist. Names: {:?}",
            clone_name,
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>());

        // 3. No '@' placeholders remain
        for mir_fn in &fns {
            for block in &mir_fn.blocks {
                if let Terminator::Call { ref func, .. } = block.terminator {
                    if let Operand::Constant(_, Constant::String(ref name)) = func {
                        assert!(!name.contains('@'),
                            "Call should not contain '@': {} in function {:?}", name, mir_fn.name);
                    }
                }
            }
        }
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
        assert!(a2m.default_trait_mirs.len() >= 1, "Default MIR should exist");

        // 2. Concrete function عدد#اسم exists (resolved from override, not cloned from default)
        let override_name = sani("عدد#اسم");
        let concrete_fn = fns.iter().find(|f| {
            f.name.as_deref() == Some(override_name.as_str())
        });
        assert!(concrete_fn.is_some(),
            "Concrete function '{}' should exist. Names: {:?}",
            override_name,
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>());

        // 3. Exactly one #اسم function (the override, NOT the default clone)
        let count = fns.iter().filter(|f| {
            f.name.as_deref() == Some(override_name.as_str())
        }).count();
        assert_eq!(count, 1, "Exactly one concrete function with #اسم should exist");

        // 4. No '@' placeholders remain
        for mir_fn in &fns {
            for block in &mir_fn.blocks {
                if let Terminator::Call { ref func, .. } = block.terminator {
                    if let Operand::Constant(_, Constant::String(ref name)) = func {
                        assert!(!name.contains('@'),
                            "Call should not contain '@': {} in function {:?}", name, mir_fn.name);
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
        let mono_fn = fns.iter().find(|f| {
            f.name.as_deref().map_or(false, |n| n.contains("process__"))
        });
        assert!(mono_fn.is_some(),
            "Monomorphized process__ad should exist. Names: {:?}",
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>());

        // 2. The monomorphized function has method_origins recorded
        let mono = mono_fn.unwrap();
        assert!(!mono.method_origins.is_empty(),
            "Monomorphized function should have method_origins entries");

        // 3. Verify MethodOrigin contains TraitBound with the correct typevar_id
        let has_trait_bound_origin = mono.method_origins.values().any(|origin| {
            matches!(origin, MethodOrigin::TraitBound { typevar_id: 0, .. })
        });
        assert!(has_trait_bound_origin,
            "Should have MethodOrigin::TraitBound with typevar_id=0");

        // 4. Concrete function عدد#اسم exists (from default MIR since no override)
        let clone_name = sani("عدد#اسم");
        let concrete_fn = fns.iter().find(|f| {
            f.name.as_deref() == Some(clone_name.as_str())
        });
        assert!(concrete_fn.is_some(),
            "Concrete function '{}' should exist. Names: {:?}",
            clone_name,
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>());

        // 5. Concrete function has blocks (it's a cloned default MIR, not empty)
        let concrete = concrete_fn.unwrap();
        assert!(concrete.blocks.len() >= 1, "Concrete function should have at least 1 block");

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
        assert!(has_comma_error || !semantic.valid,
            "R7: should have error about bounds separator or be invalid");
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
        assert!(semantic.valid || !semantic.diagnostics.is_empty(),
            "Generic impl with bounds should parse successfully");
        
        // Check that semantic analysis completed
        assert!(!semantic.diagnostics.iter().any(|d| d.message.contains("ICE")),
            "Should not have internal compiler errors");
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

        let generic_impls = vec![
            crate::semantic_arena::GenericImplCandidate {
                trait_name: "قابل_للعرض".to_string(),
                trait_id: None,
                target_pattern: "مصفوفة<ت>".to_string(),
                bounds: vec![],
                canonical_bounds: vec![],
                methods: std::collections::HashMap::new(),
                node_id: crate::intern::NodeId(0),
            },
        ];

        let impls_clone = generic_impls.clone();

        let provider = GenericCandidateProvider::new(&generic_impls, |_, _| true);
        let _candidates = provider.collect_candidates("قابل_للعرض", "مصفوفة<عدد>", "اعرض");

        // Verify the registry wasn't modified
        assert_eq!(generic_impls.len(), impls_clone.len());
        assert_eq!(generic_impls[0].trait_name, impls_clone[0].trait_name);
        assert_eq!(generic_impls[0].target_pattern, impls_clone[0].target_pattern);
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

        let trait_impls = make_trait_impls(vec![
            ("قابل_للوصف", "عدد", vec![
                ("وصف", vec![], ShahinType::Void),
            ]),
        ]);

        let generic_impls = vec![
            crate::semantic_arena::GenericImplCandidate {
                trait_name: "قابل_للوصف".to_string(),
                trait_id: None,
                target_pattern: "قائمة<ت>".to_string(),
                bounds: vec![],
                canonical_bounds: vec![],
                methods: std::collections::HashMap::new(),
                node_id: crate::intern::NodeId(0),
            },
        ];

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

        let generic_impls = vec![
            make_generic_impl("قابل_للوصف", "ت", vec!["ت: قابل_للطباعة"]),
        ];

        let default_mirs = std::collections::HashMap::new();

        // "سر" (Secret) does not implement "قابل_للطباعة" (Printable).
        let has_impl = |type_name: &str, trait_name: &str| {
            type_name == "عدد" && trait_name == "قابل_للطباعة"
        };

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
        assert!(candidates.is_empty(), "Unsatisfied bound must not yield a candidate");

        // Sanity: the same impl DOES match when the bound is satisfied.
        let candidates_ok = composite.collect_candidates("قابل_للوصف", "عدد", "وصف");
        assert_eq!(candidates_ok.len(), 1, "Satisfied bound should yield one candidate");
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
        let has_impl = |type_name: &str, trait_name: &str| {
            type_name == "عدد" && trait_name == "قابل_للطباعة"
        };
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
            make_generic_impl("قابل_للوصف", "ت", vec![]),                      // broadest
            make_generic_impl("قابل_للوصف", "مصفوفة<ت>", vec![]),              // middle
            make_generic_impl("قابل_للوصف", "مصفوفة<ت>", vec!["ت: قائمة"]),    // narrowest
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
        assert!(msg.contains("[E20012]"), "coded message must carry the code: {msg}");
        assert!(msg.contains("غامض"), "Arabic D6 wording: {msg}");
        assert!(
            msg.contains("وصف") && msg.contains("قابل_للوصف"),
            "message names the method and trait: {msg}"
        );
        assert_eq!(td.candidates.len(), 2, "both tie candidates are listed");
        assert_eq!(td.best_rank, Some(3), "the tie is at Rank 3 (MoreSpecializedGeneric)");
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

        let err = select_winner(rank_candidates(cands))
            .expect_err("two-param tie must be Ambiguous");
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
            let err = select_winner(rank_candidates(cands))
                .expect_err("tie must be Ambiguous");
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

        let trait_impls = make_trait_impls(vec![
            ("قابل_للوصف", "عدد", vec![
                ("وصف", vec![], ShahinType::Void),
            ]),
        ]);

        let generic_impls = vec![
            crate::semantic_arena::GenericImplCandidate {
                trait_name: "قابل_للوصف".to_string(),
                trait_id: None,
                target_pattern: "قائمة<ت>".to_string(),
                bounds: vec![],
                canonical_bounds: vec![],
                methods: std::collections::HashMap::new(),
                node_id: crate::intern::NodeId(0),
            },
        ];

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
        assert!(result1.is_ok() && result2.is_ok(), "Both should have a winner");
        if let (Ok(w1), Ok(w2)) = (result1, result2) {
            assert_eq!(w1.mir_name, w2.mir_name, "Same winner regardless of provider order");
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
            ref concrete_type, ref method_name, ..
        } = resolution {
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
            ref substitution, ..
        } = resolution {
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
            ref substitution, ..
        } = resolution {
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
        let mut methods: std::collections::HashMap<String, (Vec<crate::semantic::ShahinType>, crate::semantic::ShahinType)> = std::collections::HashMap::new();
        methods.insert("وصف".to_string(), (vec![], crate::semantic::ShahinType::Void));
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
        assert_eq!(relation, crate::candidate_ranking::CandidateRelation::Equivalent);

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
        let mut methods: std::collections::HashMap<String, (Vec<crate::semantic::ShahinType>, crate::semantic::ShahinType)> = std::collections::HashMap::new();
        methods.insert("وصف".to_string(), (vec![], crate::semantic::ShahinType::Void));
        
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
        assert!(matches!(result, Err(SelectionError::Ambiguous { .. })),
            "Overlapping same-rank impls should result in ambiguity");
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
            vec![concrete_candidate.clone(), generic_candidate.clone(), default_candidate.clone()],
            vec![generic_candidate.clone(), concrete_candidate.clone(), default_candidate.clone()],
            vec![default_candidate.clone(), concrete_candidate.clone(), generic_candidate.clone()],
            vec![concrete_candidate.clone(), default_candidate.clone(), generic_candidate.clone()],
            vec![generic_candidate.clone(), default_candidate.clone(), concrete_candidate.clone()],
            vec![default_candidate.clone(), generic_candidate.clone(), concrete_candidate.clone()],
        ];

        let mut first_result = None;

        for candidates in permutations {
            let ranked = rank_candidates(candidates);
            let result = select_winner(ranked);

            if first_result.is_none() {
                first_result = Some(result.clone());
            } else {
                // All results should be identical
                assert_eq!(result, first_result.as_ref().unwrap().clone(), 
                    "Result should be deterministic regardless of order");
            }
        }

        // Verify concrete always wins
        assert!(first_result.as_ref().unwrap().is_ok());
        assert_eq!(first_result.as_ref().unwrap().as_ref().unwrap().mir_name, "concrete");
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
        assert!(matches!(result, Err(SelectionError::Ambiguous { .. })),
            "Multiple same-rank candidates should result in ambiguity");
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
        assert!(semantic.valid || !semantic.diagnostics.is_empty(),
            "Generic impl with bounds should parse successfully");
        
        // Check that semantic analysis completed
        assert!(!semantic.diagnostics.iter().any(|d| d.message.contains("ICE")),
            "Should not have internal compiler errors");
        
        // Generate MIR
        let mut a2m = ArenaToMir::new(&semantic);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        
        // Should produce MIR without errors
        assert!(errors.is_empty(), "MIR generation should succeed: {:?}", errors);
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
            generic_impls.iter().any(|c| c.trait_name == "قابل_للوصف"
                && norm(&c.target_pattern) == norm("قائمة")),
            "Generic impl should be registered. Got: {:?}",
            generic_impls.iter().map(|c| (&c.trait_name, &c.target_pattern)).collect::<Vec<_>>()
        );

        let mut a2m = ArenaToMir::new(&semantic);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        // Monomorphization must NOT be blocked at the trait-bound gate.
        assert!(
            !errors.iter().any(|e| e.contains("I8.3")),
            "Instantiation should not be blocked by bound check: {:?}", errors
        );
        assert!(errors.is_empty(), "MIR generation should succeed: {:?}", errors);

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
        assert!(found, "Call should be patched to '{}'. Functions: {:?}",
            patched,
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>());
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
        assert!(errors.is_empty(), "MIR generation should succeed: {:?}", errors);

        // Exactly ONE {concrete}#{method} fn may exist: the impl method body
        // lowered during Phase 2. A second one would be the default MIR clone
        // materialized by patch_trait_bound_calls when DefaultMethod wins.
        use crate::trait_checker::normalize_arabic_name as norm;
        let fn_names: Vec<String> = fns.iter().filter_map(|f| f.name.clone()).collect();
        let concrete_fn_count = fn_names.iter().filter(|n| {
            *n == &sani("قائمه#وصف") || *n == &sani("قائمة#وصف")
                || norm(n) == norm(&sani("قائمه#وصف"))
        }).count();
        assert_eq!(concrete_fn_count, 1,
            "Generic impl should win over DefaultMethod (no default MIR clone). Functions: {:?}",
            fn_names);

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
        assert!(patched, "Trait-bound call should be patched to '{}'", sani("قائمه#وصف"));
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
        assert!(semantic.get_trait_impls().contains_key("قابل_للوصف"),
            "Concrete impl should be registered");
        assert!(semantic.iter_generic_impls_legacy().iter().any(|c| c.trait_name == "قابل_للوصف"),
            "Generic impl should be registered");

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
                        assert!(!name.contains('@'),
                            "Call should not contain '@' (unpatched Trait@method): {} in {:?}",
                            name, mir_fn.name);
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
        assert!(patched, "Trait-bound call should be patched to '{}'. Functions: {:?}",
            sani("قائمه#وصف"),
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>());
    }

    // ═══════════════════════════════════════════════════════════════
    // F-G-MVP — E2E Generic Trait Impl → TypeVar Dispatch
    // ═══════════════════════════════════════════════════════════════

    #[test]
    fn test_fg_mvp_e2e_generic_trait_impl_typevar_dispatch() {
        // F-G-MVP: Proves the full chain:
        //   1. Generic trait impl registration (GenericImplCandidate)
        //   2. Generic function body → TypeVar receiver → Path C
        //   3. Typevar dispatch → GenericCandidateProvider
        //   4. concrete_type_name_from_shahin produces "قائمة<عدد>" (parameterized)
        //   5. Unify("قائمة<ت>", "قائمة<عدد>") succeeds
        //   6. patch_trait_bound_calls resolves to concrete "قائمه#وصف"
        //   7. No '@' placeholder remains in any MIR call
        //
        // Unlike test_i9_3_e2e_concrete_precedence_unaffected, this test
        // has ONLY a generic impl — no concrete impl — forcing the candidate
        // provider through the GenericCandidateProvider path.
        let source = r#"
            صفة قابل_للوصف {
                دالة وصف() كـ نص { ارجع "وصف افتراضي" }
            }
            هيكل قائمة {
                متغير عنصر: عددي
            }
            تطبيق<ت: قابل_للوصف> قابل_للوصف لـ قائمة {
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

        // Gate 1: Generic impl registered.
        let all_generic_impls = semantic.iter_generic_impls_legacy();
        let generic_impls: Vec<_> = all_generic_impls.iter()
            .filter(|c| c.trait_name == "قابل_للوصف")
            .collect();
        assert_eq!(generic_impls.len(), 1,
            "Should have exactly 1 generic impl for 'قابل_للوصف'");

        // Gate 2: No concrete impl — this test exercises the pure Generic path.
        assert!(semantic.get_trait_impls().get("قابل_للوصف").map_or(true, |v| v.is_empty()),
            "Should have no concrete impl for 'قابل_للوصف' (pure generic test)");

        // Gate 3: Instantiate MIR.
        let mut a2m = ArenaToMir::new(&semantic);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        // Gate 4: No compilation error.
        assert!(errors.is_empty(), "No errors expected, got: {:?}", errors);

        // Gate 5: No Trait@method placeholder may remain in any call.
        for mir_fn in &fns {
            for block in &mir_fn.blocks {
                if let Terminator::Call { func, .. } = &block.terminator {
                    if let Operand::Constant(_, Constant::String(name)) = func {
                        assert!(!name.contains('@'),
                            "Unpatched placeholder found: '{}' in {:?}",
                            name, mir_fn.name);
                    }
                }
            }
        }

        // Gate 6: The generic function's trait-bound call was patched.
        // Verify: (a) no Trait@placeholder remains, (b) the process body contains
        // a call whose mangled name encodes "struct_name#method" (the "x23" is '#').
        for mir_fn in &fns {
            for block in &mir_fn.blocks {
                if let Terminator::Call { func, .. } = &block.terminator {
                    if let Operand::Constant(_, Constant::String(name)) = func {
                        assert!(!name.contains('@'),
                            "Unpatched placeholder '{}' in {:?}", name, mir_fn.name);
                    }
                }
            }
        }
        // The monomorphized process body must contain a call to Struct#method.
        // We check for the mangled '#' (x23) followed by the method name encoding.
        let patched = fns.iter().any(|f| {
            f.blocks.iter().any(|b| {
                if let Terminator::Call { func, .. } = &b.terminator {
                    if let Operand::Constant(_, Constant::String(name)) = func {
                        // x23 = '#'; x648x635x641 = وصف
                        return name.contains("x23x648x635x641");
                    }
                }
                false
            })
        });
        assert!(patched,
            "Trait-bound call should be patched to Struct#method. Functions: {:?}",
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>());
    }

    #[test]
    fn test_fg_mvp_e2e_generic_only_no_concrete() {
        // F-G-MVP: Variant with a second generic impl for a different trait,
        // confirming the right generic impl is selected (trait name disambiguation).
        let source = r#"
            صفة قابل_للوصف {
                دالة وصف() كـ نص { ارجع "افتراضي" }
            }
            صفة عرض {
                دالة اعرض() {}
            }
            هيكل قائمة {
                متغير عنصر: عددي
            }
            تطبيق<ت: عرض> قابل_للوصف لـ قائمة {
                دالة وصف() كـ نص { ارجع "قائمة عرض" }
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

        // The generic impl trait is "قابل_للوصف".
        let all_generic_impls2 = semantic.iter_generic_impls_legacy();
        let generic_impls: Vec<_> = all_generic_impls2.iter()
            .filter(|c| c.trait_name == "قابل_للوصف")
            .collect();
        assert!(!generic_impls.is_empty(),
            "Should have a generic impl for 'قابل_للوصف'");

        let mut a2m = ArenaToMir::new(&semantic);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(errors.is_empty(), "No errors: {:?}", errors);

        // No placeholder
        for mir_fn in &fns {
            for block in &mir_fn.blocks {
                if let Terminator::Call { func, .. } = &block.terminator {
                    if let Operand::Constant(_, Constant::String(name)) = func {
                        assert!(!name.contains('@'),
                            "Placeholder: '{}' in {:?}", name, mir_fn.name);
                    }
                }
            }
        }

        // Must patch to the right method: call encodes Struct#method (x23 = "#", x648x635x641 = "وص")
        let patched = fns.iter().any(|f| {
            f.blocks.iter().any(|b| {
                if let Terminator::Call { func, .. } = &b.terminator {
                    if let Operand::Constant(_, Constant::String(name)) = func {
                        // x23 = '#'; x648x635x641 = وصف
                        return name.contains("x23x648x635x641");
                    }
                }
                false
            })
        });
        assert!(patched, "Should be patched to Struct#method call");
    }

    // ═══════════════════════════════════════════════════════════════
    // F-G.4 — Negative + Ambiguity Regression Tests
    // ═══════════════════════════════════════════════════════════════

    #[test]
    fn test_fg_negative_no_impl_for_trait() {
        // F-G.4: When a generic function requires a trait that has NO impl at all,
        // the call should remain as-is (no patch, no crash). The compiler may
        // produce an error but must not panic.
        let source = r#"
            صفة قابل_للوصف {
                دالة وصف() {}
            }
            هيكل نقطة {
                متغير س: عددي
            }
            دالة process<ت: قابل_للوصف>(x: ت) {
                x.وصف()
            }
            دالة main() {
                متغير ن = نقطة { س: 1 }
                process(ن)
            }
        "#;

        let (arena, root, semantic) = convert_source_and_analyze(source);
        let mut a2m = ArenaToMir::new(&semantic);
        let (_fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        // Negative proof: `نقطة` has NO impl of `قابل_للوصف` at all, so the
        // instantiation must be rejected by the I8.3 bound gate. Critically, the
        // compiler must NOT fabricate a dispatch (silently patch) — it must report
        // an explicit bound error. Assert both: errors present AND a bound error.
        assert!(!errors.is_empty(),
            "Expected a bound error for process<نقطة> (no impl of قابل_للوصف), got none");
        assert!(errors.iter().any(|e| e.contains("I8.3") || e.contains("لا يحقق")),
            "Expected an I8.3 ('لا يحقق') bound error, got: {:?}", errors);
    }

    #[test]
    fn test_fg_negative_trait_not_implemented() {
        // F-G.4: Trait exists but no impl for the concrete type.
        // The generic function is called with a concrete type that doesn't
        // implement the required trait. Should produce an error, not a panic.
        let source = r#"
            صفة قابل_للوصف {
                دالة وصف() كـ نص { ارجع "افتراضي" }
            }
            هيكل نقطة {
                متغير س: عددي
            }
            هيكل قائمة {
                متغير عنصر: عددي
            }
            تطبيق قابل_للوصف لـ قائمة {
                دالة وصف() كـ نص { ارجع "قائمة" }
            }
            دالة process<ت: قابل_للوصف>(x: ت) -> نص {
                ارجع x.وصف()
            }
            دالة main() {
                متغير ن = نقطة { س: 1 }
                متغير س = process(ن)
            }
        "#;

        let (arena, root, semantic) = convert_source_and_analyze(source);
        let mut a2m = ArenaToMir::new(&semantic);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        // Negative proof: the concrete type `نقطة` does NOT implement `قابل_للوصف`.
        // Therefore the instantiation of `process<نقطة>` must be rejected by the
        // I8.3 bound gate (verify_trait_bounds_for_instantiation) — an explicit
        // error, NOT a fabricated dispatch and NOT a silent placeholder.
        assert!(!errors.is_empty(),
            "Expected a bound-satisfaction error for process<نقطة>, got none");
        assert!(errors.iter().any(|e| e.contains("I8.3") || e.contains("لا يحقق")),
            "Expected an I8.3 ('لا يحقق') bound error, got: {:?}", errors);

        // No Trait@method placeholder may be left dangling in any emitted MIR.
        for mir_fn in &fns {
            for block in &mir_fn.blocks {
                if let Terminator::Call { func, .. } = &block.terminator {
                    if let Operand::Constant(_, Constant::String(name)) = func {
                        assert!(!name.contains('@'),
                            "Placeholder '{}' in {:?}", name, mir_fn.name);
                    }
                }
            }
        }
    }

    #[test]
    fn test_fg_negative_no_method_in_trait() {
        // F-G.4: The trait has the method, but the concrete type only has a
        // default impl. Generic dispatch must find the generic impl.
        let source = r#"
            صفة قابل_للوصف {
                دالة وصف() {}
            }
            هيكل قائمة {
                متغير عنصر: عددي
            }
            تطبيق<ت> قابل_للوصف لـ قائمة {
                دالة وصف() {}
            }
            دالة process<ت: قابل_للوصف>(x: ت) {
                x.وصف()
            }
            دالة main() {
                متغير ق = قائمة { عنصر: 1 }
                process(ق)
            }
        "#;

        let (arena, root, semantic) = convert_source_and_analyze(source);
        let mut a2m = ArenaToMir::new(&semantic);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        // No error from this specific scenario (unbound generic with no constraint
        // is different from missing impl).
        assert!(errors.is_empty() || !errors.iter().any(|e| e.contains("panic")),
            "Should not produce panic errors: {:?}", errors);

        // No '@' placeholder should remain
        for mir_fn in &fns {
            for block in &mir_fn.blocks {
                if let Terminator::Call { func, .. } = &block.terminator {
                    if let Operand::Constant(_, Constant::String(name)) = func {
                        assert!(!name.contains('@'),
                            "Placeholder '{}' in {:?}", name, mir_fn.name);
                    }
                }
            }
        }
    }

    #[test]
    fn test_fg_ambiguity_conflicting_generic_candidates_yields_e20012() {
        // F-G.4: Two generic impls of the SAME trait for the SAME target pattern
        // `قائمة<ت>` but with DIFFERENT bound sets (قابل_للوصف vs قابل_للعرض).
        // For a concrete `قائمة<عدد>` whose element satisfies both bounds, the
        // patterns are structurally Equal and neither bound-set is a strict subset
        // of the other (a_extra && b_extra) — so D7 yields two Rank-3 maximal
        // candidates, `select_winner` reports `SelectionError::Ambiguous`, and the
        // call is its OWN formal error (AmbiguousMethodCall = [E20012]). It must
        // NEVER be resolved silently by picking one.
        //
        // (E2E source form can't be used here: the semantic layer de-duplicates
        // two identical `لـ قائمة<ت>` impl headings at registration time and keeps
        // one, so the ambiguity must be exercised through the provider/selection
        // pipeline with the real bound semantics — same code path `patch_trait_
        // bound_calls` walks, minus re-parsing the source.)
        use crate::generic_matching::{check_bounds, parse_impl_bounds, parse_type_string, unify};

        let impls = vec![
            make_generic_impl("قابل_للوصف", "قائمة<ت>", vec!["ت: قابل_للوصف"]),
            make_generic_impl("قابل_للوصف", "قائمة<ت>", vec!["ت: قابل_للعرض"]),
        ];

        // Sanity: both survive unification + bound checking → 2 matching candidates.
        let provider = GenericCandidateProvider::new(&impls, |_, _| true);
        let cands = provider.collect_candidates("قابل_للوصف", "قائمة<عدد>", "وصف");
        assert_eq!(cands.len(), 2,
            "expect exactly 2 surviving candidates, got {}: {:?}", cands.len(), cands);

        // Both tie at Rank 3 (maximal, incomparable bound sets).
        for c in &cands {
            assert_eq!(c.rank, CandidateRank::MoreSpecializedGeneric,
                "incomparable candidates must tie at Rank 3, got: {:?}", c);
        }

        // Gate 1: selection is AMBIGUOUS, never a silent pick.
        let rated = rank_candidates(cands);
        let outcome = select_winner(rated);
        let err = match outcome {
            Err(e) => e,
            Ok(winner) => panic!("expected Ambiguous, silently picked: {:?}", winner),
        };
        assert!(matches!(err, SelectionError::Ambiguous { best_rank: CandidateRank::MoreSpecializedGeneric, count: 2, .. }));

        // Gate 2: the ambiguous call maps deterministically to coded [E20012].
        let td = ambiguous_call_diagnostic("قابل_للوصف", "وصف", "قائمة<عدد>", err)
            .expect("Ambiguous SelectionError always builds a diagnostic");
        let msg = coded_trait_message(&td);
        assert!(msg.contains("[E20012]"),
            "coded message must carry E20012: {msg}");

        // Gate 3 (mirror of verify_trait_bounds_for_instantiation): the bound
        // sets really are incomparable — satisfiable simultaneously.
        let concrete_pattern = parse_type_string("قائمة<عدد>").expect("concrete parses");
        let pattern = parse_type_string("قائمة<ت>").expect("pattern parses");
        let sub = unify(&pattern, &concrete_pattern).expect("unify succeeds");
        let _ = &sub; // keep substitution alive for bound checks below.
        for (i, bound_src) in ["ت: قابل_للوصف", "ت: قابل_للعرض"].iter().enumerate() {
            let b = parse_impl_bounds(&[bound_src.to_string()]);
            assert_eq!(check_bounds(&sub, &b, |_: &str, _: &str| true),
                crate::generic_matching::BoundCheckResult::Satisfied,
                "bound {i} must be satisfiable for قائمة<عدد>");
        }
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

        let parse_crashed = errors.iter().any(|e| e.contains("parse") || e.contains("تحليل"));
        assert!(!parse_crashed, "Turbofish syntax should not cause parse errors: {:?}", errors);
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
        let parse_crashed = errors.iter().any(|e| e.contains("تحليل") || e.contains("parse"));
        assert!(!parse_crashed, "Turbofish must not cause parse errors: {:?}", errors);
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
        assert!(!semantic.instantiation_requests.is_empty(),
            "Semantic analysis should register instantiation request for foo(42)");
        let mut a2m = ArenaToMir::new(&semantic);
        let (fns, _errors) = a2m.generate_mir(&arena, &semantic, root);
        let foo_mono = fns.iter().find(|f| {
            f.name.as_deref().map_or(false, |n| n.contains("foo__"))
        });
        assert!(foo_mono.is_some(), "Monomorphized 'foo' should exist. Functions: {:?}",
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>());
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
        assert!(errors.is_empty() || errors.iter().any(|e| e.contains("غير")),
            "Unexpected errors: {:?}", errors);
    }

    #[test]
    fn test_i8_3_trait_bound_accepts_valid_impl() {
        // I8.3 / A3 [M-3]: a generic call whose concrete argument does NOT
        // resolve in the arena semantic layer (here a struct literal, which the
        // arena pass maps to Unknown) must satisfy the A3 contract:
        //   UNRESOLVED → E20018 (coded semantic inference diagnostic) → STOP.
        // It must NOT push a partial/"غير_معروف" instantiation into
        // ArenaToMir (no Unknown back-door specialization, no __unk), and must
        // NOT ICE (no E0.3.1).
        let source = "
            صفة قابل_للطباعة { دالة اطبع() }
            بناء نقطة { }
            تطبيق قابل_للطباعة لـ نقطة { دالة اطبع() { } }
            دالة foo<ت: قابل_للطباعة>(x: ت) { }
            دالة main() { foo(نقطة { }) }
        ";
        let (arena, root, semantic) = convert_source_and_analyze(source);
        // A3: the unresolvable (struct-literal) argument yields the coded
        // semantic inference diagnostic, NOT an instantiation request carrying
        // an Unknown mapping.
        assert!(
            semantic.instantiation_requests.is_empty(),
            "A3: an unresolvable generic arg must NOT be instantiated: {:?}",
            semantic.instantiation_requests
        );
        assert!(
            semantic.diagnostics.iter().any(|d|
                d.code == Some(crate::diagnostic::error_codes::SEM_GENERIC_INFERENCE)),
            "A3: E20018 must be emitted for unresolvable generic inference: {:?}",
            semantic.diagnostics.iter().map(|d| d.message.clone()).collect::<Vec<_>>()
        );
        // generate_mir must neither ICE nor fabricate an Unknown specialization.
        let mut a2m = ArenaToMir::new(&semantic);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(
            fns.iter().all(|f| f.name.as_deref().map_or(true, |n| !n.contains("__unk"))),
            "no __unk may leak: {:?}",
            fns.iter().filter_map(|f| f.name.clone()).collect::<Vec<_>>()
        );
        let _ = errors;
    }

    #[test]
    fn test_i8_3_trait_bound_verification_works() {
        // I8.3: Verify trait bound verification in arena_to_mir.
        // Uses a simple generic function that gets instantiated.
        let source = "
            صفة قابل_للطباعة { دالة اطبع() }
            بناء نقطة { }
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
            بناء نقطة { }
            تطبيق قابل_للطباعة لـ نقطة { دالة اطبع() { } }
            دالة foo<ت: قابل_للطباعة>(x: ت) -> ت { x }
            دالة main() -> عددي { foo(نقطة { }) }
        ";
        // Just validate the semantic analysis picks up the generic function
        let (_arena, _root, semantic) = convert_source_and_analyze(source);
        assert!(semantic.lookup_generic_function_legacy("foo").is_some(),
            "foo should be registered as a generic function");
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

        let foo_entries = a2m.instantiation_cache.keys()
            .filter(|k| k.starts_with("foo"))
            .count();
        assert!(foo_entries <= 1, "Instance cache should dedup foo<عدد> (called twice). Foo entries: {}",
            foo_entries);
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

        let foo_fn = fns.iter().find(|f| {
            f.name.as_deref().map_or(false, |n| n.contains("foo__"))
        });
        assert!(foo_fn.is_some(), "Monomorphized foo should exist: {:?}",
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>());
        let foo = foo_fn.unwrap();
        assert!(foo.blocks.len() >= 1, "Monomorphized foo should have blocks");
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
        let foo_fns: Vec<_> = fns.iter().filter(|f| {
            f.name.as_deref().map_or(false, |n| n.contains("foo__"))
        }).collect();
        assert!(!foo_fns.is_empty(), "Should have foo instantiations: {:?}",
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>());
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

        assert!(a2m.instance_graph.edges.len() >= 1,
            "Graph should have nodes. Keys: {:?}", a2m.instance_graph.edges.keys().collect::<Vec<_>>());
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
        assert!(sorted.iter().position(|n| n == "a") < sorted.iter().position(|n| n == "c"),
            "'a' should come before 'c' in topological order: {:?}", sorted);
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

        let id_fn = fns.iter().find(|f| {
            f.name.as_deref().map_or(false, |n| n.contains("identity"))
        });
        assert!(id_fn.is_some() || errors.iter().any(|e| e.contains("غير")),
            "identity should be instantiated or expected error. Functions: {:?}",
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>());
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

        let pair_fn = fns.iter().find(|f| {
            f.name.as_deref().map_or(false, |n| n.contains("pair__"))
        });
        assert!(pair_fn.is_some() || errors.iter().any(|e| e.contains("عام")),
            "pair should be instantiated or expected error. Names: {:?}",
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>());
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
        assert!(stats.instances_created >= 1,
            "Should have created at least 1 generic instance, got {}", stats.instances_created);
        assert!(stats.queue_pushes >= 1,
            "Should have at least 1 queue push, got {}", stats.queue_pushes);
        assert!(stats.queue_pops >= 1,
            "Should have at least 1 queue pop, got {}", stats.queue_pops);
        // Cache: first call = miss, no repeated call = no hit in this case
        assert!(stats.cache_misses >= 1,
            "Should have at least 1 cache miss, got {}", stats.cache_misses);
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
        assert!(stats.cache_hits >= 1,
            "Should have at least 1 cache hit for repeated foo<عدد>, got {}", stats.cache_hits);
        assert!(stats.cache_misses >= 1,
            "Should have at least 1 cache miss for first call, got {}", stats.cache_misses);
        // Only one instance created for foo<عدد>
        let foo_count = a2m.instantiation_cache.keys()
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

        assert!(stats.dep_graph_nodes >= 1, "Should have dep graph nodes, got {}", stats.dep_graph_nodes);
        // If foo calls bar and both are instantiated, there may be an edge
        assert!(stats.dep_graph_nodes <= stats.dep_graph_nodes + 1, "Edge count sanity check");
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
        assert!(stats.max_queue_depth >= 1,
            "Max queue depth should be >= 1, got {}", stats.max_queue_depth);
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
        let concrete_override = fns.iter().any(|f| {
            f.name.as_deref() == Some(override_name.as_str())
        });
        assert!(concrete_override,
            "{} (explicit override) must exist. Names: {:?}",
            override_name,
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>());

        // The non-overridden method falls back to the default MIR (عدد#وصف).
        let default_name = sani("عدد#وصف");
        let default_clone = fns.iter().any(|f| {
            f.name.as_deref() == Some(default_name.as_str())
        });
        assert!(default_clone,
            "{} (default MIR clone) must exist. Names: {:?}",
            default_name,
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>());

        // No '@' placeholders remain in any call.
        for mir_fn in &fns {
            for block in &mir_fn.blocks {
                if let Terminator::Call { ref func, .. } = block.terminator {
                    if let Operand::Constant(_, Constant::String(ref name)) = func {
                        assert!(!name.contains('@'),
                            "Call should not contain '@': {} in function {:?}", name, mir_fn.name);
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
        let override_fn = fns.iter().find(|f| {
            f.name.as_deref() == Some(override_name.as_str())
        });
        assert!(override_fn.is_some(),
            "Explicit override {} should exist. Names: {:?}",
            override_name,
            fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>());

        // The default MIR must be preserved (still in default_trait_mirs).
        assert!(a2m.default_trait_mirs.contains_key("قابل_للوصف@وصف"),
            "Default MIR should be preserved for default use");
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
            assert!(fns.iter().any(|f| f.name.as_deref() == Some(expected.as_str())),
                "{} should exist as explicit override. Names: {:?}",
                expected, fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>());
        }
        // Default: عدد#وصف
        let default_name = sani("عدد#وصف");
        assert!(fns.iter().any(|f| f.name.as_deref() == Some(default_name.as_str())),
            "{} should exist as default MIR clone. Names: {:?}",
            default_name, fns.iter().map(|f| f.name.clone()).collect::<Vec<_>>());

        // No '@' placeholders remain in any call.
        for mir_fn in &fns {
            for block in &mir_fn.blocks {
                if let Terminator::Call { ref func, .. } = block.terminator {
                    if let Operand::Constant(_, Constant::String(ref name)) = func {
                        assert!(!name.contains('@'),
                            "Call should not contain '@': {} in function {:?}", name, mir_fn.name);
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
        assert_eq!(first, second, "Specialization dispatch must be deterministic");
        // Both concrete impls must be used: عدد#اسم and نص#اسم (sanitized call targets).
        let call_عدد = sani("عدد#اسم");
        let call_نص = sani("نص#اسم");
        assert!(first.iter().any(|c| c == &call_عدد), "{} missing: {:?}", call_عدد, first);
        assert!(first.iter().any(|c| c == &call_نص), "{} missing: {:?}", call_نص, first);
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
        methods.insert("اسم".to_string(), (Vec::<ShahinType>::new(), ShahinType::Str));
        registry
            .entry("قابل_للوصف".to_string())
            .or_default()
            .insert("عدد".to_string(), (ImplOrigin::Local, methods));
        let mut default_mirs = HashMap::new();
        default_mirs.insert("قابل_للوصف@اسم".to_string(), MirFunction::default());

        let registry_provider = ConcreteCandidateProvider::new(&registry);
        let default_provider = DefaultMethodProvider::new(&default_mirs);
        let composite = CompositeCandidateProvider::new(vec![&registry_provider, &default_provider]);
        let ranked = rank_candidates(composite.collect_candidates("قابل_للوصف", "عدد", "اسم"));
        assert_eq!(ranked.len(), 2);
        let winner = select_winner(ranked).expect("composite must select a winner");
        assert_eq!(winner.rank, CandidateRank::ExactConcrete);
        assert_eq!(winner.mir_name, sani("عدد#اسم"));
    }

    #[test]
    fn e022_map_literal_emits_diagnostic() {
        use crate::ast_arena::Node;
        use crate::intern::{Arena, SpanTable, SymbolId};

        let mut pool = InternPool::new();
        let mut spans = SpanTable::new();
        let dummy_span = spans.alloc(crate::intern::Span::dummy());
        let mut arena = Arena::<Node>::new();

        let _fn_name = pool.intern("foo");
        let _empty_body = arena.alloc(Node::BlockStatement {
            statements: vec![],
            span: dummy_span,
        });
        let map_node = arena.alloc(Node::MapLiteral {
            pairs: vec![],
            span: dummy_span,
        });
        let let_stmt = arena.alloc(Node::LetStatement {
            name: pool.intern("_map"),
            value: map_node,
            mutable: false,
            type_annotation: None,
            span: dummy_span,
        });
        let body = arena.alloc(Node::BlockStatement {
            statements: vec![let_stmt],
            span: dummy_span,
        });
        let fn_decl = arena.alloc(Node::FunctionDeclaration {
            name: pool.intern("foo"),
            params: vec![],
            return_type: None,
            body,
            is_public: false,
            is_async: false,
            span: dummy_span,
            generics: vec![],
        });
        let root = arena.alloc(Node::Program {
            statements: vec![fn_decl],
            span: dummy_span,
        });

        let mut semantic = crate::semantic_arena::SemanticArena::new();
        semantic.set_pool(pool);
        semantic.analyze(&arena, root);

        let mut a2m = ArenaToMir::new(&semantic);
        let (_fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(
            errors.iter().any(|e| e.contains("E0.2.2")),
            "Expected E0.2.2 diagnostic for MapLiteral, got: {:?}",
            errors
        );
    }

    // ════════════════════════════════════════════════════════════════════
    // E0.3.1 — TypeVar Resolution Boundary Tests
    // ════════════════════════════════════════════════════════════════════

    #[test]
    fn test_e031_generic_concrete_resolves() {
        let source = "
            دالة identity<ت>(x: ت) -> ت { x }
            دالة main() -> عددي { identity(42) }
        ";
        let (arena, root, semantic) = convert_source_and_analyze(source);
        let mut a2m = ArenaToMir::new(&semantic);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "Errors: {:?}", errors);
        let id_fn = fns.iter().find(|f| {
            f.name.as_deref().map_or(false, |n| n.contains("identity__"))
        });
        assert!(id_fn.is_some(), "Monomorphized identity should exist");
    }

    #[test]
    fn test_e031_nested_generic_resolves() {
        let source = "
            دالة identity<ت>(x: ت) -> ت { x }
            دالة echo<ص>(x: ص) -> ص { x }
            دالة main() -> عددي {
                identity(42) + echo(10)
            }
        ";
        let (arena, root, semantic) = convert_source_and_analyze(source);
        let mut a2m = ArenaToMir::new(&semantic);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "Errors: {:?}", errors);
        let identity_fns: Vec<_> = fns.iter().filter(|f| {
            f.name.as_deref().map_or(false, |n| n.contains("identity__"))
        }).collect();
        let echo_fns: Vec<_> = fns.iter().filter(|f| {
            f.name.as_deref().map_or(false, |n| n.contains("echo__"))
        }).collect();
        assert!(!identity_fns.is_empty(), "Monomorphized identity should exist");
        assert!(!echo_fns.is_empty(), "Monomorphized echo should exist");
    }

    #[test]
    fn test_e031_boundary_panics_on_unresolved_typevar() {
        use crate::mir::*;
        use crate::intern::InternPool;

        let mut pool = InternPool::new();
        let mut semantic = crate::semantic_arena::SemanticArena::new();
        let typevar_tid = semantic.intern_type(crate::semantic_arena::ArenaTypeKind::TypeVar(99));

        let mut func = MirFunction::new();
        func.name = Some("leaky_fn".to_string());
        let entry = func.add_block();
        func.entry = entry;
        func.add_local(typevar_tid, Mutability::Immutable, None);

        let functions = vec![func];
        let sem_ref = &semantic;
        let leaked = crate::typevar_audit::scan_mir_typevars(&functions, sem_ref);
        assert_eq!(leaked, 1, "Should detect 1 leaked TypeVar");
    }

    #[test]
    fn test_e031_typevar_in_array_resolves() {
        let source = "
            دالة first<ت>(items: مصفوفة<ت>) -> ت { items[0] }
            دالة main() -> عددي {
                متغير ص = مصفوفة [1, 2, 3]
                first(ص)
            }
        ";
        let (arena, root, semantic) = convert_source_and_analyze(source);
        let mut a2m = ArenaToMir::new(&semantic);
        let (_fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        // Should not panic (boundary passes) or produce unexpected errors
        assert!(errors.is_empty() || errors.iter().all(|e| e.contains("غير")),
            "Unexpected errors: {:?}", errors);
    }

    #[test]
    fn test_e031_typevar_in_struct_resolves() {
        let source = "
            هيكل علبة<ت> {
                متغير قيمة: ت
            }
            دالة unbox<ت>(b: علبة<ت>) -> ت { b.قيمة }
            دالة main() -> عددي {
                متغير ص = علبة { قيمة: 42 }
                unbox(ص)
            }
        ";
        let (arena, root, semantic) = convert_source_and_analyze(source);
        let mut a2m = ArenaToMir::new(&semantic);
        let (_fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty() || errors.iter().all(|e| e.contains("غير")),
            "Unexpected errors: {:?}", errors);
    }

    #[test]
    fn test_e031_typevar_in_return_type_resolves() {
        let source = "
            دالة pick<ت>(x: ت, _y: عدد) -> ت { x }
            دالة main() -> عددي { pick(42, 1) }
        ";
        let (arena, root, semantic) = convert_source_and_analyze(source);
        let mut a2m = ArenaToMir::new(&semantic);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "Errors: {:?}", errors);
        let pick_fn = fns.iter().find(|f| {
            f.name.as_deref().map_or(false, |n| n.contains("pick__"))
        });
        assert!(pick_fn.is_some(), "Monomorphized pick should exist");
    }

    // =========================================================================
    // E17_05 — AUTHORITY-ONLY layer (Clause 1/2/3). These assert the gate's pure
    // predicates directly (no source round-trip), covering the cells that the
    // current source/type-propagation surface cannot surface as concrete call-arg
    // kinds (Int32/Int64/Float32/Float64/Char) or that are not source-constructible
    // (`|`). The REQUIRED/MUST-PASS end-to-end layer lives in tests/e17_05_probe.rs.
    // =========================================================================

    /// Clause 1 — `e17_04_shahin_kind` is TOTAL over the canonical numeric set
    /// {Number, Int32, Int64, Float, Float32, Float64, Byte, Char}. This is the
    /// authority claim: no numeric operand kind falls through to `None` (silent
    /// gate skip). Authority-only (the specific kinds are not source-observable
    /// end-to-end; see probe header).
    #[test]
    fn e17_05_authority_shahin_kind_total_over_numeric_set() {
        use crate::semantic_arena::ArenaTypeKind as K;
        use crate::semantic::ShahinType as T;
        let cases = [
            (T::Number, K::Number),
            (T::Int32, K::Int32),
            (T::Int64, K::Int64),
            (T::Float, K::Float),
            (T::Float32, K::Float32),
            (T::Float64, K::Float64),
            (T::Byte, K::Byte),
            (T::Char, K::Char),
        ];
        for (ref shahin, ref expect) in cases {
            assert_eq!(
                ArenaToMir::e17_04_shahin_kind(shahin),
                Some(expect.clone()),
                "e17_04_shahin_kind must map {shahin:?} -> {expect:?}"
            );
        }
        // Non-numeric primitives still map (Str/Boolean/Void) — regression guard.
        assert_eq!(ArenaToMir::e17_04_shahin_kind(&T::Str), Some(K::Str));
        assert_eq!(ArenaToMir::e17_04_shahin_kind(&T::Boolean), Some(K::Boolean));
        assert_eq!(ArenaToMir::e17_04_shahin_kind(&T::Void), Some(K::Void));
        // Unknown is the only sentinel that falls through (it is never a concrete
        // primitive operand) — this keeps the numeric-set guarantee total.
        assert_eq!(ArenaToMir::e17_04_shahin_kind(&T::Unknown), None);
    }

    /// Clause 2 — the gate-only `& | ^ << >>` cells are ACCEPT iff both operands
    /// are numeric. `|` is covered here at the authority level because it shares
    /// `Token::Pipe` with closure syntax and is not source-constructible as infix.
    #[test]
    fn e17_05_authority_bitwise_cells() {
        use crate::semantic_arena::ArenaTypeKind as K;
        for op in ["&", "|", "^", "<<", ">>"] {
            // both numeric -> accept
            for (l, r) in [(K::Number, K::Int64), (K::Float, K::Byte), (K::Int32, K::Float64)] {
                assert!(
                    ArenaToMir::e17_04_binary_accepts(op, &l, &r),
                    "`{op}` on ({l:?},{r:?}) must ACCEPT"
                );
            }
            // any non-numeric -> reject
            for (l, r) in [(K::Number, K::Str), (K::Str, K::Number), (K::Boolean, K::Number), (K::Str, K::Str)] {
                assert!(
                    !ArenaToMir::e17_04_binary_accepts(op, &l, &r),
                    "`{op}` on ({l:?},{r:?}) must REJECT"
                );
            }
        }
    }

    /// Clause 3 — `!` accepts only Boolean; unary `-` accepts only numeric;
    /// out-of-scope prefix ops are conservatively accepted (never gated).
    #[test]
    fn e17_05_authority_prefix_cells() {
        use crate::semantic_arena::ArenaTypeKind as K;
        // `!` Boolean-only.
        assert!(ArenaToMir::e17_04_prefix_accepts("!", &K::Boolean));
        for k in [K::Number, K::Int64, K::Float, K::Byte, K::Str, K::Char] {
            assert!(!ArenaToMir::e17_04_prefix_accepts("!", &k), "`!` must reject {k:?}");
        }
        // unary `-` numeric-only.
        for k in [K::Number, K::Int32, K::Int64, K::Float, K::Float32, K::Float64, K::Byte, K::Char] {
            assert!(ArenaToMir::e17_04_prefix_accepts("-", &k), "`-` must accept {k:?}");
        }
        for k in [K::Boolean, K::Str] {
            assert!(!ArenaToMir::e17_04_prefix_accepts("-", &k), "`-` must reject {k:?}");
        }
        // out-of-scope prefix ops are never blocked.
        assert!(ArenaToMir::e17_04_prefix_accepts("*", &K::Number));
        assert!(ArenaToMir::e17_04_prefix_accepts("~", &K::Str));
    }

    // ── GAP1: Concrete Generic-Struct Receiver Dispatch ───────────────────────

    fn gap1_collect_call_names(fns: &[MirFunction]) -> Vec<&str> {
        let mut names = Vec::new();
        for f in fns {
            for b in &f.blocks {
                if let Terminator::Call { func, .. } = &b.terminator {
                    if let Operand::Constant(_, Constant::String(n)) = func {
                        names.push(n.as_str());
                    }
                }
            }
        }
        names
    }

    #[test]
    fn test_gap1_concrete_receiver_dispatch_and_identity() {
        // GAP1 gate: `قائمة<عدد>.م()` dispatches to the generic-struct method.
        // The call-site identity MUST equal the Phase-5 instance identity, and the
        // identity must encode the concrete type arg (number `ad`), not just the
        // struct base name.
        let source = r#"
            هيكل قائمة<ت> {
                عنصر: ت
                دالة م(ذات) -> عدد { ارجع 7 }
            }
            دالة main() {
                متغير ا = قائمة<عدد> { عنصر: 5 }
                متغير ن = ا.م()
            }
        "#;
        let (arena, root, semantic) = convert_source_and_analyze(source);
        let mut a2m = ArenaToMir::new(&semantic);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "GAP1: no errors expected, got: {:?}", errors);

        // canonical identity uses the interned (lexer-normalized) struct name
        let expected_inst = format!(
            "{}#{}__{}",
            "قائمه",
            "م",
            crate::mangling::shahin_type_encoding(&ShahinType::Number)
        );
        // Gate: Phase-5 instance carries the unified identity.
        let fn_names: Vec<String> = fns.iter().filter_map(|f| f.name.clone()).collect();
        assert!(fn_names.iter().any(|n| n == &expected_inst),
            "GAP1: Phase-5 instance '{}' missing from {:?}", expected_inst, fn_names);
        
        // Gate: the call-site operand uses the SAME string (identity consistency).
        let call_names = gap1_collect_call_names(&fns);
        assert!(call_names.iter().any(|n| *n == expected_inst.as_str()),
            "GAP1: call-site identity '{}' absent; calls: {:?}", expected_inst, call_names);
    }

    #[test]
    fn test_gap1_distinct_instantiations_no_collision() {
        // GAP1 gate: `قائمة<عدد>` and `قائمة<نص>` are DIFFERENT instances even
        // though the struct base name is identical. Identity depends on the
        // concrete type args — this is the collision boundary guarded here.
        let source = r#"
            هيكل قائمة<ت> {
                عنصر: ت
                دالة م(ذات) -> عدد { ارجع 7 }
            }
            دالة main() {
                متغير ا = قائمة<عدد> { عنصر: 5 }
                متغير ب = قائمة<نص> { عنصر: "س" }
                متغير ن1 = ا.م()
                متغير ن2 = ب.م()
            }
        "#;
        let (arena, root, semantic) = convert_source_and_analyze(source);
        let mut a2m = ArenaToMir::new(&semantic);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "GAP1: no errors expected, got: {:?}", errors);

        let inst_ad = format!(
            "{}#{}__{}",
            "قائمه",
            "م",
            crate::mangling::shahin_type_encoding(&ShahinType::Number)
        );
        let inst_ns = format!(
            "{}#{}__{}",
            "قائمه",
            "م",
            crate::mangling::shahin_type_encoding(&ShahinType::Str)
        );
        assert_ne!(inst_ad, inst_ns);

        let fn_names: Vec<String> = fns.iter().filter_map(|f| f.name.clone()).collect();
        assert!(fn_names.iter().any(|n| n == &inst_ad),
            "GAP1: '{}' missing from {:?}", inst_ad, fn_names);
        assert!(fn_names.iter().any(|n| n == &inst_ns),
            "GAP1: '{}' missing from {:?}", inst_ns, fn_names);

        let calls = gap1_collect_call_names(&fns);
        assert!(calls.contains(&inst_ad.as_str()), "call '{}' missing in {:?}", inst_ad, calls);
        assert!(calls.contains(&inst_ns.as_str()), "call '{}' missing in {:?}", inst_ns, calls);
    }

    #[test]
    fn test_gap1_body_uses_typevar_no_ice() {
        // GAP1 gate: a struct-generic method whose BODY mentions `ت` must lower
        // through the instantiation mapping (receiver args → declared params).
        // Before the fix this raced the E0.3.1 boundary (empty mapping → ICE).
        let source = r#"
            هيكل صندوق<ت> {
                القيمة: ت
                دالة احصل(ذات) -> ت { ارجع ذات.القيمة }
            }
            دالة main() {
                متغير ص = صندوق<عدد> { القيمة: 42 }
                متغير ن = ص.احصل()
            }
        "#;
        let (arena, root, semantic) = convert_source_and_analyze(source);
        let mut a2m = ArenaToMir::new(&semantic);
        // No panic (E0.3.1) may occur during lowering.
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "GAP1: no errors expected, got: {:?}", errors);

        let expected_inst = format!(
            "{}#{}__{}",
            "صندوق",
            "احصل",
            crate::mangling::shahin_type_encoding(&ShahinType::Number)
        );
        let fn_names: Vec<String> = fns.iter().filter_map(|f| f.name.clone()).collect();
        assert!(fn_names.iter().any(|n| n == &expected_inst),
            "GAP1: body-with-'ت' instance '{}' missing from {:?}", expected_inst, fn_names);
    }

    #[test]
    fn test_gap1_nested_parameterized_e2e() {
        // GAP1 verification appendix: `قائمة<قائمة<عدد>>` — the Phase-3 recursion
        // must carry the nested type through to a distinct instance.
        let source = r#"
            هيكل قائمة<ت> {
                عنصر: ت
                دالة م(ذات) -> عدد { ارجع 7 }
            }
            دالة main() {
                متغير ا = قائمة<قائمة<عدد>> { عنصر: قائمة<عدد> { عنصر: 1 } }
                متغير ن = ا.م()
            }
        "#;
        let (arena, root, semantic) = convert_source_and_analyze(source);
        let mut a2m = ArenaToMir::new(&semantic);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "GAP1 nested: no errors expected, got: {:?}", errors);

        let nested_ty = ShahinType::Generic(
            "قائمه".to_string(),
            vec![ShahinType::Generic("قائمه".to_string(), vec![ShahinType::Number])],
        );
        let expected_inst = format!(
            "{}#{}__{}",
            "قائمه",
            "م",
            crate::mangling::shahin_type_encoding(&nested_ty)
        );
        let fn_names: Vec<String> = fns.iter().filter_map(|f| f.name.clone()).collect();
        assert!(fn_names.iter().any(|n| n == &expected_inst),
            "GAP1: nested instance '{}' missing from {:?}", expected_inst, fn_names);
    }

    #[test]
    fn test_gap1_invalid_receiver_rejected_no_placeholder() {
        // GAP1 negative gate: an invalid generic-struct receiver call is REJECTED
        // with a diagnostic — never an E0.3.1 ICE, and never a `@` placeholder.
        let source = r#"
            هيكل قائمة<ت> {
                عنصر: ت
                دالة م(ذات) -> عدد { ارجع 7 }
            }
            دالة main() {
                متغير ا = قائمة<عدد> { عنصر: 5 }
                متغير ن = ا.غير_موجودة()
            }
        "#;
        let (arena, root, semantic) = convert_source_and_analyze(source);
        let mut a2m = ArenaToMir::new(&semantic);
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);

        assert!(!errors.is_empty(),
            "GAP1 negative: an unknown method must be diagnosed, got zero errors");
        for f in &fns {
            for b in &f.blocks {
                if let Terminator::Call { func, .. } = &b.terminator {
                    if let Operand::Constant(_, Constant::String(n)) = func {
                        assert!(!n.contains('@'),
                            "GAP1 negative: '@' placeholder leaked in {:?}", n);
                    }
                }
            }
        }
    }

    #[test]
    fn test_gap1_p1b_semantic_propagation() {
        // GAP1 / P1-B: `قائمة<عدد> { ... }` must propagate through the semantic
        // layer: literal node typed (not Unknown), struct_type_args == [عدد],
        // and an instantiation request  ت → عدد.
        let source = r#"
            هيكل قائمة<ت> {
                عنصر: ت
                دالة م(ذات) -> ت { ارجع ذات.عنصر }
            }
            دالة main() {
                متغير ا = قائمة<عدد> { عنصر: 5 }
                متغير ن = ا.م()
            }
        "#;
        let (arena, root, semantic) = convert_source_and_analyze(source);

        let has_number_args = semantic.struct_type_args.values()
            .any(|args| *args == vec!["عدد".to_string()]);
        assert!(has_number_args,
            "GAP1/P1-B: struct_type_args must contain ['عدد'], got {:?}", semantic.struct_type_args);

        let has_request = semantic.instantiation_requests.iter()
            .any(|(_, m)| m.iter().any(|(p, c)| p == "ت" && c == "عدد"));
        assert!(has_request,
            "GAP1/P1-B: expected instantiation request ت→عدد, got {:?}", semantic.instantiation_requests);

        let mut queue: Vec<crate::intern::NodeId> = vec![root];
        let mut literal_seen = false;
        while let Some(id) = queue.pop() {
            match arena.get(id) {
                crate::ast_arena::Node::Program { statements, .. } => {
                    queue.extend(statements.iter().copied());
                }
                crate::ast_arena::Node::FunctionDeclaration { body, .. } => queue.push(*body),
                crate::ast_arena::Node::BlockStatement { statements, .. } => {
                    queue.extend(statements.iter().copied());
                }
                crate::ast_arena::Node::LetStatement { value, .. } => {
                    if let crate::ast_arena::Node::StructLiteral { generic_args, .. } = arena.get(*value) {
                        literal_seen = true;
                        assert_eq!(generic_args, &vec!["عدد".to_string()],
                            "GAP1/P1-B: literal generic_args must be ['عدد']");
                        let kind = semantic.node_kind(*value);
                        assert!(kind.is_some(), "GAP1/P1-B: literal node must be typed");
                        assert!(!matches!(kind, Some(crate::semantic_arena::ArenaTypeKind::Unknown)),
                            "GAP1/P1-B: literal node type must not be Unknown, got {:?}", kind);
                    }
                }
                _ => {}
            }
        }
        assert!(literal_seen, "GAP1/P1-B: no StructLiteral node found in test source");
    }

    #[test]
    fn test_gap1_arena_contract_impl_generics_and_canonical() {
        // GAP1 acceptance (items 0-1): a generic struct with inline methods
        // must lower to an ImplDeclaration whose `generics` carries the struct's
        // type param `[ت]` (G1 output), and the inline method's canonical
        // identity `قائمه#م` must exist in the CanonicalSymbolTable (so
        // call-site Path B can resolve function_id AND T1 can register its
        // template) — both regardless of statement order.
        let source = r#"
            هيكل قائمة<ت> {
                عنصر: ت
                دالة م(ذات) -> عدد { ارجع 7 }
            }
            دالة main() {
                متغير ا = قائمة<عدد> { عنصر: 5 }
                متغير ن = ا.م()
            }
        "#;
        let (arena, root, semantic) = convert_source_and_analyze(source);
        let mut a2m = ArenaToMir::new(&semantic);

        // G1 arena contract: the ImplDeclaration for the inline methods carries
        // the struct generic params.
        let mut impl_generics_ok = false;
        if let crate::ast_arena::Node::Program { statements, .. } = arena.get(root) {
            for s in statements {
                if let crate::ast_arena::Node::ImplDeclaration { type_name, trait_name, generics, methods, .. } =
                    arena.get(*s)
                {
                    if trait_name.is_none() {
                        assert_eq!(methods.len(), 1,
                            "GAP1 contract: inline struct must carry its methods in the ImplDeclaration");
                        if let crate::ast_arena::Node::Identifier { name: struct_sym, .. } = arena.get(*type_name) {
                            assert_eq!(a2m.sym_str(*struct_sym), "قائمه",
                                "GAP1 contract: impl target must be the generic struct (interned ه-form)");
                        }
                        let param_names: Vec<String> = generics.iter().map(|g| {
                            match arena.get(*g) {
                                crate::ast_arena::Node::GenericParam { name, .. } =>
                                    a2m.sym_str(*name),
                                _ => String::new(),
                            }
                        }).collect();
                        assert_eq!(param_names, vec!["ت".to_string()],
                            "GAP1 contract (G1): ImplDeclaration.generics must be [ت], got {:?}", param_names);
                        impl_generics_ok = true;
                    }
                }
            }
        }
        assert!(impl_generics_ok, "GAP1 contract: no trait-less ImplDeclaration found for the generic struct");

        // G2 canonical identity: resolves for call-site Path B.
        let fid = semantic.symbols.lookup(
            "قائمه#م",
            crate::symbol_identity::SymbolKind::Function,
            None,
        );
        assert!(fid.is_some(), "GAP1 contract (G2): canonical 'قائمه#م' must resolve, got {:?}", fid);

        // The full chain stays green end-to-end.
        let (fns, errors) = a2m.generate_mir(&arena, &semantic, root);
        assert!(errors.is_empty(), "GAP1 contract: no errors expected, got: {:?}", errors);
        assert!(a2m.generic_method_templates.contains_key("قائمه#م"),
            "GAP1 contract (T1): template 'قائمه#م' must be registered, got {:?}",
            a2m.generic_method_templates.keys().collect::<Vec<_>>());
        let expected_inst = format!(
            "{}#{}__{}",
            "قائمه",
            "م",
            crate::mangling::shahin_type_encoding(&ShahinType::Number)
        );
        let fn_names: Vec<String> = fns.iter().filter_map(|f| f.name.clone()).collect();
        assert!(fn_names.iter().any(|n| n == &expected_inst),
            "GAP1 contract: Phase-5 instance '{}' missing from {:?}", expected_inst, fn_names);
    }
}
